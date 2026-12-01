# Propensity Scores

Compares a treated group with an untreated one that is alike on measured covariates, by weighting or matching on each case's estimated probability of treatment (its propensity score), when treatment wasn't randomized.

## When to use it
- Observational data: the treated and untreated groups differ in ways (age, severity, site) that also affect the outcome, so a plain comparison mixes the treatment's effect with theirs.
- To check how far apart the groups are on the covariates, and how much weighting or matching brings them together, before estimating an effect.

## How to run it
Choose **Analyze › Causal Effects › Propensity Scores**. Put the two-category **Treatment** in its box (choose which category is treated), the covariates in **Numeric covariates** and **Categorical covariates**, and, for the effect, the **Outcome**. Then choose the **Method**:
- **Inverse probability weighting**, for the effect in **Everyone (ATE)** (treated cases weighted 1/e, untreated 1/(1 − e)) or in **The treated (ATT)** (treated 1, untreated e/(1 − e)).
- **1:1 nearest-neighbor matching**, for the effect in the treated: each treated case, from the highest score down, takes the nearest untreated case not yet taken. A **Caliper** (in SDs of the score, such as 0.2) leaves treated cases unmatched rather than accept a poor match.

## What you get
- **Covariate balance**: each covariate's means and standardized mean difference (SMD) before and after. An SMD within ±0.1 is the usual mark of good balance; a check flags any above.
- **Samples and overlap**: the group sizes, the effective sample sizes and largest weight (weighting) or the matched pairs (matching), and each group's range of scores. Scores near 0 or 1 mean large weights and little overlap.
- A dot plot of the scores in each group.
- **The effect** (with an outcome): the difference in weighted means, or in the matched pairs' means, with a robust standard error (clustered by pair for matching) and an interval.

## What to keep in mind
The estimate is only as good as the covariates: it assumes every variable that affects both treatment and outcome was measured and included. Good balance on measured covariates can't show that. The standard errors don't account for the score having been estimated.

## Checked against
Base R (glm for the score, weighted lm, and greedy matching written out step by step) with the sandwich package's vcovHC and vcovCL, for weighting (ATE and ATT) and matching with and without a caliper. The R export writes MatchIt and WeightIt code, whose defaults these follow.
