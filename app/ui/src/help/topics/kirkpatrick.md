# Training Evaluation (Kirkpatrick Levels)

Reports a training program at each of Kirkpatrick's four levels in one result: how people rated it (Reaction), what they learned (Learning), what they do differently on the job (Behavior), and what changed for the organization (Results). Fill in the levels you measured; the others are left out.

## When to use it
- After a workshop, course or onboarding program with a reaction survey, a test before and after, and follow-up measures.
- With answer-sheet results from OpenAssess: open the class's `.pstat` file, add the second administration with Data › Add Cases (it takes `.pstat` files), and use the two-groups boxes for Learning.
- With xAPI statements from a learning record store: open the `.json` export (File › Open data), then Data › Aggregate by learner to get one row per person.
- For one before-and-after comparison on its own, the Paired-Samples T Test gives the same test with more options.

## How to run it
Choose **Analyze › Training Evaluation (Kirkpatrick Levels)**. Move variables into the boxes for the levels you have:
- **Level 1, Reaction: rating items** — the reaction survey's ratings.
- **Level 2, Learning: before and after** — pairs of scores for the same people, the earlier one first. Or, when the people can't be matched, **score of two groups** and **which administration**, with the codes for before and after below.
- **Level 3, Behavior** and **Level 4, Results** — before-and-after pairs, or single measures (such as a follow-up rating or an outcome after the training only).
- **Level 5, Return on investment** (optional) — switch it on below the boxes to value the Level 4 before-and-after changes in money and set them against the cost. See *Return on investment* below.

To get started, open **File › Open Example Data › Training evaluation**: 60 employees measured at every level. The same dialog offers it as a blank template with the variables and their labels, ready for your own data.

## Options
- **Highest rating on the scale** and **Favorable from**: by default, the highest rating given and the top two points of the scale (4 and 5 on a five-point scale).
- **Test points possible**: gives the normalized gain at Level 2.
- **Code for before** and **Code for after**: for two groups.
- **Confidence interval (%)**: 95.

## Return on investment (Level 5)
Level 5 asks whether the changes at Level 4 were worth what the training cost. It needs at least one Level 4 before-and-after pair. Switch on **Level 5, Return on investment** and give:
- **Money per unit more of each Level 4 pair**: one value per pair, in order, separated by commas. Use a negative value when less is better: if each error costs 45, type −45, so a drop in errors counts as a benefit.
- **The cost**: type the whole cost in **Cost of the training (total)**, or move a variable with each participant's cost into **Level 5, ROI: cost per participant**.
- **How much of the change is due to the training**, one of:
  - **A share I type**: the same percentage for everyone.
  - **Participants' own estimates**: two variables, each person's estimate of the share due to the training and their confidence in that estimate, both 0 to 100. The credit is their product (an estimate of 60% held with 50% confidence credits 30%).
  - **A comparison group**: a variable saying who was trained, with the trained group's code. The comparison group's mean change is taken off each trained person's change.
- **Each results measure covers (months)**: 1 for a monthly count, 12 for a yearly one.
- **Months of benefit counted**: 12 by default. Counting one year only is the cautious custom.
- **Currency sign**: $ by default.

You get the benefit from each measure, the benefits counted, the costs, the net benefit, the benefit-cost ratio (benefits / costs), the ROI ((benefits − costs) / costs × 100) and the payback in months, with percentile bootstrap intervals over participants. A participant without the Level 4 data counts as no benefit.

Most of an ROI comes from figures typed in rather than measured: the money value of a unit, the share credited to the training and the months counted. The table's note and the paragraph name each of them, and the interval covers only which participants happened to be measured, not those choices. Try other reasonable values to see how much the ROI moves.

## What you get
- **Summary by level**: one line per measure, with its N.
- **Level 1**: each item's N, mean, SD and percent favorable; the scale mean (each person's mean rating) and Cronbach's alpha of the items.
- **Level 2**: before and after means and SDs, the mean gain with its confidence interval, the paired t test and Cohen's *d_z* (the mean gain over the SD of the gains). With the points possible, Hake's normalized gain, (after − before) / (possible − before): the share of the possible improvement that was made, for the means and as the mean of each person's. For two groups: Welch's t test and Cohen's *d* with the pooled SD.
- **Levels 3 and 4**: the same comparison for pairs, and N, mean, SD, lowest and highest for single measures.
- **Level 5**: the return on investment, as described above.

Each level uses the cases complete on its own measures, so the levels can have different N.

## Notes
A rise from before to after shows change, not that the training caused it: other events at work, practice with the test and regression toward the mean move scores too. The report says so in its checks. A comparison group that didn't take the training is what separates the training's effect from the rest.

## Checked against
R: `t.test` (paired and Welch) and base R for the rest, on the Training evaluation example data. Level 5: figures worked out by hand on small data sets, one for each way of crediting the change.
