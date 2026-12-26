// One walk over the parsed R code of a package, for what depends on the names a function has of its
// own: which functions the code calls by name, and the use of T and F.

use crate::code_patterns::Patterns;
use crate::imports::Imports;
use crate::r_call::{Argument, Call, inside, operator, text_of};
use crate::r_functions::is_syntax;
use crate::{assigned_part, assignment, called_name, called_package, unquoted};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use tree_sitter::{Node, Tree};

/// What the R code of a package does, all its files together.
#[derive(Default)]
pub struct RCode {
    /// How often each function is called by its name alone. A name the function around the call has
    /// itself, as an argument or a variable, is left out.
    pub by_name: HashMap<String, i64>,
    /// How often each function is called as `package::name()`, by package, without the package's own.
    pub by_package: BTreeMap<String, BTreeMap<String, i64>>,
    /// The names the code defines in the namespace, but for those that are plainly no function.
    own: HashSet<String>,
    /// The names it only changes in a file, by names(x) <- and the like, and those it gives a value.
    changed: HashSet<String>,
    given: HashSet<String>,
    /// The names its functions assign to by `<<-` that are not in the same file, and whether that only
    /// changes a value.
    outward: HashSet<(String, bool)>,
    /// The names it assigns to somewhere else.
    made: HashSet<String>,
    pub patterns: Patterns,
    /// How often T and F are used as values, and whether the code gives them one at the top level.
    logical: [i64; 2],
    own_logical: [bool; 2],
}

/// From which byte of the file a name stands for a value, for one that may be a function, and for one
/// that is changed, as by names(x) <- v. That leaves a function one and a constant one.
#[derive(Clone, Copy)]
struct Bound {
    value: usize,
    function: usize,
    changed: usize,
}

impl Bound {
    /// Whether the scope gives the name a value before it changes that.
    fn is_given(&self) -> bool {
        self.value < self.changed
    }
}

const NEVER: usize = usize::MAX;
/// After everything in a file.
const LAST: usize = NEVER - 1;

/// The names of one function, or of the top level of a file, and what waits for them to be known.
#[derive(Default)]
struct Scope<'t> {
    bound: HashMap<&'t str, Bound>,
    /// The functions called in it, and where.
    calls: Vec<(Cow<'t, str>, usize)>,
    /// The functions called in the functions inside it, and how often. They run later, so where the
    /// scope defines a name does not matter to them.
    inner: HashMap<Cow<'t, str>, i64>,
    /// The names the functions inside it assign to by `<<-`, and whether that only changes a value.
    outward: Vec<(&'t str, bool)>,
    /// Where T and F are used as values in it, and how often in the functions inside it.
    logical: Vec<(usize, usize)>,
    inner_logical: [i64; 2],
    is_function: bool,
    /// Where the arguments of the function end. What a default calls is looked up when the function has
    /// begun, and may be what its body defines.
    defaults_end: usize,
}

/// The names of TRUE and FALSE that can stand for something else.
const LOGICAL: [&str; 2] = ["T", "F"];

impl<'t> Scope<'t> {
    fn bind(&mut self, name: &'t str, at: usize, may_be_function: bool) {
        let bound = self.bound(name);
        bound.value = bound.value.min(at);
        if may_be_function {
            bound.function = bound.function.min(at);
        }
    }

    /// Changes the value of a name, which may be one from outside the scope.
    fn change(&mut self, name: &'t str, at: usize) {
        let bound = self.bound(name);
        bound.value = bound.value.min(at);
        bound.changed = bound.changed.min(at);
    }

    fn bound(&mut self, name: &'t str) -> &mut Bound {
        self.bound.entry(name).or_insert(Bound { value: NEVER, function: NEVER, changed: NEVER })
    }

    /// Leaves in `inner` and `inner_logical` every use of a name in the scope that is not one of its own,
    /// and in `outward` every name it does not have.
    fn settle(&mut self) {
        let Scope { bound, calls, inner, outward, defaults_end, .. } = self;
        // What is changed and was given nothing here is a copy of something from outside.
        for bound in bound.values_mut().filter(|bound| !bound.is_given()) {
            bound.function = bound.function.min(bound.changed);
        }
        outward.retain(|(name, is_change)| match bound.get_mut(name) {
            Some(bound) => {
                if !is_change {
                    bound.function = 0;
                }
                false
            }
            None => true,
        });
        for (name, bound) in bound.iter() {
            if bound.function < NEVER {
                inner.remove(*name);
            }
        }
        for (name, at) in calls.drain(..) {
            let at = if at < *defaults_end { LAST } else { at };
            if bound.get(&*name).is_none_or(|bound| bound.function > at) {
                *inner.entry(name).or_default() += 1;
            }
        }
        for (i, name) in LOGICAL.iter().enumerate() {
            if self.bound.contains_key(name) {
                self.inner_logical[i] = 0;
            }
        }
        for &(i, at) in &self.logical {
            let is_own = self.bound.get(LOGICAL[i]).is_some_and(|bound| bound.value <= at);
            self.inner_logical[i] += i64::from(!is_own);
        }
    }
}

/// What the walk does next.
enum Step<'t> {
    /// Look at a part of the code. R evaluates `g(f(x)) <- v` as calls of f, `g<-` and `f<-`, so each part
    /// goes with whether its value is taken and whether it is assigned to. In a formula or in quoted code
    /// a name is a `symbol`.
    Look { node: Node<'t>, taken: bool, assigned: bool, symbol: bool },
    /// Close the innermost scope.
    Close,
}

/// One file, and the scopes open where the walk is in it. The first is the top level.
struct File<'t> {
    src: &'t str,
    scopes: Vec<Scope<'t>>,
    /// How many of the scopes are functions.
    functions: usize,
}

impl<'t> File<'t> {
    fn scope(&mut self) -> &mut Scope<'t> {
        self.scopes.last_mut().expect("the top level is open to the end")
    }

    fn name(&self, n: Node<'t>) -> &'t str {
        unquoted(&self.src[n.byte_range()])
    }

    /// Closes the innermost scope. What it has no name for is the matter of the one around it.
    fn close(&mut self) {
        let mut closed = self.scopes.pop().expect("a scope is open");
        self.functions -= usize::from(closed.is_function);
        closed.settle();
        let around = self.scope();
        // The larger of the two takes the other, so that deep code takes no longer.
        if closed.inner.len() > around.inner.len() {
            std::mem::swap(&mut closed.inner, &mut around.inner);
        }
        for (name, n) in closed.inner {
            *around.inner.entry(name).or_default() += n;
        }
        around.outward.append(&mut closed.outward);
        for (sum, n) in around.inner_logical.iter_mut().zip(closed.inner_logical) {
            *sum += n;
        }
    }
}

impl RCode {
    /// Adds the code of one file of `package`. `on_call` is told the name of the function in each call,
    /// whichever package it is of.
    pub fn add(&mut self, tree: &Tree, src: &str, package: &str, imports: &Imports, on_call: &mut dyn FnMut(&str)) {
        let mut file = File { src, scopes: vec![Scope::default()], functions: 0 };
        let mut steps = vec![Step::Look { node: tree.root_node(), taken: true, assigned: false, symbol: false }];
        // The left side of the pipe whose right side comes next.
        let mut piped = None;
        // The lists of methods in the calls of setRefClass() around.
        let mut methods = Vec::new();
        let mut c = tree.walk();
        let imports_syntax = imports.have_syntax();
        while let Some(step) = steps.pop() {
            let Step::Look { node: n, taken, assigned, mut symbol } = step else {
                file.close();
                continue;
            };
            let kind = n.kind();
            let piped_in = piped.take();
            if let Some(name) = called_name(&n, src.as_bytes()) {
                // The package's own `+`, or that of base, does not count. One that is imported does.
                if imports_syntax || !is_syntax(name) {
                    self.count(n, name, taken, assigned, package, imports, &mut file);
                }
                if kind == "call" {
                    on_call(name);
                }
            }
            match kind {
                "function_definition" => {
                    let defaults_end = n.child_by_field_name("parameters").map_or(0, |parameters| parameters.end_byte());
                    file.scopes.push(Scope { is_function: true, defaults_end, ..Default::default() });
                    file.functions += 1;
                    steps.push(Step::Close);
                }
                "parameter" => {
                    if let Some(name) = n.child_by_field_name("name").map(|v| file.name(v)) {
                        file.scope().bind(name, 0, true);
                    }
                }
                "for_statement" => {
                    if let (Some(variable), Some(sequence)) = (n.child_by_field_name("variable"), n.child_by_field_name("sequence")) {
                        let name = file.name(variable);
                        file.scope().bind(name, sequence.end_byte(), may_hold_function(sequence, src));
                    }
                }
                "call" => {
                    let call = Call { node: n, piped: piped_in };
                    self.patterns.see_call(call, src, file.functions > 0);
                    symbol |= call.is(src, "base", &["quote", "bquote", "substitute", "expression"]);
                    if self.assign_by_name(call, &mut file) {
                        file.scopes.push(Scope::default());
                        steps.push(Step::Close);
                    } else if let Some(i) = methods.iter().position(|list| *list == n) {
                        methods.swap_remove(i);
                        // The functions in the list find each other. What is called to make it does not.
                        let mut class = Scope::default();
                        call.given(src).into_iter().filter_map(|(name, _)| name).for_each(|name| class.bind(name, LAST, true));
                        file.scopes.push(class);
                        steps.push(Step::Close);
                    }
                    if call.is(src, "methods", &["setRefClass"]) {
                        let place = ["Class", "fields", "contains", "methods", "where", "inheritPackage"];
                        if let Argument::Given(given) = call.argument(src, &place, "methods") {
                            methods.extend(Call::of(given).filter(|list| list.is(src, "base", &["list"])).map(|list| list.node));
                        }
                    }
                }
                "binary_operator" => {
                    self.assign(n, &mut file);
                    self.patterns.see_operator(n, src);
                    piped = n.child_by_field_name("lhs").filter(|_| operator(n) == "|>");
                    symbol |= operator(n) == "~";
                }
                "unary_operator" => symbol |= operator(n) == "~",
                "if_statement" | "while_statement" => self.patterns.see_condition(n),
                "string" if !assigned => self.patterns.see_string(n, src),
                "identifier" if !assigned && !symbol => {
                    if let Some(i) = LOGICAL.iter().position(|name| *name == file.name(n)) {
                        file.scope().logical.push((i, n.start_byte()));
                    }
                }
                _ => {}
            }
            let target = assigned_part(n, assigned, src.as_bytes());
            if kind == "namespace_operator" {
                continue;
            }
            // In `y ~ s(x, fx = T)` the T is a value.
            let is_value = |child: Node| child.kind() == "identifier" && kind == "argument" && n.child_by_field_name("name").is_some();
            let has_names = matches!(kind, "argument" | "parameter" | "for_statement" | "extract_operator" | "call" | "subset" | "subset2");
            c.reset(n);
            let mut more = c.goto_first_child();
            while more {
                let child = c.node();
                if child.is_named() && !(has_names && is_only_a_name(kind, c.field_name(), child)) {
                    let is_target = target == Some(child);
                    let symbol = symbol && !is_value(child);
                    steps.push(Step::Look { node: child, taken: assigned || !is_target, assigned: is_target, symbol });
                }
                more = c.goto_next_sibling();
            }
        }
        let mut top = file.scopes.pop().expect("the top level");
        top.settle();
        for (name, n) in top.inner {
            *self.by_name.entry(name.into_owned()).or_default() += n;
        }
        for (name, bound) in &top.bound {
            if bound.function < bound.changed || bound.is_given() && bound.function < NEVER {
                self.own.insert(name.to_string());
            } else if bound.changed < NEVER && !bound.is_given() {
                self.changed.insert(name.to_string());
            }
            if bound.is_given() {
                self.given.insert(name.to_string());
            }
        }
        self.outward.extend(top.outward.into_iter().map(|(name, is_change)| (name.to_string(), is_change)));
        for (i, name) in LOGICAL.iter().enumerate() {
            self.logical[i] += top.inner_logical[i];
            self.own_logical[i] |= top.bound.contains_key(name);
        }
    }

    /// Whether the code defines a function of this name in the namespace, or may.
    pub fn defines(&self, name: &str) -> bool {
        let is_given = self.given.contains(name);
        self.own.contains(name) || !is_given && self.changed.contains(name) || is_given && self.assigns_outside(name, false)
    }

    /// Whether it may make a function of this name somewhere else, where R looks last.
    pub fn makes(&self, name: &str) -> bool {
        self.made.contains(name) || !self.given.contains(name) && [false, true].iter().any(|&is_change| self.assigns_outside(name, is_change))
    }

    fn assigns_outside(&self, name: &str, is_change: bool) -> bool {
        self.outward.contains(&(name.to_string(), is_change))
    }

    /// How often T and F are used as values, where the code does not say what they are.
    pub fn bare_t_f(&self) -> i64 {
        self.logical.iter().zip(self.own_logical).map(|(n, is_own)| if is_own { 0 } else { *n }).sum()
    }

    /// Counts the function `name` that evaluating `n` calls.
    #[allow(clippy::too_many_arguments)]
    fn count<'t>(
        &mut self, n: Node<'t>, name: &'t str, taken: bool, assigned: bool, package: &str, imports: &Imports, file: &mut File<'t>,
    ) {
        let of = called_package(&n, file.src.as_bytes());
        if of == Some(package) {
            return;
        }
        let replacement = assigned.then(|| Cow::Owned(format!("{name}<-")));
        for name in replacement.into_iter().chain(taken.then_some(Cow::Borrowed(name))) {
            if let Some(of) = of {
                let functions = self.by_package.entry(of.to_string()).or_default();
                *functions.entry(name.into_owned()).or_default() += 1;
            } else if !is_syntax(&name) || imports.has(&name) {
                file.scope().calls.push((name, n.start_byte()));
            }
        }
    }

    /// Gives a name to what `n` assigns, if it is an assignment.
    fn assign<'t>(&mut self, n: Node<'t>, file: &mut File<'t>) {
        let bytes = file.src.as_bytes();
        let Some((target, value)) = assignment(n, bytes) else { return };
        // names(x[1]) <- v changes the value of x. After f(x) <- v that may be a function, and after
        // x[1] <- v it is none.
        let mut variable = target;
        let mut only_calls = true;
        while let Some(part) = assigned_part(variable, true, bytes) {
            only_calls &= matches!(variable.kind(), "call" | "arguments" | "argument");
            variable = part;
        }
        if !(variable.kind() == "identifier" || variable == target && variable.kind() == "string") {
            return;
        }
        let name = file.name(variable);
        let is_change = variable != target && only_calls;
        let may_be_function = if variable == target { may_be_function(value, file.src) } else { only_calls };
        if matches!(operator(n), "<<-" | "->>") {
            if may_be_function {
                self.assign_outside(name, is_change, file);
            }
        } else if is_change {
            // names(x) <- x <- v changes x after it is given v.
            file.scope().change(name, n.end_byte() + 1);
        } else {
            file.scope().bind(name, n.end_byte(), may_be_function);
        }
    }

    /// Gives a name to a value that is assigned from inside a function to what is around it.
    fn assign_outside<'t>(&mut self, name: &'t str, is_change: bool, file: &mut File<'t>) {
        match file.scopes.len().checked_sub(2) {
            Some(around) => file.scopes[around].outward.push((name, is_change)),
            None => {
                self.made.insert(name.to_string());
            }
        }
    }

    /// Does what `assign` does for the functions that give a name to something. True when the call is
    /// one of local(), whose code has names of its own.
    fn assign_by_name<'t>(&mut self, call: Call<'t>, file: &mut File<'t>) -> bool {
        let src = file.src;
        let place = if call.is(src, "base", &["assign"]) {
            ["x", "value", "pos", "envir", "inherits", "immediate"].as_slice()
        } else if call.is(src, "base", &["delayedAssign"]) {
            ["x", "value", "eval.env", "assign.env"].as_slice()
        } else {
            if call.is(src, "methods", &["setGeneric"]) {
                self.own.extend(text_of(call.argument(src, &["name", "def"], "name"), src).map(str::to_string));
            }
            return call.is(src, "base", &["local"]);
        };
        let value = |name| call.argument(src, place, name);
        let Some(name) = text_of(value("x"), src) else { return false };
        let may_be_function = !matches!(value("value"), Argument::Given(n) if !may_be_function(n, src));
        let is_here = ["pos", "envir", "assign.env"].iter().all(|place| value(place) == Argument::Missing);
        if is_here {
            file.scope().bind(name, call.node.end_byte(), may_be_function);
        } else if may_be_function {
            self.made.insert(name.to_string());
        }
        false
    }
}

/// Whether the code around `n` has it as a name, and not as something to evaluate.
fn is_only_a_name(parent: &str, field: Option<&str>, n: Node) -> bool {
    match (parent, field) {
        ("argument" | "parameter", Some("name")) | ("for_statement", Some("variable")) | ("extract_operator", Some("rhs")) => true,
        ("call", Some("function")) => matches!(n.kind(), "identifier" | "string" | "namespace_operator"),
        // T$x and T[1] take a part of something that is not TRUE.
        ("extract_operator", _) | ("subset" | "subset2", Some("function")) => n.kind() == "identifier",
        _ => false,
    }
}

/// What these functions give is no function.
const GIVE_NO_FUNCTION: [&str; 12] = [
    "c", "list", "paste", "paste0", "data.frame", "matrix", "character", "numeric", "logical", "integer", "vector", "new.env",
];

/// Whether what `n` gives may be a function. False only where the code shows that it is none: a constant,
/// a formula, a part taken with `[`, what arithmetic, a comparison or logic makes, and what a function
/// gives that never gives one. In !!x, rlang puts what x holds.
fn may_be_function(n: Node, src: &str) -> bool {
    let mut n = inside(n);
    // The value of a <- b <- 1 is the last one. A chain is looked along from each of its assignments, so
    // only so far.
    for _ in 0..100 {
        let Some((_, value)) = assignment(n, src.as_bytes()) else { break };
        n = inside(value);
    }
    if let Some(call) = Call::of(n) {
        return !call.is(src, "base", &GIVE_NO_FUNCTION);
    }
    match n.kind() {
        "true" | "false" | "null" | "na" | "inf" | "nan" | "integer" | "float" | "complex" | "string" | "subset" => false,
        "unary_operator" | "binary_operator" => {
            let name = |n: Node| called_name(&n, src.as_bytes());
            let is_injected = name(n) == Some("!") && n.child_by_field_name("rhs").and_then(name) == Some("!");
            is_injected || !name(n).is_some_and(is_syntax)
        }
        _ => true,
    }
}

/// Whether a loop over what `n` gives may give its variable a function.
fn may_hold_function(n: Node, src: &str) -> bool {
    let mut parts = vec![n];
    while let Some(n) = parts.pop() {
        let n = inside(n);
        match Call::of(n) {
            Some(call) if call.is(src, "base", &["c", "list"]) => {
                let values = call.given(src).into_iter().filter_map(|(_, value)| value);
                let first = parts.len();
                parts.extend(values);
                if parts[first..].iter().any(|value| may_be_function(*value, src)) {
                    return true;
                }
            }
            Some(call) if call.is(src, "base", &["seq_len", "seq_along"]) => {}
            _ if n.kind() == "subset" || may_be_function(n, src) => return true,
            _ => {}
        }
    }
    false
}
