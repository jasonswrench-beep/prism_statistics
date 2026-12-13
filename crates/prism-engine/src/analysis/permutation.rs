//! Permutation tests (`perm.*`, checklist B10): p values from rearranging the data rather than from a distribution.
//!
//! * Two independent groups: the difference in means, over reassignments of cases to groups.
//! * Paired measures: the mean difference, over sign flips of the differences.
//! * Correlation: Pearson's r, over rearrangements of one variable.
//! * One-way ANOVA: the F statistic, over reassignments of cases to groups.
//!
//! When there are at most `exact_limit` rearrangements (100,000 by default) every one is enumerated and the p value is
//! exact; otherwise `resamples` random rearrangements are drawn from a seeded generator and p = (count + 1) / (B + 1).
//! Tests are two-sided: a rearrangement counts when its statistic is at least as far from the null as the observed one.

use prismqda_stats::rng::SplitMix64;

use super::sided::Alternative;
use serde::{Deserialize, Serialize};

use super::common::{self, *};
use crate::apa;
use crate::error::{Error, Result};
use crate::model::{format_code, Dataset};
use crate::result::{ResultBundle, Table};

pub const METHOD_ID: &str = "perm.test";
/// 2: two groups count a left-out case for the same first reason as the t test (group, then outcome).
pub const METHOD_VERSION: u32 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    TwoGroups,
    Paired,
    Correlation,
    Anova,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spec {
    #[serde(default)]
    pub test: Kind,
    /// The outcome (two groups, ANOVA), or the two variables (paired, correlation).
    pub variables: Vec<String>,
    /// The grouping variable (two groups, ANOVA).
    #[serde(default)]
    pub group: Option<String>,
    /// The two group codes (two groups).
    #[serde(default)]
    pub groups: Option<(f64, f64)>,
    #[serde(default = "default_resamples")]
    pub resamples: usize,
    #[serde(default = "default_limit")]
    pub exact_limit: usize,
    #[serde(default = "default_seed")]
    pub seed: u64,
    /// Two-sided, or one-sided: `Greater` when the first group or measure minus the second (or r) is expected above
    /// zero. Not for the ANOVA, whose F counts only large values (PS-80).
    #[serde(default)]
    pub alternative: Alternative,
}

fn default_resamples() -> usize {
    10_000
}

fn default_limit() -> usize {
    100_000
}

fn default_seed() -> u64 {
    20_260_101
}

const TOL: f64 = 1e-12;

/// Whether a rearrangement's statistic `s` is at least as far from the null as the observed `obs`, on the side asked.
fn beyond(s: f64, obs: f64, side: Alternative) -> bool {
    let tol = TOL * obs.abs().max(1.0);
    match side {
        Alternative::TwoSided => s.abs() >= obs.abs() - tol,
        Alternative::Greater => s >= obs - tol,
        Alternative::Less => s <= obs + tol,
    }
}

/// Resamples behind the bootstrap intervals of the permutation tests (PS-63, PS-80).
const BOOT_RESAMPLES: usize = 2000;

/// A 95% percentile bootstrap interval: `stat` gets a fresh random number source for each resample.
fn bootstrap(seed: u64, stat: impl Fn(&mut SplitMix64) -> f64) -> Option<(f64, f64)> {
    let mut rng = SplitMix64::new(seed ^ 0xB007_5EED);
    let mut v: Vec<f64> = (0..BOOT_RESAMPLES).map(|_| stat(&mut rng)).filter(|x| x.is_finite()).collect();
    if v.len() * 10 < BOOT_RESAMPLES * 9 {
        return None;
    }
    v.sort_by(f64::total_cmp);
    let q = |p: f64| {
        let pos = p * (v.len() - 1) as f64;
        let (lo, hi) = (pos.floor() as usize, pos.ceil() as usize);
        v[lo] + (v[hi] - v[lo]) * (pos - lo as f64)
    };
    Some((q(0.025), q(0.975)))
}

fn resample(x: &[f64], rng: &mut SplitMix64) -> Vec<f64> {
    (0..x.len()).map(|_| x[rng.below(x.len())]).collect()
}

fn mean(x: &[f64]) -> f64 {
    x.iter().sum::<f64>() / x.len() as f64
}

fn pearson(x: &[f64], y: &[f64]) -> f64 {
    let (mx, my) = (mean(x), mean(y));
    let (mut sxy, mut sxx, mut syy) = (0.0, 0.0, 0.0);
    for (a, b) in x.iter().zip(y) {
        sxy += (a - mx) * (b - my);
        sxx += (a - mx).powi(2);
        syy += (b - my).powi(2);
    }
    sxy / (sxx * syy).sqrt()
}

/// The one-way F statistic of values with group labels 0..k.
fn f_stat(y: &[f64], g: &[usize], k: usize) -> f64 {
    let n = y.len() as f64;
    let grand = mean(y);
    let mut sums = vec![0.0; k];
    let mut counts = vec![0.0; k];
    for (v, gi) in y.iter().zip(g) {
        sums[*gi] += v;
        counts[*gi] += 1.0;
    }
    let ssb: f64 = sums.iter().zip(&counts).map(|(s, c)| c * (s / c - grand).powi(2)).sum();
    let sst: f64 = y.iter().map(|v| (v - grand).powi(2)).sum();
    (ssb / (k as f64 - 1.0)) / ((sst - ssb) / (n - k as f64))
}

fn ln_choose(n: usize, k: usize) -> f64 {
    prismqda_stats::dist::ln_choose(n as f64, k as f64)
}

/// Shuffles in place (Fisher-Yates).
fn shuffle<T>(v: &mut [T], rng: &mut SplitMix64) {
    for i in (1..v.len()).rev() {
        let j = rng.below(i + 1);
        v.swap(i, j);
    }
}

/// Calls `f` with every subset of size k of 0..n (as a membership mask), in lexicographic order.
fn for_each_subset(n: usize, k: usize, f: &mut dyn FnMut(&[bool])) {
    let mut idx: Vec<usize> = (0..k).collect();
    let mut mask = vec![false; n];
    loop {
        mask.iter_mut().for_each(|m| *m = false);
        for &i in &idx {
            mask[i] = true;
        }
        f(&mask);
        // The rightmost index that can still move right.
        let mut i = k;
        while i > 0 && idx[i - 1] == n - k + i - 1 {
            i -= 1;
        }
        if i == 0 {
            return;
        }
        idx[i - 1] += 1;
        for j in i..k {
            idx[j] = idx[j - 1] + 1;
        }
    }
}

/// The permutation p value and how it was found: (p, number of rearrangements, exact?).
pub struct Outcome {
    pub p: f64,
    pub count: usize,
    pub exact: bool,
}

pub fn two_groups(x1: &[f64], x2: &[f64], resamples: usize, limit: usize, seed: u64, side: Alternative) -> Outcome {
    let all: Vec<f64> = x1.iter().chain(x2).copied().collect();
    let (n1, n) = (x1.len(), all.len());
    let total: f64 = all.iter().sum();
    let obs = mean(x1) - mean(x2);
    let stat = |s1: f64| s1 / n1 as f64 - (total - s1) / (n - n1) as f64;
    if ln_choose(n, n1) <= (limit as f64).ln() {
        let (mut hits, mut count) = (0usize, 0usize);
        for_each_subset(n, n1, &mut |mask| {
            let s1: f64 = all.iter().zip(mask).filter(|(_, m)| **m).map(|(v, _)| v).sum();
            if beyond(stat(s1), obs, side) {
                hits += 1;
            }
            count += 1;
        });
        return Outcome { p: hits as f64 / count as f64, count, exact: true };
    }
    let mut rng = SplitMix64::new(seed);
    let mut v = all.clone();
    let mut hits = 0;
    for r in 0..resamples {
        if crate::job::step(r, resamples) {
            break;
        }
        shuffle(&mut v, &mut rng);
        if beyond(stat(v[..n1].iter().sum()), obs, side) {
            hits += 1;
        }
    }
    Outcome { p: (hits + 1) as f64 / (resamples + 1) as f64, count: resamples, exact: false }
}

pub fn paired(d: &[f64], resamples: usize, limit: usize, seed: u64, side: Alternative) -> Outcome {
    let n = d.len();
    let obs = d.iter().sum::<f64>();
    if (n as f64) * 2f64.ln() <= (limit as f64).ln() {
        let mut hits = 0usize;
        let count = 1usize << n;
        for m in 0..count {
            if m % 4096 == 0 && crate::job::step(m, count) {
                break;
            }
            let s: f64 = d.iter().enumerate().map(|(i, v)| if m >> i & 1 == 1 { -v } else { *v }).sum();
            if beyond(s, obs, side) {
                hits += 1;
            }
        }
        return Outcome { p: hits as f64 / count as f64, count, exact: true };
    }
    let mut rng = SplitMix64::new(seed);
    let mut hits = 0;
    for r in 0..resamples {
        if crate::job::step(r, resamples) {
            break;
        }
        let s: f64 = d.iter().map(|v| if rng.next_u64() & 1 == 1 { -v } else { *v }).sum();
        if beyond(s, obs, side) {
            hits += 1;
        }
    }
    Outcome { p: (hits + 1) as f64 / (resamples + 1) as f64, count: resamples, exact: false }
}

pub fn correlation(x: &[f64], y: &[f64], resamples: usize, limit: usize, seed: u64, side: Alternative) -> Outcome {
    let n = x.len();
    let obs = pearson(x, y);
    let ln_fact: f64 = (1..=n).map(|i| (i as f64).ln()).sum();
    if ln_fact <= (limit as f64).ln() {
        // Every ordering of y (Heap's algorithm).
        let mut v = y.to_vec();
        let mut c = vec![0usize; n];
        let (mut hits, mut count) = (0usize, 0usize);
        let mut check = |v: &[f64]| {
            if beyond(pearson(x, v), obs, side) {
                hits += 1;
            }
            count += 1;
        };
        check(&v);
        let mut i = 0;
        while i < n {
            if c[i] < i {
                if i % 2 == 0 { v.swap(0, i) } else { v.swap(c[i], i) }
                check(&v);
                c[i] += 1;
                i = 0;
            } else {
                c[i] = 0;
                i += 1;
            }
        }
        return Outcome { p: hits as f64 / count as f64, count, exact: true };
    }
    let mut rng = SplitMix64::new(seed);
    let mut v = y.to_vec();
    let mut hits = 0;
    for r in 0..resamples {
        if crate::job::step(r, resamples) {
            break;
        }
        shuffle(&mut v, &mut rng);
        if beyond(pearson(x, &v), obs, side) {
            hits += 1;
        }
    }
    Outcome { p: (hits + 1) as f64 / (resamples + 1) as f64, count: resamples, exact: false }
}

pub fn anova(y: &[f64], g: &[usize], k: usize, resamples: usize, seed: u64) -> Outcome {
    let obs = f_stat(y, g, k);
    let mut rng = SplitMix64::new(seed);
    let mut labels = g.to_vec();
    let mut hits = 0;
    for r in 0..resamples {
        if crate::job::step(r, resamples) {
            break;
        }
        shuffle(&mut labels, &mut rng);
        if f_stat(y, &labels, k) >= obs - TOL * obs.max(1.0) {
            hits += 1;
        }
    }
    Outcome { p: (hits + 1) as f64 / (resamples + 1) as f64, count: resamples, exact: false }
}

/// What each test hands back: title, statistic name and value, outcome, cases used and total, the tally, extra rows.
type Prepared<'a> = (String, &'a str, f64, Outcome, usize, usize, Tally, Vec<(String, f64)>);

pub fn run(ds: &Dataset, spec: &Spec) -> Result<ResultBundle> {
    if !(100..=1_000_000).contains(&spec.resamples) {
        return Err(Error::Invalid("The number of random rearrangements must be between 100 and 1,000,000.".into()));
    }
    let need = match spec.test {
        Kind::Paired | Kind::Correlation => 2,
        _ => 1,
    };
    if spec.test == Kind::Anova && !spec.alternative.is_two_sided() {
        return Err(Error::Invalid("The permutation ANOVA's F counts only large values, so it has no one-sided form.".into()));
    }
    let side = spec.alternative;
    // The bootstrap interval of the statistic and an effect size, beside the permutation p (PS-63, PS-80).
    let mut interval: Option<(f64, f64)> = None;
    let mut effect: Option<(&str, f64)> = None;
    if spec.variables.len() != need {
        return Err(Error::Invalid(format!("This test needs {need} variable{}.", if need == 1 { "" } else { "s" })));
    }
    let label = |n: &str| ds.variable(n).map(|v| v.display_name().to_string());
    let how = |o: &Outcome| if o.exact { format!("exact, over all {} rearrangements", crate::apa::thousands(o.count)) } else { format!("Monte Carlo, {} random rearrangements (seed {}); p = (count + 1) / ({} + 1)", crate::apa::thousands(o.count), spec.seed, crate::apa::thousands(o.count)) };
    // Which value was subtracted from which, for the table and the paragraph.
    let mut order = String::new();
    // The ANOVA's groups (label, n, mean, SD), degrees of freedom and η², for its descriptive table.
    let mut anova_info: Option<(Vec<(String, usize, f64, f64)>, f64, f64, f64)> = None;
    let (title, stat_name, stat, o, n, total, tally, extra): Prepared = match spec.test {
        Kind::TwoGroups | Kind::Anova => {
            let gname = spec.group.as_ref().ok_or_else(|| Error::Invalid("Choose the grouping variable.".into()))?;
            let yname = &spec.variables[0];
            let (ylab, glab) = (label(yname)?, label(gname)?);
            if spec.test == Kind::TwoGroups {
                let (c1, c2) = spec.groups.ok_or_else(|| Error::Invalid("Choose the two groups' codes.".into()))?;
                let (ys, gs) = (numeric(ds, yname)?, numeric(ds, gname)?);
                let mut tally = Tally::default();
                let (mut x1, mut x2) = (Vec::new(), Vec::new());
                // The group first, then the outcome, as the t test counts them.
                for (y, g) in ys.iter().zip(&gs) {
                    if tally.check(g, gname) {
                        continue;
                    }
                    let gv = g.value().expect("checked");
                    if gv != c1 && gv != c2 {
                        tally.add("in neither compared group");
                        continue;
                    }
                    if tally.check(y, yname) {
                        continue;
                    }
                    if gv == c1 { x1.push(y.value().expect("checked")) } else { x2.push(y.value().expect("checked")) }
                }
                if x1.len() < 2 || x2.len() < 2 {
                    return Err(Error::Invalid("Each group needs at least two values.".into()));
                }
                let diff = mean(&x1) - mean(&x2);
                let gv = ds.variable(gname)?;
                let o = two_groups(&x1, &x2, spec.resamples, spec.exact_limit, spec.seed, side);
                interval = bootstrap(spec.seed, |rng| mean(&resample(&x1, rng)) - mean(&resample(&x2, rng)));
                {
                    let ss = |x: &[f64]| { let m = mean(x); x.iter().map(|v| (v - m).powi(2)).sum::<f64>() };
                    let pooled = ((ss(&x1) + ss(&x2)) / (x1.len() + x2.len() - 2) as f64).sqrt();
                    if pooled > 0.0 {
                        effect = Some(("Cohen's d", diff / pooled));
                    }
                }
                (format!("Permutation Test: {ylab} by {glab}"), "Difference in means", diff, o, x1.len() + x2.len(), ys.len(), tally.in_order(&[&format!("{gname} "), "in neither compared group", &format!("{yname} ")]), {
                    let sd = |x: &[f64]| { let m = mean(x); (x.iter().map(|v| (v - m).powi(2)).sum::<f64>() / (x.len() as f64 - 1.0)).sqrt() };
                    let (g1, g2) = (format!("{} ({})", gv.value_text(c1), format_code(c1)), format!("{} ({})", gv.value_text(c2), format_code(c2)));
                    order = format!("{} minus {}", gv.value_text(c1), gv.value_text(c2));
                    vec![(format!("N, {g1}"), x1.len() as f64), (format!("Mean, {g1}"), mean(&x1)), (format!("SD, {g1}"), sd(&x1)), (format!("N, {g2}"), x2.len() as f64), (format!("Mean, {g2}"), mean(&x2)), (format!("SD, {g2}"), sd(&x2))]
                })
            } else {
                let super::anova_oneway::Split { groups, levels, tally, total, .. } = super::anova_oneway::split(ds, yname, gname)?;
                if groups.len() < 2 {
                    return Err(Error::Invalid("The test needs at least two groups with data.".into()));
                }
                let y: Vec<f64> = groups.iter().flatten().copied().collect();
                let g: Vec<usize> = groups.iter().enumerate().flat_map(|(i, v)| std::iter::repeat_n(i, v.len())).collect();
                let f = f_stat(&y, &g, groups.len());
                let o = anova(&y, &g, groups.len(), spec.resamples, spec.seed);
                let (k, n) = (groups.len() as f64, y.len() as f64);
                let (df1, df2) = (k - 1.0, n - k);
                // η² = SSB / SST, from F: F·df1 / (F·df1 + df2).
                let eta2 = f * df1 / (f * df1 + df2);
                let sd = |x: &[f64]| if x.len() < 2 { f64::NAN } else { let m = mean(x); (x.iter().map(|v| (v - m).powi(2)).sum::<f64>() / (x.len() as f64 - 1.0)).sqrt() };
                let rows = levels.iter().zip(&groups).map(|(l, x)| (l.label.clone(), x.len(), mean(x), sd(x))).collect();
                anova_info = Some((rows, df1, df2, eta2));
                (format!("Permutation ANOVA: {ylab} by {glab}"), "F", f, o, y.len(), total, tally, Vec::new())
            }
        }
        Kind::Paired | Kind::Correlation => {
            let (a, c) = (&spec.variables[0], &spec.variables[1]);
            let (la, lc) = (label(a)?, label(c)?);
            let (x, y, tally, total) = super::ttest_paired::matched(ds, a, c)?;
            if x.len() < 3 {
                return Err(Error::Invalid("The test needs at least three cases with both values.".into()));
            }
            if spec.test == Kind::Paired {
                let d: Vec<f64> = x.iter().zip(&y).map(|(u, v)| u - v).collect();
                let o = paired(&d, spec.resamples, spec.exact_limit, spec.seed, side);
                interval = bootstrap(spec.seed, |rng| mean(&resample(&d, rng)));
                {
                    let m = mean(&d);
                    let sd = (d.iter().map(|v| (v - m).powi(2)).sum::<f64>() / (d.len() as f64 - 1.0)).sqrt();
                    if sd > 0.0 {
                        effect = Some(("Cohen's dz", m / sd));
                    }
                }
                order = format!("{la} minus {lc}");
                (format!("Paired Permutation Test: {la} and {lc}"), "Mean difference", mean(&d), o, d.len(), total, tally, Vec::new())
            } else {
                if let Some(l) = constant(&[x.clone(), y.clone()], &[la.clone(), lc.clone()]) {
                    return Err(Error::Invalid(constant_reason(l)));
                }
                let o = correlation(&x, &y, spec.resamples, spec.exact_limit, spec.seed, side);
                interval = bootstrap(spec.seed, |rng| {
                    let pick: Vec<usize> = (0..x.len()).map(|_| rng.below(x.len())).collect();
                    let (a, c): (Vec<f64>, Vec<f64>) = pick.iter().map(|&i| (x[i], y[i])).unzip();
                    pearson(&a, &c)
                });
                (format!("Permutation Test of Correlation: {la} and {lc}"), "Pearson r", pearson(&x, &y), o, x.len(), total, tally, Vec::new())
            }
        }
    };
    // F is one-tailed by its nature: only large values count against the null.
    let note = if spec.test == Kind::Anova {
        format!("Permutation test: the p value is the share of rearrangements of the data whose F is at least as large as the one observed ({}). It assumes only that, if there is no effect, the rearranged data were as likely as those observed (exchangeability). Computed by PrismStatistics.", how(&o))
    } else {
        let far = match side {
            Alternative::TwoSided => "at least as far from the null as",
            Alternative::Greater => "at least as large as",
            Alternative::Less => "at most as large as",
        };
        format!("Permutation test, {}: the p value is the share of rearrangements of the data whose statistic ({}) is {far} the one observed ({}). It assumes only that, if there is no effect, the rearranged data were as likely as those observed (exchangeability). The 95% confidence interval is a percentile bootstrap ({} resamples). Computed by PrismStatistics.", side.words(), crate::apa::lower_name(stat_name), how(&o), apa::thousands(BOOT_RESAMPLES))
    };
    let mut b = common::bundle(METHOD_ID, METHOD_VERSION, title, serde_json::to_value(spec).expect("a spec always serializes"), tally.accounting(total, n), note);
    set_text(&mut b, "test", serde_json::to_value(spec.test).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default());
    set_text(&mut b, "statistic.name", stat_name);
    if let (Kind::Anova, Some(g)) = (spec.test, spec.group.as_ref()) {
        set_text(&mut b, "y.label", label(&spec.variables[0])?);
        set_text(&mut b, "group.label", label(g)?);
    }
    set(&mut b, "statistic", stat);
    set(&mut b, "p", o.p);
    set_text(&mut b, "alternative", side.words());
    if let Some((lo, hi)) = interval {
        set(&mut b, "ci.lower", lo);
        set(&mut b, "ci.upper", hi);
    }
    if let Some((name, v)) = effect {
        set_text(&mut b, "effect.name", name);
        set(&mut b, "effect", v);
    }
    set(&mut b, "rearrangements", o.count as f64);
    set(&mut b, "exact", if o.exact { 1.0 } else { 0.0 });
    set(&mut b, "n", n as f64);
    let mut rows = vec![vec![text(stat_name), num(stat, 4)]];
    for (l, v) in &extra {
        rows.push(vec![text(l), if l.starts_with("N, ") { count(*v as usize) } else { num(*v, 4) }]);
    }
    if !order.is_empty() {
        set_text(&mut b, "difference.order", order.clone());
        rows[0][0] = text(format!("{stat_name} ({order})"));
    }
    if let Some((lo, hi)) = interval {
        rows.push(vec![text("95% CI lower (bootstrap)"), num(lo, 4)]);
        rows.push(vec![text("95% CI upper (bootstrap)"), num(hi, 4)]);
    }
    if let Some((name, v)) = effect {
        rows.push(vec![text(name), num(v, 3)]);
    }
    if let Some((_, df1, df2, eta2)) = &anova_info {
        set(&mut b, "df1", *df1);
        set(&mut b, "df2", *df2);
        set(&mut b, "eta2", *eta2);
        rows.push(vec![text("df"), text(format!("{}, {}", apa::num(*df1, 0), apa::num(*df2, 0)))]);
        rows.push(vec![text("η²"), num(*eta2, 3)]);
    }
    rows.push(vec![text(if spec.test == Kind::Anova { "p".to_string() } else { format!("p ({})", side.header()) }), p(o.p)]);
    rows.push(vec![text(if o.exact { "Rearrangements (all)" } else { "Random rearrangements" }), count(o.count)]);
    b.tables.push(Table { id: "test".into(), title: "Permutation test".into(), columns: vec!["".into(), "Value".into()], rows, footnotes: vec![if o.exact { "The p value is exact.".into() } else { format!("The Monte Carlo p value varies a little with the seed; with {} rearrangements its standard error is about {}.", o.count, apa::num((o.p * (1.0 - o.p) / o.count as f64).sqrt(), 4)) }] });
    if let Some((groups, ..)) = &anova_info {
        b.tables.insert(0, Table {
            id: "groups".into(),
            title: "Groups".into(),
            columns: vec!["Group".into(), "N".into(), "Mean".into(), "SD".into()],
            rows: groups.iter().map(|(l, n, m, s)| vec![text(l), count(*n), num(*m, 3), num(*s, 3)]).collect(),
            footnotes: vec!["η² is the share of the variance between groups (SSB / SST). The F and its degrees of freedom are the usual ones; only the p value comes from the rearrangements.".into()],
        });
    }
    b.diagnostics.push(common::size_diagnostic(n, format!("{n} {}", if matches!(spec.test, Kind::Paired | Kind::Correlation) { "pairs" } else { "cases" })));
    b.diagnostics.push(common::not_assessed(
        "exchangeability",
        "Exchangeability",
        match spec.test {
            Kind::TwoGroups | Kind::Anova => "The test asks whether the groups could have come from one population. Groups with very different spreads or shapes can give a small p even when their means are alike, so look at a box plot of each group; Welch's or Yuen's test compares the means alone.",
            Kind::Paired => "Flipping the signs of the differences assumes they are symmetric around zero when there is no effect. Look at a histogram of the differences: a strongly skewed shape weakens that.",
            Kind::Correlation => "Rearranging one variable assumes the cases are independent. Look at the scatterplot: a curved pattern or a few extreme cases can make r a poor summary even when the test is valid.",
        },
    ));
    Ok(b)
}
