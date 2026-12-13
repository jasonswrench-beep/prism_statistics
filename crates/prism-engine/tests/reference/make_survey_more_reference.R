# Survey design effects, R², the overall Wald test and logistic survey regression (PS-166), by R's survey package.
# Writes apiclus1_more.csv and survey_more_reference.json.
#   Rscript make_survey_more_reference.R
suppressPackageStartupMessages({ library(survey); library(jsonlite) })
data(api)
clus <- transform(apiclus1[, c("dnum", "pw", "api00", "ell", "meals", "sch.wide")], yes = as.integer(sch.wide == "Yes"))
clus$sch.wide <- NULL
write.csv(clus, "apiclus1_more.csv", row.names = FALSE)
dcl <- svydesign(id = ~dnum, weights = ~pw, data = clus)
dst <- svydesign(id = ~1, strata = ~stype, weights = ~pw, data = apistrat)
deff_of <- function(d) { m <- svymean(~api00, d, deff = TRUE); unname(deff(m)) }
g <- svyglm(api00 ~ ell + meals, design = dcl)
w <- weights(dcl); e <- residuals(g, type = "response"); y <- clus$api00
r2 <- 1 - sum(w * e^2) / sum(w * (y - sum(w * y) / sum(w))^2)
wt <- regTermTest(g, ~ ell + meals, method = "Wald")
lg <- svyglm(yes ~ ell + meals, design = dcl, family = quasibinomial())
ls <- summary(lg)$coefficients
lt <- regTermTest(lg, ~ ell + meals, method = "Wald")
ref <- list(
  deff_clus = deff_of(dcl), deff_strat = deff_of(dst),
  r2 = r2, wald_F = unname(wt$Ftest), wald_df = unname(wt$df), wald_ddf = unname(wt$ddf), wald_p = unname(wt$p),
  logit_b = unname(coef(lg)), logit_se = unname(ls[, 2]), logit_p = unname(ls[, 4]),
  logit_wald_F = unname(lt$Ftest), logit_wald_p = unname(lt$p)
)
writeLines(toJSON(ref, auto_unbox = TRUE, digits = NA, pretty = TRUE), "survey_more_reference.json")
