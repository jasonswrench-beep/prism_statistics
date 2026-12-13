# Factorial ANOVA

Tests the effects of two or three categorical factors, and their interactions, on one numeric outcome. Add covariates for an ANCOVA; with a covariate, one factor is enough (a one-way ANCOVA).

## When to use it
- A design with crossed factors, such as condition by sex, where you want main effects and whether one factor's effect depends on another.
- With covariates, to compare groups while adjusting for a numeric variable such as a pretest score.
- For a single factor, **One-Way ANOVA** is simpler. For measures of the same people over time, use **Repeated-Measures ANOVA**.

## How to run it
Choose **Analyze › Compare Means › Factorial ANOVA**. Put the outcome in **Dependent Variable**, two or three factors in **Fixed Factors** (or one, with a covariate), and optionally numeric **Covariates**. With interactions, every combination of categories must have cases.

## Options
- **Include the interactions**: on by default; turn off for a main-effects model.
- **Sums of squares**: **Type III (default)**, each effect after all the others, or **Type II**, the usual choice for a main-effects model.
- **Estimated marginal means**: on by default.
- **Post hoc comparisons of main effects**: **None (default)**, **Tukey**, **Bonferroni** or **Holm**.
- **Simple effects**: each factor within each category of the other (two factors with the interaction); off by default.
- **Profile and residual plots**: off by default. The profile plot shows each estimated marginal mean with its confidence interval as an error bar.
- **Confidence interval (%)**: default 95.

## What you get
- **Descriptive statistics** for each cell.
- **Tests of between-subjects effects**: F, df, p and partial eta squared for each factor, interaction and covariate. A significant interaction means the effect of one factor changes across the levels of another; interpret it before the main effects.
- With covariates, **Covariate slopes**: each covariate's B with its SE, t, p and interval, the pooled within-group slope.
- An **Equal spread** check (Brown-Forsythe), and with covariates a **Homogeneity of slopes** check: an F test adding covariate × factor terms for each factor in turn (not covariate × each cell, so with two or more factors it does not test slopes that differ only in some combinations of levels).
- **Estimated marginal means**: cell and factor means with covariates at their means and each cell weighted equally.
- Pairwise comparisons, simple effects and plots when asked.

## Checked against
R's `lm()` with sum-to-zero contrasts, `car::Anova()` and emmeans.
