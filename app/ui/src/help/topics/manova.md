# MANOVA

A multivariate analysis of variance: tests whether groups differ on two or more numeric outcomes considered together, across one factor or several crossed factors.

## When to use it
- Several related outcomes (for example, three subscales of one questionnaire) and one grouping factor, or two or more crossed factors (a factorial MANOVA).
- When you want one overall test before looking at each outcome, or when the groups may differ on a combination of outcomes that no single outcome shows.
- For a single outcome, use **One-Way ANOVA**. If the outcomes are unrelated, separate ANOVAs are easier to interpret.

## How to run it
Choose **Analyze › Compare Means › MANOVA**. Put two or more numeric outcomes in **Dependent variables** and the grouping variable in **Factor**. For a factorial MANOVA, add further factors to **More factors**; every combination of the factors needs cases.

## Options
- **Test reported**: **Pillai's trace (default)**, the most robust, **Wilks' lambda**, **Hotelling-Lawley trace**, or **Roy's largest root**.
- **Each outcome's ANOVA**: a one-way ANOVA for every outcome after the multivariate test (with several factors, each outcome's factorial ANOVA); on by default.
- **Pairwise comparisons on each outcome**: **None (default)**, **Tukey HSD**, **Games-Howell** (unequal variances), **Bonferroni**, **Holm** or **Scheffé**, comparing every pair of groups on each outcome. For a one-way MANOVA.

## What you get
- **Descriptive statistics** for each outcome in each group.
- **Multivariate tests**: all four statistics with their F approximations, degrees of freedom, p and partial η²; with several factors, for each main effect and interaction (type III, sum-to-zero contrasts). A small p value says the groups differ on the set of outcomes. Roy's root is an upper bound, so its p value is a lower bound and can look more significant than it is.
- **Box's test of equal covariance matrices** (a table, and a check): Box's M test of whether the groups' outcomes vary and covary alike. It is very sensitive in large samples; Pillai's trace holds up well when it is significant and group sizes are similar.
- **Univariate tests of each outcome**, to see which outcomes carry the difference.
- **Pairwise comparisons** (when chosen): each pair of groups on each outcome, with the difference, SE, adjusted p and interval. The adjustment is within each outcome, not across outcomes.

To see which combination of the outcomes separates the groups, follow up with [Discriminant Analysis](topic:discriminant).

Cases are used when every outcome and the factor are valid.

## Checked against
R's `manova()` and `summary.manova()`, with Box's M written out in R; factorial designs against `car::Manova(type = 3)` with sum-to-zero contrasts; the comparisons against `TukeyHSD()` and `pairwise.t.test()`.
