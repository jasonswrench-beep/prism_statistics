# Generalized Linear Mixed Model

A mixed logistic regression (a 0/1 outcome) or a mixed Poisson regression (a count) for cases grouped in schools, clinics, participants or other units, with a random intercept for each group.

## When to use it
- Students in schools, patients in clinics or repeated yes/no answers from the same people: the cases in a group are more alike than cases in different groups, and a model that ignores it gives standard errors that are too small.
- For a continuous outcome, use **Linear Mixed Model**. For population-averaged effects instead of effects within a group, use **Generalized Estimating Equations**.

## How to run it
Choose **Analyze › Mixed Models › Generalized Linear Mixed Model**, put the outcome in **Dependent**, the predictors in **Numeric fixed effects** and **Categorical fixed effects**, and the group in **Grouping variable**. Choose **Logistic** or **Poisson**; for counts over different exposures, put the log of the exposure in **Offset**. Leave both fixed-effect lists empty for the **null model**: the intercept and the random intercept alone, whose intraclass correlation (logistic) says how much of the variation lies between groups before any predictor.

**Quadrature points per group**: 1 is the Laplace approximation, R's glmer default. With small groups and a 0/1 outcome it can understate the variance between groups; adaptive quadrature with more points (10 is plenty) is more accurate there.

## What you get
- **Fixed effects** with standard errors, z tests and intervals, and odds ratios (logistic) or rate ratios (Poisson). They are effects *within* a group: for two cases in the same group.
- **Random effects**: the variance and SD of the groups' intercepts on the log-odds or log scale and, for logistic models, the intraclass correlation on the latent scale.
- **Model fit**: the log-likelihood, AIC, BIC and the test of the random intercept against none (its p value halved, since a variance can't be negative).
- **Likelihood-ratio tests**: the model refitted without each predictor in turn (a categorical one loses all its dummies together) and, with two or more predictors, as the intercept-only null model, each on the same cases; χ² is twice the drop in log-likelihood. This is the model comparison R gives with `drop1(fit, test = "Chisq")` and `anova(null, fit)`.

A variance estimated at zero is a singular fit: the groups don't differ beyond what the predictors explain.

**Checks**: the singular fit, the number of groups (fewer than 10 is few), and for Poisson models **overdispersion**: the Pearson chi-square around the fitted counts (with each group's predicted intercept) over its degrees of freedom, as Bolker's check for glmer. A ratio well above 1 with a small p value means the counts vary more than a Poisson model allows and the standard errors are too small.

## What it leaves out
Random slopes, and more than one grouping variable (crossed or nested), are not offered here.

## Checked against
R's lme4::glmer, for logistic and Poisson models with the Laplace approximation and with adaptive quadrature, and with an offset; the null model and the likelihood-ratio tests against `glmer`, `drop1` and `anova`. The standard errors come from a numerical Hessian, as glmer's do, and the two can differ in the fourth significant digit (an intercept SE of 1.4764 here against glmer's 1.4762). Neither is exact: a Richardson-extrapolated Hessian of glmer's own deviance function gives 1.4780 for that intercept.
