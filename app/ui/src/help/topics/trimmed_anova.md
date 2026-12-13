# Robust ANOVA (Trimmed Means)

Compares three or more independent groups on their trimmed means, with a test that assumes neither equal variances nor normality.

## When to use it
- One categorical factor and a numeric outcome with outliers, skew or unequal spread across groups.
- If the data look reasonably normal with similar spread, **One-Way ANOVA** is simpler. For a rank-based alternative, use **Kruskal-Wallis**.
- For only two groups, use **Yuen's Test (Trimmed Means)**.

## How to run it
Choose **Analyze › Compare Means › Robust ANOVA (Trimmed Means)**. Put numeric outcomes in **Dependent List** (one result each) and the grouping variable in **Factor**.

## Options
- **Proportion trimmed from each end**: default 0.2 (20% from each tail), the usual choice.
- **Pairwise comparisons**: off by default. With three or more groups, Yuen's test for each pair, as WRS2's lincon.

## What you get
- **Trimmed means**: N, the trimmed mean and the winsorized SD for each group.
- **Robust ANOVA**: the F statistic for trimmed means, with its two degrees of freedom (df1, df2) and p. A small p value says at least one group's typical score differs from the others. Beside it, the explanatory effect size ξ (Wilcox and Tian): about .10 is small, .30 medium and .50 large. With unequal groups it is an average over 100 random equal-size subsamples, seeded so the same data give the same value.

- **Pairwise comparisons of trimmed means** (with the option): each pair's difference, SE, t, df and p, the p value adjusted by Hochberg's method across the pairs, and intervals that hold at 95% for all the pairs together (from the studentized maximum modulus, which WRS2 takes from a table, so its limits can differ in the third digit).

This is Wilcox's heteroscedastic one-way ANOVA for trimmed means.

## Checked against
R's `WRS2::t1way()`; ξ against WRS2's formula for equal groups (with unequal groups WRS2's own random subsamples differ, so ξ can differ slightly).
