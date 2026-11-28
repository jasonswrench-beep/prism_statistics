# Performance baseline (PERF-01)

The product specification's proposed targets (section 19, PERF-01), measured by `crates/prism-api/tests/performance.rs`.
Run it again with:

```text
cargo test --release -p prism-api --test performance -- --ignored --nocapture
```

`PRISM_PERF_REPORT=<file>` writes the full table (every scenario, with its parse, compute and delivery times and the
working set after it); `PRISM_PERF_CORES` changes the number of cores (default 4).

## Conditions

- **Measured** 2026-11-28 on `main` after commit 2b5de23 (Cargo version 0.2.2, with the unreleased changes), release
  build, Rust 1.99.0.
- **Machine:** the product owner's PC, an Intel Core i9-13900K with 128 GB of memory and an M.2 PCIe SSD, Windows 11
  Home 10.0.26200. The run was held to **4 physical cores** (8 logical processors: 4 performance cores with both of
  their threads), the baseline laptop's count. Those cores are faster than a laptop's, and memory couldn't be limited,
  so the 8 GB and 16 GB scenarios are judged from the peak working set instead.
- **Through the command layer** the window uses (`Session::handle`), timed separately from turning the answer into the
  JSON the window receives. Opening a file is timed from after the file has been read ("after source access").
- **Datasets:** generated, the same on every run. 100,000 cases by 20 numeric variables (a 1 to 10 group code, a 1 to 5
  rating, 18 measurements with three decimals); the same size with 10 numeric, 5 category and 5 free-text variables;
  the numeric data again as .xlsx and .sav; 5,000 by 20 numeric for option updates; 5,000,000 by 10 numeric for the
  grouped summary.

## Results

| Scenario | Proposed target | Measured |
|---|---|---|
| Open a 100,000 × 20 numeric CSV (13 MB) | under 5 s | 0.20 s |
| The same with 10 numeric, 5 category and 5 text variables (24 MB) | under 5 s | 0.25 s |
| The numeric data as .xlsx (12 MB) / as .sav (16 MB) | under 5 s | 0.63 s / 0.02 s |
| Open the saved project (5 MB) | under 5 s | 0.11 s |
| Descriptives of all 20 variables, warm | under 1 s | 0.07 s |
| Core option updates on 5,000 × 20: 12 analyses and charts, warm | under 1 s each | at most 0.12 s (factor analysis with parallel analysis) |
| Grouped summary of 5,000,000 × 10: N, mean and SD of 8 variables in 10 groups | under 30 s (stretch) | 3.6 s |
| Cancel a 10,000-tree random forest | acknowledged within 1 s | the window free again in 0.10 s |
| Edit a cell and undo it, 100,000 cases | | 5 ms |
| Recovery copy (autosave), 100,000 × 20 | | 0.24 s |
| A page of 100 rows for the grid, near the end of 5,000,000 | | under 0.1 ms |

Other timings on 100,000 cases: a 20-variable correlation matrix 0.31 s, a five-predictor regression 0.06 s, saving the
project 0.33 s. Opening the 5,000,000-row CSV (300 MB) takes 5.4 s, and descriptives of 8 of its variables 1.9 s.

**Memory.** The peak working set over the whole run was 1.9 GB, reached while opening the 300 MB, 5,000,000-row CSV:
22% of an 8 GB machine and 11% of a 16 GB one, before the system's own share. The 100,000-case files never took more
than 0.1 GB.

## Fixed on the way

- **Maximum likelihood factor analysis**, and **McDonald's omega** in Reliability (which fits a one-factor model), took
  about a second however few the cases: plain projected gradient descent needed thousands of steps. A projected
  L-BFGS on the same objective, as R's factanal uses L-BFGS-B, reaches the same solution in a few milliseconds.
- **Opening a large text file** held every cell as its own string, then all of them again as columns: the peak for the
  5,000,000-row file was 3.3 GB and it took 9 s. Each column's text is now kept in one buffer until its type is
  decided: 1.9 GB and 5.4 s.

## Not measured here

- Cold start of the installed program to a usable welcome screen (target under 5 s): it needs the installed build.
- Scrolling and selecting in the window's grid: only the engine's page fetch is timed, not the interface.
- A real 4-core laptop, and an 8 GB machine: the specification still recommends a low-end laptop check before release.
- Iterative and resampling models beyond the forest used for cancelling (SEM, mixed models, IRT, MCMC), which the
  specification excludes from the option-update target.
