# Ordinal Logistic Regression

Ordinal logistic regression (the proportional-odds model) predicts an outcome with ordered categories, such as "disagree, neutral, agree", from numeric and categorical predictors.

## When to use it
- The outcome's categories have a natural order but the distances between them aren't known to be equal (ratings, stages, levels).
- For two categories, use **Binary Logistic**. For unordered categories, use **Multinomial Logistic**. If the ordered scale has many points and behaves like a number, **Linear** regression may be adequate.

## How to run it
Choose **Analyze › Regression › Ordinal Logistic**. Put the outcome in **Dependent**; its categories are taken as ordered in code order, so check the codes run from lowest to highest. Add **Numeric predictors** and **Categorical predictors** (dummy-coded against a reference category you choose by code).

## Options
- **Confidence interval (%)**: default 95.

## What you get
- **Model fit**: −2 log-likelihood, the likelihood-ratio chi-square of the model with its df and p, and McFadden's and Nagelkerke's R².
- **Coefficients**: b, SE, z, p and the **odds ratio** with its interval. A positive coefficient (odds ratio above 1) means higher categories become more likely as the predictor rises.
- **Thresholds**: the cut points between adjacent categories on the logit scale. They place the categories along the underlying scale and are rarely interpreted on their own.
- **Predicted probabilities**: each outcome category's probability for a typical case (numeric predictors at their means, categorical ones at the reference), then with each numeric predictor one SD below and above its mean and each categorical predictor at each other category. They show what the coefficients mean in probabilities.
- **Save values** (on the result): adds each category's predicted probability for every case used (PRP1_1, PRP2_1, …) and the most likely category (PCAT_1) as new variables.

The model assumes one set of coefficients works for every cut point (proportional odds). The **Test of parallel lines (Brant)** checks it: a binary logistic regression at each cut, and a Wald test of whether each predictor's coefficient is the same at every cut, for all predictors together and for each alone (Brant, 1990, as R's brant package). A small p value means that predictor matters more at some cuts than others; compare with a multinomial model, or report the binary models at each cut.

## Checked against
R's `MASS::polr()`, whose parametrization (logit P(Y ≤ j) = θⱼ − xβ) the app uses; the predicted probabilities against `predict(fit, newdata, type = "probs")`.
