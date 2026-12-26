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
fn an_option_of_a_command_is_no_library() {
    let commands = [
        "if test \"$a\" -lt 2 || test \"$b\" -le 3; then",
        "if [ $a -lt 2 ]",
        "ls -la src; x=`ls -ld src`; grep -li main src/*.c | wc -lw",
        "case $host in *-linux*) ;; *-lang*) ;; esac",
        "$CC -lang=c a.c; mpicc -libs; mpicc -lib; mpicc -ldflags",
    ];
    for file in ["configure", "configure.ac", "src/Makevars"] {
        for command in commands {
            let found = column("compiled_external_lib_exposure", &[(file, &format!("{command}\n"))]);
            assert_eq!(found, json!([]), "{file}: {command}");
        }
    }
    let tools = "tools -lz\nLIBS=\"-lt -ltiff -le -lexpat -ld -ldl\"\n";
    assert_eq!(column("compiled_external_lib_exposure", &[("configure", tools)]), json!(["z", "tiff", "expat", "dl"]));
}

#[test]
fn the_name_of_a_library_may_hold_a_dot_and_a_plus() {
    let text = "# Needs -lz.\nPKG_LIBS = -lglib-2.0 -lstdc++ -lc++ -lpcre2-8 -lpython3.$(MINOR) -ljags-$(MAJOR)\n";
    assert_eq!(
        column("compiled_external_lib_exposure", &[("src/Makevars", text)]),
        json!(["z", "glib-2.0", "stdc++", "c++", "pcre2-8", "python3", "jags-"])
    );
    assert_eq!(column("compiled_external_lib_exposure", &[("configure.ac", "AC_CHECK_LIB(gtk-3.0, main)\n")]), "gtk-3.0");
}

#[test]
fn a_library_in_the_default_of_a_shell_variable_counts() {
    let text = "PKG_LIBS=\"${PKG_LIBS:--lodbc}\"\n./configure --lz --libdir=x\nOS=${OS:-linux}\n";
    assert_eq!(column("compiled_external_lib_exposure", &[("configure", text)]), "odbc");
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
    let lines = |field: &str, path: &str| column(field, &[(path, rust)]);
    assert_eq!(lines("comment_lines_src", "src/rust/src/lib.rs"), 5);
    assert_eq!(lines("comment_lines_src", "src/rust/vendor/a/src/lib.rs"), 5, "a file under src/ counts, vendored or not");
    assert_eq!(lines("comment_lines_tests", "tests/rust/a.rs"), 5);
}

#[test]
fn a_letter_in_the_first_column_is_a_comment_in_fixed_form_only() {
    let fixed = "c one\nC two\n* three\n! four\n      call f(x)\n";
    let free = "! one\ncall f(x)\ncontains\nCharacter(2) :: a\n  ! two\n";
    for (field, folder) in [("comment_lines_src", "src"), ("comment_lines_tests", "tests")] {
        let lines = |file: &str, text: &str| column(field, &[(&format!("{folder}/{file}"), text)]);
        for file in ["a.f", "a.F", "a.for", "a.f77"] {
            assert_eq!(lines(file, fixed), 4, "{folder}/{file}");
        }
        for file in ["a.f90", "a.F90", "a.f95", "a.f03", "a.f08"] {
            assert_eq!(lines(file, free), 2, "{folder}/{file}");
        }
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
