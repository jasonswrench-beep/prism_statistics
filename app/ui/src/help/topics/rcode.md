# Run R Code

Runs your own R code in the R installed on this computer, on a copy of the data, and brings back what it prints and the tables you ask for, clearly marked as computed outside PrismStatistics.

## When to use it
- For a method PrismStatistics doesn't have, from an R package you trust.
- To follow up a result in R without leaving the project, keeping the code with the work.

## How to run it
Choose **Tools › Run R Code**. PrismStatistics finds R (the newest version in the usual install folder, or Rscript on the PATH; set the environment variable PRISM_RSCRIPT to choose another). Write the code: the data are in `d`, every case, with codes as values (as File › Export › Data as CSV writes them). To bring a table back, pass a data frame or matrix to `prism_table(x, "title")`. Give the result a title if you like, and choose **Run**.

## What you get
A result titled "R (computed outside PrismStatistics)" with everything R printed, each table you passed to `prism_table`, and the R version in its note. Its check says PrismStatistics didn't compute or check the numbers, and exports carry the same words. An R error becomes a failed result with R's message.

## How it is kept apart
- R runs in a new temporary folder holding only a copy of the data and your code, with R's `--vanilla` (no profile, no saved workspace), and the folder is removed afterwards. R gets no access to the project file. R is stopped after two minutes.
- The code is kept in the project's record: **Run again** repeats it, and the R script export includes it as written.
- R code is never run by itself: not when a project opens, not when PrismStatistics checks whether results are out of date, and not by **Check the numbers** on the Record screen. Only your own Run or Run again runs it, so a project you receive can't run code without you asking. Read code from someone else before you run it: it runs with your permissions.
- Select, Split and Weight Cases don't apply; select cases in your code if you need to.
- Plots aren't brought back.
