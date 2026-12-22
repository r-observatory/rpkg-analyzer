// Which functions a NAMESPACE exports, as loadNamespace() decides it: the names in
// export(), and the names the package defines that an exportPattern() matches.
mod common;
use common::*;
use serde_json::{json, Value};
use std::collections::BTreeMap;

const HELLO: &str = "hello <- function(x, y) {\n  x + y\n}\n";
const HIDDEN: &str = ".hidden <- function(x) x\n";

fn package(namespace: &str, r: &str) -> Tree {
    tree(&[("DESCRIPTION", DESC), ("NAMESPACE", namespace), ("R/a.R", r)])
}

/// The `exported` value of each R function record, by name.
fn flags(namespace: &str, r: &str) -> BTreeMap<String, Value> {
    records(&package(namespace, r), "release")
        .into_iter()
        .filter(|r| r["rec"] == "function")
        .map(|r| (r["name"].as_str().expect("a name").to_string(), r["exported"].clone()))
        .collect()
}

/// The names flagged exported, in name order.
fn exported(namespace: &str, r: &str) -> Vec<String> {
    flags(namespace, r).into_iter().filter(|(_, v)| *v == true).map(|(k, _)| k).collect()
}

fn defs(names: &[&str]) -> String {
    names.iter().map(|n| format!("{n} <- function(x) x\n")).collect()
}

#[test]
fn a_function_a_pattern_matches_is_exported_everywhere_it_is_counted() {
    let s = summary(&package("exportPattern(\"^[[:alpha:]]+\")\n", &format!("{HELLO}{HIDDEN}")), "release");
    assert_eq!(s["n_exports"], 1);
    assert_eq!(s["n_internal"], 1);
    assert_eq!(s["n_fns_r_exported"], 1);
    assert_eq!(s["n_fns_r_not_exported"], 1);
    assert_eq!(s["loc_per_fn_exported_mean"], 3.0);
    assert_eq!(s["loc_per_fn_internal_mean"], 1.0);
    assert_eq!(s["npars_exported_mean"], 2.0);
    let f = flags("exportPattern(\"^[[:alpha:]]+\")\n", &format!("{HELLO}{HIDDEN}"));
    assert_eq!(f["hello"], true);
    assert_eq!(f[".hidden"], false);
}

#[test]
fn a_pattern_is_the_string_r_reads_from_the_file() {
    let r = defs(&["foo", ".foo", "w", "a.b", "axb"]);
    // Two backslashes in the file are one in the regular expression.
    assert_eq!(exported(r#"exportPattern("^\\.")"#, &r), [".foo"]);
    assert_eq!(exported(r#"exportPattern("^a\\.b$")"#, &r), ["a.b"]);
    assert_eq!(exported(r#"exportPattern("^[^\\.]")"#, &r), ["a.b", "axb", "foo", "w"]);
    assert_eq!(exported(r#"exportPattern('^\146oo')"#, &r), ["foo"]);
    assert_eq!(exported(r#"exportPattern("^\x66oo")"#, &r), ["foo"]);
    assert_eq!(exported(r#"exportPattern("^\u{66}oo")"#, &r), ["foo"]);
    // A raw string keeps its backslash, whatever its delimiters.
    assert_eq!(exported(r#"exportPattern(r"(^a\.b)")"#, &r), ["a.b"]);
    assert_eq!(exported(r#"exportPattern(R'--[^a\.b]--')"#, &r), ["a.b"]);
    // as.character() of a symbol is its name.
    assert_eq!(exported("exportPattern(foo)", &r), [".foo", "foo"]);
}

#[test]
fn every_pattern_of_every_call_counts() {
    let r = defs(&["foo", "bar", "baz", "qux"]);
    assert_eq!(exported(r#"exportPattern("^f", "^q")"#, &r), ["foo", "qux"]);
    assert_eq!(exported("exportPattern(\"^f\")\nexportPattern(pattern = \"z$\")\nexport(bar)\n", &r), ["bar", "baz", "foo"]);
}

#[test]
fn a_pattern_matches_what_it_matches_in_r() {
    let r = defs(&["foo", ".foo", "w", "f1"]);
    // Rust's regex crate rejects a leading star; in R it repeats nothing and matches every name.
    assert_eq!(exported(r#"exportPattern("*")"#, &r), [".foo", "f1", "foo", "w"]);
    assert_eq!(exported(r#"exportPattern("*oo")"#, &r), [".foo", "foo"]);
    // A backslash in brackets is itself in R, so this is a backslash or a w.
    assert_eq!(exported(r#"exportPattern("[\\w]")"#, &r), ["w"]);
}

#[test]
fn the_names_r_never_exports_are_not_exported_by_a_pattern() {
    let hooks = [
        ".onLoad", ".onAttach", ".First.lib", ".packageName", ".conflicts.OK", ".noGenerics", ".onUnload", ".Last.lib", "f",
    ];
    // R's stop list leaves out .onUnload and .Last.lib.
    assert_eq!(exported("exportPattern(\".\")", &defs(&hooks)), [".Last.lib", ".onUnload", "f"]);
    let s = summary(&package("exportPattern(\".\")", &defs(&hooks)), "release");
    assert_eq!((&s["n_exports"], &s["n_internal"]), (&json!(3), &json!(6)));
    // The list covers export() too.
    let both = "export(.onAttach)\nexportPattern(\"^f\")\n";
    assert_eq!(exported(both, &defs(&hooks)), ["f"]);
    assert_eq!(summary(&package(both, &defs(&hooks)), "release")["n_exports"], 1);
}

#[test]
fn a_package_without_a_pattern_reads_as_it_did() {
    let ns = "export(foo, .onAttach, dataset)\n";
    let r = defs(&["foo", ".onAttach", "bar"]);
    assert_eq!(exported(ns, &r), [".onAttach", "foo"]);
    let s = summary(&package(ns, &r), "release");
    assert_eq!((&s["n_exports"], &s["n_internal"]), (&json!(3), &json!(1)));
}

#[test]
fn a_pattern_that_cannot_be_read_leaves_the_answer_unknown() {
    // R rejects this pattern, so what it would export is not known.
    let ns = "export(foo)\nexportPattern(\"^(?!\\\\.)\")\nexportPattern(\"^q\")\n";
    let r = defs(&["foo", "qux", "bar", ".onLoad"]);
    let f = flags(ns, &r);
    assert_eq!((&f["foo"], &f["qux"]), (&json!(true), &json!(true)));
    assert_eq!(f["bar"], Value::Null);
    assert_eq!(f[".onLoad"], false);
    let s = summary(&package(ns, &r), "release");
    for k in [
        "n_exports", "n_internal", "nse_surface_n", "nse_surface_frac", "n_fns_r_exported", "n_fns_r_not_exported",
        "loc_per_fn_exported_mean", "loc_per_fn_exported_median", "loc_per_fn_internal_mean", "loc_per_fn_internal_median",
        "npars_exported_mean", "npars_exported_median",
    ] {
        assert!(s.get(k).is_some(), "{k} is still reported");
        assert_eq!(s[k], Value::Null, "{k}");
    }
    assert_eq!(s["export_patterns"], 2);
    // Neither is one R does not parse, nor an argument that is code.
    for ns in [r#"exportPattern("^\.f")"#, r#"exportPattern(c("^f", "^q"))"#, r#"exportPattern("")"#] {
        assert_eq!(flags(ns, &r)["foo"], Value::Null, "{ns}");
    }
    // With every function settled by name, there is nothing the pattern could change.
    let s = summary(&package(ns, &defs(&["foo", "qux"])), "release");
    assert_eq!((&s["n_fns_r_exported"], &s["n_exports"]), (&json!(2), &json!(2)));
}

#[test]
fn a_pattern_only_exports_names_the_package_defines() {
    // A function stored inside an object is not a name of the namespace.
    let r = "foo <- function() 1\nfoo$bar <- function() 2\n\"foo<-\" <- function(x, value) x\n";
    assert_eq!(exported("exportPattern(\"^f\")", r), ["foo", "foo<-"]);
}

#[test]
fn n_exports_counts_every_name_a_pattern_exports() {
    // However it is written, and whether or not it is a function, as export() entries count.
    let r = "one <-\n  function(x) x\n\"two<-\" <- function(x, value) x\nthree <- four <- function() 1\n\
             5 -> five\nsix <- c(1, 2)\nsix$a <- 3\nsix <- 4\n.seven <- 7\n";
    let s = summary(&package(r#"exportPattern("^[^\\.]")"#, r), "release");
    assert_eq!(s["n_exports"], 6);
    // One named and one matched is one export, and a name in export() counts wherever it is defined.
    let s = summary(&package("export(one, elsewhere)\nexportPattern(\"^one$\")\n", r), "release");
    assert_eq!(s["n_exports"], 2);
}

/// Functions a line scan for `name <- function(` misses, two names defined twice, and one
/// function that is stored in an object.
const MANY_SHAPES: &str = "one <-\n  function(x) x\n\"two<-\" <- function(x, value) x\n.three <-\n  function() 1\n\
                           .four <- function() 1\n.four <- function() 2\nx <- list()\nx$five <- function() 3\n\
                           six <- function() 1\nsix <- function() 2\n";

#[test]
fn with_a_pattern_the_function_counts_add_up_to_the_function_records() {
    let recs = records(&package(r#"exportPattern("^[^\\.]")"#, MANY_SHAPES), "release");
    let fns = |exported: bool| recs.iter().filter(|r| r["rec"] == "function" && r["exported"] == exported).count();
    assert_eq!((fns(true), fns(false)), (4, 4));
    let s = &recs[0];
    assert_eq!(s["n_fns_r"], 8);
    assert_eq!(s["n_fns_r_exported"], 4);
    assert_eq!(s["n_fns_r_not_exported"], 4);
    // The two beside each other count names, however often one is defined: .three, .four and
    // x$five are internal, and one, two<-, six and the list x are exports.
    assert_eq!(s["n_internal"], 3);
    assert_eq!(s["n_exports"], 4);
}

#[test]
fn without_a_pattern_n_internal_still_counts_one_line_definitions() {
    let s = summary(&package("export(one, six)\n", MANY_SHAPES), "release");
    assert_eq!((&s["n_exports"], &s["n_internal"]), (&json!(2), &json!(1)));
    assert_eq!((&s["n_fns_r_exported"], &s["n_fns_r_not_exported"]), (&json!(3), &json!(5)));
}

#[test]
fn a_pattern_counts_toward_the_nse_surface() {
    let r = "quoted <- function(x) {\n  substitute(x)\n}\nplain <- function(x) {\n  x\n}\n.own <- function(x) {\n  quote(x)\n}\n";
    let s = summary(&package(r#"exportPattern("^[^\\.]")"#, r), "release");
    assert_eq!(s["nse_surface_n"], 1);
    assert_eq!(s["nse_surface_frac"], 0.5);
}

#[test]
fn with_a_pattern_the_nse_surface_reads_the_functions_themselves() {
    // On its own line, quoted, defined twice, and one that only stands before a call to quote().
    let r = "late <-\n  function(x) {\n  substitute(x)\n}\n\"set<-\" <- function(x, value) eval(value)\n\
             twice <- function(x) quote(x)\ntwice <- function(x) bquote(x)\n\
             plain <- function(x) x\n.own <- function(x) {\n  quote(x)\n}\n";
    let s = summary(&package(r#"exportPattern("^[^\\.]")"#, r), "release");
    assert_eq!(s["n_exports"], 4);
    assert_eq!(s["nse_surface_n"], 3);
    assert_eq!(s["nse_surface_frac"], 0.75);
    // Without a pattern the figures stay as they were: twice, and plain with the lines after it.
    let s = summary(&package("export(late, \"set<-\", twice, plain)\n", r), "release");
    assert_eq!((&s["nse_surface_n"], &s["nse_surface_frac"]), (&json!(2), &json!(0.5)));
}

const MAN: &str = "\\name{hello}\n\\alias{hello}\n\\title{Hi}\n\\usage{hello(x, y)}\n\\arguments{\\item{x}{A number.}}\n\
                   \\value{A number.}\n\\examples{hello(1)}\n";

/// One documented and tested function, one undocumented, one hidden, and an object.
fn documented(namespace: &str) -> Tree {
    tree(&[
        ("DESCRIPTION", DESC),
        ("NAMESPACE", namespace),
        ("R/a.R", "hello <- function(x, y) x\nbye <- function(x) x\n.own <- function(x) x\nlimits <- c(0, 1)\n.onLoad <- function(...) 1\n"),
        ("man/hello.Rd", MAN),
        ("man/own.Rd", "\\name{own}\n\\alias{.own}\n\\title{Own}\n\\usage{.own(x)}\n"),
        ("tests/a.R", "hello(1)\n.own(1)\n"),
    ])
}

const MEASURES: [&str; 6] = [
    "roxygen_doc_coverage", "undocumented_params_rate", "value_doc_rate", "exported_fn_test_linkage",
    "examples_coverage_fn", "examples_coverage_fn_basis",
];

fn measures(s: &Value) -> Vec<Value> {
    MEASURES.iter().map(|k| s.get(*k).unwrap_or_else(|| panic!("{k} is reported")).clone()).collect()
}

#[test]
fn the_help_and_test_measures_take_everything_the_package_exports() {
    // hello, bye and limits are exported: one of three has a page and a test.
    let by_pattern = summary(&documented("exportPattern(\"^[[:alpha:]]\")\n"), "release");
    let third = 1.0 / 3.0;
    assert_eq!(measures(&by_pattern), [json!(third), json!(0.5), json!(1.0), json!(third), json!(1.0), json!("exports")]);
    // However the names get there, and with a hook the package can't export in the list.
    for ns in [
        "export(hello, bye, limits)\n",
        "export('hello', \"bye\")\nexport(`limits`)\n",
        "export(hello, .onLoad)\nexportPattern(\"^bye\", \"^l\")\n",
    ] {
        assert_eq!(measures(&summary(&documented(ns), "release")), measures(&by_pattern), "{ns}");
    }
    // A pattern that matches nothing exports nothing, which is known.
    let none = summary(&documented("exportPattern(\"^z\")\n"), "release");
    assert_eq!(measures(&none), [Value::Null, Value::Null, Value::Null, Value::Null, json!(0.5), json!("not_internal")]);
}

#[test]
fn the_help_and_test_measures_are_unknown_when_the_exports_are() {
    let s = summary(&documented("export(hello)\nexportPattern(\"^(?!h)\")\n"), "release");
    assert_eq!(measures(&s), vec![Value::Null; 6]);
    // Nothing is left for the pattern to decide when every name is in export() or on R's list.
    let all = "export(hello, bye, .own, limits)\nexportPattern(\"^(?!h)\")\n";
    assert_eq!(summary(&documented(all), "release")["roxygen_doc_coverage"], 0.5);
}

#[test]
fn a_pattern_adds_no_export_record() {
    let ns = "export(hello)\nexportPattern(\"^b\")\n";
    assert_eq!(export_records(&documented(ns)), ["hello"]);
}

fn export_records(t: &Tree) -> Vec<String> {
    let recs = records(t, "release").into_iter().filter(|r| r["rec"] == "export");
    recs.map(|r| r["symbol"].as_str().expect("a symbol").to_string()).collect()
}

// ---- names in quotes ----

#[test]
fn a_quoted_name_in_export_is_the_name_r_reads() {
    // parseNamespaceFile() in R 4.6.2 reads: foo bar don't ab raw plain %op% c<-
    let ns = "export('foo', \"bar\", 'don\\'t', \"a\\x62\", r\"(raw)\", plain)\nexport(`%op%`)\nexport('c<-', 'foo')\n";
    let r = "foo <- function() 1\nbar <- function() 1\nab <- function() 1\nraw <- function() 1\nplain <- function() 1\n\
             `%op%` <- function(x, y) 1\n\"c<-\" <- function(x, value) x\nown <- function() 1\n";
    let t = package(ns, r);
    assert_eq!(export_records(&t), ["%op%", "ab", "bar", "c<-", "don't", "foo", "plain", "raw"]);
    assert_eq!(exported(ns, r), ["%op%", "ab", "bar", "c<-", "foo", "plain", "raw"]);
    let s = summary(&t, "release");
    assert_eq!((&s["n_exports"], &s["n_internal"]), (&json!(8), &json!(1)));
    // A quoted name a pattern matches too is one export.
    let s = summary(&package("export('foo')\nexportPattern(\"^foo\")\n", r), "release");
    assert_eq!(s["n_exports"], 1);
}

#[test]
fn an_argument_of_export_that_is_not_quoted_is_read_as_before() {
    let ns = "export(new = old, c(j, k), foo.bar,\n  \"b\"\n)\n";
    assert_eq!(export_records(&package(ns, "")), ["b", "c(j, k)", "foo.bar", "new = old"]);
}

// ---- encodings ----

fn encoded(encoding: &str, namespace: &[u8]) -> Tree {
    let desc = format!("{DESC}{encoding}");
    tree_bytes(&[("DESCRIPTION", desc.as_bytes()), ("NAMESPACE", namespace), ("R/a.R", b"foo <- function() 1\nown <- function() 2\n")])
}

#[test]
fn a_namespace_that_is_not_utf_8_is_read() {
    // R takes a comment it can't convert, whatever DESCRIPTION declares.
    let comment = b"# Andr\xe9 wrote this\nexport(foo)\nimportFrom(stats, sd)\n";
    for encoding in ["", "Encoding: latin1\n", "Encoding: UTF-8\n", "Encoding: latin2\n", "Encoding: nonsense\n"] {
        let t = encoded(encoding, comment);
        let s = summary(&t, "release");
        assert_eq!((&s["n_exports"], &s["n_internal"], &s["import_from"]), (&json!(1), &json!(1), &json!(1)), "{encoding}");
        assert_eq!(export_records(&t), ["foo"], "{encoding}");
    }
    let t = encoded("", b"# Andr\xe9\nexportPattern(\"^f\")\n");
    let s = summary(&t, "release");
    assert_eq!((&s["export_patterns"], &s["n_exports"], &s["n_fns_r_exported"]), (&json!(1), &json!(1), &json!(1)));
}

#[test]
fn a_declared_latin_1_namespace_gives_its_names_in_full() {
    let name = b"export(\"caf\xe9\", foo)\n";
    for encoding in ["Encoding: latin1\n", "Encoding: ISO-8859-1\n"] {
        assert_eq!(export_records(&encoded(encoding, name)), ["café", "foo"], "{encoding}");
    }
    // Without the declaration the letter is lost and the rest is not.
    assert_eq!(export_records(&encoded("", name)), ["caf\u{fffd}", "foo"]);
    // A file that is UTF-8 is read as UTF-8, whatever DESCRIPTION declares.
    assert_eq!(export_records(&encoded("Encoding: latin1\n", "export(\"café\", foo)\n".as_bytes())), ["café", "foo"]);
    // The declaration is found in a DESCRIPTION that is not UTF-8 either.
    let desc = b"Package: fixpkg\nVersion: 1.0.0\nEncoding: latin1\nAuthor: Andr\xe9\n";
    let t = tree_bytes(&[("DESCRIPTION", desc), ("NAMESPACE", name)]);
    assert_eq!(export_records(&t), ["café", "foo"]);
}
