# Paired-Samples T Test

Compares two measures taken on the same cases, such as scores before and after training, by testing whether their mean difference is zero.

## When to use it
- The same people (or matched pairs) give both values, and the outcome is numeric.
- If the differences are skewed or have outliers, try the **Paired Yuen Test** or **Wilcoxon Signed-Rank**.
- For three or more measures of the same people, use **Repeated-Measures ANOVA**.

## How to run it
Choose **Analyze › Compare Means › Paired-Samples T Test**. Add one or more pairs to **Paired Variables**: pick the first measure, then the second. The difference is first minus second, so swapping the pair flips the sign.

## Options
- **Hypothesis**: **Two-sided (default)**, **One-sided: the first is higher**, or **One-sided: the first is lower**.
- **Bayes factor**: BF₁₀ with R's BayesFactor default prior; off by default. With a one-sided hypothesis it is one-sided too: BF₊₀ (an effect above zero) or BF₋₀ (below), the prior cut to that side.
- **Equivalence test: lower bound** and **upper bound**: optional. Give the smallest differences that would matter below and above zero, in the variable's units (for example −0.5 and 0.5), decided before looking at the data. Two one-sided tests (TOST) then ask whether the mean difference lies inside them: an **Equivalence test** table gives each one-sided test, and when both are significant the difference is statistically equivalent to zero. With a 95% level the tests use α = .05 and the 90% interval. A non-significant t test alone never shows that a difference is negligible; this does.
- **Confidence interval (%)**: default 95.

## What you get
- **Paired-samples statistics**: N, mean, SD and standard error of each measure.
- **Paired-samples correlation**: how closely the two measures track each other. A higher correlation is why a paired design is more sensitive than comparing separate groups.
- **Paired-samples t test**: the mean difference with its SD and confidence interval, t, df and p. If the interval excludes zero, the measures differ on average.
- **Effect size**: Cohen's d<sub>z</sub>, the mean difference over the SD of the differences, with Hedges' g<sub>z</sub> beside it. It is named d<sub>z</sub> because it is not on the same scale as a two-group d.

A case is used only when both measures of the pair are valid; the others are counted and reported.

## Checked against
R's `t.test(x, y, paired = TRUE)` and BayesFactor's `ttestBF()`, with `nullInterval` for one-sided Bayes factors. Equivalence tests are `t.test` with `mu` at each bound and a one-sided alternative, as in TOSTER.
