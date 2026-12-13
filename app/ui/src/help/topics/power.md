# Power Analysis

Works out the sample size a planned study needs, the power a planned sample size gives, or the smallest effect a sample size can detect, for common tests. It needs no data.

## When to use it
- Before collecting data, to plan a study that can detect the effect you care about.
- After a study, to say what it could detect: choose **The smallest effect a sample size detects (sensitivity)** with the N you had.
- Don't use it to compute "observed power" from the effect a finished study found; that number adds nothing beyond the p value. If you say the effect came from **This study's own results**, Checks flags it.

## How to run it
Choose **Analyze › Power Analysis**. Pick the **Test**: **Independent-samples t test (two groups)** (default), **Paired-samples t test**, **One-sample t test**, **One-way ANOVA**, **Pearson correlation**, **Two proportions** or **One proportion**. Under **Find**, choose **The sample size needed** (default), **The power of a sample size**, or **The smallest effect a sample size detects (sensitivity)**: the effect (d, f, r or h) that N reaches the power wanted with.

## Options
- **The effect size comes from**: **Not said** (default), **Earlier studies or a meta-analysis**, **The smallest effect that would matter**, or **This study's own results**. The last one is observed power: finding power from it gets a review flag in Checks, and finding N from it gets a note that one study's effect is usually too large.
- **Give the effect as**: in raw units (**A mean difference and SD**, **Group means and the SD within groups**, or **Proportions**) or as a standardized size (**Cohen's d**, **f** or **h**). Raw units are the default.
- The effect fields for the chosen test, such as **Difference between the group means** (default 5) and **SD within each group** (default 10), **Expected group means** (default 10, 12, 14), **Proportion in group 1** and **Proportion in group 2** (0.6 and 0.4), **Expected correlation (r)** (0.3), or a standardized size (0.5) with **Number of groups** (3) for ANOVA.
- **Alpha**: default 0.05, two-sided unless **One-sided test** is ticked.
- **One-sided test**: puts all of alpha in the direction of the effect (not for ANOVA, whose F test has one tail already). Choose it only when the direction was fixed before the study.
- **Allocation ratio** (independent t test and two proportions): the second group's size divided by the first's; 1 for equal groups. The sample size you give or are given is the first group's, and the second is that times the ratio, rounded up (as R's pwr.t2n.test and pwr.2p2n.test).
- **Power wanted**: default 0.80, and **N per group**, **Number of pairs** or **N** (default 50) when finding power or the smallest effect.

## What you get
- **Power analysis**: the sample size (per group and total) or the power, with the effect size it assumes.
- **Power at other sample sizes**: how power rises with N, to see the trade-off.
- Reminders that the answer is only as good as the assumed effect, and that you should recruit extra cases to allow for dropout.

Base the effect on earlier studies or the smallest effect that would matter, not on a label like "medium."

## Checked against
The formulas of R's `pwr` package (noncentral t and F, Fisher's z, and Cohen's h). The smallest detectable effect for the t tests matches R's `power.t.test` with the effect left out.
