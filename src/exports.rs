// What a NAMESPACE exports, decided as loadNamespace() decides it in R 4.6.2
// (src/library/base/R/namespace.R).

use std::collections::{BTreeSet, HashSet};
use tree_sitter::Node;

/// Names loadNamespace() takes out of the exports however they got there: its `stoplist`.
const NEVER_EXPORTED: [&str; 10] = [
    ".__NAMESPACE__.", ".__S3MethodsTable__.", ".packageName", ".First.lib", ".onLoad", ".onAttach", ".conflicts.OK",
    ".noGenerics", ".__global__", ".__suppressForeign__",
];

/// Whether a package exports a name it defines.
pub struct ExportRule<'a> {
    named: HashSet<&'a str>,
    has_patterns: bool,
    patterns: Vec<regex::Regex>,
    /// A pattern could not be read, so a name nothing else settles may be exported or not.
    unread: bool,
}

impl<'a> ExportRule<'a> {
    /// `named` is what export() lists. `patterns` is every exportPattern() argument, None where
    /// the string R makes of it is not known.
    pub fn new(named: &'a [String], patterns: &[Option<String>]) -> ExportRule<'a> {
        // U+FFFD stands for a letter whose encoding is not known, so what it matches isn't either.
        let known = patterns.iter().flatten().filter(|p| !p.contains(char::REPLACEMENT_CHARACTER));
        let read: Vec<regex::Regex> = known.filter_map(|p| crate::tre::compile(p)).collect();
        ExportRule {
            named: named.iter().map(String::as_str).collect(),
            has_patterns: !patterns.is_empty(),
            unread: read.len() < patterns.len(),
            patterns: read,
        }
    }

    /// None when only a pattern that could not be read might match `name`.
    pub fn exports(&self, name: &str) -> Option<bool> {
        // Without a pattern a stop-listed name in export() still counts, as it did before 0.5.3.
        if self.has_patterns && NEVER_EXPORTED.contains(&name) {
            Some(false)
        } else if self.names(name) || self.patterns.iter().any(|p| p.is_match(name)) {
            Some(true)
        } else if self.unread {
            None
        } else {
            Some(false)
        }
    }

    /// What the package exports: each name in export(), and each name it defines that a pattern
    /// adds. None when that is not known of one of them.
    pub fn exported(&self, named: &[String], defined: &BTreeSet<String>) -> Option<Vec<String>> {
        let mut out = Vec::new();
        for name in named.iter().chain(defined.iter().filter(|n| !self.names(n))) {
            if self.exports(name)? {
                out.push(name.clone());
            }
        }
        Some(out)
    }

    /// Whether the package has an exportPattern() with an argument.
    pub fn has_patterns(&self) -> bool {
        self.has_patterns
    }

    /// Whether export() lists `name`.
    pub fn names(&self, name: &str) -> bool {
        self.named.contains(name)
    }
}

/// How many of `answers` are yes, or None when one of them is not known.
pub fn count(answers: impl IntoIterator<Item = Option<bool>>) -> Option<i64> {
    answers.into_iter().try_fold(0, |n, a| Some(n + a? as i64))
}

/// The strings as.character() makes of a directive's arguments. None for an argument that is
/// neither a string nor a name, and for one R stops at.
pub fn argument_strings(arguments: Node, src: &str) -> Vec<Option<String>> {
    let mut c = arguments.walk();
    arguments
        .children(&mut c)
        .filter(|n| n.kind() == "argument")
        .map(|arg| name_in(arg.child_by_field_name("value")?, src).filter(|s| !s.is_empty()))
        .collect()
}

/// The names export() lists, without the quotes or backticks around them. An argument that is
/// not one name, such as `new = old`, is its source text.
pub fn export_names(arguments: Node, src: &str) -> Vec<String> {
    let mut c = arguments.walk();
    arguments
        .children(&mut c)
        .filter(|n| n.kind() == "argument")
        .filter_map(|arg| {
            let value = arg.child_by_field_name("value").filter(|_| arg.child_by_field_name("name").is_none());
            let text = arg.utf8_text(src.as_bytes()).ok()?.trim().trim_matches('"');
            Some(value.and_then(|v| name_in(v, src)).unwrap_or_else(|| text.to_string()))
        })
        .filter(|s| !s.is_empty())
        .collect()
}

/// What a string literal holds, or the name of a symbol. None for anything else.
pub fn name_in(value: Node, src: &str) -> Option<String> {
    match value.kind() {
        "string" => string_value(value, src),
        "identifier" => value.utf8_text(src.as_bytes()).ok().map(|s| s.trim_matches('`').to_string()),
        _ => None,
    }
}

/// What a string literal holds, its escapes decoded. None when R would not read it.
fn string_value(string: Node, src: &str) -> Option<String> {
    let bytes = src.as_bytes();
    let Some(content) = string.child_by_field_name("content") else { return Some(String::new()) };
    let raw = string.child_by_field_name("open")?.utf8_text(bytes).ok()?.starts_with(['r', 'R']);
    if raw {
        return content.utf8_text(bytes).ok().map(str::to_string);
    }
    let mut out = String::new();
    let mut at = content.start_byte();
    let mut c = content.walk();
    for esc in content.children(&mut c).filter(|n| n.kind() == "escape_sequence") {
        out += &src[at..esc.start_byte()];
        out.push(unescape(esc.utf8_text(bytes).ok()?.strip_prefix('\\')?)?);
        at = esc.end_byte();
    }
    out += &src[at..content.end_byte()];
    Some(out)
}

/// The character an escape stands for, from after its backslash (StringValue() in R's gram.y).
fn unescape(esc: &str) -> Option<char> {
    let first = esc.chars().next()?;
    let code = match first {
        '0'..='7' => u32::from_str_radix(esc, 8).ok()?,
        'x' | 'u' | 'U' => u32::from_str_radix(esc[1..].trim_matches(['{', '}']), 16).ok()?,
        'a' => 0x07,
        'b' => 0x08,
        'f' => 0x0C,
        'n' => 0x0A,
        'r' => 0x0D,
        't' => 0x09,
        'v' => 0x0B,
        '\\' | '"' | '\'' | '`' | ' ' | '\n' => first as u32,
        _ => return None,
    };
    char::from_u32(code).filter(|c| *c != '\0')
}
