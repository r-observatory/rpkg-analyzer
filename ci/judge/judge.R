# Whose function is each name the analyzer gives to a package? R's answer, from the namespaces of installed packages.
# Rscript judge.R <part> <parts> <how many> <analyzer> <out.tsv>
a <- commandArgs(TRUE); part <- as.integer(a[1]); parts <- as.integer(a[2]); many <- as.integer(a[3]); bin <- normalizePath(a[4]); out <- a[5]
cran <- "https://cloud.r-project.org"
options(timeout = 300, Ncpus = 4)
all <- available.packages(repos = cran, filters = c("R_version", "OS_type", "duplicates"))
set.seed(61226); chosen <- sort(sample(rownames(all), many)); mine <- chosen[seq_along(chosen) %% parts == part]
bspm::enable(); options(bspm.version.check = FALSE)
try(install.packages(mine, quiet = TRUE))
have <- intersect(mine, rownames(installed.packages())); cat(length(have), "of", length(mine), "installed\n")
defaults <- c("stats", "graphics", "grDevices", "utils", "datasets", "methods")
exports <- function(p) tryCatch(getNamespaceExports(p), error = function(e) character())
tmp <- file.path(tempdir(), "src"); dir.create(tmp)
con <- file(out, "w"); say <- function(...) cat(..., sep = "\t", file = con, append = TRUE); line <- function(...) writeLines(paste(..., sep = "\t"), con)
for (p in have) tryCatch({
  v <- as.character(packageVersion(p))
  if (v != gsub("-", ".", all[p, "Version"], fixed = TRUE) && v != all[p, "Version"]) { line(p, "SKIP", "version", v, all[p, "Version"]); next }
  tar <- download.packages(p, tmp, repos = cran, type = "source", quiet = TRUE)[1, 2]
  untar(tar, exdir = tmp); src <- file.path(tmp, p)
  rec <- suppressWarnings(system2(bin, c(shQuote(src), "--input-kind", "release"), stdout = TRUE, stderr = FALSE))
  rec <- lapply(grep('"rec":"external_call"', rec, fixed = TRUE, value = TRUE), jsonlite::fromJSON, simplifyVector = FALSE)
  ns <- suppressMessages(suppressWarnings(loadNamespace(p)))
  text <- unlist(lapply(list.files(file.path(src, "R"), full.names = TRUE, recursive = TRUE), readLines, warn = FALSE))
  colon <- unique(unlist(regmatches(text, gregexpr("[A-Za-z][A-Za-z0-9.]*:::?`?[^\\s`(,)]+", text, perl = TRUE, useBytes = TRUE))))
  colon <- sub(":::", "::", gsub("`", "", colon, fixed = TRUE), fixed = TRUE)
  imp <- getNamespaceImports(ns); imp <- imp[names(imp) != "base" | vapply(imp, is.character, NA)]
  deps <- setdiff(sub("[ (\n].*", "", trimws(strsplit(paste0(packageDescription(p)$Depends, ""), ",")[[1]])), c("R", "", defaults))
  whose <- function(name) {
    if (!is.null(get0(name, ns, mode = "function", inherits = FALSE))) return("own")
    if (!is.null(get0(name, parent.env(ns), mode = "function", inherits = FALSE)))
      for (i in rev(seq_along(imp))) {
        x <- imp[[i]]
        if (is.character(x) && (name %in% x || name %in% names(x))) return(names(imp)[i])
        if (isTRUE(x) && name %in% exports(names(imp)[i])) return(names(imp)[i])
      }
    if (!is.null(get0(name, baseenv(), mode = "function", inherits = FALSE))) return("base")
    for (d in c(deps, defaults)) if (name %in% exports(d)) return(d)
    "none"
  }
  whole <- names(imp)[vapply(imp, isTRUE, NA)]
  line(p, "PACKAGE", length(rec), paste(whole, collapse = ","), paste(deps, collapse = ","))
  for (r in rec) for (name in names(r$functions)) {
    given <- if (is.null(r$package)) "?" else r$package
    could <- if (is.null(r$could_be[[name]])) "" else r$could_be[[name]]
    line(p, "CALL", given, name, r$functions[[name]], whose(name), as.integer(paste0(given, "::", sub("<-$", "", name)) %in% colon), could)
  }
}, error = function(e) line(p, "ERROR", gsub("[\t\n]+", " ", conditionMessage(e))), finally = unlink(file.path(tmp, p), recursive = TRUE))
close(con)
