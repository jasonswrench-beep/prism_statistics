# Competing risks by R's survival package: cumulative incidence (survfit with a multi-state status) and Fine-Gray
# regression (finegray, then coxph with the robust variance clustered by case). Writes competing_data.csv and
# competing_reference.json.
#   Rscript make_competing_reference.R
suppressPackageStartupMessages({ library(survival); library(jsonlite) })
set.seed(20261130)
n <- 150
x1 <- round(rnorm(n), 2)
grp <- sample(1:2, n, replace = TRUE)
t1 <- rexp(n, 0.10 * exp(0.5 * x1 + 0.4 * (grp == 2)))
t2 <- rexp(n, 0.07 * exp(-0.3 * x1))
cens <- runif(n, 2, 15)
time <- pmin(t1, t2, cens)
status <- ifelse(time == t1, 1, ifelse(time == t2, 2, 0))
d <- data.frame(id = seq_len(n), time = ceiling(time * 2) / 2, status = status, x1 = x1, grp = grp)
write.csv(d, "competing_data.csv", row.names = FALSE)
d$ev <- factor(d$status, 0:2, c("censor", "event", "other"))
sf <- survfit(Surv(time, ev) ~ grp, data = d)
s <- summary(sf, times = c(2, 4, 6, 8, 10), extend = TRUE)
cif <- lapply(1:2, function(g) { k <- s$strata == paste0("grp=", g); list(time = s$time[k], event = unname(s$pstate[k, 2]), other = unname(s$pstate[k, 3])) })
fg <- finegray(Surv(time, ev) ~ ., data = d, etype = "event", id = id)
f <- coxph(Surv(fgstart, fgstop, fgstatus) ~ x1 + factor(grp), weights = fgwt, cluster = id, data = fg)
ref <- list(cif = cif, b = unname(coef(f)), se = unname(sqrt(diag(vcov(f)))), se_naive = unname(sqrt(diag(f$naive.var))), loglik = f$loglik[2])
writeLines(toJSON(ref, auto_unbox = TRUE, digits = NA, pretty = TRUE), "competing_reference.json")
cat("wrote competing_reference.json\n")
