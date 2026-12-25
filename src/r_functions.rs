// The functions of R's own packages, by the lists ci/r-functions.R makes.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

const BASE: &str = include_str!("r_base.txt");

/// The functions each of R's own packages has for others, by package. All that base has count.
pub static R_FUNCTIONS: LazyLock<HashMap<&str, HashSet<&str>>> = LazyLock::new(|| {
    let mut functions: HashMap<&str, HashSet<&str>> = HashMap::from([("datasets", HashSet::new())]);
    let lines = include_str!("r_functions.txt").lines().filter(|l| !l.starts_with("# "));
    for (package, name) in lines.filter_map(|l| l.split_once(' ')) {
        functions.entry(package).or_default().insert(name);
    }
    functions
});

/// The functions of base that are primitive.
pub static PRIMITIVE: LazyLock<HashSet<&str>> = LazyLock::new(|| BASE.lines().filter_map(|l| l.strip_prefix("primitive ")).collect());

/// The functions base has only since R 4.0.0 or later. Other packages had some of them for years.
pub static NEW_IN_BASE: LazyLock<HashSet<&str>> =
    LazyLock::new(|| BASE.lines().filter_map(|l| Some(l.strip_prefix("new ")?.split_once(' ')?.0)).collect());

/// The R the lists are of, as R.version.string has it: "R version 4.6.2 (2026-10-29)".
pub static R_VERSION_STRING: LazyLock<&str> = LazyLock::new(|| {
    let made = BASE.lines().find_map(|l| l.strip_prefix("# Made by ci/r-functions.R with ")?.strip_suffix('.'));
    made.expect("the list says which R it is of")
});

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
