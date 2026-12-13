# Bivariate Correlation

Bivariate correlations measure how strongly pairs of numeric variables move together, with a test and a confidence interval for each pair.

## When to use it
- To describe linear relationships between numeric variables (Pearson), or monotonic relationships with ranks (Spearman or Kendall's tau-b), which suit ordinal data and outliers.
- To remove the influence of other variables, use **Partial**. To relate two sets of variables, use **Canonical**. To check one correlation without distributional assumptions, use the permutation **Correlation** test.

## How to run it
Choose **Analyze › Correlate › Bivariate**. Move at least two numeric variables into **Variables**. Every pair is correlated.

## Options
- **Coefficients**: **Pearson** (default), **Spearman**, **Kendall's tau-b**; at least one.
- **Missing values**: **Exclude cases listwise (default)**, so every coefficient uses the same cases, or **Exclude cases pairwise**, so each pair uses every case it can (N is shown for each).
- **Hypothesis**: **Two-sided (default)**, **One-sided: a positive correlation**, or **One-sided: a negative correlation**.
- **Adjust p values for the number of pairs**: **No (default)**, **Bonferroni** or **Holm**.
- **Bayes factor**: BF₁₀ for each pair (Pearson's r), off by default. With a one-sided hypothesis it is BF₊₀ (a correlation above zero) or BF₋₀ (below), the prior cut to that side.
- **Scatterplots**: off by default. A scatterplot of each pair with its least-squares line, up to 15 pairs, so a curve or an outlier behind a coefficient shows.
- **Equivalence test: lower and upper bound (r)**: optional, Pearson only. The smallest correlations that would matter, such as −0.3 and 0.3, set before looking at the data.
- **Confidence interval (%)**: default 95.

## What you get
- **Correlation matrix**: each coefficient, from −1 to +1. The sign gives the direction; values near zero mean little relationship.
- **Pairs**: each pair's coefficient, N, p and a confidence interval from Fisher's z: the usual one for Pearson's r, and for Spearman's ρ and Kendall's τ with Bonett and Wright's (2000) standard errors.
- **Bayes factors** when asked.
- **Equivalence tests** when both bounds are given: for each Pearson pair, two one-sided z tests on Fisher's z scale against the lower and upper bound, and the interval at 1 − 2α. The pair is equivalent to no correlation (smaller than either bound) when both tests reject, that is when the interval lies inside the bounds.

A constant variable gives an undefined correlation with the reason, never a number. A correlation shows association, not cause, and Pearson's r can miss curved relationships, so a **Scatterplot** is worth a look.

## Checked against
R's `cor.test()` (Pearson, Spearman and Kendall) and BayesFactor's `correlationBF()` with its default prior, and with `nullInterval` for one-sided Bayes factors. The equivalence tests are Fisher's z tests written out in R.
