# Checks only you can make

Everything else is checked by the tests (`cargo test --workspace`, `npm test` in `app/ui`) and by
`python tools/validate.py`, which writes `docs/validation-report.md`. Items are grouped by the development list item
they belong to (November 2026 list). Tick a box when it's done; add what you found underneath.

## Item 1. Sign-off, student testing, an outside PDF/UA check

- [ ] **Sign each validation suite.** Read its rows in `docs/validation-report.md`, then put your name and the date in
  its row of `docs/validation-signoff.md`. Two suites are new this round: `c3_reference` (the shared item-analysis test
  set, the same files OpenAssess is checked against) and `item_analysis_reference` (test scoring from letters, against
  psych and base R). Every row is still unsigned.
- [ ] **User testing with real students.** The plan is `docs/stage0/07-user-testing-plan.md` (round R4, a classroom
  pilot of one course section). Before recruiting, check whether your university needs an IRB/HREB determination
  (the plan's section 2). Use synthetic data only. Suggested tasks for this round, each timed, with the outcome
  (unaided, assisted, failed) and the student's own words where they got stuck:
  1. Open `crates/prism-engine/tests/reference/item_letters.csv`, score it with the key
     `B, A, D/B, C, B, A, C, D, B, AC, C, D` (Analyze › Scale › Test Scoring and Item Analysis) and say which question
     works worst and why.
  2. Open `crates/prism-engine/tests/reference/c3-item-analysis/cases/class-40/class-40.pstat` and run the item
     analysis the banner offers.
  3. Any three tasks from the task battery (`docs/stage0/02-users-and-task-battery.md`).
- [ ] **An outside PDF/UA check.** PrismStatistics's PDF writer refuses to write a file that fails PDF/UA-1, but no
  independent validator has read one yet. Export a report as PDF (any result, File › Export › PDF), then check it with
  an independent PDF/UA validator. veraPDF is open source (its PDF/UA-1 profile), and PAC is free for Windows. Note
  which validator and version you used and anything it reports. A screen-reader pass over the same PDF (NVDA) belongs
  to the end-of-project accessibility review.

## Item 2. Test scoring and item analysis

- [x] **Run it in the window once.** Open `crates/prism-engine/tests/reference/item_letters.csv`, choose Analyze ›
  Scale › Test Scoring and Item Analysis, move q01 to q12 into Items and type the key
  `B, A, D/B, C, B, A, C, D, B, AC, C, D`. Expected: N = 119, KR-20 = .62, KR-21 = .58, and the checks name q12 as
  correlating negatively with the rest of the test. The figures are tested; the dialog has been checked only by its
  unit tests, not by eye.
  Run on 2026-12-09 in a browser through `prism serve` (the same interface): N = 119, KR-20 = .62, KR-21 = .56 (R's 0.558; this item said .58 by mistake), q12 named as correlating negatively.
- [ ] **Decide the two labels.** The shared test set asks for "Point-biserial (total includes the question)" and
  "Corrected item-total r (total leaves the item out)". Item Analysis shows both, and Reliability Analysis now shows
  the second. If you want other words, change them in openstage-core first (its TESTING-TODO asks the same).
- [ ] **Look at the key syntax.** `D/B` for two right answers, `AC` for select-all, `-` to drop a question and `*` to
  credit everyone. Say if any of these would confuse a colleague.

## Item 3. Opening OpenAssess's .pstat files

- [ ] **Double-click a results file.** Double-click
  `crates/prism-engine/tests/reference/c3-item-analysis/cases/small-ties/small-ties.pstat`. Expected: Data View shows
  `sheet`, `version` (A and B), `q01` to `q06` labelled Question 1 to Question 6, and `total`, with a banner above it
  offering "Item analysis of the questions", "Reliability of the questions" and "Descriptives of the total". Each
  button should open its dialog filled in; Reliability should give alpha = .47. This has been run through the engine
  and the API, not in the window.
- [ ] **The key and item details.** The locked profile (PSTAT-1 section 7.1) carries points only: no letters, no key,
  no objectives or Bloom levels. The request for a profile that carries them is R1 in `CORE-REQUESTS.md`; decide it in
  openstage-core.

## Items 4 and 5. The shared statistics library and the case-table exchange

- [ ] **Decide where the shared statistics crate lives.** The settled direction is written into decision D03
  (`docs/stage0/01-decision-log.md`): one crate, published from openstage-core and pinned by tag in both apps. Moving
  `prismqda-stats` there is R5 in `CORE-REQUESTS.md`, for a core session. Until then `python tools/check_shared_stats.py`
  (run by every release build) says when PrismQDA's copy has changed; on 2026-11-15 it had not.
- [ ] **Decide the case-table layout.** R6 in `CORE-REQUESTS.md` proposes a `.pstat` profile for PrismQDA's case table.
  Meanwhile Data › Add Variables takes a `.pstat` file, so a case table saved as a project merges onto survey data by
  its case id (tested through the API, not yet in the window).
- [x] **Try Add Variables with a project in the window once.** Open any survey CSV with a `case_id` column, then Data ›
  Add Variables and choose a `.pstat` file that also has `case_id`. The file picker should now list `.pstat` files.
  Tried on 2026-12-09 in a browser with a synthetic survey file and `case-table.pstat`: the picker takes `.pstat`, case_id is offered as the key, and the merge added 11 variables (4 of 5 cases matched). The key starts unticked and Merge was greyed out without a word; it now says to tick the key. The window's own dialog was not tried.

## Item 6. Item fit and M2

- [x] **Look at the new tables once.** Open `crates/prism-engine/tests/reference/lsat7.csv`, run Analyze › Scale › Item
  Response Theory on i1 to i5 with the 2PL model. Expected: a "Limited-information model fit" table with M2 = 11.94,
  df = 5, RMSEA = .037 [.009, .065], SRMSR = .032, TLI = .937, CFI = .968 (mirt's values), and an "Item fit" table with
  S-X² for each item. With `science.csv` (four items, four categories) the M2 table is missing and a check says M2 could
  not be computed, which is what mirt does too.
  Run on 2026-12-09 in a browser: the M2 table and the item fit table as expected, and with `science.csv` the check that M2 could not be computed. The paragraph said "*M*2(5) = 11.94, = .036", without its *p*; fixed.
- [ ] **The wording of the fit check.** It flags RMSEA or SRMSR above .08 as "Review needed" and names items whose S-X²
  is significant at .05 without adjusting for the number of items. Say if you want a different cut or an adjustment
  (mirt's itemfit takes one).

## Item 7. Training evaluation

- [x] **Run the report once in the window.** File › Open Example Data › Training evaluation, then Analyze › Training
  Evaluation (Kirkpatrick Levels): react_1 to react_4 into Reaction; pre_test then post_test into Learning before and
  after; behav_pre then behav_post into Behavior before and after; errors_pre then errors_post into Results; 20 as the
  test points possible. Expected: Learning mean gain 3.88 points, d_z = 1.69, normalized gain .35; Behavior N = 54 (six
  not rated at follow-up). The figures are tested against R; the dialog has not been tried by eye, and it has eight
  boxes, so say whether it is clear enough or should be split by level.
  Run on 2026-12-09 in a browser with the boxes as above: Learning mean gain 3.93 points, d_z = 1.69, normalized gain .36 (the 3.88 and .35 above were wrong; R gives 3.933 and 0.357), Behavior N = 54. The paragraph left out the *p* of both learning sentences; fixed. Still for you: whether eight boxes in one dialog are clear enough.
- [x] **Try the blank template.** The same dialog's "Blank template" button opens the variables with no cases. Check
  that you can type cases into Data View from there.
  Tried on 2026-12-09: it opened browse only, with no row to type a case into. It now opens ready for typing, and a typed case is added.
- [ ] **A real xAPI export.** Only hand-made statements have been read. If any of your LMSs or an LRS can export
  statements as JSON, open one (File › Open data, choose the .json file) and check the verbs, activities and scores.
  Learners show as "Learner 1", "Learner 2"; nothing identifying is read.
- [ ] **Matched learning gains from OpenAssess.** Two OpenAssess results files can be compared as two groups today
  (Add Cases, then the two-groups boxes). Revision 1.2 lets the files carry `student_id`, so each student's before and
  after can be matched (Add Variables on `student_id`); OpenAssess doesn't hold ids yet, so no real file has one.

## Item 8. Exporting the data

- [ ] **Open an exported .sav file in your menu-driven package once.** File › Export › Data as .sav… from any dataset
  with value labels and missing codes, then open the file there. The file is read back exactly by PrismStatistics's own
  .sav reader (tested); no other program has opened one yet.

## Item 9. A Mac build

1.0.1 (2026-12-05): `.github/workflows/mac.yml` builds a signed and notarized .dmg for Apple silicon Macs on GitHub's
Mac runners when a release tag is pushed to the public repository, and attaches it to that tag's draft release. It
never runs in the private repository, where Mac minutes are charged. The unsigned `macos.yml` is gone.

- [x] **Decide whether to run the Mac build workflow.** Done in 1.0.1, signed, for Apple silicon only.
- [ ] **Try the .dmg on a Mac.** Open it, drag PrismStatistics to Applications, and open it (it should open without a
  warning). Check opening a .pstat file from Finder, the file dialogs, R found from the R.framework, Help › Check for
  Updates (it should say the Mac version does not update itself), and VoiceOver on the menus and a dialog.
- [x] **Signing and notarization.** Developer ID signing and Apple's notarization, from the four APPLE_* secrets.

## Core's second round (PSTAT-1 1.1, test set 1.1.0)

- [x] **Open a profile-2 file in the window.** Double-click
  `crates/prism-engine/tests/reference/c3-item-analysis/cases/letters-60/letters-60.pstat`. The banner should offer
  "Item analysis of the answers marked, with the file's key" first; it should open with r01 to r11 and the key
  `C, A, D, B, A, D, B, B/E, AC, B, *` filled in, and the result should show the options by score group.
  Opened on 2026-12-09 in a browser (Open project with its path): the banner offers the item analysis with the file's key first. It was preceded by an empty "A project from another version" notice naming OpenAssess as a PrismStatistics version; it no longer appears. Double-clicking in the window was not tried.
- [x] **Open a case table.** Double-click `crates/prism-engine/tests/reference/pstat-examples/case-table.pstat` (the
  spec's example): the banner should offer code frequencies and excerpts per case.
  Opened on 2026-12-09 in a browser: the banner offers how many cases each code appears in, excerpts per case, and the joint display; the first two run. The same empty notice as above, now gone.
- [x] **Publishing and the core.** The core went public on 2026-11-15, so the public `prism_statistics` copy builds
  its statistics from the core's tag like this one. Publishing waits only on your word.
- [x] **Student ids in profile 2.** Answered 2026-11-15: ids and names are both fine, since the files stay on the
  instructor's computer. PSTAT-1 revision 1.2 has `student_id` and `student_name` as optional text variables after the
  `r` variables. Matching each student's before and after: Data › Add Variables on `student_id`, then the paired
  Learning boxes in Training Evaluation.

## Check for updates

- [x] **Make the update key.** Done 2026-11-15 (key id 4594909526164EFC); its public half is built in. Double-click `tools\make-update-key.bat`. It asks for a password you choose, keeps the
  key in your profile folder (`.prismstatistics-update.key` and `.pub`, as Prism Reference Manager does), and puts its
  public half into the program. **Back up both files and the password, offline**: losing them means installed copies can
  never update again. Then tell me, and I'll commit the public key.
- [x] **The first release with the button** (0.2.1, installed by hand on 2026-11-16) has to be installed by hand once, because 0.2.0 has none.
  Build it with `--sign --updates` (it asks for the key's password) and publish it as a full release with `latest.json`
  (`docs/UPDATES.md`). From the release after that, Check now offers updates and Return to the previous version works.
- [ ] **Watch the installed-apps entry** at that upgrade: after 0.2.0 it still read 0.1.1.
- [ ] **The first update through the button**: when 0.2.2 is published, Help › Check for Updates › Check now in 0.2.1
  should offer it; install it that way, check About, then try Return to the previous version (it should offer 0.2.1).

## After 0.2.1

- [x] **Subscores in the window.** Open `crates/prism-engine/tests/reference/item_letters.csv`, run Test Scoring and
  Item Analysis on q01 to q12 with the key `B, A, D/B, C, B, A, C, D, B, AC, C, D`, and in **Subscores: a label for
  each item** type `2; 2; 2; 10; 10; 10; 10; 1; 1; ; 3;` with **The labels are** `Chapter`. The table "Subscores by
  chapter" should list 1, 2, 3, 10 in that order, chapter 3 with no reliability, and a note that q10 and q12 have no
  chapter. A wrong number of labels should be refused with a sentence saying so.
  Run on 2026-12-09 in a browser: chapters 1, 2, 3, 10 in that order, chapter 3 without reliability, the note naming q10 and q12, and three labels for twelve items refused with "The subscore labels give 3 places for 12 items; give one per item, separated by semicolons."
- [ ] **Question details from OpenAssess.** When OpenAssess writes a results file whose questions have a chapter,
  objective or Bloom level, open it: the banner should offer "Item analysis of the points, with subscores by …" for
  each. (The core's sample files leave the details empty, so only the tests have tried this so far.)

## Converting files, the process record and the switching guides (2026-11-26)

- [ ] **Convert a few of your own files.** File › Convert Files, add a handful of your .sav, .dta and .xlsx files and
  convert them to projects, then convert a project back to .dta and to .xlsx. Open the .dta file in your
  command-driven package and the .sav file in your menu-driven package, and check the labels, missing codes and
  dates. R reads the new .dta and workbook files the same as the originals (tested); no other program has opened one.
- [ ] **Try the Record screen as a student would.** Open an example, write a question, run two analyses, write a reason
  and an interpretation for each, and export the record as .docx. Then turn on "Hide each template paragraph" in a
  fresh project and check that a result's paragraph appears only after its interpretation is written. Say whether the
  entry kinds and their wording suit your courses.
- [ ] **Review a submitted project.** Save that project, then File › Open for Review on it: add a comment, choose
  Check the numbers, and try to save over the submitted file (it should be refused).
- [ ] **Read the switching guides.** Help › Switching from another program and Defaults compared. They name
  programs by kind (menu-driven, command-driven) and open-source programs by name. Check the steps against what your
  students already know.
