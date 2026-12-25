// Which files are a package's R code: those of R/, R/unix and R/windows that R reads, whichever of
// its five endings they have (list_files_with_type(type = "code") in tools). Every figure about the
// R code reads the same ones.
mod common;
use common::*;
use serde_json::{json, Value};

/// Something for every figure that reads R code.
const CODE: &str = r#"# a comment
.onLoad <- function(libname, pkgname) {
  writeLines("hi", file.path(tempdir(), "x"))
  download.file("https://example.org", "y")
}

twice <- function(x, n = 2) {
    if (n > 1 && T) helper(x) else substitute(x)
}
helper <- function(x) {
  old <- options(digits = 3)
  on.exit(options(old))
  library(stats)
  print(x)
  count <<- 1:length(x)
  eval(parse(text = "x"))
  other:::hidden(.Internal(inspect(x)))
  .Call(C_twice, x)
}
offline <- function() skip_on_cran()
setClass("A")
gone <- function() .Deprecated("twice")
"#;

/// A package whose R code is `CODE` in the one file `path`.
fn package(path: &str) -> Vec<Value> {
    let t = tree(&[
        ("DESCRIPTION", DESC),
        ("NAMESPACE", "export(twice)\n"),
        ("src/twice.c", "SEXP twice(SEXP x) {\n  return x;\n}\n"),
        ("tests/testthat/test-a.R", "test_that(\"a\", {\n  offline()\n  expect_true(TRUE)\n})\n"),
        (path, CODE),
    ]);
    let mut records = records(&t, "release");
    for r in &mut records {
        // What names the file or its ending is all that may differ.
        for key in ["file", "lang_breakdown", "all_languages"] {
            r.as_object_mut().expect("a record").remove(key);
        }
    }
    records
}

fn read_files(files: &[&str]) -> (Value, Vec<String>) {
    let mut tree_files = vec![("DESCRIPTION", DESC)];
    tree_files.extend(files.iter().map(|f| (*f, "f <- function(x) x\n")));
    let records = records(&tree(&tree_files), "release");
    let read = records.iter().filter(|r| r["rec"] == "function").map(|r| r["file"].as_str().unwrap().to_string());
    (records[0].clone(), read.collect())
}

#[test]
fn every_figure_reads_r_code_whatever_its_ending() {
    let in_r = package("R/a.R");
    let s = &in_r[0];
    assert_eq!(s["n_fns_r"], 5);
    assert_eq!(s["net_n_edges"], 1);
    assert_eq!(s["n_test_blocks_cran_skipped"], 1);
    assert_eq!(s["install_time_side_effect_surface"]["onLoad_network"], true);
    for path in ["R/a.r", "R/a.S", "R/a.s", "R/a.q", "R/unix/a.R", "R/windows/a.q"] {
        assert_eq!(package(path), in_r, "{path}");
    }
}

#[test]
fn only_the_files_r_reads_are_r_code() {
    let (s, read) = read_files(&[
        "R/a.R", "R/bootfuns.q", "R/unix/b.S", "R/windows/c.r", "R/0.s", "R/mac/l.R", "R/aqua/m.R",
        // R passes these over.
        "R/old/d.R", "R/unix/old/e.R", "R/_f.R", "R/.g.R", "R/README", "R/h.R.save", "R/i.Rmd", "src/j.s", "inst/R/k.R",
    ]);
    assert_eq!(read, ["R/0.s", "R/a.R", "R/aqua/m.R", "R/bootfuns.q", "R/mac/l.R", "R/unix/b.S", "R/windows/c.r"]);
    assert_eq!(s["files_r"], 7);
    assert_eq!(s["loc_r"], 7);
}

#[test]
fn a_file_is_code_by_the_endings_q_and_s_where_r_or_an_assembler_reads_it() {
    let one_line = |path: &str| {
        let s = summary(&tree(&[("DESCRIPTION", ""), (path, "1\n")]), "release");
        s["language_categories"].clone()
    };
    for path in ["R/a.q", "R/unix/a.s", "R/a.S", "src/a.s", "src/a.S", "inst/asm/a.s"] {
        assert_eq!(one_line(path), json!({"code": 1, "other": 0}), "{path}");
    }
    // Genetics programs write their results to such files.
    for path in ["inst/extdata/run_K2.3.Q", "inst/extdata/a.q", "R/old/a.q", "tests/a.q"] {
        assert_eq!(one_line(path), json!({"other": 1}), "{path}");
    }
}

/// The figures that are 0 or false where the R code holds none of what they count, and a density.
#[cfg(unix)]
fn clean_or_null(t: &Tree) -> (Vec<Value>, Value) {
    let s = summary(t, "release");
    let counts = [
        "unsafe_pattern_score", "n_library_calls_in_r", "n_internal_calls", "n_global_assign", "n_native_calls",
        "triple_colon_count", "triple_colon_pkgs",
    ];
    let surface = &s["install_time_side_effect_surface"];
    let mut values: Vec<Value> = counts.iter().map(|k| s[*k].clone()).collect();
    values.extend([surface["onLoad_file_write"].clone(), surface["onLoad_network"].clone()]);
    (values, s["deprecated_idiom_density"].clone())
}

#[test]
#[cfg(unix)]
fn what_could_not_be_read_is_not_reported_clean() {
    let mut clean = vec![json!(0); 7];
    clean.extend([json!(false), json!(false)]);
    // A link to a file that is not there, as a repository can hold.
    let t = tree(&[("DESCRIPTION", DESC), ("R/sysdata.rda", "")]);
    std::os::unix::fs::symlink("../../shared/a.R", t.root.join("R/a.R")).expect("a link");
    assert_eq!(clean_or_null(&t), (vec![Value::Null; 9], Value::Null));
    std::fs::write(t.root.join("R/b.R"), "x <- 1\n").expect("a file beside it");
    assert_eq!(clean_or_null(&t), (clean.clone(), json!(0.0)));
    // No R code holds nothing unsafe, but has no lines to count it by.
    assert_eq!(clean_or_null(&tree(&[("DESCRIPTION", DESC), ("data/a.csv", "a\n1\n")])), (clean, Value::Null));
}
