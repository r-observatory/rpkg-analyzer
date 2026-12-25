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
    let count = |files: &[&str], want| check("n_shiny_apps", files, want);
    count(&["inst/app/app.R"], 1);
    count(&["inst/app/ui.R", "inst/app/server.R", "inst/app/global.R", "inst/app/www/a.css"], 1);
    // shiny finds these names in any case, and takes a page in HTML for ui.R.
    count(&["inst/a/App.r", "inst/b/UI.r", "inst/b/Server.R", "inst/c/server.r", "inst/c/www/index.html"], 3);
    count(&["inst/app.R", "inst/examples/deep/er/app.R"], 2);
    count(&["inst/app/app.R", "inst/app/ui.R", "inst/app/server.R"], 1);
    // The parts of an app, a server without a page, and what is not installed.
    count(&["inst/a/server.R", "inst/b/ui.R", "inst/c/ui.R", "inst/d/server.R", "inst/e/myapp.R", "inst/f/app.Rmd"], 0);
    count(&["app.R", "R/app.R", "tests/app/app.R", "vignettes/app/app.R"], 0);
    // As in nanonext: _server.yml names the package that runs the folder.
    count(&["inst/a/server.R", "inst/a/www/index.html", "inst/a/_server.yml"], 0);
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
        ("inst/app/app.R", "x\n"),
        ("inst/dev/app.R", "x\n"),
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
