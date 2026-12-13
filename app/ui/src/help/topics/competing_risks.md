# Competing Risks

The chance of an event over time when another event can happen first and prevent it: relapse when patients can also die of other causes, graduating when students can also transfer out.

## When to use it
- When some cases leave the study through an event that rules out the one you study. Kaplan-Meier treats them as censored, as if they could still have the event later, and so overstates its probability.
- To compare that probability between groups, or to see how predictors relate to it.

## How to run it
Choose **Analyze › Survival › Competing Risks**. Put the follow-up time in **Time** and the status in **Status**. Give the **Status codes of the event studied** and the **Status codes of the competing events**; every other code counts as censored (still event-free when last seen). Put a variable in **Groups** for a curve for each category; it may also be a predictor. Add predictors for a Fine-Gray regression.

## What you get
- **Cumulative incidence**: the probability of having had the event, and a competing event, by each time, from the Aalen-Johansen estimator, with a chart of the event's curve for each group. The table gives each quarter of the follow-up, or the times typed in **Times for the incidence table**. The event's incidence has a confidence interval on the log scale with the infinitesimal-jackknife standard error, as R's survival package gives for a multi-state curve.
- **Gray's test** (with groups): whether the cumulative incidence is the same in every group, for the event and for the competing events, as Gray (1988) gives it. R's cmprsk package has the same test but estimates its variance at tied times in its own way, which the paper doesn't describe, so its chi-square can differ somewhat (by up to about a tenth on the test data); with no tied times and no competing events both are the log-rank test.
- **Fine-Gray regression** (with predictors): subdistribution hazard ratios with robust standard errors. A ratio above 1 means the event's cumulative incidence rises faster with the predictor. It describes the incidence when the competing events are present, not the event's own hazard; for that, run **Cox Regression** with the competing events counted as censored (the cause-specific hazard).

**Checks**: the number of events (with predictors, events per predictor; fewer than about 10 is few) and a reminder that censoring is assumed unrelated to the outcome.

## What it leaves out
Intervals for the competing event's incidence.

## Checked against
R's survival package: survfit with a multi-state status for the cumulative incidence and its standard errors and intervals, and finegray, then coxph with the robust variance clustered by case, for the regression. Gray's test against Gray (1988) written independently in R, against the log-rank test (survdiff) where the two must agree, and beside cmprsk's cuminc.

Gray, R. J. (1988). A class of K-sample tests for comparing the cumulative incidence of a competing risk. *The Annals of Statistics, 16*(3), 1141–1154. https://doi.org/10.1214/aos/1176350951
