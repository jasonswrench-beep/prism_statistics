# Survey designs without replacement at the first stage (finite population correction), by R's survey package.
# Writes apistrat_fpc.csv, apiclus1_fpc.csv and survey_fpc_reference.json.
#   Rscript make_survey_fpc_reference.R
suppressPackageStartupMessages({ library(survey); library(jsonlite) })
data(api)

strat <- apistrat[, c("stype", "pw", "fpc", "api00", "enroll", "ell", "meals")]
clus <- apiclus1[, c("dnum", "pw", "fpc", "api00", "enroll", "ell", "meals")]
write.csv(strat, "apistrat_fpc.csv", row.names = FALSE)
write.csv(clus, "apiclus1_fpc.csv", row.names = FALSE)

one <- function(design) {
  m <- svymean(~api00, design)
  t <- svytotal(~enroll, design)
  g <- svyglm(api00 ~ ell + meals, design = design)
  s <- summary(g)$coefficients
  list(mean = unname(coef(m)), mean_se = unname(SE(m)), total = unname(coef(t)), total_se = unname(SE(t)),
       b = unname(coef(g)), se = unname(s[, 2]), df = degf(design))
}

# Stratified, sampled without replacement within strata: fpc is each stratum's population size.
ref <- list(
  strat = one(svydesign(id = ~1, strata = ~stype, weights = ~pw, fpc = ~fpc, data = apistrat)),
  strat_wr = one(svydesign(id = ~1, strata = ~stype, weights = ~pw, data = apistrat)),
  # One-stage cluster sample of districts, without replacement: fpc is the number of districts.
  clus = one(svydesign(id = ~dnum, weights = ~pw, fpc = ~fpc, data = apiclus1)),
  # The same as a sampling fraction.
  clus_fraction = one(svydesign(id = ~dnum, weights = ~pw, fpc = ~I(15 / fpc), data = transform(apiclus1)))
)
writeLines(toJSON(ref, auto_unbox = TRUE, digits = NA, pretty = TRUE), "survey_fpc_reference.json")
cat("wrote survey_fpc_reference.json\n")
