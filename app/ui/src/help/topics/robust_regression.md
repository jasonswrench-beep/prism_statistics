# Robust Regression (Huber M)

Fits the same linear model as **Linear Regression**, but weights down cases whose residuals are large, so a few outlying or influential cases can't pull the line far.

## When to use it
- A linear regression whose **Influential cases** check needs review, or whose residuals have long tails.
- To see whether the coefficients hold up when no single case can dominate, without deleting any case.
- If the data have no outliers, ordinary **Linear Regression** is simpler to report and a little more precise.

## How to run it
Choose **Analyze › Regression › Robust (Huber M)…**, or open **Sensitivity…** on a linear regression whose influential-cases check needs review. Put the outcome in **Dependent**, numeric predictors in **Numeric predictors** and categorical ones in **Categorical predictors** (dummy-coded against the reference you choose).

## Options
- **Confidence interval (%)**: default 95.

## What you get
- **Coefficients**: each B with Huber's standard error, t, p and the confidence interval (n − p degrees of freedom).
- The residual scale, and how many cases had residuals beyond 1.345 scale units and were weighted down.
- **Cases weighted down most**: up to ten cases with their residual and final weight (1 counts fully; 0.5 counts half).

Huber M-estimation (k = 1.345) keeps about 95% of least squares' efficiency when the errors are normal, and resists outliers in the outcome. It doesn't protect against cases that are extreme on the predictors (high leverage); check those cases for errors.

## Checked against
R's `MASS::rlm()` with its defaults (Huber's ψ, MAD scale), converged further, and `summary.rlm` standard errors.
