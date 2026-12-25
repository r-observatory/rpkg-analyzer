// Patterns in the R code that are counted one by one, from the parsed code. A function goes by its
// name, or by `package::name` with the package it is of.

use crate::exports::name_in;
use crate::r_call::{Argument, Call, inside, operator};
use regex::Regex;
use std::sync::LazyLock;
use tree_sitter::Node;

/// How often each pattern is in the code of a package.
#[derive(Default)]
pub struct Patterns {
    pub one_to_length: i64,
    pub library_in_function: i64,
    pub equals_na: i64,
    pub class_equals: i64,
    pub vector_op_in_condition: i64,
    pub absolute_paths: i64,
    pub download_without_mode: i64,
    pub eval_parse: i64,
    pub shell_paste: i64,
    pub setenv: i64,
    pub internal_function: i64,
}

impl Patterns {
    /// Counts what an operator with a value on each side is part of.
    pub fn see_operator(&mut self, n: Node, src: &str) {
        let (Some(lhs), Some(rhs)) = (n.child_by_field_name("lhs"), n.child_by_field_name("rhs")) else { return };
        let sides = [inside(lhs), inside(rhs)];
        let is_call = |n, names: &[&str]| Call::of(n).is_some_and(|call| call.is(src, "base", names));
        match operator(n) {
            ":" => {
                let one = matches!(&src[lhs.byte_range()], "1" | "1L");
                self.one_to_length += i64::from(one && is_call(rhs, &["length", "nrow", "ncol", "NROW", "NCOL"]));
            }
            "==" | "!=" => {
                self.equals_na += i64::from(sides.iter().any(|side| side.kind() == "na"));
                let [a, b] = sides;
                let is_class = |n, name: Node| is_call(n, &["class"]) && name.kind() == "string";
                self.class_equals += i64::from(is_class(a, b) || is_class(b, a));
            }
            _ => {}
        }
    }

    /// Counts `&` and `|` in the condition of an if or while, down to the first call or other operator.
    pub fn see_condition(&mut self, statement: Node) {
        let mut parts: Vec<Node> = statement.child_by_field_name("condition").into_iter().collect();
        while let Some(part) = parts.pop() {
            let part = inside(part);
            let operator = operator(part);
            self.vector_op_in_condition += i64::from(matches!(operator, "&" | "|"));
            if matches!(operator, "&" | "|" | "&&" | "||" | "!") {
                parts.extend(["lhs", "rhs"].iter().filter_map(|side| part.child_by_field_name(side)));
            }
        }
    }

    pub fn see_string(&mut self, n: Node, src: &str) {
        if src[n.byte_range()].contains(['/', '\\']) && name_in(n, src).is_some_and(|s| is_path_on_one_computer(&s)) {
            self.absolute_paths += 1;
        }
    }

    pub fn see_call(&mut self, call: Call, src: &str, in_function: bool) {
        let is = |package, names: &[&str]| call.is(src, package, names);
        if is("base", &["library", "require"]) {
            self.library_in_function += i64::from(in_function);
        } else if is("base", &[".Internal"]) {
            self.internal_function += 1;
        } else if is("base", &["Sys.setenv"]) {
            self.setenv += i64::from(!call.given(src).is_empty());
        } else if is("utils", &["download.file"]) {
            let mode = call.argument(src, &["url", "destfile", "method", "quiet", "mode", "cacheOK", "extra", "headers"], "mode");
            self.download_without_mode += i64::from(mode == Argument::Missing);
        } else if is("base", &["eval"]) {
            self.eval_parse += i64::from(is_parsed_text(call.argument(src, &["expr", "envir", "enclos"], "expr"), src));
        } else if is("base", &["system"]) {
            self.shell_paste += i64::from(is_put_together(call.argument(src, &["command", "intern"], "command"), src));
        } else if is("base", &["shell"]) {
            self.shell_paste += i64::from(is_put_together(call.argument(src, &["cmd", "shell", "flag"], "cmd"), src));
        } else if is("base", &["system2"]) {
            let parts = ["command", "args"].map(|part| call.argument(src, &["command", "args", "stdout", "stderr"], part));
            self.shell_paste += i64::from(parts.into_iter().any(|part| is_put_together(part, src)));
        }
    }
}

/// Whether a path is in the folders of one user or on a disk of one computer: below /home, /root,
/// /Users, /Volumes or /mnt, or on a drive with a letter. Every computer has its own /usr and /tmp.
fn is_path_on_one_computer(path: &str) -> bool {
    static PATH: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(?:/(?:home|root|Users|Volumes|mnt)/|[A-Za-z]:[\\/]+)[^\\/\s]").unwrap());
    PATH.is_match(path)
}

/// Whether an argument is `parse(text = )`, or a part of what it gives. `parse(...)` may be another.
fn is_parsed_text(argument: Argument, src: &str) -> bool {
    let Argument::Given(mut n) = argument else { return false };
    n = inside(n);
    while let Some(whole) = n.child_by_field_name("function").filter(|_| matches!(n.kind(), "subset" | "subset2")) {
        n = inside(whole);
    }
    Call::of(n).is_some_and(|call| {
        call.is(src, "base", &["parse"])
            && matches!(
                call.argument(src, &["file", "n", "text", "prompt", "keep.source", "srcfile", "encoding"], "text"),
                Argument::Given(_)
            )
    })
}

/// Whether an argument is text that a function puts together.
fn is_put_together(argument: Argument, src: &str) -> bool {
    let Argument::Given(n) = argument else { return false };
    Call::of(n).is_some_and(|call| call.is(src, "base", &["paste", "paste0", "sprintf"]) || call.is(src, "glue", &["glue"]))
}
