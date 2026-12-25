// The arguments a help page shows in \usage and those it describes in \arguments, as
// tools::checkDocFiles() takes them from the page in R 4.6.2.

use crate::exports::name_in;
use regex::Regex;
use std::collections::BTreeSet;
use std::sync::LazyLock;
use tree_sitter::{Node, Parser};

/// How many arguments \usage shows, and how many of them \arguments does not describe, in the text
/// of a page without comments. None when \usage shows none. `...` does not count.
pub fn shown_and_missing(rd: &str, r: &mut Parser) -> Option<(usize, usize)> {
    let rd = on_unix(rd);
    let shown = shown(section(&rd, "usage")?, r);
    let described = section(&rd, "arguments").map(described).unwrap_or_default();
    (!shown.is_empty()).then(|| (shown.len(), shown.difference(&described).count()))
}

/// Rd text without what R leaves out on Linux, such as the lines from `#ifdef windows` to `#endif`.
fn on_unix(rd: &str) -> String {
    let mut open: Vec<bool> = Vec::new();
    let mut out = String::with_capacity(rd.len());
    for line in rd.split_inclusive('\n') {
        if let Some(system) = line.strip_prefix("#ifdef") {
            open.push(system.trim() == "unix");
        } else if let Some(system) = line.strip_prefix("#ifndef") {
            open.push(system.trim() != "unix");
        } else if line.starts_with("#endif") {
            open.pop();
        } else if !open.contains(&false) {
            out.push_str(line);
        }
    }
    out
}

/// What the braces of the first \usage or \arguments hold.
fn section<'a>(rd: &'a str, name: &str) -> Option<&'a str> {
    let start = crate::kept_regex(&format!(r"\\{name}\s*\{{")).ok()?.find(rd)?.end();
    Some(&rd[start..group_end(rd, start, name == "usage")?])
}

/// Where the brace group whose text begins at `at` closes. In R code, which \usage and \code
/// hold, a brace in a string does not count.
fn group_end(rd: &str, mut at: usize, code: bool) -> Option<usize> {
    let b = rd.as_bytes();
    let mut depth = 1;
    // The quote that ends the string `at` is in, a line end in an R comment, 0 in neither.
    let mut until = 0;
    while let Some(&c) = b.get(at) {
        let in_string = !matches!(until, 0 | b'\n');
        match c {
            b'\\' if in_string => {
                // Rd halves the backslashes and R halves them again, so a quote after four ends the string.
                let run = b[at..].iter().take_while(|c| **c == b'\\').count();
                at += run + usize::from(run % 4 != 0 && b.get(at + run) == Some(&until));
                continue;
            }
            b'\\' if rd[at..].starts_with(r"\code{") => at = group_end(rd, at + 6, true)?,
            b'\\' => at += 1,
            _ if c == until => until = 0,
            _ if in_string => {}
            b'"' | b'\'' | b'`' if code && until == 0 => until = c,
            b'#' if code => until = b'\n',
            b'{' => depth += 1,
            b'}' if depth == 1 => return Some(at),
            b'}' => depth -= 1,
            _ => {}
        }
        at += 1;
    }
    None
}

/// The names \arguments describes: `\item{lower, upper}{...}` describes two. An \item of a list
/// inside a description is no argument.
fn described(arguments: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let mut at = 0;
    while let Some(open) = arguments[at..].find('{').map(|n| at + n) {
        let Some(end) = group_end(arguments, open + 1, false) else { break };
        if arguments[at..open].trim_end().ends_with(r"\item") {
            let item = arguments[open + 1..end].replace(r"\_", "_");
            names.extend(item.split(',').map(crate::rd_pages::rd_unescape));
        }
        at = end + 1;
    }
    names
}

/// The arguments of the calls in \usage. What R cannot parse is left out.
fn shown(usage: &str, r: &mut Parser) -> BTreeSet<String> {
    let code = r_code(usage);
    let mut names = BTreeSet::new();
    if let Some(tree) = r.parse(&code, None) {
        let mut c = tree.walk();
        for call in tree.root_node().named_children(&mut c).filter(|n| !n.has_error()) {
            add_arguments(call, &code, &mut names);
        }
    }
    names.remove("...");
    names
}

/// What Rd writes in place of R code, and that code: `...`, a name for a method's markup, and the
/// characters Rd escapes.
static MARKUP: LazyLock<[(Regex, &str); 3]> = LazyLock::new(|| {
    [
        (r"\\l?dots", "..."),
        (r"\\(?:S[34])?method\{[^{}]*\}\{[^{}]*\}", "method"),
        (r"\\([\\%{}])", "$1"),
    ]
    .map(|(rd, r)| (Regex::new(rd).unwrap(), r))
});

/// \usage as R code, without \special.
fn r_code(usage: &str) -> String {
    let mut code = usage.to_string();
    while let Some(at) = code.find(r"\special{") {
        let Some(end) = group_end(&code, at + 9, true) else { break };
        code.replace_range(at..=end, "");
    }
    MARKUP.iter().fold(code, |code, (rd, r)| rd.replace_all(&code, *r).into_owned())
}

/// Adds the arguments of a call, an operator's operands among them.
fn add_arguments(call: Node, code: &str, names: &mut BTreeSet<String>) {
    let text = |n: Node| name_in(n, code).unwrap_or_else(|| code[n.byte_range()].to_string());
    let field = |name| call.child_by_field_name(name);
    let (lhs, rhs) = (field("lhs"), field("rhs"));
    match field("operator").map(text).as_deref() {
        // f(x) <- value is a call of `f<-`, with `value` as its last argument.
        Some("<-") => {
            if let (Some(lhs), Some(rhs)) = (lhs, rhs)
                && lhs.child_count() > 0
                && rhs.kind() == "identifier"
            {
                add_arguments(lhs, code, names);
                names.insert(text(rhs));
            }
        }
        Some("=") => {}
        Some(_) => names.extend(lhs.into_iter().chain(rhs).map(text)),
        None => {
            let (Some(function), Some(arguments)) = (field("function"), field("arguments")) else { return };
            let mut c = arguments.walk();
            let given: Vec<Node> = arguments.children_by_field_name("argument", &mut c).collect();
            let value = |n: &Node| n.child_by_field_name("value").map(text);
            // data(iris) shows a data set.
            if text(function) == "data" && (1..4).contains(&given.len()) && value(&given[0]).as_deref() != Some("...") {
                return;
            }
            if call.kind() != "call" {
                names.insert(text(function));
            }
            names.extend(given.iter().filter_map(|n| n.child_by_field_name("name").map(text).or_else(|| value(n))));
        }
    }
}
