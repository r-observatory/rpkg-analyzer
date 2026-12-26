// What a condition in NAMESPACE is for the R the lists of names are of, on 64-bit Linux: those that ask
// for the version of R or for the system. Every other one is not known.

use crate::exports::name_in;
use crate::r_call::{Call, inside, operator};
use crate::r_functions::R_VERSION_STRING;
use std::cmp::Ordering;
use tree_sitter::Node;

enum Value {
    Text(String),
    Number(f64),
    Version(Vec<u64>),
    Logical(bool),
}

use Value::{Logical, Number, Text, Version};

/// Whether the condition holds. None where that is not known.
pub fn holds(condition: Node, src: &str) -> Option<bool> {
    logical(condition, src, 0)
}

/// Conditions nested deeper than this are nobody's.
const DEEPEST: usize = 50;

fn logical(n: Node, src: &str, depth: usize) -> Option<bool> {
    match value(n, src, depth)? {
        Logical(is) => Some(is),
        _ => None,
    }
}

fn value(n: Node, src: &str, depth: usize) -> Option<Value> {
    if depth > DEEPEST {
        return None;
    }
    let n = inside(n);
    let text = |n: Node| &src[n.byte_range()];
    let side = |name| n.child_by_field_name(name);
    match n.kind() {
        "true" => Some(Logical(true)),
        "false" => Some(Logical(false)),
        "string" => name_in(n, src).map(Text),
        "integer" | "float" => text(n).trim_end_matches('L').parse().ok().map(Number),
        "identifier" if text(n) == "R.version.string" => Some(Text(R_VERSION_STRING.to_string())),
        "extract_operator" => part(text(side("lhs")?), &name_in(side("rhs")?, src)?),
        "subset" | "subset2" => {
            let argument = side("arguments")?.child_by_field_name("argument")?;
            part(text(side("function")?), &name_in(argument.child_by_field_name("value").filter(|v| v.kind() == "string")?, src)?)
        }
        "call" => call(Call { node: n, piped: None }, src, depth),
        "unary_operator" if operator(n) == "!" => Some(Logical(!logical(side("rhs")?, src, depth + 1)?)),
        "binary_operator" => {
            let (lhs, rhs) = (side("lhs")?, side("rhs")?);
            // One side can settle it.
            let settled_by = match operator(n) {
                "&&" | "&" => false,
                "||" | "|" => true,
                _ => return compare(operator(n), value(lhs, src, depth + 1)?, value(rhs, src, depth + 1)?).map(Logical),
            };
            match [lhs, rhs].map(|n| logical(n, src, depth + 1)) {
                [Some(a), Some(b)] => Some(Logical(if settled_by { a || b } else { a && b })),
                [a, b] => (a == Some(settled_by) || b == Some(settled_by)).then_some(Logical(settled_by)),
            }
        }
        _ => None,
    }
}

/// The numbers of the version of R.
fn r_version() -> &'static str {
    R_VERSION_STRING.split(' ').nth(2).expect("R version x.y.z")
}

/// What R has under `name` in one of its lists of facts about itself and the system.
fn part(of: &str, name: &str) -> Option<Value> {
    let of: String = of.split_whitespace().collect();
    let (major, minor) = r_version().split_once('.')?;
    let text = match (of.trim_start_matches("base::"), name) {
        ("R.version" | "version" | "R.Version()", "major") => major,
        ("R.version" | "version" | "R.Version()", "minor") => minor,
        ("R.version" | "version" | "R.Version()", "language") => "R",
        ("R.version" | "version" | "R.Version()", "version.string") => &R_VERSION_STRING,
        (".Platform", "OS.type") => "unix",
        ("Sys.info()", "sysname") => "Linux",
        (".Machine", "sizeof.pointer") => return Some(Number(8.0)),
        _ => return None,
    };
    Some(Text(text.to_string()))
}

fn call(call: Call, src: &str, depth: usize) -> Option<Value> {
    let is = |package, names: &[&str]| call.is(src, package, names);
    let given = call.given(src);
    let unnamed: Vec<Node> = given.iter().filter(|(name, _)| name.is_none()).filter_map(|(_, value)| *value).collect();
    let one = || match (given.len(), unnamed.as_slice()) {
        (1, [n]) => value(*n, src, depth + 1),
        _ => None,
    };
    if is("base", &["getRversion"]) {
        version(r_version()).map(Version)
    } else if is("tools", &[".OStype"]) {
        Some(Text("unix".to_string()))
    } else if is("utils", &["packageVersion"]) {
        version(r_version()).filter(|_| matches!(one(), Some(Text(package)) if package == "base")).map(Version)
    } else if is("base", &["package_version", "numeric_version", "R_system_version", "as.package_version", "as.numeric_version"]) {
        as_version(one()?).map(Version)
    } else if is("base", &["as.numeric", "as.integer"]) {
        let number: f64 = as_text(one()?)?.parse().ok()?;
        Some(Number(if is("base", &["as.integer"]) { number.trunc() } else { number }))
    } else if is("base", &["paste", "paste0"]) {
        let between = given.iter().find(|(name, _)| *name == Some("sep"));
        let between = match between {
            Some((_, n)) => as_text(value((*n)?, src, depth + 1)?)?,
            None => if is("base", &["paste"]) { " " } else { "" }.to_string(),
        };
        let parts: Option<Vec<String>> = unnamed.iter().map(|n| as_text(value(*n, src, depth + 1)?)).collect();
        // Another argument, such as collapse, or one that is empty.
        let is_plain = given.iter().all(|(name, value)| value.is_some() && name.is_none_or(|name| name == "sep"));
        parts.filter(|_| is_plain).map(|parts| Text(parts.join(&between)))
    } else {
        None
    }
}

fn version(text: &str) -> Option<Vec<u64>> {
    text.trim().split(['.', '-']).map(|number| number.parse().ok()).collect()
}

fn as_version(value: Value) -> Option<Vec<u64>> {
    match value {
        Version(numbers) => Some(numbers),
        Text(text) => version(&text),
        // R does not take a number for a version.
        Number(_) | Logical(_) => None,
    }
}

fn as_text(value: Value) -> Option<String> {
    match value {
        Text(text) => Some(text),
        Number(number) => Some(number.to_string()),
        Version(_) | Logical(_) => None,
    }
}

/// What a comparison gives. R compares with a version as versions, two numbers as numbers and anything
/// else as text.
fn compare(operator: &str, a: Value, b: Value) -> Option<bool> {
    let order = match (a, b) {
        (Logical(_), _) | (_, Logical(_)) => return None,
        (Number(a), Number(b)) => a.partial_cmp(&b)?,
        (a, b) if matches!(a, Version(_)) || matches!(b, Version(_)) => as_version(a)?.cmp(&as_version(b)?),
        (a, b) => {
            let (a, b) = (as_text(a)?, as_text(b)?);
            // How letters and signs are ordered depends on the language.
            let differ = a.chars().zip(b.chars()).find(|(a, b)| a != b);
            let is_sure = differ.is_none_or(|(a, b)| [a, b].iter().all(|c| c.is_ascii_digit() || *c == '.'));
            if !is_sure && !matches!(operator, "==" | "!=") {
                return None;
            }
            a.cmp(&b)
        }
    };
    match operator {
        "==" => Some(order == Ordering::Equal),
        "!=" => Some(order != Ordering::Equal),
        "<" => Some(order == Ordering::Less),
        "<=" => Some(order != Ordering::Greater),
        ">" => Some(order == Ordering::Greater),
        ">=" => Some(order != Ordering::Less),
        _ => None,
    }
}
