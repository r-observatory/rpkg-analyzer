// How files that are not UTF-8 are read: by which encoding, and which are no text.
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
    // parse_Rd() in R 4.6.2 finds the alias café in the first nine and not in the others.
    for (encoding, line) in [
        ("Encoding: latin1\n", ""),
        ("", "\\encoding{latin1}"),
        ("Encoding: UTF-8\n", "\\encoding{latin1}"),
        ("Encoding: UTF-8\n", "  \\encoding{ISO-8859-1} % by hand"),
        ("Encoding: iso8859-1\n", ""),
        ("", "\\encoding{ISO_8859-1}"),
        ("", "\\encoding{CP1252}"),
        ("", "\\encoding{Windows-1252}"),
        ("Encoding: latin1\n", "% \\encoding{UTF-8}"),
    ] {
        assert_eq!(documented(encoding, line), 1.0, "{encoding}{line}");
    }
    for (encoding, line) in [("", ""), ("Encoding: latin1\n", "\\encoding{UTF-8}"), ("Encoding: latin1\n", "\\encoding{UTF-8}\n\\encoding{latin1}")] {
        assert_eq!(documented(encoding, line), 0.0, "{encoding}{line}");
    }
}

/// A package with an é in every file of text it has.
fn with_an_accent_everywhere(encoding: &str, write: fn(&str) -> Vec<u8>) -> Tree {
    let texts = [
        ("DESCRIPTION", format!("{DESC}{encoding}SystemRequirements: é\n")),
        ("README.md", "# é\n\nfour words in all\n".into()),
        ("NEWS.md", "# fixpkg 1.0.0\n\n- é\n\n# fixpkg 0.9.0\n\n- b\n".into()),
        ("LICENSE", "YEAR: 2020\nCOPYRIGHT HOLDER: é\n".into()),
        ("configure", "# é\nLIBS=-lz\n".into()),
        ("src/Makevars", "# é\nCXX_STD = CXX17\nPKG_CXXFLAGS = -fopenmp -O3\nPKG_LIBS = -lgsl\n".into()),
        ("src/Makevars.win", "# é\nPKG_CXXFLAGS = -ffast-math\n".into()),
        ("src/Makevars.in", "# é\nPKG_LIBS = -lblosc\n".into()),
        ("vignettes/a.Rnw", "é\n<<>>=\n1\n@\n".into()),
        ("vignettes/b.Rmd", "é %\\VignetteEngine{knitr::rmarkdown}\n".into()),
        ("inst/CITATION", "bibentry(\"Article\", title = \"é\", doi = \"10.1/a\")\n".into()),
        ("inst/www/a.html", "<p>é</p>\n<p>b</p>\n".into()),
        ("tests/a.Rout.save", "é\nb\n".into()),
        ("data/datalist", "é: one two\n".into()),
        (".github/workflows/a.yaml", "# é\non: pull_request\n".into()),
    ];
    let files: Vec<(&str, Vec<u8>)> = texts.iter().map(|(path, text)| (*path, write(text))).collect();
    tree_bytes(&files.iter().map(|(path, bytes)| (*path, bytes.as_slice())).collect::<Vec<_>>())
}

#[test]
fn every_file_of_text_is_read() {
    let declared = "Encoding: latin1\n";
    assert_eq!(comparable(&with_an_accent_everywhere(declared, latin1)), comparable(&with_an_accent_everywhere(declared, utf8)));
    for encoding in [declared, ""] {
        let s = summary(&with_an_accent_everywhere(encoding, latin1), "release");
        for (column, value) in [
            ("uses_openmp", json!(true)),
            ("cxx_standard_required", json!("C++17")),
            ("nonportable_compiler_flags_json", json!(["-O3", "-ffast-math"])),
            ("compiled_external_lib_exposure", json!(["gsl", "blosc", "z"])),
            ("readme_prose_length", json!(6)),
            ("news_structure_quality", json!(1.0)),
            ("news_up_to_date", json!(true)),
            ("citation_read", json!("literal")),
            ("loc_vignettes", json!(5)),
            ("vignette_dynamic", json!(true)),
            ("num_vignettes", json!(2)),
            ("datasets", json!(["one", "two"])),
            ("ci_pr_gated", json!(true)),
        ] {
            assert_eq!(s[column], value, "{column}, {encoding}");
        }
        assert_eq!(s["install_time_side_effect_surface"]["configure_loc"], 2);
        assert_eq!(s["all_languages"]["html"], 2);
        assert_eq!(s["all_languages"]["save"], 2);
    }
}

/// UTF-16 as Windows programs write it.
fn utf16(text: &str) -> Vec<u8> {
    "\u{feff}".chars().chain(text.chars()).collect::<String>().encode_utf16().flat_map(u16::to_le_bytes).collect()
}

#[test]
fn a_file_that_is_no_text_has_no_figure() {
    let header = utf16("#define A 1\r\n#define B 2\r\n");
    let t = tree_bytes(&[
        ("DESCRIPTION", DESC.as_bytes()), ("R/a.R", b"f <- function() 1\n"), ("src/a.h", b"int a;\n"),
        ("src/resource.h", &header), ("inst/extdata/x.q", b"\x01\x00\xe9\n\n\n"), ("tests/saved.bin", b"\x00\xff\n"),
    ]);
    let s = summary(&t, "release");
    assert_eq!((&s["loc_src"], &s["loc_tests"]), (&json!(1), &json!(0)));
    assert_eq!(s["all_languages"], json!({"(none)": 3, "R": 1, "h": 1}));

    let packed = utf16("License: MIT\n");
    let mut files: Vec<(&str, &[u8])> = vec![("DESCRIPTION", b"Package: fixpkg\nVersion: 1.0.0\nLicense: MIT + file LICENSE\n")];
    files.extend(["NAMESPACE", "LICENSE", "README.md", "NEWS.md", "configure", "src/Makevars", ".github/workflows/a.yaml"].map(|f| (f, packed.as_slice())));
    let s = summary(&tree_bytes(&files), "release");
    for column in [
        "license_file_completeness", "readme_prose_length", "news_structure_quality", "news_up_to_date", "uses_openmp",
        "cxx_standard_required", "nonportable_compiler_flags", "nonportable_compiler_flags_json", "compiled_external_lib_exposure",
        "ci_matrix_breadth", "ci_pr_gated", "n_exports",
    ] {
        assert_eq!(s[column], Value::Null, "{column}");
    }
    assert_eq!(s["install_time_side_effect_surface"]["configure_loc"], Value::Null);
}

#[test]
fn a_binary_file_without_a_nul_is_no_text_either() {
    let t = tree_bytes(&[
        ("DESCRIPTION", DESC.as_bytes()), ("inst/extdata/plink.bed", b"l\x1b\x01\xff\n\xfa\xfe\n"),
        ("src/dos.c", b"/* \xe9 */\r\n\x0c\tint a;\r\n\x1a"),
    ]);
    let s = summary(&t, "release");
    assert_eq!(s["all_languages"].get("bed"), None, "PLINK's file of genotypes");
    assert_eq!(s["loc_src"], json!(3), "a form feed and the end of file of DOS are in text");
}

#[test]
fn a_stray_control_character_costs_no_r_file() {
    let code = [b"# \xe9 \x01\n".as_slice(), &b"f <- function(x) x + 1\n".repeat(20)].concat();
    let t = tree_bytes(&[("DESCRIPTION", DESC.as_bytes()), ("R/a.R", &code)]);
    assert_eq!(summary(&t, "release")["loc_r"], json!(21));
}

#[test]
fn a_nul_in_text_that_is_utf_8_changes_nothing() {
    let t = tree_bytes(&[("DESCRIPTION", DESC.as_bytes()), ("R/a.R", b"f <- function() 1 # \0\ng <- function() f()\n")]);
    let s = summary(&t, "release");
    assert_eq!((&s["loc_r"], &s["net_n_edges"]), (&json!(2), &json!(1)));
}

#[test]
fn latin1_has_the_letters_of_windows_1252() {
    // As R shows a field it has marked as latin1. 0x81 is no letter there either.
    let desc = b"Package: fixpkg\nVersion: 1.0.0\nEncoding: latin1\nTitle: \x80 \x8a \x92 \x9f \xe9 \x81\n";
    let t = tree_bytes(&[("DESCRIPTION", desc), ("R/a.R", b"\x8a <- function() 1\n")]);
    let recs = records(&t, "release");
    let find = |rec: &str| recs.iter().find(|r| r["rec"] == rec).expect("a record");
    assert_eq!(find("dcf")["Title"], "€ Š ’ Ÿ é \u{81}");
    assert_eq!(find("function")["name"], "Š");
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
