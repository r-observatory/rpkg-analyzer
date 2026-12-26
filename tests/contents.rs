// What a package ships besides functions, from the names of its files.
mod common;
use common::*;
use serde_json::{json, Value};

const COLUMNS: [&str; 9] = [
    "n_shiny_apps", "n_htmlwidgets", "n_rmarkdown_templates", "n_quarto_extensions", "n_rstudio_addins", "n_stan_files",
    "n_java_files", "n_python_files", "n_exec_scripts",
];

/// Checks what a package of these files counts in `column`, on both kinds of input, and that it counts
/// nowhere else.
fn check(column: &str, files: &[&str], want: i64) {
    let mut all = vec![("DESCRIPTION", DESC)];
    all.extend(files.iter().map(|f| (*f, "x\n")));
    let t = tree(&all);
    for kind in ["release", "git"] {
        let s = summary(&t, kind);
        for other in COLUMNS {
            assert_eq!(s[other], if other == column { want } else { 0 }, "{other} of {files:?} on {kind}");
        }
    }
}

#[test]
fn a_folder_shiny_can_run() {
    let all = |files: &[&str]| tree(&[&[("DESCRIPTION", DESC)], files.iter().map(|f| (*f, "library(shiny)\n")).collect::<Vec<_>>().as_slice()].concat());
    let count = |files: &[&str], want: i64| {
        let t = all(files);
        for kind in ["release", "git"] {
            assert_eq!(summary(&t, kind)["n_shiny_apps"], want, "{files:?} on {kind}");
        }
    };
    count(&["inst/app/app.R"], 1);
    count(&["inst/app/ui.R", "inst/app/server.R", "inst/app/global.R", "inst/app/www/a.css"], 1);
    // shiny finds these names in any case, and takes a page in HTML for ui.R.
    count(&["inst/a/App.r", "inst/b/UI.r", "inst/b/Server.R", "inst/c/server.r", "inst/c/www/index.html"], 3);
    count(&["inst/a/server.R", "inst/a/WWW/index.html", "inst/b/server.R", "inst/b/www/Index.HTML"], 2);
    count(&["inst/a/server.R", "inst/a/b/www/index.html", "inst/b/server.R", "inst/b/awww/index.html"], 0);
    count(&["inst/app.R", "inst/examples/deep/er/app.R"], 2);
    count(&["inst/app/app.R", "inst/app/ui.R", "inst/app/server.R"], 1);
    // The parts of an app, a server without a page, and what is not installed.
    count(&["inst/a/server.R", "inst/b/ui.R", "inst/c/ui.R", "inst/d/server.R", "inst/e/myapp.R", "inst/f/app.Rmd"], 0);
    count(&["app.R", "R/app.R", "tests/app/app.R", "vignettes/app/app.R"], 0);
    // As in nanonext: _server.yml names the package that runs the folder.
    count(&["inst/a/server.R", "inst/a/www/index.html", "inst/a/_server.yml"], 0);
    // shiny sources what is in the folder R/ of an app. An R/ of something else is a folder like others.
    count(&["inst/a/app.R", "inst/a/R/app.R"], 1);
    count(&["inst/a/ui.R", "inst/a/server.R", "inst/a/R/app.R", "inst/a/R/b/app.R"], 2);
    count(&["inst/a/R/app.R", "inst/R/app.R"], 2);
}

#[test]
fn an_app_in_one_file_says_shiny() {
    let count = |files: &[(&str, &[u8])]| {
        let t = tree_bytes(&[&[("DESCRIPTION", DESC.as_bytes())], files].concat());
        summary(&t, "release")["n_shiny_apps"].clone()
    };
    let service = b"library(RestRserve)\napp = Application$new()\n".as_slice();
    assert_eq!(count(&[("inst/a/app.R", service), ("inst/b/app.R", b"plumber::pr_run(pr)\n")]), 0);
    // In any case, and whatever it says of it.
    assert_eq!(count(&[("inst/a/app.R", b"shiny::shinyApp(ui, server)\n"), ("inst/b/app.R", b"# My Shiny app\nrun()\n"), ("inst/c/app.R", service)]), 2);
    // One that says so in Latin-1 is text too.
    assert_eq!(count(&[("inst/a/app.R", b"library(shiny) # caf\xe9\n")]), 1);
    // Two files are shiny's by their names.
    assert_eq!(count(&[("inst/a/ui.R", service), ("inst/a/server.R", service), ("inst/a/app.R", service)]), 1);
    // What is in R/ of a folder that is no app may be one.
    assert_eq!(count(&[("inst/a/app.R", service), ("inst/a/R/app.R", b"library(shiny)\n")]), 1);
    // One that cannot be read may be an app, unless its folder is one or none without it.
    let no_text = b"library(shiny)\n\xff\x00".as_slice();
    assert_eq!(count(&[("inst/a/app.R", no_text), ("inst/b/app.R", b"library(shiny)\n")]), Value::Null);
    assert_eq!(count(&[("inst/a/app.R", no_text), ("inst/a/ui.R", b""), ("inst/a/server.R", b"")]), 1);
    assert_eq!(count(&[("inst/a/app.R", no_text), ("inst/a/_server.yml", b"")]), 0);
    assert_eq!(count(&[("inst/a/app.R", b"library(shiny)\n"), ("inst/a/R/app.R", no_text)]), 1);
}

#[test]
fn a_widget_with_its_dependencies_and_its_script() {
    let count = |files: &[&str], want| check("n_htmlwidgets", files, want);
    count(&["inst/htmlwidgets/a.yaml", "inst/htmlwidgets/a.js", "inst/htmlwidgets/b.yaml", "inst/htmlwidgets/b.js"], 2);
    // As in reactable: the second script is no widget.
    count(&["inst/htmlwidgets/a.yaml", "inst/htmlwidgets/a.js", "inst/htmlwidgets/a.server.js"], 1);
    count(&["inst/htmlwidgets/a.yaml", "inst/htmlwidgets/b.js", "inst/htmlwidgets/c.yml", "inst/htmlwidgets/c.js"], 0);
    count(&["inst/htmlwidgets/lib/a.yaml", "inst/htmlwidgets/lib/a.js", "inst/a.yaml", "inst/a.js"], 0);
}

#[test]
fn a_template_with_a_document_to_begin_with() {
    let count = |files: &[&str], want| check("n_rmarkdown_templates", files, want);
    let at = |name: &str| format!("inst/rmarkdown/templates/{name}");
    let of = |names: &[&str]| names.iter().map(|n| at(n)).collect::<Vec<_>>();
    let files = of(&["a/template.yaml", "a/skeleton/skeleton.Rmd", "b/template.yml", "b/skeleton/skeleton.rmd"]);
    count(&files.iter().map(String::as_str).collect::<Vec<_>>(), 2);
    let files = of(&["a/template.yaml", "a/template.yml", "a/skeleton/skeleton.Rmd", "a/skeleton/a.css"]);
    count(&files.iter().map(String::as_str).collect::<Vec<_>>(), 1);
    // Without the document neither rmarkdown nor RStudio can begin one.
    let files = of(&["a/template.yaml", "b/skeleton/skeleton.Rmd", "template.yaml", "c/d/template.yaml", "c/d/skeleton/skeleton.Rmd"]);
    count(&files.iter().map(String::as_str).collect::<Vec<_>>(), 0);
}

#[test]
fn a_folder_quarto_takes_for_an_extension() {
    let count = |files: &[&str], want| check("n_quarto_extensions", files, want);
    count(&["inst/_extensions/a/_extension.yml", "inst/quarto/_extensions/org/b/_extension.yaml", "inst/ext/_extension.yml"], 3);
    count(&["inst/_extensions/a/_extension.yml", "inst/_extensions/a/_extension.yaml"], 1);
    count(&["_extensions/a/_extension.yml", "vignettes/_extensions/a/_extension.yml", "inst/a/extension.yml"], 0);
}

#[test]
fn an_addin_for_each_function_rstudio_can_call() {
    let addins = |bytes: &[u8]| {
        let t = tree_bytes(&[("DESCRIPTION", DESC.as_bytes()), ("inst/rstudio/addins.dcf", bytes)]);
        summary(&t, "release")["n_rstudio_addins"].clone()
    };
    let two = "Name: A\nDescription: One\n  more\nBinding: a\nInteractive: false\n\nName: B\nBinding: b\n";
    assert_eq!(addins(two.as_bytes()), 2);
    assert_eq!(addins(format!("\n\n{}\n\n\n", two.replace('\n', "\r\n")).as_bytes()), 2);
    // RStudio keeps one for each binding, and an entry without one calls nothing.
    assert_eq!(addins(b"Name: A\nBinding: a\n\nName: B\nBinding: a\n\nName: C\n\nName: D\nBinding:\n\n# Binding: x\n"), 1);
    assert_eq!(addins(b""), 0);
    // As in Rdpack: RStudio opens it where the system takes a name in any case.
    let t = tree(&[("DESCRIPTION", DESC), ("inst/RStudio/addins.dcf", two)]);
    assert_eq!(summary(&t, "release")["n_rstudio_addins"], 2);
    // Not text, so what it holds is not known.
    assert_eq!(addins(b"Name: A\nBinding: \xff\x00\n"), Value::Null);
    check("n_rstudio_addins", &["inst/addins.dcf", "rstudio/addins.dcf", "inst/rstudio/connections.dcf"], 0);
}

#[test]
fn files_in_other_languages() {
    check("n_stan_files", &["inst/stan/a.stan", "src/stan_files/b.stan", "inst/stan/include/c.stan", "exec/d.stan", "a.stan.R", "stan"], 4);
    check("n_java_files", &["inst/java/a.jar", "java/src/org/A.java", "java/A.class", "inst/java/jar"], 2);
    check("n_python_files", &["inst/python/a.py", "inst/python/b/__init__.py", "inst/a.pyc", "src/b.py", "tools/c.py"], 2);
}

#[test]
fn a_script_r_installs_from_exec() {
    // R installs the files that are in exec/ itself and do not begin with a dot.
    check("n_exec_scripts", &["exec/run.R", "exec/run", "exec/.hidden", "exec/sub/a.sh", "inst/exec/b.sh", "exec.R"], 2);
}

#[test]
fn a_branch_counts_what_its_release_has() {
    let t = tree(&[
        ("DESCRIPTION", DESC),
        ("inst/app/app.R", "library(shiny)\n"),
        ("inst/dev/app.R", "library(shiny)\n"),
        ("exec/run", "x\n"),
        ("inst/rstudio/addins.dcf", "Name: A\nBinding: a\n"),
        (".Rbuildignore", "^inst/dev$\n^exec$\n^inst/rstudio$\n"),
    ]);
    let of = |kind| {
        let s = summary(&t, kind);
        ["n_shiny_apps", "n_exec_scripts", "n_rstudio_addins"].map(|k| s[k].clone())
    };
    assert_eq!(of("git"), [json!(1), json!(0), json!(0)]);
    assert_eq!(of("release"), [json!(2), json!(1), json!(1)]);
    // A list of files that is not known gives no figure.
    let t = tree(&[("DESCRIPTION", DESC), ("inst/app/app.R", "x\n"), (".Rbuildignore/x", "y\n")]);
    let s = summary(&t, "git");
    assert!(COLUMNS.iter().all(|k| s.get(*k) == Some(&Value::Null)), "{s}");
}
