# Firth's penalized logistic regression, by direct maximization of the penalized log-likelihood
# l(b) + 0.5 log|X'WX| with base R's optim (logistf isn't installed here; this is an independent route to the same
# estimates, tests and profile intervals logistf reports). Writes firth_data.csv and firth_reference.json.
#   Rscript make_firth_reference.R
suppressPackageStartupMessages(library(jsonlite))
set.seed(20261201)
n <- 40
x1 <- round(rnorm(n), 2)
x2 <- rbinom(n, 1, 0.4)
y <- rbinom(n, 1, plogis(-0.5 + 1.2 * x1))
y[x2 == 1 & x1 > 0.8] <- 1          # near-separation in a corner
d <- data.frame(y = y, x1 = x1, x2 = x2)
# A second dataset with complete separation, where maximum likelihood has no finite estimate.
s <- data.frame(y = c(0, 0, 0, 0, 1, 1, 1, 1, 0, 1), x = c(1, 2, 3, 4, 5, 6, 7, 8, 2.5, 6.5))
write.csv(d, "firth_data.csv", row.names = FALSE)
write.csv(s, "firth_separated.csv", row.names = FALSE)
pl <- function(b, X, y) {
  eta <- drop(X %*% b); p <- plogis(eta); W <- pmax(p * (1 - p), 1e-300)
  sum(y * eta - ifelse(eta > 0, eta + log1p(exp(-eta)), log1p(exp(eta)))) + 0.5 * determinant(crossprod(X * sqrt(W)))$modulus[1]
}
fitpl <- function(X, y, fixed = integer(0), at = numeric(0), start = rep(0, ncol(X))) {
  free <- setdiff(seq_len(ncol(X)), fixed)
  f <- function(bf) { b <- numeric(ncol(X)); b[free] <- bf; b[fixed] <- at; -pl(b, X, y) }
  if (length(free) == 1) {
    o <- optimize(f, start[free] + c(-30, 30), tol = 1e-12); par <- o$minimum
  } else {
    o <- optim(start[free], f, method = "BFGS", control = list(reltol = 1e-16, maxit = 10000))
    o <- optim(o$par, f, method = "Nelder-Mead", control = list(reltol = 1e-16, maxit = 20000))
    o <- optim(o$par, f, method = "BFGS", control = list(reltol = 1e-16, maxit = 10000)); par <- o$par
  }
  b <- numeric(ncol(X)); b[free] <- par; b[fixed] <- at; list(b = b, pl = pl(b, X, y))
}
one <- function(X, y) {
  full <- fitpl(X, y)
  p <- plogis(drop(X %*% full$b)); I <- crossprod(X * sqrt(p * (1 - p)))
  se <- sqrt(diag(solve(I)))
  chi <- sapply(seq_len(ncol(X)), function(j) 2 * (full$pl - fitpl(X, y, j, 0, full$b)$pl))
  crit <- qchisq(0.95, 1)
  prof <- function(j, v) 2 * (full$pl - fitpl(X, y, j, v, full$b)$pl) - crit
  ci <- t(sapply(seq_len(ncol(X)), function(j) c(
    uniroot(function(v) prof(j, v), c(full$b[j] - 8 * se[j], full$b[j]), tol = 1e-10)$root,
    uniroot(function(v) prof(j, v), c(full$b[j], full$b[j] + 8 * se[j]), tol = 1e-10)$root)))
  null <- fitpl(X, y, seq_len(ncol(X))[-1], rep(0, ncol(X) - 1), full$b)
  list(b = full$b, se = unname(se), chi = chi, p = pchisq(chi, 1, lower.tail = FALSE), lower = ci[, 1], upper = ci[, 2],
       model_chi = 2 * (full$pl - null$pl), pl = full$pl)
}
ref <- list(main = one(cbind(1, d$x1, d$x2), d$y), separated = one(cbind(1, s$x), s$y))
writeLines(toJSON(ref, auto_unbox = TRUE, digits = NA, pretty = TRUE), "firth_reference.json")
cat("wrote firth_reference.json\n")
