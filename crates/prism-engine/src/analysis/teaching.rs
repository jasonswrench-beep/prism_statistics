//! Teaching (TEACH-05, T6-11): simulations of sampling, intervals and power, and seeded practice data.
//!
//! * **Simulations** (`teaching.simulation`): a population (normal, right-skewed, uniform or 0/1), samples of size n
//!   drawn from it again and again from a seeded generator, and what that shows: the sampling distribution of the mean
//!   beside its normal approximation (`sampling`); how often a confidence interval for the mean covers the true mean
//!   (`coverage`); and how often a two-sided independent-samples t test (Student's) rejects for a given standardized
//!   effect, beside its power from the noncentral t distribution (`power`).
//! * **Practice data** (`practice`): a dataset drawn from a template (two groups, before and after, a correlation, or
//!   several groups) with the template's settings and a seed, so every student can get their own data and an answer key
//!   can be computed from them.
//!
//! Draws use SplitMix64 (the core's fixed generator): uniforms as `(next >> 11) * 2^-53`, normals by Box and Muller
//! from two uniforms, the right-skewed population as an exponential shifted and scaled to the mean and SD asked.

use prismqda_stats::dist::{t_quantile, t_two_sided};
use prismqda_stats::noncentral::t_cdf_noncentral;
use prismqda_stats::rng::SplitMix64;
use serde::{Deserialize, Serialize};

use super::common::{self, *};
use crate::apa;
use crate::chart::{self, ForestRow};
use crate::error::{Error, Result};
use crate::model::{Column, Dataset, Measure, ValueLabel};
use crate::result::{CaseAccounting, ResultBundle, Table};

pub const SIMULATION: &str = "teaching.simulation";
pub const METHOD_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Sampling,
    Coverage,
    Power,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Population {
    #[default]
    Normal,
    Skewed,
    Uniform,
    Binary,
}

impl Population {
    fn words(self) -> &'static str {
        match self {
            Population::Normal => "normal",
            Population::Skewed => "right-skewed (exponential)",
            Population::Uniform => "uniform",
            Population::Binary => "0/1",
        }
    }
}

fn d_mean() -> f64 {
    100.0
}
fn d_sd() -> f64 {
    15.0
}
fn d_n() -> usize {
    30
}
fn d_reps() -> usize {
    1000
}
fn d_level() -> f64 {
    0.95
}
fn d_effect() -> f64 {
    0.5
}
fn d_alpha() -> f64 {
    0.05
}
fn d_seed() -> u64 {
    2027
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimulationSpec {
    #[serde(default)]
    pub kind: Kind,
    #[serde(default)]
    pub population: Population,
    /// The population mean (for 0/1, the proportion of 1s).
    #[serde(default = "d_mean")]
    pub mean: f64,
    #[serde(default = "d_sd")]
    pub sd: f64,
    /// The sample size (per group, for power).
    #[serde(default = "d_n")]
    pub n: usize,
    #[serde(default = "d_reps")]
    pub reps: usize,
    #[serde(default = "d_level")]
    pub level: f64,
    /// Power: the standardized difference between the groups (Cohen's d).
    #[serde(default = "d_effect")]
    pub effect: f64,
    #[serde(default = "d_alpha")]
    pub alpha: f64,
    #[serde(default = "d_seed")]
    pub seed: u64,
}

fn uniform(r: &mut SplitMix64) -> f64 {
    (r.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
}

fn normal(r: &mut SplitMix64) -> f64 {
    let (u1, u2) = (uniform(r), uniform(r));
    (-2.0 * (1.0 - u1).ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos()
}

/// One value from the population.
fn draw(p: Population, mean: f64, sd: f64, r: &mut SplitMix64) -> f64 {
    match p {
        Population::Normal => mean + sd * normal(r),
        // An exponential has mean = SD = 1: shifted to mean 0, then scaled.
        Population::Skewed => mean + sd * (-(1.0 - uniform(r)).ln() - 1.0),
        Population::Uniform => mean + sd * 12f64.sqrt() * (uniform(r) - 0.5),
        Population::Binary => (uniform(r) < mean) as u8 as f64,
    }
}

fn mean_sd(x: &[f64]) -> (f64, f64) {
    let n = x.len() as f64;
    let m = x.iter().sum::<f64>() / n;
    (m, (x.iter().map(|v| (v - m).powi(2)).sum::<f64>() / (n - 1.0)).sqrt())
}

pub fn simulation(spec: &SimulationSpec) -> Result<ResultBundle> {
    check_level(spec.level)?;
    if !(2..=100_000).contains(&spec.n) || !(10..=100_000).contains(&spec.reps) {
        return Err(Error::Invalid("Use samples of 2 to 100,000 and 10 to 100,000 repetitions.".into()));
    }
    if spec.n.saturating_mul(spec.reps) > 50_000_000 {
        return Err(Error::Invalid("That is more than 50 million draws; use fewer repetitions or smaller samples.".into()));
    }
    let binary = spec.population == Population::Binary;
    if binary && !(0.0..=1.0).contains(&spec.mean) {
        return Err(Error::Invalid("For a 0/1 population, the mean is the proportion of 1s, from 0 to 1.".into()));
    }
    if !binary && spec.sd <= 0.0 {
        return Err(Error::Invalid("The standard deviation must be above 0.".into()));
    }
    if !(0.0..1.0).contains(&spec.alpha) || spec.alpha == 0.0 {
        return Err(Error::Invalid("Alpha must be between 0 and 1.".into()));
    }
    let sd = if binary { (spec.mean * (1.0 - spec.mean)).sqrt() } else { spec.sd };
    let mut rng = SplitMix64::new(spec.seed);
    let n = spec.n;
    let lv = level_text(spec.level);
    let pop = format!("a {} population with mean {} and SD {}", spec.population.words(), apa::num(spec.mean, 2), apa::num(sd, 2));
    let title = match spec.kind {
        Kind::Sampling => "Simulation: Sampling Distribution of the Mean",
        Kind::Coverage => "Simulation: Confidence Interval Coverage",
        Kind::Power => "Simulation: Power of a t Test",
    };
    let note = format!(
        "{} repetitions from {pop}, drawn with PrismStatistics’s seeded generator (SplitMix64, seed {}). Results vary with the seed by about the Monte Carlo standard error shown. Computed by PrismStatistics.",
        spec.reps, spec.seed
    );
    let mut b = common::bundle(SIMULATION, METHOD_VERSION, title.to_string(), serde_json::to_value(spec).expect("a spec always serializes"), CaseAccounting { by_variable: false, total: 0, analyzed: 0, excluded: Vec::new() }, note);
    set_text(&mut b, "kind", format!("{:?}", spec.kind).to_lowercase());
    set(&mut b, "reps", spec.reps as f64);
    set(&mut b, "n", n as f64);
    match spec.kind {
        Kind::Sampling => {
            let means: Vec<f64> = (0..spec.reps).map(|_| (0..n).map(|_| draw(spec.population, spec.mean, sd, &mut rng)).sum::<f64>() / n as f64).collect();
            let (m, s) = mean_sd(&means);
            let se = sd / (n as f64).sqrt();
            let mut sorted = means.clone();
            sorted.sort_by(f64::total_cmp);
            let skew = means.iter().map(|v| ((v - m) / s).powi(3)).sum::<f64>() / means.len() as f64;
            for (k, v) in [("mean_of_means", m), ("sd_of_means", s), ("se_theory", se), ("skewness", skew)] {
                set(&mut b, k, v);
            }
            b.tables.push(Table {
                id: "summary".into(),
                title: "The sample means".into(),
                columns: vec!["".into(), "Simulated".into(), "Theory".into()],
                rows: vec![
                    vec![text("Mean of the sample means"), num(m, 3), num(spec.mean, 3)],
                    vec![text("SD of the sample means (standard error)"), num(s, 3), num(se, 3)],
                    vec![text("Skewness of the sample means"), num(skew, 3), text("0 as n grows")],
                ],
                footnotes: vec![format!("Theory: the mean of the sample means is the population mean, and their SD is σ/√n = {}. The central limit theorem says their distribution approaches a normal one as n grows, whatever the population's shape.", apa::num(se, 3))],
            });
            let (lo, hi) = (sorted[0], sorted[sorted.len() - 1]);
            let k = 30;
            let width = ((hi - lo) / k as f64).max(1e-12);
            let mut bins: Vec<(f64, f64, usize)> = (0..k).map(|i| (lo + i as f64 * width, lo + (i + 1) as f64 * width, 0)).collect();
            for v in &means {
                let i = (((v - lo) / width) as usize).min(k - 1);
                bins[i].2 += 1;
            }
            let alt = format!("Histogram of {} simulated sample means of size {n}, centred near {} with SD {}, beside the normal curve of the theory.", spec.reps, apa::num(m, 2), apa::num(s, 2));
            b.charts.push(chart::Chart { id: "means".into(), title: "Sampling distribution of the mean".into(), alt: alt.clone(), svg: chart::histogram(&bins, Some((spec.mean, se, spec.reps)), "Sample mean", &alt, None) });
        }
        Kind::Coverage => {
            let q = t_quantile(1.0 - (1.0 - spec.level) / 2.0, n as f64 - 1.0);
            let mut covered = 0usize;
            let mut shown = Vec::new();
            for i in 0..spec.reps {
                let x: Vec<f64> = (0..n).map(|_| draw(spec.population, spec.mean, sd, &mut rng)).collect();
                let (m, s) = mean_sd(&x);
                let half = q * s / (n as f64).sqrt();
                let hit = (m - half..=m + half).contains(&spec.mean);
                covered += hit as usize;
                if i < 40 {
                    shown.push(ForestRow { label: format!("Sample {}{}", i + 1, if hit { "" } else { " (misses)" }), est: m, lo: m - half, hi: m + half, weight: Some(0.5), right: format!("{} [{}, {}]", apa::num(m, 1), apa::num(m - half, 1), apa::num(m + half, 1)) });
                }
            }
            let rate = covered as f64 / spec.reps as f64;
            let mcse = (rate * (1.0 - rate) / spec.reps as f64).sqrt();
            for (k, v) in [("coverage", rate), ("mcse", mcse), ("nominal", spec.level)] {
                set(&mut b, k, v);
            }
            b.tables.push(Table {
                id: "coverage".into(),
                title: format!("How often the {lv} interval covered the true mean"),
                columns: vec!["Intervals".into(), "Covered".into(), "Coverage".into(), "Monte Carlo SE".into(), "Nominal".into()],
                rows: vec![vec![count(spec.reps), count(covered), num(rate, 3), num(mcse, 4), num(spec.level, 3)]],
                footnotes: vec![format!("Each interval is the t interval for the mean of a sample of {n}. A {lv} interval should cover the true mean in about {} of repetitions; from a skewed population with small samples, it covers less often.", apa::num(spec.level * 100.0, 0) + "%")],
            });
            let alt = format!("The first {} of {} simulated {lv} intervals, with the true mean {} as a line; {} of them miss it.", shown.len(), spec.reps, apa::num(spec.mean, 2), shown.iter().filter(|r| r.label.ends_with("(misses)")).count());
            b.charts.push(chart::Chart { id: "intervals".into(), title: format!("The first {} intervals", shown.len()), alt: alt.clone(), svg: chart::forest(&shown, spec.mean, "Mean", "Interval", false, &alt).replacen("font-weight=\"bold\">Study</text>", "font-weight=\"bold\">Sample</text>", 1) });
        }
        Kind::Power => {
            let df = 2.0 * n as f64 - 2.0;
            let mut rejected = 0usize;
            for _ in 0..spec.reps {
                let a: Vec<f64> = (0..n).map(|_| draw(spec.population, spec.mean, sd, &mut rng)).collect();
                let g: Vec<f64> = (0..n).map(|_| draw(spec.population, spec.mean + spec.effect * sd, sd, &mut rng)).collect();
                let (ma, sa) = mean_sd(&a);
                let (mg, sg) = mean_sd(&g);
                let pooled = ((sa * sa + sg * sg) / 2.0).sqrt();
                let t = (mg - ma) / (pooled * (2.0 / n as f64).sqrt());
                rejected += (t_two_sided(t, df) < spec.alpha) as usize;
            }
            let rate = rejected as f64 / spec.reps as f64;
            let mcse = (rate * (1.0 - rate) / spec.reps as f64).sqrt();
            let ncp = spec.effect * (n as f64 / 2.0).sqrt();
            let crit = t_quantile(1.0 - spec.alpha / 2.0, df);
            let theory = 1.0 - t_cdf_noncentral(crit, df, ncp) + t_cdf_noncentral(-crit, df, ncp);
            for (k, v) in [("power", rate), ("mcse", mcse), ("power_theory", theory)] {
                set(&mut b, k, v);
            }
            b.tables.push(Table {
                id: "power".into(),
                title: "How often the t test rejected".into(),
                // With no effect every rejection is a false positive: the rate is the Type I error rate, not power (PS-205).
                columns: if spec.effect == 0.0 {
                    vec!["Repetitions".into(), "Rejected".into(), "Type I error rate (simulated)".into(), "Monte Carlo SE".into(), "Type I error rate (theory)".into()]
                } else {
                    vec!["Repetitions".into(), "Rejected".into(), "Power (simulated)".into(), "Monte Carlo SE".into(), "Power (theory)".into()]
                },
                rows: vec![vec![count(spec.reps), count(rejected), num(rate, 3), num(mcse, 4), num(theory, 3)]],
                footnotes: vec![format!("Two groups of {n}, the second shifted by d = {} SDs; two-sided Student's t test at α = {}. Theory: the noncentral t distribution (as R's power.t.test). With a population far from normal, the simulated power can differ from the theory.", apa::num(spec.effect, 2), apa::num(spec.alpha, 3))],
            });
        }
    }
    Ok(b)
}

/// The templates of practice data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Template {
    TwoGroups,
    Paired,
    Correlation,
    Groups,
}

fn p_n() -> usize {
    40
}
fn p_effect() -> f64 {
    0.5
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PracticeSpec {
    pub template: Template,
    /// Cases (per group for groups).
    #[serde(default = "p_n")]
    pub n: usize,
    /// The difference between groups or occasions in SDs, or the correlation.
    #[serde(default = "p_effect")]
    pub effect: f64,
    /// Groups, for `groups`.
    #[serde(default)]
    pub groups: Option<usize>,
    pub seed: u64,
}

/// A dataset drawn from a template (scores on a 100, 15 scale, rounded to whole numbers).
pub fn practice(spec: &PracticeSpec) -> Result<Dataset> {
    if !(5..=10_000).contains(&spec.n) {
        return Err(Error::Invalid("Use 5 to 10,000 cases.".into()));
    }
    let mut r = SplitMix64::new(spec.seed);
    let round = |v: f64| Some(v.round());
    let mut ds = Dataset::new(match spec.template {
        Template::TwoGroups => "Practice: two groups",
        Template::Paired => "Practice: before and after",
        Template::Correlation => "Practice: a relationship",
        Template::Groups => "Practice: several groups",
    });
    let n = spec.n;
    match spec.template {
        Template::TwoGroups | Template::Groups => {
            let k = if spec.template == Template::TwoGroups { 2 } else { spec.groups.unwrap_or(3).clamp(2, 8) };
            let (mut g, mut y) = (Vec::new(), Vec::new());
            for grp in 0..k {
                for _ in 0..n {
                    g.push(Some((grp + 1) as f64));
                    y.push(round(100.0 + 15.0 * (spec.effect * grp as f64 + normal(&mut r))));
                }
            }
            ds.add_variable("group", Column::Numeric(g))?;
            ds.add_variable("score", Column::Numeric(y))?;
            ds.variables[0].measure = Measure::Nominal;
            ds.variables[0].label = "Group".into();
            ds.variables[0].value_labels = (1..=k).map(|i| ValueLabel { value: i as f64, label: format!("Group {}", (b'A' + i as u8 - 1) as char) }).collect();
            ds.variables[1].label = "Score".into();
        }
        Template::Paired => {
            let (mut a, mut c) = (Vec::new(), Vec::new());
            for _ in 0..n {
                let person = normal(&mut r);
                a.push(round(100.0 + 15.0 * (0.8 * person + 0.6 * normal(&mut r))));
                c.push(round(100.0 + 15.0 * (spec.effect + 0.8 * person + 0.6 * normal(&mut r))));
            }
            ds.add_variable("before", Column::Numeric(a))?;
            ds.add_variable("after", Column::Numeric(c))?;
            ds.variables[0].label = "Score before".into();
            ds.variables[1].label = "Score after".into();
        }
        Template::Correlation => {
            if !(-0.99..=0.99).contains(&spec.effect) {
                return Err(Error::Invalid("A correlation must be between -0.99 and 0.99.".into()));
            }
            let (mut x, mut y) = (Vec::new(), Vec::new());
            for _ in 0..n {
                let a = normal(&mut r);
                let e = normal(&mut r);
                x.push(round(50.0 + 10.0 * a));
                y.push(round(100.0 + 15.0 * (spec.effect * a + (1.0 - spec.effect * spec.effect).sqrt() * e)));
            }
            ds.add_variable("hours", Column::Numeric(x))?;
            ds.add_variable("score", Column::Numeric(y))?;
            ds.variables[0].label = "Practice hours".into();
            ds.variables[1].label = "Score".into();
        }
    }
    let id: Vec<Option<f64>> = (1..=ds.n_rows()).map(|i| Some(i as f64)).collect();
    ds.add_variable("id", Column::Numeric(id))?;
    let last = ds.variables.len() - 1;
    ds.variables[last].measure = Measure::Nominal;
    ds.variables[last].label = "Case".into();
    Ok(ds)
}

/// A student's own seed for practice data: the assignment's seed and the student's name or ID, mixed.
pub fn student_seed(base: u64, student: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ base;
    for b in student.trim().to_lowercase().bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h % (1u64 << 53)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(v: serde_json::Value) -> SimulationSpec {
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn the_sampling_distribution_matches_the_theory() {
        let b = simulation(&spec(serde_json::json!({ "kind": "sampling", "n": 25, "reps": 4000 }))).unwrap();
        let se = 15.0 / 5.0;
        assert!((b.number("mean_of_means").unwrap() - 100.0).abs() < 0.2);
        assert!((b.number("sd_of_means").unwrap() - se).abs() < 0.12);
        // Skewed population, small samples: the means are skewed too.
        let s = simulation(&spec(serde_json::json!({ "kind": "sampling", "population": "skewed", "n": 5, "reps": 4000 }))).unwrap();
        assert!(s.number("skewness").unwrap() > 0.4, "{}", s.number("skewness").unwrap());
        assert_eq!(b.charts.len(), 1);
    }

    #[test]
    fn intervals_cover_as_often_as_their_level_says() {
        let b = simulation(&spec(serde_json::json!({ "kind": "coverage", "n": 30, "reps": 4000, "level": 0.9 }))).unwrap();
        let c = b.number("coverage").unwrap();
        assert!((c - 0.9).abs() < 4.0 * b.number("mcse").unwrap(), "{c}");
        // From a skewed population with n = 5, coverage falls short.
        let s = simulation(&spec(serde_json::json!({ "kind": "coverage", "population": "skewed", "n": 5, "reps": 4000 }))).unwrap();
        assert!(s.number("coverage").unwrap() < 0.93);
    }

    #[test]
    fn simulated_power_agrees_with_the_noncentral_t() {
        let b = simulation(&spec(serde_json::json!({ "kind": "power", "n": 64, "effect": 0.5, "reps": 4000 }))).unwrap();
        // pwr: power.t.test(n = 64, d = 0.5) gives 0.8014596.
        assert!((b.number("power_theory").unwrap() - 0.8014596).abs() < 1e-5);
        assert!((b.number("power").unwrap() - 0.8014596).abs() < 4.0 * b.number("mcse").unwrap());
        assert_eq!(simulation(&spec(serde_json::json!({ "kind": "power", "seed": 9 }))).unwrap(), simulation(&spec(serde_json::json!({ "kind": "power", "seed": 9 }))).unwrap());
        // With no effect the rate is the Type I error rate, and the table and paragraph say so (PS-205).
        let z = simulation(&spec(serde_json::json!({ "kind": "power", "n": 20, "effect": 0.0, "reps": 500 }))).unwrap();
        assert!(z.tables[0].columns.iter().any(|c| c == "Type I error rate (simulated)"), "{:?}", z.tables[0].columns);
        let para = crate::templates::paragraph(&z).unwrap();
        assert!(para.contains("Type I error rate") && !para.contains("a power of"), "{para}");
    }

    #[test]
    fn practice_data_follow_the_template_and_the_seed() {
        let two = practice(&serde_json::from_value(serde_json::json!({ "template": "two_groups", "n": 50, "effect": 0.8, "seed": 1 })).unwrap()).unwrap();
        assert_eq!((two.n_rows(), two.variables.len()), (100, 3));
        let again = practice(&serde_json::from_value(serde_json::json!({ "template": "two_groups", "n": 50, "effect": 0.8, "seed": 1 })).unwrap()).unwrap();
        assert_eq!(two.columns, again.columns);
        let other = practice(&serde_json::from_value(serde_json::json!({ "template": "two_groups", "n": 50, "effect": 0.8, "seed": 2 })).unwrap()).unwrap();
        assert_ne!(two.columns, other.columns);
        assert_ne!(student_seed(5, "Ana Ruiz"), student_seed(5, "Ben Okafor"));
        assert_eq!(student_seed(5, " ana ruiz "), student_seed(5, "Ana Ruiz"));
        for t in ["paired", "correlation", "groups"] {
            assert!(practice(&serde_json::from_value(serde_json::json!({ "template": t, "seed": 3 })).unwrap()).is_ok(), "{t}");
        }
    }
}
