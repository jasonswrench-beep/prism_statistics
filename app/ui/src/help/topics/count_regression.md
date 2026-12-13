# Poisson and Negative Binomial Regression

Count regression predicts an outcome that counts events (visits, errors, citations) from numeric and categorical predictors, reporting rate ratios.

## When to use it
- The outcome is a whole number of events, zero or more, often skewed with many low values.
- Choose **Negative binomial** when the counts vary more than a Poisson model allows (overdispersion), which is common in practice.
- If people were observed for different lengths of time, enter that time as an **Exposure**. For a numeric outcome that isn't a count, use **Linear**.

## How to run it
Choose **Analyze › Regression › Poisson and Negative Binomial**. Put the count in **Dependent** and add **Numeric predictors** and **Categorical predictors** (dummy-coded against a reference you choose by code). Optionally add an **Exposure** variable (time at risk), entered as a log offset so the model describes rates.

## Options
- **Model**: **Poisson (default)** or **Negative binomial**, for overdispersed counts.
- **Zeros**: **From the count model (default)**; **Zero-inflated**, when some zeros come from cases that could never have a count (a second, logistic part says which zeros are such "structural" zeros, and the count part can give zeros too); or **Hurdle**, when one process decides whether a count is above zero and another how large it is (a logistic part for zero or not, and a zero-truncated count part for the counts above zero). The same predictors enter both parts.
- **Confidence interval (%)**: default 95.

## What you get
- **Coefficients**: b, SE, z, p and the **rate ratio** with its interval. A rate ratio of 1.2 means each one-unit rise in the predictor goes with 20% more events (or a 20% higher rate with an exposure).
- **Model fit**: deviance, log-likelihood and related statistics, and for the negative binomial its dispersion parameter θ.
- With **Zero-inflated** or **Hurdle**: a **Count model** table (rate ratios), a **Zero-inflation model** or **Hurdle model** table (odds ratios of an extra zero, or of a count above zero), and **Model fit** with the log-likelihood, AIC, θ for the negative binomial, the zeros seen against the zeros the model expects, and the AIC of the same model without the zero part to compare with.
- An **Overdispersion** check for the Poisson model. If it flags a problem, rerun with the negative binomial; Poisson standard errors would be too small and the p values too optimistic.
- **Save values** (on the result): adds each case's predicted count (with a zero part, the mean of both parts) and its residual as new variables (PRE_1, RES_1).

The negative binomial's variance is μ + μ²/θ, so a smaller θ means more extra variation.

## Checked against
R's `glm(family = poisson)` and `MASS::glm.nb()`; the zero-inflated and hurdle models against `pscl::zeroinfl()` and `pscl::hurdle()` with Poisson and negative binomial counts.
