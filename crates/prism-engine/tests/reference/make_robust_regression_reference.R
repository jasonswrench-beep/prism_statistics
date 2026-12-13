# Reference values for Robust Regression (prism-engine/tests/robust_regression_reference.rs): Huber M-estimation as
# MASS::rlm with its defaults, converged further (acc = 1e-12), on R's stackloss data and with a factor (warwick).
# Run from this folder: Rscript make_robust_regression_reference.R
suppressMessages(library(MASS))
d <- stackloss; names(d) <- c("air", "temp", "acid", "loss")
d$band <- cut(d$temp, c(0, 19, 22, 100), labels = c("low", "mid", "high"))
write.csv(d, "stackloss.csv", row.names = FALSE)
v <- c()
put <- function(name, x) v[[name]] <<- unname(x)
for (spec in list(list(key = "a", f = loss ~ air + temp + acid), list(key = "b", f = loss ~ air + band))) {
  m <- rlm(spec$f, data = d, maxit = 500, acc = 1e-12)
  s <- summary(m)
  est <- coef(s)
  for (k in seq_len(nrow(est))) {
    put(paste0(spec$key, ".coef.", k - 1, ".b"), est[k, 1]); put(paste0(spec$key, ".coef.", k - 1, ".se"), est[k, 2]); put(paste0(spec$key, ".coef.", k - 1, ".t"), est[k, 3])
  }
  put(paste0(spec$key, ".scale"), m$s)
}
lines <- sprintf('  "%s": %s', names(v), sprintf("%.17g", unlist(v)))
writeLines(c("{", paste0('  "_made_with": "', R.version.string, ", MASS ", packageVersion("MASS"), '",'), paste(lines, collapse = ",\n"), "}"), "robust_regression_reference.json")
