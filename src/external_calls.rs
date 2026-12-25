// Whose the functions are that the R code calls, as R looks a name up from inside a package
// (R 4.6.2): its own, then what it imports, then base, then the packages that are attached.

use crate::exports::name_in;
use crate::r_code::RCode;
use serde_json::json;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::LazyLock;
use tree_sitter::Node;

/// The functions each of R's own packages has for others, by package. All that base has count.
static R_FUNCTIONS: LazyLock<HashMap<&str, HashSet<&str>>> = LazyLock::new(|| {
    let mut functions: HashMap<&str, HashSet<&str>> = HashMap::from([("datasets", HashSet::new())]);
    let lines = include_str!("r_functions.txt").lines().filter(|l| !l.starts_with("# "));
    for (package, name) in lines.filter_map(|l| l.split_once(' ')) {
        functions.entry(package).or_default().insert(name);
    }
    functions
});

/// The packages R attaches when it starts, in the order it looks through them.
const ATTACHED: [&str; 6] = ["stats", "graphics", "grDevices", "utils", "datasets", "methods"];

/// Whether `name` is R's syntax, or an operator of base for arithmetic, comparison, logic, sequences,
/// formulas or taking a part of something. These are not counted as calls of base.
pub fn is_syntax(name: &str) -> bool {
    matches!(
        name,
        "if" | "{" | "(" | "<-" | "<<-" | "=" | "function" | "for" | "while" | "repeat" | "break" | "next" | "return"
            | "+" | "-" | "*" | "/" | "^" | "%%" | "%/%" | "<" | ">" | "<=" | ">=" | "==" | "!=" | "!" | "&" | "&&" | "|" | "||"
            | ":" | "~" | "[" | "[[" | "$" | "@" | "[<-" | "[[<-" | "$<-" | "@<-" | "::" | ":::"
    )
}

/// What NAMESPACE takes from other packages.
#[derive(Default)]
pub struct Imports {
    /// Each function imported by name: the package it is of and its name there, under its name here.
    functions: HashMap<String, (String, String)>,
    /// The packages of import(). An argument that is no name is an empty one.
    whole: Vec<String>,
}

impl Imports {
    /// Adds one importFrom(package, name, here = name). The calls come from the last one up, since
    /// R keeps the last import of a name.
    pub fn add_from(&mut self, arguments: Node, src: &str) {
        let mut given = arguments_of(arguments, src).into_iter();
        let Some((_, Some(package))) = given.next() else { return };
        for (here, name) in given {
            if let Some(name) = name {
                self.functions.entry(here.unwrap_or_else(|| name.clone())).or_insert((package.clone(), name));
            }
        }
    }

    /// Adds one import(package, ...). These come from the last one up too.
    pub fn add_whole(&mut self, arguments: Node, src: &str) {
        let given = arguments_of(arguments, src).into_iter().filter(|(name, _)| name.as_deref() != Some("except"));
        self.whole.extend(given.rev().map(|(_, package)| package.unwrap_or_default()));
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

/// The arguments of a directive as names, each with the name it is given.
fn arguments_of(arguments: Node, src: &str) -> Vec<(Option<String>, Option<String>)> {
    let mut c = arguments.walk();
    let part = |argument: Node, field| argument.child_by_field_name(field).and_then(|n| name_in(n, src)).filter(|s| !s.is_empty());
    arguments.children_by_field_name("argument", &mut c).map(|a| (part(a, "name"), part(a, "value"))).collect()
}

/// Whose a function is.
enum Owner<'a> {
    /// The package's own.
    Own,
    /// Of this package, under this name there.
    Of(&'a str, &'a str),
    /// Not known. It may be the one of this package that R has attached.
    Unknown(Option<&'a str>),
}

/// How often the package calls the functions of others.
#[derive(Default)]
pub struct ExternalCalls {
    packages: BTreeMap<String, BTreeMap<String, i64>>,
    /// Calls of a name that is found nowhere.
    not_found: BTreeMap<String, i64>,
    /// Calls of a name of a package that is attached, which another one may have too: its package first.
    may_be_masked: BTreeMap<String, (String, i64)>,
}

impl ExternalCalls {
    /// `depends` is what Depends in DESCRIPTION names, and `exports` what export() in NAMESPACE does.
    pub fn new(code: &RCode, package: &str, imports: &Imports, depends: &[String], exports: &[String]) -> ExternalCalls {
        let is_known = |p: &&str| R_FUNCTIONS.contains_key(*p);
        let whole: Vec<&str> = imports.whole.iter().map(String::as_str).collect();
        let all_known = whole.iter().all(is_known);
        // Depends attaches a package before those R starts with.
        let depends: Vec<&str> = depends.iter().map(String::as_str).filter(|p| !ATTACHED.contains(p)).collect();
        let sure = all_known && depends.iter().all(is_known);
        let attached: Vec<&str> = depends.into_iter().filter(is_known).chain(ATTACHED).collect();
        // What is exported and neither defined nor imported by name is made in a way the code does not
        // show, unless a package imported whole has it.
        let exports: HashSet<&str> = exports.iter().map(String::as_str).filter(|_| all_known).collect();

        let owner = |name| -> Owner {
            let has = |p: &str| R_FUNCTIONS[p].contains(name);
            if code.own.contains(name) {
                Owner::Own
            } else if let Some((package, there)) = imports.functions.get(name) {
                Owner::Of(package, there)
            } else if let Some(p) = whole.iter().find(|p| is_known(p) && has(p)) {
                Owner::Of(p, name)
            } else if exports.contains(name) {
                Owner::Own
            } else if has("base") {
                Owner::Of("base", name)
            } else if code.made.contains(name) {
                Owner::Own
            } else {
                match attached.iter().find(|p| has(p)) {
                    Some(p) if sure => Owner::Of(p, name),
                    p => Owner::Unknown(p.copied()),
                }
            }
        };

        let mut calls = ExternalCalls { packages: code.by_package.clone(), ..Default::default() };
        for (name, &n) in &code.by_name {
            match owner(name.as_str()) {
                Owner::Own => {}
                Owner::Of(package, there) => {
                    *calls.packages.entry(package.to_string()).or_default().entry(there.to_string()).or_default() += n;
                }
                Owner::Unknown(None) => {
                    calls.not_found.insert(name.clone(), n);
                }
                Owner::Unknown(Some(package)) => {
                    calls.may_be_masked.insert(name.clone(), (package.to_string(), n));
                }
            }
        }
        // R's own packages have functions that are not in their R code.
        calls.packages.remove(package);
        if let Some(base) = calls.packages.get_mut("base") {
            base.retain(|name, _| !is_syntax(name));
        }
        calls.packages.retain(|_, functions| !functions.is_empty());
        calls
    }

    /// How many packages are called.
    pub fn n_packages(&self) -> i64 {
        self.packages.len() as i64
    }

    /// How many calls there are, those of a package that is not known among them.
    pub fn n_calls(&self) -> i64 {
        self.packages.values().flat_map(BTreeMap::values).sum::<i64>() + self.n_unknown()
    }

    /// How many calls are of a package that is not known.
    pub fn n_unknown(&self) -> i64 {
        self.n_not_found() + self.n_may_be_masked()
    }

    fn n_not_found(&self) -> i64 {
        self.not_found.values().sum()
    }

    fn n_may_be_masked(&self) -> i64 {
        self.may_be_masked.values().map(|(_, n)| n).sum()
    }

    /// One record for each package in the order of their names, then one for what is not known.
    pub fn records(&self) -> Vec<serde_json::Value> {
        let known = self.packages.iter().map(|(package, functions)| {
            json!({
                "rec": "external_call", "package": package, "calls": functions.values().sum::<i64>(),
                "functions": functions,
            })
        });
        let mut records: Vec<_> = known.collect();
        if self.n_unknown() > 0 {
            let masked = self.may_be_masked.iter().map(|(name, (_, n))| (name, n));
            let could_be = self.may_be_masked.iter().map(|(name, (package, _))| (name, package));
            records.push(json!({
                "rec": "external_call", "package": null, "calls": self.n_unknown(),
                "functions": self.not_found.iter().chain(masked).collect::<BTreeMap<_, _>>(),
                "reasons": {"not_found": self.n_not_found(), "may_be_masked": self.n_may_be_masked()},
                "could_be": could_be.collect::<BTreeMap<_, _>>(),
            }));
        }
        records
    }
}
