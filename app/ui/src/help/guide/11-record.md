# The process record

The **Record** screen keeps a record of the work done in a project, in order: what PrismStatistics did (opening the data, each change, each analysis) and what the student wrote about it. Each entry is marked as PrismStatistics's, the student's or the instructor's, so text the program generated is never mistaken for the student's own. An R run (**Tools › Run R Code**) shows its code under **R code**, so a reader can see exactly what was run.

## For students

Write in the record as you work:

- **Research question**: before you start, what you want to find out.
- **Prediction**: before you run an analysis, what you expect it to show and in which direction ("the active-learning group will score higher"), so you can compare it with what you find.
- **Why this analysis**: for each result, why it fits your question and your data.
- **Review of the checks**: what the result's checks say, and whether they matter here.
- **Interpretation**: what the result means, in your own words.
- **Reflection**: at the end, what you learned and what you would do differently.

Choose the result an entry is about under **About**. Your entries can be edited or deleted; an edited one is marked *revised*. When you open an analysis from **Help me choose**, the questions it asked, your answers and the version of its rules are added to the record by PrismStatistics.

**Hide each template paragraph until its interpretation has been written here** keeps a result's template paragraph hidden until you have written your own interpretation of that result. The numbers are always shown.

**Interpretation practice set by an instructor.** Under **For instructors: interpretation practice**, an instructor types a passphrase and chooses **Set practice on, with this passphrase** before handing the project out. The paragraphs then stay hidden until each result is interpreted, and the student can't switch that off: only the same passphrase turns it off. The passphrase is kept as a salted fingerprint, not as written. It keeps practice on in PrismStatistics, but it isn't a security control: someone determined could edit the project file.

Export the record with the buttons at the bottom of the screen, as .docx, HTML or PDF, with each result in place where it was made. Save the project and hand in the .pstat file, the exported record, or both, as your instructor asks.

## For instructors

**File › Open for Review…** opens a copy of a submitted project:

- Your comments are marked as the instructor's. The student's entries can't be changed in the copy.
- Saving asks for a new name, and saving over the submitted file is refused, so it stays exactly as it was submitted.
- **Check the numbers** runs every analysis again on the data it was made from and says, result by result, whether it gives the same numbers. The project keeps a version of the data at each change (a cell edit, Recode, Sort Cases, each command of a script), so a result made before the data were changed is checked against the version it read, and the Output names that version ("data version 2, after Recode"). A result made from a change that was later undone, or stored before PrismStatistics kept versions, can't be checked and says so; so does a result made by an earlier version of a method. The original data file is never changed.

## What the record is and isn't

The record shows the work done in the project and what was written about it. It can't show how anyone reasoned, and it doesn't prove who did the work: anyone with the file can add to it. Grading stays the instructor's decision.
