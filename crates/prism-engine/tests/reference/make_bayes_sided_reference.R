# Reference values for one-sided Bayes factors (prism-engine/tests/more_reference.rs, one_sided_bayes_factors).
# Run from this folder: Rscript make_bayes_sided_reference.R
# Needs the BayesFactor package. preview.csv is described in make_preview_data.R; user-missing codes are set to NA
# here as make_more_reference.R does. Each value is the first Bayes factor BayesFactor prints for a nullInterval: the
# alternative on that side of zero against no effect.
suppressMessages(library(BayesFactor))
d <- read.csv("preview.csv")
d$cond[d$cond %in% 9] <- NA
d$pre[d$pre %in% -99] <- NA
d$post[d$post %in% -99] <- NA
v <- c()
put <- function(name, x) v[[name]] <<- unname(x)
bf1 <- function(x) extractBF(x)$bf[1]
sides <- list(greater = c(0, Inf), less = c(-Inf, 0))
csides <- list(greater = c(0, 1), less = c(-1, 0))
# BayesFactor's one-sided correlation Bayes factor integrates Jeffreys's approximate likelihood with integrate's default
# tolerance (about 1e-4). The same integral done to full precision is kept beside it as "<name>.tight".
cor_tight <- function(y, x, side, rscale = 1/3) {
  n <- length(x); r <- cor(x, y); k <- rscale
  f <- function(rho) exp((n - 1) / 2 * log1p(-rho^2) - (n - 1.5) * log1p(-rho * r) + dbeta(rho / 2 + 0.5, 1 / k, 1 / k, log = TRUE) - log(2))
  2 * integrate(f, side[1], side[2], rel.tol = 1e-13, subdivisions = 10000L)$value
}

sc <- na.omit(d$score)
pp <- d[complete.cases(d[, c("pre", "post")]), ]
ig <- d[complete.cases(d[, c("score", "sex")]), ]
sh <- d[complete.cases(d[, c("score", "hours")]), ]
for (s in names(sides)) {
  # Against 60, the test value the other references use; then against a value just below the mean.
  put(paste0("one.60.", s), bf1(ttestBF(sc, mu = 60, nullInterval = sides[[s]])))
  put(paste0("one.mean.", s), bf1(ttestBF(sc, mu = mean(sc) - 1, nullInterval = sides[[s]])))
  put(paste0("one.wide.", s), bf1(ttestBF(sc, mu = 60, nullInterval = sides[[s]], rscale = 1)))
  put(paste0("paired.", s), bf1(ttestBF(pp$pre, pp$post, paired = TRUE, nullInterval = sides[[s]])))
  put(paste0("ind.", s), bf1(ttestBF(ig$score[ig$sex == 1], ig$score[ig$sex == 2], nullInterval = sides[[s]])))
  put(paste0("cor.", s), bf1(correlationBF(sh$score, sh$hours, nullInterval = csides[[s]])))
  put(paste0("cor.wide.", s), bf1(correlationBF(sh$score, sh$hours, nullInterval = csides[[s]], rscale = 1)))
  put(paste0("cor.", s, ".tight"), cor_tight(sh$score, sh$hours, csides[[s]]))
  put(paste0("cor.wide.", s, ".tight"), cor_tight(sh$score, sh$hours, csides[[s]], 1))
}
# A large sample with a small correlation, where the likelihood is narrow. Built from a formula, so the test builds
# the same data: x = sin(i), y = 0.05 x + cos(1.7 i), i = 1..5000.
i <- 1:5000; lg <- data.frame(x = sin(i)); lg$y <- 0.05 * lg$x + cos(1.7 * i)
for (s in names(csides)) {
  put(paste0("cor.large.", s), bf1(correlationBF(lg$y, lg$x, nullInterval = csides[[s]])))
  put(paste0("cor.large.", s, ".tight"), cor_tight(lg$y, lg$x, csides[[s]]))
}
for (s in names(sides)) put(paste0("one.large.", s), bf1(ttestBF(lg$y, mu = 0, nullInterval = sides[[s]])))

lines <- sprintf('  "%s": %s', names(v), sprintf("%.17g", unlist(v)))
writeLines(c("{", paste0('  "_made_with": "', R.version.string, ', BayesFactor ', packageVersion("BayesFactor"), '",'), paste(lines, collapse = ",\n"), "}"), "bayes_sided_reference.json")
