# Reference modification indices under FIML (prism-engine/tests/sem_reference.rs, PS-150): lavaan's modindices() for
# the three-factor model and a model with an observed predictor, on holzinger_missing.csv.
# Run from this folder: Rscript make_fiml_mi_reference.R
suppressMessages(library(lavaan))
d <- read.csv("holzinger_missing.csv")
v <- c()
models <- list(cfa = "visual =~ x1 + x2 + x3\ntextual =~ x4 + x5 + x6\nspeed =~ x7 + x8 + x9",
               pred = "visual =~ x1 + x2 + x3\ntextual =~ x4 + x5 + x6\ntextual ~ visual + x7")
for (key in names(models)) {
  f <- sem(models[[key]], data = d, missing = "ml")
  mi <- modindices(f, sort. = TRUE)
  mi <- mi[mi$mi >= 3.84, ]
  for (k in seq_len(nrow(mi))) {
    lab <- paste0(mi$lhs[k], mi$op[k], mi$rhs[k])
    v[[paste0(key, ".", lab, ".mi")]] <- mi$mi[k]
    v[[paste0(key, ".", lab, ".epc")]] <- mi$epc[k]
  }
}
lines <- sprintf('  "%s": %s', names(v), sprintf("%.17g", unlist(v)))
writeLines(c("{", paste0('  "_made_with": "', R.version.string, ", lavaan ", packageVersion("lavaan"), '",'), paste(lines, collapse = ",\n"), "}"), "fiml_mi_reference.json")
