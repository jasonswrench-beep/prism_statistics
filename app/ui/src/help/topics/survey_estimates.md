# Survey Estimates

Estimates means, proportions or totals from survey data, with standard errors that account for the sampling weights, strata and clusters of a complex sample design.

## When to use it
- Your data come from a stratified or cluster sample with sampling weights, such as a national survey.
- You want population estimates rather than sample summaries.
- For ordinary unweighted summaries, use **Analyze › Descriptive Statistics › Descriptives** or **Frequencies**. Note that **Data › Weight Cases** sets frequency weights (whole-number counts), which are not the same as sampling weights.

## How to run it
Choose **Analyze › Complex Samples › Survey Estimates**. Move the variables to estimate into **Variables** (categorical ones give the proportion in each category), the weight into **Sampling weight**, and, if the design has them, the stratum variable into **Strata** and the primary sampling unit into **Clusters (PSUs)**. If the first stage was sampled **without replacement** from a finite population, move a variable holding each stratum's population size (in PSUs) or the sampling fraction into **Finite population correction**; it must be the same for every case in a stratum, as R's svydesign(fpc = ) takes it.

## Options
- **Estimate**: Means and proportions (default), or Totals.
- **Confidence interval (%)**: 95.

## What you get
A table of weighted estimates with design-based standard errors, confidence intervals and the design effect, and a note giving the weight, the number of PSUs and strata, and the design degrees of freedom (PSUs minus strata). The intervals use the normal distribution, as the survey package's confint does; with few PSUs, intervals on the design degrees of freedom are wider (Survey Regression uses them).

Variances are computed by linearization with the "ultimate cluster" method, treating first-stage sampling as with replacement unless a finite population correction is given; with one, each stratum's variance is multiplied by 1 − f, f the share of its PSUs sampled. With no clusters, each case is its own PSU; with no strata, there is a single stratum. Design-based standard errors are usually larger than naive ones when cases within a cluster resemble each other.

**Checks**: the design's degrees of freedom (fewer than 20 make the standard errors themselves imprecise) and the cost of unequal weights: Kish's design effect of weighting, n Σw² / (Σw)², with the effective sample size it implies. The **Design effect** column counts everything at once: the estimate's variance under the design divided by its variance in a simple random sample of the same size, without replacement from a population of Σw (survey's deff = TRUE). Above 1 the design loses precision, and the cases divided by it are the effective sample size.

## Checked against
R's survey package (svydesign, svymean and svytotal, with deff = TRUE).
