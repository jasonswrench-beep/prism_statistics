# Simulations

Draws samples again and again from a population you describe and shows what happens, for teaching sampling, confidence intervals and power. Needs no data.

## When to use it
- To show the **sampling distribution of the mean**: how sample means spread around the population mean, how the spread shrinks as samples grow (σ/√n), and how the distribution of means turns normal even from a skewed population (the central limit theorem).
- To show what a **confidence level** means: how often intervals from repeated samples cover the true mean, and how often they miss.
- To show **power**: how often a two-group t test finds a difference of a given size, beside the power the theory gives.

## How to run it
Choose **Tools › Teaching › Simulations**, pick what to see, describe the population (its shape, mean and SD; for a 0/1 population, the proportion of 1s), the sample size and the number of repetitions, and choose **Simulate**. The seed fixes the draws: the same settings and seed give the same result on every computer, so a class can follow along.

## What you get
- **Sampling**: the mean, SD and skewness of the sample means beside the theory, and a histogram of the means with the normal curve the theory predicts.
- **Coverage**: how many intervals covered the true mean, the coverage rate with its Monte Carlo standard error, and the first 40 intervals drawn against the true mean, with those that miss it marked.
- **Power**: how many tests rejected at your alpha, the simulated power with its Monte Carlo standard error, and the power from the noncentral t distribution (as R's power.t.test computes it).

The Monte Carlo standard error says how far the simulated rate may sit from the long-run rate by chance; more repetitions shrink it. The R export repeats the simulation with R's own generator, so its samples differ from PrismStatistics's but show the same pattern.
