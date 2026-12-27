# Changelog

## 1.2.0

This version corrects a p-value. If you reported a Spearman correlation that was negative, with 10 or more pairs and no ties, run it again: its two-sided p-value was up to about 0.0125 off. The correlation itself was right, and so were positive correlations.

- Buttons open the other Prism apps: Prism Power, Prism Meta, Prism SEM and Prism Reliability. They are in the dialogs of the analyses those apps go further with, and under Tools › Other Prism Apps. When an app isn't on the computer, the button opens Prism Hub to get it, or the hub's download page.
- **PrismQDA case tables.** The message shown on opening one says that its `case_id` is PrismQDA's own case number, so it is matched with a survey file only when that file holds the same numbers.
- Krippendorff's alpha at the ratio level is given when a rating is zero. It was left undefined, because the difference between two zeros was worked out as 0/0.
- Cohen's kappa, Fleiss' kappa, Krippendorff's alpha and the intraclass correlation can open their ratings in Prism Reliability, when that program is on the computer. Select Cases and Weight Cases are applied, and nothing is written to a file.
- Spearman's correlation: the two-sided p-value of a negative correlation of 10 or more pairs without ties was up to about 0.0125 off. It now equals R's.
- Tukey and Games-Howell comparisons follow the exact distribution of the studentized range. With few degrees of freedom R's own `ptukey` is out by up to 0.0002, so results can differ from R's in the fourth decimal.
- The shared statistics crate is at `prismqda-stats-v1.2.0`. The noncentral t, Tukey's range, Shapiro-Wilk, the exact Spearman and Kolmogorov-Smirnov p-values and the bootstrap's interpolation are written from definitions and published formulas, and compared with R by output only.

## 1.1.0

The fix list from working through the book's lessons, finished: every item on it is fixed. New since 1.0.1 include Gray's test in Competing Risks, ln(), mean() and groupmean() in Compute, Joint Display's document count from PrismQDA case tables (PSTAT-1 revision 1.4), and statistic symbols in italics in on-screen table headings.

### Fixes from the book's lessons

The fixes below came from working through every lesson of the book with the program.

- **Statistics.** These changes:
  - Holm post hoc comparisons no longer show Bonferroni intervals.
  - A mixed repeated-measures ANOVA offers paired comparisons.
  - Quasi-complete separation stops a logistic model with a message.
  - A two-valued moderator is probed at its two values.
  - The one-way ICC no longer accepts the consistency type.
  - Multiple imputation and Little's test work with variables in large units.
  - A two-indicator factor correlated with another factor is identified, as lavaan finds it.
  - Training and test cases are split before cases without a fold are dropped.
  - Error bars for a 0/1 variable use Wilson intervals.
  - Random forest ranks variables by permutation importance.
  - Propensity scores check the actual weights for overlap.
  - Control charts can label their samples with a variable.
  - Cox regression adds a test of proportional hazards. It matches R's `cox.zph`.
  - MANOVA gives each multivariate test its own partial η².
  - Very large or small Bayes factors read as powers of ten (7.91 × 10⁶¹).
- **Testing families.** These changes:
  - Correlation pairs are named by their variables.
  - Post hoc pairs say they are already adjusted.
  - Assumption checks are left out of the tests offered.
  - The R and script exports carry the family's adjustment.
- **Run R Code.** Results keep all of R's warnings. The tables add a row-name column only when the data have row names, and very small numbers keep their digits.
- **Wording.** Many paragraphs, notes and labels were corrected, among them:
  - Singular and plural counts.
  - People's names in effect sizes (Hedges' g).
  - Cohen's d<sub>z</sub> in the paired t test.
  - The Cox paragraph names the event, not the time variable.
  - Export buttons name formats as DOCX, Markdown and LaTeX.
  - One-sided p columns read "p (one-sided, greater)", not "p (one-sided (greater))".
  - Mann-Whitney U and Wilcoxon V have thousands separators (U = 3,505.5).
  - The one-sample t test paragraph names the variable once.
- **Numbers.** Small coefficients keep their digits: regression B and SE show two digits of the SE (0.0083, not 0.008), and GLM coefficients near 1e-5 no longer print as 0.0000. Bootstrap values in the thousands are whole numbers (79,349, not 79349.000). The GLM model-fit table gives the model test its own row and a p column.
- **Hyphens in tables look like hyphens.** Text cells showed "Non - binary" and "18 - 24" because tabular figures widen the hyphen; only numbers use them now, and numbers and p values no longer wrap inside a cell.
- **Compute: typing ln( suggests log(**, the natural logarithm.
- **Cases left out name the variable.** "test variable empty", "factor empty", "second variable empty" and the like now read "score empty", "cond empty", "after empty", in every analysis and chart, so the same variable is described the same way everywhere.
- **Binomial test: one-sided and a chosen category.** The dialog has a Hypothesis choice (one-sided p and interval as R's `binom.test()`) and a Success category, so the test no longer always uses the lowest code. The "tests are two-sided unless…" hint now appears only in dialogs that have a hypothesis choice.
- **Goodness of fit flags expected counts by Cochran's rule**, as Crosstabs does (any below 1, or more than 20% below 5), instead of any count below 5.
- **PLS-SEM paragraph lists paths and R² in the model's order**, not alphabetically. The Bayesian SEM note spells out "split R-hat", whose combining hat was lost in some fonts.
- **Parallel analysis names its seed and its 100 random data sets** in the scree table's footnote, also when the number of factors is fixed.
- **Fleiss' kappa and Krippendorff's alpha have Checks**: sample size, prevalence (kappa), and why no interval is given.
- **Panel models.** A Hausman test that cannot be computed says why (see Checks; R's plm reports the absolute value). The GMM note no longer calls the Sargan test non-robust: it uses the two-step weights (Hansen's J).
- **ROC curve: predictive values and Checks.** PPV and NPV at the best cutoff, a warning when an AUC is below .5, a sample-size check, a note that the cutoff is a midpoint, and a paragraph that reads "separated the cases whose … was … from the others".
- **SEM with a bootstrap** no longer also claims Wald intervals; the interval columns say "bootstrap CI", and the paragraph reports defined effects such as indirect effects with their intervals.
- **Help**: Hosmer-Lemeshow can change a little when the event coding is switched; the Firth model test keeps the full model's penalty, as logistf; SEM card titles follow the model.
- **One-way ANCOVA.** Factorial ANOVA takes one factor when there is a covariate, and every ANCOVA shows each covariate's slope (B with SE, t, p and interval; the paragraph gives *B*). Checked against R's lm.
- **McNemar's matched-pairs odds ratio**, with its exact interval.
- **Permutation tests say which value was subtracted from which**, and the two-group test gives each group's N, mean and SD.
- **Descriptives: skewness and kurtosis** (G1 and excess G2, as Explore).
- **Rank Cases names its new variables**: a name box for each, defaulting to `r_<name>`, or `r_<name>_2` when that is taken, so a variable can be ranked again.
- **Recode: labels for new values**, typed beside each rule. **Restructure to long** labels the index ("Position in the stack", with value labels naming the source variables) and the stacked variables.
- **Equivalence tests (TOST) in the t tests.** Give the smallest differences that matter and the one-sample, paired and independent t tests add two one-sided tests and the 90% interval, with a sentence in the paragraph and the R export. Checked against R's `t.test`.
- **Paste in Add Cases and Add Variables**, naming the other file by path as a recorded script does.
- **Identifiers such as ResponseId or StudentID** open as nominal and are flagged by Data Health when measured as scale.
- **Charts**: large tick values have thousands separators (1,200,000), the last x-axis label stays inside the chart, long y-axis labels shrink rather than run into the axis title, and histograms count in whole numbers whatever the axis is called.
- **Data View** shows numbers to four decimals at most, with the whole value in the tooltip and the editor.
- **Power Analysis: sensitivity and observed power.** It can find the smallest effect a sample size detects (checked against R's `power.t.test`), and asks where the effect size comes from: power computed from a finished study's own effect is flagged in Checks as observed power.
- **Chart Builder**: a line chart of means keeps its axis within the values observed (error bars past them are cut at the axis and said so); reference-line labels stay readable over bars; a typed title opens the chart's description.
- **Time series**: ARIMA draws the series, fitted values and forecasts with their interval; the ACF table marks the ACF and PACF separately; exponential smoothing gives its forecasts prediction intervals.
- **Experiments**: Response Surface draws a contour plot and can give the stationary point in natural units; the half-normal plot names the active effects and draws the SME line.
- **Kaplan-Meier**: an option shades each survival curve's pointwise confidence interval.
- **Power Analysis**: one-sided tests and an allocation ratio for unequal groups, checked against R.
- **Canonical correlation**: name the two sets, and see each set's variance explained and redundancy.
- **ANOVA tables** write η², partial η² and ω² without a leading zero, as APA style has it.
- **Analysis plans** label an analysis named in the Prediction but left out of the plan as "named in the Prediction".
- **Custom Tables**: the total column uses the cases valid on the column variable, and numeric summaries without a column variable put the statistics across the columns.
- **Mann-Whitney and Wilcoxon**: choose exact or normal p values and the continuity correction; Wilcoxon offers Pratt's handling of zero differences. The **median test** lets you choose where values equal to the median go.
- **Mixed models and GLMM** show likelihood-ratio tests for each predictor and for the model against the null model.
- **Count Regression** fits zero-inflated and hurdle models. **Ordinal and multinomial regression** show predicted probabilities. All three can save their predictions to the data.
- **MANOVA** takes two or more crossed factors (type III tests), offers pairwise comparisons of the groups on each outcome, and shows Box's M as a table.
- **Discriminant Analysis** (Analyze › Classify): discriminant functions with their tests, standardized and structure coefficients, group centroids, and classification with leave-one-out accuracy.
- **Item Response Theory** fits the 3PL, draws each item's information curve, and gives each case's trait score (EAP θ) with its standard error and the marginal reliability; Save values adds the scores to the data. When M2* can't be computed, the check says why.
- **Linear Mixed Model**: Satterthwaite degrees of freedom match lmerTest more closely (38.00, not 38.04, for a balanced growth model), and models with random slopes fit much faster.
- **Survey Regression** fits logistic models for 0/1 outcomes, adds an overall Wald test and the weighted R², and accepts any number of strata and clusters; a strata or cluster variable can also be a predictor. **Survey Estimates** gives the design effect of each estimate.
- **Sensitivity…** after a regression with an influential case offers the same regression without it, and a new **Robust Regression (Huber M)** (Analyze › Regression), checked against R's MASS::rlm.
- **Compute takes ln(), mean() and groupmean()**: ln(x) is the natural logarithm (the same as log(x)); mean(x) is the mean over all the cases and groupmean(x, group) the mean within each case's group, for grand- and group-mean centering. All three are written for R in the R export.
- **Joint Display tells a case outside the PrismQDA project from one not yet transcribed**, using the document count PrismQDA's case table now carries; a footnote counts the cases whose documents carry none of the codes.
- **Competing Risks** gives **Gray's test** of equal cumulative incidence across groups, for the event and the competing events, as Gray (1988) gives it. It equals R's log-rank test where the two must agree; R's cmprsk estimates the variance at tied times differently, so its chi-square can differ somewhat, and the output says so. Its R script prints cmprsk's test beside it, and no longer stops at the status line, which named the status variable outside the data.
- **Table headings on screen** set a leading statistic symbol in italics (*p*, *t*, *df*, *χ²* …), as the exported tables already did; the exports now italicize *χ²* too.
- Opening a data file that saves no measurement levels: identifier columns open as nominal, and columns with only a few codes are named in the opening message. Variable lists mark a scale variable that has value labels with a "?".
- **Item Analysis** subscores accept a shorthand: `Anxiety * 5` assigns the next five items.
- **Latent Profile Analysis** runs much faster (several models at once) with the same results.
- **PLS-SEM** gives each indicator's VIF, the indirect effects, HTMT with bootstrap intervals, and the MICOM invariance test with groups.
- **Bayesian SEM** priors can be changed; results add R² with intervals and trace plots, and the paragraph names the seed.
- **Two-level SEM** accepts defined parameters (such as a contextual effect) and equality constraints across levels. **Measurement Invariance** adds score tests of each constraint and the latent means.
- **Explore** splits its descriptives into two tables and **Bootstrap** drops a column that repeated the number of resamples, so both fit a 1360-pixel window.
- **Modification indices under FIML** are checked against lavaan, also for models with an observed predictor.
- **Yuen's test gives a robust d** (Algina, Keselman and Penfield, as WRS2::akp.effect), and Yuen, Paired Yuen, Robust ANOVA and the permutation tests have Checks (group sizes, shape, exchangeability).
- **Permutation ANOVA** lists each group's N, mean and SD and gives the F's degrees of freedom and η², in the table and the paragraph.
- **Spearman and Kendall correlations have confidence intervals** (Fisher's z with Bonett and Wright's standard errors), in the table and the paragraph.
- **Explore lists extreme values**: each group's five highest and lowest values with their case numbers.
- **Box plots show tied outliers**: each outlier mark names its value when pointed at, and a mark several cases share says how many (×3).
- **ARIMA's paragraph** gives the mean and the first and last forecasts with their intervals.
- **Linear mixed models**: the paragraph names a random slope by its label and gives its SD and its correlation with the intercept.
- **Aggregate** labels a new variable in words, with the source's label ("Mean of Overtime hours").
- **Joint Display** shows Welch's t, df and p beside each theme's difference, and has a paragraph.
- **Curve charts** (survival, incidence, ROC, curve estimation, simple slopes, IRT and others) put the legend in the corner the curves cross least; survival, incidence and ROC charts no longer draw a stray dot at the top right.
- **Decision tree diagrams** keep each split's two rules apart, the left one beside its branch on the left and the right one on the right, with room for long rules.
- **Profile and scree plots** make room for the whole legend, however long its entries or title.
- **Item Analysis**: the Answer key is a full-width box, so a long key shows whole.
- **Frequencies** leaves out cumulative percent for nominal variables, whose categories have no order.
- **One-way ANOVA** reports a negative ω² as 0 in the table and the paragraph alike, with a note giving the value.
- **Factorial ANOVA**: a partial η² too small to show at two decimals is written "< .01" in the paragraph; the method note's grammar is fixed.
- **Moderation**: the Johnson-Neyman note says where the slope is significant within the data, and says so when a boundary lies outside it.
- **Reliability** lists items in the data's order, reverse-scored ones included, and its paragraph names long-worded items by their variable names.
- **Latent growth models** no longer report composite reliability, AVE or HTMT for the growth factors, which describe change rather than measure a construct.
- **Curve Estimation** names the closest curve by adjusted R², so a curve doesn't win by having more terms, and a new option fits the log curves to the cases above zero instead of leaving them out.
- **Run R Code**: tables keep R's own column headers and the decimals R wrote, rather than padding to four.
- **Fleiss' kappa** and **Krippendorff's alpha** give a 95% confidence interval, a percentile bootstrap of the cases or units (1,000 resamples, fixed seed), in the table and the write-up.
- **Friedman test** has a Pairwise comparisons option: Wilcoxon signed-rank tests of each pair on the same cases, Holm-adjusted, with the rank-biserial r, in the table and the write-up.
- **Permutation tests** (two groups, paired, correlation) can be one-sided, and give a 95% bootstrap confidence interval for the difference or r, with Cohen's d (two groups) or dz (paired), in the table and the write-up.
- **One-way ANOVA** gives confidence intervals for ω² and η² from the noncentral F distribution, in the effect-size table and (for ω²) the write-up.
- **Kruskal-Wallis** gives a 95% bootstrap confidence interval for ε², in the table and the write-up.
- **Repeated-Measures ANOVA**'s confidence level now shows: each mean and each paired comparison has its interval.
- **Robust ANOVA** (trimmed means) gives Wilcox and Tian's explanatory effect size ξ, in the table and the write-up.
- **Custom Tables** print each category's label once, on its first line, rather than on every Count, % or summary line.
- **Compute Variable** has `rank(x)`: each case's rank on one variable, ties sharing their average rank and missing values left missing, as R's rank; the R script export writes it as R's rank.
- **Box Plot** has a Logarithmic axis option, labeled in the original units, so one extreme value doesn't flatten every box.
- **Mediation** draws a path diagram with the a, b, direct and total coefficients on their arrows.
- **Profile plots** (Factorial ANOVA, RM ANOVA) show each mean's confidence interval, give each of up to 12 lines its own dash and marker in the legend too, and wrap long category labels and legend titles.
- **Bar Chart** and **Chart Builder** draw clustered bars: counts, percentages within each axis category, or means, a bar for each category of a second variable, with a legend.
- **Date and Time** differences can be in hours, minutes or seconds, and the R script export writes them the same way.
- **Analysis with Multiple Imputation** reports standardized coefficients and a pooled R² and adjusted R² for linear regression.
- **Variable View** renames, deletes and retypes variables (numeric or text), and **Data View** deletes the selected cases; each can be undone, goes into the R script and a script, and is refused for a variable that Select, Split or Weight Cases uses.
- **ROC Analysis** compares two or more test variables' AUCs with DeLong's paired test.
- **Kaplan-Meier** adds Breslow, Tarone-Ware and Peto-Peto tests beside the log-rank, censoring ticks on the curves, and a survival table at chosen times.
- **Layout**: result card buttons sit together with even gaps, Recode's rules line up row by row, and the Output outline stays in view while the output scrolls.
- **Sensitivity…** suggests trimmed means after Mann-Whitney, Kruskal-Wallis and Wilcoxon tests and a bootstrap for a regression with an influential case, and shows only on results whose checks can suggest something.
- **Checks** write statistic symbols (p, t, F, n, SD) in italics, as the tables do.
- **Dialogs**: number and text options no longer repeat the option's name beside the field.
- **Checks** on more analyses: linear mixed models and GLMMs (number of groups, singular fit, residuals; Poisson GLMM overdispersion), Kaplan-Meier (censoring by group, crossing curves), competing risks (events per predictor), the survey procedures (design degrees of freedom, Kish's design effect of weighting and effective sample size) and multinomial regression (cases per category, separation).
- **Ordinal Regression** adds Brant's test of parallel lines, for all predictors and each alone.
- **Repeated-Measures ANOVA** with a between-subjects factor adds Levene's test of each measure and Box's M.
- **Yuen's tests** print means of 1,000 and more with two decimals.
- **Robust ANOVA** offers pairwise comparisons of the trimmed means: Yuen's test per pair, Hochberg-adjusted p values and familywise intervals, as WRS2's lincon.
- **Repeated-measures ANOVA** with a between-subjects factor gives a simple-effects table: the factor tested at each measure, Holm-adjusted.
- **Correlation** takes equivalence bounds (two one-sided tests on Fisher's z) and draws a scatterplot of each pair on request.
- **Scatterplot** offers logarithmic horizontal and vertical axes.
- **Competing risks** gives intervals for the event's cumulative incidence (as R's survival package) and takes chosen times for its table.
- **Simulation** calls the rejection rate with no effect the Type I error rate, not power.
- **Dialogs** opened again from the menu start from their last run in the session, the same way for every analysis.
- **Wide tables**: Variable View keeps each variable's number and name in view while it scrolls sideways, and a result table too wide for its card keeps its first column in view.
- **SEM diagram**: **Fit to view** shrinks a large diagram to fit the canvas, and **Automatic layout** scrolls back to the top-left corner.
- **Charts with many curves**: penalized regression's coefficient paths name the ten largest paths at their ends and mark λ min and λ 1SE (also on the cross-validation curve, whose lower SE line now matches its legend entry); item curves for more than eight items are named on the chart.
- **Two-level SEM** paragraphs say which level each path belongs to.
- **Binary and Firth logistic** paragraphs name the outcome and then its event ("predicted smoker (Yes rather than No)").
- **Rounding**: a value that differs from another only in its 16th digit (13.125 and 13.124999999999998, from summing in another order) rounds the same way, so a table and its paragraph agree.
- **Sample size** checks start with a capital letter.
- **Training evaluation**: the paragraph reports behavior and results measures taken after the training only.
- **Explore**'s method note names percentiles and normality tests only when they were run.
- **Plan labels**: a remedy run from Sensitivity… is labeled a sensitivity analysis; an analysis of a planned kind on other variables is Exploratory; the planned analysis with other settings, or under Select Cases, Split File or Weight Cases the plan didn't name, is "Changed from the plan"; one named in a later plan is "Added in an amended plan".
- **Exports** print the plan label, family and sensitivity lines under the result's heading (they had printed above it, as if they belonged to the result before).
- **Testing families**: each test has its own Remove button; re-saving a result keeps its tests in their places, and unticking a test takes it out.
- **Simulation** cards no longer show Sensitivity… and Family… buttons, which had nothing to offer there.
- **Result headers** keep their buttons on one row: a long title wraps within its own space.
- **SEM diagram**: Add to diagram puts each new box in a free spot, so boxes don't touch and their arrows show; boxes widen to fit long names.
- **Dialogs** hold their content to their own width: a wide import preview scrolls inside its box instead of pushing the options off screen.
- The **Sensitivity…** menu opens rightward when there's no room for it on the left of its card.
- **Regression** calls its residual-spread check "Equal spread", as the t test and ANOVAs do.
- Short text cells in result tables, such as "< .001", stay on one line.
- **Kruskal-Wallis shows η²_H** beside ε².
- **Cramér's V has a 95% confidence interval** (noncentral chi-square, as DescTools::CramerV), in the table note and the paragraph.
- **The Record shows R code**: an R run lists its code under **R code**.
- **Meta-analysis: one variable can be both Study labels and Cluster**, so three-level models label their effects by study.
- **Select Cases counts the cases it keeps**, in the dialog as the condition is typed and in the status bar once applied; Data View greys the cases it leaves out.
- **Thousands separators in tables and paragraphs**: table numbers and counts of 1,000 or more (on screen and in .html and .docx exports), and sample sizes and large decimal numbers in the written paragraphs (*N* = 1,182; *M*<sub>t</sub> = 70,023.11).
- **Design of Experiments**: the run sheet shows axial points as ±1.4142 (the design's data keep full precision), and a long list of terms left out as aliased is shortened.
- **Instrumental variables**: the paragraph gives the degrees of freedom of the first-stage *F*, the Wu-Hausman test and the Sargan test.
- **Control charts** stop the axis at 0 when nothing is below it (no −0.05 on a p chart); CUSUM and EWMA with a typed center and σ no longer ask for 20 samples.
- **Propensity scores**: the treatment's selector is called **Treated group**.
- **Dialogs.** These changes:
  - A dialog no longer opens showing an error before anything was chosen.
  - Power Analysis has Reset.
  - Pick lists leave out date variables where they make no sense.
  - Menus and dialogs use the same names.

- **Prism Codebook's files open as its dictionary describes them.** A clean .csv file with its `.dictionary.json` beside it (File › Open Data in the window now finds it), its workbook, and its .dta file with the missing codes it wrote as `.a` come in with their labels, value labels, measures, roles and missing codes.
- **Closing the window with unsaved changes asks first.** The X now offers the same Save, Don't save and Cancel choice as opening another file; before, the window closed without asking and the work could only be found again under Recover unsaved work.
- **A missing code on a text variable counts as missing.** When a .sav file or Prism Codebook's files declare one (`n/a` on `city`, say), the cells holding it are made empty, so an analysis leaves them out; the opening message names the codes and counts the cells. Before, the code stayed ordinary text and was counted as an answer.
- **Pressing F5 or Ctrl+R with unsaved changes no longer freezes the window.** The browser's reload keys (F5 and Ctrl+R, with or without Shift) do nothing in the app window, and right-clicking shows the browser's menu (with its Refresh) only in text boxes and on selected text; before, a reload with unsaved changes left the window waiting for ever.
- **Result paragraphs give every *p*.** Three sentences left out the *p* before its value: the limited-information fit of Item Response Theory ("*M*2(5) = 11.94, = .036") and the paired and two-group learning sentences of the Training Evaluation report ("*t*(59) = 13.09, < .001"). The Training Evaluation report now also writes *d*<sub>z</sub> as the t tests do.
- **A blank template opens ready for typing.** File › Open Example Data › Blank template opened the variables with Data View set to browse only, so there was no row to type the first case into.
- **A file another program wrote opens without an empty notice.** Opening an OpenAssess results file or a PrismQDA case table showed "A project from another version" with nothing to say, naming the program as a PrismStatistics version; it now opens straight away, and a notice that has something to say names the program as it is.
- **Training Evaluation: Level 5, return on investment.** An optional fifth part values the Level 4 before-and-after changes in money and sets them against the training's cost: benefits, costs, net benefit, benefit-cost ratio, ROI % and payback, with bootstrap intervals over participants. The change is credited to the training by a typed share, by each participant's own estimate times their confidence in it, or by a comparison group. Participants without the data count as no benefit, and the report and its paragraph name every typed assumption the ROI rests on.
- **File › Open data also opens projects.** Its dialog lists .pstat files beside the data files, and choosing one opens it as File › Open project does, since that is where many people look for it first.
- Add Variables' preview says "1 (ID 4)" for one unmatched case, where it said "1 IDs 4".
- Add Variables says to tick the key variable when none is ticked, instead of leaving Merge greyed out without a word, and forgets the keys ticked for a file when another is chosen.
- Data View says "1 case" and "1 variable".
- In Variable View, a missing-values cell that also has a range (such as `99 and 97 to 98`) keeps it inside the cell instead of running over the Measure column.
- Opening the window from the source (`tauri dev`) works again: the interface's start and build commands now point at `app/ui` from the folder Tauri runs them in.

## 1.0.1

A signed Mac version for Apple silicon Macs, alongside the Windows one.

- **The Mac version** is signed with a Developer ID and notarized by Apple, so it opens without a warning. It needs macOS 11 or later.
- On the Mac, the app does not update itself yet: Help › Check for Updates says so and points to the project's releases page, where new versions are published.
- On the Mac, R is found in the usual places (the R.framework from CRAN, then Homebrew), as well as on the PATH.

## 1.0.0

The first full release, signed and numbered 1.0.0. Since 0.3.0: multiple imputation pooled across more analyses, analysis plans, testing families and sensitivity analyses, generalized linear models, propensity scores, competing risks, Firth regression, instrumental variables, holdout test sets, linked charts, Run R Code and extensions, a teaching update channel and signed advisories, with the security fixes below.

### Security

- Run again on a result made by R code shows the code and asks before running it, since a project someone sent could hold R code under any title. The AI assistant can't run R code again at all, and its Run again tool is no longer marked read-only.
- A frozen report's chart pictures are cleaned when a project is opened, as the other results' are.
- **Convert Files:** converting a file to its own format in its own folder could replace the original when the new name differed only in capitals (DATA.SAV to DATA.sav, one file on Windows) and *Replace files that already exist* was ticked. The original is now recognised however its name is written, and never replaced.
- **R script export:** a chart is written from the settings stored with its result, and those settings now pass the same check as an analysis's own; a chart whose stored settings hold anything else is left out with a comment. Nothing could get out before (every value was quoted); this is a second line of defence.
- The cookie library is updated (0.18.3) for a published advisory.

### Statistics

- **Analysis with Multiple Imputation** (Analyze › Missing Values) pools more than linear regression: means, the independent-samples t test, one-way ANOVA (each group's mean, and the test of all groups by the D1 statistic with Reiter's degrees of freedom) and binary logistic regression with odds ratios. Imputation is by chained equations with predictive mean matching by default (mice's "pmm"), so 0/1 outcomes and group codes stay valid; Bayesian linear-regression draws are an option. Every pooled number matches mice::pool and mice::D1 on the same completed datasets.
- **Analysis plans:** the Script screen records its analyses as the plan; later results are labeled planned, amended or exploratory on the Output and Record screens and in exports. An amended plan keeps the first and records why.
- **Testing families:** **Family…** on a result groups its tests with other results' into a family whose p values are adjusted together (Holm, Bonferroni, Hochberg or Benjamini-Hochberg, as R's p.adjust); the adjusted p values show under each result and in exports, and follow results run again.
- **Sensitivity analyses:** **Sensitivity…** on a result runs what its checks suggest instead (a rank test, trimmed means, Welch's test, HC3 robust standard errors) as its own analysis, placed right after the original and marked as its sensitivity analysis.
- **Survey designs sampled without replacement:** Survey Estimates and Survey Regression take a **finite population correction** (each stratum's population size in PSUs, or the sampling fraction), which multiplies each stratum's variance by 1 − f, as R's svydesign does with fpc. Checked against the survey package on stratified and one-stage cluster samples.
- **Generalized Linear Model** (Analyze › Regression): a family (Gaussian, binomial, Poisson, gamma, inverse Gaussian) and a link (identity, log, logit, probit, complementary log-log, inverse, 1/μ², square root), with an optional offset. Dispersion, deviance tests and AIC as R's glm reports them, which it matches on ten family and link combinations.
- **Generalized Linear Mixed Model** (Analyze › Mixed Models): mixed logistic and mixed Poisson regression with a random intercept for one grouping variable, by maximum likelihood with the Laplace approximation or adaptive quadrature, as lme4::glmer, which it matches. Odds or rate ratios within groups, the groups' SD, the latent-scale intraclass correlation and a test of the random intercept.
- **Custom Tables** nest up to six row variables, each within the one before, and take **layer** variables: the tables again for each layer category (or combination), checked against R's table and tapply on each layer's cases.
- **Training and test cases** for Decision Tree, Random Forest, Gradient Boosting and Penalized Regression: hold out a random share (seeded) or the cases a variable marks; the model is fitted and cross-validated on the rest and scored on the test cases (RMSE, MAE and R², or accuracy by class), matching R's predict on the same split.
- **Propensity Scores** (Analyze › Causal Effects): inverse probability weighting (ATE or ATT) or 1:1 nearest-neighbor matching with an optional caliper, covariate balance before and after as standardized mean differences, overlap, and the effect on an outcome with a robust or pair-clustered standard error.
- **Instrumental Variables (2SLS)** (Analyze › Causal Effects): two-stage least squares for endogenous predictors, with the weak-instrument F, Wu-Hausman and Sargan tests as R's ivreg reports them.
- **Firth Logistic (penalized)** (Analyze › Regression): logistic regression by Firth's penalized likelihood, as R's logistf, with penalized likelihood-ratio tests and profile intervals; finite estimates where Binary Logistic stops at separation, which now points to it.
- **Competing Risks** (Analyze › Survival): cumulative incidence of an event and its competing events by the Aalen-Johansen estimator, overall or by group, and Fine-Gray regression of the subdistribution hazard with robust standard errors, matching R's survival package (survfit, finegray and coxph).
- **Impute Missing Values** keeps the completed datasets: they open as data, one under another as mice::complete(action = "long", include = TRUE) lays them out, with the variables, method and seed in the record.

### R and extensions

- **Tools › Run R Code:** your own R code run by the R on this computer on a copy of the data, in a temporary folder with R's --vanilla, stopped after two minutes; what it prints and the tables it hands to prism_table() come back as a result marked "computed outside PrismStatistics", with the R version. The code is recorded (Run again, the R export), and R code is never run by itself: not on opening a project, not to check whether results are out of date, not by Check the numbers.
- **Tools › Extensions:** analyses packaged as a dialog and an R code template (a .prismext file), run through the same bridge. A built-in catalog of reviewed extensions, pinned by SHA-256, marks which are reviewed; any other is marked not reviewed, in the list and in its results. Two reviewed base-R extensions come with it (Shapiro-Wilk, Bartlett).

### Fixes

- A .dta file's value label on an extended missing code (.a to .z) no longer arrives as a label on a large number; it is left out, as the cells it named arrive empty.

### Wording

- Menus, help and documents name file formats, not the programs that make them: **File › Export › Document (.docx)** and **Export as .docx**; **shared spreadsheet links** for online sheets; the help's note on encrypted storage names no products. The interface, help and document tests now refuse those names. Scripts that open a sheet link with the old command name still run.

### Charts

- **Linked selection:** drag a rectangle over a scatterplot (or type its ranges) to select cases, and see them in orange in every other chart of the output that can show them (scatterplots, histograms and bar charts of counts), with a 0/1 variable one click away.
- **Chart Builder appearance:** category order, greys or a color-blind-safe palette or your own colors, a color for each category with a legend at the right or the bottom, serif, sans serif or monospaced text from 9 to 20 px, the chart's width, dashed reference lines with labels, and notes placed on the plot. Each annotation and the legend are written into the chart's description for screen readers. Charts look as before unless these are set.

### Workspace

- **Find a procedure** (Ctrl+K, at the right of the toolbar, and **Analyze › Find a Procedure…**) takes familiar names and aliases: "t test", "ttest", "independent samples" and "compare two means" all lead to the independent-samples t test, "lasso" to penalized regression, "chi square" to Crosstabs. Each match names where it is in the menus and opens the same dialog the menu opens.
- **File › New Dataset** (Ctrl+N) starts with no variables and no cases. **Add variable…**, in Data View and Variable View, adds a numeric or text variable, and a row marked + after the last case takes new cases: type a value and press Enter, and the next cell is ready. Typing on a cell starts editing it, and F2 does too. Cases and variables added this way are recorded and can be undone, and the R script enters the same data again.
- **File › New Dataset from Clipboard…** opens cells copied from a spreadsheet as a new dataset, through the import preview.
- The welcome screen has a **New dataset** tile and **Show this screen when PrismStatistics starts**; cleared, the program opens on Data View (Tools › Settings turns it back on). With no data open, Data View offers Open data, New dataset, Open project and Example data.

### Reproduction

- **File › Export › Markdown, LaTeX and Presentation:** Markdown with pipe tables and SVG figures, and LaTeX with booktabs tables and PNG figures, each zipped with its figures; and a deck of full-window HTML slides, a slide for each result and table, printable one to a page. All take the Report Builder's layout and the disclosure settings like the other exports.
- **File › Export › Contents and Disclosure:** what an export would hold, result by result (tables, charts, small counts, what shows individual cases), and settings kept with the project for every document export: counts below a threshold shown as "< k", with the paragraphs and charts that may show them left out, and tables and charts of individual cases left out. Each document says what was held back.
- **File › Export › Reproduction package:** one zip archive with the project, the data as CSV (or, without the data, their checksum and source as a reference), the script, the R script, the process record, the results, SHA-256 checksums of every file and a manifest of the program and method versions, the steps, and every seed with its generator.

### Data View and Variable View

- **Edit › Replace…** (Ctrl+H): **Replace** changes the cell found and moves on; **Replace all…** lists every cell it would change first. Text is replaced wherever it appears, ignoring capitals; numbers and dates only as whole values, so replacing 9 leaves 99 alone. Cells that can't take the new value are listed and left alone. Recorded and undone in one step; the R script repeats it.
- **Selecting a range:** drag, Shift+click or Shift+arrows select a block of cells; Ctrl+C copies it as tab-separated text, and Delete empties it after a preview.
- **Frozen columns:** **Freeze** keeps the first columns in view while scrolling right, starting on the identifier.
- **Role, Units and Notes** in Variable View. A role (outcome, predictor, factor, ID, weight, cluster, time, unused) fills a new dialog's boxes where they take it, and says so; it never chooses or changes an analysis. A project keeps all three, and so does a .sav file (as the format's roles where they match, and as variable attributes); .dta, workbook and text files don't, and say so.

### Compute Variable

- **Functions** beside the formula: every function by kind, with what it does and an example; **Insert** puts it in at the cursor, and a double-click puts in a variable.
- **Preview:** the first 20 cases' new values as you type, with how many get a value, stay missing or change; nothing changes until Compute, and a formula that can't be worked out says why first.
- **Random draws:** `runif`, `rnorm`, `rbinom` and `rpois` draw a number for every case, from a fixed generator (SplitMix64, PrismStatistics random draws version 1) and a **Random seed**. The generator, the method's version and the seed are recorded with the change, so it draws the same numbers when made again or replayed from a script. The R script export says R's generators give other numbers rather than draw them again.

### Teaching

- **Tools › Teaching › Simulations** draws repeated samples from a seeded generator, with no data needed: the sampling distribution of the mean beside the central limit theorem's normal curve, how often confidence intervals cover the true mean (with the first 40 drawn), and how often a two-group t test rejects beside the noncentral t power. Each gives its Monte Carlo standard error.
- **Tools › Teaching › Practice Data** opens data from a template (two groups, before and after, a relationship, several groups) with a seed; a student's name or ID gives them their own data, the same every time.
- **Tools › Teaching › Assignment:** an instructor keeps instructions, the procedures allowed (others are dimmed and refused), questions with answer keys and tolerances, and practice data in the project, optionally locked with a passphrase. A key can be read from an analysis of each student's own data. Students check their answers in the project; each check goes into the process record.
- **The teaching release:** Help › Check for Updates can follow the version a course stays on for its term instead of the newest, offered whether it is newer or older than the installed copy and checked like any update. An assignment records the version it was set with, and says so to a student on another.
- **Help › Numerical Advisories:** the maintainer's signed list of defects found in the numbers, downloaded from the newest release (or opened from a saved copy with its signature), checked against the update key, and matched to the results in the open project by method and method version. Affected results are marked, in the window and in exports, with what to do.
- **Interpretation practice set by an instructor:** on the Record screen, an instructor can turn on "hide each template paragraph until it is interpreted" with a passphrase, and a student can't switch it off; only the passphrase does. The numbers stay visible. The passphrase is kept as a salted fingerprint; it isn't a security control.
- **Predictions** are a new kind of record entry: what the student expects before running an analysis, marked as theirs.
- **Example data** say where they came from: each example lists its research question, its design and that design's limits, teaching points (such as the -99 code to set as missing, or the reverse-worded item), and its provenance and licence: simulated by PrismStatistics, no person's data, Apache License 2.0, free to share.

### Scripts

- **Workflows:** **Make a workflow** on the Script screen turns the project's history into a script whose data come in as a named input, with the schema the steps expect (variables, types and categories, and a fingerprint). Running it asks for the file and checks it first: a missing variable, another type, or a code the schema doesn't list stops the run with every problem listed, before anything runs. `prism run workflow.pscript --input data=new.csv` does the same from a terminal, and the runner now ends with distinct statuses: 0 done, 2 an input of the wrong shape, 3 a command failed, 1 anything else.

### Reports

- **Live reports:** a result that changes after it went into the report (out of date, or run again with other numbers) is marked, and so is the writer's text after it, until it is marked reviewed.
- **Frozen reports:** **Freeze** keeps the report's results exactly as they are; later changes, runs and clearing the output leave it alone, and its exports say when it was frozen and by which version. **Unfreeze** goes live again.
- **Checks before an export:** results out of date or not computed stop a final export, which can still go out labeled an incomplete diagnostic report (it says so first, and why). Figures and tables without captions, figures without alt text, and results that left cases out are shown as warnings, which can be acknowledged with a note kept in the project.

### Projects and storage

- **A project from a newer project format is refused** with a plain message that names the version that saved it and says to update PrismStatistics, as the .pstat specification requires (rule P2).
- **Opening a project from another version** shows what that means: which version saved it, which results are out of date here (every result is kept), anything in the file this version doesn't know and saving would leave out, and that the first save keeps the file as it was as the backup.
- **Temporary files a stopped save left** beside a project (name.pstat.….saving) are removed when the project is next opened or saved, once they are an hour old. **Tools › Settings › Storage** lists recovery copies and those files with their sizes and clears them, and shows the project's backup without touching it.

- **Memory check before a costly analysis:** the dialog estimates the memory an analysis will need and sets it beside what is free; when it may not fit, or free memory can't be read on a large job, it says so before running, with **Run anyway**.

- **Help › Create Support Bundle…** makes a file to send with a question: the version and computer, the open project's size and shape with no names, labels or values, preferences and, if chosen, the last error messages with folders masked. A preview shows exactly what it holds; it is saved by you and never sent anywhere.

### Accessibility

- **One case at a time:** Data View can show a case as a form: each variable, its value with its label, and whether it is missing (empty, or a missing-value code), with Previous and Next case, for screen readers that don't follow a large grid. Editable with Browse only off; **Tools › Settings** can make it the default.
- **High contrast:** under a Windows contrast theme the program takes the system's colours, and the selected cell, the focus, out-of-date marks and user-missing values are shown by outlines, borders and underlines rather than colour alone. A system request for more contrast darkens lines and muted text.

### Output

- **Duplicate** on a result keeps a copy beside it with the same settings and numbers, so the copy can be changed or run again while the original stays. Undo takes the copy away.
- **Compare…** on a result sets it beside another version of the same analysis, or beside a fresh run on the data as they are now: the settings that differ, the data version each was made from, the cases each used, and every number that changed, table by table (compared unrounded).

### Data

- **Add Variables shows the join before it is made:** the cases that match, the IDs without a match in each file, the IDs that repeat, the cases each kind of join keeps and the variables added or renamed. A merge that would be many-to-many can't be started. This covers joining a qualitative project's case table to survey data.
- **Import preview:** a .csv, .tsv or .txt file is shown before it is read: its first lines as they are, and the variables and first cases as they will be read. The encoding, the delimiter, the decimal mark, the mark between thousands, whether the first row holds the names, lines to leave out before it, and how dates are written (ISO, day first, month first, year first, or kept as text) are detected and can be changed, and the preview follows each change. The settings are kept with the import, and the R script reads the file with them.

### Help

- **Defaults compared** sets PrismStatistics's defaults beside four other programs' (the menu-driven package whose files are .sav, the command-driven package whose files are .dta, JASP and PSPP): the t test's variance assumption, sums of squares, reference categories and the event modeled, missing values in correlations, the continuity correction, exact or asymptotic tests, percentile definitions and missing-value codes, with what to set here to match each.
- Convert Files says that .csv and tab-separated files keep text starting with =, +, - or @ as it is, which a spreadsheet may read as a formula.

## 0.3.0 (teaching preview)

Custom tables, joint displays for mixed methods, the Chart Builder, file conversion, one-sided Bayes factors and system GMM, with security fixes to the R script export and the updater.

### Security

- **R script export:** a project file edited by hand could put R commands into the exported script through the `model` or `effect` setting of a panel or dynamic panel analysis, or through a structural equation model's defined parameters and constraints, which lavaan runs as R code. Those settings are now taken only from PrismStatistics's own lists, and a structural equation model is written again from what PrismStatistics read, one term to a line, with nothing copied from the project's text; one that holds anything but plain names, labels, numbers, and sqrt, exp, log or abs is left out with a comment saying so. Invariance steps come from a fixed list. A defined parameter nested or long beyond any real use is refused instead of stopping the program.
- **Updates:** an installer is fetched only from the announced version's own release page, and its signature must name that version, so an announcement can't pass off another signed file as a newer version. The same holds for Return to the previous version.
- The URL library is updated (2.5.9) for a published advisory.

### Statistics

- **One-sided Bayes factors:** with a one-sided hypothesis, the Bayes factor of a t test (one-sample, paired or independent) or of Pearson's correlation is one-sided too: BF₊₀ for an effect above zero or BF₋₀ for one below, the prior cut to that side, as R's BayesFactor does with `nullInterval`. They match BayesFactor, and the R script export writes the matching call. Before, the Bayes factor stayed two-sided and could report evidence for an effect in the direction the test didn't ask about. Saved one-sided results with a Bayes factor show as out of date; run them again to update them.
- **System GMM:** dynamic panel models can now be estimated by system GMM (Blundell and Bond) as well as difference GMM. System GMM adds the level equation, instrumented by lagged differences of the outcome, and helps when the outcome is very persistent. It gives the same estimates, robust standard errors, Sargan, autocorrelation and Wald tests as R's plm, and the R script export writes the matching call. Settings plm can't fit correctly with the level equation (three or more lags, or instruments from lag 4 on) are refused with a message.
- **LOOIC for Bayesian SEM:** Bayesian structural equation models report LOOIC (leave-one-out cross-validation by Pareto-smoothed importance sampling) with its standard error and effective number of parameters, computed as R's loo package does for blavaan. A check flags cases whose Pareto k is too high for the leave-one-out estimate to be trusted, and the paragraph reports LOOIC beside DIC and WAIC.
- **Robust fit indices with missing data:** with missing values and robust maximum likelihood (MLR), the robust CFI, TLI and RMSEA (with its 90% interval and p value) are the FIML-corrected ones of Zhang and Savalei (2020), matching lavaan, reported beside the scaled ones. Robust fits with complete data also report the p value of the robust RMSEA. Measurement invariance does the same: with missing values and MLR, each step's CFI and RMSEA (and their changes) are the FIML-corrected robust ones rather than the scaled ones, matching lavaan. Saved invariance results show as out of date; run them again to update them.

### Tables

- **Analyze › Descriptive Statistics › Custom Tables** builds report-ready tables: row variables down the side (each its own table, or the second nested in the first), column variables side by side across, totals, and in each cell counts with row, column or table percentages, or the N, mean, SD, median, minimum, maximum and sum of numeric variables. Cases are left out only where a missing variable is used. Every cell is checked against R's table, prop.table and tapply, and the R script export writes the matching calls.

### Mixed methods

- **Analyze › Mixed Methods › Joint Display** sets the themes of a PrismQDA case table beside a quantitative result, case by case: the cases with each theme and its excerpts, an outcome's mean with and without it with Welch's confidence interval for the difference, the share of each group's cases with each theme, and the cases themselves as the evidence. Cases are listed by case ID; names only when you ask. The method note names the PrismQDA project (its id, when the table was made and the codebook version), and says the excerpts are read there. Opening a case table offers it. Checked against R.

### Charts

- **Graphs › Chart Builder** draws a chart from the variables you choose: it suggests one from what they hold (a histogram for one number, a bar chart for categories, a box plot for a number and a category, a scatterplot for two numbers, a correlation heatmap for three or more, a line chart for a date and a number) and says why in the note, or draws the kind you pick.
- New charts: **density curves** (as R's density with its defaults, checked point by point), **dot plots** showing every case, **line charts of means**, and **correlation heatmaps** with r written in every cell (as R's cor with pairwise cases).
- Bars and lines of means can show **confidence intervals, ±1 standard error or ±1 standard deviation**, and the note, table and description say which. Every chart can take its own title and axis titles.
- A scatterplot lists its points in a table (the first 1,000 of a larger one), and its note says when points on the same pixel were drawn once. Chart method version 2; saved charts show as out of date.
- The R script export writes the new charts, and a suggested chart as the kind it became.

### Converting files

- **File › Convert Files** converts data files without opening them, one or many at once: any file PrismStatistics opens (.sav, .zsav, .dta, .sas7bdat, .xlsx, .csv, tab-separated, .jasp) to a project (.pstat), and a project or any of those files to .sav, .zsav, .dta, a workbook (.xlsx), .csv or tab-separated text. Each new file goes beside its original or into a chosen folder; an existing file is replaced only when you say so. After each file the dialog lists what the new format couldn't keep. The same works from a terminal: `prism convert a.sav b.dta --to pstat`.
- **File › Export** writes the open data as .dta, as a workbook and as tab-separated text, besides .csv and .sav.
- A .dta file keeps names (changed where the format needs it), labels, value labels on whole-number codes, dates and long text; missing-value codes become extended missing values (.a, .b, …), so they stay missing. A workbook has the data on one sheet and each variable's label, measure, value labels and missing codes on a second sheet. Both are read back by R (haven and readxl) and compared, variable by variable, with R's reading of the original .sav files.
- A .sas7bdat file can be read but not written: its layout isn't published.
- **Compatibility limits**, a new chapter of the user guide and a published page (docs/compatibility.md), lists for every format the versions read, what opening, saving and converting keep and lose, and the accessibility findings so far.
- **Text files in other encodings and with semicolons:** a text file that isn't UTF-8 is read as Windows-1252 (Western European) with a note, instead of being refused with a parser error; UTF-16 text with a byte-order mark, which used to be refused as not text, opens; and a .csv file whose first line has semicolons and no comma is read as semicolon-separated, with decimal commas (3,25) as numbers, instead of as one column.
- Awkward data are tested in every format and read back by R: no cases, empty columns, names a format can't take (str10, if), text at and past the .dta limits, extreme numbers and dates at the edges of what each format counts. A label on a missing-value code is kept in a .dta file, on the extended missing value the code became. In a workbook, a date column with a date before 1 March 1900, or a span column with a negative span, is written whole as text, so it doesn't read as a mix of dates and serial numbers. The notes say when the last cases are blank, since workbook readers leave such rows out.

### Process record

- **The Record screen** keeps a process record: the student's research question, why each analysis was chosen, their review of its checks, their interpretation and a reflection, in order with what PrismStatistics did, each entry marked as the student's, the instructor's or the program's. It is saved in the project and exports as .docx, HTML or PDF with each result in place.
- **Hide each template paragraph until its interpretation has been written** lets a student write their own interpretation before seeing the generated one. The numbers are always shown.
- **File › Open for Review** opens a copy of a submitted project: the instructor's comments are marked as theirs, saving over the submitted file is refused, and **Check the numbers** runs every analysis again and says, result by result, whether it gives the same numbers.
- Opening an analysis from **Help me choose** adds the questions asked, the answers given and the version of its rules to the record.
- **Data versions:** the project keeps a version of the data at each change (a cell edit, a Data or Transform command, a Data Health fix, each command of a script), as what it would take to undo that change, and each result names the version it was made from ("data version 2, after Recode"). **Check the numbers** checks a result made before the data were changed against the data it was made from, which it couldn't before. A saved project keeps only the versions its results still need, inside its own operation record, so the file format is unchanged; the original data file is never written to. Results saved by earlier versions can still be checked only while the data are as they read them.

### Help

- **Switching from another program**: short guides for people coming from a menu-driven program (.sav files), a command-driven program (.dta files), R and R Commander, JASP or jamovi, and PSPP.
- **Defaults compared**: the settings to match when a number should agree with another program's, with R's defaults beside PrismStatistics's.

### Dates

- **Dates from .sav, .dta, .sas7bdat and .xlsx files are date variables** (Date, Date and time, or Time under Type in Variable View); they used to arrive as text. They sort in order, can be subtracted, grouped and charted, and are shown as 2026-01-05, 2026-01-05T14:30:00 and 14:30:00 (a space does for the T when typing, and the seconds can be left out). Checked against R's own dates and haven's reading of the same files, before 1970 and before 1900 included.
- Frequencies, descriptive statistics, histograms, box plots and scatterplots show dates, with dates on the axes. Any other analysis uses the numbers underneath (days since 1970-01-01, or seconds) and says so in its method note.
- Compute Variable and Select Cases take dates: `visit >= "2026-01-05"`, `date("2026-01-05")`, `datetime("2026-01-05 14:30")`, `time("14:30")`. A date compared as plain text is refused, since it would give wrong answers.
- Transform › Date and Time… reads a date variable without asking how it is stored, and can make a date variable from text.
- File › Export writes dates as ISO text in a .csv file and as real dates in a .sav file.
- **Dates in text files:** a .csv or tab-separated column of ISO dates (2026-01-05), dates with times (2026-01-05T14:30:00) or clock times (14:30:00) opens as a date variable, and the opening message names it, so a date written to text and opened again is a date again. A column with anything else in it, or a date that doesn't exist (2026-02-30), stays text as before.
- A span of time over 24 hours keeps its hours (27:46:40); it used to lose its whole days. A .sas7bdat date whose format has its width (DATE9.) is read as a date.
- A project file holds a date variable as the same text as before, with its kind beside it, so earlier versions and the suite's other tools still open it and see the dates as text. A project saved by an earlier version keeps its dates as text.

### Measures

- The message after opening a text or workbook file names the identifiers measured as nominal, and the variables measured as scale that hold only a few codes (0 and 1, or 1 to 5).
- Data Health lists those variables and offers, with one click and a preview, to make two codes nominal and a few codes ordinal. They aren't changed on opening: a measure other than scale makes decision trees, forests and boosting classify an outcome, and changes the estimator Confirmatory Factor Analysis starts with.

### Privacy

- The assistant setup hides the account name in the program's path on screen. Copy still copies the whole setting, and the whole path can be shown.

### Fixes

- **Maximum likelihood factor analysis and McDonald's omega** are much faster: each took about a second however few the cases, and now takes a few milliseconds. The fit reaches the same solution by a quasi-Newton method (as R's factanal does) instead of thousands of small steps.
- **Opening a large text file** takes less memory and time: a 300 MB file of five million rows peaked at 3.3 GB and took 9 seconds to open, and now 1.9 GB and 5.4 seconds.
- **Two windows saving the same project at once** no longer fail: each save wrote through the same temporary file, so about a third of the saves stopped with "the file read back differs from what was written" or "cannot find the file". The check before replacing the file meant a damaged project was never put in place. Each save now writes a temporary file of its own.
- **An AI-written paragraph** that finishes after its result changed (another project was opened, or the data were edited so the result went out of date) is no longer kept: it was attached to whichever result now had that number. The draft is kept only if the result would still give the model the same input; otherwise it says to write it again.
- **Robust standard errors in regression** (HC0 to HC3) were silently dropped, and the ordinary ones shown, when the predictors were in the hundreds of millions or more: the computation is now scaled so it holds at any size, and if robust errors still can't be computed the note says so.
- **Constant variables** no longer produce NaN: factor analysis, intraclass correlation, mediation, moderation and the permutation test of a correlation now say which variable has the same value for every case. The permutation test used to report "r = NaN, p = .002, a significant result".
- **Repeated-measures ANOVA** with fewer cases than measures within its groups now says so, instead of showing NaN for Mauchly's test and a negative Huynh-Feldt epsilon.
- **ROC analysis** leaves out a p value it can't compute (a variable that doesn't vary) instead of writing "p = NaN".
- **Values beyond 10^100** are refused with a message to rescale them, instead of overflowing to an infinite standard deviation; a bar chart of such values stopped with an internal error.
- **Bayes factors** too large to write as a number are written from their logarithm (BF₁₀ = 3.10e512), not "inf", and beside a one-sided test the paragraph says the Bayes factor is two-sided.
- A new test suite runs about sixty analyses on awkward data (a constant outcome, one case per group, two cases, collinear predictors, every outcome missing, values shifted and rescaled, tiny and huge values): none may stop on an internal error or print NaN, and statistics that don't depend on location and scale must not change.
- A calibration test suite simulates data with a known truth for 49 analyses (t tests, ANOVAs, correlations, linear, logistic, ordinal, multinomial, Poisson, Cox and mixed models, GEE, meta-analysis, nonparametric and exact tests, agreement, reliability, the bootstrap and permutation tests) and checks that each test rejects as often as its α and each interval covers as often as its level. At 20,000 simulated datasets per case every one is within its allowance; none needed a fix.
- A concurrency test suite saves one project from two windows at once while a third opens it, saves while an analysis runs and after one is cancelled, runs and cancels analyses in two windows at once, writes recovery copies from several windows at once, and stores an AI paragraph after its result changed.
- A performance benchmark measures the specification's proposed targets (opening 100,000 cases, descriptives, option updates, a five-million-row grouped summary, cancelling) on four cores; every target was met, and `docs/performance.md` records the baseline.
- A number in a project now always reads back exactly as saved. Before, a few numbers with many digits could read back different in the last digit.
- A span of time in a .dta file written by PrismStatistics now opens as a span of time, not a date and time in 1960.
- **Structural equation models with observed predictors and a robust estimator:** with MLM or MLR and observed predictors (fixed at their sample values, the default), the scaled χ² and its scaling factor, the scaled and robust CFI, TLI and RMSEA, and the scaled χ² difference tests of measurement invariance were wrong in every version since 0.1.0, often by a large amount, and MLM standard errors were slightly off. They now match lavaan. Models without observed predictors, and plain maximum likelihood, were not affected. Saved results of the affected models show as out of date; run them again to update them.
- A result is marked out of date when running it again gives different numbers, also after an update that computes an analysis differently. A statistic a newer version only adds no longer marks a saved result out of date.
- **Text files:** versions 0.2.0 to 0.2.2 left out a case whose every cell was empty (a row of nothing but delimiters), counting it as a blank row, and said nothing about an empty line. A case with every cell empty is kept again, and empty lines between rows are counted in the message. Open the original file again if it may hold such cases.
- `prism ttest` says again how many cases were excluded, once; 0.2.0 to 0.2.2 left the sentence out.
- A dialog that starts in one of its own fields (such as Compute Variable) gives the focus back when it closes, and one opened from the menu bar gives it back to that menu. Clicking an empty part of a dialog no longer sends the focus to its first control at the next change.

## 0.2.2 (teaching preview)

Subscores in item analysis, PSTAT-1 revision 1.3, and exported reports checked for accessibility. The first version offered through Help › Check for Updates. The installer and the program are code-signed.

### Test Scoring and Item Analysis

- **Subscores**: give each question a label (its chapter, objective or Bloom level, typed in the dialog as `3; 3; 4; 4`) and the analysis adds a subscore for each label: its questions, points possible, mean, SD, share of the points and KR-20 (or alpha). Checked against base R.
- **OpenAssess's question details**: when a results file gives its questions' objective, chapter, section, Bloom level or difficulty level, the banner offers item analysis with subscores by each detail that splits the questions, with the labels filled in.

- **Credited questions are never counted blank** (PSTAT-1 revision 1.3, the shared test set 2.0.0): on a question credited to everyone, a sheet with no answer is counted under "(no answer, credited)", not Blank. A short answer scored by a person has no letters, and the OpenAssess banner says it is analysed from its points.

### Accessibility

- Exported reports (.docx and web page) are now checked in the tests against the suite's shared accessibility rules (A11Y-1, from the core's tag `a11y-v0.1.0`): no rule fails and nothing is left to review. PDFs are not read by those rules yet.

## 0.2.1 (teaching preview)

Adds Help › Check for Updates. Install this version by hand once; from here on, PrismStatistics can update itself when you choose to. The installer and the program are code-signed.

### Updates

- **Help › Check for Updates**, as in Prism Reference Manager: **Check now** asks the newest full release on the public repository whether it is newer, and an optional **Check for updates once a day** (off by default) only announces one. **Download and install** checks the installer's signature against the key built into the program, copies unsaved work to the recovery folder, then runs it; **Return to the previous version** does the same for the release before. Nothing is downloaded or installed without your go-ahead (`docs/UPDATES.md`).

## 0.2.0 (teaching preview)

Scoring tests and analysing their items, fit statistics for item response models, evaluating training by Kirkpatrick level, exporting the data itself, and the shared file formats with OpenAssess and PrismQDA, with faster handling of large data and full keyboard use of the dialogs. The installer and the program are code-signed.

### Test scoring and item analysis

- **Analyze › Scale › Test Scoring and Item Analysis** scores letter answers against a typed key (`B, A, D/B, AC, -, *`: two right answers, select-all, dropped, credited to everyone) or reads points already earned, and reports each question's difficulty, its point-biserial (total includes the question) and corrected item-total r (total leaves the item out), the upper and lower 27 percent groups and D, the options chosen by score group with blanks, and KR-20, KR-21 and the standard error of measurement for the test. Checked against R (psych's score.multiple.choice and base R) and against the shared item-analysis test set that OpenAssess is also checked against (nine cases, every figure within 1e-9).
- Reliability Analysis labels its column **Corrected item-total r (total leaves the item out)**, and keeps each item's unrounded mean and SD as fields.

### Item response theory

- Item Response Theory reports limited-information model fit: M2 for right-or-wrong items and M2* for ordered ones, with RMSEA and its 90% interval, SRMSR, and TLI and CFI against the model in which the items are independent. Each item gets S-X² with its df, RMSEA and p value. Every figure matches R's mirt (its M2() and itemfit()) on LSAT7, Science and the bfi items; where M2 has no degrees of freedom, as with four four-category items, it says so instead.

### Training evaluation

- **Analyze › Training Evaluation (Kirkpatrick Levels)** reports a training program by level in one result: Reaction (each rating's mean and percent favorable, the scale mean and alpha), Learning (before-and-after pairs with the paired t test, Cohen's d_z and Hake's normalized gain, or two unlinked groups of cases with Welch's t test, as when two classes' answer-sheet results are added together), Behavior and Results (pairs or single measures), with a summary by level and a plain statement that before-and-after change does not show cause. Checked against R.
- xAPI statements exported from a learning record store open as data (a `.json` array, an LRS query result or JSON Lines): one case per statement with the verb, activity, score, success, completion, duration and registration. Learners are numbered in order of appearance; their names, emails and account ids are never read.
- File › Open Example Data has a **Training evaluation** dataset (60 employees, every level) that also opens as a **blank template**: the variables, labels and value labels with no cases.

### Exporting the data

- **File › Export › Data as CSV…**, **Data as CSV with value labels…** and **Data as .sav…** write the dataset itself. The .sav file keeps variable labels, measures, value labels and missing-value codes; the values read back exactly.
- Data › Add Variables and Add Cases take a project (`.pstat`) as the other file, such as a case table from a qualitative project or a second class's results from OpenAssess.

### macOS

- The desktop app opens a project sent from the macOS Finder, at start-up or while it runs, and the bundle carries the macOS icon. A Mac build workflow (tests and an unsigned disk image for Apple silicon and Intel) is in `.github/workflows/macos.yml`, run by hand. No Mac build has been made or tried yet.

### Project files (PSTAT-1 revision 1.1)

- Results files from OpenAssess that carry the letters marked and the key (profile `OpenAssess item results 2`) offer an item analysis of the answers, scored with the file's own key, with the answers chosen by score group. A question whose key differs by version or gives partial credit is analysed from its points, and the banner says which.
- Case tables from PrismQDA (profile `PrismQDA case table 1`) offer how often each code was applied, and point to Data › Add Variables to match them with survey data on `case_id`.
- A profile's extra part (`assessment.json`, `case-table.json`) is kept unchanged when the project is saved.
- The shared statistics crate now comes from openstage-core (tag `prismqda-stats-v1.0.0`), the same code as before.
- Checked against the shared item-analysis test set 1.1.0: nine cases, including the item analysis on the points for every case and the answers by score group for the case with letters.


- The `.pstat` format is no longer provisional: it is format 1 of the shared specification PSTAT-1 (revision 1.0). A file that names a profile keeps it when saved again.
- A file from a newer format names the program that wrote it ("OpenAssess 0.2.0"), rather than always saying "PrismStatistics".

### Large data

Timed with simulated files of up to 1,000,000 cases and up to 500 variables.

- Data View draws only the cells in view, so wide and long data scroll and edit as quickly as small data. Scrolling 500 cases by 500 variables went from about a quarter of a second per step to a few hundredths.
- Undo keeps the columns a change didn't touch shared with the data, so each change keeps a copy of one column rather than of the whole dataset. Memory after 15 changes to 1,000,000 cases by 20 variables went from 5.8 GB to 0.7 GB.
- Out-of-date checks are kept until the data an analysis reads change, and run several at a time. Adding a result, opening a project and exporting no longer run every earlier analysis again; a saved project keeps each result's check.
- An analysis that takes more than a second is marked out of date when its data change, instead of being run again to check.
- Mixed models stop searching when the fit stops improving relative to its size; on 100,000 cases a model that took over nine minutes takes about a second.
- Scatterplots, box plot outliers and ROC curves draw a mark once for each spot on the chart, so a chart of 1,000,000 cases is 1.8 MB instead of 45 MB, and looks the same.

### Keyboard

- Every dialog takes the keyboard focus when it opens and gives it back when it closes, and Tab and Shift+Tab stay inside it.
- Each variable list is one tab stop: the arrow keys (and Home and End) move through it, Enter picks a variable and Enter again moves it, and the focus stays in the list after a move.
- After Run, the focus is on the new result's heading.

### Fixes

- The "In total, N cases were excluded" sentence appears once in the independent-samples t test paragraph, not twice.
- The Mann-Whitney note no longer reads "a Online value"; it describes pairs of cases, one from each group.
- Every method note ends "Computed by PrismStatistics." (some named the shared statistics crate and its version).
- Opening a text file says how many rows were short, how many had extra fields (which were left out) and how many blank rows were skipped.
- A document, a JSON file or another file that isn't data is refused with a message listing the types that open, instead of opening as an empty or one-column dataset. A .txt file is read with the delimiter its first line uses.
- A numeric column that looks like an identifier (a different whole number for nearly every case) opens as nominal, not scale, matching Data Health.
- With value labels on, a user-missing code shows its label (in amber italics), such as "Prefers not to say".
- The status bar names the data as the title bar does.
- Variable View's Missing and Measure columns are wide enough for their contents again, and the AI writer names the model folder without the account name.

## 0.1.1 (teaching preview)

Fixes for faults found while writing the user manual. The installer and the program are code-signed.

### Fixes

- Closing Help while an analysis dialog was open left a second copy of that dialog that couldn't be closed. Help now closes cleanly and returns focus to the dialog.
- The item response theory paragraph could give the BIC as the largest item difficulty. The range now comes from the difficulties alone.
- Panel regression: when the Hausman statistic is negative (the covariance difference isn't positive definite), the test is reported as not computed, with a note, instead of a negative chi-square.
- The meta-regression note on the test of moderators now gives its p value.
- Descriptive statistics name the variable that caused cases to be excluded ("excluded: empty in exam").
- Turning off Browse only in Data View no longer freezes the program on large data. The grid has one tab stop, and the arrow keys move between cells (Enter edits).
- Bar charts slant long category names, cutting them at 28 characters, instead of printing them over each other.
- Variable View's Missing column says it takes codes separated by commas, and a range such as 90-99 gets a message that explains this.
- Messages and the recovery window name a file without its folders, so the account name in a path isn't shown on screen.
- Help and the changelog say exactly when a result goes out of date, and name the batch runner by its installed file, `prismstatistics-app.exe run`.

## 0.1.0 (teaching preview)

The first release for classes and research, on Windows. The installer and the program are code-signed.

### Data

- Opens CSV and TSV, .xlsx and .xlsm, .sav and .zsav, .dta, .sas7bdat (with value labels from a .sas7bcat catalog) and .jasp files, plus online spreadsheets through a shared link.
- Data View and Variable View, with labels, value labels, missing-value codes and measures.
- Paste from a spreadsheet, with a preview that flags values that don't fit.
- Undo and Redo (Ctrl+Z, Ctrl+Y) for up to 30 changes to the data, variables, case selection, scripts and the output. An undone change also leaves the project's record.
- Find a value (Ctrl+F) and go to a case or variable (Ctrl+G) in Data View.
- Data Health: finds numbers stored as text, likely missing-value codes, identifiers measured as scale, differing spellings and duplicate cases. Each fix is previewed before it is applied.
- Compute, Recode and Scale Score.
- Sort Cases, Rank Cases, Standardize (z-scores), Reverse Score, and Date and Time (date parts and the time between two dates, from text dates or other programs' date numbers). Each is checked against R, and the R script export repeats it.
- Select Cases, Split File and Weight Cases.
- Add Cases, Add Variables, Aggregate and Restructure.

### Analyses

77 analyses, each checked against R. The full list is in `docs/statistics-checklist.md` and the evidence in `docs/validation-report.md`.

- Descriptive statistics and crosstabs.
- t tests and ANOVA, including robust trimmed-mean tests.
- Correlation and regression: linear, logistic, ordinal, multinomial, count, penalized, panel and dynamic panel.
- Mediation and moderation.
- Factor analysis and reliability.
- Agreement statistics and item response theory.
- Structural equation models (covariance-based, Bayesian, multilevel and PLS) with a visual model builder.
- Complex samples, time series and survival.
- Classification: ROC, latent class and profile analysis, decision trees, random forests and gradient boosting.
- Quality control charts and design of experiments.
- Meta-analysis (classical, multilevel and Bayesian).
- Permutation tests.
- Missing-data patterns and multiple imputation.
- Mixed models and GEE.
- The nonparametric tests.
- Power analysis.

### Output and writing

- APA tables and figures, with assumption checks and a method note on every result.
- A template APA paragraph on every result, plus an optional AI-written draft whose numbers are checked against the result.
- Results go out of date when a change to the data would change their numbers (an edited value the analysis used, a new missing-value code, a recode into the same variable), and can be run again with the same settings. A change the analysis does not use, such as a recode into a new variable, leaves them as they are.
- Report Builder.
- Export to .docx, HTML, tagged PDF (PDF/UA) and R script. A single figure can be saved as PNG or SVG, and a single table copied or saved as CSV.
- Scripts (Paste, Run all, a project's history as a script) and a batch runner (`prismstatistics-app.exe run`, the installed program file).
- Connection for AI assistants through the Model Context Protocol (MCP). Off by default.

### Reliability

- Saving checks the new file before it replaces the old one, and keeps the replaced version as `<name>.backup.pstat`.
- Unsaved work is copied every 30 seconds and offered for recovery after a crash.
- Long analyses show their progress and can be cancelled. A cancelled analysis adds nothing to the output.

### Settings

- Tools › Settings: text size (up to 130% for a projector), whether Data View opens browse-only and with value labels, and the confidence level new dialogs start with.

### Help

- A user guide and a help page for every dialog, opened from **Help**, the **?** button in each dialog, or **F1**.
- **Explain this result** under each result: what the analysis asks, what each of its numbers means here, the checks that need attention, and what the result can't show.
- Three example datasets (File › Open Example Data), simulated for teaching with full codebooks, and three worked examples in Help that use them.
- A glossary of the terms in the output (Help › Glossary).
- **Help me choose** (Ctrl+Shift+H): questions about the study's design that suggest an analysis, explain why it fits and name the alternatives, then open it with the chosen variables filled in.

### Security

From an independent review before release. A project, data file or script from someone else is treated as untrusted:

- R script export never copies a project's text in as code: formulas and Select Cases conditions are rebuilt from the engine's own reading of them, names and text are quoted, and anything else is left out with a note.
- Chart pictures in a project are rebuilt from the parts the program's own charts use, so they can't carry scripts, links or outside images; drawing reads no file, and oversized pictures are refused. Exported HTML has a strict content security policy.
- Network and device paths (`\\server\share`) are refused everywhere. A script lists the files it will write before it runs and replaces one only when you agree. An AI assistant can't replace files, and the data's own text reaches it marked as data.
- Uninstalling with **Delete the application data** ticked also removes the AI model and settings.
- Projects, workbooks, `.jasp` and `.zsav` files are checked against a 1 GB unpacked size; a project whose data don't add up is refused; an internal failure no longer stops the engine.
- CSV export keeps formula-like text as text.
- The statistics library is fetched from the public PrismQDA repository at a pinned commit, and release builds keep the build folders' paths out of the program.

### Known issues

- The .xlsx reader's XML library (quick-xml 0.38) has two denial-of-service advisories (RUSTSEC-2026-0194, -0195). It will be updated when the reader moves to a fixed version; workbooks are size-checked before reading meanwhile.
- A security advisory for the `glib` library (GitHub Dependabot alert 1) affects only Linux builds of the desktop shell. The Windows build doesn't include that library. It will be resolved when the Tauri framework moves to the fixed version.
