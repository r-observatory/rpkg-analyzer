// What NAMESPACE imports, as the R the lists of names are of would on 64-bit Linux.

use crate::exports::name_in;
use crate::r_condition;
use crate::r_functions::{PRIMITIVE, R_FUNCTIONS, is_syntax};
use std::collections::{HashMap, HashSet};
use tree_sitter::Node;

/// The imports in the order R makes them. It keeps the last import of a name.
#[derive(Default)]
pub struct Imports {
    /// Each function imported by name, under its name here.
    functions: HashMap<String, Import>,
    /// The packages imported whole.
    whole: Vec<Whole>,
}

struct Import {
    package: String,
    /// The name it has there.
    name: String,
    /// How many imports of whole packages come before it.
    after: usize,
}

struct Whole {
    /// Empty where the code gives no name.
    package: String,
    except: HashSet<String>,
}

impl Imports {
    /// Reads the directives. Of an if () only the branch R takes counts, and both where that is not known.
    pub fn read(root: Node, src: &str) -> Imports {
        let mut imports = Imports::default();
        let mut methods = Vec::new();
        let mut parts = vec![root];
        while let Some(n) = parts.pop() {
            if n.kind() == "if_statement" {
                let condition = n.child_by_field_name("condition");
                if let Some(holds) = condition.and_then(|condition| r_condition::holds(condition, src)) {
                    parts.extend(n.child_by_field_name(if holds { "consequence" } else { "alternative" }));
                    continue;
                }
            }
            if let (Some(directive), Some(arguments)) = (n.child_by_field_name("function"), n.child_by_field_name("arguments")) {
                match &src[directive.byte_range()] {
                    "importFrom" => imports.add_functions(arguments, src, |_| true),
                    "importMethodsFrom" => methods.push(arguments),
                    "import" => imports.add_packages(arguments, src),
                    _ => {}
                }
            }
            let mut c = n.walk();
            let first = parts.len();
            parts.extend(n.children(&mut c));
            parts[first..].reverse();
        }
        // R imports methods after everything else. With those of a primitive comes no function.
        for arguments in methods {
            imports.add_functions(arguments, src, |name| !PRIMITIVE.contains(name));
        }
        imports
    }

    /// Adds one importFrom(package, name, here = name), or importMethodsFrom().
    fn add_functions(&mut self, arguments: Node, src: &str, is_function: impl Fn(&str) -> bool) {
        let mut given = arguments_of(arguments, src).into_iter();
        let Some((_, Some(package))) = given.next() else { return };
        for (here, name) in given {
            if let Some(name) = name.filter(|name| is_function(name)) {
                let here = here.unwrap_or_else(|| name.clone());
                self.functions.insert(here, Import { package: package.clone(), name, after: self.whole.len() });
            }
        }
    }

    /// Adds one import(package, ..., except = c(name, ...)). The names are left out of each package.
    fn add_packages(&mut self, arguments: Node, src: &str) {
        let mut c = arguments.walk();
        let except = arguments.children_by_field_name("argument", &mut c).find(|a| part(*a, "name", src).as_deref() == Some("except"));
        let except: HashSet<String> = match except.and_then(|a| a.child_by_field_name("value")) {
            Some(value) => match value.child_by_field_name("arguments") {
                Some(names) => arguments_of(names, src).into_iter().filter_map(|(_, name)| name).collect(),
                None => name_in(value, src).into_iter().collect(),
            },
            None => HashSet::new(),
        };
        let packages = arguments_of(arguments, src).into_iter().filter(|(name, _)| name.as_deref() != Some("except"));
        self.whole.extend(packages.map(|(_, package)| Whole { package: package.unwrap_or_default(), except: except.clone() }));
    }

    /// The package that `name` is imported from and its name there, and whether a package whose names are
    /// not known may give another function of that name, which R would keep.
    pub fn find<'a>(&'a self, name: &'a str) -> (Option<(&'a str, &'a str)>, bool) {
        let by_name = self.functions.get(name);
        let mut is_open = false;
        for whole in self.whole[by_name.map_or(0, |import| import.after)..].iter().rev().filter(|whole| !whole.except.contains(name)) {
            match R_FUNCTIONS.get(whole.package.as_str()) {
                Some(functions) if functions.contains(name) => return (Some((&whole.package, name)), is_open),
                Some(_) => {}
                None => is_open = true,
            }
        }
        (by_name.map(|import| (import.package.as_str(), import.name.as_str())), is_open)
    }

    /// Whether a function is imported by name and called `name` here.
    pub fn has(&self, name: &str) -> bool {
        self.functions.contains_key(name)
    }

    /// Whether a function with the name of R's syntax is, such as the `+` of another package.
    pub fn have_syntax(&self) -> bool {
        self.functions.keys().any(|name| is_syntax(name))
    }
}

/// The name of an argument, or its value where that is a name.
fn part(argument: Node, field: &str, src: &str) -> Option<String> {
    argument.child_by_field_name(field).and_then(|n| name_in(n, src)).filter(|s| !s.is_empty())
}

/// The arguments of a directive as names, each with the name it is given.
fn arguments_of(arguments: Node, src: &str) -> Vec<(Option<String>, Option<String>)> {
    let mut c = arguments.walk();
    arguments.children_by_field_name("argument", &mut c).map(|a| (part(a, "name", src), part(a, "value", src))).collect()
}
