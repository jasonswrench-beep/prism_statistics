# Compatibility limits

What PrismStatistics reads and writes in each file format, which versions of each format, and what a file keeps or loses on the way. Nothing here is a guess: each line is what the readers and writers do, and the files they write are read back by R (haven and readxl) and compared value by value. When a file loses something, the message after opening or converting it says what, file by file.

The original file is never written to. Opening a file reads it into a project; saving writes the project (.pstat), and exporting or converting writes a new file.

This page is the import version and metadata matrix that decision D06 asks for before support is claimed. Its lines are
checked by these test suites (in `crates/prism-engine/tests`), each against R:

- **.sav, .dta and .sas7bdat values, labels and value labels**, a user-missing code and a missing range arriving as
  missing-value settings, and dates: `statfile_reference.rs` (haven), with the format catalog for .sas7bdat.
- **Extended missing values** in a .dta file (.a to .z, in several storage types, with a value label on one):
  `dta_extended_reference.rs` (haven).
- **Dates, dates with times and times** in every format: `dates_reference.rs`.
- **Text files**: encodings (UTF-8 with and without a byte-order mark, UTF-16, Windows-1252), separators, decimal
  marks and date orders in the import preview: `preview_reference.rs`.
- **Writing and reading back** every format PrismStatistics writes, including long text, names a format can't take,
  extreme numbers and dates at each format's edges: `convert_reference.rs` and `convert_edges.rs` (haven, readxl).
- **.jasp data**: `jasp_import.rs`, and the product owner's library of 118 .jasp files.

A version not listed below isn't claimed. A file in an unlisted version may still open; if it does, check it before
relying on it.

## Opening files

| Format | Versions read | Kept | Not kept |
|---|---|---|---|
| .csv, tab-separated text (.tsv, .tab), .txt | UTF-8 (with or without a byte-order mark), UTF-16 with a byte-order mark; any other text is read as Windows-1252 (Western European), and the opening message says so. A .csv file is comma-separated, or semicolon-separated when its first line has semicolons and no comma; a .txt file takes the separator its first line uses most. The import preview shows the file first and lets you choose the encoding, separator, decimal and thousands marks, the names row, lines to leave out and the date order | Names (repaired where they aren't valid names, and listed); numbers; text; ISO dates, dates with times and clock times (2026-01-05, 2026-01-05T14:30:00, 14:30:00) as date variables; in a semicolon-separated .csv file, decimal commas (3,25) as numbers | Labels, measures, value labels and missing codes (the format has none), except from Prism Codebook: its clean .csv file has a dictionary beside it (`clean.dictionary.json` for `clean.csv`), and with it each variable comes in as the dictionary says, identifiers as text (0007 keeps its zeros), text with its spaces, and labels, measures, value labels and numeric missing codes and ranges kept; a cell holding a missing code of a text variable is made empty, so it counts as missing, and the message names the codes and counts the cells. Dates written any other way (5/1/2026) open as text unless the preview is told their order (day, month or year first, with four-digit years); **Transform › Date and Time…** also makes date variables of them. A row with more fields than the header loses the extra fields, and the message counts such rows |
| Workbook (.xlsx, .xlsm) | Any sheet, chosen when the workbook has several | Names, numbers, text, workbook dates and times as date variables | Formulas (their last calculated values are read), formatting, and the *Variables* sheet PrismStatistics writes: labels, measures, value labels and missing codes need setting again. A workbook Prism Codebook wrote (a *Data* sheet and its *Variables* and *Value labels* sheets) opens at *Data* without asking, read as its *Variables* sheet says, as for its .csv file with the dictionary. Fully empty rows are left out, and the message counts them. .xls and .ods workbooks don't open: save them as .xlsx |
| .sav, .zsav | Uncompressed, bytecode-compressed and zlib-compressed (.zsav) files | Names, labels, measures, value labels, missing codes and missing ranges, dates, dates with times and times, long text; roles, units and notes PrismStatistics wrote (attributes), and the format's Target role as an outcome | Value labels on text variables (the message names them). Missing codes on text variables: cells holding one are made empty, and the message names the codes and counts the cells |
| .dta | Formats 102 to 119 (the reader's range); checked on formats 118 and 119 | Names, labels, value labels, dates (%td) and dates with times (%tc), long text (strL) | Extended missing values (.a to .z) become plain empty cells, counted in the message, and value labels on them are left out, except in a file Prism Codebook wrote: its `prismcodebook_missing` characteristic says which declared missing code each letter stands for, so those cells come back as the codes, declared missing and labelled; the format has no measures, so numbers are measured as scale and text as nominal. Trailing spaces in short text are trimmed by R's reader, though the file keeps them |
| .sas7bdat | Uncompressed, RLE- and CHAR-compressed files, in UTF-8 or Windows-1252 | Names, labels, dates and times; value labels from the format catalog (.sas7bcat) beside the file, or chosen with **File › Import › Value labels from a format catalog** | Value labels when there is no catalog |
| .jasp | Files saved by version 0.17 and later | The data: names, column titles as labels, value labels, measures | The analyses and their results. A file from before 0.17 is refused with a message: save it again in a current version, or export its data as .csv |
| .json | xAPI statements, as a learning record store exports them | One case per statement | Any other JSON is refused |
| Online spreadsheet | A sheet shared as "anyone with the link", downloaded once as a workbook | As for a workbook | A sheet that needs a sign-in doesn't open |
| Project (.pstat) | Format 1 (PSTAT-1), from any version of PrismStatistics and from the other programs that write it | Everything | A project from a newer version of PrismStatistics is refused with a message rather than opened and damaged |

## Saving, exporting and converting

**File › Export** writes the open data, and **File › Convert Files** converts files without opening them.

| Format | Written as | Kept | Not kept |
|---|---|---|---|
| Project (.pstat) | Format 1 (PSTAT-1) | Everything: the data, the operation record, the results, the process record and the data versions results still need | — |
| .sav, .zsav | Uncompressed .sav; zlib-compressed .zsav | Names, labels, measures, value labels, missing codes, dates; roles (outcome as Target, predictor and factor as Input, the rest as None) and roles, units and notes as variable attributes | More missing codes than the format holds: three codes, or one range and one code |
| .dta | Format 118 | Names (letters, digits and _, 32 characters; changed where needed, and listed), labels (80 characters), value labels on whole-number codes, dates, text of any length. Missing codes become extended missing values (.a, .b, …) with their labels, so they stay missing | Measures; roles, units and notes; value labels on text variables or on codes that aren't whole numbers; numbers above 8.988e307; a span of time becomes a clock time on 1 January 1960 |
| Workbook (.xlsx) | The data on one sheet, and a *Variables* sheet listing each variable's label, measure, value labels and missing codes | Names, values, dates as workbook dates | A workbook counts dates from 1 March 1900 to 9999 only, so a date column with an earlier date, or a span column with a negative span, is written as ISO text. Programs reading the workbook usually leave out blank cases at the end |
| .csv, tab-separated text | UTF-8, comma- or tab-separated, dates as ISO text | Names and values; dates (they open as dates again) | Labels, measures, value labels and missing codes: the codes are written as values |
| .sas7bdat | Not written | — | Its layout isn't published, and a file written from a guess at it could be misread without warning. Convert to .xlsx or .csv for a program that reads .sas7bdat files |

A .sav file holds dates and times to the microsecond; a finer fraction of a second is rounded.

## Where to read more

- **Convert Files** in the help lists the same limits beside the dialog.
- **Switching from another program** says what carries over from other programs: data yes, analyses inside their project files no.
- The validation report (published with each release) lists every comparison with R, including the file-conversion suites.

## Accessibility findings so far

- **PDF export** is PDF/UA-1, typeset by Typst, whose exporter refuses to write a file that fails PDF/UA-1. Checked: the structure tree (headings, tables with header cells, lists, paragraphs), the document's language and title, and embedded fonts.
- **Keyboard:** the menus, dialogs, Data View and Output have been driven with real key presses in a browser during development (the interface served by `prism serve`), not yet by a committed test.
- **One case at a time:** Data View's **One case at a time** shows a case as a plain table of variable, value and whether the value is missing (empty, or a missing-value code), with the case number announced as it changes. It is there for screen readers, which don't follow a large grid well; it has not yet been tried with one.
- **High contrast:** with a Windows contrast theme (forced colours) the system's colours replace the program's, and borders, outlines and underlines show what colour alone showed (the selected cell, the focus, out-of-date marks, user-missing values). Charts keep their own colours on white. Written to the CSS standard; not yet checked with a contrast theme switched on.
- **Not yet checked:** an independent PDF validator, a pass with a screen reader, a session with a physical keyboard only, and the installed program (rather than the served interface). These are part of the accessibility review before the spring 2027 release; until the screen-reader pass is done, nothing here claims that the program works with one.
