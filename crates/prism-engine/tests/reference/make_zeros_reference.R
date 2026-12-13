# Zero-inflated and hurdle count models, by R's pscl (zeroinfl, hurdle), on simulated data with extra zeros.
# Writes zeros_data.csv and zeros_reference.json.
#   Rscript make_zeros_reference.R
suppressPackageStartupMessages({ library(pscl); library(jsonlite) })
set.seed(20261212)
n <- 400
x1 <- round(rnorm(n), 3)
x2 <- sample(0:1, n, replace = TRUE)
structural <- rbinom(n, 1, plogis(-0.6 + 0.8 * x2))
mu <- exp(0.5 + 0.4 * x1 - 0.3 * x2)
y <- ifelse(structural == 1, 0, rnbinom(n, mu = mu, size = 2))
d <- data.frame(y = y, x1 = x1, x2 = x2)
write.csv(d, "zeros_data.csv", row.names = FALSE)
one <- function(f, nb) {
  s <- summary(f)$coefficients
  out <- list(count_b = unname(s$count[seq_len(3), 1]), count_se = unname(s$count[seq_len(3), 2]),
              zero_b = unname(s$zero[, 1]), zero_se = unname(s$zero[, 2]), loglik = as.numeric(logLik(f)), aic = AIC(f))
  if (nb) out$theta <- f$theta[[1]]
  out
}
ref <- list(
  zip = one(zeroinfl(y ~ x1 + x2, data = d, dist = "poisson", control = zeroinfl.control(reltol = 1e-14, EM = TRUE)), FALSE),
  zinb = one(zeroinfl(y ~ x1 + x2, data = d, dist = "negbin", control = zeroinfl.control(reltol = 1e-14, EM = TRUE)), TRUE),
  hp = one(hurdle(y ~ x1 + x2, data = d, dist = "poisson", control = hurdle.control(reltol = 1e-14)), FALSE),
  hnb = one(hurdle(y ~ x1 + x2, data = d, dist = "negbin", control = hurdle.control(reltol = 1e-14)), TRUE)
)
writeLines(toJSON(ref, auto_unbox = TRUE, digits = NA, pretty = TRUE), "zeros_reference.json")
cat("wrote zeros_reference.json; zeros:", sum(y == 0), "of", n, "\n")
