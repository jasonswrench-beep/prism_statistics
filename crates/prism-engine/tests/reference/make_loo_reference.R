# Reference values for PSIS-LOO and the casewise log-likelihood (prism-engine/src/analysis/sem/mcmc.rs tests).
# Run from this folder: Rscript make_loo_reference.R
# 1. loo_fixture.csv holds casewise log-likelihoods from PrismStatistics' own draws (written by the ignored test
#    write_loo_fixture: rows are draws, chain by chain, the first column the chain). loo is run on exactly that matrix.
# 2. The casewise log-likelihood at a fixed parameter vector (blavaan's posterior means in bayes_sem_reference.json),
#    from lavaan's implied covariance and mvtnorm::dmvnorm, conditional on the fixed predictors as blavaan's is.
suppressMessages({ library(loo); library(lavaan); library(mvtnorm); library(jsonlite) })
v <- c()
put <- function(name, x) v[[name]] <<- unname(x)

f <- read.csv("loo_fixture.csv")
chain <- f$chain
ll <- as.matrix(f[, -1])
r_eff <- relative_eff(exp(ll), chain_id = chain)
fit <- loo(ll, r_eff = r_eff)
for (m in c("elpd_loo", "p_loo", "looic")) {
  put(m, fit$estimates[m, "Estimate"]); put(paste0("se_", m), fit$estimates[m, "SE"])
}
k <- pareto_k_values(fit)
kt <- attr(pareto_k_table(fit), "k_threshold")
put("k_threshold", kt); put("k_bad", sum(k > kt))
for (i in seq_along(r_eff)) put(paste0("r_eff.", i), r_eff[i])
for (i in seq_along(k)) put(paste0("k.", i), k[i])

ref <- fromJSON("bayes_sem_reference.json")
hs <- read.csv("holzinger.csv")
casell <- function(p, model) {
  pt <- parTable(sem(model, hs, do.fit = FALSE))
  free <- pt$free > 0
  pt$start[free] <- unlist(ref[paste0(p, ".", pt$lhs, pt$op, pt$rhs, ".mean")[free]])
  pt$est <- pt$start  # lavaan takes the starting values from est when it is present
  fit <- sem(model, hs, start = pt, do.fit = FALSE)
  stopifnot(max(abs(parTable(fit)$est - pt$est)) == 0)  # every parameter, the fixed predictors' sample moments included
  S <- lavInspect(fit, "implied")$cov
  ov <- rownames(S)
  Y <- as.matrix(hs[, ov])
  mu <- colMeans(Y)
  l <- dmvnorm(Y, mu, S, log = TRUE)
  x <- lavNames(fit, "ov.x")
  if (length(x)) l <- l - dmvnorm(Y[, x, drop = FALSE], mu[x], S[x, x, drop = FALSE], log = TRUE)
  for (i in seq_along(l)) put(paste0(p, ".ll.", i), l[i])
}
casell("bcfa", "visual =~ x1 + x2 + x3\ntextual =~ x4 + x5 + x6\nspeed =~ x7 + x8 + x9")
casell("bpath", "x4 ~ x1 + x2\nx9 ~ x4 + x1")

lines <- sprintf('  "%s": %s', names(v), sprintf("%.17g", unlist(v)))
writeLines(c("{", paste0('  "_made_with": "', R.version.string, ", loo ", packageVersion("loo"), ", posterior ", packageVersion("posterior"), ", lavaan ", packageVersion("lavaan"), ", mvtnorm ", packageVersion("mvtnorm"), '",'), paste(lines, collapse = ",\n"), "}"), "loo_reference.json")
