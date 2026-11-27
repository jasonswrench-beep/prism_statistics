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

Other programs differ in several of these. For example, some print both rows of the t test, use Type III sums of squares, define percentiles differently (type 6 is common), or use another reference category. Their documentation says which.

## Checking a number against R

**File › Export › R script…** writes an R script that repeats your analyses with the same settings, using the R functions the method notes name. Running it in R gives the same numbers, to rounding. That is how every analysis here is validated.
