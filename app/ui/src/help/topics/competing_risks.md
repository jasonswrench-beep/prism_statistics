# Competing Risks

The chance of an event over time when another event can happen first and prevent it: relapse when patients can also die of other causes, graduating when students can also transfer out.

## When to use it
- When some cases leave the study through an event that rules out the one you study. Kaplan-Meier treats them as censored, as if they could still have the event later, and so overstates its probability.
- To compare that probability between groups, or to see how predictors relate to it.

## How to run it
Choose **Analyze › Survival › Competing Risks**. Put the follow-up time in **Time** and the status in **Status**. Give the **Status codes of the event studied** and the **Status codes of the competing events**; every other code counts as censored (still event-free when last seen). Put a variable in **Groups** for a curve for each category. Add predictors for a Fine-Gray regression.

## What you get
- **Cumulative incidence**: the probability of having had the event, and a competing event, by each time, at each quarter of the follow-up, from the Aalen-Johansen estimator, with a chart of the event's curve for each group.
- **Fine-Gray regression** (with predictors): subdistribution hazard ratios with robust standard errors. A ratio above 1 means the event's cumulative incidence rises faster with the predictor. It describes the incidence when the competing events are present, not the event's own hazard; for that, run **Cox Regression** with the competing events counted as censored (the cause-specific hazard).

## What it leaves out
Gray's test of equal incidence between groups, and intervals for the cumulative incidence. A Fine-Gray model with the group as its only predictor tests the difference.

## Checked against
R's survival package: survfit with a multi-state status for the cumulative incidence, and finegray, then coxph with the robust variance clustered by case, for the regression.
