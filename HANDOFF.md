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

1. ~~**FIML-corrected robust indices in the invariance step.**~~ Done 2026-11-27 (invariance method version 3,
   references `mgmr*` and `invmr.*` in `sem_reference.json`).
2. ~~**Dates in text files.**~~ Done 2026-11-27 (`import.rs`, `iso_column`; ISO text only, so 5/1/2026 stays text).
3. ~~**Dataset versions for edits**~~ Done 2026-11-27 (`prism-engine/src/versions.rs`: a reverse patch in each changing
   operation's `before`, a `data` version on each result, inside PSTAT-1's PrismStatistics-owned members; no core request).
4. ~~**A compatibility limits page**~~ Done 2026-11-27: `help/guide/12-compatibility.md`, copied word for word to
   `docs/compatibility.md` (a help test checks they match). Writing it found and fixed three text-file limits (other
   encodings, UTF-16, semicolon .csv files).
5. ~~**The chart builder**~~ Done 2026-11-27 (Graphs › Chart Builder; `graphs.rs` `suggest`, `density`; references in
   `graphs_reference.json`). Not built: linked selection and dashboards (CHART-04, T7-10), category order and colors.
6. ~~**Custom tables**~~ Done 2026-11-27 (`analysis/custom_tables.rs`; references in `custom_tables_reference.json`). Not
   built: more than two nesting levels, and layers.
7. ~~**Case-linked joint displays with PrismQDA**~~ Done 2026-11-27, ahead of the owner's D10 decision, on PSTAT-1
   profile 7.3 as it stands (`analysis/joint_display.rs`; no core request). Evidence is case IDs, since a case table never
   holds excerpt text; if D10 adds excerpts or deep links to PrismQDA, the evidence column is where they go.

## 2. Test suites still to write

- ~~**Numerical stress and edge cases for the analyses**~~ Done 2026-11-27: `prism-api/tests/analysis_edges.rs` (about
  sixty analyses, eleven versions of the data). Not covered yet: SEM, mixed models, meta-analysis, trees and the other
  analyses that need data of their own shape. Follow-up it found, done the same day: Bayes factors beside a one-sided
  test are now one-sided (BF₊₀, BF₋₀), checked against BayesFactor's nullInterval in `more_reference.rs`
  (`one_sided_bayes_factors`, `make_bayes_sided_reference.R`).
- ~~**Calibration and property checks**~~ Done 2026-11-27: `prism-api/tests/calibration.rs` (49 cases, 92 checks;
  1000 simulated datasets each by default, about a minute in debug; `PRISM_CALIBRATION_REPS=20000` with `--release`
  for the tight run, about six minutes). Nothing needed a fix. Rates worth knowing, all properties of the methods at
  these sizes: Brown-Forsythe Levene 0.032 (conservative, 4 groups of 10); HC3 interval 0.943 under strong
  heteroskedasticity (n = 60); GEE robust Wald 0.067 with 40 clusters; percentile and BCa bootstrap 0.934 for a
  mean with n = 30; Ljung-Box 0.062 (n = 100, 10 lags). Not covered yet: SEM, IRT, latent class and profile models,
  trees and forests, survey designs, panel and dynamic panel models, ARIMA, Bayesian meta-analysis.
- ~~**A concurrency suite**~~ Done 2026-11-27: `prism-api/tests/concurrency.rs` (five tests, under a second). Found
  and fixed: two saves of one file shared the temporary `<file>.saving` (now `<file>.<pid>-<n>.saving`); an AI draft
  arriving after its result changed was attached to the wrong result. Not covered: two processes (the tests are
  threads in one), a network drive or synced folder, and a window killed in the middle of a write (a temporary
  file is then left beside the project; nothing removes old ones yet).
- ~~**Performance on baseline hardware**~~ Done 2026-11-28: `prism-api/tests/performance.rs` (ignored by default;
  run with `--release -- --ignored`, about 30 s) and `docs/performance.md`. Every PERF-01 target met on four cores of
  the owner's PC. Found and fixed: ML factor analysis and omega took about a second (projected gradient descent, now
  L-BFGS); opening a 5,000,000-row CSV peaked at 3.3 GB (now 1.9 GB). Not measured: cold start of the installed
  program, scrolling in the window's grid, a real low-end laptop or an 8 GB machine.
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
