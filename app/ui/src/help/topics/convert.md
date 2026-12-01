# Convert Files

Converts data files and projects from one format to another without opening them, one file or many at once. The data you have open is not changed.

## When to use it
- Turning .sav, .dta, .sas7bdat, workbook, text or .jasp files into PrismStatistics projects (.pstat), for example a folder of course datasets.
- Giving a colleague a project's data in the format their program reads: .sav, .zsav, .dta, a workbook (.xlsx), or .csv or tab-separated text.
- For the data you have open, **File › Export** writes the same formats.

## How to run it
Choose **File › Convert Files**. Use **Add files** to choose one or more files (in a browser, type their paths, one to a line). Choose what to **Convert to**. Each new file is written beside its original under the same name with the new extension, unless you choose a **Folder for the new files**. A file that already exists is left alone unless you tick **Replace files that already exist**. Choose **Convert**. The original is never replaced, even when the new name differs from it only in capitals (DATA.SAV to DATA.sav).

From the command line: `prism convert first.sav second.dta --to pstat --out D:\Projects` (`--replace` to replace files that exist).

## What each format keeps
| Format | Keeps | Doesn't keep |
|---|---|---|
| Project (.pstat) | Everything: names, labels, measures, value labels, missing codes, dates; a project converted to a project keeps its results | — |
| .sav, .zsav | Names, labels, measures, value labels, missing codes (up to three codes, or one range and one code), dates | More missing codes than that |
| .dta | Names (changed where the format needs: letters, digits and _, 32 characters), labels (80 characters), value labels on whole-number codes, dates, text of any length. Missing codes become extended missing values (.a, .b, …) so they stay missing, with their labels | Measures; value labels on text variables; numbers above 8.988e307; a span of time becomes a clock time on 1 January 1960 |
| Workbook (.xlsx) | Names and values, dates as workbook dates; a second sheet, *Variables*, lists labels, measures, value labels and missing codes | Opening the workbook again reads only the data, so the labels need setting again; a date column with a date before 1 March 1900, or a span column with a negative span, is written as text; blank cases at the end are usually left out by programs reading the workbook |
| .csv, tab-separated text | Names and values; dates as ISO text (2026-01-05), which open as dates again | Labels, measures, value labels, missing codes (the codes are written as values) |

After each conversion the dialog lists what the new file didn't keep, file by file.

A .sas7bdat file can be read but not written: its layout isn't published, and a file written from a guess at it could be misread without warning. For a program that works with .sas7bdat files, convert to .xlsx or .csv.

A .csv or tab-separated file holds the values exactly as they are, including text that starts with =, +, - or @. A spreadsheet program may treat such a cell as a formula when it opens the file, so if a file came from someone else, open it in a spreadsheet with care, or convert to .xlsx, whose cells are written as plain text and values.

## Checked against
The .dta and workbook files are read by R (haven and readxl) and compared, variable by variable, with R's reading of the original .sav files: values, value labels and labels. So are files of awkward data: no cases, empty columns, names a format can't take, text at and past the .dta limits, and extreme numbers and dates.
