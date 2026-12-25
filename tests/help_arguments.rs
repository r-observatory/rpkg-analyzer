// undocumented_params_rate: the arguments \usage shows against those \arguments describes.
// Each expected share is what tools::checkDocFiles() of R 4.6.2 finds in the same page, with
// `...` left out.
mod common;
use common::*;
use serde_json::Value;

/// The share for a package whose one help page has this \usage and these \arguments.
fn share(usage: &str, arguments: &str) -> Value {
    share_of_page(&format!(
        "\\name{{f}}\n\\alias{{f}}\n\\title{{T}}\n\\usage{{\n{usage}\n}}\n\\arguments{{\n{arguments}\n}}\n"
    ))
}

fn share_of_page(page: &str) -> Value {
    let t = tree(&[("DESCRIPTION", DESC), ("NAMESPACE", "export(f)\n"), ("man/f.Rd", page)]);
    summary(&t, "release")["undocumented_params_rate"].clone()
}

/// (what is tested, \usage, \arguments, arguments not described, arguments shown). A page that
/// shows none has no share.
type Case = (&'static str, &'static str, &'static str, usize, usize);

fn check(cases: &[Case]) {
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|(what, usage, arguments, missing, shown)| {
            let got = share(usage, arguments);
            let same = match got.as_f64() {
                Some(got) => (got - *missing as f64 / *shown as f64).abs() < 1e-12,
                None => *shown == 0,
            };
            (!same).then(|| format!("{what}: {got}, not {missing} of {shown}"))
        })
        .collect();
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

#[test]
fn an_item_describes_every_name_it_lists() {
    check(&[
        ("two names", r"f(lower, upper, n)", r"\item{lower, upper}{Bounds.} \item{n}{Size.}", 0, 3),
        ("no space, and a line end", "f(a, b, d)", "\\item{a,b,\n  d}{Numbers.}", 0, 3),
        ("a name and dots", r"f(x, ...)", r"\item{x, \dots}{Values.}", 0, 1),
        ("an escaped underscore", r"f(a_b)", r"\item{a\_b}{A value.}", 0, 1),
        ("names joined by a word", r"f(a, b)", r"\item{a and b}{Numbers.}", 2, 2),
        ("a name in markup", r"f(x)", r"\item{\code{x}}{A value.}", 1, 1),
    ]);
}

#[test]
fn only_the_items_of_arguments_itself_describe() {
    check(&[
        ("an item in a list", r"f(x, y)", r"\item{x}{One of \describe{\item{y}{Yes.}}}", 1, 2),
        ("a commented item", r"f(x, y)", "\\item{x}{A value.}\n% \\item{y}{Another.}", 1, 2),
        ("a brace in quoted code", r"f(x, y)", r#"\item{x}{The \code{"{"}.} \item{y}{Another.}"#, 0, 2),
        ("escaped braces and percent signs", r"f(x, y)", r"\item{x}{50\% of \{ or \\{a}} \item{y}{Another.}", 0, 2),
    ]);
}

#[test]
fn comments_in_usage_show_no_argument() {
    check(&[
        ("an R comment", "## Default S3 method (for class z)\nf(x)", r"\item{x}{A value.}", 0, 1),
        ("an apostrophe in an R comment", "# don't use g(y)\nf(x)", r"\item{x}{A value.}", 0, 1),
        ("an Rd comment", "f(x) % was f(x, y)", r"\item{x}{A value.}", 0, 1),
        ("a percent sign that is no comment", r#"f(fmt = "\%Y-\%m", tz = "")"#, r"\item{fmt}{A format.}", 1, 2),
    ]);
}

#[test]
fn a_default_value_shows_no_argument() {
    check(&[
        ("a call", r"f(control = list(maxit = 10, tol = eps), y)", r"\item{control, y}{Values.}", 0, 2),
        ("a function", r"f(g = function(u, v) u + v, y)", r"\item{g, y}{Values.}", 0, 2),
        ("strings", r#"f(a = ",", b = "(", d = ')', e = "{")"#, r"\item{a, b, d, e}{Strings.}", 0, 4),
        ("brackets", r"f(a = x[1, 2], b = {y; 3})", r"\item{a, b}{Values.}", 0, 2),
        ("two lines", "f(a = c(1,\n    2), b)", r"\item{a, b}{Values.}", 0, 2),
        ("an escape in a string", r#"f(a = "\\"", b = "\\\\", d)"#, r"\item{a, b, d}{Values.}", 0, 3),
    ]);
}

#[test]
fn every_form_of_call_shows_its_arguments() {
    check(&[
        ("an S3 method", r"\method{print}{foo}(x, digits = 3, ...)", r"\item{x}{A value.}", 1, 2),
        ("the other two markups", "\\S3method{print}{foo}(x)\n\\S4method{show}{foo,bar}(object)", r"\item{x}{A value.}", 1, 2),
        ("a replacement function", r"f(x) <- value", r"\item{x}{A value.}", 1, 2),
        ("a replacement method", r"\method{[}{foo}(x, i) <- value", r"\item{x, i}{Values.}", 1, 3),
        ("an operator", r"x \%in\% table", r"\item{x}{A value.}", 1, 2),
        ("an operator's method", r"\method{\%in\%}{foo}(x, table)", r"\item{x}{A value.}", 1, 2),
        ("an index", r"x[i, j]", r"\item{x, i}{Values.}", 1, 3),
        ("quoted names", "`f`(`a b`)\n\"f\"(x)", r"\item{a b}{A value.}", 1, 2),
        ("a value that is no name", r#"f(x, "a", 5)"#, r"\item{x}{A value.}", 2, 3),
        ("the same argument twice", "f(x, y)\nf(x)", r"\item{x}{A value.}", 1, 2),
    ]);
}

#[test]
fn what_is_no_call_of_a_function_shows_no_argument() {
    check(&[
        ("a data set", "data(iris3)\nf(x)", r"\item{x}{A value.}", 0, 1),
        ("a name", "g\nf(x)", r"\item{x}{A value.}", 0, 1),
        ("an assignment", "g <- h(y)\nf(x)", r"\item{x}{A value.}", 0, 1),
        ("special text", "\\special{g(y) {z}}\nf(x)", r"\item{x}{A value.}", 0, 1),
        ("a line R cannot read", "f(x)\ng(a b)\nf(z)", r"\item{x}{A value.}", 1, 2),
    ]);
    assert_eq!(share("data(iris3)", r"\item{x}{A value.}"), Value::Null, "no argument is shown, so there is no share");
}

#[test]
fn a_part_for_another_system_is_not_read() {
    let usage = "f(x)\n#ifdef windows\nf(y)\n#endif\n#ifdef unix\nf(z)\n#endif\n#ifndef windows\nf(w)\n#endif";
    let arguments = "\\item{x}{A value.}\n#ifdef windows\n\\item{z}{A value.}\n#endif\n#ifndef windows\n\\item{w}{A value.}\n#endif";
    check(&[("ifdef", usage, arguments, 1, 3)]);
}

#[test]
fn a_page_is_read_from_its_own_sections() {
    let page = "\\name{f}\n\\alias{f}\n% \\usage{g(y)}\n\\usage{f(x)}\n% \\arguments{}\n\\arguments{\\item{x}{A value.}}\n";
    let t = tree(&[("DESCRIPTION", DESC), ("NAMESPACE", "export(f)\n"), ("man/f.Rd", page)]);
    assert_eq!(summary(&t, "release")["undocumented_params_rate"], 0.0, "a commented section is not the page's");
}

const X: &str = r"\item{x}{A value.}";
const X_AND_Y: &str = r"\item{x}{A value.} \item{y}{Another.}";

#[test]
fn a_percent_sign_in_an_equation_begins_no_comment() {
    check(&[
        ("an equation", "f(x, y)", "\\item{x}{A value.}\n\\item{y}{A level, \\eqn{95%} by default.}", 0, 2),
        ("one over two lines", "f(x, y)", "\\item{x}{\\deqn{95% of \\{\n 5%}{95 \\%}}\n\\item{y}{Another.}", 0, 2),
        ("the name of a figure", "f(x, y)", "\\item{x}{\\figure{a%b.png}{options: width=30}}\n\\item{y}{Another.}", 0, 2),
        ("the text form of an equation", "f(x, y)", "\\item{x}{\\eqn{a}{95 % }}}\n}}\n\\item{y}{Another.}", 0, 2),
        ("an equation quoted as it is", "f(x, y)", "\\item{x}{\\samp{\\eqn{a % }}}\n}}}\n\\item{y}{Another.}", 0, 2),
        ("an equation in a string", "f(x, y)", "\\item{x}{\\code{\"\\eqn{a % }}\n\"}}\n\\item{y}{Another.}", 0, 2),
    ]);
    let line = r"\name{f}\alias{f}\description{\eqn{95%} of it.}\usage{f(x)}\arguments{\item{x}{A value.}}";
    assert_eq!(share_of_page(line), 0.0, "what follows an equation on its line");
}

#[test]
fn quotes_count_in_r_code_alone() {
    check(&[
        ("a link in code", "f(x, y)", r"\item{x}{See \code{\link{it's}}.} \item{y}{Another.}", 0, 2),
        ("an address in code", "f(x, y)", r"\item{x}{See \code{\url{it's}}.} \item{y}{Another.}", 0, 2),
        ("a link with an option", "f(x, y)", r"\item{x}{See \code{\link[stats:lm]{lm's}}.} \item{y}{Another.}", 0, 2),
        ("a percent sign in an option", "f(x, y)", r"\item{x}{See \code{\link[a:\%in\%]{it's}}.} \item{y}{Another.}", 0, 2),
        ("code with an option", "f(x, y)", r#"\item{x}{See \Sexpr[results=rd]{"}"}.} \item{y}{Another.}"#, 0, 2),
        ("a string in \\special", "\\special{f(\"}\")}\nf(x)", X, 0, 1),
        ("a \\special in a string", "f(x)\ng(y = \"\\special{\", z)", X, 2, 3),
        ("raw strings", r#"f(x = r"(a"b})", y = R'--{a'}\\}--')"#, r#"\item{x}{\code{r"(})"}.} \item{y}{Another.}"#, 0, 2),
        ("code quoted as it is", "f(x, y)", r"\item{x}{See \samp{\code{it's}}.} \item{y}{Another.}", 0, 2),
    ]);
    let comment = "\\name{f}\n\\alias{f}\n\\usage{f(x) # 5% of y}\n\\arguments{\\item{x}{A value.}}\n";
    assert_eq!(share_of_page(comment), 0.0, "a brace closes \\usage in an R comment, after a percent sign too");
}

#[test]
fn what_r_cannot_parse_is_left_out_line_by_line() {
    check(&[
        ("a heading with a colon", "Default S3 method:\nf(x, y)", X_AND_Y, 0, 2),
        ("a name in angle brackets", "f(x)\n<name>\ng(y)", X_AND_Y, 0, 2),
        ("a call and words", "f(x)\nf(x) - does a thing\ng(y)", X_AND_Y, 0, 2),
        ("a call that is no R", "f(x)\nf(x, [z])\ng(y)", X_AND_Y, 0, 2),
        ("two calls on a line", "f(x) f(z)", X, 0, 0),
        ("two calls and a word", "f(x) or g(z)", X, 0, 0),
        ("a parenthesis too many", "f(z))", X, 0, 0),
        ("a star", "* f(z)", X, 0, 0),
        ("a number", "1. f(z)", X, 0, 0),
        ("two calls and a semicolon", "f(x); g(z)", X, 1, 2),
        ("a call over two lines", "f(x) - does a thing\ng(y,\n  z)\nh(w", X, 2, 2),
        ("a call that never ends", "h(w\nf(x)\ng(z)", X, 1, 2),
        // R joins the lines with spaces, so an R comment hides what follows it.
        ("a comment in a call", "a b\nh(x, # one\n  y)\nk(w)", X, 1, 1),
        ("a function without its keyword", "f(x, g = \\(u) u)\nh(z)", X, 1, 1),
        ("a backslash in a string", "f(x, y = \"\\d\")", X, 1, 2),
        ("two in a string", r#"f(x, "\d\d")"#, r"\item{x}{A.} \item{<unescaped bksl>d<unescaped bksl>d}{B.}", 0, 2),
        ("a name R does not allow", "f(x, _y)\ng(z)", X, 1, 1),
        ("a value for a number", "f(x, 5 = 3)\ng(z)", X, 1, 1),
        ("two comparisons", "f(x)\n0 < y < 1\ng(z)", X, 1, 2),
        ("a word R reserves", "f(x)\nelse\ng(z)", X, 1, 2),
        ("a dollar sign with no name after it", "f(x)\ng(z)\na$", X, 1, 2),
        ("words in braces", "f(x, y = {a b})\ng(z)", X, 1, 1),
        ("markup with nothing before it", "\\method{f}{foo}g(y)\nf(x)", X, 0, 1),
        ("a macro that is no dots", "f(\\dotsx, y)\nf(x)", X, 0, 1),
        ("markup in place of a name", "\\code{f}(x)\ng(z)", X, 1, 1),
    ]);
}

#[test]
fn a_method_r_does_not_know_is_no_call() {
    check(&[
        ("a space between classes", "f(x)\n\\S4method{f}{foo, bar}(x, y)", X, 0, 1),
        ("an arrow in the name", "f(x)\n\\method{f<-}{foo}(x, value)", X, 0, 1),
        ("a hyphen in the class", r"\method{print}{my-class}(x, y)", X, 0, 0),
        ("the same in backticks", r"\method{print}{`my-class`}(x, y)", X, 1, 2),
        ("two classes", r"\S4method{f}{`a b`,foo.bar}(x, y)", X, 1, 2),
        ("an at sign", "\\method{@}{foo}(x, y)\n\\S4method{@}{foo}(x, w)", X, 1, 2),
        ("no class", "\\method{print}{}(x, y)\ng(z)", X, 1, 1),
        ("a letter with an accent", r"\method{prínt}{foó}(x, y)", X, 1, 2),
        ("operators", "\\method{==}{foo}(x, y)\n\\method{\\%o\\%}{foo}(x, w)\n\\S4method{[[}{foo}(x, z)", X, 3, 4),
        ("an operator that has none", "\\method{=}{foo}(x, y)\ng(z)", X, 1, 1),
    ]);
}

#[test]
fn backticks_stay_where_r_keeps_them() {
    check(&[
        ("a later place", "f(x, `_y`)", r"\item{x}{A value.} \item{`_y`}{Another.}", 0, 2),
        ("a later place without them", "f(x, `_y`)", r"\item{x}{A value.} \item{_y}{Another.}", 1, 2),
        ("the first place", "f(`a b`)", r"\item{`a b`}{A value.}", 1, 1),
        ("a name that has a default", "f(x, `a b` = 1)", r"\item{x, a b}{Values.}", 0, 2),
        ("a name that needs none", "f(x, `y`)", X_AND_Y, 0, 2),
        ("a word R reserves", "f(x, `if`)", r"\item{x, `if`}{Values.}", 0, 2),
        ("an index", "x[`a b`]", r"\item{x, `a b`}{Values.}", 0, 2),
        ("an operator", r"x \%in\% `a b`", r"\item{x, `a b`}{Values.}", 0, 2),
        ("a new value", "f(x) <- `a b`", r"\item{x, a b}{Values.}", 0, 2),
    ]);
}

#[test]
fn only_a_call_of_data_shows_a_data_set() {
    check(&[
        ("three arguments", "data(a, b, d)\nf(x)", X, 0, 1),
        ("four", "data(a, b, d, e)", X, 4, 4),
        ("dots first", "data(..., list = character())\nf(x)", X, 1, 2),
        ("an index", "data[i, j]", X, 3, 3),
        ("a new value", "data(object) <- value", r"\item{value}{A value.}", 1, 2),
    ]);
}

#[test]
fn an_assignment_shows_arguments_only_as_a_replacement() {
    check(&[
        ("a number", "f(y) <- 5\nf(x)", X, 0, 1),
        ("a name on the left", "y <- z\nf(x)", X, 0, 1),
        ("a call without arguments", "f() <- value\nf(x)", X, 0, 1),
        ("an equals sign", "g = h(y)\nf(x)", X, 0, 1),
        ("written as calls", "`<-`(y, z)\n\"=\"(y, z)\nf(x)", X, 0, 1),
        ("the other name of the dots", r"f(x, \ldots)", X, 0, 1),
    ]);
}

#[test]
fn nested_parts_for_a_system_are_read_when_all_are() {
    check(&[
        ("unix in windows", "f(x)\n#ifdef windows\n#ifdef unix\ng(y)\n#endif\ng(w)\n#endif\nh(z)", X, 1, 2),
        ("windows in unix", "f(x)\n#ifdef unix\n#ifdef windows\ng(y)\n#endif\ng(w)\n#endif\nh(z)", X, 2, 3),
        ("a comment after the name", "f(x)\n#ifdef unix % here\ng(y)\n#endif", X, 1, 2),
    ]);
}

#[test]
fn an_item_is_written_as_r_expects_it() {
    check(&[
        ("between escaped braces", "f(x, y)", r"text \{ \item{x}{A.} \item{y}{B.} \}", 0, 2),
        ("in braces of its own", "f(x, y)", r"{ \item{x}{A.} } \item{y}{B.}", 1, 2),
        ("after a quoted brace", "f(x, y)", r#"\code{"}"} \item{x}{A.} \item{y}{B.}"#, 0, 2),
        ("another macro", "f(x, y)", "\\itemize{x}\n\\item{y}{B.}", 1, 2),
    ]);
}

#[test]
fn sections_that_never_end_give_no_share() {
    for (what, page) in [
        ("an odd quote in code", "\\usage{f(x)}\n\\arguments{\\item{x}{The \\code{x'} of it.}}\n"),
        ("a missing brace in \\arguments", "\\usage{f(x)}\n\\arguments{\\item{x}{A value.}\n\\value{A value.}\n"),
        ("a missing brace in \\usage", "\\usage{f(x)\n\\arguments{\\item{x}{A value.}}\n"),
        ("a missing brace in \\special", "\\usage{\\special{g(y)\nf(x)}\n\\arguments{\\item{x}{A value.}}\n"),
    ] {
        assert_eq!(share_of_page(&format!("\\name{{f}}\n{page}")), Value::Null, "{what}");
    }
    assert_eq!(share_of_page("\\name{f}\n\\usage{f(x)}\n"), 1.0, "a page without \\arguments describes nothing");
}

#[test]
fn a_huge_page_is_read_in_time_that_grows_with_its_size() {
    // A call for each level runs out of stack on the first. The others take minutes when each line
    // looks through every open part, or each \special moves the rest of the text.
    let nested = format!(r"\item{{x}}{{{}{}}}", r"\code{".repeat(1_000_000), "}".repeat(1_000_000));
    let systems = format!("{}\\usage{{f(x)}}\n\\arguments{{{X}}}\n\\name{{f}}\n", "#ifdef unix\n\n".repeat(700_000));
    let specials = format!("{}f(x)", r"\special{}".repeat(800_000));
    let started = std::time::Instant::now();
    assert_eq!(share("f(x)", &nested), 0.0, "nested \\code");
    assert_eq!(share_of_page(&systems), 0.0, "nested #ifdef");
    assert_eq!(share(&specials, X), 0.0, "many \\special");
    let took = started.elapsed().as_secs();
    assert!(took < 60, "took {took} s");
}

#[test]
fn a_usage_of_too_many_lines_r_cannot_parse_gives_no_share() {
    let lines = |n: usize| format!("{}f(x)", "f(x) is no R code\n".repeat(n));
    let started = std::time::Instant::now();
    assert_eq!(share(&lines(10), X), 0.0, "R reads the last line");
    assert_eq!(share(&lines(20_000), X), Value::Null, "R would read it after days");
    let took = started.elapsed().as_secs();
    assert!(took < 60, "took {took} s");
}

#[test]
fn a_usage_whose_lines_join_a_comment_is_given_up_in_time() {
    // The first line is no R code, and each line joined to it makes its comment longer.
    let long = format!("a b # c\n{}f(x)", format!("{}\n", "a".repeat(200)).repeat(20_000));
    let started = std::time::Instant::now();
    assert_eq!(share(&long, X), Value::Null);
    let took = started.elapsed().as_secs();
    assert!(took < 20, "took {took} s");
}
