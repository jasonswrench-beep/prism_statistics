# Results and APA writing

Each result on the **Output** screen has the same parts:

- **Tables and figures**, formatted in APA style.
- **Checks**: the assumptions tested and anything worth knowing, such as a small expected count or a model that did not converge. A result that could not be computed says why.
- **Paragraph**: an APA-style description of the result, written from a template for that analysis. Edit it freely in your own document.
- **Method note**: exactly what was computed (the formula, the correction, and the R function it matches), for a methods section or a reviewer.

## Working with a result

- **Settings…** reopens a result's dialog with the same settings, to change something and run it again. The new result takes the old one's place; Edit › Undo brings the old one back, and to keep both, **Duplicate** the result first.
- **Run again** updates a result marked out of date. It replaces the old numbers; to keep them, **Duplicate** the result first.
- **Duplicate** keeps a copy of the result beside it, with the same settings and numbers. Change the copy (its **Settings…**, or **Run again**) and the original stays as it was. Edit › Undo takes the copy away.
- **Sensitivity…** lists what the result's checks suggest running instead (a rank test when the shape of the data is in doubt, trimmed means for long tails, Welch's test for unequal spread, HC3 robust standard errors for a regression whose error variance changes, a bootstrap of a regression's coefficients when its residuals are long-tailed or a case is influential, and trimmed means after a Mann-Whitney, Kruskal-Wallis or Wilcoxon test whose shape wasn't checked) and runs the one you choose as its own analysis, placed right after the original and marked as its sensitivity analysis. If the two agree, the conclusion doesn't depend on that assumption; if they differ, say so. The button appears only on results whose checks can suggest something (not on R code results).
- **Family…** puts the result's tests into a **testing family**: tests answering one question, whose p values are adjusted together across results (Holm by default, or Bonferroni, Hochberg, or Benjamini and Hochberg's false discovery rate, as R's p.adjust). The families are listed above the results, and each adjusted p value appears under its result and in exports. A family follows its results when they are run again.
- **Compare…** sets the result beside another version of the same analysis, or beside a fresh run on the data as they are now. It lists the settings that differ, the data each was made from, the cases each used, and every number that changed, table by table. A fresh run shows what an out-of-date result would become before you run it again.
- **Results › Clear output** removes every result. The data stay as they are.

## AI writing (optional, experimental)

**Tools › AI writing (experimental)…** can draft a fuller paragraph from a result's numbers, using a small language model that runs on this computer: nothing is sent anywhere. It is off until you turn it on and download the model once.

- The draft is labeled as written by AI.
- The numbers in the draft are checked against the result, and any number that doesn't match is flagged.
- The template paragraph is always shown as well.
- It is experimental: the planned evaluation of its drafts hasn't been run yet, so review every draft with care.

## Long analyses

Some analyses take a while:

- bootstrap and permutation resamples
- random forests and gradient boosting with many trees
- latent profile models with many starts
- multiple imputation
- Bayesian estimation of a structural equation model

After a moment, a panel shows how far the analysis has come, with a **Cancel** button. A cancelled analysis adds nothing to the output and changes nothing in the project.

Before an analysis runs, PrismStatistics makes a rough estimate of the memory it will need (more for many cases and variables, many trees or many imputations) and sets it beside the memory free on the computer. When the estimate is more than half of what is free, or the free memory can't be read and the estimate is large, the dialog says so first: close other programs, use fewer cases or variables, or choose **Run anyway**. The estimate errs on the high side and is a guide, not a promise.
