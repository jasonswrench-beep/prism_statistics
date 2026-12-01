# Generalized linear models with a family and a link, by R's glm. Writes glm_data.csv and glm_reference.json.
#   Rscript make_glm_reference.R
suppressPackageStartupMessages(library(jsonlite))
set.seed(20261129)
n <- 120
x1 <- round(rnorm(n, 0, 1), 3)
x2 <- round(runif(n, 0, 2), 3)
g <- sample(1:3, n, replace = TRUE)
mu_pos <- exp(0.6 + 0.3 * x1 - 0.2 * x2 + 0.15 * (g == 2) - 0.1 * (g == 3))
d <- data.frame(
  x1 = x1, x2 = x2, g = g,
  ypos = round(rgamma(n, shape = 3, scale = mu_pos / 3), 4),
  yig = round(mu_pos * exp(rnorm(n, 0, 0.25)), 4),
  ybin = rbinom(n, 1, pnorm(-0.2 + 0.8 * x1 - 0.3 * x2)),
  ycount = rpois(n, exp(0.5 + 0.4 * x1 + 0.1 * x2)),
  ynum = round(exp(1 + 0.2 * x1 + 0.1 * x2) + rnorm(n, 0, 0.3), 4),
  logt = round(log(runif(n, 0.5, 2)), 4)
)
write.csv(d, "glm_data.csv", row.names = FALSE)
d$g <- factor(d$g)
ctl <- glm.control(epsilon = 1e-14, maxit = 200)
one <- function(f) {
  s <- summary(f)
  list(b = unname(coef(f)), se = unname(s$coefficients[, 2]), deviance = f$deviance, null_deviance = f$null.deviance,
       aic = f$aic, dispersion = s$dispersion, df_residual = f$df.residual)
}
ref <- list(
  gamma_inverse = one(glm(ypos ~ x1 + x2 + g, family = Gamma(), data = d, control = ctl)),
  gamma_log = one(glm(ypos ~ x1 + x2 + g, family = Gamma(link = "log"), data = d, control = ctl)),
  inverse_gaussian = one(glm(yig ~ x1 + x2, family = inverse.gaussian(link = "log"), data = d, control = ctl)),
  inverse_gaussian_canonical = one(glm(yig ~ x2, family = inverse.gaussian(), data = d, control = ctl)),
  probit = one(glm(ybin ~ x1 + x2, family = binomial(link = "probit"), data = d, control = ctl)),
  cloglog = one(glm(ybin ~ x1 + x2, family = binomial(link = "cloglog"), data = d, control = ctl)),
  poisson_sqrt = one(glm(ycount ~ x1 + x2, family = poisson(link = "sqrt"), data = d, control = ctl)),
  poisson_offset = one(glm(ycount ~ x1 + x2 + offset(logt), family = poisson(), data = d, control = ctl)),
  gaussian_log = one(glm(ynum ~ x1 + x2, family = gaussian(link = "log"), data = d, control = ctl)),
  gaussian = one(glm(ynum ~ x1 + x2 + g, family = gaussian(), data = d, control = ctl))
)
writeLines(toJSON(ref, auto_unbox = TRUE, digits = NA, pretty = TRUE), "glm_reference.json")
cat("wrote glm_reference.json\n")
