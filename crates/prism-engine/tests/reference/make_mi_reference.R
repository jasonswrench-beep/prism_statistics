# Pooled analyses with multiple imputation, by mice on PrismStatistics's own completed datasets (mi_<case>.csv, written
# by `PRISM_REWRITE=1 cargo test -p prism-engine --test mi_reference`). Writes mi_reference.json.
#   Rscript make_mi_reference.R
suppressPackageStartupMessages({ library(mice); library(jsonlite) })

read_imp <- function(case) {
  long <- read.csv(paste0("mi_", case, ".csv"), na.strings = "")
  as.mids(long, .imp = "imp", .id = "id")
}

# One row of mice::pool's output as PrismStatistics names its fields.
terms <- function(fit, keys) {
  p <- pool(fit)
  s <- summary(p, conf.int = TRUE, conf.level = 0.95)
  pd <- p$pooled
  out <- list()
  for (i in seq_along(keys)) {
    out[[keys[i]]] <- list(b = pd$estimate[i], se = sqrt(pd$t[i]), df = pd$df[i], p = s$p.value[i],
                           lower = s[["2.5 %"]][i], upper = s[["97.5 %"]][i], fmi = pd$fmi[i], riv = pd$riv[i])
  }
  out
}

ref <- list()

imp <- read_imp("means")
ref$means <- list(terms = c(terms(with(imp, lm(age ~ 1)), "mean.1"), terms(with(imp, lm(lwt ~ 1)), "mean.2")))

imp <- read_imp("ttest")
fit <- with(imp, lm(bwt ~ I(smoke == 1), subset = smoke %in% c(0, 1)))
ref$ttest <- list(terms = terms(fit, c("intercept", "diff"))["diff"])

imp <- read_imp("anova")
means <- with(imp, lm(lwt ~ 0 + factor(race_code)))
fit1 <- with(imp, lm(lwt ~ factor(race_code)))
fit0 <- with(imp, lm(lwt ~ 1))
d <- D1(fit1, fit0)
tt <- d$result
ref$anova <- list(terms = terms(means, c("group.1", "group.2", "group.3")),
                  d1 = list(f = tt[1, "F.value"], df1 = tt[1, "df1"], df2 = tt[1, "df2"], p = tt[1, "P(>F)"], riv = tt[1, "RIV"]))

imp <- read_imp("regression")
ref$regression <- list(terms = terms(with(imp, lm(bwt ~ age + lwt + smoke)), c("b0", "term.1", "term.2", "term.3")))

imp <- read_imp("logistic")
ref$logistic <- list(terms = terms(with(imp, glm(low ~ age + lwt + smoke, family = binomial, control = glm.control(epsilon = 1e-14, maxit = 100))), c("b0", "term.1", "term.2", "term.3")))

writeLines(toJSON(ref, auto_unbox = TRUE, digits = NA, pretty = TRUE), "mi_reference.json")
cat("wrote mi_reference.json\n")
