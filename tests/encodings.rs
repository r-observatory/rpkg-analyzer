// Which files that are not UTF-8 are decoded, and by which encoding.
mod common;
use common::*;
use serde_json::{json, Value};

// The byte 0x85 of the first line ends no line, whatever it stands for.
const R: &str = "# é\u{85}\ncafé <- function(x) {\n  x\n}\nplain <- function(x, y) x\n.own <- function() 1\n";
const RD: &str = "\\name{café}\n\\alias{café}\n\\title{É}\n\\usage{café(x)}\n\\arguments{\\item{x}{É.}}\n\\value{É.}\n\
                  \\examples{café(1)}\n";
const PLAIN_RD: &str = "\\name{plain}\n\\alias{plain}\n\\title{É}\n\\usage{plain(x, y)}\n";
const C: &str = "/* é */\nint twice(int x) {\n  return 2 * x;\n}\n";
const DESCRIPTION: &str = "Package: fixpkg\nVersion: 1.0.0\nLicense: GPL-3\nEncoding: latin1\nAuthor: André\n";

/// Each letter as its one Latin-1 byte.
fn latin1(text: &str) -> Vec<u8> {
    text.chars().map(|c| u8::try_from(u32::from(c)).expect("a Latin-1 letter")).collect()
}

fn utf8(text: &str) -> Vec<u8> {
    text.as_bytes().to_vec()
}

/// The package with every file but NAMESPACE written by `write`. Without a `namespace` it has none.
fn written(namespace: Option<&[u8]>, write: fn(&str) -> Vec<u8>) -> Tree {
    let (desc, r, cafe, plain, c, test) =
        (write(DESCRIPTION), write(R), write(RD), write(PLAIN_RD), write(C), write("# é\nplain(1, 2)\ncafé(1)\n"));
    let mut files: Vec<(&str, &[u8])> = vec![
        ("DESCRIPTION", &desc), ("R/a.R", &r), ("man/cafe.Rd", &cafe), ("man/plain.Rd", &plain), ("src/a.c", &c),
        ("tests/a.R", &test),
    ];
    files.extend(namespace.map(|n| ("NAMESPACE", n)));
    tree_bytes(&files)
}

/// Every record, without the figures that are sizes of files on disk or times.
fn comparable(t: &Tree) -> Vec<Value> {
    let mut all = records(t, "release");
    for r in &mut all {
        let r = r.as_object_mut().expect("an object");
        r.retain(|k, _| !k.contains("size") && !k.contains("bytes") && !k.starts_with("ms_"));
    }
    all
}

#[test]
fn a_package_whose_namespace_is_not_utf_8_is_decoded_whole() {
    let namespace = "# é\nexport(\"café\", plain)\n";
    let t = written(Some(&latin1(namespace)), latin1);
    let s = summary(&t, "release");
    assert_eq!((&s["package"], &s["version"], &s["license"]), (&json!("fixpkg"), &json!("1.0.0"), &json!("GPL-3")));
    assert_eq!((&s["n_exports"], &s["n_fns_r"], &s["n_fns_r_exported"]), (&json!(2), &json!(3), &json!(2)));
    assert_eq!((&s["loc_r"], &s["loc_src"], &s["n_fns_c"]), (&json!(6), &json!(4), &json!(1)));
    assert_eq!((&s["roxygen_doc_coverage"], &s["value_doc_rate"]), (&json!(1.0), &json!(0.5)));
    assert_eq!((&s["examples_coverage_fn"], &s["exported_fn_test_linkage"]), (&json!(0.5), &json!(1.0)));
    // It reads as it does once each file is saved again in UTF-8.
    assert_eq!(comparable(&t), comparable(&written(Some(namespace.as_bytes()), utf8)));
}

#[test]
fn a_package_is_decoded_whatever_its_namespace_says() {
    for namespace in [Some("exportPattern(\"^[^.]\")\n"), Some("export(plain)\n"), Some("import(stats)\n"), None] {
        let namespace = namespace.map(str::as_bytes);
        let t = written(namespace, latin1);
        let s = summary(&t, "release");
        assert_eq!((&s["package"], &s["license"], &s["encoding"]), (&json!("fixpkg"), &json!("GPL-3"), &json!("latin1")));
        assert_eq!((&s["loc_r"], &s["loc_src"], &s["n_fns_r"], &s["n_fns_c"]), (&json!(6), &json!(4), &json!(3), &json!(1)));
        assert_eq!(comparable(&t), comparable(&written(namespace, utf8)));
    }
}

#[test]
fn a_letter_of_unknown_encoding_costs_only_itself() {
    // R keeps its bytes when no Encoding is given, and converts from any iconv() knows.
    for encoding in ["", "Encoding: UTF-8\n", "Encoding: latin2\n", "Encoding: no-such\n"] {
        let desc = latin1(&format!("{DESC}{encoding}Author: André\n"));
        let t = tree_bytes(&[
            ("DESCRIPTION", &desc), ("NAMESPACE", b"export(plain)\n"), ("R/a.R", &latin1(R)),
            ("man/plain.Rd", &latin1(PLAIN_RD)), ("src/a.c", &latin1(C)),
        ]);
        let recs = records(&t, "release");
        let s = &recs[0];
        assert_eq!((&s["package"], &s["license"]), (&json!("fixpkg"), &json!("GPL-3")), "{encoding}");
        assert_eq!((&s["loc_r"], &s["loc_src"], &s["loc_docs"]), (&json!(6), &json!(4), &json!(4)), "{encoding}");
        assert_eq!((&s["n_fns_r_exported"], &s["roxygen_doc_coverage"]), (&json!(1), &json!(1.0)), "{encoding}");
        let dcf = recs.iter().find(|r| r["rec"] == "dcf").expect("a dcf record").to_string();
        assert!(dcf.contains("Andr\u{fffd}"), "{dcf}");
    }
}

#[test]
fn a_call_that_names_a_package_whose_description_is_not_utf_8_is_an_edge() {
    let t = tree_bytes(&[("DESCRIPTION", &latin1(DESCRIPTION)), ("R/a.R", b"f <- function() 1\ng <- function() fixpkg::f()\n")]);
    assert_eq!(summary(&t, "release")["net_n_edges"], 1);
}

/// The names of the help pages found for a package that exports café by a pattern.
fn documented(encoding: &str, rd_line: &str) -> Value {
    let desc = format!("{DESC}{encoding}");
    let rd = latin1(&format!("\\name{{cafe}}\n{rd_line}\n\\alias{{café}}\n\\title{{T}}\n"));
    let t = tree_bytes(&[
        ("DESCRIPTION", desc.as_bytes()), ("NAMESPACE", b"exportPattern(\"^c\")\n"),
        ("R/a.R", "café <- function() 1\n".as_bytes()), ("man/cafe.Rd", &rd),
    ]);
    summary(&t, "release")["roxygen_doc_coverage"].clone()
}

#[test]
fn an_rd_file_is_decoded_by_its_own_encoding_first() {
    // parse_Rd() in R 4.6.2 finds the alias café in the first five and not in the others.
    for (encoding, line) in [
        ("Encoding: latin1\n", ""),
        ("", "\\encoding{latin1}"),
        ("Encoding: UTF-8\n", "\\encoding{latin1}"),
        ("Encoding: UTF-8\n", "  \\encoding{ISO-8859-1} % by hand"),
        ("Encoding: latin1\n", "% \\encoding{UTF-8}"),
    ] {
        assert_eq!(documented(encoding, line), 1.0, "{encoding}{line}");
    }
    for (encoding, line) in [("", ""), ("Encoding: latin1\n", "\\encoding{UTF-8}"), ("Encoding: latin1\n", "\\encoding{UTF-8}\n\\encoding{latin1}")] {
        assert_eq!(documented(encoding, line), 0.0, "{encoding}{line}");
    }
}

#[test]
fn only_text_that_r_reads_is_decoded() {
    let with = |files: &[(&str, &[u8])]| {
        let mut all: Vec<(&str, &[u8])> = vec![("DESCRIPTION", DESC.as_bytes())];
        all.extend(files);
        summary(&tree_bytes(&all), "release")["loc_total"].clone()
    };
    let bytes: &[u8] = b"a \xe9\nb\n";
    // A file of some other kind may not be text at all.
    assert_eq!(with(&[("tests/saved.bin", bytes), ("src/data.dat", bytes), ("man/figures/f.webp", bytes)]), 0);
    for file in ["R/a.R", "R/a.r", "R/a.S", "R/a.q", "man/a.Rd", "tests/a.R", "src/a.c", "src/a.h", "src/a.cpp", "src/a.f", "src/a.f95"] {
        assert_eq!(with(&[(file, bytes)]), 2, "{file}");
    }
}

#[test]
fn the_debug_output_reads_the_same_package() {
    // The overview page is known by the package's name, which is in a DESCRIPTION in Latin-1.
    let desc = latin1(DESCRIPTION);
    let t = tree_bytes(&[("DESCRIPTION", &desc), ("man/a.Rd", b"\\name{fixpkg-package}\n\\alias{fixpkg-package}\n\\title{T}\n")]);
    let out = run(&["--explain", t.path(), "--input-kind", "release"]);
    let recs: Vec<Value> = out.stdout.split(|b| *b == b'\n').filter_map(|l| serde_json::from_slice(l).ok()).collect();
    assert_eq!(recs.iter().find(|r| r["rec"] == "rd_page").expect("a page")["package_overview"], true);
}

#[test]
fn a_pattern_with_a_lost_letter_is_not_read() {
    // No Encoding says what the letter is, so what it matches is not known.
    let namespace = latin1("export(plain)\nexportPattern(\"^é\")\n");
    let t = tree_bytes(&[("DESCRIPTION", DESC.as_bytes()), ("NAMESPACE", &namespace), ("R/a.R", R.as_bytes())]);
    assert_eq!(summary(&t, "release")["n_exports"], Value::Null);
}

#[test]
fn a_dataset_s_source_is_decoded_with_its_help_page() {
    let rd = latin1("\\name{d}\n\\alias{d}\n\\docType{data}\n\\title{D}\n\\encoding{latin1}\n\\source{Université}\n");
    let t = tree_bytes(&[("DESCRIPTION", DESC.as_bytes()), ("data/d.csv", b"a,b\n1,2\n"), ("man/d.Rd", &rd)]);
    for args in [&[t.path(), "--input-kind", "release"][..], &["--datasets", t.path()]] {
        let out = String::from_utf8(run(args).stdout).expect("utf-8 output");
        let recs: Vec<Value> = out.lines().map(|l| serde_json::from_str(l).expect("a record")).collect();
        let dataset = recs.iter().find(|r| r["rec"] == "dataset").expect("a dataset record");
        assert_eq!(dataset["dataset_doc_source"], "Université", "{args:?}");
    }
}
