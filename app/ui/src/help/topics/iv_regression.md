# Instrumental Variables (2SLS)

Regression for a predictor that is tangled up with the error (endogenous), using instruments to recover its effect: two-stage least squares.

## When to use it
- A predictor is correlated with something left out of the model (ability, motivation, local conditions), or the outcome also affects it, or it is measured with error. Ordinary regression then gives a biased effect.
- You have one or more **instruments**: variables that move the endogenous predictor but have no path to the outcome except through it (distance to a college for years of schooling, a randomized encouragement for taking up a program).

## How to run it
Choose **Analyze › Causal Effects › Instrumental Variables (2SLS)**. Put the outcome in **Dependent**, the endogenous predictors in **Endogenous predictors**, any other predictors you treat as given in **Exogenous predictors** (they serve as their own instruments), and the instruments in **Instruments**. There must be at least as many instruments as endogenous predictors.

## What you get
- **Coefficients** by two-stage least squares, with standard errors, t tests and intervals. R² is shown but can be negative and isn't a measure of fit to compare.
- **Diagnostic tests**:
  - **Weak instruments**: for each endogenous predictor, the F test of the instruments in its first-stage regression. An F below about 10 is flagged: weak instruments bias 2SLS toward ordinary regression and make its intervals too narrow.
  - **Wu-Hausman**: whether ordinary regression and 2SLS differ. A small p says the predictor really is endogenous; a large one says ordinary regression may do.
  - **Sargan**, when there are more instruments than endogenous predictors: a small p says at least one instrument is correlated with the error.

That an instrument affects the outcome only through the endogenous predictor can't be tested from the data alone: it has to be argued from how the data arose.

## Checked against
Two-stage least squares computed in R as R's ivreg computes it (the coefficients also checked with lm on the projected predictors), with the first-stage F, Wu-Hausman and Sargan tests computed with lm and anova.
