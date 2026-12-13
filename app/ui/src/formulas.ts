// The functions Compute Variable offers (SCR04, DAT-07), each with what it does and an example. The formula language is
// the shared core's (a subset of R's syntax); random draws and dates are PrismStatistics's own, worked out before the
// formula (random.rs, dates.rs). formulas.test.ts checks this list against the engine's.

export interface FormulaFunction {
  name: string;
  /** How it is written, with its arguments. */
  usage: string;
  group: 'Arithmetic' | 'Rounding' | 'Logic and missing values' | 'Across variables' | 'Dates' | 'Random draws';
  does: string;
  example: string;
}

export const FUNCTIONS: FormulaFunction[] = [
  { name: 'abs', usage: 'abs(x)', group: 'Arithmetic', does: 'The value without its sign.', example: 'abs(post - pre)' },
  { name: 'sqrt', usage: 'sqrt(x)', group: 'Arithmetic', does: 'The square root; missing below 0.', example: 'sqrt(reaction_time)' },
  { name: 'exp', usage: 'exp(x)', group: 'Arithmetic', does: 'e to the power x.', example: 'exp(log_income)' },
  { name: 'log', usage: 'log(x) or log(x, base)', group: 'Arithmetic', does: 'The natural logarithm, or the logarithm to a base; missing at 0 or below.', example: 'log(income + 1)' },
  { name: 'ln', usage: 'ln(x)', group: 'Arithmetic', does: 'The natural logarithm, the same as log(x).', example: 'ln(income + 1)' },
  { name: 'log2', usage: 'log2(x)', group: 'Arithmetic', does: 'The base-2 logarithm.', example: 'log2(count)' },
  { name: 'log10', usage: 'log10(x)', group: 'Arithmetic', does: 'The base-10 logarithm.', example: 'log10(population)' },
  { name: 'sin', usage: 'sin(x)', group: 'Arithmetic', does: 'The sine of an angle in radians.', example: 'sin(2 * 3.14159 * month / 12)' },
  { name: 'cos', usage: 'cos(x)', group: 'Arithmetic', does: 'The cosine of an angle in radians.', example: 'cos(2 * 3.14159 * month / 12)' },
  { name: 'tan', usage: 'tan(x)', group: 'Arithmetic', does: 'The tangent of an angle in radians.', example: 'tan(angle)' },
  { name: 'pmin', usage: 'pmin(a, b, …)', group: 'Arithmetic', does: 'The smallest of the values given, case by case; missing if any is missing.', example: 'pmin(score, 100)' },
  { name: 'pmax', usage: 'pmax(a, b, …)', group: 'Arithmetic', does: 'The largest of the values given, case by case; missing if any is missing.', example: 'pmax(score, 0)' },
  { name: 'round', usage: 'round(x) or round(x, digits)', group: 'Rounding', does: "Rounds to whole numbers or to digits after the point, as R does (a 5 rounds to the even digit: round(2.5) is 2).", example: 'round(bmi, 1)' },
  { name: 'floor', usage: 'floor(x)', group: 'Rounding', does: 'The whole number at or below x.', example: 'floor(age)' },
  { name: 'ceiling', usage: 'ceiling(x)', group: 'Rounding', does: 'The whole number at or above x.', example: 'ceiling(hours)' },
  { name: 'trunc', usage: 'trunc(x)', group: 'Rounding', does: 'Drops the part after the point (toward 0).', example: 'trunc(-2.7)' },
  { name: 'ifelse', usage: 'ifelse(test, yes, no)', group: 'Logic and missing values', does: 'yes where the test is true, no where it is false, missing where the test is missing. Tests use == != < <= > >= with & (and), | (or) and ! (not).', example: 'ifelse(age >= 18 & site == "North", 1, 0)' },
  { name: 'is.na', usage: 'is.na(x)', group: 'Logic and missing values', does: '1 where x is missing (empty or a missing-value code), 0 otherwise.', example: 'ifelse(is.na(income), 0, income)' },
  { name: 'as.numeric', usage: 'as.numeric(x)', group: 'Logic and missing values', does: 'Text that is a number as a number; other text is missing. A true or false test as 1 or 0.', example: 'as.numeric(zip_code)' },
  { name: 'rowmean', usage: 'rowmean(a, b, …)', group: 'Across variables', does: "The mean of a case's values on the variables given, leaving out missing ones; missing if all are.", example: 'rowmean(i1, i2, i3, i4)' },
  { name: 'rowsum', usage: 'rowsum(a, b, …)', group: 'Across variables', does: "The sum of a case's values, leaving out missing ones; missing if all are.", example: 'rowsum(q1, q2, q3)' },
  { name: 'rowmin', usage: 'rowmin(a, b, …)', group: 'Across variables', does: "The smallest of a case's values, leaving out missing ones.", example: 'rowmin(t1, t2, t3)' },
  { name: 'rowmax', usage: 'rowmax(a, b, …)', group: 'Across variables', does: "The largest of a case's values, leaving out missing ones.", example: 'rowmax(t1, t2, t3)' },
  { name: 'nmiss', usage: 'nmiss(a, b, …)', group: 'Across variables', does: 'How many of the values given are missing for the case.', example: 'ifelse(nmiss(i1, i2, i3) <= 1, rowmean(i1, i2, i3), NA)' },
  { name: 'mean', usage: 'mean(x)', group: 'Across variables', does: 'The mean of x over all the cases, leaving out missing values: the same for every case. For grand-mean centering.', example: 'score - mean(score)' },
  { name: 'groupmean', usage: 'groupmean(x, group)', group: 'Across variables', does: "The mean of x among the cases in the same group as this case, leaving out missing values; missing when the case has no group. For group-mean centering.", example: 'hours - groupmean(hours, school)' },
  { name: 'rank', usage: 'rank(x)', group: 'Across variables', does: "The case's rank on one variable among all cases: 1 for the smallest, tied values sharing their average rank; a missing value stays missing (as R's rank with na.last = \"keep\").", example: 'rank(score)' },
  { name: 'date', usage: 'date("2026-01-05")', group: 'Dates', does: 'A date written as text, as a number of days, to compare with or subtract from a date variable.', example: 'visit - date("2026-01-01")' },
  { name: 'datetime', usage: 'datetime("2026-01-05 14:30")', group: 'Dates', does: 'A date and time, in seconds.', example: 'arrived >= datetime("2026-01-05 08:00")' },
  { name: 'time', usage: 'time("14:30")', group: 'Dates', does: 'A clock time or span, in seconds.', example: 'finish - start > time("00:30")' },
  { name: 'runif', usage: 'runif(min, max)', group: 'Random draws', does: 'A uniform random number from min up to max (0 and 1 when left out), drawn for every case.', example: 'runif(0, 1) < 0.5' },
  { name: 'rnorm', usage: 'rnorm(mean, sd)', group: 'Random draws', does: 'A random number from a normal distribution (0 and 1 when left out).', example: 'round(rnorm(100, 15))' },
  { name: 'rbinom', usage: 'rbinom(size, prob)', group: 'Random draws', does: 'The number of successes in size trials, each with probability prob.', example: 'rbinom(10, 0.3)' },
  { name: 'rpois', usage: 'rpois(mean)', group: 'Random draws', does: 'A random count from a Poisson distribution with this mean.', example: 'rpois(4)' },
];

/** Whether a formula draws random numbers, as the engine decides (outside quoted text and backtick names). */
export function drawsRandom(formula: string): boolean {
  const bare = formula.replace(/"(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'|`[^`]*`/g, '');
  return /(^|[^A-Za-z0-9._])(runif|rnorm|rbinom|rpois)\s*\(/.test(bare);
}
