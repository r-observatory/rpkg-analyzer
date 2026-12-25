// Where a comment begins in Rd text and where a brace group ends, as R's own scanner decides it
// (gramRd.y of the tools package, R 4.6.2).

/// How R reads the text in the braces of a macro.
#[derive(Clone, Copy, Default, PartialEq)]
enum Kind {
    #[default]
    Text,
    /// R code: a brace in a string does not count.
    Code,
    /// No macro is read in it.
    Verbatim,
    /// Verbatim, and `%` begins no comment.
    Equation,
}

/// An open brace group.
#[derive(Default)]
struct Group {
    kind: Kind,
    /// How many braces are open in it that belong to no macro.
    braces: usize,
    /// In R code: the quote that ends the string read now, a line end in an R comment, 0 in neither.
    until: u8,
}

impl Group {
    /// The first group of the macro `name`.
    fn of(name: &str) -> Group {
        let kind = match name {
            "code" | "usage" | "examples" | "special" | "dontshow" | "donttest" | "testonly" | "dontdiff" | "Sexpr" => Kind::Code,
            "preformatted" | "verb" | "samp" | "kbd" | "env" | "option" | "out" | "url" | "href" | "dontrun" | "name"
            | "alias" => Kind::Verbatim,
            "eqn" | "deqn" | "figure" => Kind::Equation,
            _ => Kind::Text,
        };
        Group { kind, ..Group::default() }
    }
}

struct Scan<'a> {
    text: &'a str,
    at: usize,
    /// The groups `at` is in, the innermost last.
    open: Vec<Group>,
}

impl Scan<'_> {
    /// Whether `%` is an ordinary character here: in an equation and in an R comment.
    fn percent_is_text(&self) -> bool {
        self.open.last().is_some_and(|g| g.kind == Kind::Equation || g.until == b'\n')
    }

    /// Passes an escape, a macro with its opening brace, a string's backslashes, a raw string or one
    /// byte.
    fn step(&mut self) {
        let b = &self.text.as_bytes()[self.at..];
        let mut page = Group::default();
        let group = self.open.last_mut().unwrap_or(&mut page);
        let code = group.kind == Kind::Code;
        let next = b.get(1).copied().unwrap_or(0);
        self.at += 1;
        if code && !matches!(group.until, 0 | b'\n') {
            if b[0] == b'\\' {
                // Rd halves the backslashes and R halves them again, so a quote after four ends the string.
                let run = b.iter().take_while(|c| **c == b'\\').count();
                let after = b.get(run);
                let escaped = after == Some(&group.until) && run % 4 != 0 || after == Some(&b'%') && run % 2 != 0;
                self.at += run - 1 + usize::from(escaped);
            } else if b[0] == group.until {
                group.until = 0;
            }
            return;
        }
        match b[0] {
            b'\\' if matches!(next, b'\\' | b'%' | b'{' | b'}') => self.at += 1,
            b'\\' if next.is_ascii_alphabetic() && matches!(group.kind, Kind::Text | Kind::Code) && group.until == 0 => {
                let name = b[1..].iter().take_while(|c| c.is_ascii_alphanumeric()).count();
                if b.get(1 + name) == Some(&b'{') {
                    self.open.push(Group::of(&self.text[self.at..self.at + name]));
                    self.at += 1;
                }
                self.at += name;
            }
            b'\\' if code && group.until == 0 => self.at += 1,
            b'\n' => group.until = 0,
            b'#' if code => group.until = b'\n',
            b'"' | b'\'' | b'`' if code && group.until == 0 => match raw_string_end(self.text, self.at) {
                Some(end) => self.at = end,
                None => group.until = b[0],
            },
            b'{' => group.braces += 1,
            b'}' if group.braces > 0 => group.braces -= 1,
            b'}' => {
                self.open.pop();
            }
            _ => {}
        }
    }
}

/// Where a raw string such as r"(a)" ends whose first quote is just before `at`. R reads no escape,
/// comment or macro in it. None when the string is not a raw one.
fn raw_string_end(text: &str, at: usize) -> Option<usize> {
    let [.., b'r' | b'R', quote @ (b'"' | b'\'')] = text.as_bytes()[..at] else { return None };
    let held = text[at..].trim_start_matches('-');
    let dashes = &text[at..text.len() - held.len()];
    let bracket = match held.bytes().next()? {
        b'(' => ')',
        b'[' => ']',
        b'{' => '}',
        _ => return None,
    };
    let end = format!("{bracket}{dashes}{}", char::from(quote));
    Some(text[at..].find(&end).map_or(text.len(), |n| at + n + end.len()))
}

/// Text with Rd `%` comments removed. An escaped `\%` stays, and so does a `%` in the first
/// argument of \eqn, \deqn and \figure and in an R comment, where it begins none.
pub fn strip_rd_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut scan = Scan { text, at: 0, open: Vec::new() };
    let mut kept = 0;
    while scan.at < text.len() {
        if text.as_bytes()[scan.at] == b'%' && !scan.percent_is_text() {
            out.push_str(&text[kept..scan.at]);
            kept = text[scan.at..].find('\n').map_or(text.len(), |n| scan.at + n);
            scan.at = kept;
        } else {
            scan.step();
        }
    }
    out.push_str(&text[kept..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_comment_begins_where_r_begins_it() {
        // (text, what stays). Each is what tools::parse_Rd() of R 4.6.2 makes of it.
        for (rd, stays) in [
            ("a % b\nc\n", "a \nc\n"),
            ("% a\n% b", "\n"),
            (r"50\% of a % b", r"50\% of a "),
            (r"a \\% b", r"a \\"),
            (r"\eqn{5%} a % b", r"\eqn{5%} a "),
            (r"\deqn{5% {a} \} %}{a % b", r"\deqn{5% {a} \} %}{a "),
            (r"\figure{a%b.png}{c % d", r"\figure{a%b.png}{c "),
            ("\\eqn{5%\n6%} % a", "\\eqn{5%\n6%} "),
            (r"\eqnarray{5% a", r"\eqnarray{5"),
            (r"\\eqn{5% a", r"\\eqn{5"),
            // Verbatim text and strings hold no macro.
            (r"\samp{\eqn{5% a", r"\samp{\eqn{5"),
            (r#"\code{"\eqn{5% a"#, r#"\code{"\eqn{5"#),
            (r#"\code{"a" \eqn{5%} % a"#, r#"\code{"a" \eqn{5%} "#),
            // To the end of its line an R comment is one, whatever it holds.
            ("\\usage{f(x) # 5% a\n% b\n}", "\\usage{f(x) # 5% a\n\n}"),
            (r#"\code{r"(5% " \)" % a"#, r#"\code{r"(5% " \)" "#),
            (r#"\code{r"5 % a"#, r#"\code{r"5 "#),
            ("\\dontrun{f(x) # 5% a\n}", "\\dontrun{f(x) # 5\n}"),
            (r##"\code{"#" % a"##, r##"\code{"#" "##),
            ("# 5% a", "# 5"),
        ] {
            assert_eq!(strip_rd_comments(rd), stays, "{rd}");
        }
    }
}
