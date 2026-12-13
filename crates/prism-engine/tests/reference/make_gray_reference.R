# Reference values for Gray's test (PS-164), on competing_data.csv by grp (two groups) and by thirds of x1 (three
# groups, cut at -0.43 and 0.43), for the event (status 1) and the competing event (status 2):
#   Rscript make_gray_reference.R
#
# * gray.paper.*: Gray's test as Gray (1988) gives it, equations (2.3)-(2.11) with rho = 0, written here in R from
#   the paper alone, each S_r^0 estimated under the null as 1 - F_1^0 - F_2r (left limits), F_1^0 by (2.11). This is
#   what PrismStatistics computes.
# * gray.logrank.*: with no competing event and no tied times the test is the log-rank test, so on the times jittered
#   apart (seed 1, up to 0.01) and the competing events treated as censored it must equal survival::survdiff.
# * gray.cmprsk.*: cmprsk::cuminc's test. cmprsk estimates the variance at tied times in its own discrete-time way,
#   which the paper doesn't give, so its statistics differ somewhat from the paper's (its score is the same).
suppressMessages({ library(cmprsk); library(survival) })
d <- read.csv("competing_data.csv")
d$third <- cut(d$x1, c(-Inf, -0.43, 0.43, Inf), labels = FALSE)

gray1988 <- function(time, status, grp, cause) {
  gs <- sort(unique(grp)); K <- length(gs); n <- length(time)
  ts <- sort(unique(time[status != 0])); m <- length(ts)
  Y <- S <- F1 <- F2 <- dN1 <- dN2 <- matrix(0, m, K)           # S, F1, F2: left limits, by group
  for (k in 1:K) {
    tk <- time[grp == gs[k]]; sk <- status[grp == gs[k]]
    s <- 1; f1 <- 0; f2 <- 0
    for (i in 1:m) {
      y <- sum(tk >= ts[i]); e1 <- sum(tk == ts[i] & sk == cause); e2 <- sum(tk == ts[i] & sk != 0 & sk != cause)
      Y[i, k] <- y; S[i, k] <- s; F1[i, k] <- f1; F2[i, k] <- f2; dN1[i, k] <- e1; dN2[i, k] <- e2
      if (y > 0) { f1 <- f1 + s * e1 / y; f2 <- f2 + s * e2 / y; s <- s * (1 - (e1 + e2) / y) }
    }
  }
  dF2 <- ifelse(Y > 0, S * dN2 / pmax(Y, 1), 0)                  # (2.3) for the other cause
  R <- ifelse(Y > 0, Y * (1 - F1) / S, 0)                         # R_k, the weight K_k (rho = 0)
  h <- matrix(0, m, K); dF10 <- numeric(m); F10m <- numeric(m); f <- 0
  for (i in 1:m) {                                                 # (2.11), with S_r^0 = 1 - F_1^0 - F_2r
    F10m[i] <- f
    S0 <- 1 - f - F2[i, ]
    h[i, ] <- ifelse(Y[i, ] > 0 & S0 > 0, Y[i, ] / S0, 0) / n
    dF10[i] <- if (sum(h[i, ]) > 0) sum(dN1[i, ]) / (n * sum(h[i, ])) else 0
    f <- f + dF10[i]
  }
  hd <- rowSums(h); G10 <- 1 - F10m; dGam <- ifelse(G10 > 0, dF10 / G10, 0)
  z <- colSums(dN1 - R / pmax(rowSums(R), 1e-300) * rowSums(dN1))    # (2.6)
  tau <- sapply(1:K, function(k) max(which(Y[, k] > 0)))
  a <- b2 <- array(0, c(m, K, K))
  for (k in 1:K) for (r in 1:K) {                                  # (2.10)
    d1 <- ifelse(hd > 0 & G10 > 0, (R[, k] / n) * ((k == r) - h[, r] / hd) / G10, 0)
    cc <- cumsum(d1 * dGam); ctau <- cc[tau[k]]
    S0 <- G10 - F2[, r]; ratio <- ifelse(S0 > 0, G10 / S0, 0)
    a[, k, r] <- d1 + (1 - ratio) * (ctau - cc)
    b2[, k, r] <- -ratio * (ctau - cc)
  }
  V <- matrix(0, K, K)
  for (k in 1:K) for (kk in 1:K) for (r in 1:K) {
    w <- ifelse(h[, r] > 0, 1 / h[, r], 0)
    V[k, kk] <- V[k, kk] + n * (sum(a[, k, r] * a[, kk, r] * w * dF10) + sum(b2[, k, r] * b2[, kk, r] * w * dF2[, r]))
  }
  i <- 1:(K - 1)
  list(stat = drop(z[i] %*% solve(V[i, i, drop = FALSE], z[i])), df = K - 1, z = z)
}

v <- c()
for (g in c("grp", "third")) {
  ci <- cuminc(d$time, d$status, d[[g]], cencode = 0)
  for (k in 1:2) {
    p <- gray1988(d$time, d$status, d[[g]], k)
    v[[paste0("gray.paper.", g, ".", k, ".stat")]] <- p$stat
    v[[paste0("gray.paper.", g, ".", k, ".p")]] <- pchisq(p$stat, p$df, lower.tail = FALSE)
    v[[paste0("gray.paper.", g, ".", k, ".z1")]] <- p$z[1]
    v[[paste0("gray.cmprsk.", g, ".", k, ".stat")]] <- ci$Tests[k, "stat"]
    v[[paste0("gray.cmprsk.", g, ".", k, ".p")]] <- ci$Tests[k, "pv"]
  }
}
j <- d; set.seed(1); j$time <- j$time + runif(nrow(j), 0, 0.01); j$status[j$status == 2] <- 0
for (g in c("grp", "third")) {
  v[[paste0("gray.logrank.", g, ".stat")]] <- survdiff(Surv(time, status == 1) ~ j[[g]], j)$chisq
  v[[paste0("gray.logrank.", g, ".paper")]] <- gray1988(j$time, j$status, j[[g]], 1)$stat
}
write.csv(j[, c("time", "status", "grp", "x1")], "gray_untied.csv", row.names = FALSE)
lines <- sprintf('  "%s": %s', names(v), sprintf("%.17g", unlist(v)))
writeLines(c("{", paste0('  "_made_with": "', R.version.string, ", cmprsk ", packageVersion("cmprsk"), ", survival ", packageVersion("survival"), '",'), paste(lines, collapse = ",\n"), "}"), "gray_reference.json")
