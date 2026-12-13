# Scripts and reproducibility

Everything PrismStatistics does to a project is recorded as an operation: opening data, each change to the data, and each analysis with its settings. This record is saved with the project. It is what lets results be marked out of date and run again.

## The Script screen

Every analysis dialog has a **Paste** button. It adds the analysis to the **Script** screen instead of running it.

A script is plain text with one command per line: the command, then its settings. Lines starting with `#` are comments.

- **Run all** runs the commands in order. It stops at the first problem and names its line.
- **Add the project's history** turns everything done so far into a script.
- **Save…** writes the script as a `.pscript` file.

## Running a script without the window

A saved script also runs from a terminal. This is useful for running the same analyses on many data files, or as a scheduled job:

```
"%LOCALAPPDATA%\PrismStatistics\prismstatistics-app.exe" run analysis.pscript --data mydata.sav --out report.docx
```

The program file is `prismstatistics-app.exe`, in the folder PrismStatistics was installed to (`%LOCALAPPDATA%\PrismStatistics` unless you chose another).

- `--data` opens a data file first.
- `--out` writes the results as a .docx, HTML or PDF report.
- `--project` saves the results as a .pstat project.

## An analysis plan

Before looking at results, paste the analyses you plan into the Script screen and choose **Record as the plan**. The plan is kept in the project's record with when it was recorded and how many results there were then. From then on each result is labeled, on the Output screen, on the Record screen and in exports: **planned** (it is a line of the plan, with the same settings), **amended** (the same analysis with other settings, or a line of an amended plan), **named in the Prediction** (not a line of the plan, but the Prediction written in the record before it names the analysis, such as a Kruskal–Wallis check promised in words), or **exploratory** (not in the plan); one run before the plan is marked as such. Recording a second plan amends the first: it asks why, keeps both, and labels what it adds as amended. Plans are never run as script lines and never change the data.

## Workflows: the same steps on new data

A **workflow** is a script whose data come in as a named input, so the same steps can run on next term's file, or another site's. **Make a workflow** on the Script screen writes one from the project's history: an `input` line with the data's **schema** (each variable's name and type, and for nominal and ordinal variables the categories it holds), then `open_file {"input": "data"}` and every step after.

When a workflow runs, PrismStatistics asks for the file for each input and checks it against the schema **before anything runs**. A variable that is missing, of another type (text where numbers were), or holding a code the workflow doesn't list stops the run, and every problem is listed, so a repeat run never analyses data of another shape without a look. Variables the workflow doesn't use don't matter. A schema's fingerprint names the shape it expects.

From the command line, give each input as `--input data=new.csv`:

```
prismstatistics-app.exe run workflow.pscript --input data=wave2.csv --out wave2.docx
```

The run ends with a status a calling program can test: **0** when it finished, **2** when an input didn't have the expected shape (nothing ran), **3** when a command failed (the lines before it ran), and **1** for anything else (a missing file, a mistyped option).

## AI assistants

**Tools › Connect an AI assistant…** lets an assistant that supports the Model Context Protocol use PrismStatistics to open data, run analyses and export results. It is off by default. Letting the assistant read individual data rows is a separate permission.
