# Assignments

An instructor's assignment kept in a project: instructions, the procedures it allows, questions with answer keys, and practice data for each student. Students open the saved project, answer in it, and hand it back with their record.

## Setting one (instructor)
Open or make the data, choose **Tools › Teaching › Assignment**, then **Set an assignment**:
- **Title** and **Instructions**.
- **Procedures it allows**: tick the analyses the assignment uses. Others are dimmed in the menus and refused while the assignment is in the project. With none ticked, every procedure is allowed.
- **Questions**: each has a number, the question, a key and a **tolerance**. The key is a number, or an analysis written as a script line (paste it from the analysis dialog) and the result value to read from it, such as `score.mean`; then each student's key is worked out from their own data. An answer counts when it is within the tolerance of the key, or within that share of the key when **as a share of the key** is ticked.
- **Practice data**: a template and the assignment's seed. Each student's name or ID gives them their own data from it.
- **Passphrase**: locks the assignment. Locked, the keys stay out of sight and only the passphrase changes or removes the assignment.

Save the project and share the file.

## Answering one (student)
Choose **Tools › Teaching › Assignment**. Read the instructions, choose **Get my practice data** when the assignment has it, run the analyses, type each answer and choose **Check**. Each check says whether the answer is within the tolerance, and goes into the process record with the value given, so the instructor sees every try.

## What it isn't
The lock keeps answers out of sight in the program; it isn't a security control, since the project file can be read. The record shows the work done in the project, not how a student reasoned or who did the work.
