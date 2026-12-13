# Analysis with Multiple Imputation

Runs an analysis on data with missing values by multiple imputation: each missing value is filled in many times over, the analysis is run on each completed dataset, and the results are pooled so the intervals reflect the uncertainty about the values that are missing.

## When to use it
- Some cases have missing values, and leaving those cases out (as every other analysis does) would lose too much or bias the result.
- The values are plausibly **missing at random**: whether a value is missing may depend on the other variables in the model, but not on the missing value itself.

## How to run it
Choose **Analyze › Missing Values › Analysis with Multiple Imputation**, choose the **Analysis**, then the variables it needs:
- **Means**: the variables whose means are pooled.
- **Independent-samples t test**: an outcome and a grouping variable, and the two groups to compare.
- **One-way ANOVA**: an outcome and a grouping variable whose codes are the groups.
- **Linear regression** or **Binary logistic regression**: an outcome (coded 0 and 1 for logistic) and predictors.

Add **Auxiliary variables** that predict the missing values or whether they are missing; they help the imputation and are not in the analysis.

## Options
- **Imputation method**: **predictive mean matching** (the default, as R's mice) fills each missing value with a value observed in one of the five cases whose predicted values are closest, so a 0/1 outcome stays 0/1 and a group code stays a code. **Bayesian linear regression** draws values from a regression and suits continuous variables only.
- **Imputations** (20 by default) and **iterations** of the chained equations (10).
- **Seed**: the same seed gives the same imputations, and so the same result.

## What you get
The pooled estimates with their standard errors, degrees of freedom (Barnard and Rubin's), p values, confidence intervals and the fraction of missing information (FMI) for each. The t test pools the difference in means with the pooled-variance standard error. The ANOVA pools each group's mean and tests all groups at once with the D1 statistic (Li, Raghunathan and Rubin), with Reiter's degrees of freedom. Logistic regression shows the odds ratios beside the log odds. Linear regression adds **Standardized coefficients and R²**: each predictor's β averaged over the imputations, and R² and adjusted R² pooled as mice's pool.r.squared pools them (Fisher's z of R averaged and transformed back), with the range of R² across imputations.

To keep the completed datasets themselves, use **Analyze › Missing Values › Impute Missing Values**.

## Checked against
R: the pooled results match mice::pool and mice::D1 on the same completed datasets (tests/mi_reference.rs). R's mice draws other imputations from its own generator, so an analysis run in R gives slightly different numbers.
