# Generalized linear mixed models with a random intercept, by R's lme4::glmer. Writes glmm_data.csv and
# glmm_reference.json.
#   Rscript make_glmm_reference.R
suppressPackageStartupMessages({ library(lme4); library(jsonlite) })
set.seed(20261130)
k <- 30
m <- sample(4:12, k, replace = TRUE)
school <- rep(seq_len(k), m)
n <- length(school)
u <- rnorm(k, 0, 0.8)[school]
x1 <- round(rnorm(n), 3)
x2 <- sample(0:1, n, replace = TRUE)
logt <- round(log(runif(n, 0.5, 3)), 4)
d <- data.frame(
  school = school, x1 = x1, x2 = x2, logt = logt,
  pass = rbinom(n, 1, plogis(-0.3 + 0.7 * x1 + 0.5 * x2 + u)),
  events = rpois(n, exp(0.2 + 0.3 * x1 - 0.4 * x2 + 0.6 * u + logt))
)
write.csv(d, "glmm_data.csv", row.names = FALSE)
ctl <- glmerControl(optimizer = "nloptwrap", optCtrl = list(xtol_abs = 1e-12, ftol_abs = 1e-14, xtol_rel = 1e-12, maxeval = 1e5), tolPwrss = 1e-12)
one <- function(f) {
  list(b = unname(fixef(f)), se = unname(sqrt(diag(as.matrix(vcov(f))))), sigma = unname(sqrt(VarCorr(f)$school[1])),
       loglik = as.numeric(logLik(f)), aic = AIC(f))
}
ref <- list(
  logistic_laplace = one(glmer(pass ~ x1 + x2 + (1 | school), family = binomial, data = d, control = ctl)),
  logistic_agq = one(glmer(pass ~ x1 + x2 + (1 | school), family = binomial, data = d, nAGQ = 10, control = ctl)),
  poisson_offset = one(glmer(events ~ x1 + x2 + offset(logt) + (1 | school), family = poisson, data = d, control = ctl)),
  poisson_agq = one(glmer(events ~ x1 + (1 | school), family = poisson, data = d, nAGQ = 7, control = ctl))
)
writeLines(toJSON(ref, auto_unbox = TRUE, digits = NA, pretty = TRUE), "glmm_reference.json")
cat("wrote glmm_reference.json\n")
