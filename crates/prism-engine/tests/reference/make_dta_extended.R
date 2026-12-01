# A .dta file (format 118) with extended missing values (.a to .z) in several storage types, by R's haven, and what
# haven reads back: each value, which cells are missing, and how many hold an extended code rather than plain ".".
# Writes dta_extended.dta and dta_extended_reference.json.
#   Rscript make_dta_extended.R
suppressPackageStartupMessages({ library(haven); library(jsonlite) })
d <- data.frame(
  id = 1:8,
  score = c(10.5, tagged_na("a"), 12.25, NA, tagged_na("b"), 9, tagged_na("z"), 11),
  count = as.integer(c(3, 4, NA, 6, 7, 8, 9, 10)),
  rating = c(1, 2, 3, tagged_na("c"), 5, tagged_na("a"), 2, 1)
)
d$count[c(2, 5)] <- tagged_na("d")
d$rating <- labelled(d$rating, c(Low = 1, High = 5, Refused = tagged_na("c")))
write_dta(d, "dta_extended.dta", version = 15)
back <- read_dta("dta_extended.dta")
vals <- lapply(back[c("score", "count", "rating")], function(v) { v <- as.numeric(zap_labels(v)); v[is.na(v)] <- NA; v })
tagged <- sum(sapply(back[c("score", "count", "rating")], function(v) sum(!is.na(na_tag(v)))))
ref <- list(values = vals, tagged = tagged, plain = sum(sapply(vals, function(v) sum(is.na(v)))) - tagged)
writeLines(toJSON(ref, auto_unbox = TRUE, digits = NA, na = "null", pretty = TRUE), "dta_extended_reference.json")
cat("wrote dta_extended_reference.json\n")
