# Saving, backups and recovery

## Projects

**File › Save project** (Ctrl+S) saves everything in one .pstat file:

- the data and the variable definitions
- every result
- the report layout
- the record of operations

**File › Save project as…** (Ctrl+Shift+S) saves a copy under a new name. Double-clicking a .pstat file opens it in PrismStatistics.

## How saving protects your file

A save never writes over your project directly. PrismStatistics first writes the new version to a temporary file beside it. It makes sure the file reached the disk and reads it back to check it. Only then does it put the new version in place.

If the computer loses power during a save, you still have either the old file or the new one. You never get a damaged mix of the two. The temporary file a stopped save leaves behind (name.pstat.….saving) is removed the next time the project is opened or saved, once it is an hour old, so a save still running in another window is never touched.

## Projects from other versions

A project saved by an older version opens as usual. A note says which version saved it, which results are out of date here because a method or a default changed (every result is kept; **Run again** updates it), and that the first save keeps the file as it was as the backup.

A project saved by a newer version in the same format also opens, with a note listing anything in it this version doesn't know, which saving here would leave out (the backup keeps the file as it was).

A project saved in a **newer project format** opens **read-only** when this version can read it: the title bar says **Read-only**, and you can look, run analyses and export, but not save it, so nothing this version can't read is lost. Update PrismStatistics to change it.

## Backups

Each save keeps the version it replaces beside the project as a backup. For example, saving `study.pstat` keeps the previous version as `study.backup.pstat`. If you saved something by mistake, open the backup with **File › Open project…**.

Only one backup is kept. A damaged file is never kept as the backup.

## Recovering unsaved work

While a project has unsaved changes, PrismStatistics copies it to a recovery folder in your user profile every half minute. If PrismStatistics or the computer stops before you save, the next start offers that copy under **Recover unsaved work**:

- **Open** brings the work back as unsaved. Save it where you want to keep it.
- **Discard** deletes the copy.
- **Decide later** leaves the copy for the next start.

Saving the project removes its recovery copy. Closing with unsaved changes keeps it, so work closed by mistake can be recovered too.

## Storage

**Tools › Settings › Storage** lists what PrismStatistics keeps besides your own files: recovery copies left by windows that closed or crashed, temporary files a stopped save left beside the open project, and the project's backup. **Clear** removes the recovery copies or the temporary files; your data files, projects and backups are never removed there. **Check again** forgets which results are out of date, so each is checked afresh.

## Encrypted projects
PrismStatistics can't encrypt a project yet: the project format is shared with other tools, and an encrypted variant
is waiting on that shared format. Until then, keep projects with sensitive data in an encrypted place: the disk
encryption built into your computer's operating system, or an encrypted folder or drive, and share them only through
a channel your institution approves.
