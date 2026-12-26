// Columns of the summary that are read off the text of a file or off its name.
mod common;
use common::*;
use serde_json::{Value, json};

fn column(name: &str, files: &[(&str, &str)]) -> Value {
    let with_desc: Vec<(&str, &str)> = [("DESCRIPTION", DESC)].iter().chain(files).copied().collect();
    summary(&tree(&with_desc), "release")[name].clone()
}

#[test]
fn a_library_is_what_follows_an_l_that_begins_a_word() {
    let libraries = |file: &str, text: &str| column("compiled_external_lib_exposure", &[(file, text)]);
    // What autoconf writes into each script for its own options.
    let options = "  -libdir | --libdir | --libdi | --libd)\n  -libdir=* | --libdir=* | --libdi=*)\n  \
                   -libexecdir | --libexecdir | --libexecdi)\n  -localedir | --localedir | --localedi)\n  \
                   -localstatedir | --localstatedir)\n  -x-libraries | --x-libraries | --x-librarie)\n";
    assert_eq!(libraries("configure", options), json!([]));
    assert_eq!(libraries("configure", &format!("{options}LIBS=\"-lgsl -lgslcblas\"\n")), json!(["gsl", "gslcblas"]));
    assert_eq!(libraries("src/Makevars", "PKG_LIBS = -L../lib-local -lz\n"), json!("z"));
    assert_eq!(libraries("src/Makevars", "PKG_LIBS=-lcurl\n"), json!("curl"));
    assert_eq!(libraries("src/Makevars", "PKG_LIBS = $(A)-lm -Wl,-lpthread '-lssl'\n"), json!(["m", "pthread", "ssl"]));
    assert_eq!(libraries("configure.ac", "AC_CHECK_LIB(z, inflate)\n"), json!("z"));
}

#[test]
fn javascript_is_not_java() {
    let java = |text: &str| {
        let desc = format!("{DESC}SystemRequirements: {text}\n");
        summary(&tree(&[("DESCRIPTION", &desc)]), "release")["sysreq_has_java"].clone()
    };
    for text in ["Java (>= 8)", "java", "OpenJDK/Java", "a JavaScript engine and Java"] {
        assert_eq!(java(text), true, "{text}");
    }
    for text in ["JavaScript", "a Javascript enabled browser", "GNU make"] {
        assert_eq!(java(text), false, "{text}");
    }
}

#[test]
fn comment_lines_of_rust_count() {
    let rust = "//! The crate.\n/// One.\nfn one() {} // not a line of its own\n/* a\n   /* b */\n   c */\nfn two() {}\n";
    let lines = |path: &str| column("comment_lines_src", &[(path, rust)]);
    assert_eq!(lines("src/rust/src/lib.rs"), 5);
    assert_eq!(lines("src/rust/vendor/a/src/lib.rs"), 5, "a file under src/ counts, vendored or not");
}

#[test]
fn a_letter_in_the_first_column_is_a_comment_in_fixed_form_only() {
    let fixed = "c one\nC two\n* three\n! four\n      call f(x)\n";
    let free = "! one\ncall f(x)\ncontains\nCharacter(2) :: a\n  ! two\n";
    let lines = |path: &str, text: &str| column("comment_lines_src", &[(path, text)]);
    for path in ["src/a.f", "src/a.F", "src/a.for", "src/a.f77"] {
        assert_eq!(lines(path, fixed), 4, "{path}");
    }
    for path in ["src/a.f90", "src/a.F90", "src/a.f95", "src/a.f03", "src/a.f08"] {
        assert_eq!(lines(path, free), 2, "{path}");
    }
}

#[test]
fn a_translation_is_a_language_and_not_the_template() {
    let languages = |paths: &[&str]| {
        let files: Vec<(&str, &str)> = paths.iter().map(|p| (*p, "")).collect();
        column("translations", &files)
    };
    assert_eq!(languages(&["po/R-fixpkg.pot", "po/fixpkg.pot"]), json!([]));
    assert_eq!(
        languages(&["po/R-de.po", "po/de.po", "po/R-pt_BR.po", "po/R-en@quot.po", "po/RGui-ko.po", "po/R-fixpkg.pot"]),
        json!(["de", "en@quot", "ko", "pt_BR"])
    );
}
