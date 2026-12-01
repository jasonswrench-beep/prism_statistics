# Defaults compared

When a number from PrismStatistics differs from one in another program, the cause is almost always a setting, not the arithmetic. Match these settings before judging whether two results agree. Every analysis is checked against R with matched settings, and each result's method note says exactly what was computed.

| Setting | PrismStatistics | In R | Where to change it here |
|---|---|---|---|
| Independent-samples t test | Welch's test (variances not assumed equal) | `t.test()`: Welch | The dialog's **Student, pooled variance** |
| Effect size for t tests | Hedges' g with the pooled SD, named in the table | None in base R | (fixed; the table names it) |
| Two-way and larger ANOVA | Type III sums of squares, sum-to-zero coding | `anova()`: Type I (sequential); `car::Anova()`: Type II unless asked | The dialog's **Sums of squares** (Type II for main-effects models) |
| Reference category of a categorical predictor | The lowest code, named in the output | The first factor level | The dialog's reference category for each categorical predictor |
| Event modeled in logistic regression | The second category (the higher code) | The second factor level | The dialog's event category, where it is offered |
| Correlation with missing values | Listwise (cases complete on every variable) | `cor()` gives NA unless `use=` is set | The dialog's **Exclude cases pairwise**, which gives each pair's N |
| Chi-square for a 2 × 2 table | No continuity correction | `chisq.test()`: Yates' correction on | Crosstabs' **Continuity correction (2 × 2 only)** |
| Mann-Whitney p value | Exact when both groups have fewer than 50 values and there are no ties; otherwise the normal approximation with continuity and tie corrections | `wilcox.test()`: the same rule | (fixed; the method note says which was used) |
| Percentiles and quartiles | Hyndman-Fan type 7 | `quantile()`: type 7 | (fixed) |
| Standard deviation | n − 1 | n − 1 | (fixed) |
| User-missing codes from .sav files | Treated as missing, and the cases left out are counted in each result | Depends on how the file is read | Variable View's **Missing** column |
| Confidence level | 95% | 95% | Each dialog's **Confidence interval (%)**, or **Tools › Settings** for every dialog |
| Tests | Two-sided | Two-sided | One-sided tests where the dialog offers them |

## Other programs' defaults

The table sets PrismStatistics beside four programs people often move from: the menu-driven package whose files are .sav, the command-driven package whose files are .dta, JASP and PSPP. These are their usual defaults as their manuals describe them for recent versions. A default can change between versions, and some depend on the procedure, so check the version you have; where a default isn't clear-cut, the table says to look there.

| Setting | PrismStatistics | Menu-driven (.sav) | Command-driven (.dta) | JASP | PSPP |
|---|---|---|---|---|---|
| Independent-samples t test | Welch's test | Both rows: equal variances assumed (Student) and not assumed (Welch), with Levene's test | Student's test; the `unequal` option gives Welch's | Student's test; Welch's is a tick box | Both rows, as the menu-driven package |
| Sums of squares in a two-way ANOVA | Type III | Type III | Partial sums of squares (the same as Type III when no cell is empty) | Type III | Type III |
| Reference category of a categorical predictor in a regression | The lowest code | The last category (in logistic regression) | The lowest value (the base level) | The first level | See its documentation |
| Event in a logistic regression | The higher code | The higher code | Any value other than 0 | The second level | See its documentation |
| Correlations with missing values | Listwise | Pairwise | Listwise for `correlate`; pairwise for `pwcorr` | Pairwise | Pairwise |
| Chi-square for a 2 × 2 table | Pearson, without the continuity correction | Pearson and the continuity-corrected test, both printed, with Fisher's exact test | Pearson only; Fisher's on request | Pearson; the continuity correction is a tick box | Pearson and the continuity-corrected test, both printed |
| Mann-Whitney p value | Exact for small samples without ties, else the normal approximation | The normal approximation; exact tests on request | The normal approximation with a tie correction; exact on request in recent versions | As R's `wilcox.test` (exact for small samples without ties) | The normal approximation |
| Percentiles | Type 7 | Weighted average (type 6) | Type 2 for `summarize` and `_pctile`; type 6 for `centile` | See its documentation | Weighted average (type 6) |
| Standard deviation | n − 1 | n − 1 | n − 1 | n − 1 | n − 1 |
| Codes such as −99 meant as missing | Missing once set in Variable View (and as the .sav file declares) | Missing when declared | Not missing unless recoded to a missing value (`.`, `.a`, …) | Missing when listed in its missing-value settings | Missing when declared |
| Confidence level | 95% | 95% | 95% | 95% | 95% |
| Tests | Two-sided | Two-sided | Two-sided | Two-sided | Two-sided |

To reproduce another program's result here, match its row of the table first: in the t test dialog choose **Student, pooled variance**, in Crosstabs tick **Continuity correction**, set the reference category in the regression dialog, and so on. The **Switching** guides take each background through the rest.

## Checking a number against R

**File › Export › R script…** writes an R script that repeats your analyses with the same settings, using the R functions the method notes name. Running it in R gives the same numbers, to rounding. That is how every analysis here is validated.
