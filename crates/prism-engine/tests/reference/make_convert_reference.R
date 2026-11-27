# Reads the files PrismStatistics wrote by converting statfile.sav and dates.sav (converted/*.dta, converted/*.xlsx; see
# prism-engine/tests/convert_reference.rs) and compares, for each variable, what R reads from them with what R reads from
# the original .sav file: the values (user-missing codes as missing for .dta, which keeps them as extended missing
# values; as their codes for .xlsx, which keeps the codes), the value labels and the variable label. Writes
# convert_reference.json. Uses haven and readxl (CRAN). Run from this folder: Rscript make_convert_reference.R
suppressMessages({ library(haven); library(readxl) })
same <- function(a, b) isTRUE(all.equal(a, b, check.attributes = FALSE))
plain <- function(x) {
  if (inherits(x, "Date") || inherits(x, "POSIXct") || inherits(x, "hms") || inherits(x, "difftime")) return(as.numeric(x))
  x <- zap_labels(x)
  if (is.character(x)) x[x == ""] <- NA
  x
}
rows <- character()
for (f in c("statfile", "dates")) {
  missing_out <- read_sav(paste0(f, ".sav"), user_na = FALSE)
  codes_kept <- read_sav(paste0(f, ".sav"), user_na = TRUE)
  d <- read_dta(file.path("converted", paste0(f, ".dta")))
  x <- read_excel(file.path("converted", paste0(f, ".xlsx")), sheet = "Data", col_types = "list")
  for (v in names(missing_out)) {
    a <- plain(missing_out[[v]])
    b <- plain(d[[v]])
    # A span of time is a clock time on 1 January 1960 in a .dta file: R reads it as seconds since 1970.
    if (inherits(missing_out[[v]], "hms")) b <- b + 315619200
    # A label on a user-missing code is on the extended missing value the code became (a tagged NA in haven), after
    # the labels on ordinary codes.
    la <- attr(codes_kept[[v]], "labels"); lb <- attr(d[[v]], "labels")
    na <- attr(codes_kept[[v]], "na_values"); rng <- attr(codes_kept[[v]], "na_range")
    gone <- as.numeric(la) %in% na | (if (length(rng) == 2) as.numeric(la) >= rng[1] & as.numeric(la) <= rng[2] else FALSE)
    la <- la[order(gone, as.numeric(la))]; gone <- sort(gone)
    labels <- length(la) == length(lb) && same(names(la), names(lb)) &&
      same(unname(as.numeric(la)[!gone]), unname(as.numeric(lb)[!gone])) && all(is_tagged_na(lb[gone]))
    label <- identical(attr(missing_out[[v]], "label"), attr(d[[v]], "label"))
    # The workbook: dates as dates (readxl gives POSIXct) or, before 1 March 1900, as ISO text; spans as fractions of a day.
    k <- codes_kept[[v]]
    cells <- x[[v]]
    w <- vapply(cells, function(c) {
      if (is.null(c) || (length(c) == 1 && is.na(c))) return(NA_real_)
      # readxl gives a span as a time on 31 December 1899, where a workbook's day 0 is.
      if (inherits(c, "POSIXct") && inherits(k, "hms")) return(as.numeric(c) - as.numeric(as.POSIXct("1899-12-31", tz = "UTC")))
      if (inherits(c, "POSIXct")) return(if (inherits(k, "Date")) as.numeric(as.Date(c)) else as.numeric(c))
      if (is.character(c) && inherits(k, "Date")) return(as.numeric(as.Date(c)))
      if (is.character(c)) return(NA_real_)
      as.numeric(c) * if (inherits(k, "hms")) 86400 else 1
    }, numeric(1))
    kv <- if (is.character(k)) { z <- zap_labels(k); z[z == ""] <- NA; z } else as.numeric(unclass(k))
    wv <- if (is.character(k)) vapply(cells, function(c) if (is.null(c) || is.na(c)) NA_character_ else as.character(c), "") else round(w, 6)
    if (!is.character(k)) kv <- round(kv, 6)
    rows <- c(rows, sprintf('{"file":"%s","variable":"%s","dta_values":%s,"dta_value_labels":%s,"dta_label":%s,"xlsx_values":%s}',
      f, v, tolower(same(a, b)), tolower(labels), tolower(label), tolower(same(kv, wv))))
  }
}
writeLines(c("[", paste(rows, collapse = ",\n"), "]"), "convert_reference.json")
