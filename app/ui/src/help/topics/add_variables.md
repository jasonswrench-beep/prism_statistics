# Add Variables

Merges another data file's variables into the open data, matching cases on one or more key variables that both files share, such as a participant ID.

## When to use it
- Measures for the same people are in separate files (a survey file and a lab file, or wave 1 and wave 2 kept side by side).
- One-to-many merges: adding household variables to every person in the household.
- To stack files with the same variables for different people, use **Add Cases**.

## How to run it
Choose **Data › Merge Files › Add Variables**. Choose **The other data file** (.csv, .xlsx, .sav, .dta, .sas7bdat or .jasp). Tick one or more **Key variables (in both files)**: the dialog offers the names the files share. Choose **Merge**.

## Before merging
As soon as the keys are ticked, the dialog shows what the merge would do, before anything changes:
- how many cases here have a match in the other file, and the IDs of those that don't, in each file (the first 25, with how many more), and how many have no ID at all;
- the IDs that repeat in each file, with how many times;
- how many cases the merged data would have with the **Cases to keep** chosen, and the variables it would add (and rename, when a name is taken).

When IDs repeat in both files the cases can't be matched one to one, and **Merge** stays off until the IDs are unique in one of them. This is the place to check a case table from a qualitative project against survey data: an ID typed differently in one file shows up here as unmatched in both.

A key may repeat in one file (one-to-many or many-to-one) but not in both. A case whose key is missing matches nothing.

## Options
- **Cases to keep**:
  - **Every case in this file** (default): unmatched cases get missing values for the new variables.
  - **Only cases with a match**.
  - **Every case in both files**: the other file's unmatched cases are added too.
- **Paste**: adds the merge to the script without making it. The dialog knows only the other file's name, so the script names it by that and a comment asks for its full path.

## What you get
The other file's variables are added to the matching cases. When one file has a key several times, its matching cases each receive the other file's values. A variable whose name clashes with one already open gets the suffix `_2`. Variables keep their labels, value labels, measure and missing-value codes.

The change is recorded like any other, so results that used the old data are marked out of date. Save the project first if you may need the data as they were.

## Checked against
Base R: left, inner, all-cases and one-to-many merges match the datasets computed independently in R (with match).
