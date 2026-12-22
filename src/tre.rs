// R's extended regular expressions, for Rust's regex engine. grep() compiles a pattern with
// TRE, whose grammar is src/extra/tre/tre-parse.c in R 4.6.2. This follows that parser and
// writes the same expression in the syntax of the regex crate, which rejects some patterns R
// takes (`*` alone) and reads others differently (`[\w]`, `[[a]`, `[a&&b]`).

/// The regex that matches the strings R's `pattern` matches. None when R rejects the pattern,
/// and for the parts of TRE not followed here: back references, `\Q`, approximate matches,
/// `(?` other than `(?:`, `\b` and `\B`, a repeat of anything that holds an anchor,
/// and groups nested more than `MAX_DEPTH` deep.
pub fn compile(pattern: &str) -> Option<regex::Regex> {
    let mut p = Parser { re: pattern.chars().collect(), at: 0, depth: 0, anchors: 0 };
    let translated = p.expression()?;
    regex::Regex::new(&format!("(?s){translated}")).ok()
}

/// How deep groups may nest, which is also the regex crate's own limit. Each level is a call.
const MAX_DEPTH: usize = 250;

struct Parser {
    re: Vec<char>,
    at: usize,
    /// How many groups are open. Outside one, `)` is an ordinary character.
    depth: usize,
    /// How many anchors have been read: `^`, `$`, `\<` and `\>`.
    anchors: usize,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.ahead(0)
    }

    fn ahead(&self, n: usize) -> Option<char> {
        self.re.get(self.at + n).copied()
    }

    /// Branches joined by `|`.
    fn expression(&mut self) -> Option<String> {
        let mut out = self.branch()?;
        while self.peek() == Some('|') {
            self.at += 1;
            out.push('|');
            out += &self.branch()?;
        }
        Some(out)
    }

    fn branch(&mut self) -> Option<String> {
        let mut out = String::new();
        while let Some(c) = self.peek() {
            if c == '|' || (c == ')' && self.depth > 0) {
                break;
            }
            out += &self.piece()?;
        }
        Some(out)
    }

    /// An atom and the repeats after it.
    fn piece(&mut self) -> Option<String> {
        let anchors = self.anchors;
        let mut out = self.atom()?;
        while let Some(c @ ('*' | '+' | '?' | '{')) = self.peek() {
            // TRE anchors even when the repeat takes the anchor no times; the regex crate does not.
            if self.anchors > anchors {
                return None;
            }
            self.at += 1;
            let repeat = if c == '{' { self.bound()? } else { c.to_string() };
            match self.peek() {
                // The shortest match: whether there is one stays the same.
                Some('?') => self.at += 1,
                Some('*' | '+') => return None,
                _ => {}
            }
            out = format!("(?:{out}){repeat}");
        }
        Some(out)
    }

    /// The rest of `{n}`, `{n,}` or `{n,m}`.
    fn bound(&mut self) -> Option<String> {
        let len = self.re[self.at..].iter().position(|c| *c == '}')?;
        let inner: String = self.re[self.at..self.at + len].iter().collect();
        self.at += len + 1;
        let (min, max) = inner.split_once(',').unwrap_or((&inner, ""));
        let digits = |s: &str| s.chars().all(|c| c.is_ascii_digit());
        (!min.is_empty() && digits(min) && digits(max)).then(|| format!("{{{inner}}}"))
    }

    fn atom(&mut self) -> Option<String> {
        let c = self.peek()?;
        // A repeat with nothing before it repeats the empty string.
        if matches!(c, '*' | '+' | '?' | '{') {
            return Some(String::new());
        }
        self.at += 1;
        match c {
            '(' => self.group(),
            '[' => self.bracket(),
            '\\' => self.escape(),
            '^' | '$' => self.anchor(&c.to_string()),
            '.' => Some(".".into()),
            _ => Some(literal(c)),
        }
    }

    fn anchor(&mut self, translated: &str) -> Option<String> {
        self.anchors += 1;
        Some(translated.into())
    }

    fn group(&mut self) -> Option<String> {
        if self.peek() == Some('?') {
            if self.ahead(1) != Some(':') {
                return None;
            }
            self.at += 2;
        }
        if self.depth == MAX_DEPTH {
            return None;
        }
        self.depth += 1;
        let inner = self.expression()?;
        self.depth -= 1;
        self.at += 1;
        // The expression ended at the closing parenthesis or at the end of the pattern.
        (self.at <= self.re.len()).then(|| format!("(?:{inner})"))
    }

    fn escape(&mut self) -> Option<String> {
        let c = self.peek()?;
        self.at += 1;
        Some(match c {
            'w' => r"[\p{Alphabetic}\p{Nd}_]".into(),
            'W' => r"[^\p{Alphabetic}\p{Nd}_]".into(),
            's' => r"\s".into(),
            'S' => r"\S".into(),
            'd' => "[0-9]".into(),
            'D' => "[^0-9]".into(),
            '<' => return self.anchor(r"\b{start}"),
            '>' => return self.anchor(r"\b{end}"),
            't' => r"\t".into(),
            'n' => r"\n".into(),
            'r' => r"\r".into(),
            'f' => r"\x0C".into(),
            'a' => r"\x07".into(),
            'e' => r"\x1B".into(),
            // At the ends of a name TRE holds `\b` always true and `\B` never.
            'b' | 'B' | 'x' | 'Q' | '0'..='9' => return None,
            _ => literal(c),
        })
    }

    /// A bracket expression, from after its `[`. A backslash in it is an ordinary character.
    fn bracket(&mut self) -> Option<String> {
        let mut out = String::from("[");
        if self.peek() == Some('^') {
            out.push('^');
            self.at += 1;
        }
        let first = self.at;
        loop {
            let c = self.peek()?;
            if c == ']' && self.at > first {
                self.at += 1;
                out.push(']');
                return Some(out);
            }
            match (self.ahead(1), self.ahead(2)) {
                (Some('-'), Some(end)) if end != ']' => {
                    if c > end {
                        return None;
                    }
                    out += &format!("{}-{}", literal(c), literal(end));
                    self.at += 3;
                }
                (Some('.' | '='), _) if c == '[' => return None,
                (Some(':'), _) if c == '[' => {
                    let name: String = self.re[self.at + 2..].iter().take_while(|c| **c != ':').collect();
                    out += class(&name)?;
                    // TRE steps over the character after the second colon whatever it is.
                    self.at += name.chars().count() + 4;
                }
                (next, _) => {
                    // A `-` is itself only at either end.
                    if c == '-' && self.at > first && next != Some(']') {
                        return None;
                    }
                    out += &literal(c);
                    self.at += 1;
                }
            }
        }
    }
}

/// `c` as itself, in a bracket expression or outside one.
fn literal(c: char) -> String {
    if c.is_alphanumeric() { c.to_string() } else { format!(r"\x{{{:X}}}", c as u32) }
}

/// The members of a character class, for use inside brackets.
fn class(name: &str) -> Option<&'static str> {
    Some(match name {
        "alnum" => r"\p{Alphabetic}\p{Nd}",
        "alpha" => r"\p{Alphabetic}",
        "blank" => r"\x20\t",
        "cntrl" => r"\p{Cc}",
        "digit" => "0-9",
        "graph" => r"[^\s\p{C}]",
        "lower" => r"\p{Lowercase}",
        "print" => r"[^\p{C}]",
        "punct" => r"\p{P}\p{S}",
        "space" => r"\s",
        "upper" => r"\p{Uppercase}",
        "xdigit" => "0-9A-Fa-f",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::compile;

    const NAMES: [&str; 16] = [
        "foo", "Foo", ".foo", "foo.bar", "foo_bar", "f1", "1f", "w", "\\", "d", "%in%", "a-b", "[.foo", "foo<-", "été", "",
    ];

    /// What R 4.6.2 answers: NAMES[grepl(pattern, NAMES)].
    #[test]
    fn a_pattern_matches_the_names_grepl_matches() {
        let all = NAMES.join(" ");
        let but_empty = &all[..all.len() - 1];
        let has_foo = "foo .foo foo.bar foo_bar [.foo foo<-";
        for (pattern, names) in [
            ("*", all.as_str()),
            ("*foo", has_foo),
            ("+foo", has_foo),
            ("?foo", has_foo),
            ("foo|*", &all),
            ("|foo", &all),
            ("(foo|)", &all),
            ("(?:foo)", has_foo),
            ("", &all),
            (".", but_empty),
            ("^$", ""),
            (r"^[^\.]", r"foo Foo foo.bar foo_bar f1 1f w d %in% a-b [.foo foo<- été"),
            (r"^[^.]", r"foo Foo foo.bar foo_bar f1 1f w \ d %in% a-b [.foo foo<- été"),
            (r"[\w]", r"w \"),
            (r"[\.]", r".foo foo.bar \ [.foo"),
            (r"^[\d]", r"\ d"),
            (r"^\w+$", "foo Foo foo_bar f1 1f w d été"),
            ("^[[:alpha:]]+", "foo Foo foo.bar foo_bar f1 w d a-b foo<- été"),
            ("^[A-z]", r"foo Foo foo.bar foo_bar f1 w \ d a-b [.foo foo<-"),
            ("[a-z-]", "foo Foo .foo foo.bar foo_bar f1 1f w d %in% a-b [.foo foo<- été"),
            ("[[a]", "foo.bar foo_bar a-b [.foo"),
            ("[]]", ""),
            ("[a&&b]", "foo.bar foo_bar a-b"),
            (r"[a\]", r"foo.bar foo_bar \ a-b"),
            (r"[a\]]", ""),
            ("[:alpha:]", "foo.bar foo_bar a-b"),
            // As real packages have them: a class name that runs on, and brackets inside brackets.
            ("^[[:alpha:plyr]]+", ""),
            ("^f[[^b]]*", ""),
            ("[_[^.]b", "foo.bar foo_bar"),
            ("a{1,2}", "foo.bar foo_bar a-b"),
            ("a*?", &all),
            ("a)", ""),
            (r"^\.", ".foo"),
            (r"\-", "a-b foo<-"),
            (r"\_", "foo_bar"),
            (r"\%", "%in%"),
            (r"\<foo", has_foo),
            ("^f[a-z]*$", "foo"),
            ("(^f|o$)[a-z]*", "foo Foo .foo foo.bar foo_bar f1 [.foo foo<-"),
        ] {
            let re = compile(pattern).unwrap_or_else(|| panic!("{pattern} is a pattern in R"));
            let got: Vec<&str> = NAMES.into_iter().filter(|n| re.is_match(n)).collect();
            assert_eq!(got.join(" "), names, "{pattern}");
        }
    }

    #[test]
    fn a_pattern_r_rejects_does_not_compile() {
        for pattern in [
            "^[a-Z]", "[[:alnum:]-_]", "[a-z-9]", "[^[.]", "[a--b]", "[[.a.]]", "[[:foo:]]", "[[:alpha:]", "{", "a{", "a**",
            "a++", "(", r"\", "(?=foo)", r"^(?!\.)", r"\p{L}",
        ] {
            assert!(compile(pattern).is_none(), "{pattern}");
        }
    }

    #[test]
    fn a_part_of_tre_that_is_not_followed_does_not_compile() {
        for pattern in [r"(o)\1", r"\Qfoo.\E", "(?i)^FOO", "foo{~1}", "a{,2}", r"\x66"] {
            assert!(compile(pattern).is_none(), "{pattern}");
        }
    }

    /// TRE still anchors where a repeat could leave the anchor out (`^*[a-z]` does not match
    /// `.foo`), and has its own rule for a word boundary at the ends of a name.
    #[test]
    fn a_repeated_anchor_or_a_word_boundary_does_not_compile() {
        for pattern in [
            "^*", "^*[a-z]", "(^)*foo", "^*$", "(^|x)+a", "a$?", "^{2}", "((^a)b)*", r"(\<f)*", r"(o\>)?", r"\bbar",
            r"\b\.foo", r"o\.\b", r"\B",
        ] {
            assert!(compile(pattern).is_none(), "{pattern}");
        }
    }

    #[test]
    fn a_pattern_nested_past_the_limit_does_not_compile() {
        let nested = |n: usize| format!("{}a{}", "(".repeat(n), ")".repeat(n));
        assert!(compile(&nested(200)).is_some_and(|re| re.is_match("a")));
        assert!(compile(&nested(251)).is_none());
        assert!(compile(&nested(100_000)).is_none());
        assert!(compile(&"(".repeat(100_000)).is_none());
    }
}
