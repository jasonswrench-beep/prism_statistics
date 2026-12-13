# Working with data

## Opening, typing and pasting data

- **File › Open data…** (Ctrl+O) opens a data file. A text file (.csv, .tsv, .txt) is shown in the **import preview** first: its first lines as they are in the file, and beside them the variables and first cases as they will be read. The encoding, the delimiter, the decimal mark, the mark between thousands (1,234.5 or 1.234,5), whether the first row holds the names, lines to leave out before it (a title or notes), and how dates are written (2026-01-05, 05/01/2026, 01/05/2026 or 2026/01/05, or kept as text) are detected, and each can be changed; the preview follows every change. A year needs four digits, since 05/01/26 could be either century. The settings are kept with the import, and the R script reads the file the same way.
- **File › New Dataset** (Ctrl+N) starts with no variables and no cases, ready for typing. **Add variable…** (in Data View and Variable View) adds a numeric or text variable; then type each case in the last row, marked **+**. Enter moves to the next variable, and after the last one to a new case. Every value typed is recorded like any other edit, and the R script enters the same data again.
- **File › New Dataset from Clipboard…** takes cells copied from a spreadsheet or a text file, with the names in the first row, and shows them in the same preview before they open. Pasted data have no file behind them, so save the project, or keep a copy with **File › Export › Data**.

## Data View

Each row is a case (a person, a school, a day) and each column is a variable.

Data View opens **browse-only**, so a stray keystroke can't change your data. Turn **Browse only** off to edit: double-click a cell (or select it and press Enter or F2, or just start typing), type, and press Enter. The change is recorded like any other operation, so results that used the old value are marked out of date. **Tools › Settings** sets whether Data View opens browse-only and whether it shows value labels. Numbers show at most four decimals (4.1667); the full value is in the cell's tooltip and in the cell when you edit it, and analyses always use it. Text too long for its column shows whole in the tooltip.

You can paste a block of cells copied from a spreadsheet. PrismStatistics shows a preview first and flags any value that doesn't fit its variable, such as text in a numeric column. It asks before adding new cases.

**Selecting a range.** Drag across cells, or click one and Shift+click another, to select a block; with Browse only off, Shift+arrow keys extend it too. **Ctrl+C** copies the block as tab-separated text, as shown (codes, or labels with **Show value labels** on), ready to paste into a spreadsheet. With Browse only off, **Delete** empties the block (the cells become missing), after the same preview a paste gets. Esc clears the selection.

**One case at a time.** **One case at a time** shows a single case as a form: each variable with its label, its value (with the value label), and whether it is missing and how (an empty cell, or a missing-value code). **Previous case**, **Next case** and **Case** move between cases, and the case number is announced as it changes. With **Browse only** off, the values can be edited there. It reads well with a screen reader; **Tools › Settings** can make Data View start this way.

**Freezing columns.** **Freeze** keeps the first columns in view while you scroll right. It starts on the identifier: the leading variables whose role is ID in Variable View, or else a first variable measured as nominal and named like an identifier (id, case_id, StudentID).

## Finding a value or a case

- **Edit › Find…** (Ctrl+F) looks for a value in every variable or in one. Numbers match as Data View shows them, and missing-value codes are found too. With **Show value labels** on, a label such as "Agree" matches its code. Tick **Whole cell** to match only whole values (so 1 doesn't find 10). The arrows step through the matches, and the cell is outlined in amber.
- **Edit › Replace…** (Ctrl+H) adds **Replace with** to the find bar. **Replace** changes the cell found and moves to the next; **Replace all…** lists every cell it would change first. In a text variable the matching part is replaced wherever it appears, ignoring capitals (or the whole cell, with **Whole cell** ticked). In a numeric or date variable only a whole value is replaced, so replacing 9 leaves 99 alone, and the new value must be a number or a date; cells it can't take are listed and left as they are. An empty **Replace with** makes the cells missing. A replacement is recorded and undone in one step, and the R script repeats it cell by cell.
- **Edit › Go to Case or Variable…** (Ctrl+G) jumps to a case number, a variable, or both.

## Undoing a change

**Edit › Undo** (Ctrl+Z) takes back the last change, and the menu names it, such as **Undo Recode**. **Edit › Redo** (Ctrl+Y) puts it back. Up to 30 changes can be undone. This covers:

- editing, pasting, replacing and emptying cells, and cases typed after the last one
- adding a variable, and changes in Variable View (renaming, deleting and changing a type included)
- deleting cases
- Data Health fixes
- Compute, Recode and Scale Score
- the Data menu's commands
- Select, Split and Weight Cases
- saving regression values as variables
- running a script
- clearing the output

An undone change is also taken out of the project's record, so the history and any script made from it never repeat it. Results you ran after the change stay in the output. If their numbers depend on the change, they are marked **Out of date**. Undoing a script also removes the results the script made.

Running an analysis only adds a result, so it isn't on the list. To keep a result out of your report, leave it out in the Report Builder. Opening other data or another project starts the list again. In a text box, Ctrl+Z and Ctrl+Y undo your typing as usual.

## Variable View

Variable View has one row per variable, with its name, label, type, measure, value labels, missing-value codes, role, units and notes.

- **Name**: type a new name and press Enter to rename the variable (a letter first, then letters, digits or underscores; no two names alike, ignoring case). Results already made keep the name they were made with.
- **Type**: Numeric or Text. Numbers become text as they are written (dates as 2026-01-05); text becomes numbers where it reads as one, and the message says how many values could not be read and are now empty. Value labels and missing codes don't go with the change; **Edit › Undo** puts everything back.
- **Delete** (click it twice) removes the variable and its values.
- A variable that **Select Cases**, **Split File** or **Weight Cases** uses can't be renamed, retyped or deleted until that setting changes.
- To delete cases, turn off **Browse only** in Data View, select cells in the rows to remove, and click **Delete cases** twice.

- **Measure** decides how a variable is offered in dialogs. Nominal and ordinal variables can define groups. Scale variables are measured quantities. A text or workbook file opens with numbers as scale and text as nominal, except that a column of identifiers (a different whole number for nearly every case) opens as nominal. A few codes, such as 0 and 1 or 1 to 5, could be categories, a rating or a count, so they open as scale; the message after opening names them, and **Data Health** offers to make two codes nominal and a few codes ordinal. Check the measures before you analyze: decision trees, forests and boosting classify an outcome that isn't scale.
- **Dates** from .sav, .dta, .sas7bdat and .xlsx files are date variables: Date, Date and time, or Time under Type. They are shown as 2026-01-05, 2026-01-05T14:30:00 and 14:30:00, can be typed as 2026-01-05, 2026-01-05 14:30 and 14:30, sort in order, and are numbers underneath (days since 1970-01-01 for a date, seconds for the others), so one date minus another is a number of days. Frequencies, descriptive statistics, histograms, box plots and scatterplots show dates; other analyses use the numbers and say so in the method note. In Compute Variable and Select Cases, write `visit >= "2026-01-05"` or `date("2026-01-05")`. A .csv or tab-separated column of ISO dates (2026-01-05, 2026-01-05T14:30:00 or 14:30:00, as PrismStatistics writes them) opens as a date variable, and the opening message names it; dates written any other way (5/1/2026) open as text, and **Transform › Date and Time…** makes a date variable of them. Text files in UTF-8 or UTF-16 open as they are, and others are read as Windows-1252, with a note; a .csv file separated by semicolons is read that way, with decimal commas (3,25) as numbers. **Compatibility limits** lists what every format keeps.
- **Value labels** name codes (1 = "Agree"). Results show the labels.
- **Role** says what a variable is for: outcome, predictor, factor (groups), ID, weight, cluster, time or unused. It is only a hint. A dialog opened from the menu starts with outcomes as its dependent variables, predictors as covariates, factors as grouping variables and so on, where the box takes them, and says so; change anything before you run. Roles never choose an analysis or change one, and a result reopened with **Settings…** keeps its own variables. Variables with the role ID are frozen at the left of Data View.
- **Units** ("cm", "minutes") and **Notes** (how it was collected, a caution, a source) are for you and your readers. A project keeps roles, units and notes, and so does a .sav file (roles as its own roles, where they match, and all three as variable attributes); a .dta file, a workbook and text files don't, and the conversion notes say so.
- **Missing values** are codes that mean "no answer" (−99, 999). Every analysis leaves them out.

## Cleaning and reshaping

- **Data › Data Health…** finds problems such as numbers stored as text, likely missing-value codes, outliers, identifiers measured as scale, spellings that differ only in case or spaces, and duplicate cases. You see a preview before any fix is applied, and nothing is removed or merged unless you choose it.
- **Transform › Compute Variable…, Recode… and Scale Score…** make new variables.
- **Transform › Reverse Score…** reverses items worded the other way round, **Rank Cases…** turns values into ranks, **Standardize (z-scores)…** makes z-scores, and **Date and Time…** makes years, months, weekdays or ages from dates stored as text or as other programs' date numbers.
- **Data › Sort Cases…** puts the cases in order of one or more variables.
- **Data › Merge Files › Add Cases…** appends another file's cases. **Add Variables…** joins another file's variables by a key.
- **Data › Aggregate…** summarizes cases into groups.
- **Data › Restructure…** turns wide data long, or long data wide.

## Choosing the cases an analysis uses

- **Data › Select Cases…** keeps only the cases that meet a condition.
- **Data › Split File…** repeats each analysis for every group.
- **Data › Weight Cases…** weights cases by a variable (frequency weights).

These settings show as chips above the output. Each analysis records the settings it ran with, so earlier results keep theirs.

## Results that are out of date

Results remember the data they were made from. Sometimes the data change afterwards, for example through an edited cell or a new missing-value code. PrismStatistics runs each result again in the background, and a result is marked **Out of date** only when its numbers would now be different. A change the analysis does not use leaves it as it is: editing a variable it doesn't include, or recoding into a new variable, which keeps the old one unchanged. An analysis that takes more than a second (a random forest, or a bootstrap with many resamples) isn't run again just to check: any change to the values it uses marks it **Out of date** straight away, so editing a cell never waits for it. The **Run again** button repeats the analysis with the same settings.

A result can also be out of date after an update, when a newer version of PrismStatistics computes that analysis differently, for example after a correction. The changelog says which analyses changed. A statistic a newer version only adds doesn't make a result out of date; running it again adds the statistic.
