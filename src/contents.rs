// What a package ships besides functions, from the names of its files. Each rule is that of the tool
// which looks for the file.

use regex::Regex;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::LazyLock;

const ADDINS: &str = "inst/rstudio/addins.dcf";

pub struct Contents {
    pub shiny_apps: usize,
    pub htmlwidgets: usize,
    pub rmarkdown_templates: usize,
    pub quarto_extensions: usize,
    /// None when there is a file of them that is no text.
    pub rstudio_addins: Option<usize>,
    pub stan_files: usize,
    pub java_files: usize,
    pub python_files: usize,
    pub exec_scripts: usize,
}

pub fn contents(root: &Path, files: &[String]) -> Contents {
    let all: BTreeSet<&str> = files.iter().map(String::as_str).collect();
    let count = |is: &dyn Fn(&str) -> bool| all.iter().filter(|f| is(f)).count();
    // The folders of inst/ that hold a file of this name.
    let folders_with = |is: &dyn Fn(&str) -> bool| -> BTreeSet<&str> {
        let split = all.iter().filter_map(|f| f.rsplit_once('/'));
        split.filter(|(dir, name)| (*dir == "inst" || dir.starts_with("inst/")) && is(name)).map(|(dir, _)| dir).collect()
    };

    Contents {
        shiny_apps: shiny_apps(files),
        // getDependency() in htmlwidgets 1.6.4 reads both files of a widget by its name.
        htmlwidgets: count(&|f| {
            let widget = f.strip_prefix("inst/htmlwidgets/").and_then(|f| f.strip_suffix(".yaml")).filter(|name| !name.contains('/'));
            widget.is_some_and(|name| all.contains(format!("inst/htmlwidgets/{name}.js").as_str()))
        }),
        // draft() in rmarkdown 2.32 reads template.yaml, and RStudio template.yml where there is none.
        // Both begin with the document in skeleton/.
        rmarkdown_templates: folders_with(&|name| matches!(name, "template.yaml" | "template.yml"))
            .into_iter()
            .filter(|dir| dir.strip_prefix("inst/rmarkdown/templates/").is_some_and(|name| !name.contains('/')))
            .filter(|dir| ["Rmd", "rmd"].iter().any(|ext| all.contains(format!("{dir}/skeleton/skeleton.{ext}").as_str())))
            .count(),
        // extensionFile() in quarto takes either name. A package keeps the folder where it likes and
        // copies it to _extensions/.
        quarto_extensions: folders_with(&|name| matches!(name, "_extension.yml" | "_extension.yaml")).len(),
        // RStudio opens the file by this name, which Windows and macOS take in any case.
        rstudio_addins: match all.get(ADDINS).or_else(|| all.iter().find(|f| f.eq_ignore_ascii_case(ADDINS))) {
            Some(file) => crate::read(root, file).map(|text| addins(&text)),
            None => Some(0),
        },
        stan_files: count(&|f| f.ends_with(".stan")),
        java_files: count(&|f| f.ends_with(".jar") || f.ends_with(".java")),
        python_files: count(&|f| f.starts_with("inst/") && f.ends_with(".py")),
        // R installs what Sys.glob("exec/*") finds, without folders. rstantools once kept models there.
        exec_scripts: count(&|f| {
            f.strip_prefix("exec/").is_some_and(|name| !name.contains('/') && !name.starts_with('.') && !name.ends_with(".stan"))
        }),
    }
}

/// The folders under inst/ that shinyAppDir() in shiny 1.15.0 runs and that have a page to show: app.R,
/// or server.R with ui.R or www/index.html. It takes the names in any case. A folder with _server.yml is
/// run by the package named there.
fn shiny_apps(files: &[String]) -> usize {
    let installed: BTreeSet<String> = files.iter().filter(|f| f.starts_with("inst/")).map(|f| f.to_lowercase()).collect();
    let dirs: BTreeSet<&str> = installed.iter().filter_map(|f| Some(f.rsplit_once('/')?.0)).collect();
    let is_app = |dir: &&str| {
        let has = |name: &str| installed.contains(&format!("{dir}/{name}"));
        let is_whole = has("app.r") || has("server.r") && (has("ui.r") || has("www/index.html"));
        is_whole && !has("_server.yml")
    };
    dirs.into_iter().filter(is_app).count()
}

/// How many addins RStudio takes from the text: the AddinRegistry in its SessionRAddins.cpp reads what is
/// between empty lines as one, and keeps one for each function they call.
fn addins(text: &str) -> usize {
    static BINDING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^Binding[ \t]*:[ \t]*(\S+)").unwrap());
    let text = text.replace("\r\n", "\n");
    let bindings = text.split("\n\n").filter_map(|addin| Some(BINDING.captures(addin)?.get(1)?.as_str()));
    bindings.collect::<BTreeSet<_>>().len()
}
