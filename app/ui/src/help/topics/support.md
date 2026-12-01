# Create Support Bundle

Makes a file to send with a question about a problem: what someone helping you needs to know, with none of your data in it.

## When to use it
- PrismStatistics showed an error you don't understand, or an analysis behaved unexpectedly, and you are asking for help.

## How to run it
Choose **Help › Create Support Bundle…**, tick the parts to include, read what will be saved in the box below them, and choose **Save…**. PrismStatistics never sends the file anywhere; you attach it to your message yourself.

## What can go in
- **Program and computer:** the PrismStatistics version, the operating system and processor, how many processors, and the memory free.
- **The open project's shape:** how many cases and variables of each kind (numeric, text, dates; nominal, ordinal, scale), which commands were run and how often, and each result's method, method version, whether it was computed and how many cases it had. No variable names, labels, values, file names or settings.
- **Your preferences:** text size, how Data View opens, the confidence level new dialogs start with, and the like.
- **Recent error messages** (off unless you tick it): the last messages for commands that failed, with folders under your user account masked. A message can name a variable or quote a value, so read them in the box before you save.

## Good to know
Error messages are kept only while the window is open, never on disk. The bundle is plain text (JSON), so you can open it in any text editor and remove anything before you send it.
