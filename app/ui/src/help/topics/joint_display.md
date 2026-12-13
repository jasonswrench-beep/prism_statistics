# Joint Display

Sets a qualitative project's themes beside a quantitative result, case by case: which cases have each theme, how the cases with a theme differ on an outcome, and which cases are the evidence. It reads the case tables PrismQDA writes.

## When to use it
- In a mixed-methods study, to show where the interviews and the numbers meet: do the participants who raised *Cost* score lower on satisfaction?
- To pick the cases worth reading again: the evidence column lists the cases behind each theme.
- For how often each code appears and nothing more, **Frequencies** of the code variables is enough.

## How to run it
Open the case table PrismQDA writes (File › Open, a .pstat file), or open survey data and add the case table with **Data › Merge Files › Add Variables**, matching on `case_id`. Then choose **Analyze › Mixed Methods › Joint Display**. Leave **Themes** empty for every code, or move in the codes you want (their variables are named `code_<id>_present` and labelled with the code's path, such as *Barriers > Cost*). Add an **Outcome** to compare, and a **Group** to break the themes down by.

Opening a case table offers the joint display straight away.

## Options
- **List case names in the evidence**: off by default, so cases are listed by case ID only. Names can identify people; add them only when the report may show them. Excerpt text is never in a case table, so it can't be exported from here.
- **Confidence interval (%)**: for the difference in the outcome.

## What you get
- **Joint display**: for each theme, the cases with it and their share of the cases holding documents, its excerpts, and, with an outcome, the outcome's mean in the cases with and without the theme, the difference and its confidence interval (Welch's t test). The last column is the evidence: the cases with the theme.
- **Themes by group**, with a group: the share of each category's cases with each theme.
- The method note names the PrismQDA project the case table came from (its name, id, when the table was made and the codebook version), when the file carries that information.

Write your interpretation of the display on the **Record** screen, against this result: it becomes the author's interpretation beside the display.

The evidence links are case IDs in the PrismQDA project; reading the excerpts needs that project open in PrismQDA. A report stays readable without it: every row gives the theme, how many cases have it, and the numbers. Cases with no documents (their code variables are empty) are left out and counted. A case table from PrismQDA with a document count (`documents`) says which of them aren't in the PrismQDA project at all (after Add Variables, for example people who were never interviewed) and which are cases there with no document yet (for example, an interview not yet transcribed). Cases whose documents carry none of the codes stay in, as cases without each theme; a footnote counts them, since a transcript not yet coded looks the same.

## Checked against
R: the counts, shares and excerpt totals by hand, and the difference and its interval as `t.test(var.equal = FALSE)`.
