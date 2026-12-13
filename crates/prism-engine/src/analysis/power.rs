//! Power and sample size (`power.*`), for planning a study before the data exist.
//!
//! Defaults (05 §1): α = .05, power .80, two-sided tests. The effect is entered either as a standardized size or in raw
//! units (a mean difference and an SD, group means and a common SD, or proportions), and the output names which; there
//! are no "small, medium, large" shortcuts and no "observed power" for completed tests. Equal group sizes.
//!
//! The computations follow the usual references: the noncentral t distribution for t tests, the noncentral F for
//! one-way ANOVA (Cohen's f, λ = f²N), Fisher's z approximation for Pearson's r, and the arcsine transformation (Cohen's
//! h) with the normal distribution for proportions, as R's `pwr` package does.

use serde::{Deserialize, Serialize};

use super::common::{self, *};
use crate::apa;
use crate::error::{Error, Result};
use crate::result::{CaseAccounting, Diagnostic, DiagnosticState, ResultBundle, Table};
use prismqda_stats::dist::{beta_inc_pair, norm_cdf, norm_quantile, t_quantile};
use prismqda_stats::noncentral::t_cdf_noncentral;

pub const METHOD_ID: &str = "power";
pub const METHOD_VERSION: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Test {
    OneSample,
    Paired,
    Independent,
    Anova,
    Correlation,
    OneProportion,
    TwoProportions,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Solve {
    /// The sample size needed for the power asked for.
    #[default]
    N,
    /// The power a given sample size has.
    Power,
    /// Sensitivity: the smallest effect a given sample size detects with the power asked for.
    Effect,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spec {
    pub test: Test,
    #[serde(default)]
    pub solve_for: Solve,
    /// The standardized effect: d (t tests), f (ANOVA), r (correlation) or h (proportions). Leave out to give it in
    /// raw units instead.
    #[serde(default)]
    pub effect_size: Option<f64>,
    /// t tests in raw units: the mean difference (from the test value, between the measures, or between the groups)
    /// and the SD (of the scores, of the differences, or within each group).
    #[serde(default)]
    pub mean_difference: Option<f64>,
    #[serde(default)]
    pub sd: Option<f64>,
    /// ANOVA in raw units: the expected group means, with `sd` the SD within each group.
    #[serde(default)]
    pub means: Option<Vec<f64>>,
    /// ANOVA: the number of groups (taken from `means` when they are given).
    #[serde(default)]
    pub groups: Option<usize>,
    /// Proportions: the expected proportion, and the one it is compared with (the null value, or the other group).
    #[serde(default)]
    pub p1: Option<f64>,
    #[serde(default)]
    pub p2: Option<f64>,
    #[serde(default = "default_alpha")]
    pub alpha: f64,
    #[serde(default = "default_power")]
    pub power: f64,
    /// For solving power: the sample size (per group for the independent t test, ANOVA and two proportions).
    #[serde(default)]
    pub n: Option<usize>,
    /// Where the effect size comes from. Power computed from the effect a finished study found ("observed" or post
    /// hoc power) is only a restatement of its p value, so the Checks say so.
    #[serde(default)]
    pub effect_source: EffectSource,
    /// A one-sided test in the direction of the effect (not for ANOVA, whose F test has one tail already) (PS-42).
    #[serde(default)]
    pub one_sided: bool,
    /// Independent t test and two proportions: the second group's size over the first's (1 for equal groups). The
    /// first group's size is what is solved for or given; the second is it times the ratio, rounded up (PS-42).
    #[serde(default = "one")]
    pub ratio: f64,
}

fn one() -> f64 {
    1.0
}

/// The test's settings that every power computation shares.
#[derive(Clone, Copy)]
struct Opts {
    alpha: f64,
    one_sided: bool,
    ratio: f64,
}

impl Opts {
    /// The second group's size for a first group of `n`.
    fn second(&self, n: usize) -> usize {
        ((n as f64 * self.ratio) - 1e-9).ceil().max(1.0) as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum EffectSource {
    /// Not said.
    #[default]
    Unstated,
    /// Earlier studies or a meta-analysis.
    Prior,
    /// The smallest effect that would matter in practice.
    Smallest,
    /// The effect this same study found once its data were in.
    ThisStudy,
}

fn default_alpha() -> f64 {
    0.05
}

fn default_power() -> f64 {
    0.80
}

/// The confidence interval for the noncentrality of an observed F (Steiger's method): the λ whose noncentral F puts
/// the observed value at the upper and lower tail points. A bound that no λ ≥ 0 reaches is 0.
pub fn f_ncp_interval(f: f64, d1: f64, d2: f64, level: f64) -> (f64, f64) {
    let solve = |target: f64| -> f64 {
        // P(F' <= f) falls as λ grows; at λ = 0 it is the central probability.
        if f_cdf_noncentral(f, d1, d2, 0.0) <= target {
            return 0.0;
        }
        let mut hi = (d1 * f).max(1.0);
        while f_cdf_noncentral(f, d1, d2, hi) > target && hi < 1e7 {
            hi *= 2.0;
        }
        let mut lo = 0.0;
        for _ in 0..200 {
            let mid = (lo + hi) / 2.0;
            if f_cdf_noncentral(f, d1, d2, mid) > target { lo = mid } else { hi = mid }
            if hi - lo < 1e-10 * hi.max(1.0) {
                break;
            }
        }
        (lo + hi) / 2.0
    };
    let a = (1.0 - level) / 2.0;
    (solve(1.0 - a), solve(a))
}

/// P(F' <= x) for the noncentral F with noncentrality `lambda`: the Poisson mixture of central (beta) distributions.
pub fn f_cdf_noncentral(x: f64, d1: f64, d2: f64, lambda: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    let y = d1 * x / (d1 * x + d2);
    let yc = d2 / (d1 * x + d2);
    let half = lambda / 2.0;
    // Sum outward from the Poisson mode so large noncentralities lose no terms.
    let mode = half.floor() as i64;
    let weight = |j: i64| (-half + j as f64 * half.ln() - prismqda_stats::dist::ln_gamma(j as f64 + 1.0)).exp();
    let term = |j: i64| if half == 0.0 { if j == 0 { 1.0 } else { 0.0 } } else { weight(j) } * beta_inc_pair(y, yc, d1 / 2.0 + j as f64, d2 / 2.0);
    let mut total = term(mode);
    let mut j = mode + 1;
    loop {
        let t = term(j);
        total += t;
        if (t < 1e-16 && j > mode + 10) || j > mode + 100_000 {
            break;
        }
        j += 1;
    }
    let mut j = mode - 1;
    while j >= 0 {
        let t = term(j);
        total += t;
        if t < 1e-16 && j < mode - 10 {
            break;
        }
        j -= 1;
    }
    total.min(1.0)
}

/// The noncentral chi-square CDF with noncentrality `lambda`: a Poisson(λ/2) mixture of central chi-squares (R's
/// `pchisq(x, df, ncp)`).
pub fn chisq_cdf_noncentral(x: f64, df: f64, lambda: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    let half = lambda / 2.0;
    if half == 0.0 {
        return prismqda_stats::dist::gamma_p(df / 2.0, x / 2.0);
    }
    let mode = half.floor() as i64;
    let term = |j: i64| (-half + j as f64 * half.ln() - prismqda_stats::dist::ln_gamma(j as f64 + 1.0)).exp() * prismqda_stats::dist::gamma_p(df / 2.0 + j as f64, x / 2.0);
    let mut total = term(mode);
    let mut j = mode + 1;
    loop {
        let t = term(j);
        total += t;
        if (t < 1e-17 && j > mode + 10) || j > mode + 100_000 {
            break;
        }
        j += 1;
    }
    let mut j = mode - 1;
    while j >= 0 {
        let t = term(j);
        total += t;
        if t < 1e-17 && j < mode - 10 {
            break;
        }
        j -= 1;
    }
    total.min(1.0)
}

/// The noncentrality λ at which a chi-square of `df` has CDF `target` at `x` (the CDF falls as λ grows); 0 when even
/// λ = 0 gives less. Used for the intervals of Cramér's V.
pub fn chisq_ncp_for(x: f64, df: f64, target: f64) -> f64 {
    let cdf = |l: f64| chisq_cdf_noncentral(x, df, l);
    if cdf(0.0) <= target {
        return 0.0;
    }
    let mut hi = x.max(1.0);
    while cdf(hi) > target {
        hi *= 2.0;
        if hi > 1e9 {
            return hi;
        }
    }
    let mut lo = 0.0;
    for _ in 0..200 {
        let mid = 0.5 * (lo + hi);
        if cdf(mid) > target {
            lo = mid;
        } else {
            hi = mid;
        }
        if hi - lo < 1e-10 * hi.max(1.0) {
            break;
        }
    }
    0.5 * (lo + hi)
}

/// The F distribution's quantile, by bisection on its CDF.
fn f_quantile(p: f64, d1: f64, d2: f64) -> f64 {
    prismqda_stats::dist::f_quantile(p, d1, d2)
}

/// Everything about one sample size.
struct Point {
    /// Per group where there are groups (the first group's, when they differ), otherwise the cases (or pairs).
    n: usize,
    /// The second group's size, where there are two groups.
    n2: Option<usize>,
    total: usize,
    power: f64,
    df: Option<(f64, f64)>,
}

/// The power of `test` with `n` (per group where there are groups), effect `es` and `k` groups.
fn power_at(test: Test, n: usize, es: f64, o: Opts, k: usize) -> Option<Point> {
    let alpha = o.alpha;
    let nf = n as f64;
    // One-sided: the whole α in the effect's tail (as R's power.t.test and pwr with alternative "greater").
    let tail = if o.one_sided { alpha } else { alpha / 2.0 };
    let two_sided_t = |df: f64, ncp: f64| {
        let crit = t_quantile(1.0 - tail, df);
        1.0 - t_cdf_noncentral(crit, df, ncp) + if o.one_sided { 0.0 } else { t_cdf_noncentral(-crit, df, ncp) }
    };
    let z = norm_quantile(1.0 - tail);
    let n2 = o.second(n);
    let n2f = n2 as f64;
    Some(match test {
        Test::OneSample | Test::Paired => {
            if n < 2 {
                return None;
            }
            let df = nf - 1.0;
            Point { n, n2: None, total: n, power: two_sided_t(df, es * nf.sqrt()), df: Some((df, f64::NAN)) }
        }
        Test::Independent => {
            if n < 2 {
                return None;
            }
            // As pwr.t2n.test: ncp = d √(n₁n₂/(n₁ + n₂)), df = n₁ + n₂ − 2.
            let df = nf + n2f - 2.0;
            Point { n, n2: Some(n2), total: n + n2, power: two_sided_t(df, es * (nf * n2f / (nf + n2f)).sqrt()), df: Some((df, f64::NAN)) }
        }
        Test::Anova => {
            if n < 2 {
                return None;
            }
            let (d1, d2) = ((k - 1) as f64, (k * (n - 1)) as f64);
            let crit = f_quantile(1.0 - alpha, d1, d2);
            let lambda = es * es * (k * n) as f64;
            Point { n, n2: None, total: k * n, power: 1.0 - f_cdf_noncentral(crit, d1, d2, lambda), df: Some((d1, d2)) }
        }
        Test::Correlation => {
            if n < 4 {
                return None;
            }
            // pwr.r.test: the critical r from t, then Fisher's z with the small-sample bias term.
            let df = nf - 2.0;
            let t = t_quantile(1.0 - tail, df);
            let rc = (t * t / (t * t + df)).sqrt();
            let zr = es.atanh() + es / (2.0 * (nf - 1.0));
            let zrc = rc.atanh();
            let s = (nf - 3.0).sqrt();
            Point { n, n2: None, total: n, power: norm_cdf((zr - zrc) * s) + if o.one_sided { 0.0 } else { norm_cdf((-zr - zrc) * s) }, df: Some((df, f64::NAN)) }
        }
        Test::OneProportion => {
            if n < 1 {
                return None;
            }
            let h = es.abs() * nf.sqrt();
            Point { n, n2: None, total: n, power: norm_cdf(h - z) + if o.one_sided { 0.0 } else { norm_cdf(-h - z) }, df: None }
        }
        Test::TwoProportions => {
            if n < 1 {
                return None;
            }
            // As pwr.2p2n.test: h √(n₁n₂/(n₁ + n₂)).
            let h = es.abs() * (nf * n2f / (nf + n2f)).sqrt();
            Point { n, n2: Some(n2), total: n + n2, power: norm_cdf(h - z) + if o.one_sided { 0.0 } else { norm_cdf(-h - z) }, df: None }
        }
    })
}

/// The smallest n (per group where there are groups) with at least the power asked for.
fn solve_n(test: Test, es: f64, o: Opts, power: f64, k: usize) -> Option<Point> {
    let start = match test {
        Test::Correlation => 4,
        Test::OneProportion | Test::TwoProportions => 1,
        _ => 2,
    };
    let ok = |n: usize| power_at(test, n, es, o, k).is_some_and(|p| p.power >= power);
    let mut hi = start;
    while !ok(hi) {
        hi *= 2;
        if hi > 100_000_000 {
            return None;
        }
    }
    let mut lo = (hi / 2).max(start);
    if ok(lo) {
        return power_at(test, lo, es, o, k);
    }
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        if ok(mid) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    power_at(test, hi, es, o, k)
}

fn test_name(t: Test) -> &'static str {
    match t {
        Test::OneSample => "one-sample t test",
        Test::Paired => "paired-samples t test",
        Test::Independent => "independent-samples t test",
        Test::Anova => "one-way analysis of variance",
        Test::Correlation => "test of a Pearson correlation",
        Test::OneProportion => "test of one proportion",
        Test::TwoProportions => "comparison of two proportions",
    }
}

/// "a one-way analysis of variance", "an independent-samples t test".
fn with_article(name: &str) -> String {
    let an = name.starts_with(|c: char| "aeiou".contains(c)) && !name.starts_with("one");
    format!("{} {name}", if an { "an" } else { "a" })
}

fn symbol(t: Test) -> &'static str {
    match t {
        Test::OneSample | Test::Paired | Test::Independent => "d",
        Test::Anova => "f",
        Test::Correlation => "r",
        Test::OneProportion | Test::TwoProportions => "h",
    }
}

/// Sensitivity: the smallest standardized effect that `n` (per group where there are groups) detects with `target`
/// power, by bisection (power rises with the effect).
fn solve_effect(test: Test, n: usize, o: Opts, target: f64, k: usize) -> Option<f64> {
    let top = match test {
        Test::Correlation => 0.9999,
        Test::OneProportion | Test::TwoProportions => std::f64::consts::PI,
        _ => 20.0,
    };
    let pw = |e: f64| power_at(test, n, e, o, k).map(|p| p.power);
    if pw(top)? < target {
        return None;
    }
    let (mut lo, mut hi) = (1e-9, top);
    for _ in 0..200 {
        let mid = 0.5 * (lo + hi);
        if pw(mid)? < target {
            lo = mid;
        } else {
            hi = mid;
        }
        if hi - lo < 1e-12 {
            break;
        }
    }
    Some(0.5 * (lo + hi))
}

pub fn run(spec: &Spec) -> Result<ResultBundle> {
    let bad = |m: &str| Err(Error::Invalid(m.into()));
    if !(spec.alpha > 0.0 && spec.alpha < 0.5) {
        return bad("Alpha must be between 0 and .5.");
    }
    if matches!(spec.solve_for, Solve::N | Solve::Effect) && !(spec.power > spec.alpha && spec.power < 1.0) {
        return bad("The power asked for must be above alpha and below 1.");
    }
    if spec.one_sided && spec.test == Test::Anova {
        return bad("The ANOVA F test has no one-sided form; leave One-sided off.");
    }
    if !(spec.ratio.is_finite() && spec.ratio > 0.0 && spec.ratio <= 100.0) {
        return bad("The allocation ratio must be above 0 and at most 100.");
    }
    let two_groups = matches!(spec.test, Test::Independent | Test::TwoProportions);
    let o = Opts { alpha: spec.alpha, one_sided: spec.one_sided, ratio: if two_groups { spec.ratio } else { 1.0 } };
    let unequal = two_groups && (o.ratio - 1.0).abs() > 1e-12;
    let mut k = 2;
    let grouped = matches!(spec.test, Test::Independent | Test::Anova | Test::TwoProportions);
    // The standardized effect, and how it was given (or, in a sensitivity analysis, found).
    let (es, given) = if spec.solve_for == Solve::Effect {
        if spec.test == Test::Anova {
            k = spec.groups.or(spec.means.as_ref().map(Vec::len)).ok_or(Error::Invalid("Give the number of groups.".into()))?;
            if k < 2 {
                return bad("ANOVA needs at least two groups.");
            }
        }
        let n = spec.n.ok_or(Error::Invalid(format!("Give the sample size{}.", if grouped { " per group" } else { "" })))?;
        let e = solve_effect(spec.test, n, o, spec.power, k).ok_or(Error::Invalid("That sample size is too small for this test to reach that power with any effect.".into()))?;
        (e, format!("by solving for the smallest Cohen's {} that {} {} detect with the power asked for", symbol(spec.test), n, if grouped { "cases per group" } else { "cases" }))
    } else { match (spec.test, spec.effect_size) {
        (Test::Anova, _) => {
            if let Some(m) = &spec.means {
                let sd = spec.sd.ok_or(Error::Invalid("Give the SD within each group along with the group means.".into()))?;
                if m.len() < 2 || sd <= 0.0 {
                    return bad("Give at least two group means and an SD above zero.");
                }
                k = m.len();
                let grand = m.iter().sum::<f64>() / k as f64;
                let sm = (m.iter().map(|v| (v - grand).powi(2)).sum::<f64>() / k as f64).sqrt();
                (sm / sd, format!("from group means of {} and a within-group SD of {} (Cohen's f = SD of the means / SD within)", m.iter().map(|v| apa::plain(*v)).collect::<Vec<_>>().join(", "), apa::plain(sd)))
            } else {
                k = spec.groups.ok_or(Error::Invalid("Give the number of groups.".into()))?;
                if k < 2 {
                    return bad("ANOVA needs at least two groups.");
                }
                let f = spec.effect_size.ok_or(Error::Invalid("Give Cohen's f, or the group means and the SD.".into()))?;
                (f, "as Cohen's f".to_string())
            }
        }
        (Test::OneProportion | Test::TwoProportions, None) => {
            let (Some(a), Some(c)) = (spec.p1, spec.p2) else { return bad("Give both proportions, or Cohen's h.") };
            if !(0.0..=1.0).contains(&a) || !(0.0..=1.0).contains(&c) {
                return bad("Proportions must be between 0 and 1.");
            }
            let h = 2.0 * a.sqrt().asin() - 2.0 * c.sqrt().asin();
            (h, if spec.test == Test::OneProportion { format!("as an expected proportion of {} against {} (Cohen's h from the arcsine transformation)", apa::plain(a), apa::plain(c)) } else { format!("as proportions of {} and {} in the two groups (Cohen's h from the arcsine transformation)", apa::plain(a), apa::plain(c)) })
        }
        (Test::OneSample | Test::Paired | Test::Independent, None) => {
            let (Some(md), Some(sd)) = (spec.mean_difference, spec.sd) else { return bad("Give the mean difference and the SD, or Cohen's d.") };
            if sd <= 0.0 {
                return bad("The SD must be above zero.");
            }
            (md / sd, format!("as a mean difference of {} with an SD of {} (Cohen's d = difference / SD)", apa::plain(md), apa::plain(sd)))
        }
        (Test::Correlation, None) => return bad("Give the expected correlation."),
        (_, Some(e)) => (e, format!("as Cohen's {}", symbol(spec.test))),
    } };
    if !es.is_finite() || es == 0.0 {
        return bad("The effect size must be a number other than zero.");
    }
    if spec.test == Test::Correlation && es.abs() >= 1.0 {
        return bad("A correlation must be between −1 and 1.");
    }
    let es_abs = es.abs();
    let point = match spec.solve_for {
        Solve::N => solve_n(spec.test, es_abs, o, spec.power, k).ok_or(Error::Invalid("No sample size up to 100 million reaches that power; the effect is too small.".into()))?,
        Solve::Power | Solve::Effect => {
            let n = spec.n.ok_or(Error::Invalid(format!("Give the sample size{}.", if grouped { " per group" } else { "" })))?;
            power_at(spec.test, n, es_abs, o, k).ok_or(Error::Invalid("That sample size is too small for this test.".into()))?
        }
    };
    let sym = symbol(spec.test);
    let note = format!(
        "Power analysis for {}{} at α = {}, with the effect given {given}. {}{} Computed by PrismStatistics.",
        if spec.test == Test::Anova { "" } else if spec.one_sided { "a one-sided " } else { "a two-sided " },
        if spec.test == Test::Anova { with_article(test_name(spec.test)) } else { test_name(spec.test).to_string() },
        apa::no_leading_zero(spec.alpha, 3).trim_end_matches('0').trim_end_matches('.'),
        match spec.test {
            Test::OneSample | Test::Paired | Test::Independent => "Power from the noncentral t distribution. ",
            Test::Anova => "Power from the noncentral F distribution with λ = f² × N. ",
            Test::Correlation => "Power from Fisher's z approximation with the critical r taken from the t distribution (as R's pwr.r.test). ",
            _ => "Power from the normal approximation on the arcsine scale (as R's pwr). ",
        },
        if unequal { format!("The second group is {} times the first (rounded up).", apa::plain(o.ratio)) } else { "Equal group sizes.".to_string() }
    );
    let title = match spec.solve_for {
        Solve::N => format!("Power Analysis: sample size for {}", with_article(test_name(spec.test))),
        Solve::Power => format!("Power Analysis: power of {}", with_article(test_name(spec.test))),
        Solve::Effect => format!("Power Analysis: smallest detectable effect for {}", with_article(test_name(spec.test))),
    };
    let mut b = common::bundle(METHOD_ID, METHOD_VERSION, title, serde_json::to_value(spec).expect("a spec always serializes"), CaseAccounting::default(), note);
    set_text(&mut b, "test", test_name(spec.test));
    set_text(&mut b, "symbol", sym);
    set_text(&mut b, "solve_for", match spec.solve_for { Solve::N => "n", Solve::Power => "power", Solve::Effect => "effect" });
    set(&mut b, "effect", es);
    set(&mut b, "alpha", spec.alpha);
    set(&mut b, "target_power", spec.power);
    set(&mut b, "n", point.n as f64);
    set(&mut b, "total", point.total as f64);
    set(&mut b, "power", point.power);
    set(&mut b, "groups", if grouped { k as f64 } else { 1.0 });
    set_text(&mut b, "sides", if spec.one_sided { "one-sided" } else { "two-sided" });
    let mut rows = vec![
        vec![text("Test"), text(if spec.test == Test::Anova { test_name(spec.test).to_string() } else { format!("{} ({})", test_name(spec.test), if spec.one_sided { "one-sided" } else { "two-sided" }) })],
        vec![text(format!("Effect size ({sym})")), num(es, 3)],
        vec![text("α"), num(spec.alpha, 3)],
    ];
    if spec.test == Test::Anova {
        rows.push(vec![text("Groups"), count(k)]);
    }
    if spec.solve_for != Solve::Power {
        rows.push(vec![text("Power asked for"), num(spec.power, 3)]);
    }
    if let (true, Some(n2)) = (unequal, point.n2) {
        rows.push(vec![text("N in group 1"), count(point.n)]);
        rows.push(vec![text("N in group 2"), count(n2)]);
        set(&mut b, "n2", n2 as f64);
    } else if grouped {
        rows.push(vec![text("N per group"), count(point.n)]);
    }
    rows.push(vec![text(if matches!(spec.test, Test::Paired) { "Pairs" } else { "Total N" }), count(point.total)]);
    rows.push(vec![text(if spec.solve_for == Solve::N { "Power reached" } else { "Power" }), num(point.power, 3)]);
    if let Some((d1, d2)) = point.df {
        rows.push(vec![text("Degrees of freedom"), text(if d2.is_nan() { apa::df(d1) } else { format!("{}, {}", apa::df(d1), apa::df(d2)) })]);
    }
    b.tables.push(Table { id: "power".into(), title: "Power analysis".into(), columns: vec!["".into(), "Value".into()], rows, footnotes: Vec::new() });
    // Power at other sample sizes, for a sense of the curve.
    let mut curve = Vec::new();
    let base = point.n as f64;
    let mut seen = Vec::new();
    for f in [0.5, 0.75, 1.0, 1.25, 1.5, 2.0] {
        let n = ((base * f).round() as usize).max(1);
        if seen.contains(&n) {
            continue;
        }
        seen.push(n);
        if let Some(pt) = power_at(spec.test, n, es_abs, o, k) {
            curve.push(vec![count(pt.n), count(pt.total), num(pt.power, 3)]);
        }
    }
    b.tables.push(Table { id: "curve".into(), title: "Power at other sample sizes".into(), columns: vec![if unequal { "N in group 1".into() } else if grouped { "N per group".into() } else { "N".into() }, "Total N".into(), "Power".into()], rows: curve, footnotes: Vec::new() });
    match (spec.effect_source, spec.solve_for) {
        (EffectSource::ThisStudy, Solve::Power) => b.diagnostics.push(Diagnostic {
            id: "observed_power".into(),
            title: "Observed (post hoc) power".into(),
            state: DiagnosticState::ReviewNeeded,
            message: "The effect size is the one this study found, so this is observed power: it follows directly from the study's own p value (a result with p near .05 always has power near .50) and says nothing the p value doesn't. To say what the study could detect, solve for the effect size it had 80% power to find from the smallest effect that would matter (or report the confidence interval of the effect). For a replication, solving for N from this effect is fine, though an effect from one study is usually too large.".into(),
        }),
        (EffectSource::ThisStudy, _) => b.diagnostics.push(Diagnostic {
            id: "observed_power".into(),
            title: "Observed (post hoc) power".into(),
            state: DiagnosticState::NotAssessed,
            message: "The effect size is the one a study found. Planning a new study on it is reasonable, but a single study's effect tends to be larger than the true one, so the N may be too small; a smaller effect, such as the lower end of its confidence interval, is safer.".into(),
        }),
        _ => {}
    }
    b.diagnostics.push(Diagnostic { id: "effect".into(), title: "Effect size".into(), state: DiagnosticState::NotAssessed, message: "The answer is only as good as the effect size it assumes. Base it on earlier studies or the smallest effect that would matter in practice, not on a label like \"medium\" or on the effect a finished study found.".into() });
    if spec.solve_for == Solve::N && point.total > 0 {
        b.diagnostics.push(Diagnostic { id: "attrition".into(), title: "Missing data and dropout".into(), state: DiagnosticState::NotAssessed, message: "This is the number of complete cases needed. Recruit more to allow for dropout and missing answers.".into() });
    }
    Ok(b)
}
