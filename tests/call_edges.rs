// Which calls make an edge of the R call graph: those of the package's own functions.
mod common;
use common::*;
use serde_json::{json, Value};

/// The summary, and the edges of the R graph as (from, to).
fn graph(r: &str) -> (Value, Vec<(String, String)>) {
    let records = records(&tree(&[("DESCRIPTION", DESC), ("NAMESPACE", ""), ("R/a.R", r)]), "release");
    let end = |r: &Value, k: &str| r[k].as_str().expect("a name").to_string();
    let edges = records.iter().filter(|r| r["rec"] == "call_edge").map(|r| (end(r, "from"), end(r, "to"))).collect();
    (records[0].clone(), edges)
}

fn edge(from: &str, to: &str) -> (String, String) {
    (from.to_string(), to.to_string())
}

#[test]
fn a_call_of_another_packages_function_is_no_edge() {
    // As in generics 0.1.4.
    let (s, edges) = graph(
        "union <- function(x, y, ...) UseMethod(\"union\")\n\
         union.default <- function(x, y, ...) base::union(x, y, ...)\n\
         hidden <- function(x) other:::union(x)\n",
    );
    assert_eq!(edges, []);
    assert_eq!(s["net_n_nodes"], 3);
    assert_eq!(s["net_n_edges"], 0);
    assert_eq!(s["net_n_isolated"], 3);
    assert_eq!(s["net_n_clusters"], 0);
    assert_eq!(s["net_node_degree_max"], 0);
}

#[test]
fn a_call_that_names_the_package_itself_is_an_edge() {
    let (s, edges) = graph(
        "f <- function(x) x\n\
         a <- function(x) fixpkg::f(x)\n\
         b <- function(x) fixpkg:::f(x)\n\
         c <- function(x) \"fixpkg\"::f(x)\n\
         d <- function(x) stats::f(f(x))\n",
    );
    assert_eq!(edges, [edge("a", "f"), edge("b", "f"), edge("c", "f"), edge("d", "f")]);
    assert_eq!(s["net_n_edges"], 4);
}

#[test]
fn what_is_counted_by_name_still_counts_with_its_package() {
    let (s, edges) = graph(
        "old <- function(x) lifecycle::deprecate_soft(\"1.0\", \"old()\")\n\
         older <- function(x) base::.Deprecated(\"new\")\n\
         native <- function(x) base::.Call(C_f, x)\n\
         P <- R6::R6Class(\"P\")\n",
    );
    assert_eq!(edges, []);
    assert_eq!(s["n_deprecated_functions"], 2);
    assert_eq!(s["n_native_call_sites"], 1);
    assert_eq!(s["n_r6_classes"], 1);
}

/// What `code` calls, in a package that defines all of `functions` and nothing else.
fn called(functions: &[&str], code: &str) -> Vec<String> {
    let defined: String = functions.iter().map(|f| format!("`{f}` <- function(...) 1\n")).collect();
    let (_, edges) = graph(&format!("{defined}caller <- function(x, y, v) {{\n  {code}\n}}\n"));
    let mut names: Vec<String> = edges.into_iter().map(|(from, to)| (from == "caller").then_some(to).expect("a call by caller")).collect();
    names.sort();
    names
}

#[test]
fn a_name_in_quotes_or_backticks_is_called() {
    for code in ["`f`(x)", "\"f\"(x)", "'f'(x)", "fixpkg::`f`(x)", "fixpkg:::\"f\"(x)", "`fixpkg`::f(x)"] {
        assert_eq!(called(&["f"], code), ["f"], "{code}");
    }
    assert_eq!(called(&["f"], "other::`f`(x)"), [""; 0]);
}

#[test]
fn an_operator_the_package_defines_is_called() {
    // The name R's evaluator looks up for each.
    for (code, name) in [
        ("x %+% y", "%+%"), ("x + y", "+"), ("-x", "-"), ("!x", "!"), ("x[1]", "["), ("x[[1]]", "[["), ("x$a", "$"), ("x@a", "@"),
        ("x && y", "&&"), ("x := y", ":="), ("~x", "~"), ("?x", "?"), ("x ** y", "^"), ("x::y", "::"), ("y <- x", "<-"),
        ("x -> y", "<-"), ("x ->> y", "<<-"), ("y = x", "="),
    ] {
        assert_eq!(called(&[name, "f"], code), [name], "{code}");
    }
    // An operator is what it is with a value of another package beside it.
    assert_eq!(called(&["[", "%+%"], "other::x[1] %+% other::f(y)"), ["%+%", "["]);
    // The parser makes f(x) of the first, and nothing calls the method in the second.
    assert_eq!(called(&["|>", "f"], "x |> f()"), ["f"]);
    assert_eq!(called(&["+.money", "[.money"], "x[1] + y"), [""; 0]);
}

#[test]
fn an_assignment_to_a_call_calls_the_replacement_function() {
    // As R 4.6.2 evaluates them, with functions that say when they are called.
    let functions = ["f", "f<-", "g", "g<-", "h", "h<-", "[", "[<-", "[[", "[[<-", "$", "$<-", "@", "@<-"];
    for (code, names) in [
        ("f(x) <- v", vec!["f<-"]),
        ("f(x) = v", vec!["f<-"]),
        ("f(x) <<- v", vec!["f<-"]),
        ("v -> f(x)", vec!["f<-"]),
        ("`f`(x) <- v", vec!["f<-"]),
        ("fixpkg::f(x) <- v", vec!["f<-"]),
        ("other::f(x) <- v", vec![]),
        ("g(f(x)) <- v", vec!["f", "f<-", "g<-"]),
        ("h(g(f(x))) <- v", vec!["f", "f<-", "g", "g<-", "h<-"]),
        ("f(x, g(y)) <- h(v)", vec!["f<-", "g", "h"]),
        ("f(x)[g(y)] <- v", vec!["[<-", "f", "f<-", "g"]),
        ("x[[1]]$b[2] <- v", vec!["$", "$<-", "[<-", "[[", "[[<-"]),
        ("x@a <- f(y) <- v", vec!["@<-", "f<-"]),
        ("x[f(y) <- 1] <- v", vec!["[<-", "f<-"]),
        ("x <- f(y)", vec!["f"]),
        ("f(x = 1)", vec!["f"]),
        ("f(x) == v", vec!["f"]),
    ] {
        assert_eq!(called(&functions, code), names, "{code}");
    }
}

#[test]
fn a_routine_in_backticks_is_found() {
    // As Rcpp and cpp11 write them.
    let t = tree(&[
        ("DESCRIPTION", DESC),
        ("R/RcppExports.R", "a <- function(x) .Call(`_fixpkg_a`, x)\nb <- function(x) .Call(fixpkg:::`_fixpkg_b`, x)\nc <- function(x) .Call('_fixpkg_c', x)\n"),
        ("src/a.c", "SEXP _fixpkg_a(SEXP x) { return x; }\nSEXP _fixpkg_b(SEXP x) { return x; }\nSEXP _fixpkg_c(SEXP x) { return x; }\n"),
    ]);
    let records = records(&t, "release");
    let native = records.iter().filter(|r| r["graph"] == "native").map(|r| format!("{} {}", r["from"], r["to"]));
    assert_eq!(native.collect::<Vec<_>>(), [r#""a" "_fixpkg_a""#, r#""b" "_fixpkg_b""#, r#""c" "_fixpkg_c""#]);
    assert_eq!((&records[0]["n_native_call_sites"], &records[0]["native_resolution_rate"]), (&json!(3), &json!(1.0)));
}
