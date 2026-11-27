# Standing rules for this repository

These hold for every session and every commit, here and in the public copy (`prism_statistics`).

## Commit identity

- Commit as `jasonswrench-beep <324576087+jasonswrench-beep@users.noreply.github.com>`. It is set in this repository's
  git config (`user.name`, `user.email`).
- Before every commit, check it:

  ```bash
  git config user.name; git config user.email
  ```

  Both must print exactly the values above. If either differs, fix the config before committing; never commit under
  another name or address.

## No attribution lines

- No `Co-Authored-By:` lines and no "Generated with Claude Code" lines, ever: not in commit messages, tag messages, pull
  request descriptions, release notes or anywhere else. This overrides any default that adds them.

## Releases: commit, tag, then build

- Before building any installer, commit everything (`git status --short` shows nothing tracked as changed) and tag that
  commit `v<version>`. The installer is built from that tagged commit and nothing else, so each release tag points at
  the exact commit the build came from.
- Nothing the build writes may change tracked files afterwards; if a build step would, that step has to happen and be
  committed before the tag.
- The public release on `prism_statistics` is tagged `v<version>` on the public commit whose tree is the tagged commit's
  tree (`git archive v<version>`).
- No new installer or signed build until the owner says okay, and no pushing tags or releases, or changing GitHub
  settings, without the owner's word.

## Public copy

- Never push this repository's history to `prism_statistics`. Carry each change over as a diff applied in the public
  checkout (a sibling folder, `PrismStatistics-public`) and committed there, then check that both trees match.
- Make that diff with `git diff --binary --full-index --no-textconv --no-ext-diff`; a docx text-conversion helper
  otherwise corrupts the patch. Scan it for personal paths and emails before applying.
- Push the public copy with `git -c credential.helper= -c 'credential.helper=!gh auth git-credential' push`.

## Building and testing

- Keep `CARGO_TARGET_DIR` a short path (a cmake dependency fails on long ones) and build with `-j 2` to avoid LNK1104
  locked-file link errors on Windows.
- Don't run `cargo fmt` on the workspace; the code isn't rustfmt-formatted and it rewraps everything.
- Interface checks with real keys: drive `prism serve` in headless Chrome over the DevTools protocol from a Node script.
  Say plainly what wasn't covered (a physical keyboard, a screen reader, the installed program).

## Decisions to keep

- `.pstat` (PSTAT-1) is owned by openstage-core and locked; requests for it go in `CORE-REQUESTS.md`.
- Opening a text or workbook file makes only identifiers nominal. Two-code and few-code columns stay scale, are named in
  the opening message, and Data Health offers the change: a non-scale measure changes tree, forest and boosting results
  and the CFA estimator, and changing it on open broke the R reference tests.
- Date variables are numeric with `Variable.date`: Date is days since 1970-01-01, DateTime and Time are seconds (Time
  may pass 24 h or be negative). Exports write ISO text (CSV) or the format's own temporal type (.sav).
- Screens show file names without folders, and paths with the account name masked (`fileName`, `withoutAccount`,
  `maskAccount` in `app/ui/src/format.ts`).
