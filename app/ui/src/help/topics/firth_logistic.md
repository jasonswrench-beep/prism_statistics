# Firth Logistic Regression

Binary logistic regression by Firth's penalized likelihood: it gives finite estimates when the predictors separate the two outcomes, and less biased ones in small samples or with rare events.

## When to use it
- **Binary Logistic** stops with "the predictors separate the two outcomes": every case in some category, or above some value, has the same outcome, so ordinary estimates run off to infinity.
- The sample is small, or the event is rare (say, fewer than 10 events per predictor), where ordinary estimates are biased away from zero.

## How to run it
Choose **Analyze › Regression › Firth Logistic (penalized)**, put the two-category outcome in **Dependent** (and choose which category is modeled, as in Binary Logistic), and the predictors in **Numeric predictors** and **Categorical predictors**.

## What you get
- **Coefficients** with standard errors, odds ratios, and for each a **penalized likelihood-ratio test** (chi-square, 1 df) and a **profile penalized likelihood interval**. These are more trustworthy than Wald tests here, where the likelihood is far from symmetric.
- **Test of the model**: the penalized likelihood of the model against the intercept-only model. As in logistf, the intercept-only model keeps the full model's penalty (the information matrix of all the predictors), so this chi-square is not the difference of two separately fitted Firth models.

## Notes
The penalty is half the log of the determinant of the Fisher information (Jeffreys' prior). It pulls estimates toward zero a little, more in small samples. The method and its tests are those of R's logistf with its defaults.

## Checked against
A direct maximization of the penalized likelihood in R (the general-purpose optimizer, constrained refits for the tests, and root-finding for the intervals), on ordinary data and on completely separated data.
