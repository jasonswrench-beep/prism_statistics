# Switching from another program

Short guides for people who already analyze data in another program. Each one walks through the same steps: opening your data, checking your variables, finding a procedure, changing an option, reading the output, exporting a report and running your work again. **Defaults compared** (the next chapter) lists the settings to match when your numbers should agree with another program's.

## What carries over, and what doesn't

| | |
|---|---|
| **Your data** | Yes. .sav, .zsav, .dta, .sas7bdat (with its .sas7bcat catalog), .xlsx, .csv and tab-separated files open with their names, labels, value labels, missing-value codes and dates. The message after opening says anything that couldn't be kept. **File › Convert Files** converts many files at once, to projects or back. |
| **The way of working** | Mostly. Data View and Variable View, menus of analyses, dialogs with Run and Paste, and an output screen. |
| **The numbers** | Yes, once the settings match. Every analysis is checked against R; see **Defaults compared**. |
| **Your projects and output files** | Partly. The data inside a .jasp file opens; its analyses don't. Output files and saved results from other programs don't open. |
| **Your scripts** | No. PrismStatistics has its own short script language (the **Script** screen), and can write an R script of your analyses. |

## From a menu-driven program (.sav files)

If you use a program with a data editor, menus of procedures and a separate output window, most of PrismStatistics will look familiar.

1. **Open your data.** **File › Open data** (Ctrl+O) and choose the .sav or .zsav file. User-missing codes, value labels, variable labels, measures and dates are kept. The message after opening lists anything that wasn't.
2. **Check your variables.** The **Data** screen has **Data View** and **Variable View**, as you'd expect. Variable View has Name, Type, Label, Values, Missing and Measure. User-missing codes stay separate from empty cells.
3. **Find a procedure.** The **Analyze** menu has the families you know: Descriptive Statistics, Compare Means, Correlate, Regression, Nonparametric Tests, Scale and more. **Help me choose** (Ctrl+Shift+H) asks about your design if you aren't sure which one.
4. **Change an option.** The independent-samples t test uses Welch's test unless you choose Student's (equal variances). Two-way ANOVA uses Type III sums of squares. Many programs print both t-test rows; PrismStatistics prints the one you chose and says which.
5. **Read the output.** Each result has its tables and figures, the checks of its assumptions, an APA paragraph and a method note. **Reopen** brings back the dialog with the same settings.
6. **Export a report.** **File › Export** writes the output as a .docx, HTML or accessible PDF report. **Data as .sav** writes the data back for your colleagues.
7. **Run it again.** **Paste** in any dialog puts the analysis on the **Script** screen instead of running it. A saved project keeps every step, so results can be run again when the data change.

**Things that work differently here:** Select Cases, Split File and Weight Cases are on the **Data** menu, and while they're on they are shown in the bar at the bottom of the window. Only frequency weights are supported. The Paste button writes PrismStatistics's own command, not your old program's syntax.

## From a command-driven program (.dta files)

If you type commands into a results window and keep your work in script files, PrismStatistics works through menus and dialogs instead. Every step is still recorded and can be run again.

1. **Open your data.** **File › Open data** and choose the .dta file. Value labels, variable labels, dates (%td and %tc) and long text are kept. Extended missing values (.a to .z) open as empty cells, and the message after opening says how many there were.
2. **Check your variables.** **Variable View** lists each variable's label, value labels, missing codes and measure. A measure (nominal, ordinal, scale) tells analyses how to treat a variable; .dta files don't have one, so check it for categorical variables. **Data › Data Health** suggests measures for variables with only a few codes.
3. **Find a procedure.** The **Analyze** menu, or **Help me choose**. There is no command line.
4. **Change an option.** Each dialog has its options, with the defaults set to the usual practice; see **Defaults compared**.
5. **Read the output.** Results appear as formatted tables on the **Output** screen rather than as text in a log.
6. **Export a report.** **File › Export** writes a .docx, HTML or PDF report. **Data as .dta** writes the data back, keeping labels and dates.
7. **Run it again.** The **Script** screen holds a script of your work. **Add the project's history** turns everything done so far into one, and `run` runs a saved script from a terminal (see **Scripts and reproducibility**).

**Things that work differently here:** a missing value is never larger than any number. A formula with a missing value gives a missing result, and a comparison such as `age > 60` is missing, not true, for a case with no age. Conditions such as `by`, `if` and `in` become Split File and Select Cases, which are recorded and can be turned off.

## From R or R Commander

1. **Open your data.** PrismStatistics reads .csv, .xlsx, .sav, .dta and .sas7bdat files, not .RData or .rds. In R, `write.csv()` or `haven::write_sav()` gives a file it opens.
2. **Check your variables.** Factors become numeric codes with value labels. The measure (nominal or ordinal) takes the place of `factor()` and `ordered()`.
3. **Find a procedure.** The **Analyze** menu works like R Commander's Statistics menu. Each result's method note names the R function it matches, such as `t.test`, `car::Anova` or `lavaan::sem`.
4. **Change an option.** The reference category of a categorical predictor is chosen by its code in the dialog and named in the output; R's first factor level is the lowest code here too.
5. **Read the output.** Tables are formatted in APA style, with the checks and a paragraph beside them.
6. **Export a report.** **File › Export › R script…** writes an R script that repeats your analyses with the packages each method note names, so you can check every number in R.
7. **Run it again.** The **Script** screen and the `run` command do the work of an R script inside PrismStatistics.

**Things that work differently here:** PrismStatistics never runs R. The R script is something it writes for you to run. Analyses use complete cases for the variables they need and say how many were left out, so you don't set `na.rm` or `use=`.

## From JASP or jamovi

1. **Open your data.** A .jasp file opens with its data; its analyses don't come with it. Run them again here, using the steps below. jamovi users can save their data as .csv or .sav first.
2. **Check your variables.** Variable View holds what JASP's and jamovi's variable settings hold: the name, label, measure and value labels.
3. **Find a procedure.** The **Analyze** menu has the same kinds of analyses, and many more: SEM, meta-analysis, item response theory, mixed models and others.
4. **Change an option.** **Results don't change while you change options.** You choose **Run**, and each run is a result of its own. This keeps every result reproducible. To change a result, choose **Reopen**, change the settings and run it again.
5. **Read the output.** Each result has its tables, checks, an APA paragraph and a method note. **Explain this result** reads a result in plain language.
6. **Export a report.** **Report** arranges results, headings and your own text; **File › Export** writes it as .docx, HTML or PDF.
7. **Run it again.** A saved project keeps its results, and results whose numbers would now be different are marked out of date, with **Run again**.

**Things that work differently here:** the independent-samples t test uses Welch's test unless you choose Student's, and its effect size is Hedges' g with the pooled SD. Check **Defaults compared** before comparing numbers.

## From PSPP

PSPP users will find the same Data View, Variable View, dialogs and Paste.

1. **Open your data.** .sav files open with their labels, missing codes and measures.
2. **Check your variables.** Variable View works as in PSPP.
3. **Find a procedure.** The Analyze menu, with many analyses PSPP doesn't have (mixed models, SEM, Bayesian tests and others).
4. **Change an option.** See **Defaults compared**: the percentile definition and the t-test rows are where the numbers most often differ.
5. **Read the output.** Each result adds checks, an APA paragraph and a method note to the tables.
6. **Export a report.** .docx, HTML or PDF, and the data as .sav.
7. **Run it again.** **Paste** writes PrismStatistics's own command to the **Script** screen. PSPP syntax doesn't run here.

## Shortcuts

Ctrl+O opens data, Ctrl+S saves the project, Ctrl+Z and Ctrl+Y undo and redo, Ctrl+F finds a value, F1 opens help for the dialog in front, and Ctrl+Shift+H opens Help me choose. **Keyboard shortcuts** lists them all.
