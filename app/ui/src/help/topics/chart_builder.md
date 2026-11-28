# Chart Builder

Draws a chart from the variables you choose: it suggests one from what the variables hold, or draws the kind you pick. Every chart is an APA-style figure with the numbers it shows in a table beside it, and a description a screen reader reads.

## When to use it
- When you aren't sure which chart fits: put in the variables and let it suggest one, with the reason.
- For the charts the other Graphs dialogs don't draw: density curves, dot plots, line charts of means and correlation heatmaps.

## How to run it
Choose **Graphs › Chart Builder**. Move the variables into **Variables**, in order. For a scatterplot or line chart, the first goes across and the second up. For a box plot or dot plot by group, also fill **Group**. Choose the **Chart**, or leave **Suggest from the variables**.

## What it suggests
| Variables | Chart |
|---|---|
| One holding categories (text, or numbers measured as nominal or ordinal) | Bar chart of counts |
| One numeric variable | Histogram |
| A number and a category, or numbers with a group | Box plot |
| Two numeric variables | Scatterplot |
| Three or more numeric variables | Correlation heatmap |
| A date and a number | Line chart of the number's mean at each date |

The note under the chart begins with why it was chosen. A mix that fits none of these is refused with what would work; choose the chart yourself then.

## The charts
- **Histogram**, **Box plot**, **Scatterplot** and **Normal Q-Q plot**: as their own dialogs draw them.
- **Density curve**: a smooth estimate of the distribution, with each value marked along the axis. The table gives the bandwidth and the curve at 33 points.
- **Dot plot**: every case as a point, by group if you give one; equal values are set side by side. The table gives each group's N, minimum, median and maximum, and the values themselves for up to 200 cases.
- **Bar chart**: counts or percentages of the first variable's categories; with a second variable, the mean of the second in each category.
- **Line chart of means**: the mean of the second variable at each value of the first, in order (up to 200 values), joined by a line. The points are evenly spaced, whatever the gaps between the values.
- **Correlation heatmap**: the Pearson correlation of every pair, each from the cases with both values. A cell's shade grows with the size of r, and r is written in every cell, so the shade is never the only sign of it.

## Options
- **Error bars** (bar and line charts of means): **Confidence intervals (default)** at the **Confidence interval (%)** you set, **±1 standard error**, **±1 standard deviation**, or **None**. The note, the table and the description all say which.
- **Normal curve** (histogram) and **Fit line** (scatterplot).
- **Title**, **Horizontal axis title** and **Vertical axis title**: your own, in place of the ones made from the variable labels.

## What you get
- The chart, with its description (alternative text) for screen readers.
- The numbers it shows, in a table: the bins, boxes, means and error bars, the density curve, the values of a dot plot, the correlations, or a scatterplot's points (the first 1,000 of a larger plot; Data View holds them all).
- A scatterplot of many cases draws points that land on the same pixel once, so the picture stays a size a page can show. The note says so, and every case is still counted and used for the fit line.

Cases with a missing value (empty or a user-missing code) in a variable the chart uses are left out and counted. Select Cases applies as it does to any analysis.

## Checked against
R: density curves as `density()` with its defaults (a Gaussian kernel with the `bw.nrd0` bandwidth), correlations as `cor()` with `use = "pairwise.complete.obs"`, and the other charts as their own dialogs are checked.
