# Instrumental variables by two-stage least squares, computed in base R as ivreg computes it (ivreg isn't installed
# here): coefficients and standard errors from the projected design, the first-stage F tests of the instruments, the
# Wu-Hausman test (first-stage residuals added to the ordinary regression) and the Sargan test. Writes iv_data.csv and
# iv_reference.json.
#   Rscript make_iv_reference.R
suppressPackageStartupMessages(library(jsonlite))
set.seed(20261202)
n <- 200
z1 <- rnorm(n); z2 <- rnorm(n); z3 <- rbinom(n, 1, 0.5); w <- rnorm(n)
u <- rnorm(n)
x1 <- 0.8 * z1 + 0.5 * z2 + 0.3 * w + 0.7 * u + rnorm(n)
x2 <- 0.6 * z3 + 0.4 * z1 - 0.5 * u + rnorm(n)
y <- 1 + 0.5 * x1 - 0.8 * x2 + 0.4 * w + u + rnorm(n)
d <- data.frame(y, x1, x2, w, z1, z2, z3)
d[] <- lapply(d, function(v) round(v, 4))
write.csv(d, "iv_data.csv", row.names = FALSE)
one <- function(endo, exo, inst) {
  X <- cbind(1, as.matrix(d[c(endo, exo)])); Z <- cbind(1, as.matrix(d[c(exo, inst)])); y <- d$y
  Xh <- Z %*% solve(crossprod(Z), crossprod(Z, X))
  b <- drop(solve(crossprod(Xh, X), crossprod(Xh, y)))
  e <- y - drop(X %*% b); k <- ncol(X); s2 <- sum(e^2) / (n - k)
  se <- sqrt(diag(s2 * solve(crossprod(Xh, X))))
  # The same coefficients from lm on the projected design (a check of the algebra).
  stopifnot(max(abs(coef(lm(y ~ Xh - 1)) - b)) < 1e-10)
  weak <- sapply(endo, function(v) { f <- lm(d[[v]] ~ Z - 1); r <- if (length(exo)) lm(d[[v]] ~ as.matrix(d[exo])) else lm(d[[v]] ~ 1); anova(r, f)$F[2] })
  res <- sapply(endo, function(v) residuals(lm(d[[v]] ~ Z - 1)))
  h <- anova(lm(y ~ X - 1), lm(y ~ cbind(X, res) - 1))$F[2]
  sargan <- if (length(inst) > length(endo)) n * summary(lm(e ~ Z - 1))$r.squared else NA
  # lm without intercept gives the uncentered R²; the centered one is what's wanted (Z holds the intercept).
  if (!is.na(sargan)) sargan <- n * (1 - sum(residuals(lm(e ~ Z - 1))^2) / sum((e - mean(e))^2))
  list(b = unname(b), se = unname(se), weak = unname(weak), hausman = h, sargan = sargan, sigma = sqrt(s2))
}
ref <- list(over = one(c("x1", "x2"), "w", c("z1", "z2", "z3")), exact = one("x1", c("w", "x2"), "z1"))
writeLines(toJSON(ref, auto_unbox = TRUE, digits = NA, pretty = TRUE, na = "null"), "iv_reference.json")
cat("wrote iv_reference.json\n")
