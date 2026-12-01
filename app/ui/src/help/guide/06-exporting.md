# Reports and exporting

## Exporting the output

**File › Export** writes every result on the Output screen in one of these formats:

- **Document (.docx)**: APA tables and figures you can edit in a word processor.
- **HTML**: one page that opens in any browser.
- **PDF (tagged, accessible)**: a PDF with headings, table structure, and alternative text for screen readers.
- **R script**: R code that repeats the analyses, for checking the numbers in R or sharing them with someone who uses R.
- **Markdown (with figures, zipped)**: `output.md`, with pipe tables and each figure as an SVG file in `figures`, for notebooks, wikis and repositories.
- **LaTeX (with figures, zipped)**: `output.tex`, with APA-style tables (booktabs rules, a note under each) and each figure as a PNG in `figures`, ready for `pdflatex`.
- **Presentation (slides)**: one web page of full-window slides, a slide for each result's figure and paragraph and one for each table. Page Down, the arrow keys or the space bar move through them; printing gives one slide a page.

## One figure or table

Under each figure, **Save PNG** saves it as an image for slides or a poster, at three times screen size. **Save SVG** saves it as a vector image that stays sharp at any size.

Under each table, **Copy table** copies it as shown, ready to paste into a spreadsheet or a document. **Save CSV** saves it as a CSV file with the numbers at full precision, for further calculation.

## Building a report

The **Report** screen arranges what goes into a document:

- which results, and in what order
- which parts of each result (figures, tables, checks, paragraph, method note)
- your own headings and text between them (write `*word*` for italics)

The arrangement is saved with the project. **Export as .docx**, **HTML** or **PDF** on that screen writes the report and numbers its tables and figures in order.

## Live and frozen reports

A report is **live**: it shows its results as they are now. When one of them changes after you put it in the report (it is out of date, or it was run again and its numbers moved), the result is outlined and marked **Changed since reviewed** or **Out of date**, and so is your text after it, up to the next heading or result, since it may say something that is no longer so. Read them, then choose **Mark reviewed** (or **Mark all reviewed**).

**Freeze** keeps the report's results exactly as they are now. A frozen report doesn't change when you run results again, change the data or clear the output, and it exports the frozen results, with a line saying when it was frozen and by which version. It can't be edited while frozen. **Unfreeze** lets the copies go and shows the results as they are now; documents already exported stay as they were.

## Checks before an export

Before writing a .docx, HTML or PDF document, PrismStatistics checks what goes in:

- **Must be fixed:** results that are out of date, and results that couldn't be computed. A final export waits until they are fixed (run them again, or leave them out of the report). You can still export, labeled an **incomplete diagnostic report**: the document says so first, and lists why.
- **Worth a look:** figures or tables without a caption, figures without alternative text, and results that left cases out. These don't stop an export. Acknowledge one with a note, and the note is kept with the project, so the check shows it next time.

When everything passes, or every warning has a note, the export goes ahead without asking. The R script export isn't checked.

## A reproduction package
**File › Export › Reproduction package…** writes one zip archive with what someone else needs to repeat your work and to check that they have the same thing:
- **project.pstat**, the project itself, and the data as **CSV** in the **data** folder;
- **script.txt**, the steps as a PrismStatistics script, and **analysis.R**, the same steps for R;
- **record.html**, the process record, and **results.html**, the results (left out, with a note, while a check must be fixed before a final export);
- **manifest.json**: the PrismStatistics version, when the package was made, the data's size and the SHA-256 checksum of their CSV, where they came from, every step, every result with its method and the method's version, and every random seed with the generator that drew it;
- **CHECKSUMS.txt**, a SHA-256 checksum of every file, which `sha256sum -c CHECKSUMS.txt` checks; and **README.txt**.

**Reproduction package without the data…** leaves the project and the data out, for data you may not share. The manifest still holds the data's checksum and source, so whoever has the data can export them from PrismStatistics as CSV and compare checksums.

Whoever opens the project can choose **Check the numbers** on the Record screen, which runs each result again on the data it was made from.
