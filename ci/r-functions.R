# Writes src/r_functions.txt: every function R's own packages have for others to call.
#
#     Rscript ci/r-functions.R > src/r_functions.txt
#
# Run it with a new version of R, and say in the README which one it was. It reads the packages that
# come with R and nothing else.

# What a NAMESPACE exports on Unix and on Windows: the names in both branches of its if ().
named_exports <- function(directives) {
  names <- character()
  for (d in as.list(directives)) {
    if (!is.call(d)) next
    if (as.character(d[[1L]])[1L] == "export") names <- c(names, vapply(as.list(d)[-1L], as.character, ""))
    else names <- c(names, named_exports(as.list(d)[-1L]))
  }
  names
}

# Functions that base has on Windows alone (src/library/base/R/windows and its help pages), and the one
# export of another package that is no function there.
windows_base <- c("shell", "shell.exec", "Sys.junction")
no_function <- "Filters"

functions_of <- function(package) {
  if (package == "base") {
    names <- ls(baseenv(), all.names = TRUE)
    return(c(names[vapply(names, function(n) is.function(get(n, baseenv())), NA)], windows_base))
  }
  here <- getNamespaceExports(package)
  is_function <- vapply(here, function(n) is.function(getExportedValue(package, n)), NA)
  elsewhere <- setdiff(named_exports(parse(file.path(R.home("library"), package, "NAMESPACE"))), here)
  c(here[is_function], setdiff(elsewhere, no_function))
}

packages <- rownames(installed.packages(.Library, priority = "base"))
lines <- unlist(lapply(packages, function(p) paste(p, unique(functions_of(p)), recycle0 = TRUE)))
stopifnot(!grepl(" .* ", lines))
cat("# Functions of R's own packages, one a line after its package.\n")
cat("# Made by ci/r-functions.R with ", R.version.string, ".\n", sep = "")
writeLines(sort(lines, method = "radix"))
