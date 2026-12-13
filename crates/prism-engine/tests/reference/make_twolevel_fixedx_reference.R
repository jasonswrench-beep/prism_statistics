# Reference values for a two-level model whose predictor is named at both levels, with fixed.x (lavaan's default):
# prism-engine/tests/sem_reference.rs, two_level_predictor_at_both_levels. Run from this folder:
# Rscript make_twolevel_fixedx_reference.R
suppressMessages(library(lavaan))
d <- read.csv("twolevel.csv")
m <- "level: 1\n  y2 ~ y1\nlevel: 2\n  y2 ~ y1 + w1"
v <- c()
for (fx in c(TRUE, FALSE)) {
  f <- sem(m, data = d, cluster = "cluster", fixed.x = fx)
  p <- if (fx) "fx" else "nfx"
  fm <- fitMeasures(f, c("chisq", "df"))
  v[[paste0(p, ".fit.chisq")]] <- unname(fm[["chisq"]]); v[[paste0(p, ".fit.df")]] <- unname(fm[["df"]])
  pe <- parameterEstimates(f)
  for (r in which(pe$op == "~")) {
    k <- paste0(p, ".", pe$lhs[r], "~", pe$rhs[r], ".", pe$level[r])
    v[[paste0(k, ".est")]] <- pe$est[r]; v[[paste0(k, ".se")]] <- pe$se[r]
  }
}
# PS-150: a contextual effect (the between slope less the within one) as a defined parameter, and the same slope at
# both levels through a shared label (an equality constraint across levels: one degree of freedom).
f <- sem("level: 1\n  y2 ~ bw*y1\nlevel: 2\n  y2 ~ bb*y1 + w1\n  ctx := bb - bw", data = d, cluster = "cluster")
pe <- parameterEstimates(f)
r <- which(pe$op == ":=")
v[["ctx.est"]] <- pe$est[r]; v[["ctx.se"]] <- pe$se[r]
f <- sem("level: 1\n  y2 ~ b*y1\nlevel: 2\n  y2 ~ b*y1 + w1", data = d, cluster = "cluster")
fm <- fitMeasures(f, c("chisq", "df", "npar"))
v[["eq.fit.chisq"]] <- unname(fm[["chisq"]]); v[["eq.fit.df"]] <- unname(fm[["df"]])
pe <- parameterEstimates(f)
r <- which(pe$op == "~" & pe$rhs == "y1")[1]
v[["eq.b.est"]] <- pe$est[r]; v[["eq.b.se"]] <- pe$se[r]
f <- sem("level: 1\n  y2 ~ b1*y1\nlevel: 2\n  y2 ~ b2*y1 + w1\n  b1 == b2", data = d, cluster = "cluster")
v[["eqc.fit.chisq"]] <- unname(fitMeasures(f, "chisq"))

lines <- sprintf('  "%s": %s', names(v), sprintf("%.17g", unlist(v)))
writeLines(c("{", paste0('  "_made_with": "', R.version.string, ", lavaan ", packageVersion("lavaan"), '",'), paste(lines, collapse = ",\n"), "}"), "twolevel_fixedx_reference.json")
