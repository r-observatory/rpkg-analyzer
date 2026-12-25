// The arguments a help page shows in \usage and those it describes in \arguments, as
// tools::checkDocFiles() takes them from the page in R 4.6.2.

use crate::exports::name_in;
use crate::rd_scan::{group, groups_in};
use regex::Regex;
use std::collections::BTreeSet;
use std::ops::ControlFlow;
use std::sync::LazyLock;
use tree_sitter::{Node, ParseOptions, ParseState, Parser, Tree};

/// How many arguments \usage shows, and how many of them \arguments does not describe, in the text
/// of a page without comments. None when \usage shows none and when it is not known. `...` does not
/// count.
pub fn shown_and_missing(rd: &str, r: &mut Parser) -> Option<(usize, usize)> {
    let rd = on_unix(rd);
    let shown = shown(section(&rd, "usage")?, r)?;
    let described = described(section(&rd, "arguments")?);
    (!shown.is_empty()).then(|| (shown.len(), shown.difference(&described).count()))
}

/// Rd text without what R leaves out on Linux, such as the lines from `#ifdef windows` to `#endif`.
fn on_unix(rd: &str) -> String {
    let is_unix = |system: &str| system.split('%').next().unwrap_or_default().trim() == "unix";
    // Whether each open part is read, and how many of them are not.
    let mut open: Vec<bool> = Vec::new();
    let mut unread = 0;
    let mut out = String::with_capacity(rd.len());
    for line in rd.split_inclusive('\n') {
        let ifdef = line.strip_prefix("#ifdef").map(is_unix);
        if let Some(read) = ifdef.or_else(|| line.strip_prefix("#ifndef").map(|system| !is_unix(system))) {
            open.push(read);
            unread += usize::from(!read);
        } else if line.starts_with("#endif") {
            unread -= usize::from(open.pop() == Some(false));
        } else if unread == 0 {
            out.push_str(line);
        }
    }
    out
}

/// What the braces of the first \usage or \arguments hold: nothing when the page has none. None
/// when they never close, since what the page says is not known then.
fn section<'a>(rd: &'a str, name: &str) -> Option<&'a str> {
    let open = crate::kept_regex(&format!(r"\\{name}\s*\{{")).ok()?.find(rd);
    open.map_or(Some(""), |m| group(rd, m.end(), name))
}

/// The names \arguments describes: `\item{lower, upper}{...}` describes two. An \item of a list
/// inside a description is no argument.
fn described(arguments: &str) -> BTreeSet<String> {
    let items = groups_in(arguments, "item").into_iter().map(|item| item.replace(r"\_", "_"));
    items.flat_map(|item| item.split(',').map(crate::rd_pages::rd_unescape).collect::<Vec<_>>()).collect()
}

/// How much work the parser may do for one \usage, in hundreds of its steps and in KB it reads: a
/// long comment is one step. When R cannot parse the text it begins again for every line it leaves
/// out and tries all that follow, so the work grows with the square of the lines and more. This is
/// enough for one such line among 150 or ten among 50, and for 600 KB that R can parse. Beyond it the
/// arguments of the page are not known.
const MOST_WORK: usize = 20_000;

/// The arguments of the calls in \usage. None when it would take too long to say.
fn shown(usage: &str, r: &mut Parser) -> Option<BTreeSet<String>> {
    let code = r_code(usage);
    let mut names = BTreeSet::new();
    let mut work = MOST_WORK;
    // R parses the text as a whole. If it cannot, it takes the first line and adds lines, with a
    // space between, until it can. If that never happens, it leaves the first line out and goes on
    // with the second.
    if !add_calls(&code, r, &mut work, &mut names)? {
        let lines: Vec<&str> = code.split('\n').collect();
        let mut first = 0;
        while first < lines.len() {
            let mut text = lines[first].to_string();
            let mut next = first + 1;
            while !add_calls(&text, r, &mut work, &mut names)? {
                let Some(line) = lines.get(next) else {
                    next = first + 1;
                    break;
                };
                text.push(' ');
                text += line;
                next += 1;
            }
            first = next;
        }
    }
    names.remove("...");
    Some(names)
}

/// Adds the arguments of the calls in `code`. False, and nothing added, when R cannot parse it. None
/// when no work is left.
fn add_calls(code: &str, r: &mut Parser, work: &mut usize, names: &mut BTreeSet<String>) -> Option<bool> {
    *work = work.checked_sub(1 + code.len() / 1000)?;
    // The parser goes on after an error, which can take it far longer than the code before.
    let mut go_on = |state: &ParseState| {
        *work = work.saturating_sub(1);
        if *work == 0 || state.has_error() { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
    };
    let options = ParseOptions::new().progress_callback(&mut go_on);
    let tree = r.parse_with_options(&mut |at, _| code.as_bytes().get(at..).unwrap_or_default(), None, Some(options));
    if tree.is_none() {
        r.reset();
    }
    if *work == 0 {
        return None;
    }
    let Some(tree) = tree.filter(|tree| r_can_parse(tree, code)) else { return Some(false) };
    let mut c = tree.walk();
    for call in tree.root_node().named_children(&mut c).filter(|n| !is_data_set(*n, code)) {
        add_arguments(call, code, names);
    }
    Some(true)
}

/// Whether R can parse the code of `tree`. The grammar takes more than R does. Of that, this knows
/// what a \usage may hold: expressions side by side, `f(5 = 3)`, `a < b < c`, `a$` and names such
/// as `_x`.
fn r_can_parse(tree: &Tree, code: &str) -> bool {
    if tree.root_node().has_error() {
        return false;
    }
    // Every node in turn, without a call for each level of the code.
    let mut c = tree.walk();
    loop {
        if !r_allows(c.node(), code) {
            return false;
        }
        if c.goto_first_child() {
            continue;
        }
        while !c.goto_next_sibling() {
            if !c.goto_parent() {
                return true;
            }
        }
    }
}

/// `r_can_parse` for one node, whatever is in its parts.
fn r_allows(n: Node, code: &str) -> bool {
    let field = |name| n.child_by_field_name(name);
    let operator = |n: Node| n.child_by_field_name("operator").map_or("", |o| o.kind());
    let compares = |n: Node| matches!(operator(n), "<" | "<=" | ">" | ">=" | "==" | "!=");
    match n.kind() {
        "program" | "braced_expression" => {
            let mut c = n.walk();
            let mut end = n.start_byte();
            n.named_children(&mut c).enumerate().all(|(place, next)| {
                let between = &code[end..next.start_byte()];
                end = next.end_byte();
                place == 0 || next.kind() == "comment" || between.contains(['\n', ';'])
            })
        }
        "identifier" => !code[n.byte_range()].starts_with('_') && !matches!(&code[n.byte_range()], "else" | "in"),
        "extract_operator" | "namespace_operator" => field("rhs").is_some(),
        "argument" => field("value").is_none_or(|value| operator(value) != "="),
        "binary_operator" => !(compares(n) && field("lhs").is_some_and(compares)),
        _ => true,
    }
}

/// What Rd writes for `...` and for the characters it escapes.
static ESCAPES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\(?:l?dots\b|([\\%{}]))").unwrap());

/// The markup R takes for a method, by its own patterns .S3_method_markup_regexp and
/// .S4_method_markup_regexp. Any other, such as one with a space between its classes, stays as it is
/// and is no R code.
static METHOD: LazyLock<Regex> = LazyLock::new(|| {
    let name = r"[._\p{L}\p{N}]*|\$|\[\[?|\+|-|\*|/|\^|<=?|>=?|!=?|==|&|\||%[\p{L}\p{N}[:punct:]]*%";
    let class = r"(?:[._\p{L}\p{N}]+|`[^`]+`)";
    Regex::new(&format!(r"\\(?:S3)?method\{{(?:{name}|@)\}}\{{{class}\}}|\\S4method\{{(?:{name})\}}\{{(?:{class},)*{class}\}}")).unwrap()
});

/// A backslash no R string can hold, which R puts words in place of. The code around it is then no
/// R code, unless it is in a string.
static BACKSLASH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(^|[^\\])\\($|[^abfnrtuUvx0-9'"\\])"#).unwrap());

/// \usage as R code, without \special and with a string for a method's markup, as R has it.
fn r_code(usage: &str) -> String {
    let mut code = String::with_capacity(usage.len());
    let mut rest = usage;
    while let Some(at) = rest.find(r"\special{") {
        let Some(special) = group(rest, at + 9, "special") else { break };
        code += &rest[..at];
        rest = &rest[at + 9 + special.len() + 1..];
    }
    code += rest;
    let code = ESCAPES.replace_all(&code, |c: &regex::Captures| match c.get(1) {
        Some(escaped) => escaped.as_str().to_string(),
        None => "...".to_string(),
    });
    let code = METHOD.replace_all(&code, r#""method""#);
    // Twice, as R does: a match takes the character before the next one.
    let code = BACKSLASH.replace_all(&code, "$1<unescaped bksl>$2");
    BACKSLASH.replace_all(&code, "$1<unescaped bksl>$2").into_owned()
}

fn text(n: Node, code: &str) -> String {
    name_in(n, code).unwrap_or_else(|| code[n.byte_range()].to_string())
}

/// The arguments between the parentheses or brackets of a call.
fn given<'t>(call: Node<'t>) -> Vec<Node<'t>> {
    let Some(arguments) = call.child_by_field_name("arguments") else { return Vec::new() };
    let mut c = arguments.walk();
    arguments.children_by_field_name("argument", &mut c).collect()
}

/// Whether a call is data(iris), which shows a data set.
fn is_data_set(call: Node, code: &str) -> bool {
    let given = given(call);
    call.kind() == "call"
        && call.child_by_field_name("function").is_some_and(|f| text(f, code) == "data")
        && (1..4).contains(&given.len())
        && &code[given[0].byte_range()] != "..."
}

/// Adds the arguments of a call, an operator's operands among them.
fn add_arguments(call: Node, code: &str, names: &mut BTreeSet<String>) {
    let field = |name| call.child_by_field_name(name);
    // `<-`(x, y) assigns as x <- y does.
    if field("function").is_some_and(|f| matches!(text(f, code).as_str(), "<-" | "=")) {
        return;
    }
    let (lhs, rhs) = (field("lhs"), field("rhs"));
    let mut arguments: Vec<Node> = match field("operator").map(|o| o.kind()) {
        // f(x) <- value is a call of `f<-`, with `value` as its last argument.
        Some("<-") => {
            if let (Some(lhs), Some(rhs)) = (lhs, rhs)
                && lhs.child_count() > 0
                && !(lhs.kind() == "call" && given(lhs).is_empty())
                && rhs.kind() == "identifier"
            {
                add_arguments(lhs, code, names);
                names.insert(text(rhs, code));
            }
            return;
        }
        Some("=") => return,
        Some(_) => lhs.into_iter().chain(rhs).collect(),
        // x[i] is a call of `[` with x as its first argument.
        None => field("function").filter(|_| call.kind() != "call").into_iter().collect(),
    };
    arguments.extend(given(call));
    for (place, argument) in arguments.into_iter().enumerate() {
        let part = |name| argument.child_by_field_name(name).filter(|_| argument.kind() == "argument");
        if let Some(name) = part("name") {
            names.insert(text(name, code));
            continue;
        }
        let value = part("value").unwrap_or(argument);
        let name = text(value, code);
        // R keeps the backticks of a name that needs them, except in the first place.
        let quoted = place > 0 && value.kind() == "identifier" && !is_plain(&name);
        names.insert(if quoted { format!("`{name}`") } else { name });
    }
}

/// Whether R writes a name without backticks.
fn is_plain(name: &str) -> bool {
    static PLAIN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:\p{L}|\.(?:[._\p{L}]|$))[._\p{L}\p{N}]*$").unwrap());
    let reserved = [
        "NULL", "NA", "TRUE", "FALSE", "Inf", "NaN", "NA_integer_", "NA_real_", "NA_character_", "NA_complex_",
        "function", "while", "repeat", "for", "if", "in", "else", "next", "break",
    ];
    PLAIN.is_match(name) && !reserved.contains(&name)
}
