# Generalized Linear Model

Regression for an outcome whose spread follows its mean: you choose the outcome's distribution (the family) and how the predictors relate to its mean (the link).

## When to use it
- **Gamma**: a positive, right-skewed outcome whose spread grows with its mean, such as costs, incomes or times to finish. With a log link, coefficients are ratios of means.
- **Inverse Gaussian**: positive outcomes more skewed still.
- **Binomial** with a **probit** or **complementary log-log** link: a 0/1 outcome when the logit of Binary Logistic isn't the model you want.
- **Poisson** with another link, or with an offset.
- **Gaussian** with a log link: a normal outcome whose mean grows multiplicatively.

For counts with a log link, **Poisson and Negative Binomial** gives rate ratios and an overdispersion check; for a 0/1 outcome with a logit link, **Binary Logistic** gives odds ratios, classification and more checks.

## How to run it
Choose **Analyze › Regression › Generalized Linear Model**, put the outcome in **Dependent**, the predictors in **Numeric predictors** and **Categorical predictors** (dummy-coded against a reference), choose the **Family** and the **Link** (the family's usual link unless you choose another), and run it. An **Offset** enters the linear predictor as it is, with a coefficient of 1: for a log link, use the log of an exposure.

## What you get
- **Coefficients** on the link's scale, with standard errors, tests and Wald intervals; with a log or logit link, exp(b) as a ratio of means or odds.
- **Model fit**: the null and residual deviance, the test of the model against the intercept-only model, the Pearson chi-square, the dispersion and AIC.

For binomial and Poisson models the dispersion is 1 and tests are z tests, and an overdispersion check warns when the Pearson chi-square is well above its degrees of freedom. For the other families the dispersion is estimated from the Pearson chi-square, tests are t tests on the residual degrees of freedom, and the model test is an F test, as R's summary.glm and anova report them.

**Checks**: for binomial and Poisson models, overdispersion (the Pearson chi-square over its degrees of freedom; above 1.5 needs review); for the other families, the estimated dispersion; and for all, a reminder to plot the deviance residuals against the fitted values.

## Checked against
R's glm, for gamma (inverse and log links), inverse Gaussian, binomial (probit and complementary log-log), Poisson (square-root link and an offset) and Gaussian (identity and log links) models.
