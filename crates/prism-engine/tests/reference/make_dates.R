# Writes the date fixtures for prism-engine/tests/dates_reference.rs (dates.sav, dates.dta, dates.sas7bdat) and, from R's
# own values, dates_reference.json: each value's number (days since 1970-01-01 for a date, seconds for the others) and
# R's text for it, plus the summaries R gives. Uses haven and hms (CRAN). Run from this folder: Rscript make_dates.R
suppressMessages({ library(haven); library(hms) })
d <- as.Date(c("2026-01-05", "1969-12-31", "1900-03-01", "2024-02-29", NA, "1583-01-01", "2099-12-31", "2026-01-06"))
t <- as.POSIXct(c("2026-01-05 14:30:05", "1969-12-31 23:59:58", "1900-03-01 00:00:00", "2024-02-29 12:00:00", NA, "1960-01-01 00:00:01", "2099-12-31 23:59:59", "2026-07-01 01:00:00"), tz = "UTC")
h <- hms(c(52205, 0, 86399, 100000, NA, 60, 3600, 36000))   # 100000 is 27:46:40, past 24 hours
df <- data.frame(d = d, t = t)
df$h <- h
write_sav(df, "dates.sav")
write_dta(df[c("d", "t")], "dates.dta", version = 15)
u <- df; attr(u$d, "format.sas") <- "DATE9."; attr(u$t, "format.sas") <- "DATETIME20."
suppressWarnings(write_sas(u, "dates.sas7bdat"))
num <- function(x) paste0("[", paste(ifelse(is.na(x), "null", sprintf("%.15g", as.numeric(x))), collapse = ","), "]")
str <- function(x) paste0("[", paste(ifelse(is.na(x), "null", paste0('"', x, '"')), collapse = ","), "]")
one <- function(x) sprintf("%.15g", as.numeric(x))
v <- d[!is.na(d)]
s <- c(
  sprintf('"d": %s', num(d)), sprintf('"d_text": %s', str(format(d, "%Y-%m-%d"))),
  sprintf('"t": %s', num(t)), sprintf('"t_text": %s', str(ifelse(format(t, "%H%M%S") == "000000", format(t, "%Y-%m-%d"), format(t, "%Y-%m-%dT%H:%M:%S")))),
  sprintf('"h": %s', num(as.numeric(h))), sprintf('"h_text": %s', str(sprintf("%02d:%02d:%02d", as.numeric(h) %/% 3600, (as.numeric(h) %% 3600) %/% 60, as.numeric(h) %% 60))),
  sprintf('"mean": "%s"', format(mean(v))), sprintf('"median": "%s"', format(median(v))), sprintf('"min": "%s"', format(min(v))), sprintf('"max": "%s"', format(max(v))),
  sprintf('"sd": %s', one(sd(as.numeric(v)))), sprintf('"range": %s', one(diff(range(as.numeric(v))))),
  sprintf('"diff": %s', num(as.numeric(d) - as.numeric(as.Date("2000-01-01")))),
  sprintf('"order": %s', num(order(d, na.last = TRUE))), sprintf('"after": %s', num(as.integer(d >= as.Date("2024-02-29"))))
)
for (f in c("dates.sav", "dates.dta", "dates.sas7bdat")) {
  r <- switch(tools::file_ext(f), sav = read_sav(f), dta = read_dta(f), read_sas(f))
  s <- c(s, sprintf('"%s": {%s}', f, paste(sapply(names(r), function(n) sprintf('"%s": %s', n, num(r[[n]]))), collapse = ", ")))
  cat(f, sapply(r, function(x) class(x)[1]), "\n")
}
writeLines(paste0("{", paste(s, collapse = ",\n "), "}"), "dates_reference.json")
cat(R.version.string, "haven", as.character(packageVersion("haven")), "\n")
