# Requests to the shared core

**Status, 2026-11-15 (core's second round, commit 13b210c):** R1, R2, R3, R5 and R6 are done in the core and taken up
here (PSTAT-1 revision 1.1, test set 1.1.0, `prismqda-stats` 1.0.0). R4 waited on the core going public, which it now is (2026-11-15).
What PrismStatistics did with each is under "Taken up" at the end.

Things PrismStatistics needs from `openstage-core` that the core does not offer yet. PrismStatistics does not build its
own version of any of these; each waits here until the core publishes it. Newest last. Core as read: commit 6c0b84b
(PSTAT-1 revision 1.0, item-analysis test set 1.0.0, `@openstage/pstat` 1.0.0).

## R1. A results profile that carries the answers, the key and the item details

**For:** development list item 3 ("open the .pstat file OpenAssess writes, reading its key and item details").

Profile 7.1, `OpenAssess item results 1`, carries only the points earned per question and the total. The development
list's link section describes more: the letters marked, the key with its adjustments, and the details of each item.
PrismStatistics now reads profile 1 (it offers item analysis on the points, reliability and descriptives when one
opens) and can already score letters against a key itself (Analyze › Scale › Test Scoring and Item Analysis). What it
cannot do is read the key or the item details from the file, because the format does not say where they are.

Asked: a new profile version (or a second profile) in PSTAT-1 that adds, keyed to bank question ids rather than to
positions on a version:

- **Responses:** per sheet, the letter or letters marked on each question (blank kept as an empty cell), as text
  variables beside or instead of the points. Select-all answers written as the letters in order (`AC`).
- **Key:** per question id, the correct options, the points, the option labels, and any adjustment (dropped, also
  right, credit all).
- **Item details:** per question id, the objective, chapter, Bloom level, difficulty label, question type and version
  history number.
- **Test details:** test id, administration date, source (scanned sheets or an LMS export) and the counts left out.
- Optional, off by default: an instructor's student id column. No names or scan images.

PSTAT-1 already lets a reader ignore unknown zip entries and members, so one possible home is a second entry such as
`assessment.json` beside `project.json`, which older readers skip. Whatever layout the core chooses, PrismStatistics
will:

- map each key entry onto its item-analysis key (`correct`, `points`, `adjustment`: none, dropped, credit_all), so the
  letters are scored with distractor counts by score group;
- put the item details into variable labels (or a variable attribute the spec names), so items can be grouped by
  objective or Bloom level.

## R2. Item-analysis figures beyond the current test set

**For:** development list item 2 ("each checked against R").

Test set 1.0.0 covers difficulty, the point-biserial with the question in the total, the upper-lower difference, KR-20
or alpha, and PrismStatistics's Reliability. PrismStatistics now also reports these, checked against its own R
reference (`crates/prism-engine/tests/reference/make_item_analysis_reference.R`, psych and base R), which OpenAssess is
not checked against:

- KR-21 (variances divided by *n*), and the standard error of measurement;
- each group's own difficulty (upper and lower) as well as the difference;
- option counts overall and by upper, middle and lower group, with blanks (needs R1's responses in the set's files);
- scoring letters against a key with two right answers, select-all, dropped and credited questions.

Asked: a minor version of the set (1.1.0) adding these figures to `reference.json`, so both tools match on them. The
definitions PrismStatistics uses are in `crates/prism-engine/src/analysis/item_analysis.rs` and its help page.

## R3. `check_set.mjs` does not run in a copy of the set

**For:** keeping a copy of the set in this repository (CORE-NOTES, "Changing the set").

The README says a tool keeping a copy "copies the whole folder at one set version, so that `check_set.mjs` passes there
too". In a copy it fails at once: it imports `../../packages/pstat/src/index.js`, a path that exists only inside the core
repository. PrismStatistics keeps the folder byte for byte (marked `-text` in `.gitattributes`) and checks the copy with
`sha256sum -c SHA256SUMS` instead, which passes.

Asked: make the check self-contained in the set folder (or say in the README that a copy is checked with `SHA256SUMS`
alone).

## R4. Release-check commands that take an R path and a build path from one place

**For:** "Add both checks to the release checks."

PrismStatistics now runs the C3 set inside its own Rust reference tests (`c3_reference`), reading the copy's
`reference.json`, so it does not need Node for that check. The reader conformance check
(`specs/pstat/conformance/check_reader.mjs --prism <build>`) still needs the core repository on disk. `tools/release.py`
runs it when it is given the core's folder (`--core <path>`), and says it was skipped otherwise.

Asked: once the core repository is public, a tagged release with the conformance files, so a release check can fetch
them by tag rather than needing a clone at a known path.

## R5. The statistics crate, shared from the core

**For:** development list item 4 (decision D03, "settle the shared statistics library with PrismQDA").

PrismStatistics's core numbers come from `prismqda-stats`, pinned to PrismQDA commit 56a161e. PrismQDA is also Rust, so
the two can share code (unlike OpenAssess, which shares only the test set). Today a fix in PrismQDA's copy does not
reach PrismStatistics, and a fix PrismStatistics needs has to be made in PrismQDA's repository.

Asked: move the crate into openstage-core as a published Rust crate (say `crates/prism-stats`), with:

- tagged releases, so each app pins a tag (`git = ".../openstage-core", tag = "prism-stats-v1.0.0"`), not a commit of
  another app;
- the crate's own R reference tests in the core, run by `tools/check_all.mjs` or a `cargo test` beside it;
- the rule that an app moves its pin only with its own reference tests passing (for PrismStatistics, every reference
  test in `python tools/validate.py`).

What PrismStatistics uses from it today: `dist` (distribution functions and quantiles), `describe`, `ttest`,
`anova`, `regression`, `logistic`, `correlation`, `nonparametric`, `discrete`, `contingency`, `rank`, `adjust`, `rng`,
`formula` and `charts`. Until the crate is in the core, `tools/check_shared_stats.py` reports any change to PrismQDA's
copy since the pin (none on 2026-11-15).

## R6. A PSTAT-1 profile for PrismQDA's case table

**For:** development list item 5 (decision D10, "the case-table exchange with PrismQDA").

Mixed-methods projects need survey numbers and coded text in one place. PrismQDA already builds the table (its
`stats.variables` command: one row per case, case attributes, and for each code its presence and its count of
excerpts). The `.pstat` format can carry it as it stands; what is missing is a fixed layout, so PrismStatistics can
rely on the names and say where each column came from.

Asked: profile 7.2 of PSTAT-1, say `PrismQDA case table 1`, fixing:

- one case per PrismQDA case, in case order, with a `case_id` variable (text or whole number, as PrismQDA keeps it)
  that a survey file can be matched on, and the case's name;
- one variable per case attribute, with PrismQDA's measure (nominal, ordinal, scale) and value labels where it has
  them;
- for each code exported, two variables (`code_<n>_present`, 0 or 1, and `code_<n>_count`), labelled with the code's
  path in the codebook (`Barriers › Cost`), named by a stable number rather than the code's text, since code names change
  and may not be valid variable names;
- provenance in `source`: the PrismQDA project's name and id, the export date, the codebook version, and whether
  sub-codes were counted with their parent (PrismQDA's `include_descendants`);
- whether excerpt text is ever written (suggested: never, as the item-results profile leaves out question text).

PrismStatistics already reads any `.pstat` file in Add Variables and Add Cases (development list item 5, first part),
so a case table merges onto survey data by `case_id` today. Once the profile is fixed, PrismStatistics will recognise
it on opening, as it does the item-results profile, and offer the joint analyses (crosstabs of a code by a group,
a code's presence as a predictor). The return direction, PrismStatistics results into PrismQDA, is PrismQDA's to read.

## Taken up (2026-11-15, second round)

- **R1 (profile 2):** `OpenAssess item results 2` files open with an offer to analyse the letters marked with the
  file's own key (`item_analysis::key_from_assessment`); a question whose key differs by version or gives partial
  credit is analysed from its points, and the banner names it. `assessment.json` is kept byte for byte when saving
  (rule Z4). Question details (objective, Bloom level and the rest) are kept in the part but not yet used to group
  items.
- **R2 (set 1.1.0):** copied whole; `c3_reference.rs` now also checks `item_analysis_listwise` for every case, each
  group's own share, and `answers` (answers by score group) for `letters-60`, scored with the file's key.
- **R3:** the copy passes `node check/check_set.mjs` in place.
- **R5:** `prismqda-stats` comes from the core at tag `prismqda-stats-v1.0.0` (source identical to the old pin), fetched
  with `git-fetch-with-cli`. The core went public the same day, so the public `prism_statistics` copy builds from the
  same tag; R4 (tagged releases with the conformance files) is unblocked for the core.
- **R6:** `PrismQDA case table 1` files open with offers (how many cases each code appears in, excerpts per case) and a
  pointer to Add Variables on `case_id`; `case-table.json` is kept when saving.

## Taken up (2026-11-16, third round: PSTAT-1 1.3, set 2.0.0, A11Y-1)

- **The two rulings (PSTAT-1 revision 1.3, set 2.0.0, from the core's tags `pstat-v1.3.0` and `item-analysis-v2.0.0`):**
  on a question credited to everyone, a sheet with no answer (left blank, or marks never settled) is counted
  credited, never blank: `item.<i>.blank` is 0 and those sheets are in the option row `credited` (shown as "(no
  answer, credited)"). A question of type `other` has no `r` variable and is analysed from its points; the banner now
  says it is scored by a person. The set is copied whole at 2.0.0 and `c3_reference.rs` checks `credited-40` on the
  letters as well; the spec's example `item-results-2-boxes.pstat` is in `tests/reference/pstat-examples` with a test.
  Against a build of this commit: the reader conformance check passes 34 of 34, and `check_prismstatistics.mjs` 1,851
  figures match and none differ. `tools/release.py` names `pstat-v1.3.0` in its examples.
- **Question details** (objective, chapter, section, Bloom level, difficulty level) are now used: Test Scoring and Item
  Analysis gives subscores by a label per question, and the banner offers subscores by each detail that splits the
  questions. A set case whose `assessment.json` fills the details would let the set check subscores too (the
  definitions are in `item_analysis.rs`, `subscores`); not a request yet.
- **A11Y-1 (tag `a11y-v0.1.0`):** prism-api's tests run the engine on a report exported as .docx and as a web page: no
  rule fails and nothing needs review. PDFs wait on A11Y-1 section 6.6.

## R7. A date member for PSTAT-1 variables (spec change, S)

PrismStatistics now has date variables. In a `.pstat` file each is a **text column of ISO values** (`2026-01-05`,
`2026-01-05T14:30:00`, `27:46:40`; a fraction of a second only when there is one, a leading `-` for a negative span or
year) with an optional member on its variable, `"date": "date"`, `"date_time"` or `"time"`. A reader that doesn't know
the member shows the dates as text, as every version to 0.2.2 wrote them, and a tool that drops it loses only the
kind, so this keeps section 3's rule that nothing the user would miss goes in an unknown member. PrismStatistics reads
a text column whose member is missing, or any of whose values isn't one, as text.

Asked: name the member in the variable table (optional, text columns only) and add a reader case with it.
**Done when:** it is in PSTAT-1 and the reader check has the case. Nothing here waits on it.

## R8. Role, units and notes members for PSTAT-1 variables (spec change, S)

Variable View now has Role, Units and Notes (spec DAT-02, SCR03). In a `.pstat` file each is an optional member of its
variable: `"role"` (one of `"outcome"`, `"predictor"`, `"factor"`, `"id"`, `"weight"`, `"cluster"`, `"time"`,
`"unused"`), `"units"` (a string) and `"notes"` (a string), left out when unset. A role is a hint, so a tool that drops
it loses nothing the user would miss; units and notes are the user's own words, so to keep section 3's rule each change
is also in the operation record (`update_variable` and `add_variable` carry the same members), and PrismStatistics puts
them back from there when a file arrives without them.

Asked: name the three members in the variable table (all optional, any column type), with the role list, and add a
reader case with them.
**Done when:** they are in PSTAT-1 and the reader check has the case. Nothing here waits on it.

## R9. Encrypted projects (spec change, M; SEC-03)

The specification asks for projects that can be encrypted with a passphrase, for data that must not sit readable on a
laptop or a shared drive (spec SEC-03, gated separately from version 1). A `.pstat` file is a zip that PSTAT-1 defines
and the core owns, so PrismStatistics does not invent its own wrapper: a file only PrismStatistics could open would
break the other tools' readers, and a second, private format is what the shared format exists to avoid.

Asked, for the core to decide and specify:

- **The container.** Either an encrypted PSTAT-1 variant (say, `project.json` and every other entry inside one
  authenticated-encryption envelope, with a small clear header naming the format, the version and the key derivation),
  or an outer envelope around an ordinary `.pstat` file with its own extension. A reader that can't decrypt should say
  so, never treat the file as damaged.
- **The cryptography.** An AEAD cipher (AES-256-GCM or XChaCha20-Poly1305) with a per-file random nonce, the key from the
  passphrase by Argon2id with stated parameters stored in the header, and a check that tells a wrong passphrase from a
  damaged file. No home-made primitives: the core names the reviewed crates (and the JavaScript equivalents for
  `@openstage/pstat`).
- **What stays in the clear.** Probably nothing but the header; the file name is the user's.
- **Recovery.** Whether a recovery key is offered, or a lost passphrase loses the data (and the words each tool shows
  before encrypting, so users understand which).
- **Autosave and recovery copies.** PrismStatistics keeps unsaved work in a recovery folder; for an encrypted project
  those copies must be encrypted with the same key or not written. The format should say which.
- **A reader case** in the PSTAT-1 checks: one encrypted file with its passphrase, and one with a wrong one.

PrismStatistics will then add File › Save Encrypted… and a passphrase prompt on open, keep the key only in memory,
encrypt its recovery copies, and say in the open file's title that it is encrypted.
**Done when:** the variant is in PSTAT-1 with its reader cases. Until then PrismStatistics doesn't encrypt projects
(build list item 42); a whole-disk or folder encryption tool is the answer for now, and the help says so.

## R10. Missing codes on text variables (spec change, S)

Prism Codebook, the suite's data-preparation tool, lets a text variable declare missing codes (`n/a` meaning "Not
applicable", say), and writes them into its .sav files and its dictionary. A PSTAT-1 variable declares missing values as
numbers only (`missing_values`, `missing_ranges`), so PrismStatistics makes a cell holding such a code empty (system
missing) and the opening message names the codes and counts the cells. The code itself is then gone from the data.

Asked: an optional member of a text variable, say `"missing_text"` (a list of strings), meaning cells equal to one of
them are missing, with a reader case.
**Done when:** it is in PSTAT-1 and the reader check has the case. Until then the cells are made empty, as the message says.

## R11. ln() in the formula language (S)

Compute Variable and Select Cases read formulas with `prismqda_stats::formula`, where `log(x)` is the natural
logarithm, as in R. People coming from spreadsheets and other statistics programs type `ln(x)` and get an unknown
function. PrismStatistics now says, beside that message, that `log(x)` is the natural logarithm.

Asked: `ln(x)` as a second name for `log(x)` with one argument, with an R check case (`log(x)`).
**Done when:** a release of prismqda-stats reads `ln`. PrismStatistics then adds it to its function list
(`app/ui/src/formulas.ts`) and to the R export's function list (`crates/prism-api/src/rexpr.rs`, written as `log`).
**Done (2026-12-13):** prismqda-stats 1.1.0 (tag `prismqda-stats-v1.1.0`, core commit 4ac9709) is taken up here, and
`ln` is in both lists.

## R12. mean() and groupmean() over all the cases (S)

Compute Variable reads one case at a time, so a variable's mean, or its mean within each group, had to be typed in by
hand before centering (lessons 76 and 77; fix-list PS-155).

Asked: `mean(x)`, the mean of x over every case with a value, and `groupmean(x, g)`, the mean of x among the cases with
the same value of g (missing for a case with no g), worked out in `evaluate_columns` and refused in a one-case `eval`,
with R check cases (`mean(x, na.rm = TRUE)`, `ave(x, g, FUN = mean)`).
**Done when:** a release of prismqda-stats reads them. Made in prismqda-stats 1.1.0 with R11 (tag not yet pushed);
PrismStatistics then lists them in `app/ui/src/formulas.ts` and writes them for the R export with helpers in
`crates/prism-api/src/rexpr.rs`.
**Done (2026-12-13):** taken up with R11; both are listed and written for R with the helpers `allmean` and `groupmean`.

## R13. A document count in the PrismQDA case table (spec change, S)

Joint Display leaves out the cases whose code variables are empty, and profile 7.3 empties them for any case that
holds no document. A case that was never interviewed and one whose interview isn't transcribed yet look the same, so
the exclusion reason has to name both (lesson 92; fix-list PS-180).

Asked: in profile 7.3, a `documents` variable after the attributes (numeric, `scale`, label `Documents`): the number of
documents the case holds, 0 when none, with a reader case. PrismQDA may also say, if it knows, how many of them are
empty.
**Done when:** it is in PSTAT-1 and PrismQDA writes it. PrismStatistics then gives separate exclusion reasons for a
case with no document and one whose documents hold no coded excerpt.
**Done (2026-12-13):** PSTAT-1 revision 1.4 (core commit 38f3abb, `@openstage/pstat` 1.4.0) adds `documents` and the
part's `documents_variable`; PrismQDA writes it (counting each document a case holds, whole or through units, once)
and the core's checker accepts PrismQDA's files. Joint Display now separates a case that isn't in the PrismQDA project
(no `documents` after a merge, for example never interviewed) from one with no document yet (0, for example not yet
transcribed); a table from before 1.4 keeps the one reason, which says it can't tell. A case whose documents carry none
of the codes is not left out, since with a short codebook a coded interview can simply have none of the themes; a
footnote counts those cases and says that one not yet coded looks the same. PrismQDA does not know whether a document
is empty (a document always holds text), so it says nothing about that.
