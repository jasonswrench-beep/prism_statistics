# Survey Regression

Fits a linear or logistic regression to complex survey data, using the sampling weights for the coefficients and the design (strata and clusters) for the standard errors.

## When to use it
- Your data come from a weighted, stratified or clustered sample and you want population-level regression estimates.
- For ordinary regression on a simple random sample, use **Analyze › Regression › Linear**.
- For weighted means and proportions rather than a model, use **Survey Estimates**.

## How to run it
Choose **Analyze › Complex Samples › Survey Regression**. Move the outcome into **Dependent**, numeric predictors into **Numeric predictors**, and categorical predictors into **Categorical predictors** (they are dummy-coded; choose each one's reference category). Move the weight into **Sampling weight**, and if the design has them, the stratum variable into **Strata** and the primary sampling unit into **Clusters (PSUs)** (any number of them). The stratum or cluster variable may also be a predictor: a variable can sit in Strata or Clusters and in a predictor box at once. If the first stage was sampled **without replacement** from a finite population, move a variable holding each stratum's population size (in PSUs) or the sampling fraction into **Finite population correction**; it must be the same for every case in a stratum, as R's svydesign(fpc = ) takes it.

## Options
- **Model**: Linear (default), or Logistic for an outcome coded 0 and 1 (as svyglm with the quasibinomial family; the coefficients are log odds, and e to a coefficient is its odds ratio).
- **Reference for** each categorical predictor: the category the others are compared with; the first category by default.
- **Confidence interval (%)**: 95.

## What you get
A coefficients table: each estimate (from weighted least squares, or weighted maximum likelihood for a logistic model), its design-based standard error, t test, p value and confidence interval. A note gives the weight, the number of PSUs and strata, and the design degrees of freedom (PSUs minus strata), which the tests use. A **Model fit** table gives the Wald F test of all the predictors together (as survey's regTermTest, on the design's residual degrees of freedom) and, for a linear model, the weighted R²: 1 − Σw e² / Σw (y − ȳ)², the share of the weighted variation the model accounts for.

Each coefficient is the expected change in the outcome for a one-unit change in that predictor, holding the others constant; for a dummy-coded category, it is the difference from the reference category. Standard errors come from linearization with the ultimate-cluster method, treating first-stage sampling as with replacement unless a finite population correction is given.

**Checks**: the design's degrees of freedom (fewer than 20 make the standard errors themselves imprecise) and the cost of unequal weights: Kish's design effect of weighting, n Σw² / (Σw)², with the effective sample size it implies. Clustering adds its own design effect, which this doesn't include; Survey Estimates gives the full design effect of each estimate.

## Checked against
R's survey package: svyglm (Gaussian and quasibinomial) and regTermTest, and the weighted R² computed from its residuals.
