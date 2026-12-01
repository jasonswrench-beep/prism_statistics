# Contents and Disclosure

Shows what an export of the output would contain, result by result, before it leaves the program, and holds back what shouldn't go: small counts that could identify people, and tables and charts that show individual cases.

## When to use it
- Before sharing results from data about people, when a count of 1, 2 or 3 in a category could point to someone.
- When a report must not include case-level values: scatterplots, dot plots, Q-Q and residual plots, box plots' outliers, and tables listing values.

## How to use it
Choose **File › Export › Contents and Disclosure**. The table lists each result's tables and charts, how many of its counts are small, what in it shows individual cases, and what the settings would change.

- **Suppress small counts**: counts from 1 to the threshold minus 1 are written as "< 5" (or your threshold) in every table. A count of 0 stays. Only the counts themselves are suppressed: a total, or a percentage in the same table, can sometimes give a suppressed count back, and each table that was changed says so under it. A result with a suppressed count leaves its paragraph and its charts out of the export, since the paragraph may quote the count and a bar or a histogram's bin can show it.
- **Leave out tables and charts that show individual cases.**

Choose **Save the settings**. They are kept with the project and apply to every .docx, HTML and PDF export, and to the documents in a reproduction package, until you change them. A document made with them says so at the top. The project itself, the data exports and the R script are not changed: they hold the data.

## What it isn't
This is a first line of defence, not a full statistical disclosure review. It doesn't suppress the cells that would let someone work a suppressed count back out (secondary suppression), and it doesn't look at means or other statistics of very small groups.
