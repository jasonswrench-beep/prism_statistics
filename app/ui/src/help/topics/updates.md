# Check for Updates

Finds out whether a newer version of PrismStatistics has been published, and installs it if you want it.

## When to use it
- When you want the newest version, or want to go back to the one before.

## How to run it
Choose **Help › Check for Updates**, then **Check now**. PrismStatistics asks the project's newest release on github.com whether it is a newer version. The request carries only what any web request carries (the program's version and the kind of computer), nothing about your data or projects.

**Check for updates once a day**, off unless you turn it on, makes the same check at most once a day and only tells you when a newer version is out; nothing is downloaded until you choose to.

If there is a newer version, the dialog shows its number and what's new. **Download and install** is a second step:
1. The installer is downloaded.
2. Its signature is checked against the maintainer's key, which is built into PrismStatistics, and so is the version it was signed as. A file that doesn't match either is refused, and nothing is installed. PrismStatistics downloads only from the announced version's own release page.
3. Unsaved work is copied to the recovery folder, so it is offered again when PrismStatistics next starts.
4. PrismStatistics closes and the installer runs, for your account only (no administrator rights).

**Return to the previous version** offers the release before this one. It is checked and installed the same way, and only when you confirm. Going back also brings back any problems the newer version fixed, security problems included, so do it only for as long as you need to.

## The teaching release
Under **Which release**, **The teaching release** follows the version a course stays on for its term instead of the newest one, so everyone in a class sees the same screens and gets the same numbers. The check offers that version whether it is newer or older than the copy you have, installs it the same way (downloaded from its own release page, its signature checked), and offers nothing else until the maintainer moves the teaching release, between terms. Choose **The newest release** to go back to following every release.

An assignment says which version the instructor set it with, and the Assignment window notes it when yours is another.

## Notes
- **Help › Numerical Advisories** lists defects found in PrismStatistics's numbers and marks the results they affect.
- A copy that is not set up for updates says so and connects to nothing; download new versions from the project's releases page instead.
- In a web browser (the test server) updates can't be checked; use the installed program.
- Every update installer is also code-signed, so Windows shows who published it.
