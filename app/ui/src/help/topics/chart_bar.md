# Bar Chart

Draws one bar per category of a variable, showing counts, percentages, or the mean of another variable with its confidence interval.

## When to use it
- To show how cases are spread across the categories of a variable, such as condition or region.
- To compare group means of a numeric outcome, with intervals that show their precision.
- For a numeric variable's distribution, use a **Histogram**. To show the full spread of scores by group, a **Box Plot** reveals more than bars of means.

## How to run it
Choose **Graphs › Bar Chart**. Put the grouping variable in **Category axis**. For bars of means, also put a numeric variable in **Mean of**. For clustered bars, put a second categorical variable in **Clusters**: each category on the axis gets a bar for each of its categories, shaded light to dark and named in a legend. Clustered percentages are within each category on the axis, so each cluster adds to 100%; clustered means are drawn without error bars, and the **Bars** table gives each cell's N.

## Options
- **Bars show**: **Counts (default)**, **Percentages**, or **Means** of the variable under **Mean of**.
- **Error bars** (for means): **Confidence intervals (default)** at the level you set, **±1 standard error**, **±1 standard deviation**, or **None**. The method note, the table and the chart's description all say which, since they look alike and mean different things.
- **Title**, **Horizontal axis title** and **Vertical axis title**: your own, in place of the ones made from the variable labels.

## What you get
- A bar chart drawn as an APA-style figure.
- For counts or percentages, a **Counts** table with each category's count and percent of the valid cases.
- For means, a **Means** table with each category's N, mean, SD and the ends of the error bars.

Intervals that barely overlap don't necessarily mean a significant difference, and overlapping ones don't prove there is none; use a test such as **One-Way ANOVA** to compare means. User-missing codes and empty cells are left out and counted.

## Checked against
R, using `table()` for counts and t-based intervals as in `t.test()` for the means.
