# Repeated-Measures ANOVA

Compares two or more measures of the same cases, such as scores at three time points, and optionally crosses them with a between-subjects factor (a mixed ANOVA).

## When to use it
- Every case has a value on each measure, and the measures are levels of one within-subjects factor (time, condition, task).
- Add a between-subjects factor to ask whether change over time differs between groups.
- For only two measures, the **Paired-Samples T Test** gives the same answer more simply. For ranked or skewed data, use **Friedman**. If many cases are missing a measure, a linear mixed model handles incomplete cases better.

## How to run it
Choose **Analyze › Compare Means › Repeated-Measures ANOVA**. Put the measures in **Measures** in order; they become the levels of the within-subjects factor. Optionally add a **Between-subjects factor**.

## Options
- **Within-subjects factor name**: default "time"; used in the output labels.
- **Correction reported**: **Greenhouse-Geisser (default)**, **Huynh-Feldt**, or **None (sphericity assumed)**.
- **Paired comparisons of the measures**: **None (default)**, **Bonferroni** or **Holm**. With a between-subjects factor, the measures are compared within each of its groups (simple effects), and the p values are adjusted across all of those comparisons.
- **Profile plot**: off by default. Each mean is drawn with its confidence interval as an error bar.
- **Confidence interval (%)**: default 95. Sets the intervals of the means and of the paired comparisons.

## What you get
- **Descriptive statistics** for each measure (and group): N, mean, SD, the standard error and the confidence interval of the mean.
- **Mauchly's test of sphericity** with the Greenhouse-Geisser and Huynh-Feldt epsilons. Sphericity means the differences between every pair of measures have similar spread; when epsilon is well below 1, the corrected test is the safer one.
- With a between-subjects factor, **Levene's test** of each measure's spread across the groups (from the group medians, as R's car::leveneTest), and **Box's M** of equal covariance matrices of the measures, judged at .001 because it is very sensitive. The between-subjects test assumes equal spread, and the interaction assumes equal covariance matrices.
- With a between-subjects factor, **simple effects** of it at each measure: a one-way ANOVA of each measure alone (its own error term), with η² and Holm-adjusted p values across the measures, for following up an interaction. The paired comparisons within each group give the other direction.
- **Tests of effects**: F, the (corrected) degrees of freedom, p, partial eta squared and generalized eta squared for the within factor, the between factor and their interaction.
- **Means across** the within factor, paired comparisons (with each difference's confidence interval, not adjusted for the number of comparisons) and a profile plot when asked.

Cases are used only when every measure (and the between factor) is valid.

## Checked against
R's `car::Anova()` on the multivariate linear model, and afex's `aov_ez()`.
