# Custom Tables

Builds report-ready tables: the categories of one or more row variables down the side, the categories of one or more column variables across, and in each cell counts and percentages, or statistics of numeric variables.

## When to use it
- A table for a report that **Crosstabs** or **Descriptives** would need several runs to give: counts with column percentages for several questions at once, or mean scores by group and condition side by side.
- For a test of association between two categorical variables, use **Crosstabs**; to compare means, use a t test or ANOVA. Custom Tables describes; it doesn't test.

## How to run it
Choose **Analyze › Descriptive Statistics › Custom Tables**. Move category variables into **Rows** and, if you want them across, into **Columns**. To summarize numeric variables in the cells instead of counting cases, move them into **Summarize**.

## Options
- **Nest the row variables**: with two to six row variables, one table with each shown within each category of the one before (age within grade within sex). Otherwise each row variable gets a table of its own.
- **Layers**: variables in **Layers** repeat the tables for each of their categories (for each combination, with more than one), each table using only that layer's cases and saying which in its title and note.
- **Cells show** (tables of counts): **Counts**, **Row percentages**, **Column percentages** and **Table percentages**, any or all.
- **Statistics** (for the variables under Summarize): **N**, **Mean**, **Standard deviation**, **Median**, **Minimum**, **Maximum** and **Sum**.
- **Totals**: a total row and a total column (on by default).

## What you get
- One table for each row variable, or one for a nested pair. Several column variables sit side by side, each with its own categories, followed by the total.
- With variables under Summarize, each row category lists the chosen statistics for each variable.
- A footnote on each table gives the cases it used.

Cases with a missing value (empty or a user-missing code) are left out only where that variable is used: a block for one column variable uses the cases valid on the rows and on that column variable. The total column uses every case valid on the rows, and a numeric variable uses the cases with a value on it. Row and table percentages are within each column variable's own block. Select Cases, Split File and Weight Cases apply as they do to any analysis. Copy or export the tables as you would any output.

## Checked against
R: counts and percentages as `table()` and `prop.table()`; N, mean, SD, median, minimum, maximum and sum as `tapply()` with `length`, `mean`, `sd`, `median`, `min`, `max` and `sum`. Nested rows (two and three levels), layers, stacked rows, two column variables side by side, and empty cells are all compared.
