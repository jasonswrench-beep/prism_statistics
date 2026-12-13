# Linear Mixed Model

Fits a regression for data with groups, such as repeated measures on the same people or students within schools, by adding random effects that let each group have its own intercept and, optionally, its own slopes.

## When to use it
- Observations within a group are more alike than observations from different groups, so ordinary regression would understate the standard errors.
- You want to know how much of the variation lies between groups, or whether a predictor's effect varies by group.
- For population-averaged effects with robust standard errors, or for binary and count outcomes, use **Generalized Estimating Equations**.

## How to run it
Choose **Analyze › Mixed Models › Linear Mixed Model**. Move the continuous outcome into **Dependent**, numeric predictors into **Numeric fixed effects**, and categorical ones into **Categorical fixed effects** (dummy-coded; choose each one's reference). Move the variable that defines the groups (such as participant or school) into **Grouping variable**. To let a numeric predictor's slope vary by group, also move it into **Random slopes**.

## Options
- **Restricted maximum likelihood (REML)**: on by default. Turn it off for maximum likelihood when you want to compare models that differ in their fixed effects.
- **Reference for** each categorical fixed effect: the first category by default.
- **Confidence interval (%)**: 95.

## What you get
- **Fixed effects**: each coefficient with its standard error, t test using Satterthwaite's degrees of freedom, p value and confidence interval. They are read like ordinary regression coefficients.
- **Random effects**: the variance and SD of each random intercept and slope and of the residual, with the correlation between intercept and slope noted.
- **Model**: the number of observations and groups, the REML criterion (or −2 log-likelihood under ML) and AIC.
- **Likelihood-ratio tests (maximum likelihood)**: the model refitted without each predictor in turn (a categorical one loses all its dummies together) and, with two or more predictors, with the intercept alone, all by maximum likelihood on the same cases with the same random effects, whatever the REML setting; χ² is twice the drop in log-likelihood. This is R's `drop1(lmer(..., REML = FALSE), test = "Chisq")`. Leave the fixed-effect lists empty for the null model and its intraclass correlation.
- **Checks**: whether every variance is above zero (a **singular fit** when one is exactly zero; the model may be more complex than the data support), the **number of groups** (fewer than 10 estimate the variance between groups imprecisely), and a reminder to plot the **residuals**.

## Checked against
R's lme4 (lmer), with lmerTest for the degrees of freedom, and `drop1` for the likelihood-ratio tests. The Satterthwaite degrees of freedom use numerical derivatives taken as lmerTest takes them (Richardson extrapolation from numDeriv's step sizes), so they agree with lmerTest to about the fourth decimal; for a balanced growth model both give 38.00.
