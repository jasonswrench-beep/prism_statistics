# Item Response Theory

Fits an item response model to test or questionnaire items: it places each person on a latent trait and describes each item by how well it discriminates and where on the trait it is hardest or easiest to endorse.

## When to use it
- Analyzing a test or scale item by item: which items are informative, and at what trait levels.
- Items scored right or wrong (two categories) or on ordered rating scales.
- For a quick reliability summary, use **Reliability Analysis**; to group people rather than place them on a continuum, use **Latent Class Analysis**.

## How to run it
Choose **Analyze › Scale › Item Response Theory**. Move at least two items into **Items**. Each item needs two or more ordered categories; cases with every item answered are used.

## Options
- **Model**: 2PL / graded response (default; a discrimination for each item), Rasch (two-category items; equal discriminations), or 3PL (right-or-wrong items; adds a lower asymptote g for each item, the chance that someone at the bottom of the trait answers correctly, as on a multiple-choice test). The 3PL needs plenty of cases, and items hard enough that the lower asymptote shows; with easy items g is poorly determined and its standard error is large.
- **Confidence interval (%)**: 95.

## What you get
- Model summary: the model fitted (two-parameter logistic, three-parameter logistic, graded response or Rasch), the log-likelihood, the number of free parameters, AIC and BIC, and whether the estimates converged.
- An item table: each item's discrimination a with its standard error, and its difficulty b (two categories) or thresholds b₁, b₂, … (ordered categories), with standard errors. Higher a means the item separates people more sharply; b is the trait level where a person has a 50% chance of answering correctly, or of reaching the next category. In the Rasch model every discrimination is fixed at 1 and the variance of the trait is estimated. In the 3PL a column gives each item's guessing parameter g with its standard error.
- Item characteristic curves (or expected item scores for ordered items) across the trait. With more than eight items, each curve is named on the chart beside a dot where it crosses the middle of the scale (P = .5 for right-or-wrong items, the item's location) instead of in a legend.
- The test information curve: where on the trait the test measures most precisely; and the **item information** curves, each item's share of it, which show where each item is useful.
- **Trait scores**: each person's expected a posteriori (EAP) trait estimate and its standard error are computed; the table gives their mean and SD, the root mean square standard error, and the marginal reliability, var(θ̂) / (var(θ̂) + mean SE²). **Save values** on the result adds each case's score (THETA_1) and standard error (THSE_1) to the data.
- **Limited-information model fit**: M2 (M2* for ordered items), its df and p value, RMSEA with its 90% interval, SRMSR (the average difference between the observed and the model's correlations), and TLI and CFI against a model in which the items are independent. M2 uses the items' means and cross-products: *J* items give *J* + *J*(*J* − 1)/2 of them. When the model has as many free parameters or more (each item in the graded model has a discrimination and one threshold per category boundary), no degrees of freedom are left and fit is **Not assessed**; the check counts both. Four items with four categories each give 10 moments for 16 parameters. Add items, or use the item fit table.
- **Item fit**: S-X² for each item, with its df, RMSEA and p value. It compares the answers to the item at each summed score with what the model expects, pooling sparse cells as mirt does. The p values are not adjusted for testing every item, so expect about one in twenty to fall below .05 by chance.

## Checked against
R's mirt: the estimates (including the 3PL), its M2() and itemfit() for the fit statistics, fscores(method = "EAP") and empirical_rxx() for the trait scores, and testinfo() and iteminfo() for the information. For the 3PL, M2 is checked against the statistic written out in R from its definition; mirt's M2() reports a different value for the 3PL that no form of the definition reproduces, so the two may differ.

mirt's EM algorithm stops by default when the estimates change by less than 1e-4 (TOL), which can leave the last digits short of the maximum: on the book's confidence items, mirt reports a discrimination of 2.7089 for conf2 at its default and 2.7111 with TOL = 1e-8, where its log-likelihood is higher and agrees with PrismStatistics. The R script PrismStatistics writes sets TOL = 1e-8.
