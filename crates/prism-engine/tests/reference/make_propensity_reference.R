# Propensity scores in base R with the sandwich package (MatchIt and WeightIt aren't installed here): the logistic
# score, inverse probability weights (ATE and ATT) and greedy 1:1 nearest-neighbor matching without replacement from the
# highest score down (MatchIt's defaults), standardized mean differences over the unadjusted SD, and the effect from
# lm with vcovHC (HC0) for weighting and vcovCL by pair (HC1) for matching. Writes propensity_data.csv and
# propensity_reference.json.
#   Rscript make_propensity_reference.R
suppressPackageStartupMessages({ library(sandwich); library(jsonlite) })
set.seed(20261203)
n <- 160
age <- round(rnorm(n, 40, 10)); sev <- round(rnorm(n), 2); site <- sample(1:3, n, replace = TRUE)
treat <- rbinom(n, 1, plogis(-2 + 0.04 * age + 0.8 * sev + 0.5 * (site == 3)))
y <- round(10 + 2 * treat + 0.1 * age + 1.5 * sev + rnorm(n, 0, 2), 3)
d <- data.frame(treat, age, sev, site, y)
write.csv(d, "propensity_data.csv", row.names = FALSE)
X <- cbind(age = d$age, sev = d$sev, site2 = as.numeric(d$site == 2), site3 = as.numeric(d$site == 3))
ps <- fitted(glm(treat ~ age + sev + factor(site), family = binomial, data = d, control = glm.control(epsilon = 1e-14, maxit = 100)))
tr <- d$treat == 1
smd <- function(w, estimand) {
  den <- if (estimand == "att") apply(X[tr, ], 2, sd) else sqrt((apply(X[tr, ], 2, var) + apply(X[!tr, ], 2, var)) / 2)
  wm <- function(x, w) sum(x * w) / sum(w)
  list(before = unname((colMeans(X[tr, ]) - colMeans(X[!tr, ])) / den),
       after = unname(sapply(1:ncol(X), function(j) (wm(X[tr, j], w[tr]) - wm(X[!tr, j], w[!tr])) / den[j])))
}
weighting <- function(estimand) {
  w <- if (estimand == "ate") ifelse(tr, 1 / ps, 1 / (1 - ps)) else ifelse(tr, 1, ps / (1 - ps))
  f <- lm(y ~ treat, data = d, weights = w)
  c(list(effect = unname(coef(f)[2]), se = sqrt(vcovHC(f, type = "HC0")[2, 2]),
         ess_t = sum(w[tr])^2 / sum(w[tr]^2), ess_c = sum(w[!tr])^2 / sum(w[!tr]^2)), smd(w, estimand))
}
matching <- function(caliper = NULL) {
  cal <- if (is.null(caliper)) Inf else caliper * sd(ps)
  order_t <- which(tr)[order(-ps[tr], which(tr))]
  free <- which(!tr); pairs <- NULL
  for (t in order_t) {
    if (!length(free)) break
    dd <- abs(ps[free] - ps[t]); k <- which(dd == min(dd))[1]
    if (dd[k] > cal) next
    pairs <- rbind(pairs, c(t, free[k])); free <- free[-k]
  }
  w <- numeric(n); w[pairs] <- 1
  m <- data.frame(y = d$y[c(pairs[, 1], pairs[, 2])], treat = rep(1:0, each = nrow(pairs)), pair = rep(seq_len(nrow(pairs)), 2))
  f <- lm(y ~ treat, data = m)
  c(list(effect = unname(coef(f)[2]), se = sqrt(vcovCL(f, cluster = ~pair, type = "HC1")[2, 2]), pairs = nrow(pairs)), smd(w, "att"))
}
ref <- list(ate = weighting("ate"), att = weighting("att"), match = matching(), caliper = matching(0.1))
writeLines(toJSON(ref, auto_unbox = TRUE, digits = NA, pretty = TRUE), "propensity_reference.json")
cat("wrote propensity_reference.json\n")
