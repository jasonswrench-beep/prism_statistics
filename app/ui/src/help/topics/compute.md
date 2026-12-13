# Compute Variable

Creates a new variable, or replaces an existing one's values, from a formula of other variables, such as an average of two measures, a log transform or a yes/no indicator.

## When to use it
- Transforming a variable: `log(income + 1)` (`ln()` is the same natural logarithm), or `income / 1000` to change units.
- Centering: `score - mean(score)` around the mean of all the cases, or `hours - groupmean(hours, school)` around each school's mean.
- Combining variables: `(pre + post) / 2`, `post - pre`.
- Making an indicator: `ifelse(age >= 18, 1, 0)`.
- To score a questionnaire scale with reverse-scored items and a minimum number of answers, **Transform › Scale Score** is easier. To regroup values into categories, use **Recode**.

## How to run it
Choose **Transform › Compute Variable**. Type the **Target variable** name and the **Formula** in R's syntax, for example `(pre + post) / 2`, `log(income + 1)`, `ifelse(age >= 18, 1, 0)` or `rowmean(i1, i2, i3)`. Double-click a variable in **Variables** to put it in the formula where the cursor is. Optionally give a **Label**.

**Functions**, on the right, lists every function by kind (arithmetic, rounding, logic and missing values, across variables, dates, random draws), with what each does and an example. **Insert** puts the function in the formula; **Use the example** puts the whole example there.

**Preview** shows the first 20 cases' new values as you type, with how many cases get a value and how many stay missing, and, when the target exists, its values now beside the new ones and how many change. Nothing changes until you choose **Compute** (or **Replace values**), and a formula that can't be worked out says why here first.

## Options
- **Label**: optional, the new variable's label.
- **Replace its values**: appears when the target variable already exists; it must be ticked before the values are replaced (the button then reads **Replace values**). The formula must give the same kind of values (numbers or text) as the variable already holds.
- **Random seed**: appears when the formula draws random numbers (below).
- **Paste**: adds the change to the script without making it.

`rank(x)` gives each case its rank on one variable among all the cases (1 for the smallest, ties sharing their average rank, missing values left missing), so `rank(score) / 57` is a percentile-like position. **Transform › Rank Cases** offers more ways to rank.

## Random draws
`runif(min, max)`, `rnorm(mean, sd)`, `rbinom(size, prob)` and `rpois(mean)` draw a random number for every case: `runif() < 0.5` assigns about half the cases at random, `round(rnorm(100, 15))` makes practice scores. Their arguments are numbers, not variables. The draws come from a fixed generator (SplitMix64, by PrismStatistics's method version 1), and the **Random seed** decides them: the same seed gives the same numbers on every computer and in every later version, and the preview shows the numbers the change will make. The generator, the method's version and the seed are kept with the change, so running it again (or a script made from the history) draws the same numbers. **New seed** picks another. R's generators give other numbers, so the R script export doesn't draw them again; it says so, and the data you export keep them.

## What you get
The new or changed variable, with a message saying how many cases got a value and how many were left missing.

User-missing codes count as missing, and a missing value in a formula makes the result missing, as in R. True and false become 1 and 0. A formula that names no variable gives every case the same value. A formula that gives numbers for some cases and text for others is refused.

The change is recorded like any other, so results that used the old values are marked out of date.

## Checked against
R: a computed variable matches the same formula evaluated in R (with ifelse and R's missing-value rules).
