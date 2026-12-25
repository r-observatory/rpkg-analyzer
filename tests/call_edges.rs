// Which calls make an edge of the R call graph: those of the package's own functions.
mod common;
use common::*;
use serde_json::Value;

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
