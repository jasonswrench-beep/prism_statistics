# Hand-off: what's left to build after 0.3.0

**From:** the session of 2026-11-27. **State:** private `main` at `dcc0e3a`, not pushed. The public copy
(`PrismStatistics-public`) is at `be22018`, so everything from `3bb1666` on still has to be carried over as a diff
(see CLAUDE.md, "Public copy"). There is no tag and no installer.

Nothing more has to be built for 0.3.0. It waits only on the owner's go-ahead to push and release. The release steps
are in memory (release-procedure): bump to 0.3.0, move Unreleased in CHANGELOG.md, `python tools/validate.py`, commit,
tag `v0.3.0`. The owner then runs `python tools/release.py build --sign --updates --core pstat-v1.3.0` in their own
terminal. The security review session checks the hashes, then the release is published with latest.json and
previous.json.

What follows is for the releases after 0.3.0, in the order I'd take it.

## 1. Building work, next

1. **FIML-corrected robust indices in the invariance step.** With MLR and missing data, single-group SEM now reports
   lavaan's FIML-corrected CFI, TLI and RMSEA (`sem/robust.rs`, `fiml_corrected`). The measurement-invariance steps
   still report the scaled indices. Extend the correction to the multigroup models and add references made with lavaan
   0.7.3, as for the single-group case. This raises the invariance method version.
2. **Dates in text files.** A .csv or tab-separated file's ISO dates open as text, so a date converted to text and
   opened again is no longer a date. Recognise an ISO date column on open and name it in the opening message, as
   workbooks already do (`import.rs`, `date_column`). Run the R reference tests: opening behaviour changes results if a
   column's type changes.
3. **Dataset versions for edits** (checklist: "Implement source protection and data versions"). The original file is
   never written to. What's missing is a recorded version of the data at each change, so a result can name the version
   it was made from. The process record's **Check the numbers** would then be able to check results made before a data
   change, which it can't today.
4. **A compatibility limits page** (checklist: "Publish compatibility limits and accessibility findings"; decision
   D06). Collect what each format keeps and doesn't, from the conversion notes and `help/topics/convert.md`, together
   with the .sav and .dta versions read, into a published page.
5. **The chart builder** (checklist: in progress). Histogram, box plot, bar, scatter, normal Q-Q and the diagnostic
   plots are built. The builder itself still needs finishing.
6. **Custom tables** (checklist: "Add advanced data access and custom tables"). Shared online spreadsheets, xAPI and
   Convert Files are built; custom tables are not.
7. **Case-linked joint displays with PrismQDA** (checklist: in progress). Case tables open with code frequencies and
   excerpts. The joint display isn't built yet. It goes through the case-table exchange (D10), and anything in
   `.pstat` goes through `CORE-REQUESTS.md`.

## 2. Test suites still to write

- **Numerical stress and edge cases for the analyses**, as `tests/convert_edges.rs` now does for file conversion:
  constant columns, a single case per group, near-singular designs, extreme scales.
- **Calibration and property checks:** interval coverage and test sizes by simulation.
- **A concurrency suite:** recovery is tested, but two saves at once and a save during a running job aren't.
- **Performance on baseline hardware** (checklist: measured only informally since 0.2.0).
- **Update, rollback, uninstall and project migration** on the installed program. This needs the owner's machine.

## 3. Later modules (checklist, not started)

Instructor assignments and simulations; a reviewed extension API and catalog; dashboards, maps and visual analytics.
Mac builds are deferred: every tool gets one later, together, so don't run the Mac workflow.

## 4. Only the owner (or other people) can do these

- **Decisions under review:**
  - D03: engine and shell
  - D06: the import version matrix
  - D08: statistical defaults
  - D10: the PrismQDA contract
  - D12: staffing and calendar
  - D14: the AI-assisted write-up
- **The gate reviews and pilots:** the classroom and professional pilots, a screen-reader pass, and the owner checks in
  TESTING-TODO.md (the newest are under "Converting files, the process record and the switching guides").
- **The glib Dependabot alert:** it comes only through the Linux GTK stack Tauri pins. There's no Linux build and our
  code never calls the affected function, so it should be dismissed as tolerable risk on GitHub.
- **Product names to reword:**
  - the AI assistant's and the online spreadsheet's names in the development spreadsheet
  - the word processor's name in menus and help (".docx" alone would do)
  - the search company's name in comments in `google.rs`

## 5. Known limits (not bugs)

- haven trims trailing spaces from short `.dta` text, though the file keeps them.
- `.sav` stores dates and times to the microsecond.
- Programs reading a workbook usually leave out blank last cases; the conversion notes say so.
- A `.sas7bdat` file can be read but not written.

## 6. Gotchas from this session

- Git Bash's `sed -i` rewrites a CRLF file with LF endings. Git normalises on commit, but a later Python edit that
  expects `\r\n` won't match, so check line endings first.
- Interface tests are `npm test` (Node's test runner), not vitest.
- The Bash tool blocks `rm` on a shell variable (`rm -f "$E"/*`). Write test output to a new folder in the
  scratchpad instead.
- After changing a file writer: `PRISM_REWRITE=1 cargo test -p prism-engine --test convert_reference`, then
  `Rscript make_convert_reference.R` in `tests/reference`, then the test again. Edge cases:
  `PRISM_EDGE_OUT=<folder> cargo test -p prism-engine --test convert_edges`, then
  `Rscript check_convert_edges.R <folder>`.
- The agent worktrees from 2026-11-26 are locked, so their branches can't be deleted. All their commits are in
  `main`.
