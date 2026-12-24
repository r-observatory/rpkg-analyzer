// undocumented_params_rate: the arguments \usage shows against those \arguments describes.
// Each expected share is what tools::checkDocFiles() of R 4.6.2 finds in the same page, with
// `...` left out.
mod common;
use common::*;
use serde_json::Value;

/// The share for a package whose one help page has this \usage and these \arguments.
fn share(usage: &str, arguments: &str) -> Value {
    let page = format!("\\name{{f}}\n\\alias{{f}}\n\\title{{T}}\n\\usage{{\n{usage}\n}}\n\\arguments{{\n{arguments}\n}}\n");
    let t = tree(&[("DESCRIPTION", DESC), ("NAMESPACE", "export(f)\n"), ("man/f.Rd", &page)]);
    summary(&t, "release")["undocumented_params_rate"].clone()
}

/// (what is tested, \usage, \arguments, arguments not described, arguments shown)
type Case = (&'static str, &'static str, &'static str, usize, usize);

fn check(cases: &[Case]) {
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|(what, usage, arguments, missing, shown)| {
            let got = share(usage, arguments);
            let same = got.as_f64().is_some_and(|g| (g - *missing as f64 / *shown as f64).abs() < 1e-12);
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
