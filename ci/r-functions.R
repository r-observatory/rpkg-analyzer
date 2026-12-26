# Writes src/r_functions.txt, every function R's own packages have for others to call, and
# src/r_base.txt, which of those of base are primitive and which base has only since R 4.0.0 or later.
#
#     Rscript ci/r-functions.R > src/r_functions.txt
#     Rscript ci/r-functions.R base > src/r_base.txt
#
# Run both with a new version of R, and say in the README which one it was. They read the packages and
# the NEWS that come with R and nothing else.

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

# The functions NEWS calls new in R 4.0.0 or later, as "name version". It says so in one of the ways
# below: "New functions Tailcall() and Exec()", "New ...names() utility", "L %||% R newly in base",
# "The plot() S3 generic function is now in package base". Many are not of base.
new_functions <- function() {
  news <- utils::news()
  version <- numeric_version(news$Version, strict = FALSE)
  news <- news[!is.na(version) & version >= "4.0.0", ]
  text <- gsub("[[:space:]]+", " ", news$Text)
  name <- "([.]{0,3}[A-Za-z][.\\w]*(<-)?|%[^% ]+%)"
  words <- "([a-z-]+ ){0,3}"
  ways <- c(
    paste0("\\b[Nn]ew ", words, "(functions?|generic),? (function )?", name, "\\(\\)((, and|,| and) ", name, "\\(\\))*"),
    paste0("\\b([Nn]ew|[Ee]xperimental|low-level) ", words, name, "\\(\\) (utility|function)"),
    paste0(name, " \\S+ newly in base"),
    paste0(name, "\\(\\) S3 generic function is now in package .?base"),
    paste0("created via ", name, "\\(\\) and can accept multiple socket connections via ", name, "\\(\\)")
  )
  found <- lapply(ways, function(way) {
    said <- regmatches(text, gregexpr(way, text, perl = TRUE))
    names <- regmatches(unlist(said), gregexpr(paste0(name, "(?=\\(\\)| \\S+ newly)"), unlist(said), perl = TRUE))
    paste(unlist(names), rep(rep(news$Version, lengths(said)), lengths(names)), recycle0 = TRUE)
  })
  unique(unlist(found))
}

if (identical(commandArgs(TRUE), "base")) {
  base <- functions_of("base")
  is_primitive <- vapply(setdiff(base, windows_base), function(n) is.primitive(get(n, baseenv())), NA)
  new <- new_functions()
  lines <- c(paste("primitive", names(which(is_primitive))), paste("new", new[sub(" .*", "", new) %in% base]))
  cat("# Functions of base that are primitive, and those it has only since R 4.0.0 or later, by R's NEWS.\n")
} else {
  packages <- rownames(installed.packages(.Library, priority = "base"))
  lines <- unlist(lapply(packages, function(p) paste(p, unique(functions_of(p)), recycle0 = TRUE)))
  stopifnot(!grepl(" .* ", lines))
  cat("# Functions of R's own packages, one a line after its package.\n")
}
cat("# Made by ci/r-functions.R with ", R.version.string, ".\n", sep = "")
writeLines(sort(lines, method = "radix"))
