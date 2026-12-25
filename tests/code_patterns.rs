// The code patterns that are counted one by one, each from the parsed code.
mod common;
use common::*;
use serde_json::{json, Value};

const COLUMNS: [&str; 12] = [
    "n_bare_t_f", "n_one_to_length", "n_library_in_function", "n_equals_na", "n_class_equals", "n_vector_op_in_condition",
    "n_absolute_paths", "n_download_without_mode", "n_eval_parse", "n_shell_paste", "n_setenv", "n_internal_function",
];

fn counts(r: &str) -> Value {
    summary(&tree(&[("DESCRIPTION", DESC), ("R/a.R", r)]), "release")
}

/// Checks that each piece of code, in a function with the argument x, counts so often in `column` and
/// nowhere else.
fn check(column: &str, cases: &[(&str, i64)]) {
    for (code, want) in cases {
        let s = counts(&format!("f <- function(x) {{\n  {code}\n}}\n"));
        for other in COLUMNS {
            assert_eq!(s[other], if other == column { *want } else { 0 }, "{other} of {code}");
        }
    }
}

#[test]
fn t_and_f_as_values() {
    check("n_bare_t_f", &[
        ("g(x, T)", 1),
        ("g(x, na.rm = T, F)", 2),
        ("if (T) x", 1),
        ("y <- F; !T | x", 2),
        ("x[T, `F`]", 2),
        ("function(y, drop = T) y", 1),
        ("TRUE; 'T'; \"F\"; TF; T1; .T", 0),
        // A name, and not the value.
        ("x$T; x@F; g(T = 1); T(x); T::y; y::F; x$T <- 1; T$x; T[1]", 0),
        // The function's own.
        ("T <- 1; T + x", 0),
        ("T + x; T <- 1", 1),
        ("T[1] <- x; g(T)", 0),
        ("F = x; function(y) F", 0),
        ("function(T, y = T) T", 0),
        ("\\(F) lapply(x, function(i) i + F)", 0),
        ("for (T in x) g(T)", 0),
        ("function(T) 1; T", 1),
        // Names of columns and symbols of a plot, but for the value of an argument.
        ("y ~ T + s(x, F)", 0),
        ("y ~ s(x, fx = T)", 1),
        ("quote(T); expression(T[0]); bquote(F == .(x)); substitute(T, x)", 0),
    ]);
    // The package's own, in any of its files.
    let t = tree(&[("DESCRIPTION", DESC), ("R/a.R", "f <- function(x) c(T, F, F)\n"), ("R/b.R", "T <- TRUE\n")]);
    assert_eq!(summary(&t, "release")["n_bare_t_f"], 2);
}

#[test]
fn one_to_the_length_of_something() {
    check("n_one_to_length", &[
        ("1:length(x)", 1),
        ("1:nrow(x); 1:ncol(x); 1:NROW(x); 1:NCOL(x)", 4),
        ("for (i in 1L:length(x)) i", 1),
        ("1:base::length(x); 1:(length(x)); 1:length(x) + 1", 3),
        ("1:(length(x) - 1); 2:length(x); 0:length(x); length(x):1; 1:x; 1:dim(x)[1]; seq_len(length(x))", 0),
        ("'1:length(x)' # 1:length(x)", 0),
        ("1:other::length(x)", 0),
    ]);
}

#[test]
fn library_in_a_function() {
    check("n_library_in_function", &[
        ("library(stats)", 1),
        ("if (!require(\"stats\")) base::library(stats)", 2),
        ("suppressMessages(library(stats))", 1),
        ("sapply(x, function(i) require(i))", 1),
        ("requireNamespace(\"stats\"); loadNamespace(\"stats\"); sapply(x, library); other::library(x)", 0),
        ("\"library(stats)\" # library(stats)", 0),
    ]);
    let top = "library(stats)\nif (TRUE) require(stats)\nlocal({ library(stats) })\n";
    assert_eq!(counts(top)["n_library_in_function"], 0);
    assert_eq!(counts(&format!("{top}setMethod(\"show\", \"A\", function(object) library(stats))\n"))["n_library_in_function"], 1);
}

#[test]
fn a_comparison_with_na() {
    check("n_equals_na", &[
        ("x == NA; NA != x; x == (NA)", 3),
        ("x[x == NA_integer_]; x == NA_real_; x == NA_character_; x == NA_complex_", 4),
        ("x == \"NA\"; is.na(x); x %in% NA; x > NA; x == is.na(NA); g(x = NA); NA <- x", 0),
        ("\"x == NA\" # x == NA", 0),
    ]);
}

#[test]
fn a_class_compared_with_a_name() {
    check("n_class_equals", &[
        ("class(x) == \"a\"; \"a\" != class(x); if (class(x) == 'a') 1", 3),
        ("base::class(x) == \"a\"; (class(x)) == \"a\"; x |> class() == \"a\"", 3),
        ("class(x)[1] == \"a\"; class(x) == class(x); class(x) %in% \"a\"; inherits(x, \"a\"); any(class(x) == x)", 0),
        ("oldClass(x) == \"a\"; other::class(x) == \"a\"; class == \"a\"", 0),
    ]);
}

#[test]
fn an_operator_for_vectors_in_a_condition() {
    check("n_vector_op_in_condition", &[
        ("if (x & g(x)) 1", 1),
        ("while (x | g(x)) 1", 1),
        ("if (x) 1 else if (x & 1) 2", 1),
        // Each of them counts.
        ("if (x & g(x) & 1) 1", 2),
        ("if (!(x | g(x))) 1", 1),
        ("if ((x & 1) || !(x | 2)) 1", 2),
        ("if (x && (x | 1)) 1", 1),
        ("if (any(x & 1)) 1", 0),
        ("if (x[x & 1]) 1", 0),
        ("if (x && 1 || 2) x & 1 else x | 1", 0),
        ("if ((x & 1) == 3) 1", 0),
        ("x & 1; ifelse(x | 1, 1, 2); while (TRUE) x & 1", 0),
        ("if (sapply(x, function(i) i & 1)) 1", 0),
    ]);
}

#[test]
fn a_path_on_one_computer() {
    check("n_absolute_paths", &[
        (r#"g("/home/me/data.csv"); '/Users/me/x'"#, 2),
        (r#"g("C:\\data\\x.csv"); g("d:/x"); g("C:\\\\data")"#, 3),
        (r#"g(r"(C:\data)"); g(R"---[/home/me/x]---")"#, 2),
        (r#"function(path = "/home/me") path"#, 1),
        (r#"g("/root/x", "/mnt/disk/x", "/Volumes/disk/x")"#, 3),
        (r#"g("/", "/dev/null", "/tmp", "/tmp/x", "/usr/bin/R", "/etc/hosts", "/proc/cpuinfo")"#, 0),
        (r#"g("https://a.org/home/me", "file:///home/me", "ftp://x", "~/x", "home/me", "./home/me")"#, 0),
        (r#"g("/home", "/home/", "/Users/", "C:", "C:/", "C:\\", "/homes/x", "/users/me", "/home/ is", "//home/me")"#, 0),
        (r#"g("C:\t", "a:b", "CC:/x", " C:/x", "x C:/x")"#, 0),
        ("\"a\" # \"/home/me/x\"", 0),
        // A name, and not a value.
        (r#"g("/home/me/x" = 1); x$"/home/me/x"; `/home/me/x`"#, 0),
    ]);
}

#[test]
fn a_download_without_a_mode() {
    check("n_download_without_mode", &[
        ("download.file(x, \"y\")", 1),
        ("utils::download.file(x, \"y\", quiet = TRUE)", 1),
        ("download.file(url = x, destfile = \"y\", method = \"auto\", TRUE)", 1),
        ("download.file(x, \"y\", mode = \"wb\"); download.file(x, \"y\", mode = \"w\"); download.file(x, \"y\", mo = \"wb\")", 0),
        // The fifth argument is the mode, or the first after four that are named.
        ("download.file(x, \"y\", \"auto\", TRUE, \"wb\"); download.file(x, \"y\", quiet = TRUE, \"auto\", \"wb\")", 0),
        // An argument that is left empty has its place.
        ("download.file(x, \"y\", , TRUE, \"wb\"); download.file(x, \"y\", , , \"wb\")", 0),
        ("download.file(x, \"y\", , \"wb\"); download.file(x, \"y\", , TRUE, )", 2),
        // It may be in the dots.
        ("function(...) download.file(x, \"y\", ...)", 0),
        // R 4.2.0 has a name for the place of what is piped.
        ("x |> download.file(url = _, \"y\"); \"wb\" |> download.file(x, \"y\", mode = _)", 1),
        ("function(...) download.file(x, \"y\", mode = \"wb\", ...)", 0),
        ("curl::curl_download(x, \"y\"); other::download.file(x, \"y\"); g(download.file); \"download.file(x)\"", 0),
    ]);
}

#[test]
fn text_that_is_run_as_code() {
    check("n_eval_parse", &[
        ("eval(parse(text = x))", 1),
        ("base::eval(base::parse(text = x), envir = globalenv())", 1),
        ("eval(envir = x, expr = parse(text = paste(x)))", 1),
        ("eval(envir = x, parse(text = x)); eval((parse(t = x)))", 2),
        ("eval(parse(text = x)[[1]]); eval(parse(text = x)[1])", 2),
        ("parse(text = x) |> eval()", 1),
        ("parse(text = x) |> eval(expr = _); x |> parse(text = _) |> eval(); eval(x |> parse(text = _))", 3),
        ("parse(text = x) |> eval(envir = _)", 0),
        ("eval(parse(, , x))", 1),
        ("eval(parse(, x)); eval(parse(text = )); eval(, parse(text = x))", 0),
        // Whether text is among them is not known.
        ("function(...) eval(parse(...))", 0),
        ("function(...) eval(parse(text = x, ...))", 1),
        ("eval(parse(x)); eval(parse(file = x)); eval(x); parse(text = x); eval(quote(parse(text = x)))", 0),
        ("evalq(parse(text = x)); other::eval(parse(text = x)); \"eval(parse(text = x))\"", 0),
    ]);
}

#[test]
fn a_shell_command_put_together_from_text() {
    check("n_shell_paste", &[
        ("system(paste(\"ls\", x))", 1),
        ("system(paste0(\"ls \", x), intern = TRUE); base::system(command = sprintf(\"ls %s\", x))", 2),
        ("shell(glue::glue(\"dir {x}\")); shell(glue(\"dir {x}\")); shell(cmd = (paste(\"dir\", x)))", 3),
        ("system(intern = TRUE, base::paste(\"ls\", x)); paste(\"ls\", x) |> system()", 2),
        // The shell reads the arguments of system2() as it reads the command.
        ("system2(paste0(x, \"/bin/a\")); system2(\"ls\", paste(\"-l\", x)); system2(\"ls\", args = sprintf(\"%s\", x))", 3),
        ("system2(paste0(x, \"/bin/a\"), paste(\"-l\", x))", 1),
        ("system2(\"a\", , paste(x)); system(, paste(x))", 0),
        ("system2(, paste(x))", 1),
        ("paste(\"a\") |> system(command = _); paste(\"a\") |> system2(\"ls\", args = _)", 2),
        ("paste(\"a\") |> system2(\"ls\", stdout = _)", 0),
        ("system(\"ls\"); system(x); system(shQuote(x)); system2(\"ls\", x, stdout = paste0(x, \".txt\"))", 0),
        ("system.file(paste(x)); sys::exec_wait(paste(x)); other::system(paste(x)); system(other::paste(x))", 0),
        ("\"system(paste(x))\" # system(paste(x))", 0),
    ]);
}

#[test]
fn an_environment_variable_that_is_set() {
    check("n_setenv", &[
        ("Sys.setenv(A = 1); base::Sys.setenv(A = x, B = 2)", 2),
        ("function(...) Sys.setenv(...)", 1),
        ("Sys.setenv(); Sys.getenv(\"A\"); Sys.unsetenv(\"A\"); do.call(Sys.setenv, x); withr::with_envvar(c(A = 1), x)", 0),
    ]);
}

#[test]
fn a_call_of_internal_is_no_mention_of_it() {
    check("n_internal_function", &[
        (".Internal(inspect(x)); base::.Internal(address(x))", 2),
        (".Internal; \".Internal(inspect(x))\" # .Internal(inspect(x))", 0),
        ("is.Internal(x)", 0),
    ]);
    // The older column looks for the text.
    let s = counts("f <- function(x) \".Internal(x)\" # .Internal(x)\ng <- function(x) .Internal(x)\n");
    assert_eq!((&s["n_internal_calls"], &s["n_internal_function"]), (&json!(3), &json!(1)));
}

#[test]
fn a_pattern_counts_in_every_file_and_at_the_top_level() {
    let code = "x <- T\ny <- 1:length(x)\nz <- x == NA\n";
    let t = tree(&[("DESCRIPTION", DESC), ("R/a.R", code), ("R/b.q", code), ("tests/a.R", code), ("inst/a.R", code)]);
    for kind in ["release", "git"] {
        let s = summary(&t, kind);
        assert_eq!((&s["n_bare_t_f"], &s["n_one_to_length"], &s["n_equals_na"]), (&json!(2), &json!(2), &json!(2)), "{kind}");
    }
}

#[cfg(unix)]
#[test]
fn code_that_could_not_be_read_has_no_counts() {
    let figures = |t: &Tree| {
        let s = summary(t, "release");
        COLUMNS.map(|k| s[k].clone())
    };
    let t = tree(&[("DESCRIPTION", DESC), ("R/sysdata.rda", "")]);
    std::os::unix::fs::symlink("../../shared/a.R", t.root.join("R/a.R")).expect("a link");
    assert_eq!(figures(&t), COLUMNS.map(|_| Value::Null));
    std::fs::write(t.root.join("R/b.R"), "x <- 1\n").expect("a file beside it");
    assert_eq!(figures(&t), COLUMNS.map(|_| json!(0)));
    assert_eq!(figures(&tree(&[("DESCRIPTION", DESC)])), COLUMNS.map(|_| json!(0)));
}
