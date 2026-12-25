# What R itself says of the R code of the packages below a folder: which files are code, which functions they
# define at top level, and which of these call which. R parses the files and runs nothing of them.
# Rscript --vanilla reference.R <folder of packages> <output>. Lines, tab-separated:
# package F file ok|broken / package D file name line / package E from to
args <- commandArgs(TRUE)
out <- file(args[2], "w", encoding = "UTF-8")
say <- function(...) writeLines(gsub("[\r\n]", " ", paste(..., sep = "\t")), out)
heads <- function(e, own) {  # the names of the functions called anywhere in e, but for those of another package
  found <- new.env()
  walk <- function(e) {
    if (is.call(e)) {
      f <- e[[1L]]
      if (is.symbol(f) || is.character(f)) assign(as.character(f)[1L], TRUE, found)
      else if (is.call(f) && length(f) == 3L && as.character(f[[1L]])[1L] %in% c("::", ":::") && as.character(f[[2L]])[1L] == own)
        assign(as.character(f[[3L]])[1L], TRUE, found)
      for (i in seq_along(e)) if (!identical(e[[i]], quote(expr = ))) walk(e[[i]])
    } else if (is.pairlist(e)) for (i in seq_along(e)) if (!identical(e[[i]], quote(expr = ))) walk(e[[i]])
  }
  walk(e)
  ls(found, all.names = TRUE)
}
read <- function(f, encoding) {
  lines <- readLines(f, warn = FALSE, skipNul = TRUE)
  if (!is.na(encoding) && !encoding %in% c("UTF-8", "unknown")) lines <- iconv(lines, encoding, "UTF-8", sub = "byte")
  else if (!all(validUTF8(lines))) lines <- iconv(lines, "latin1", "UTF-8")
  parse(text = sub("^\ufeff", "", lines), keep.source = TRUE, encoding = "UTF-8")
}
for (package in sort(list.files(args[1]))) {
  at <- file.path(args[1], package)
  d <- tryCatch(read.dcf(file.path(at, "DESCRIPTION"), c("Package", "Encoding")), error = function(e) cbind(package, NA))
  own <- unname(d[1, 1]); if (is.na(own)) own <- package
  files <- tools::list_files_with_type(file.path(at, "R"), "code", full.names = FALSE, OS_subdirs = c("unix", "windows"))
  defined <- list()
  for (f in files) {
    code <- tryCatch(suppressWarnings(read(file.path(at, "R", f), unname(d[1, 2]))), error = function(e) NULL)
    say(package, "F", file.path("R", f), if (is.null(code)) "broken" else "ok")
    where <- attr(code, "srcref")
    for (i in seq_along(code)) {
      e <- code[[i]]
      if (!is.call(e) || length(e) != 3L || !as.character(e[[1L]])[1L] %in% c("<-", "=", "<<-")) next
      if (!is.call(e[[3L]]) || !identical(e[[3L]][[1L]], quote(`function`))) next
      name <- if (is.symbol(e[[2L]]) || is.character(e[[2L]])) as.character(e[[2L]]) else paste(deparse(e[[2L]]), collapse = " ")
      say(package, "D", file.path("R", f), name, where[[i]][1L])
      defined[[length(defined) + 1L]] <- list(name, e[[3L]])
    }
  }
  names <- unique(vapply(defined, `[[`, "", 1L))
  for (x in defined) for (to in intersect(tryCatch(heads(x[[2L]], own), error = function(e) character()), names)) say(package, "E", x[[1L]], to)
}
close(out)
