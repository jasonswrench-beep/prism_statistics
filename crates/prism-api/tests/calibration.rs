//! Calibration: do the tests reject as often as they say, and do the intervals cover as often as they say?
//!
//! Each case simulates data many times from a model whose truth is known: no effect, for a test's size (how often
//! p < α when the null hypothesis is true), or a known parameter, for an interval's coverage. The rate seen must be
//! within four binomial standard errors of the nominal one, plus a stated slack for methods that are only
//! approximately calibrated at that sample size (a large-sample test, a robust standard error). Tests known to be
//! conservative (exact tests of discrete data) are only checked not to reject too often.
//!
//! `PRISM_CALIBRATION_REPS` sets the number of simulated datasets per case (default 1000), `PRISM_CALIBRATION_ONLY`
//! runs the cases whose name contains it, `PRISM_CALIBRATION_REPORT` writes the table of rates to a file, and
//! `PRISM_CALIBRATION_FIELDS` prints the numeric fields of each case's first result (to find a field's name).

use prism_engine::model::{Column, Dataset, Measure};
use serde_json::{json, Value};

/// A small, good generator (SplitMix64), seeded per case and per simulated dataset, so every run sees the same data.
struct Rng(u64);

impl Rng {
    fn new(case: usize, rep: usize) -> Rng {
        let mut r = Rng(0x9E37_79B9_7F4A_7C15 ^ ((case as u64) << 32) ^ rep as u64);
        r.next();
        r
    }
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn unit(&mut self) -> f64 {
        ((self.next() >> 11) as f64 + 0.5) / ((1u64 << 53) as f64)
    }
    fn normal(&mut self) -> f64 {
        let (u, v) = (self.unit(), self.unit());
        (-2.0 * u.ln()).sqrt() * (2.0 * std::f64::consts::PI * v).cos()
    }
    fn bern(&mut self, p: f64) -> f64 {
        if self.unit() < p { 1.0 } else { 0.0 }
    }
    fn exp(&mut self) -> f64 {
        -self.unit().ln()
    }
    fn poisson(&mut self, mean: f64) -> f64 {
        let (limit, mut k, mut prod) = ((-mean).exp(), 0.0, self.unit());
        while prod > limit {
            k += 1.0;
            prod *= self.unit();
        }
        k
    }
}

/// A dataset of numeric columns; the names in `nominal` are marked nominal (groups and factors).
fn data(cols: Vec<(&str, Vec<f64>)>, nominal: &[&str]) -> Dataset {
    let mut ds = Dataset::new("simulated");
    for (name, values) in cols {
        ds.add_variable(name, Column::Numeric(values.into_iter().map(|v| if v.is_nan() { None } else { Some(v) }).collect())).unwrap();
        if nominal.contains(&name) {
            ds.variable_mut(name).unwrap().measure = Measure::Nominal;
        }
    }
    ds
}

/// What one simulated dataset is checked for.
#[derive(Clone)]
enum Event {
    /// The field (a p value) is below α: a rejection.
    Below(&'static str, f64),
    /// The interval between two fields holds the true value. An empty name is an unbounded end (a one-sided interval).
    Covers(&'static str, &'static str, f64),
}

#[derive(Clone)]
struct Check {
    label: &'static str,
    /// Which result of the analysis, when it gives several.
    part: usize,
    event: Event,
    /// The rate it should have: α for a test, the level for an interval.
    nominal: f64,
    /// Allowed beyond four standard errors, for methods that are only approximately calibrated here.
    slack: f64,
    /// A conservative method: only too many rejections (or too little coverage) is a fault.
    conservative: bool,
}

fn size(label: &'static str, p: &'static str) -> Check {
    Check { label, part: 0, event: Event::Below(p, 0.05), nominal: 0.05, slack: 0.0, conservative: false }
}

fn cover(label: &'static str, lo: &'static str, hi: &'static str, truth: f64) -> Check {
    Check { label, part: 0, event: Event::Covers(lo, hi, truth), nominal: 0.95, slack: 0.0, conservative: false }
}

impl Check {
    fn slack(mut self, s: f64) -> Check {
        self.slack = s;
        self
    }
    fn conservative(mut self) -> Check {
        self.conservative = true;
        self
    }
    fn part(mut self, i: usize) -> Check {
        self.part = i;
        self
    }
    fn at(mut self, alpha: f64) -> Check {
        if let Event::Below(p, _) = self.event {
            self.event = Event::Below(p, alpha);
            self.nominal = alpha;
        }
        self
    }
}

struct Case {
    name: &'static str,
    command: &'static str,
    args: Value,
    make: fn(&mut Rng) -> Dataset,
    checks: Vec<Check>,
}

fn normals(r: &mut Rng, n: usize, mean: f64, sd: f64) -> Vec<f64> {
    (0..n).map(|_| mean + sd * r.normal()).collect()
}

/// Two groups coded 1 and 2 with their outcome values.
fn two_groups(a: Vec<f64>, b: Vec<f64>) -> Dataset {
    let g: Vec<f64> = a.iter().map(|_| 1.0).chain(b.iter().map(|_| 2.0)).collect();
    let y: Vec<f64> = a.into_iter().chain(b).collect();
    data(vec![("y", y), ("g", g)], &["g"])
}

/// `k` groups of `n` each, coded 1 to k, with the given means and SDs.
fn groups(r: &mut Rng, sizes: &[usize], means: &[f64], sds: &[f64]) -> Dataset {
    let (mut y, mut g) = (Vec::new(), Vec::new());
    for (i, n) in sizes.iter().enumerate() {
        for _ in 0..*n {
            y.push(means[i] + sds[i] * r.normal());
            g.push(i as f64 + 1.0);
        }
    }
    data(vec![("y", y), ("g", g)], &["g"])
}

/// n pairs from a bivariate normal with correlation rho.
fn bivariate(r: &mut Rng, n: usize, rho: f64) -> (Vec<f64>, Vec<f64>) {
    (0..n)
        .map(|_| {
            let (a, b) = (r.normal(), r.normal());
            (a, rho * a + (1.0 - rho * rho).sqrt() * b)
        })
        .unzip()
}

/// k parallel items: a common factor with loading √ρ plus noise, so every pair correlates ρ.
fn parallel_items(r: &mut Rng, n: usize, k: usize, rho: f64) -> Vec<Vec<f64>> {
    let mut cols = vec![Vec::with_capacity(n); k];
    for _ in 0..n {
        let f = r.normal();
        for c in cols.iter_mut() {
            c.push(rho.sqrt() * f + (1.0 - rho).sqrt() * r.normal());
        }
    }
    cols
}

fn cases() -> Vec<Case> {
    vec![
        Case {
            name: "one-sample t",
            command: "ttest_one_sample",
            args: json!({ "test_variables": ["y"], "test_value": 10 }),
            make: |r| data(vec![("y", normals(r, 15, 10.0, 2.0))], &[]),
            checks: vec![size("size", "p"), size("size at 1%", "p").at(0.01), cover("interval for the mean difference", "ci.lower", "ci.upper", 0.0)],
        },
        Case {
            name: "one-sample t, one-sided",
            command: "ttest_one_sample",
            args: json!({ "test_variables": ["y"], "test_value": 10, "alternative": "greater" }),
            make: |r| data(vec![("y", normals(r, 15, 10.0, 2.0))], &[]),
            checks: vec![size("size", "p"), cover("one-sided interval", "ci.lower", "", 0.0)],
        },
        Case {
            name: "paired t",
            command: "ttest_paired",
            args: json!({ "pairs": [["a", "b"]] }),
            make: |r| {
                let (a, b) = bivariate(r, 20, 0.6);
                data(vec![("a", a), ("b", b)], &[])
            },
            checks: vec![size("size", "p"), cover("interval for the mean difference", "ci.lower", "ci.upper", 0.0)],
        },
        Case {
            name: "independent t, Welch, unequal variances and sizes",
            command: "ttest_independent",
            args: json!({ "test_variables": ["y"], "grouping_variable": "g", "groups": [1, 2] }),
            make: |r| {
                let (a, b) = (normals(r, 12, 5.0, 3.0), normals(r, 36, 5.0, 1.0));
                two_groups(a, b)
            },
            checks: vec![size("size", "p"), cover("interval for the difference", "ci.lower", "ci.upper", 0.0)],
        },
        Case {
            name: "independent t, Student",
            command: "ttest_independent",
            args: json!({ "test_variables": ["y"], "grouping_variable": "g", "groups": [1, 2], "estimator": "student" }),
            make: |r| {
                let (a, b) = (normals(r, 10, 0.0, 1.0), normals(r, 25, 0.0, 1.0));
                two_groups(a, b)
            },
            checks: vec![size("size", "p"), cover("interval for the difference", "ci.lower", "ci.upper", 0.0)],
        },
        Case {
            name: "one-way ANOVA",
            command: "anova_oneway",
            args: json!({ "dependent": ["y"], "factor": "g", "post_hoc": "tukey" }),
            make: |r| groups(r, &[10, 10, 10, 10], &[0.0; 4], &[1.0; 4]),
            checks: vec![size("F test", "p"), size("Welch F test", "welch.p").slack(0.01), size("Levene's test (Brown-Forsythe, from the medians)", "levene.p").conservative()],
        },
        Case {
            name: "one-way ANOVA, Welch, unequal variances",
            command: "anova_oneway",
            args: json!({ "dependent": ["y"], "factor": "g", "estimator": "welch" }),
            make: |r| groups(r, &[8, 15, 30], &[0.0; 3], &[3.0, 1.5, 1.0]),
            checks: vec![size("Welch F test", "welch.p").slack(0.01)],
        },
        Case {
            name: "correlation, no correlation",
            command: "correlation",
            args: json!({ "variables": ["a", "b"], "coefficients": ["pearson", "spearman", "kendall"] }),
            make: |r| {
                let (a, b) = bivariate(r, 25, 0.0);
                data(vec![("a", a), ("b", b)], &[])
            },
            checks: vec![size("Pearson", "pair.1.2.p"), size("Spearman", "pair.1.2.p").part(1), size("Kendall", "pair.1.2.p").part(2)],
        },
        Case {
            name: "correlation interval, rho = 0.5",
            command: "correlation",
            args: json!({ "variables": ["a", "b"] }),
            make: |r| {
                let (a, b) = bivariate(r, 40, 0.5);
                data(vec![("a", a), ("b", b)], &[])
            },
            checks: vec![cover("Fisher z interval", "pair.1.2.ci.lower", "pair.1.2.ci.upper", 0.5).slack(0.01)],
        },
        Case {
            name: "regression",
            command: "regression",
            args: json!({ "dependent": "y", "covariates": ["x", "z"] }),
            make: |r| {
                let x = normals(r, 30, 0.0, 1.0);
                let z = normals(r, 30, 0.0, 1.0);
                let y = x.iter().map(|x| 1.0 + 0.5 * x + r.normal()).collect();
                data(vec![("y", y), ("x", x), ("z", z)], &[])
            },
            checks: vec![size("t test of a coefficient that is zero", "term.2.p"), cover("interval for a slope of 0.5", "term.1.ci.lower", "term.1.ci.upper", 0.5), size("Breusch-Pagan test", "bp.p").slack(0.01)],
        },
        Case {
            name: "regression, HC3 with unequal error variance",
            command: "regression",
            args: json!({ "dependent": "y", "covariates": ["x"], "robust": "hc3" }),
            make: |r| {
                let x = normals(r, 60, 0.0, 1.0);
                let y = x.iter().map(|x| 1.0 + (0.3 + x.abs()) * r.normal()).collect();
                data(vec![("y", y), ("x", x)], &[])
            },
            checks: vec![size("robust t test of a zero slope", "term.1.p").slack(0.01), cover("robust interval for the slope", "term.1.ci.lower", "term.1.ci.upper", 0.0).slack(0.01), size("robust overall F test", "robust.p").slack(0.01).slack(0.01)],
        },
        Case {
            name: "factorial ANOVA",
            command: "anova_factorial",
            args: json!({ "dependent": "y", "factors": ["a", "b"], "interactions": true, "ss_type": "3" }),
            make: |r| {
                let (mut y, mut a, mut b) = (Vec::new(), Vec::new(), Vec::new());
                for i in 0..2 {
                    for j in 0..3 {
                        for _ in 0..(6 + 2 * j) {
                            y.push(r.normal());
                            a.push(i as f64 + 1.0);
                            b.push(j as f64 + 1.0);
                        }
                    }
                }
                data(vec![("y", y), ("a", a), ("b", b)], &["a", "b"])
            },
            checks: vec![size("main effect", "effect.1.p"), size("interaction", "effect.3.p")],
        },
        Case {
            name: "repeated-measures ANOVA",
            command: "rm_anova",
            args: json!({ "measures": ["m1", "m2", "m3", "m4"], "factor_name": "time", "correction": "huynh_feldt" }),
            make: |r| {
                let cols = parallel_items(r, 20, 4, 0.5);
                data(vec![("m1", cols[0].clone()), ("m2", cols[1].clone()), ("m3", cols[2].clone()), ("m4", cols[3].clone())], &[])
            },
            checks: vec![size("within-subjects F", "within.p"), size("Huynh-Feldt corrected F", "within.hf.p"), size("Greenhouse-Geisser corrected F", "within.gg.p").conservative(), size("Mauchly's test", "mauchly.p").slack(0.01)],
        },
        Case {
            name: "logistic regression",
            command: "logistic",
            args: json!({ "dependent": "y", "event": "1", "covariates": ["x", "z"] }),
            make: |r| {
                let x = normals(r, 150, 0.0, 1.0);
                let z = normals(r, 150, 0.0, 1.0);
                let y = x.iter().map(|x| r.bern(1.0 / (1.0 + (-(-0.5 + 0.8 * x)).exp()))).collect();
                data(vec![("y", y), ("x", x), ("z", z)], &[])
            },
            checks: vec![size("Wald test of a zero coefficient", "term.2.p").slack(0.01), cover("profile interval for an odds ratio of e^0.8", "term.1.or.lower", "term.1.or.upper", 0.8f64.exp()).slack(0.01), cover("Wald interval for an odds ratio of e^0.8", "term.1.or.wald.lower", "term.1.or.wald.upper", 0.8f64.exp()).slack(0.015), size("likelihood-ratio test of a zero coefficient", "pred.2.p").slack(0.01), size("Hosmer-Lemeshow test", "hl.p").slack(0.015)],
        },
        Case {
            name: "Poisson regression",
            command: "count_regression",
            args: json!({ "dependent": "y", "family": "poisson", "covariates": ["x", "z"] }),
            make: |r| {
                let x = normals(r, 80, 0.0, 1.0);
                let z = normals(r, 80, 0.0, 1.0);
                let y = x.iter().map(|x| r.poisson((0.5 + 0.4 * x).exp())).collect();
                data(vec![("y", y), ("x", x), ("z", z)], &[])
            },
            checks: vec![size("Wald test of a zero coefficient", "term.2.p").slack(0.01), cover("interval for a rate ratio of e^0.4", "term.1.ratio.lower", "term.1.ratio.upper", 0.4f64.exp()).slack(0.01)],
        },
        Case {
            name: "Cox regression",
            command: "cox_regression",
            args: json!({ "time": "t", "status": "d", "events": [1], "covariates": ["x"] }),
            make: |r| {
                let x = normals(r, 80, 0.0, 1.0);
                let (mut t, mut d) = (Vec::new(), Vec::new());
                for _ in 0..80 {
                    let (event, censor) = (r.exp(), 1.5 * r.exp());
                    t.push(event.min(censor));
                    d.push(if event <= censor { 1.0 } else { 0.0 });
                }
                data(vec![("t", t), ("d", d), ("x", x)], &[])
            },
            checks: vec![size("Wald test of a zero coefficient", "term.1.p").slack(0.01), size("likelihood-ratio test", "lr.p").slack(0.01), size("score test", "score.p").slack(0.01), cover("interval for a hazard ratio of 1", "term.1.hr.lower", "term.1.hr.upper", 1.0).slack(0.01)],
        },
        Case {
            name: "chi-square test of independence",
            command: "crosstabs",
            args: json!({ "row": "a", "column": "b", "chi_square": true, "fisher": false }),
            make: |r| {
                let a: Vec<f64> = (0..150).map(|_| 1.0 + r.bern(0.4)).collect();
                let b: Vec<f64> = (0..150).map(|_| { let u = r.unit(); if u < 0.3 { 1.0 } else if u < 0.7 { 2.0 } else { 3.0 } }).collect();
                data(vec![("a", a), ("b", b)], &["a", "b"])
            },
            checks: vec![size("Pearson chi-square", "p").slack(0.01), size("likelihood-ratio G²", "g2.p").slack(0.01)],
        },
        Case {
            name: "Fisher's exact test",
            command: "crosstabs",
            args: json!({ "row": "a", "column": "b", "chi_square": true, "fisher": true }),
            make: |r| {
                let a: Vec<f64> = (0..30).map(|_| 1.0 + r.bern(0.5)).collect();
                let b: Vec<f64> = (0..30).map(|_| 1.0 + r.bern(0.4)).collect();
                data(vec![("a", a), ("b", b)], &["a", "b"])
            },
            checks: vec![size("Fisher's exact test", "fisher.p").conservative(), cover("interval for an odds ratio of 1", "fisher.or.lower", "fisher.or.upper", 1.0).conservative()],
        },
        Case {
            name: "McNemar",
            command: "mcnemar",
            args: json!({ "pairs": [["a", "b"]] }),
            make: |r| {
                let (mut a, mut b) = (Vec::new(), Vec::new());
                for _ in 0..80 {
                    let u = r.unit();
                    let (x, y) = if u < 0.3 { (1.0, 1.0) } else if u < 0.5 { (1.0, 0.0) } else if u < 0.7 { (0.0, 1.0) } else { (0.0, 0.0) };
                    a.push(x);
                    b.push(y);
                }
                data(vec![("a", a), ("b", b)], &["a", "b"])
            },
            checks: vec![size("McNemar's test (continuity corrected)", "p").conservative(), size("exact McNemar test", "p.exact").conservative(), size("McNemar's test (uncorrected)", "p.uncorrected").slack(0.01)],
        },
        Case {
            name: "chi-square goodness of fit",
            command: "chisq_gof",
            args: json!({ "variable": "a", "expected": [1, 2, 2] }),
            make: |r| {
                let a = (0..100).map(|_| { let u = r.unit(); if u < 0.2 { 1.0 } else if u < 0.6 { 2.0 } else { 3.0 } }).collect();
                data(vec![("a", a)], &["a"])
            },
            checks: vec![size("chi-square", "p").slack(0.01)],
        },
        Case {
            name: "binomial test and interval",
            command: "binomial",
            args: json!({ "variables": ["a"], "test_proportion": 0.3, "success": "1", "level": 0.95 }),
            make: |r| data(vec![("a", (0..40).map(|_| r.bern(0.3)).collect())], &["a"]),
            checks: vec![size("exact binomial test", "p").conservative(), cover("interval for the proportion", "ci.lower", "ci.upper", 0.3).conservative()],
        },
        Case {
            name: "Mann-Whitney",
            command: "mann_whitney",
            args: json!({ "test_variables": ["y"], "grouping_variable": "g", "groups": [1, 2] }),
            make: |r| {
                let a = (0..12).map(|_| r.exp()).collect();
                let b = (0..18).map(|_| r.exp()).collect();
                two_groups(a, b)
            },
            checks: vec![size("Mann-Whitney U", "p")],
        },
        Case {
            name: "Wilcoxon signed rank",
            command: "wilcoxon",
            args: json!({ "pairs": [["a", "b"]] }),
            make: |r| {
                let a: Vec<f64> = normals(r, 18, 0.0, 1.0);
                let b = a.iter().map(|a| a + 0.7 * r.normal()).collect();
                data(vec![("a", a), ("b", b)], &[])
            },
            checks: vec![size("signed-rank test", "p")],
        },
        Case {
            name: "sign test",
            command: "sign_test",
            args: json!({ "pairs": [["a", "b"]] }),
            make: |r| {
                let a: Vec<f64> = normals(r, 25, 0.0, 1.0);
                let b = a.iter().map(|a| a + r.normal()).collect();
                data(vec![("a", a), ("b", b)], &[])
            },
            checks: vec![size("sign test", "p").conservative()],
        },
        Case {
            name: "Kruskal-Wallis",
            command: "kruskal",
            args: json!({ "dependent": ["y"], "factor": "g" }),
            make: |r| groups(r, &[10, 12, 14], &[0.0; 3], &[1.0; 3]),
            checks: vec![size("Kruskal-Wallis H", "p").slack(0.01)],
        },
        Case {
            name: "Friedman",
            command: "friedman",
            args: json!({ "variables": ["m1", "m2", "m3"] }),
            make: |r| {
                let cols = parallel_items(r, 20, 3, 0.4);
                data(vec![("m1", cols[0].clone()), ("m2", cols[1].clone()), ("m3", cols[2].clone())], &[])
            },
            checks: vec![size("Friedman", "p").slack(0.01)],
        },
        Case {
            name: "two-sample Kolmogorov-Smirnov",
            command: "ks2",
            args: json!({ "test_variables": ["y"], "grouping_variable": "g", "groups": [1, 2] }),
            make: |r| {
                let (a, b) = (normals(r, 15, 0.0, 1.0), normals(r, 20, 0.0, 1.0));
                two_groups(a, b)
            },
            checks: vec![size("KS test", "p").conservative()],
        },
        Case {
            name: "Yuen's trimmed t",
            command: "yuen",
            args: json!({ "test_variables": ["y"], "grouping_variable": "g", "groups": [1, 2], "trim": 0.2 }),
            make: |r| {
                let (a, b) = (normals(r, 20, 0.0, 2.0), normals(r, 30, 0.0, 1.0));
                two_groups(a, b)
            },
            checks: vec![size("Yuen's test", "p").slack(0.01), cover("interval for the difference", "ci.lower", "ci.upper", 0.0).slack(0.01)],
        },
        Case {
            name: "Shapiro-Wilk",
            command: "explore",
            args: json!({ "dependent": ["y"], "normality": true }),
            make: |r| data(vec![("y", normals(r, 30, 0.0, 1.0))], &[]),
            checks: vec![size("Shapiro-Wilk", "group.1.sw.p"), size("Kolmogorov-Smirnov (Lilliefors)", "group.1.ks.p").conservative()],
        },
        Case {
            name: "Cronbach's alpha",
            command: "reliability",
            args: json!({ "items": ["i1", "i2", "i3", "i4"], "level": 0.95 }),
            make: |r| {
                let c = parallel_items(r, 60, 4, 0.4);
                data(vec![("i1", c[0].clone()), ("i2", c[1].clone()), ("i3", c[2].clone()), ("i4", c[3].clone())], &[])
            },
            // Four parallel items correlating 0.4: alpha = 4(0.4) / (1 + 3(0.4)).
            checks: vec![cover("interval for alpha", "alpha.ci.lower", "alpha.ci.upper", 1.6 / 2.2).slack(0.01)],
        },
        Case {
            name: "partial correlation",
            command: "partial_correlation",
            args: json!({ "variables": ["a", "b"], "controls": ["c"] }),
            make: |r| {
                let c = normals(r, 30, 0.0, 1.0);
                let a = c.iter().map(|c| c + r.normal()).collect();
                let b = c.iter().map(|c| 0.5 * c + r.normal()).collect();
                data(vec![("a", a), ("b", b), ("c", c)], &[])
            },
            checks: vec![size("partial r of zero", "pair.1.2.p")],
        },
        Case {
            name: "ordinal regression",
            command: "ordinal_regression",
            args: json!({ "dependent": "y", "covariates": ["x", "z"] }),
            make: |r| {
                let x = normals(r, 120, 0.0, 1.0);
                let z = normals(r, 120, 0.0, 1.0);
                let y = x
                    .iter()
                    .map(|x| {
                        let u = r.unit();
                        let latent = 0.7 * x + (u / (1.0 - u)).ln();
                        if latent < -1.0 { 1.0 } else if latent < 0.3 { 2.0 } else if latent < 1.5 { 3.0 } else { 4.0 }
                    })
                    .collect();
                data(vec![("y", y), ("x", x), ("z", z)], &["y"])
            },
            checks: vec![size("Wald test of a zero coefficient", "term.2.p").slack(0.01), cover("interval for an odds ratio of e^0.7", "term.1.ratio.lower", "term.1.ratio.upper", 0.7f64.exp()).slack(0.01)],
        },
        Case {
            name: "multinomial regression",
            command: "multinomial_regression",
            args: json!({ "dependent": "y", "reference": "1", "covariates": ["x"] }),
            make: |r| {
                let x = normals(r, 150, 0.0, 1.0);
                let y = x.iter().map(|_| { let u = r.unit(); if u < 0.3 { 1.0 } else if u < 0.7 { 2.0 } else { 3.0 } }).collect();
                data(vec![("y", y), ("x", x)], &["y"])
            },
            checks: vec![size("likelihood-ratio test of a covariate with no effect", "p").slack(0.01), size("Wald test of one category's coefficient", "cat.1.term.1.p").slack(0.01)],
        },
        Case {
            name: "linear mixed model",
            command: "mixed_model",
            args: json!({ "dependent": "y", "covariates": ["x", "z"], "group": "g" }),
            make: |r| {
                let (mut y, mut x, mut z, mut g) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
                for j in 0..15 {
                    let (u, zj) = (r.normal(), r.normal());
                    for _ in 0..6 {
                        let xi = r.normal();
                        y.push(1.0 + 0.5 * xi + u + r.normal());
                        x.push(xi);
                        z.push(zj);
                        g.push(j as f64 + 1.0);
                    }
                }
                data(vec![("y", y), ("x", x), ("z", z), ("g", g)], &["g"])
            },
            checks: vec![size("t test of a group-level coefficient that is zero", "term.2.p").slack(0.01), cover("interval for a slope of 0.5", "term.1.lower", "term.1.upper", 0.5).slack(0.01)],
        },
        Case {
            name: "GEE, exchangeable",
            command: "gee",
            args: json!({ "dependent": "y", "covariates": ["x"], "cluster": "g", "family": "gaussian", "corstr": "exchangeable" }),
            make: |r| {
                let (mut y, mut x, mut g) = (Vec::new(), Vec::new(), Vec::new());
                for j in 0..40 {
                    let u = r.normal();
                    for _ in 0..4 {
                        x.push(r.normal());
                        y.push(u + r.normal());
                        g.push(j as f64 + 1.0);
                    }
                }
                data(vec![("y", y), ("x", x), ("g", g)], &["g"])
            },
            checks: vec![size("robust Wald test of a zero coefficient", "coef.2.p").slack(0.015), size("robust Wald test of a zero intercept, clusters correlated", "coef.1.p").slack(0.015)],
        },
        Case {
            name: "meta-analysis, no heterogeneity",
            command: "meta",
            args: json!({ "effect": "yi", "variance": "vi", "method": "fe" }),
            make: |r| {
                let vi: Vec<f64> = (0..12).map(|_| 0.02 + 0.2 * r.unit()).collect();
                let yi = vi.iter().map(|v| 0.3 + v.sqrt() * r.normal()).collect();
                data(vec![("yi", yi), ("vi", vi)], &[])
            },
            checks: vec![cover("fixed-effect interval for the mean effect", "beta.1.lower", "beta.1.upper", 0.3), size("Q test of heterogeneity", "qe.p")],
        },
        Case {
            name: "meta-analysis, random effects",
            command: "meta",
            args: json!({ "effect": "yi", "variance": "vi", "method": "reml", "knha": true }),
            make: |r| {
                let vi: Vec<f64> = (0..15).map(|_| 0.02 + 0.2 * r.unit()).collect();
                let yi = vi.iter().map(|v| 0.3 + (0.05f64).sqrt() * r.normal() + v.sqrt() * r.normal()).collect();
                data(vec![("yi", yi), ("vi", vi)], &[])
            },
            checks: vec![cover("Knapp-Hartung interval for the mean effect", "beta.1.lower", "beta.1.upper", 0.3).slack(0.015)],
        },
        Case {
            name: "bootstrap interval for a mean",
            command: "bootstrap",
            args: json!({ "statistic": "mean", "variables": ["y"], "resamples": 1000, "seed": 3, "level": 0.95 }),
            make: |r| data(vec![("y", normals(r, 30, 5.0, 2.0))], &[]),
            checks: vec![cover("percentile interval", "row.1.pct.lower", "row.1.pct.upper", 5.0).slack(0.02), cover("BCa interval", "row.1.bca.lower", "row.1.bca.upper", 5.0).slack(0.02)],
        },
        Case {
            name: "permutation test, two groups",
            command: "permutation",
            args: json!({ "test": "two_groups", "variables": ["y"], "group": "g", "groups": [1, 2], "resamples": 999, "exact_limit": 1000, "seed": 5 }),
            make: |r| {
                let (a, b) = (normals(r, 12, 0.0, 1.0), normals(r, 12, 0.0, 1.0));
                two_groups(a, b)
            },
            checks: vec![size("permutation test", "p").slack(0.005)],
        },
        Case {
            name: "log-rank test",
            command: "kaplan_meier",
            args: json!({ "time": "t", "status": "d", "events": [1], "group": "g" }),
            make: |r| {
                let (mut t, mut d, mut g) = (Vec::new(), Vec::new(), Vec::new());
                for i in 0..60 {
                    let (event, censor) = (r.exp(), 2.0 * r.exp());
                    t.push(event.min(censor));
                    d.push(if event <= censor { 1.0 } else { 0.0 });
                    g.push((i % 2) as f64 + 1.0);
                }
                data(vec![("t", t), ("d", d), ("g", g)], &["g"])
            },
            checks: vec![size("log-rank test", "logrank.p").slack(0.01)],
        },
        Case {
            name: "Cohen's kappa, independent raters",
            command: "kappa",
            args: json!({ "rater1": "a", "rater2": "b" }),
            make: |r| {
                let cat = |r: &mut Rng| { let u = r.unit(); if u < 0.3 { 1.0 } else if u < 0.7 { 2.0 } else { 3.0 } };
                let a = (0..80).map(|_| cat(r)).collect();
                let b = (0..80).map(|_| cat(r)).collect();
                data(vec![("a", a), ("b", b)], &["a", "b"])
            },
            checks: vec![size("test of kappa = 0", "p").slack(0.01), cover("interval for kappa = 0", "ci.lower", "ci.upper", 0.0).slack(0.015)],
        },
        Case {
            name: "intraclass correlation",
            command: "icc",
            args: json!({ "raters": ["r1", "r2", "r3"], "model": "two_way", "kind": "consistency", "unit": "single", "level": 0.95 }),
            make: |r| {
                let mut cols = vec![Vec::new(), Vec::new(), Vec::new()];
                for _ in 0..30 {
                    let s = r.normal();
                    for (k, c) in cols.iter_mut().enumerate() {
                        c.push(s + 0.5 * k as f64 + r.normal());
                    }
                }
                data(vec![("r1", cols[0].clone()), ("r2", cols[1].clone()), ("r3", cols[2].clone())], &[])
            },
            // Subject and error variances are both 1, so the single-rater consistency ICC is 1 / (1 + 1).
            checks: vec![cover("interval for an ICC of 0.5", "ci.lower", "ci.upper", 0.5)],
        },
        Case {
            name: "Ljung-Box test of white noise",
            command: "ts_acf",
            args: json!({ "variable": "y", "lags": 10 }),
            make: |r| data(vec![("y", normals(r, 100, 0.0, 1.0))], &[]),
            checks: vec![size("Ljung-Box test", "lb.p").slack(0.01)],
        },
        Case {
            name: "trimmed-means ANOVA",
            command: "trimmed_anova",
            args: json!({ "dependent": ["y"], "factor": "g", "trim": 0.2 }),
            make: |r| groups(r, &[15, 20, 25], &[0.0; 3], &[2.0, 1.0, 1.0]),
            checks: vec![size("Welch-type test of trimmed means", "p").slack(0.015)],
        },
        Case {
            name: "Yuen's paired trimmed t",
            command: "yuen_paired",
            args: json!({ "pairs": [["a", "b"]], "trim": 0.2 }),
            make: |r| {
                let (a, b) = bivariate(r, 25, 0.5);
                data(vec![("a", a), ("b", b)], &[])
            },
            checks: vec![size("paired trimmed t", "p").slack(0.01), cover("interval for the trimmed mean difference", "ci.lower", "ci.upper", 0.0).slack(0.01)],
        },
        Case {
            name: "median test",
            command: "median_test",
            args: json!({ "dependent": ["y"], "factor": "g" }),
            make: |r| groups(r, &[15, 15, 20], &[0.0; 3], &[1.0; 3]),
            checks: vec![size("median test", "p").conservative()],
        },
        Case {
            name: "runs test",
            command: "runs",
            args: json!({ "variables": ["y"], "cut": "median" }),
            make: |r| data(vec![("y", normals(r, 40, 0.0, 1.0))], &[]),
            checks: vec![size("runs test", "p").slack(0.01)],
        },
        Case {
            name: "Cochran's Q",
            command: "cochran",
            args: json!({ "variables": ["a", "b", "c"] }),
            make: |r| {
                let mut cols = vec![Vec::new(), Vec::new(), Vec::new()];
                for _ in 0..50 {
                    let p = 0.2 + 0.6 * r.unit();
                    for c in cols.iter_mut() {
                        c.push(r.bern(p));
                    }
                }
                data(vec![("a", cols[0].clone()), ("b", cols[1].clone()), ("c", cols[2].clone())], &["a", "b", "c"])
            },
            checks: vec![size("Cochran's Q", "p").slack(0.01)],
        },
        Case {
            name: "MANOVA",
            command: "manova",
            args: json!({ "dependent": ["a", "b", "c"], "factor": "g", "test": "wilks" }),
            make: |r| {
                let (mut a, mut b, mut c, mut g) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
                for i in 0..36 {
                    let f = r.normal();
                    a.push(f + r.normal());
                    b.push(0.5 * f + r.normal());
                    c.push(r.normal());
                    g.push((i % 3) as f64 + 1.0);
                }
                data(vec![("a", a), ("b", b), ("c", c), ("g", g)], &["g"])
            },
            checks: vec![size("Wilks' lambda", "wilks.p"), size("Pillai's trace", "pillai.p"), size("Box's M", "boxm.p").slack(0.01)],
        },
    ]
}

fn rate_ok(c: &Check, rate: f64, reps: usize) -> (bool, f64, f64) {
    let se = (c.nominal * (1.0 - c.nominal) / reps as f64).sqrt();
    let (lo, hi) = (c.nominal - 4.0 * se - c.slack, c.nominal + 4.0 * se + c.slack);
    let ok = match (&c.event, c.conservative) {
        // A conservative test may reject less often, a conservative interval cover more often.
        (Event::Below(..), true) => rate <= hi,
        (Event::Covers(..), true) => rate >= lo,
        _ => rate >= lo && rate <= hi,
    };
    (ok, lo, hi)
}

#[test]
fn tests_and_intervals_are_calibrated() {
    let reps: usize = std::env::var("PRISM_CALIBRATION_REPS").ok().and_then(|v| v.parse().ok()).unwrap_or(1000);
    let only = std::env::var("PRISM_CALIBRATION_ONLY").ok();
    let fields = std::env::var("PRISM_CALIBRATION_FIELDS").is_ok();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let mut lines = vec![format!("{reps} simulated datasets per case"), String::new()];
    let mut problems = Vec::new();
    for (ci, case) in cases().into_iter().enumerate() {
        if only.as_deref().is_some_and(|o| !case.name.contains(o)) {
            continue;
        }
        if fields {
            let ds = (case.make)(&mut Rng::new(ci, 0));
            match prism_api::run_command(&ds, case.command, &case.args) {
                Ok(bs) => {
                    for (k, b) in bs.iter().enumerate() {
                        let names: Vec<String> = b.fields.iter().filter(|(_, v)| matches!(v, prism_engine::result::Field::Number(_))).map(|(k, _)| k.clone()).collect();
                        eprintln!("{} #{k}: {}", case.name, names.join(" "));
                    }
                }
                Err(e) => eprintln!("{}: {e}", case.name),
            }
            continue;
        }
        // For each check: (events, datasets it could be judged on).
        let next = std::sync::atomic::AtomicUsize::new(0);
        let counts: Vec<Vec<(usize, usize)>> = std::thread::scope(|s| {
            let workers: Vec<_> = (0..threads)
                .map(|_| {
                    s.spawn(|| {
                        let mut mine = vec![(0usize, 0usize); case.checks.len()];
                        loop {
                            let rep = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            if rep >= reps {
                                break;
                            }
                            let ds = (case.make)(&mut Rng::new(ci, rep));
                            let Ok(bs) = prism_api::run_command(&ds, case.command, &case.args) else { continue };
                            for (k, c) in case.checks.iter().enumerate() {
                                let Some(b) = bs.get(c.part) else { continue };
                                let hit = match c.event {
                                    Event::Below(p, alpha) => b.number(p).filter(|p| p.is_finite()).map(|p| p < alpha),
                                    Event::Covers(lo, hi, truth) => match (if lo.is_empty() { Some(f64::NEG_INFINITY) } else { b.number(lo) }, if hi.is_empty() { Some(f64::INFINITY) } else { b.number(hi) }) {
                                        (Some(lo), Some(hi)) if !lo.is_nan() && !hi.is_nan() => Some(lo <= truth && truth <= hi),
                                        _ => None,
                                    },
                                };
                                if let Some(hit) = hit {
                                    mine[k].1 += 1;
                                    mine[k].0 += hit as usize;
                                }
                            }
                        }
                        mine
                    })
                })
                .collect();
            workers.into_iter().map(|w| w.join().unwrap()).collect()
        });
        for (k, c) in case.checks.iter().enumerate() {
            let (hits, judged) = counts.iter().fold((0, 0), |a, w| (a.0 + w[k].0, a.1 + w[k].1));
            let at = format!("{} / {}", case.name, c.label);
            if judged < reps * 99 / 100 {
                problems.push(format!("{at}: computed on only {judged} of {reps} datasets"));
                lines.push(format!("{at}: computed on only {judged} of {reps}"));
                continue;
            }
            let rate = hits as f64 / judged as f64;
            let (ok, lo, hi) = rate_ok(c, rate, judged);
            let range = match (&c.event, c.conservative) {
                (Event::Below(..), true) => format!("at most {hi:.4}"),
                (Event::Covers(..), true) => format!("at least {lo:.4}"),
                _ => format!("{lo:.4} to {hi:.4}"),
            };
            let line = format!("{at}: {rate:.4} (nominal {}, allowed {range}){}", c.nominal, if ok { "" } else { "  FAILS" });
            if !ok {
                problems.push(line.clone());
            }
            lines.push(line);
        }
    }
    let report = lines.join("\n");
    eprintln!("{report}");
    if let Ok(path) = std::env::var("PRISM_CALIBRATION_REPORT") {
        std::fs::write(path, &report).unwrap();
    }
    assert!(problems.is_empty(), "{} problems:\n{}", problems.len(), problems.join("\n"));
}
