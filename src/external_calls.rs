// Whose the functions are that the R code calls, as R looks a name up from inside a package
// (R 4.6.2): its own, then what it imports, then base, then the packages that are attached.

use crate::imports::Imports;
use crate::r_code::RCode;
use crate::r_functions::{NEW_IN_BASE, R_FUNCTIONS, is_syntax};
use serde_json::json;
use std::collections::{BTreeMap, HashSet};

/// The packages R attaches when it starts, in the order it looks through them.
const ATTACHED: [&str; 6] = ["stats", "graphics", "grDevices", "utils", "datasets", "methods"];

/// Whose a function is.
enum Owner<'a> {
    /// The package's own.
    Own,
    /// Of this package, under this name there.
    Of(&'a str, &'a str),
    /// Not known. It may be the one of this package.
    Unknown(Option<&'a str>),
}

/// How often the package calls the functions of others.
#[derive(Default)]
pub struct ExternalCalls {
    packages: BTreeMap<String, BTreeMap<String, i64>>,
    /// Calls of a name that is found nowhere.
    not_found: BTreeMap<String, i64>,
    /// Calls of a name whose package is known, but which one that R looks at before may have too: its
    /// package first.
    may_be_masked: BTreeMap<String, (String, i64)>,
}

impl ExternalCalls {
    /// `depends` is what Depends in DESCRIPTION names, and `exports` what export() in NAMESPACE does.
    pub fn new(code: &RCode, package: &str, imports: &Imports, depends: &[String], exports: &[String]) -> ExternalCalls {
        let is_known = |p: &&str| R_FUNCTIONS.contains_key(*p);
        // Depends attaches a package before those R starts with.
        let depends: Vec<&str> = depends.iter().map(String::as_str).filter(|p| !ATTACHED.contains(p)).collect();
        let depends_known = depends.iter().all(is_known);
        let attached: Vec<&str> = depends.into_iter().filter(is_known).chain(ATTACHED).collect();
        let exports: HashSet<&str> = exports.iter().map(String::as_str).collect();

        let owner = |name| -> Owner {
            let has = |p: &str| R_FUNCTIONS[p].contains(name);
            // Hardly any package has a setMethod() of its own to export. Only `new` and `show` were found
            // to be another's: rJava and Rcpp have one.
            let is_of_methods = |package: &str| package == "methods" && has("methods") && !matches!(name, "new" | "show");
            if code.defines(name) {
                return Owner::Own;
            }
            let (imported, is_open) = imports.find(name);
            // Whether no package whose names are not known comes before those that are attached.
            let is_sure = !is_open && depends_known;
            if let Some((package, there)) = imported {
                if is_open && !is_of_methods(package) { Owner::Unknown(Some(package)) } else { Owner::Of(package, there) }
            } else if exports.contains(name) && !is_open {
                // Neither defined nor imported by name, so made in a way the code does not show.
                Owner::Own
            } else if has("base") {
                if NEW_IN_BASE.contains(name) && !is_sure { Owner::Unknown(Some("base")) } else { Owner::Of("base", name) }
            } else if code.makes(name) {
                Owner::Own
            } else {
                match attached.iter().find(|p| has(p)) {
                    Some(p) if is_sure || is_of_methods(p) && !exports.contains(name) => Owner::Of(p, name),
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
