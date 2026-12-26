// Which functions of other packages the R code calls: whose a name is, as R looks it up, and what is
// not known.
mod common;
use common::*;
use serde_json::{json, Value};

/// The summary and the external_call records of a package with this NAMESPACE and this R code.
fn calls_in(namespace: &str, r: &str) -> (Value, Vec<Value>) {
    of(&tree(&[("DESCRIPTION", DESC), ("NAMESPACE", namespace), ("R/a.R", r)]), "release")
}

fn of(t: &Tree, kind: &str) -> (Value, Vec<Value>) {
    let records = records(t, kind);
    (records[0].clone(), records.into_iter().filter(|r| r["rec"] == "external_call").collect())
}

/// `package name` and how often, for each function; `? name` where the package is not known.
fn counted(namespace: &str, r: &str) -> Vec<(String, i64)> {
    let (_, records) = calls_in(namespace, r);
    let mut all = Vec::new();
    for r in &records {
        let package = r["package"].as_str().unwrap_or("?");
        for (name, n) in r["functions"].as_object().expect("functions") {
            all.push((format!("{package} {name}"), n.as_i64().expect("a count")));
        }
    }
    all
}

/// The functions `code` calls, in the body of a function with the arguments x, y and v.
fn called(namespace: &str, code: &str) -> Vec<String> {
    names(namespace, &format!("caller <- function(x, y, v) {{\n  {code}\n}}\n"))
}

fn names(namespace: &str, r: &str) -> Vec<String> {
    counted(namespace, r).into_iter().map(|(name, _)| name).collect()
}

const NONE: [&str; 0] = [];

#[test]
fn a_line_for_each_package_called_and_one_for_what_is_not_known() {
    let (s, records) = calls_in(
        "importFrom(dplyr, filter, mutate)\nimportFrom(rlang, \"%||%\")\n",
        "f <- function(x) {\n\
         \x20 y <- mutate(filter(x, a > 1), b = 2)\n\
         \x20 y <- mutate(y, c = 3)\n\
         \x20 zoo::rollmean(helper(y), 3) %||% mystery(y)\n\
         }\n\
         helper <- function(x) median(paste(x))\n\
         mutate(cars)\n",
    );
    assert_eq!(
        records,
        [
            json!({"rec": "external_call", "package": "base", "calls": 1, "functions": {"paste": 1}}),
            json!({"rec": "external_call", "package": "dplyr", "calls": 4, "functions": {"filter": 1, "mutate": 3}}),
            json!({"rec": "external_call", "package": "rlang", "calls": 1, "functions": {"%||%": 1}}),
            json!({"rec": "external_call", "package": "stats", "calls": 1, "functions": {"median": 1}}),
            json!({"rec": "external_call", "package": "zoo", "calls": 1, "functions": {"rollmean": 1}}),
            json!({"rec": "external_call", "package": null, "calls": 1, "functions": {"mystery": 1},
                   "reasons": {"not_found": 1, "may_be_masked": 0}, "could_be": {}}),
        ]
    );
    assert_eq!(s["n_external_packages_called"], 5);
    assert_eq!(s["n_external_calls"], 9);
    assert_eq!(s["n_external_calls_unknown"], 1);
}

#[test]
fn a_function_is_looked_up_where_r_looks() {
    // The package's own comes before an import, an import before base, and base before stats.
    let namespace = "importFrom(other, sd, paste, own)\n";
    let r = "own <- function(x) 1\nmedian <- function(x) 2\nf <- function(x) {\n  own(x); median(x); paste(x); sd(x); nchar(x); var(x)\n}\n";
    assert_eq!(names(namespace, r), ["base nchar", "other paste", "other sd", "stats var"]);
    // A function of each package R attaches, and of one it does not.
    let code = "var(x); abline(x); pdf(x); head(x); slot(x, y); file_ext(x)";
    assert_eq!(called("", code), ["grDevices pdf", "graphics abline", "methods slot", "stats var", "utils head", "? file_ext"]);
}

#[test]
fn a_call_by_the_name_of_its_package_is_its_own() {
    assert_eq!(called("", "fixpkg::f(x); fixpkg:::g(x); \"fixpkg\"::h(x)"), NONE);
    assert_eq!(called("", "a::f(x); a:::g(x); `a`::`h`(x); \"a\"::\"i\"(x); a::j(x) <- v"), ["a f", "a g", "a h", "a i", "a j<-"]);
    // Even where the package or the function has the name.
    assert_eq!(names("importFrom(b, f)", "f <- function(f) a::f(f)\n"), ["a f"]);
    // What is taken out of a package and called has no name of its own.
    assert_eq!(called("", "R6::R6Class$new(x); x$f(y); x@g(y); x[[1]](y); (function(z) z)(x)"), NONE);
}

#[test]
fn an_import_counts_under_the_name_it_has_at_home() {
    let namespace = "importFrom(plyr, plyr_mutate = mutate, \"arrange\", `desc`)\nif (TRUE) importFrom(\"rlang\", set_attrs = \"attrs<-\")\n";
    let code = "plyr_mutate(x); mutate(x); arrange(x); desc(x); set_attrs(x)";
    assert_eq!(called(namespace, code), ["plyr arrange", "plyr desc", "plyr mutate", "rlang attrs<-", "? mutate"]);
    // Methods come with the function they are methods of. The last import of a name is the one R keeps.
    assert_eq!(called("importMethodsFrom(IRanges, start)\nimportFrom(a, g)\nimportFrom(b, g)\n", "start(x); g(x)"), ["IRanges start", "b g"]);
}

#[test]
fn a_name_the_function_itself_has_is_left_out() {
    for code in [
        "function(sd) sd(x)",
        "function(sd = NULL) sd(x)",
        "\\(sd) lapply(x, function(i) { sd(i) })",
        "{ sd <- function(x) 1; sd(x) }",
        "{ sd = match.fun(x); sd(x) }",
        "{ match.fun(x) -> sd; sd(x) }",
        "{ 'sd' <- make(x); sd(x) }",
        "{ `sd` <- make(x); `sd`(x) }",
        "{ assign('sd', make(x)); sd(x) }",
        "{ other <- sd <- make(x); sd(x) }",
        "{ environment(sd) <- x; sd(x) }",
        "for (sd in x) sd(x)",
        // A function defined before the variable is called after it.
        "{ g <- function() sd(x); sd <- make(x); g() }",
        "{ sd <- NULL; g <- function() sd <<- make(x); g(); sd(x) }",
        "{ for (sd in x) y; sd(x) }",
        "{ for (sd in x[1:2]) sd(x) }",
        "{ for (sd in list(1, make)) sd(x) }",
        "{ sd <- x |> make(); sd(x) }",
        // A default is evaluated when the function has begun.
        "function(x, y = sd(x)) { sd <- function(z) z; y }",
        "function(x, y = sd(x)) { sd <- make(x); y }",
        // What had the name before is changed, and may be a function.
        "{ sd <- make(x); names(sd) <- y; sd(x) }",
        "{ names(sd) <- y; sd <- 1; sd(x) }",
        "{ sd <- 1; attr(sd, 'a') <- y; sd <- make(x); sd(x) }",
        "{ sd <- make(x); g <- function() names(sd) <<- y; sd(x) }",
        // rlang puts what y holds here.
        "{ sd <- !!y; sd(x) }",
        "{ sd <- !!y; environment(sd) <- x; sd(x) }",
        // One it uses in calling itself.
        "{ sd <- function(n) if (n > 0) sd(n - 1) }",
        "{ `sd<-` <- function(x, value) x; sd(x) <- 1 }",
    ] {
        let called = called("", code);
        assert!(called.iter().all(|name| !name.contains("sd")), "{code}: {called:?}");
    }
}

#[test]
fn a_name_the_function_does_not_have_is_counted() {
    for code in [
        // Not yet, where the function is called for the value.
        "{ sd <- sd(x) }",
        "{ sd(x); sd <- make(x) }",
        // R passes over what is no function.
        "{ sd <- 1; sd(x) }",
        "{ sd <- NULL; sd(x) }",
        "{ sd <- -x + 1; sd(x) }",
        "{ sd <- y %/% 100; sd(x) }",
        "{ sd <- y %% 100; sd(x) }",
        "{ sd <- y[1]; sd(x) }",
        "{ sd[1] <- y; sd(x) }",
        // Not even what these functions give is one.
        "{ sd <- c(x, y); sd(x) }",
        "{ sd <- list(x); sd(x) }",
        "{ sd <- list(); sd$a <- 1; sd(x) }",
        "{ sd <- paste(x); sd(x) }",
        "{ sd <- (x |> base::paste0(y)); sd(x) }",
        "{ sd <- data.frame(x); sd(x) }",
        "{ sd <- matrix(x, 2); sd(x) }",
        "{ sd <- y <- character(3); sd(x) }",
        "{ sd <- numeric(3); sd(x) }",
        "{ sd <- logical(3); sd(x) }",
        "{ sd <- integer(3); sd(x) }",
        "{ sd <- vector('list', 3); sd(x) }",
        "{ sd <- new.env(); sd(x) }",
        // It stays none with names and the like.
        "{ sd <- c(x, y); names(sd) <- y; sd(x) }",
        "{ sd <- 1; dim(sd) <- y; levels(sd) = y; sd(x) }",
        "{ sd <- list(); y -> attr(sd, 'a'); sd(x) }",
        "{ sd <- list(); names(attr(sd, 'a')) <- y; sd(x) }",
        "{ sd <- list(); names(sd)[2] <- y; sd(x) }",
        "{ names(sd) <- sd <- c(x, y); sd(x) }",
        "{ sd <- c(x, y); g <- function() names(sd) <<- y; sd(x) }",
        "for (sd in 1:3) { names(sd) <- y; sd(x) }",
        // A loop gives its variable a value when it begins, and here one that is no function.
        "{ sd(x); for (sd in x) y }",
        "for (sd in sd(x)) y",
        "{ for (sd in 1:3) y; sd(x) }",
        "for (sd in seq_len(3)) sd(x)",
        "for (sd in seq_along(x)) sd(x)",
        "for (sd in c(1, 2)) sd(x)",
        "for (sd in c('a', c('b'))) sd(x)",
        "for (sd in list(1, 'a')) sd(x)",
        "function(x, y = sd(x)) { sd <- 1; y }",
        // One of another function.
        "{ function(sd) 1; sd(x) }",
        "{ g <- function() { sd <- make(x) }; sd(x) }",
        "{ sd$a <- 1; x$sd <- make(x); f(sd = 1); sd(x) }",
        "function(y) { sd == 1; sd(y) }",
    ] {
        let called = called("", code);
        assert!(called.contains(&"stats sd".to_string()), "{code}: {called:?}");
    }
    // What c() gives is no function, and what it holds may be.
    assert_eq!(called("", "for (sd in c(make, 1)) sd(x)"), ["base c"]);
    // The name of the argument is no call, and the function's replacement is another function.
    assert_eq!(called("", "{ sd <- make(x); sd(x) <- 1 }"), ["? make", "? sd<-"]);
}

#[test]
fn what_the_code_defines_at_the_top_level_is_its_own() {
    for r in [
        "own <- function(x) x\n",
        "own <- Vectorize(function(x) x)\n",
        "if (getRversion() < \"4.0.0\") {\n  own <- function(x) x\n}\n",
        "setGeneric(\"own\", function(x) standardGeneric(\"own\"))\n",
        "setGeneric(def = function(x) standardGeneric(\"own\"), name = \"own\")\n",
        "assign(\"own\", make())\n",
        "own <- NULL\nload <- function() own <<- make()\n",
        // Not in the namespace, but nothing of another package either.
        "load <- function() own <<- make()\n",
        "load <- function() assign(\"own\", make(), envir = topenv())\n",
    ] {
        let all = names("", &format!("{r}f <- function(x) own(x)\n"));
        assert!(all.iter().all(|name| !name.ends_with("own")), "{r}: {all:?}");
    }
    // Neither a variable of the package that is no function nor that of a loop hides one.
    let values = "t <- c(1, 2)\nsd <- data.frame(a = 1)\nfor (nchar in 1:3) print(nchar)\n";
    assert_eq!(
        names("", &format!("{values}f <- function(x) t(sd(nchar(x)))\n")),
        ["base c", "base data.frame", "base nchar", "base print", "base t", "stats sd"]
    );
    // It may be given names later, and in another file.
    let of_files = |files: &[(&str, &str)]| {
        let (_, records) = of(&tree(&[&[("DESCRIPTION", DESC)], files].concat()), "release");
        records.iter().map(|r| format!("{} {}", r["package"], r["functions"])).collect::<Vec<_>>()
    };
    let f = "f <- function(x) t(x)\n";
    let base = [r#""base" {"c":2,"names<-":1,"t":1}"#];
    assert_eq!(of_files(&[("R/a.R", &format!("t <- c(1, 2)\nnames(t) <- c(\"a\", \"b\")\n{f}"))]), base);
    for (value, change) in [("R/a.R", "R/b.R"), ("R/b.R", "R/a.R")] {
        let files = [(value, "t <- c(1, 2)\n"), (change, "names(t) <- c(\"a\", \"b\")\n"), ("R/c.R", f)];
        assert_eq!(of_files(&files), base, "{value}");
    }
    // A function that is changed is one, and a copy of another package's is the package's own.
    for value in ["", "t <- make()\n"] {
        let all = of_files(&[("R/a.R", value), ("R/b.R", "environment(t) <- baseenv()\n"), ("R/c.R", f)]);
        assert!(all.iter().all(|r| !r.contains("\"t\"")), "{value}: {all:?}");
    }
    // What a function does to it by <<- is the same from any file.
    let g = "f <- function(x) c(t(x), sd(x))\n";
    for (values, change, expected) in [
        ("t <- sd <- c(1, 2)\n", "g <- function(y) names(t) <<- names(sd) <<- y\n", [r#""base" {"c":2,"names<-":2,"t":1}"#, r#""stats" {"sd":1}"#].as_slice()),
        ("t <- sd <- NULL\n", "g <- function(y) t <<- sd <<- y\n", &[r#""base" {"c":1}"#]),
    ] {
        assert_eq!(of_files(&[("R/a.R", &format!("{values}{change}{g}"))]), expected);
        for files in [[("R/a.R", values), ("R/b.R", change)], [("R/a.R", change), ("R/b.R", values)]] {
            assert_eq!(of_files(&[&files[..], &[("R/c.R", g)]].concat()), expected, "{files:?}");
        }
    }
    // What local() makes stays there, and a value is no function.
    assert_eq!(names("", "local({\n  own <- function(x) x\n  own(1)\n})\nf <- function(x) own(x)\n"), ["base local", "? own"]);
    assert_eq!(names("", "own <- NULL\nf <- function(x) own(x)\n"), ["? own"]);
    // An export that is defined nowhere in the code, such as one from R/sysdata.rda.
    assert_eq!(names("export(own)\n", "f <- function(x) own(x)\n"), NONE);
    assert_eq!(names("export(own)\nimport(a)\n", "f <- function(x) own(x)\n"), ["? own"]);
}

#[test]
fn a_method_of_a_reference_class_is_the_own_of_its_class() {
    let class = |methods: &str| format!("A <- setRefClass(\"A\", fields = list(x = \"numeric\"), {methods})\n");
    let own = class("methods = list(save = function(f) 1, `load` = function() helper(), plot = function() { save(\"a\"); sapply(x, function(i) load()) })");
    assert_eq!(names("", &own), ["base list", "base sapply", "methods setRefClass", "? helper"]);
    // They are the class's alone.
    let other = "f <- function() save(\"a\")\n";
    assert_eq!(names("", &format!("{own}{other}")), ["base list", "base sapply", "base save", "methods setRefClass", "? helper"]);
    let calls = |code: &str| names("", code).into_iter().filter(|name| name.ends_with("save")).collect::<Vec<_>>();
    // What is called to make the list is called outside of it.
    assert_eq!(calls(&class("methods = list(save = function(f) 1, a = save(1))")), ["base save"]);
    assert_eq!(calls(&class("contains = save(1), methods = list(save = function(f) 1)")), ["base save"]);
    // By its place too, and after the pipe.
    assert_eq!(calls("setRefClass(\"A\", list(), character(), list(save = function() 1, a = function() save()))\n"), NONE);
    assert_eq!(calls("\"A\" |> methods::setRefClass(methods = list(save = function() 1, a = function() save()))\n"), NONE);
    // A list for something else.
    assert_eq!(calls("g(methods = list(save = function() 1, a = function() save()))\n"), ["base save"]);
}

#[test]
fn a_package_imported_whole_may_have_the_name() {
    let r = "f <- function(x) {\n  mutate(x); sd(x); sd(x); head(x); paste(x); arrange(x); a::sd(x)\n}\n";
    let unknown = |namespace: &str| {
        let (s, records) = calls_in(namespace, r);
        let last = records.last().expect("a record").clone();
        assert_eq!(s["n_external_calls_unknown"], last["calls"]);
        last
    };
    let last = unknown("import(dplyr)\nimportFrom(plyr, arrange)\n");
    assert_eq!(
        last,
        json!({"rec": "external_call", "package": null, "calls": 4, "functions": {"mutate": 1, "sd": 2, "head": 1},
               "reasons": {"not_found": 1, "may_be_masked": 3}, "could_be": {"sd": "stats", "head": "utils"}})
    );
    // base stays base, and what is imported by name is known.
    assert_eq!(names("import(dplyr)\nimportFrom(plyr, arrange)\n", r)[..3], ["a sd", "base paste", "plyr arrange"]);
    for namespace in ["import(stats, dplyr)", "import(dplyr, except = c(filter))", "import(\"dplyr\")"] {
        assert_eq!(unknown(namespace)["functions"]["mutate"], 1, "{namespace}");
        assert_eq!(unknown(namespace)["could_be"]["head"], "utils", "{namespace}");
    }
}

#[test]
fn what_rs_own_packages_have_is_known() {
    // So importing one of them whole leaves nothing open.
    let code = "viewport(x); file_ext(x); sd(x); summary(x)";
    assert_eq!(called("import(grid, tools)\nimport(methods)\n", code), ["base summary", "grid viewport", "stats sd", "tools file_ext"]);
    // Of two that have the name, R keeps the last, as modeltools does.
    for namespace in ["import(stats)\nimport(stats4)\n", "import(stats, stats4)\n"] {
        assert_eq!(called(namespace, "coef(x)"), ["stats4 coef"], "{namespace}");
    }
    // It is found among the imports, before base.
    assert_eq!(called("import(stats4)\n", code), ["stats sd", "stats4 summary", "? file_ext", "? viewport"]);
}

/// What NAMESPACE gives for sd(x), where `take` is imported from the package yes and `leave` from no.
fn taken(condition: &str) -> String {
    called(&format!("if ({condition}) importFrom(yes, sd) else importFrom(no, sd)\n"), "sd(x)").join(" ")
}

#[test]
fn a_condition_in_namespace_is_that_of_r_on_linux() {
    for condition in [
        "getRversion() >= \"4.0.0\"",
        "getRversion() >= '4.6.2' && getRversion() <= \"4.6.2\"",
        "base::getRversion() == \"4.6.2\"",
        // As versions, not as text.
        "getRversion() < \"4.10\"",
        "\"3.5\" < getRversion()",
        "getRversion() > package_version(\"4.6\")",
        "getRversion() >= numeric_version('4.4')",
        "packageVersion(\"base\") >= \"4.0.0\"",
        "utils::packageVersion('base') > '4'",
        "R.version$major >= \"4\"",
        "R.version$major >= 4",
        "as.numeric(R.version$major) > 3",
        "as.integer(R.version[[\"major\"]]) == 4L",
        "version$minor == '6.2'",
        "R.Version()$major == \"4\"",
        "paste(R.version$major, R.version$minor, sep = \".\") >= \"4.0.0\"",
        "R.version.string >= \"R version 4.0.0\"",
        "R.version$language == \"R\"",
        ".Platform$OS.type == \"unix\"",
        ".Platform$OS.type != \"windows\"",
        "\"windows\" != .Platform[[\"OS.type\"]]",
        "Sys.info()[[\"sysname\"]] == \"Linux\"",
        "Sys.info()[\"sysname\"] != 'Darwin'",
        "tools:::.OStype() == \"unix\"",
        ".Machine$sizeof.pointer == 8",
        "TRUE",
        "!FALSE",
        "!(getRversion() < \"4.0.0\")",
        "(.Platform$OS.type == \"windows\") || (getRversion() >= \"3.0.0\")",
        "getRversion() >= \"3.0.0\" && !(tools:::.OStype() == \"windows\")",
        // One side is enough.
        "getRversion() >= \"3.0.0\" || unknown(1)",
        "unknown(1) || TRUE",
    ] {
        assert_eq!(taken(condition), "yes sd", "{condition}");
        assert_eq!(taken(&format!("!({condition})")), "no sd", "not {condition}");
    }
    // What cannot be told: every import counts, and the last of a name.
    for condition in [
        "unknown(1)",
        "getRversion() >= \"4.3.0\" && !is.null(asNamespace(\"utils\")$.AtNames)",
        "FALSE || unknown(1)",
        "packageVersion(\"zoo\") < \"1.8.5\"",
        "getRversion() >= \"a\"",
        "getRversion() >= limit",
        // An error in R 4.6.2: a version is text.
        "getRversion() != 4.5",
        "Sys.getenv(\"R_OSTYPE\") == \"windows\" || .Platform$OS.type == \"windows\"",
        "\"getSource\" %in% getNamespaceExports(\"utils\")",
        "Sys.info()[[\"machine\"]] == \"x\"",
    ] {
        assert_eq!(taken(condition), "no sd", "{condition}");
        assert_eq!(called(&format!("if ({condition}) importFrom(yes, sd)\n"), "sd(x)"), ["yes sd"], "{condition}");
    }
}

#[test]
fn an_import_r_does_not_make_is_none() {
    // As S7 tells every package to write it, and ggplot2 does.
    assert_eq!(called("if (getRversion() < \"4.3.0\") importFrom(\"S7\", \"@\")\n", "x@a + x@b"), NONE);
    let backports = "if (getRversion() < \"4.0.0\") {\n  importFrom(backports, sd, paste)\n  import(other)\n  importMethodsFrom(third, var)\n}\n";
    assert_eq!(called(backports, "sd(paste(x)); var(x)"), ["base paste", "stats sd", "stats var"]);
    let chain = "if (getRversion() < \"3.0.0\") {\n  importFrom(a, sd)\n} else if (getRversion() < \"4.0.0\") {\n  importFrom(b, sd)\n} else {\n  importFrom(c, sd)\n}\n";
    assert_eq!(called(chain, "sd(x)"), ["c sd"]);
    // What is not an import is read as before.
    let t = tree(&[
        ("DESCRIPTION", DESC),
        ("NAMESPACE", "if (getRversion() < \"4.0.0\") {\n  export(f)\n  S3method(print, f)\n  importFrom(a, sd)\n  import(b)\n}\n"),
        ("R/a.R", "f <- function(x) sd(x)\n"),
    ]);
    let (s, _) = of(&t, "release");
    assert_eq!((&s["n_exports"], &s["import_from"], &s["imports_whole"]), (&json!(1), &json!(1), &json!(1)));
}

#[test]
fn the_last_import_of_a_name_is_the_one_r_keeps() {
    let filter = |namespace: &str| {
        let (_, records) = calls_in(namespace, "f <- function(x) filter(x)\n");
        let r = &records[0];
        match r["package"].as_str() {
            Some(package) => package.to_string(),
            None => format!("? {} {}", r["reasons"]["may_be_masked"], r["could_be"]["filter"].as_str().unwrap_or("-")),
        }
    };
    for (namespace, want) in [
        ("import(stats)\n", "stats"),
        ("importFrom(aaa, filter)\nimport(stats)\n", "stats"),
        ("import(stats)\nimportFrom(aaa, filter)\n", "aaa"),
        ("import(aaa)\nimport(stats)\n", "stats"),
        ("import(aaa, stats)\n", "stats"),
        // aaa may have it.
        ("import(stats)\nimport(aaa)\n", "? 1 stats"),
        ("import(stats, aaa)\n", "? 1 stats"),
        ("importFrom(bbb, filter)\nimport(aaa)\n", "? 1 bbb"),
        ("import(aaa)\nimport(stats, except = c(filter))\n", "? 1 stats"),
        ("import(aaa)\nimport(stats, except = \"filter\")\n", "? 1 stats"),
        // aaa does not give it.
        ("import(stats)\nimport(aaa, except = c(\"filter\", mutate))\n", "stats"),
        ("import(aaa, except = filter)\n", "stats"),
        ("import(aaa, bbb, except = c(filter))\n", "stats"),
        ("import(stats, except = c(filter))\n", "stats"),
        ("import(aaa, except = c(mutate))\n", "? 1 stats"),
        // R takes the methods last, wherever they stand.
        ("importMethodsFrom(bbb, filter)\nimport(stats)\nimport(aaa)\n", "bbb"),
    ] {
        assert_eq!(filter(namespace), want, "{namespace}");
    }
    assert_eq!(called("import(methods)\nimport(aaa)\n", "new(x)"), ["? new"]);
    // Not even the default packages have what no import gives.
    assert_eq!(called("import(aaa, except = c(mutate))\n", "mutate(x)"), ["? mutate"]);
    // An export that no import can give is made by the package.
    assert_eq!(names("export(own)\nimport(aaa, except = own)\n", "f <- function(x) own(x)\n"), NONE);
}

#[test]
fn a_function_of_methods_is_hardly_ever_masked() {
    let code = "setMethod(x, y); as(x, y); slot(x, y) <- v; new(x); show(x); sd(x)";
    let methods = ["methods as", "methods setMethod", "methods slot<-"];
    let masked = [methods.as_slice(), &["? new", "? sd", "? show"]].concat();
    for namespace in ["import(methods)\nimport(aaa)\n", "import(methods, aaa)\n", "import(aaa)\n", "importFrom(methods, setMethod, as, \"slot<-\", new, show)\nimport(aaa)\n"] {
        assert_eq!(called(namespace, code), masked, "{namespace}");
    }
    let (_, records) = calls_in("import(methods)\nimport(aaa)\n", &format!("f <- function(x, y, v) {{\n  {code}\n}}\n"));
    assert_eq!(records[1]["could_be"], json!({"new": "methods", "sd": "stats", "show": "methods"}));
    assert_eq!(records[1]["reasons"], json!({"not_found": 0, "may_be_masked": 3}));
    // The same where Depends attaches the package.
    let desc = format!("{DESC}Depends: methods, aaa\n");
    let (_, records) = of(&tree(&[("DESCRIPTION", &desc), ("R/a.R", "f <- function(x) setClass(new(x))\n")]), "release");
    assert_eq!((&records[0]["functions"], &records[1]["functions"]), (&json!({"setClass": 1}), &json!({"new": 1})));
    // No other package comes after methods here, so these two are known as well.
    assert_eq!(called("import(aaa)\nimport(methods)\n", "new(x); show(x)"), ["methods new", "methods show"]);
    // An import that names the function brings it, and so does one of R's own packages that has it.
    assert_eq!(called("import(methods)\nimportFrom(aaa, setMethod)\n", "setMethod(x, y)"), ["aaa setMethod"]);
    assert_eq!(called("importFrom(aaa, setMethod)\nimport(bbb)\n", "setMethod(x, y)"), ["? setMethod"]);
    assert_eq!(called("import(methods)\nimport(stats4)\n", "show(x)"), ["stats4 show"]);
    // R exports only what the package has or imports, so this one is not what R attaches.
    assert_eq!(called("export(setMethod)\nimport(aaa)\n", "setMethod(x, y)"), ["? setMethod"]);
    assert_eq!(called("export(setMethod)\nimport(methods, aaa)\n", "setMethod(x, y)"), ["methods setMethod"]);
    // Under another name it is a name like any other.
    assert_eq!(called("importFrom(methods, define = setMethod)\nimport(aaa)\n", "define(x, y)"), ["? define"]);
}

#[test]
fn methods_of_a_primitive_come_without_a_function() {
    let namespace = "importMethodsFrom(Matrix, \"[\", \"+\", \"%*%\", length, t, summary)\n";
    let code = "x[y] + 1; x[-y]; length(y[1:3]); x %*% y; t(x); summary(x)";
    assert_eq!(called(namespace, code), ["Matrix summary", "Matrix t", "base %*%", "base length"]);
    // importFrom() brings the function.
    assert_eq!(called("importFrom(bit64, \"+\", length)\n", "x + length(y)"), ["bit64 +", "bit64 length"]);
}

#[test]
fn a_name_base_has_only_lately_may_be_of_a_package_imported_whole() {
    let r = "f <- function(x) x %||% paste(deparse1(x), nchar(x) %in% 1)\n";
    let with = |desc: &str, namespace: &str| {
        let desc = format!("{DESC}{desc}");
        of(&tree(&[("DESCRIPTION", &desc), ("NAMESPACE", namespace), ("R/a.R", r)]), "release").1
    };
    let masked = json!({"rec": "external_call", "package": null, "calls": 2, "functions": {"%||%": 1, "deparse1": 1},
                        "reasons": {"not_found": 0, "may_be_masked": 2}, "could_be": {"%||%": "base", "deparse1": "base"}});
    let base = json!({"rec": "external_call", "package": "base", "calls": 3, "functions": {"%in%": 1, "nchar": 1, "paste": 1}});
    assert_eq!(with("", "import(rlang)\n"), [base.clone(), masked.clone()]);
    assert_eq!(with("Depends: rlang\n", ""), [base, masked]);
    // Nothing else can have it.
    for (desc, namespace) in [("", ""), ("Depends: R (>= 4.4), stats\n", "import(methods)\n"), ("", "import(rlang, except = c(\"%||%\", deparse1))\n")] {
        let records = with(desc, namespace);
        assert_eq!((records.len(), &records[0]["functions"]["%||%"]), (1, &json!(1)), "{desc} {namespace}");
    }
    assert_eq!(names("importFrom(rlang, \"%||%\")\nimport(other, except = c(\"%||%\", deparse1))\n", r)[4], "rlang %||%");
}

#[test]
fn a_package_attached_by_depends_may_have_the_name_too() {
    let with = |depends: &str| {
        let desc = format!("{DESC}Depends: {depends}\n");
        let (_, records) = of(&tree(&[("DESCRIPTION", &desc), ("R/a.R", "f <- function(x) sd(viewport(paste(x)))\n")]), "release");
        records.iter().map(|r| format!("{} {}", r["package"], r["functions"])).collect::<Vec<_>>()
    };
    assert_eq!(with("R (>= 3.5), methods"), [r#""base" {"paste":1}"#, r#""stats" {"sd":1}"#, r#"null {"viewport":1}"#]);
    assert_eq!(with("R (>= 3.5), grid"), [r#""base" {"paste":1}"#, r#""grid" {"viewport":1}"#, r#""stats" {"sd":1}"#]);
    assert_eq!(with("lattice, R"), [r#""base" {"paste":1}"#, r#"null {"sd":1,"viewport":1}"#]);
}

#[test]
fn rs_syntax_and_the_operators_of_base_are_not_counted() {
    let code = "if (x > 1 && !y || x[1] == y[[2]]) { x$a <- -x + y * 2 / 3 ^ 2 %% 5 %/% 2 } else for (i in 1:3) while (TRUE) break\n\
                repeat next; x@b <<- (x & y | v); names <- y ~ x; `[`(x, 1); `if`(x, y); base::`+`(x, y); return(x); x[1] <- 2; x$a$b <- 1; x@a <- 2; a::b";
    assert_eq!(called("", code), NONE);
    // The functions that are written between two values are functions like any other.
    assert_eq!(called("", "x %in% y; x %o% y; x %*% y; x %||% y"), ["base %*%", "base %in%", "base %o%", "base %||%"]);
}

#[test]
fn the_operators_of_other_packages_are_counted() {
    let namespace = "importFrom(magrittr, \"%>%\", '%<>%')\nimportFrom(data.table, `:=`)\nimportFrom(bit64, \"+\", \"[\")\nimportFrom(rlang, \"?\")\n";
    let code = "x %>% head(); x %<>% tail; x[, y := 1]; x + y; -x; x %+% y; x |> nchar(); ?x";
    assert_eq!(
        called(namespace, code),
        ["base nchar", "bit64 +", "bit64 [", "data.table :=", "magrittr %<>%", "magrittr %>%", "rlang ?", "utils head", "? %+%"]
    );
    // One the package defines is its own.
    assert_eq!(names("", "`%+%` <- function(x, y) x\n`+` <- function(x, y) x\nf <- function(x, y) x %+% (x + y)\n"), NONE);
}

#[test]
fn an_assignment_to_a_call_counts_the_replacement_function() {
    for (code, want) in [
        ("names(x) <- v", vec!["base names<-"]),
        ("names(x)[2] <- v", vec!["base names", "base names<-"]),
        ("levels(x$a) = v", vec!["base levels<-"]),
        ("v ->> body(x)", vec!["base body<-"]),
        ("slot(x, nchar(y)) <- paste(v)", vec!["base nchar", "base paste", "methods slot<-"]),
        ("shiny::reactive(x) <- v", vec!["shiny reactive<-"]),
        ("mystery(x) <- v", vec!["? mystery<-"]),
    ] {
        assert_eq!(called("", code), want, "{code}");
    }
    assert_eq!(called("importFrom(a, \"part<-\")\n", "part(x) <- v"), ["a part<-"]);
}

#[test]
fn every_place_counts_wherever_it_is() {
    let r = "nchar(\"top\")\n\
             f <- function(x, n = nchar(x)) nchar(x) + nchar(n)\n\
             setMethod(\"show\", \"A\", function(object) nchar(object))\n\
             P <- R6::R6Class(\"P\", public = list(f = function() nchar(self$x)))\n\
             # nchar(x)\n\
             g <- function() \"nchar(x)\"\n\
             h <- function(x) sapply(x, nchar)\n";
    assert_eq!(
        counted("", r),
        [("R6 R6Class".into(), 1), ("base list".into(), 1), ("base nchar".into(), 6), ("base sapply".into(), 1), ("methods setMethod".into(), 1)]
    );
}

#[test]
fn every_file_of_the_r_code_counts_and_no_other() {
    let t = tree(&[
        ("DESCRIPTION", DESC),
        ("R/a.R", "f <- function(x) helper(nchar(x))\n"),
        ("R/b.q", "g <- function(x) nchar(x)\n"),
        ("R/unix/c.r", "helper <- function(x) nchar(x)\n"),
        ("R/old/d.R", "nchar(1)\n"),
        ("tests/a.R", "nchar(1)\n"),
        ("inst/shiny/app.R", "nchar(1)\n"),
    ]);
    let want = [json!({"rec": "external_call", "package": "base", "calls": 3, "functions": {"nchar": 3}})];
    for kind in ["release", "git"] {
        let (s, records) = of(&t, kind);
        assert_eq!(records, want, "{kind}");
        assert_eq!((&s["n_external_packages_called"], &s["n_external_calls"], &s["n_external_calls_unknown"]), (&json!(1), &json!(3), &json!(0)));
    }
}

#[test]
fn one_of_rs_own_packages_calls_its_functions_as_its_own() {
    // stats has some of its functions from elsewhere than its R code.
    let t = tree(&[("DESCRIPTION", "Package: stats\nVersion: 4.6.2\nPriority: base\n"), ("R/a.R", "f <- function(x) sd(nchar(x))\n")]);
    assert_eq!(of(&t, "release").1.len(), 1);
}

#[cfg(unix)]
#[test]
fn code_that_could_not_be_read_calls_nothing_known() {
    let columns = ["n_external_packages_called", "n_external_calls", "n_external_calls_unknown"];
    let figures = |t: &Tree| {
        let (s, records) = of(t, "release");
        (columns.map(|k| s[k].clone()), records.len())
    };
    let t = tree(&[("DESCRIPTION", DESC), ("R/sysdata.rda", "")]);
    std::os::unix::fs::symlink("../../shared/a.R", t.root.join("R/a.R")).expect("a link");
    assert_eq!(figures(&t), (columns.map(|_| Value::Null), 0));
    std::fs::write(t.root.join("R/b.R"), "nchar(1)\n").expect("a file beside it");
    assert_eq!(figures(&t), ([json!(1), json!(1), json!(0)], 1));
    // No R code calls nothing.
    assert_eq!(figures(&tree(&[("DESCRIPTION", DESC)])), (columns.map(|_| json!(0)), 0));
}

#[test]
fn the_names_of_r_say_which_r_they_are_of() {
    let names = include_str!("../src/r_functions.txt");
    let made = |names: &'static str| names.lines().find(|l| l.starts_with("# Made by ci/r-functions.R with R version "));
    assert_eq!(made(names), made(include_str!("../src/r_base.txt")), "both lists are of one R");
    let version = made(names).expect("a version").trim_start_matches("# Made by ci/r-functions.R with R version ");
    let version = version.split(' ').next().expect("a number");
    assert!(include_str!("../README.md").contains(&format!("R {version}")), "the README names R {version}");
}
