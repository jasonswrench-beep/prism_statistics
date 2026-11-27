# Changelog

## Unreleased

### Security

- **R script export:** a project file edited by hand could put R commands into the exported script through the `model` or `effect` setting of a panel or dynamic panel analysis, or through a structural equation model's defined parameters and constraints, which lavaan runs as R code. Those settings are now taken only from PrismStatistics's own lists, and a structural equation model is written again from what PrismStatistics read, one term to a line, with nothing copied from the project's text; one that holds anything but plain names, labels, numbers, and sqrt, exp, log or abs is left out with a comment saying so. Invariance steps come from a fixed list. A defined parameter nested or long beyond any real use is refused instead of stopping the program.
- **Updates:** an installer is fetched only from the announced version's own release page, and its signature must name that version, so an announcement can't pass off another signed file as a newer version. The same holds for Return to the previous version.
- The URL library is updated (2.5.9) for a published advisory.

### Statistics

- **System GMM:** dynamic panel models can now be estimated by system GMM (Blundell and Bond) as well as difference GMM. System GMM adds the level equation, instrumented by lagged differences of the outcome, and helps when the outcome is very persistent. It gives the same estimates, robust standard errors, Sargan, autocorrelation and Wald tests as R's plm, and the R script export writes the matching call. Settings plm can't fit correctly with the level equation (three or more lags, or instruments from lag 4 on) are refused with a message.
- **LOOIC for Bayesian SEM:** Bayesian structural equation models report LOOIC (leave-one-out cross-validation by Pareto-smoothed importance sampling) with its standard error and effective number of parameters, computed as R's loo package does for blavaan. A check flags cases whose Pareto k is too high for the leave-one-out estimate to be trusted, and the paragraph reports LOOIC beside DIC and WAIC.
- **Robust fit indices with missing data:** with missing values and robust maximum likelihood (MLR), the robust CFI, TLI and RMSEA (with its 90% interval and p value) are the FIML-corrected ones of Zhang and Savalei (2020), matching lavaan, reported beside the scaled ones. Robust fits with complete data also report the p value of the robust RMSEA.

### Converting files

- **File › Convert Files** converts data files without opening them, one or many at once: any file PrismStatistics opens (.sav, .zsav, .dta, .sas7bdat, .xlsx, .csv, tab-separated, .jasp) to a project (.pstat), and a project or any of those files to .sav, .zsav, .dta, a workbook (.xlsx), .csv or tab-separated text. Each new file goes beside its original or into a chosen folder; an existing file is replaced only when you say so. After each file the dialog lists what the new format couldn't keep. The same works from a terminal: `prism convert a.sav b.dta --to pstat`.
- **File › Export** writes the open data as .dta, as a workbook and as tab-separated text, besides .csv and .sav.
- A .dta file keeps names (changed where the format needs it), labels, value labels on whole-number codes, dates and long text; missing-value codes become extended missing values (.a, .b, …), so they stay missing. A workbook has the data on one sheet and each variable's label, measure, value labels and missing codes on a second sheet. Both are read back by R (haven and readxl) and compared, variable by variable, with R's reading of the original .sav files.
- A .sas7bdat file can be read but not written: its layout isn't published.
- Awkward data are tested in every format and read back by R: no cases, empty columns, names a format can't take (str10, if), text at and past the .dta limits, extreme numbers and dates at the edges of what each format counts. A label on a missing-value code is kept in a .dta file, on the extended missing value the code became. In a workbook, a date column with a date before 1 March 1900, or a span column with a negative span, is written whole as text, so it doesn't read as a mix of dates and serial numbers. The notes say when the last cases are blank, since workbook readers leave such rows out.

### Process record

- **The Record screen** keeps a process record: the student's research question, why each analysis was chosen, their review of its checks, their interpretation and a reflection, in order with what PrismStatistics did, each entry marked as the student's, the instructor's or the program's. It is saved in the project and exports as .docx, HTML or PDF with each result in place.
- **Hide each template paragraph until its interpretation has been written** lets a student write their own interpretation before seeing the generated one. The numbers are always shown.
- **File › Open for Review** opens a copy of a submitted project: the instructor's comments are marked as theirs, saving over the submitted file is refused, and **Check the numbers** runs every analysis again and says, result by result, whether it gives the same numbers.
- Opening an analysis from **Help me choose** adds the questions asked, the answers given and the version of its rules to the record.

### Help

- **Switching from another program**: short guides for people coming from a menu-driven program (.sav files), a command-driven program (.dta files), R and R Commander, JASP or jamovi, and PSPP.
- **Defaults compared**: the settings to match when a number should agree with another program's, with R's defaults beside PrismStatistics's.

### Dates

- **Dates from .sav, .dta, .sas7bdat and .xlsx files are date variables** (Date, Date and time, or Time under Type in Variable View); they used to arrive as text. They sort in order, can be subtracted, grouped and charted, and are shown as 2026-01-05, 2026-01-05T14:30:00 and 14:30:00 (a space does for the T when typing, and the seconds can be left out). Checked against R's own dates and haven's reading of the same files, before 1970 and before 1900 included.
- Frequencies, descriptive statistics, histograms, box plots and scatterplots show dates, with dates on the axes. Any other analysis uses the numbers underneath (days since 1970-01-01, or seconds) and says so in its method note.
- Compute Variable and Select Cases take dates: `visit >= "2026-01-05"`, `date("2026-01-05")`, `datetime("2026-01-05 14:30")`, `time("14:30")`. A date compared as plain text is refused, since it would give wrong answers.
- Transform › Date and Time… reads a date variable without asking how it is stored, and can make a date variable from text.
- File › Export writes dates as ISO text in a .csv file and as real dates in a .sav file.
- A span of time over 24 hours keeps its hours (27:46:40); it used to lose its whole days. A .sas7bdat date whose format has its width (DATE9.) is read as a date.
- A project file holds a date variable as the same text as before, with its kind beside it, so earlier versions and the suite's other tools still open it and see the dates as text. A project saved by an earlier version keeps its dates as text.

### Measures

- The message after opening a text or workbook file names the identifiers measured as nominal, and the variables measured as scale that hold only a few codes (0 and 1, or 1 to 5).
- Data Health lists those variables and offers, with one click and a preview, to make two codes nominal and a few codes ordinal. They aren't changed on opening: a measure other than scale makes decision trees, forests and boosting classify an outcome, and changes the estimator Confirmatory Factor Analysis starts with.

### Privacy

- The assistant setup hides the account name in the program's path on screen. Copy still copies the whole setting, and the whole path can be shown.

### Fixes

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
