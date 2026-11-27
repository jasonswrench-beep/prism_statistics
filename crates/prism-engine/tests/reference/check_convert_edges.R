# The awkward .dta and .xlsx files of tests/convert_edges.rs, read in R (haven and readxl). Write them first:
#   PRISM_EDGE_OUT=<folder> cargo test -p prism-engine --test convert_edges
# then: Rscript check_convert_edges.R <folder>
# Prints one line per check and stops with an error when any fails.

suppressPackageStartupMessages({ library(haven); library(readxl) })
dir <- commandArgs(trailingOnly = TRUE)[1]
f <- function(name) file.path(dir, name)
failed <- 0
check <- function(what, ok) {
  ok <- isTRUE(ok)
  cat(if (ok) "ok  " else "FAIL", what, "\n")
  if (!ok) failed <<- failed + 1
}
xl <- function(name) read_excel(f(name), sheet = "Data", trim_ws = FALSE, .name_repair = "minimal")

# No cases
d <- read_dta(f("nocases.dta"))
check("nocases.dta: no cases, three variables", nrow(d) == 0 && ncol(d) == 3)
check("nocases.dta: d is a date", inherits(d$d, "Date"))
x <- xl("nocases.xlsx")
check("nocases.xlsx: no cases, three variables", nrow(x) == 0 && identical(names(x), c("x", "t", "d")))

# Empty columns
d <- read_dta(f("empty.dta"))
check("empty.dta: x all missing", all(is.na(d$x)) && length(d$x) == 3)
check("empty.dta: t all empty", all(d$t == ""))
check("empty.dta: d a date and time, all missing", inherits(d$d, "POSIXct") && all(is.na(d$d)))
check("empty.dta: k", identical(as.numeric(d$k), c(1, 2, 3)))
x <- xl("empty.xlsx")
check("empty.xlsx: three cases", nrow(x) == 3 && identical(as.numeric(x$k), c(1, 2, 3)))

# Names
d <- read_dta(f("names.dta"))
cat("     names.dta:", paste(names(d), collapse = " "), "\n")
check("names.dta: nine distinct names of 32 characters or fewer", length(unique(tolower(names(d)))) == 9 && all(nchar(names(d)) <= 32))
check("names.dta: no reserved names", !any(names(d) %in% c("str10", "if", "strL", "long")))
x <- xl("names.xlsx")
check("names.xlsx: the names as they were", identical(names(x), c("str10", "if", "strL", "long", "aé", "a_", "x1234567890123456789012345678901234567890", "x12345678901234567890123456789012345678901", "Ünïcødé")))

# Text
want <- list(
  at_limit = c(strrep("a", 2045), "x"),
  past_limit = c(strrep("b", 2046), NA),
  wide_chars = c(strrep("é", 1023), "ü"),
  odd = c("  spaces  ", "<a & \"b\"> 'c' \U0001F600 tab\there\nline"),
  cut = c("ééé", "€"))
d <- read_dta(f("text.dta"))
for (v in names(want)) {
  # haven reads a missing text as empty and trims the spaces at the end of a short text.
  w <- sub(" +$", "", want[[v]]); w[is.na(w)] <- ""
  check(paste0("text.dta: ", v), identical(as.character(d[[v]]), w))
}
x <- xl("text.xlsx")
for (v in names(want)) check(paste0("text.xlsx: ", v), identical(as.character(x[[v]]), want[[v]]))

# Numbers
want <- list(big = c(1e300, -8.98e307, 1e15 + 1), small = c(5e-324, -0, 0.1 + 0.2), whole = c(9007199254740993, -1e16, 123456789012))
d <- read_dta(f("numbers.dta"))
x <- xl("numbers.xlsx")
for (v in names(want)) {
  check(paste0("numbers.dta: ", v), identical(as.numeric(d[[v]]), want[[v]]))
  check(paste0("numbers.xlsx: ", v), identical(as.numeric(x[[v]]), want[[v]]))
}

# Dates
day <- as.Date(c(-61730, -25568, -25509, -25508, 2932896, -3653), origin = "1970-01-01")
moment <- c(1700000000.123, -2300000000, 0, 951782400.5, NA, -1)
span <- c(-3600, 90000, 0, 1.25, 86400, NA)
d <- read_dta(f("dates.dta"))
check("dates.dta: day", inherits(d$day, "Date") && identical(as.numeric(d$day), as.numeric(day)))
check("dates.dta: moment, to the millisecond", isTRUE(all.equal(as.numeric(d$moment), moment, tolerance = 0, scale = 1)) || max(abs(as.numeric(d$moment) - moment), na.rm = TRUE) < 1e-3)
check("dates.dta: span, as a time on 1 January 1960", max(abs(as.numeric(d$span) - (span - 315619200)), na.rm = TRUE) < 1e-3)
x <- xl("dates.xlsx")
# 1800 and 1899 can't be workbook dates, so the whole column is ISO text; so is the 1897 moment's column and the
# negative span's.
check("dates.xlsx: day, as ISO text", identical(x$day, format(day)))
check("dates.xlsx: moment, as ISO text", identical(x$moment, c("2023-11-14T22:13:20.123", "1897-02-11T15:06:40", "1970-01-01", "2000-02-29T00:00:00.5", NA, "1969-12-31T23:59:59")))
check("dates.xlsx: span, as text", identical(x$span, c("-01:00:00", "25:00:00", "00:00:00", "00:00:01.25", "24:00:00", NA)))

# Labels and missing codes
d <- read_dta(f("labels.dta"))
lab <- attr(d$q, "labels")
check("labels.dta: q's values, with 99 and 98 missing", identical(as.numeric(zap_missing(d$q)), c(1, -3, NA, NA, 5, NA)))
check("labels.dta: 99 is .a and 98 is .b", identical(na_tag(d$q)[3:4], c("a", "b")))
check("labels.dta: labels on the codes", identical(names(lab)[!is.na(lab)], c("Minus three", "One", paste(rep("Ü", 200), collapse = ""), "Five")))
check("labels.dta: labels on the missing codes", identical(names(lab)[is.na(lab)], c("Refused", "Don't know")) && identical(na_tag(lab[is.na(lab)]), c("a", "b")))
check("labels.dta: the label shortened to 80", identical(attr(d$q, "label"), strrep("L", 80)))
check("labels.dta: t has no labels", is.null(attr(d$t, "labels")))
x <- read_excel(f("labels.xlsx"), sheet = "Variables")
check("labels.xlsx: the Variables sheet lists q's labels and codes", grepl("99 = Refused", x$`Value labels`[1]) && identical(x$`Missing codes`[1], "99, 97 to 98"))

# Wide
d <- read_dta(f("wide.dta"))
check("wide.dta: 800 variables, 2 cases", ncol(d) == 800 && nrow(d) == 2 && identical(as.numeric(d$v799), c(799, NA)))
x <- xl("wide.xlsx")
check("wide.xlsx: 800 variables (the blank last case left out)", ncol(x) == 800 && identical(names(x)[800], "v799") && identical(as.numeric(x$v799[1]), 799))

if (failed > 0) stop(failed, " checks failed")
cat("all checks passed\n")
