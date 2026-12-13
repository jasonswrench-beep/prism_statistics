# Reference values for the 3PL model, person scores (EAP θ and its SE) and item information (PS-112), from mirt.
# Run from this folder: Rscript make_irt_more_reference.R. Writes threepl_data.csv and irt_more_reference.json.
suppressMessages(library(mirt))
set.seed(20261213)
v <- list()
put <- function(name, x) v[[name]] <<- unname(x)
# Six hard right-or-wrong items with guessing (so the lower asymptotes are visible), 5000 cases.
a <- matrix(c(1.5, 2.0, 1.8, 2.2, 1.6, 1.9)); d <- matrix(c(-1.0, -1.5, -0.5, -2.0, -1.2, -0.8)); g <- c(0.2, 0.15, 0.25, 0.2, 0.2, 0.15)
x <- as.data.frame(simdata(a, d, 5000, itemtype = "dich", guess = g))
names(x) <- paste0("q", 1:6)
write.csv(x, "threepl_data.csv", row.names = FALSE)
m <- mirt(x, 1, itemtype = "3PL", SE = TRUE, TOL = 1e-10, verbose = FALSE, technical = list(NCYCLES = 20000))
cf <- coef(m, printSE = TRUE)
for (i in 1:6) {
  it <- cf[[paste0("q", i)]]
  # mirt estimates the guessing parameter on the logit scale.
  put(paste0("tpl.a.q", i), it["par", "a1"]); put(paste0("tpl.d.q", i), it["par", "d"]); put(paste0("tpl.g.q", i), plogis(it["par", "logit(g)"]))
  put(paste0("tpl.a.se.q", i), it["SE", "a1"]); put(paste0("tpl.d.se.q", i), it["SE", "d"]); put(paste0("tpl.lg.se.q", i), it["SE", "logit(g)"])
}
put("tpl.logl", as.numeric(logLik(m))); put("tpl.converged", m@OptimInfo$converged)
g2 <- M2(m); put("tpl.m2.mirt", g2$M2); put("tpl.m2.df", g2$df)
# M2 written out (Maydeu-Olivares and Joe): margins on mirt's 61-point grid, their covariance Xi, and Delta by central
# differences in (a, d, g). mirt's M2() reports a different value for the 3PL, which no choice of Delta reproduces.
cfs <- coef(m, simplify = TRUE)$items; par <- cbind(cfs[, "a1"], cfs[, "d"], cfs[, "g"]); J <- 6; N <- nrow(x)
th <- seq(-6, 6, length.out = 61); w <- dnorm(th); w <- w / sum(w)
P <- function(par) sapply(1:J, function(j) par[j, 3] + (1 - par[j, 3]) * plogis(par[j, 1] * th + par[j, 2]))
pairs <- t(combn(J, 2))
marg <- function(par) { p <- P(par); c(colSums(w * p), apply(pairs, 1, function(ab) sum(w * p[, ab[1]] * p[, ab[2]]))) }
e <- marg(par); obs <- c(colMeans(x), apply(pairs, 1, function(ab) mean(x[, ab[1]] * x[, ab[2]])))
terms <- c(as.list(1:J), lapply(1:nrow(pairs), function(i) pairs[i, ])); pp <- P(par)
ex <- function(items) sum(w * apply(pp[, unique(items), drop = FALSE], 1, prod))
M <- length(terms); Xi <- matrix(0, M, M)
for (a in 1:M) for (b in 1:M) Xi[a, b] <- ex(c(terms[[a]], terms[[b]])) - e[a] * e[b]
D <- NULL
for (j in 1:J) for (k in 1:3) { h <- 1e-5; up <- par; dn <- par; up[j, k] <- up[j, k] + h; dn[j, k] <- dn[j, k] - h; D <- cbind(D, (marg(up) - marg(dn)) / (2 * h)) }
Xi_i <- solve(Xi); C <- Xi_i - Xi_i %*% D %*% solve(t(D) %*% Xi_i %*% D) %*% t(D) %*% Xi_i
put("tpl.m2", as.numeric(N * t(obs - e) %*% C %*% (obs - e)))
fs <- fscores(m, method = "EAP", full.scores.SE = TRUE)
put("tpl.eap", fs[1:5, 1]); put("tpl.eap.se", fs[1:5, 2]); put("tpl.rxx", empirical_rxx(fs))
th <- matrix(c(-2, -1, 0, 1, 2))
put("tpl.info", testinfo(m, th)); put("tpl.info.q3", iteminfo(extract.item(m, 3), th))
# The 2PL and graded models on the LSAT7 and Science data: EAP scores and information.
lsat <- read.csv("lsat7.csv")
m2 <- mirt(lsat, 1, itemtype = "2PL", TOL = 1e-10, verbose = FALSE)
fs2 <- fscores(m2, method = "EAP", full.scores.SE = TRUE)
put("lsat.eap", fs2[1:5, 1]); put("lsat.eap.se", fs2[1:5, 2]); put("lsat.rxx", empirical_rxx(fs2))
put("lsat.info", testinfo(m2, th)); put("lsat.info.i2", iteminfo(extract.item(m2, 2), th))
sci <- read.csv("science.csv")
m3 <- mirt(sci, 1, itemtype = "graded", TOL = 1e-10, verbose = FALSE)
fs3 <- fscores(m3, method = "EAP", full.scores.SE = TRUE)
put("sci.eap", fs3[1:5, 1]); put("sci.eap.se", fs3[1:5, 2]); put("sci.info", testinfo(m3, th))
writeLines(jsonlite::toJSON(v, digits = NA, auto_unbox = TRUE, pretty = TRUE), "irt_more_reference.json")
