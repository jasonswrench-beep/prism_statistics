# Build list after 0.3.0

Drawn up 2026-11-28 by checking every requirement of the Product Specification (v0.1, 2026-11-10) against the code
at `v0.3.0` (`e897dc2`). Spec IDs are in brackets. The development spreadsheet's statuses date from 2026-11-12 and are
far behind; this list replaces it as the record of what's left.

Most of the spec is built: the full version 1 method catalog and nearly all of the research and specialist methods,
Data/Variable View, transformations, merge/aggregate/reshape, filters, splits and weights, data health, Help me
choose, the process record, review mode, scripts and the batch runner, R export, .docx/HTML/tagged PDF, the Chart
Builder, custom tables, joint displays, switching guides, signed installers and updates. What's left is mostly in the
workspace, reporting and teaching, not in the statistics.

## 0. For 0.3.1 (from the security review, 2026-11-28)

Done 2026-11-28 in `3937e38` (P-L2 with the test `a_conversion_never_writes_over_its_own_input`, P-L1, N1 with
`a_charts_stored_settings_are_checked_too`, and the N2 line in the Convert Files help).

## 1. Version 1 requirements not yet met

Done 2026-11-28, every item; what each left out is noted. The CHANGELOG (Unreleased) says what each does.

### Workspace and finding things
1. ~~**Procedure search with aliases**~~ [FAM-02, SCR05]: Find a procedure (Ctrl+K) over the menus' own items
   (`procedures.ts`, aliases by dialog id).
2. ~~**New dataset and manual entry, and import from the clipboard**~~ [FAM-01, DAT-04]. Not built: deleting a
   variable. Keys typed in the moment a new case is being saved aren't queued.
3. ~~**Welcome screen**~~ [FAM-01]: New dataset tile, and "Show this screen when PrismStatistics starts".
4. ~~**Duplicate an analysis and compare versions of a result**~~ [SCR07] (`compare.rs`).

### Data
5. ~~**Import preview**~~ [SCR02, DAT-04] for text files; the settings are kept with the import and used by the R
   script. Not offered for workbooks: a header row other than the first, or rows to skip.
6. ~~**Data View**~~: Replace (Ctrl+H), range selection (copy, Delete), frozen identifier columns [SCR03].
7. ~~**Variable View: Role, Units and Notes**~~ [SCR03, DAT-02], kept in projects and .sav files; roles prefill new
   dialogs. PSTAT-1 doesn't name the members yet: CORE-REQUESTS R8. Not kept: .dta (notes could go in its
   characteristics), workbooks, text.
8. ~~**Compute dialog**~~: function list with help and examples, preview of the first cases [SCR04, DAT-07].
9. ~~**Random draws in Compute**~~ [DAT-07] (`random.rs`: SplitMix64, method version 1, seed recorded). R can't
   repeat the draws; the R script says so.

### Reports and export
10. ~~**Frozen and live reports**~~ [SCR10, OUT-03].
11. ~~**Export checks**~~ [OUT-05]: out of date and not computed (critical), captions, alt text, cases left out
    (warnings, acknowledged with a note). Not checked: inconsistent bound fields, incomplete method citations.

### Teaching
12. ~~**Interpretation practice**~~ [TEACH-02]: set by an instructor with a passphrase; predictions as record entries.
    The passphrase deters; it isn't a security control.
13. ~~**Example library provenance**~~ [TEACH-01]: question, design and limits, teaching points, provenance, licence.

### Reproducibility and guidance
14. ~~**Saved workflows with input roles**~~ [Section 5, REP-03]: Make a workflow, schema check before running,
    `--input role=file`, exit statuses 0/2/3/1. No cancellation status: the batch runner has no cancel.
15. ~~**Defaults compared per package**~~ [MIG-04]. Cells marked "see its documentation" (PSPP's reference category
    and event, JASP's percentiles) and the rest are from the programs' manuals, not from running them; worth a check
    against the versions in use.

### Accessibility and robustness
16. ~~**Accessible data view for screen readers**~~ [ACC-03]: One case at a time. Not yet tried with a screen reader.
17. ~~**High contrast**~~ [ACC-04]: forced-colors and prefers-contrast styles. Not yet seen under a contrast theme.
18. ~~**Projects from a newer version open read-only**~~ [ARCH-04], with a migration report on opening a project
    from another version.
19. ~~**Leftover `.saving` files removed**~~, and Tools › Settings › Storage [PERF-03].
20. ~~**Memory warning before a costly job**~~ [PERF-02] (`memory.rs`; a rough estimate, from the analysis dialogs).
    Free memory isn't read on macOS; the warning then comes only for a large estimate.
21. ~~**Support bundle**~~ [ARCH-08]: Help › Create Support Bundle, with a preview and chosen parts.

Checked in the browser (`prism serve`, real key presses): procedure search, new dataset and typing cases, paste as a
dataset with the preview, Replace, range selection, freezing, roles filling a dialog, Duplicate and Compare, the
Compute preview and random draws, live and frozen reports, the export check, example details, One case at a time and the support bundle; the workflow commands through the served
interface's own calls.
Not checked: the installed program, a physical keyboard, a screen reader, a contrast theme, Ctrl+N inside the
desktop window (a browser keeps Ctrl+N for itself), and the workflow's file-choosing dialog.

## 2. Research expansion not yet built

Done 2026-11-29, every item; what each left out is noted. The CHANGELOG (Unreleased) says what each does.

22. ~~**Multiple imputation for more than linear regression**~~ [DAT-12]: Analysis with Multiple Imputation pools
    means, the independent-samples t test, one-way ANOVA (D1 with Reiter's df) and linear and logistic regression
    (`mi_pool.rs`, checked against mice); Impute Missing Values keeps the datasets in mice's long layout. Not built:
    pooling for the other analyses (rank tests, mixed models, SEM).
23. ~~**Planned analyses**~~ [GUIDE-05]: the Script screen records the plan; results are labeled planned, amended or
    exploratory (`guide.rs`).
24. ~~**Testing families across analyses**~~ [GUIDE-04]: Holm, Bonferroni, Hochberg and BH across results. Not built:
    families of tests within one result's table beyond its own p values.
25. ~~**Sensitivity comparisons**~~ [GUIDE-03]: a check's remedy runs beside the original. Remedies exist for the t
    tests, one-way ANOVA and regression's spread; other checks offer none yet.
26. ~~**Instructor assignments and simulations**~~ [TEACH-05, T6-11]: Tools › Teaching: simulations of sampling,
    interval coverage and power (`teaching.rs`); practice data from four templates, a student's own by name or ID;
    assignments with allowed procedures, keys (a number, or a value read from an analysis of each student's data),
    tolerances and a passphrase (`teach.rs`). Not built: ready-made assignment templates beyond the practice-data
    ones, and grading many students' files at once.
27. ~~**Survey designs**~~ [DAT-13]: a finite population correction (population sizes or fractions), checked
    against svydesign. Not built: corrections at later stages (multistage fpc).
28. ~~**GLM families**~~: `glm.rs`, five families and eight links, checked against glm. Not built: binomial with
    trials (a count out of n), quasi families, and prior weights.
29. ~~**Generalized mixed models**~~: `glmm.rs`, mixed logistic and Poisson regression with a random intercept,
    Laplace or adaptive quadrature, checked against glmer. Not built: random slopes, more than one grouping variable.
30. ~~**Chart Builder appearance**~~ [CHART-02]: category order, palettes (greys, color-blind safe, custom), a color
    per category with a legend, font and size, width, reference lines and notes (`chart_look.rs`). Applied to the
    Chart Builder's charts; the other dialogs' charts keep the APA defaults, and the R export draws with R's.
31. ~~**Custom tables**~~: up to six nested row variables, and layers (`custom_tables.rs`), checked against R.
32. ~~**PrismQDA join preview**~~ [INT-01–03]: Add Variables shows matched, unmatched and repeated IDs, and the cases
    each join keeps, before the merge (`reshape::merge_preview`); a many-to-many merge can't be started.
33. ~~**Reproduction package**~~ [REP-05]: File › Export › Reproduction package (`package.rs`): project, data or a
    checksum reference, scripts, record, results, SHA-256 checksums and a manifest of versions, seeds and what was
    left out.
34. ~~**Export content manifest and disclosure controls**~~ [SEC-02, CHART-03]: File › Export › Contents and
    Disclosure (`disclosure.rs`): small-cell suppression in every document export, with the paragraphs and charts of
    results with suppressed counts left out, and case-level tables and charts left out on request. Primary
    suppression only (no secondary suppression), and means of very small groups aren't suppressed.
35. ~~**Teaching channel and advisories**~~ [TEACH-06, T5-03]: the teaching release in Check for Updates (a release
    tagged `teaching`); Help › Numerical Advisories, signed with the update key and matched to results by method
    version (`advisories.rs`, app `updates.rs`). Needs the owner: publishing the `teaching` release and the first
    signed `advisories.json` (docs/UPDATES.md says how).
36. ~~**Markdown, LaTeX and presentation export**~~ [OUT-04]: `export_text.rs`. Not built: .pptx slides; the deck is
    HTML.

## 3. Specialist and ecosystem (spec Stage 7)

Worked through 2026-11-29 and 30; what each left out is noted. Items 42 and 43 wait on others, as below.

37. ~~**Competing risks; propensity scores; instrumental variables; Firth logistic regression.**~~ `competing.rs`
    (cumulative incidence, Fine-Gray; checked against survival's survfit and finegray + coxph), `propensity.rs`
    (weighting for the ATE or ATT, 1:1 nearest-neighbor matching, balance, the effect; checked against base R with
    sandwich), `iv.rs` (2SLS with the weak-instrument, Wu-Hausman and Sargan tests; checked against 2SLS computed in base
    R), `firth.rs` (logistf's defaults; checked against a direct maximization in R). cmprsk, MatchIt, WeightIt, ivreg
    and logistf aren't installed here, so those packages themselves weren't run; the R exports write code for them.
    Not built: Gray's test, intervals for the cumulative incidence, matching with replacement or k:1, doubly robust
    estimators, IV with categorical predictors.
38. ~~**Train/test split for predictive models.**~~ Decision Tree, Random Forest, Gradient Boosting and Penalized
    Regression take a random (seeded) or variable-marked test set; scored as R's predict on the same split.
39. ~~**Linked selection in charts**~~ [CHART-04, T7-10]: brushing a scatterplot (or typing ranges) emphasizes the
    selected cases in every scatterplot, histogram and bar chart of counts in the output (`linked.rs`,
    `graphs::highlight`), and saves them as a 0/1 variable. Not built: brushing other chart kinds, highlighting in Data
    View, and dashboards as a screen of their own.
40. ~~**External R bridge**~~ [T7-08]: Tools › Run R Code (`rbridge.rs`): isolated temporary folder, `--vanilla`, a time
    limit, results labeled "computed outside PrismStatistics", never run by a check or on opening. Not built: plots
    from R.
41. ~~**Extension API and reviewed catalog**~~ [T7-09]: `.prismext` extensions (a dialog and an R template) run through
    the bridge; the catalog pins reviewed files by SHA-256 (`extensions.rs`). Two base-R extensions come with it.
    Not built: a catalog fetched from the project's site (it is built in), extensions in languages other than R.
42. **Encrypted projects** [SEC-03]: waits on the shared format. The request is CORE-REQUESTS R9 (container,
    cryptography, recovery, autosave); the help says to keep sensitive projects on encrypted storage until then.
43. **macOS build (deferred; the workflow exists) and any web version** [T7-11]: left, by the owner's choice, until the
    owner says to start them.

## 4. Only the owner or other people can do these

- Decisions: settled 2026-11-30 by the owner (D03 approved with a yearly review, D08 approved, D10 both apps may
  test through the shared crate, D12 spring 2027 is Windows only, D14 ships experimental). D06 approved 2026-12-01, once a
  `.dta` fixture with extended missing values (.a to .z) was checked against R.
- Gate reviews G0 to G5, user sessions with each migration background and novices, classroom and professional
  pilots, a screen-reader pass.
- The owner checks in `TESTING-TODO.md`.
- ~~Product names to reword~~: done 2026-11-30 (the development spreadsheet, menus and help, the spreadsheet-link
  module, renamed `shared_sheet.rs`; the tests ban the names).
- Dismiss the glib Dependabot alert (Linux-only GTK stack).
