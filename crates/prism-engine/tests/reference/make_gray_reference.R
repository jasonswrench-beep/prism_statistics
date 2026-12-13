# Reference values for Gray's test (PS-164; for the test to be written once the variance is taken from Gray 1988): cmprsk::cuminc's k-sample test
# of the cumulative incidence, for the event (status 1) and the competing event (status 2), on competing_data.csv by
# grp (two groups) and by thirds of x1 (three groups, cut at -0.43 and 0.43).
#   Rscript make_gray_reference.R
suppressMessages(library(cmprsk))
d <- read.csv("competing_data.csv")
d$third <- cut(d$x1, c(-Inf, -0.43, 0.43, Inf), labels = FALSE)
v <- c()
for (g in c("grp", "third")) {
  ci <- cuminc(d$time, d$status, d[[g]], cencode = 0)
  for (k in 1:2) {
    v[[paste0("gray.", g, ".", k, ".stat")]] <- ci$Tests[k, "stat"]
    v[[paste0("gray.", g, ".", k, ".p")]] <- ci$Tests[k, "pv"]
    v[[paste0("gray.", g, ".", k, ".df")]] <- ci$Tests[k, "df"]
  }
}
lines <- sprintf('  "%s": %s', names(v), sprintf("%.17g", unlist(v)))
writeLines(c("{", paste0('  "_made_with": "', R.version.string, ", cmprsk ", packageVersion("cmprsk"), '",'), paste(lines, collapse = ",\n"), "}"), "gray_reference.json")
