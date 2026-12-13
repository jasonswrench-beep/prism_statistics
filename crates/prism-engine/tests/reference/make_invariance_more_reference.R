# Reference values for measurement invariance's score tests and latent means (PS-150): prism-engine/tests/sem_reference.rs,
# invariance_score_tests_and_latent_means. Run from this folder: Rscript make_invariance_more_reference.R
suppressMessages(library(lavaan))
hs <- read.csv("holzinger.csv")
hsm <- "visual =~ x1 + x2 + x3
textual =~ x4 + x5 + x6
speed =~ x7 + x8 + x9"
v <- c()
put <- function(name, x) v[[name]] <<- unname(x)
groups <- unique(hs$school)
for (st in c("metric", "scalar")) {
  eq <- if (st == "metric") "loadings" else c("loadings", "intercepts")
  f <- cfa(hsm, hs, group = "school", group.equal = eq)
  pt <- parTable(f)
  st_ <- lavTestScore(f)$uni
  # Each constraint .pA. == .pB. releases group B's copy: named by that parameter and its group.
  for (r in seq_len(nrow(st_))) {
    k <- which(pt$plabel == st_$rhs[r])
    name <- paste0(pt$lhs[k], pt$op[k], pt$rhs[k])
    put(paste0("score.", st, ".", name, ".", groups[pt$group[k]]), st_$X2[r])
  }
  if (st == "scalar") {
    pe <- parameterEstimates(f)
    for (r in which(pe$op == "~1" & pe$lhs %in% c("visual", "textual", "speed") & pe$group == 2)) {
      put(paste0("lmean.", pe$lhs[r], ".est"), pe$est[r]); put(paste0("lmean.", pe$lhs[r], ".se"), pe$se[r])
    }
  }
}
lines <- sprintf('  "%s": %s', names(v), sprintf("%.17g", unlist(v)))
writeLines(c("{", paste0('  "_made_with": "', R.version.string, ", lavaan ", packageVersion("lavaan"), '",'), paste(lines, collapse = ",\n"), "}"), "invariance_more_reference.json")
