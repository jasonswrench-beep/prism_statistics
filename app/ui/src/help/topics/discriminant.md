# Discriminant Analysis

Linear discriminant analysis finds the weighted sums of several numeric variables (the discriminant functions) that best separate the groups of one categorical variable, tests them, and shows how well they sort the cases into their groups.

## When to use it
- To describe how groups differ on a set of measures: which combination of the measures separates them, and how many separate dimensions there are. It is the usual follow-up to a significant **MANOVA**.
- To classify cases into groups from their scores. For prediction alone, **Logistic** or **Multinomial Regression** make fewer assumptions.
- It assumes the variables are roughly multivariate normal within each group with the same covariance matrix in every group.

## How to run it
Choose **Analyze › Classify › Discriminant Analysis**. Put the grouping variable in **Grouping variable** and two or more numeric variables in **Independent variables** (one also works).

## Options
- **Prior probabilities**: **From the group sizes (default)**, so a case is more readily put in a larger group, or **Equal for every group**.
- **Leave-one-out classification**: classifies each case from functions fitted without it; on by default. Its accuracy is the fairer estimate for new cases.

## What you get
- **Discriminant functions**: each function's eigenvalue, its share of the between-group variance and its canonical correlation with the groups. There are at most one fewer function than groups, and no more than the number of variables.
- **Wilks' lambda**: whether the functions from each one on separate the groups (Bartlett's chi-square). Interpret only the functions that do.
- **Standardized coefficients**: each variable's weight with the variables in pooled within-group standard deviations.
- **Structure matrix**: the correlations of each variable with each function, the usual guide to what a function means.
- **Unstandardized coefficients** with the constant, to compute the scores, and **Group centroids**, each group's mean score on each function.
- **Classification results**: actual against predicted groups, with the percentage correct, from the same cases and with leave-one-out. Compare it with assigning every case to the largest group.
- **Checks**: Box's M test of equal covariance matrices and the size of the smallest group.

The signs of a function are arbitrary; the app makes the variable most related to each function positive.

## Checked against
R's `MASS::lda()` (coefficients, scores and classification, including `CV = TRUE` for leave-one-out), with the eigenvalues and Wilks' lambda written out in R.
