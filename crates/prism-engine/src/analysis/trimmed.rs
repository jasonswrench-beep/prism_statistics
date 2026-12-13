//! Robust comparisons of trimmed means (checklist B6b), following Wilcox's methods as R's WRS2 implements them:
//!
//! * Yuen's test of two independent groups (`robust.yuen`, WRS2::yuen): trimmed means and winsorized variances, Welch-type
//!   degrees of freedom.
//! * Yuen's test of paired measures (`robust.yuen_paired`, WRS2::yuend).
//! * The heteroscedastic one-way ANOVA of trimmed means (`robust.t1way`, WRS2::t1way).
//!
//! The default trimming is 20% from each end, Wilcox's recommendation. Each variable or pair uses its own valid cases.

use prismqda_stats::dist::{f_sf, norm_cdf, norm_pdf, norm_quantile, t_quantile, t_two_sided};
use serde::{Deserialize, Serialize};

use super::common::{self, *};
use crate::apa;
use crate::error::{Error, Result};
use crate::model::Dataset;
use crate::model::format_code;
use crate::result::{ResultBundle, Table};

pub const YUEN: &str = "robust.yuen";
pub const YUEN_PAIRED: &str = "robust.yuen_paired";
pub const T1WAY: &str = "robust.t1way";
/// 2: two groups count a left-out case for the same first reason as the t test (group, then outcome).
pub const METHOD_VERSION: u32 = 4;

fn default_trim() -> f64 {
    0.2
}

fn default_level() -> f64 {
    0.95
}

/// The trimmed mean, the winsorized variance, and h (the number left after trimming).
pub fn trimmed_stats(x: &[f64], trim: f64) -> (f64, f64, usize) {
    let mut s = x.to_vec();
    s.sort_by(f64::total_cmp);
    let n = s.len();
    let g = (trim * n as f64).floor() as usize;
    let h = n - 2 * g;
    let tm = s[g..n - g].iter().sum::<f64>() / h as f64;
    let w = winsorize(x, trim);
    let m = w.iter().sum::<f64>() / n as f64;
    let var = w.iter().map(|v| (v - m).powi(2)).sum::<f64>() / (n - 1) as f64;
    (tm, var, h)
}

/// The factor that puts a winsorized SD on the scale of an ordinary SD for normal data (WRS2's `cterm`): the square
/// root of the variance of a standard normal winsorized at the trimming proportion.
fn winsor_scale(trim: f64) -> f64 {
    if trim <= 0.0 {
        return 1.0;
    }
    let (a, b) = (norm_quantile(trim), norm_quantile(1.0 - trim));
    // The integral of x² φ(x) from a to b, plus the two tails set at the cut points.
    let inner = norm_cdf(b) - norm_cdf(a) - (b * norm_pdf(b) - a * norm_pdf(a));
    (inner + 2.0 * a * a * trim).sqrt()
}

/// The values winsorized at the trimming points (each value keeps its place).
fn winsorize(x: &[f64], trim: f64) -> Vec<f64> {
    let mut s = x.to_vec();
    s.sort_by(f64::total_cmp);
    let n = s.len();
    let g = (trim * n as f64).floor() as usize;
    let (lo, hi) = (s[g], s[n - g - 1]);
    x.iter().map(|v| v.clamp(lo, hi)).collect()
}

fn check_trim(t: f64) -> Result<()> {
    if !(0.0..0.5).contains(&t) {
        return Err(Error::Invalid("The proportion trimmed from each end must be at least 0 and below 0.5 (0.2 is usual).".into()));
    }
    Ok(())
}

/// Decimals for a mean or difference in its data's units: two from 1,000 up (dollars, 70,023.11), three below
/// (PS-67).
fn dec(v: f64) -> u8 {
    if v.abs() >= 1000.0 { 2 } else { 3 }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct YuenSpec {
    pub test_variables: Vec<String>,
    pub grouping_variable: String,
    pub groups: (f64, f64),
    #[serde(default = "default_trim")]
    pub trim: f64,
    #[serde(default = "default_level")]
    pub level: f64,
}

pub fn yuen(ds: &Dataset, spec: &YuenSpec) -> Result<Vec<ResultBundle>> {
    check_trim(spec.trim)?;
    check_level(spec.level)?;
    if spec.test_variables.is_empty() {
        return Err(Error::Invalid("Choose at least one test variable.".into()));
    }
    spec.test_variables.iter().map(|y| yuen_one(ds, spec, y)).collect()
}

fn yuen_one(ds: &Dataset, spec: &YuenSpec, name: &str) -> Result<ResultBundle> {
    let y_var = ds.variable(name)?;
    let g_var = ds.variable(&spec.grouping_variable)?;
    let (ys, gs) = (numeric(ds, name)?, numeric(ds, &spec.grouping_variable)?);
    let (c1, c2) = spec.groups;
    let mut tally = Tally::default();
    let (mut x1, mut x2) = (Vec::new(), Vec::new());
    // Each case is counted once, for the first reason, in the order the t test uses: the group, then the outcome.
    for (y, g) in ys.iter().zip(&gs) {
        if tally.check(g, &spec.grouping_variable) {
            continue;
        }
        let gv = g.value().expect("checked");
        if gv != c1 && gv != c2 {
            tally.add("in neither compared group");
            continue;
        }
        if tally.check(y, name) {
            continue;
        }
        if gv == c1 {
            x1.push(y.value().expect("checked"));
        } else {
            x2.push(y.value().expect("checked"));
        }
    }
    let (l1, l2) = (g_var.value_text(c1), g_var.value_text(c2));
    let pct = apa::num(spec.trim * 100.0, 0);
    let lv = level_text(spec.level);
    let note = format!("Yuen’s test of {pct}% trimmed means for two independent groups ({l1} = {}, {l2} = {}), with winsorized variances and Welch-type degrees of freedom, as R's WRS2::yuen; {lv} confidence interval for the difference ({l1} minus {l2}). Cases were used when both variables had valid values. Computed by PrismStatistics.", format_code(c1), format_code(c2));
    let mut b = common::bundle(YUEN, METHOD_VERSION, format!("Yuen’s Test: {}", y_var.display_name()), serde_json::to_value(spec).expect("a spec always serializes"), tally.in_order(&[&format!("{} ", spec.grouping_variable), "in neither compared group", &format!("{name} ")]).accounting(ys.len(), x1.len() + x2.len()), note);
    set_text(&mut b, "y.label", y_var.display_name());
    set_text(&mut b, "g1.label", l1.clone());
    set_text(&mut b, "g2.label", l2.clone());
    set(&mut b, "trim", spec.trim);
    set(&mut b, "level", spec.level);
    if x1.len() < 3 || x2.len() < 3 {
        fail(&mut b, format!("Each group needs at least three values. {l1}: {}, {l2}: {}.", x1.len(), x2.len()));
        return Ok(b);
    }
    let (m1, v1, h1) = trimmed_stats(&x1, spec.trim);
    let (m2, v2, h2) = trimmed_stats(&x2, spec.trim);
    let d1 = (x1.len() - 1) as f64 * v1 / (h1 * (h1 - 1)) as f64;
    let d2 = (x2.len() - 1) as f64 * v2 / (h2 * (h2 - 1)) as f64;
    let se = (d1 + d2).sqrt();
    if se == 0.0 {
        fail(&mut b, "Neither group varies after winsorizing, so the test statistic is undefined.");
        return Ok(b);
    }
    let diff = m1 - m2;
    let t = diff / se;
    let df = (d1 + d2).powi(2) / (d1 * d1 / (h1 - 1) as f64 + d2 * d2 / (h2 - 1) as f64);
    let pv = t_two_sided(t, df);
    let q = t_quantile(1.0 - (1.0 - spec.level) / 2.0, df);
    for (k, v) in [("g1.n", x1.len() as f64), ("g2.n", x2.len() as f64), ("g1.tmean", m1), ("g2.tmean", m2), ("diff", diff), ("se", se), ("t", t), ("df", df), ("p", pv), ("ci.lower", diff - q * se), ("ci.upper", diff + q * se)] {
        set(&mut b, k, v);
    }
    b.tables.push(Table {
        id: "groups".into(),
        title: "Trimmed means".into(),
        columns: vec![g_var.display_name().into(), "N".into(), format!("{pct}% trimmed mean"), "Winsorized SD".into()],
        rows: vec![vec![text(&l1), count(x1.len()), num(m1, dec(m1)), num(v1.sqrt(), dec(m1))], vec![text(&l2), count(x2.len()), num(m2, dec(m2)), num(v2.sqrt(), dec(m2))]],
        footnotes: Vec::new(),
    });
    b.tables.push(Table {
        id: "test".into(),
        title: "Yuen’s test".into(),
        columns: vec!["Difference".into(), "SE".into(), "t".into(), "df".into(), "p".into(), format!("{lv} CI lower"), format!("{lv} CI upper")],
        rows: vec![vec![num(diff, dec(diff)), num(se, dec(diff)), num(t, 3), num(df, 2), p(pv), num(diff - q * se, dec(diff)), num(diff + q * se, dec(diff))]],
        footnotes: vec![format!("Difference = {l1} minus {l2}.")],
    });
    // The robust standardized difference of Algina, Keselman and Penfield (2005), as WRS2::akp.effect: the difference
    // in trimmed means over the pooled winsorized SD, rescaled so it equals Cohen's d for normal data.
    let (n1, n2) = (x1.len() as f64, x2.len() as f64);
    let sp = (((n1 - 1.0) * v1 + (n2 - 1.0) * v2) / (n1 + n2 - 2.0)).sqrt();
    if sp > 0.0 {
        let akp = winsor_scale(spec.trim) * diff / sp;
        set(&mut b, "akp", akp);
        b.tables.push(Table {
            id: "effect".into(),
            title: "Effect size".into(),
            columns: vec!["Measure".into(), "Estimate".into()],
            rows: vec![vec![text("Robust d (AKP)"), num(akp, 3)]],
            footnotes: vec![format!("Algina, Keselman and Penfield's robust d: the difference in {pct}% trimmed means over the pooled winsorized SD, rescaled to equal Cohen's d when the data are normal (as R's WRS2::akp.effect). Its interval in WRS2 is a bootstrap and is not given here.")],
        });
    }
    b.diagnostics.push(size_diagnostic(x1.len().min(x2.len()), format!("The smaller group has {} cases", x1.len().min(x2.len()))));
    b.diagnostics.push(not_assessed("shape", "Shape and outliers", "Trimming makes the test robust to outliers and skew in the tails, but look at a box plot of each group: a few extreme values are expected, a second peak or a group of identical values is not."));
    Ok(b)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PairedSpec {
    pub pairs: Vec<(String, String)>,
    #[serde(default = "default_trim")]
    pub trim: f64,
    #[serde(default = "default_level")]
    pub level: f64,
}

pub fn yuen_paired(ds: &Dataset, spec: &PairedSpec) -> Result<Vec<ResultBundle>> {
    check_trim(spec.trim)?;
    check_level(spec.level)?;
    if spec.pairs.is_empty() {
        return Err(Error::Invalid("Choose at least one pair of variables.".into()));
    }
    spec.pairs.iter().map(|(a, c)| paired_one(ds, spec, a, c)).collect()
}

fn paired_one(ds: &Dataset, spec: &PairedSpec, first: &str, second: &str) -> Result<ResultBundle> {
    let (l1, l2) = (ds.variable(first)?.display_name().to_string(), ds.variable(second)?.display_name().to_string());
    let (x, y, tally, total) = super::ttest_paired::matched(ds, first, second)?;
    let pct = apa::num(spec.trim * 100.0, 0);
    let lv = level_text(spec.level);
    let note = format!("Yuen’s test of {pct}% trimmed means for paired measures ({l1} minus {l2}), with the winsorized covariance, as R's WRS2::yuend; {lv} confidence interval. Cases were used when both variables had valid values. Computed by PrismStatistics.");
    let mut b = common::bundle(YUEN_PAIRED, METHOD_VERSION, format!("Paired Yuen Test: {l1} and {l2}"), serde_json::to_value(spec).expect("a spec always serializes"), tally.accounting(total, x.len()), note);
    set_text(&mut b, "x1.label", l1.clone());
    set_text(&mut b, "x2.label", l2.clone());
    set(&mut b, "trim", spec.trim);
    set(&mut b, "level", spec.level);
    let n = x.len();
    if n < 3 {
        fail(&mut b, format!("The test needs at least three cases with both values; there are {n}."));
        return Ok(b);
    }
    let g = (spec.trim * n as f64).floor() as usize;
    let h = n - 2 * g;
    let (wx, wy) = (winsorize(&x, spec.trim), winsorize(&y, spec.trim));
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
    let (mx, my) = (mean(&wx), mean(&wy));
    let q1: f64 = wx.iter().map(|v| (v - mx).powi(2)).sum();
    let q2: f64 = wy.iter().map(|v| (v - my).powi(2)).sum();
    let q3: f64 = wx.iter().zip(&wy).map(|(a, c)| (a - mx) * (c - my)).sum();
    let se = ((q1 + q2 - 2.0 * q3) / (h * (h - 1)) as f64).sqrt();
    let (tx, _, _) = trimmed_stats(&x, spec.trim);
    let (ty, _, _) = trimmed_stats(&y, spec.trim);
    if se == 0.0 {
        fail(&mut b, "The winsorized differences don't vary, so the test statistic is undefined.");
        return Ok(b);
    }
    let diff = tx - ty;
    let t = diff / se;
    let df = (h - 1) as f64;
    let pv = t_two_sided(t, df);
    let q = t_quantile(1.0 - (1.0 - spec.level) / 2.0, df);
    for (k, v) in [("n", n as f64), ("x1.tmean", tx), ("x2.tmean", ty), ("diff", diff), ("se", se), ("t", t), ("df", df), ("p", pv), ("ci.lower", diff - q * se), ("ci.upper", diff + q * se)] {
        set(&mut b, k, v);
    }
    b.tables.push(Table {
        id: "test".into(),
        title: "Paired Yuen test".into(),
        columns: vec!["Pair".into(), format!("{pct}% trimmed mean (1)"), format!("{pct}% trimmed mean (2)"), "Difference".into(), "SE".into(), "t".into(), "df".into(), "p".into(), format!("{lv} CI lower"), format!("{lv} CI upper")],
        rows: vec![vec![text(format!("{l1} − {l2}")), num(tx, dec(tx)), num(ty, dec(ty)), num(diff, dec(diff)), num(se, dec(diff)), num(t, 3), num(df, 0), p(pv), num(diff - q * se, dec(diff)), num(diff + q * se, dec(diff))]],
        footnotes: vec!["The difference is between the trimmed means of the two measures.".into()],
    });
    b.diagnostics.push(size_diagnostic(n, format!("{n} cases with both values")));
    b.diagnostics.push(not_assessed("shape", "Shape of the differences", "Trimming guards against outlying values, but look at a histogram of the differences: with few pairs a skewed shape still matters."));
    Ok(b)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct T1waySpec {
    pub dependent: Vec<String>,
    pub factor: String,
    #[serde(default = "default_trim")]
    pub trim: f64,
    /// Pairwise comparisons of the trimmed means, as WRS2::lincon (PS-87).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pairwise: bool,
}

/// Pairwise comparisons of trimmed means, as WRS2::lincon (PS-87): Yuen's test for each pair (the difference of the
/// trimmed means over √(dⱼ + dₖ), dⱼ = (nⱼ − 1) s²wⱼ / (hⱼ(hⱼ − 1)), on Welch-type df), p values adjusted by Hochberg's
/// method as lincon's are, and intervals at 95% familywise from the studentized maximum modulus for the number of
/// pairs, computed here by integration (lincon interpolates a table, so its limits can differ in the third digit).
fn pairwise(b: &mut ResultBundle, stats: &[(f64, f64, usize, usize)], labels: &[String], pct: &str) {
    let d: Vec<f64> = stats.iter().map(|(_, v, h, n)| (*n as f64 - 1.0) * v / (*h as f64 * (*h as f64 - 1.0))).collect();
    let mut pairs = Vec::new();
    for a in 0..stats.len() {
        for c in a + 1..stats.len() {
            let diff = stats[a].0 - stats[c].0;
            let se = (d[a] + d[c]).sqrt();
            let df = (d[a] + d[c]).powi(2) / (d[a].powi(2) / (stats[a].2 as f64 - 1.0) + d[c].powi(2) / (stats[c].2 as f64 - 1.0));
            let t = diff / se;
            pairs.push((a, c, diff, se, t, df, t_two_sided(t, df)));
        }
    }
    let cc = pairs.len();
    let adj = hochberg(&pairs.iter().map(|p| p.6).collect::<Vec<_>>());
    let mut rows = Vec::new();
    for (k, ((a, c, diff, se, t, df, pv), pa)) in pairs.iter().zip(&adj).enumerate() {
        let crit = smm_quantile(0.95, cc, *df);
        let key = format!("pair.{}", k + 1);
        set_text(b, format!("{key}.label"), format!("{} − {}", labels[*a], labels[*c]));
        for (f, v) in [("diff", *diff), ("se", *se), ("t", *t), ("df", *df), ("p", *pv), ("p.adjusted", *pa), ("ci.lower", diff - crit * se), ("ci.upper", diff + crit * se)] {
            set(b, format!("{key}.{f}"), v);
        }
        rows.push(vec![text(format!("{} − {}", labels[*a], labels[*c])), num(*diff, dec(*diff)), num(*se, dec(*diff)), num(*t, 3), num(*df, 2), p(*pv), p(*pa), num(diff - crit * se, dec(*diff)), num(diff + crit * se, dec(*diff))]);
    }
    set(b, "pairs", cc as f64);
    b.tables.push(Table {
        id: "pairwise".into(),
        title: "Pairwise comparisons of trimmed means".into(),
        columns: vec!["Pair".into(), "Difference".into(), "SE".into(), "t".into(), "df".into(), "p".into(), "p (Hochberg)".into(), "95% CI lower".into(), "95% CI upper".into()],
        rows,
        footnotes: vec![format!("Yuen's test of the {pct}% trimmed means for each pair, as WRS2::lincon; p values adjusted by Hochberg's method across the {cc} pairs, and intervals at 95% for all {cc} together (studentized maximum modulus).")],
    });
}

/// Hochberg's step-up adjustment, as R's p.adjust(method = "hochberg").
fn hochberg(p: &[f64]) -> Vec<f64> {
    let m = p.len();
    let mut idx: Vec<usize> = (0..m).collect();
    idx.sort_by(|a, c| p[*c].total_cmp(&p[*a]));
    let mut out = vec![0.0; m];
    let mut run = f64::INFINITY;
    for (r, &i) in idx.iter().enumerate() {
        run = run.min((r as f64 + 1.0) * p[i]);
        out[i] = run.min(1.0);
    }
    out
}

/// The quantile of the studentized maximum modulus: the c with P(max |Tᵢ| ≤ c) = prob for k independent t statistics
/// on df degrees of freedom, P = E[(2Φ(c·s) − 1)^k] with s = √(χ²_df / df), by Simpson's rule over s and bisection.
fn smm_quantile(prob: f64, k: usize, df: f64) -> f64 {
    let ln_norm = (df / 2.0) * df.ln() - (df / 2.0 - 1.0) * std::f64::consts::LN_2 - prismqda_stats::dist::ln_gamma(df / 2.0);
    let dens = |s: f64| if s <= 0.0 { 0.0 } else { (ln_norm + (df - 1.0) * s.ln() - df * s * s / 2.0).exp() };
    let cdf = |c: f64| {
        let (lo, hi, n) = (0.0f64, 1.0 + 12.0 / df.sqrt(), 4000usize);
        let h = (hi - lo) / n as f64;
        let f = |s: f64| dens(s) * (2.0 * prismqda_stats::dist::norm_cdf(c * s) - 1.0).powi(k as i32);
        let mut sum = f(lo) + f(hi);
        for i in 1..n {
            sum += f(lo + i as f64 * h) * if i % 2 == 1 { 4.0 } else { 2.0 };
        }
        sum * h / 3.0
    };
    let (mut a, mut z) = (0.0, 50.0);
    for _ in 0..100 {
        let m = (a + z) / 2.0;
        if cdf(m) < prob { a = m } else { z = m }
    }
    (a + z) / 2.0
}

/// Wilcox and Tian's explanatory power (as WRS2's t1wayv2): the variance of the groups' trimmed means over the
/// winsorized variance of all the values, put on the scale of a variance for normal data. With unequal groups it is
/// the average over random subsamples of the smallest group's size from each group (100, as WRS2, but seeded here).
fn explanatory_power(groups: &[Vec<f64>], trim: f64) -> f64 {
    let cterm = winsor_scale(trim).powi(2);
    let one = |gs: &[Vec<f64>]| -> f64 {
        let means: Vec<f64> = gs.iter().map(|g| trimmed_stats(g, trim).0).collect();
        let m = means.iter().sum::<f64>() / means.len() as f64;
        let top = means.iter().map(|v| (v - m).powi(2)).sum::<f64>() / (means.len() - 1) as f64;
        let pooled: Vec<f64> = gs.iter().flatten().copied().collect();
        top / (trimmed_stats(&pooled, trim).1 / cterm)
    };
    let smallest = groups.iter().map(Vec::len).min().unwrap_or(0);
    if groups.iter().all(|g| g.len() == smallest) {
        return one(groups);
    }
    let mut rng = prismqda_stats::rng::SplitMix64::new(20_260_101);
    let reps = 100;
    let mut total = 0.0;
    for _ in 0..reps {
        // A sample without replacement of the smallest size from each group (a partial shuffle).
        let sub: Vec<Vec<f64>> = groups
            .iter()
            .map(|g| {
                let mut v = g.clone();
                for i in 0..smallest {
                    let j = i + rng.below(v.len() - i);
                    v.swap(i, j);
                }
                v.truncate(smallest);
                v
            })
            .collect();
        total += one(&sub);
    }
    total / reps as f64
}

pub fn t1way(ds: &Dataset, spec: &T1waySpec) -> Result<Vec<ResultBundle>> {
    check_trim(spec.trim)?;
    if spec.dependent.is_empty() {
        return Err(Error::Invalid("Choose at least one dependent variable.".into()));
    }
    spec.dependent.iter().map(|y| t1way_one(ds, spec, y)).collect()
}

fn t1way_one(ds: &Dataset, spec: &T1waySpec, name: &str) -> Result<ResultBundle> {
    let y_var = ds.variable(name)?;
    let f_var = ds.variable(&spec.factor)?;
    let super::anova_oneway::Split { groups, levels, tally, total, .. } = super::anova_oneway::split(ds, name, &spec.factor)?;
    let pct = apa::num(spec.trim * 100.0, 0);
    let note = format!("Heteroscedastic one-way ANOVA of {pct}% trimmed means (Wilcox's method, as R's WRS2::t1way): it assumes neither equal variances nor normality. Groups are the categories of {} with data. Computed by PrismStatistics.", f_var.display_name());
    let analyzed: usize = groups.iter().map(Vec::len).sum();
    let mut b = common::bundle(T1WAY, METHOD_VERSION, format!("Robust ANOVA: {} by {}", y_var.display_name(), f_var.display_name()), serde_json::to_value(spec).expect("a spec always serializes"), tally.accounting(total, analyzed), note);
    set_text(&mut b, "y.label", y_var.display_name());
    set_text(&mut b, "factor.label", f_var.display_name());
    set(&mut b, "trim", spec.trim);
    let j = groups.len();
    set(&mut b, "k", j as f64);
    if j < 2 || groups.iter().any(|g| g.len() < 3) {
        fail(&mut b, "The test needs at least two groups, each with at least three values.");
        return Ok(b);
    }
    let stats: Vec<(f64, f64, usize, usize)> = groups.iter().map(|g| { let (m, v, h) = trimmed_stats(g, spec.trim); (m, v, h, g.len()) }).collect();
    let w: Vec<f64> = stats.iter().map(|(_, v, h, n)| (h * (h - 1)) as f64 / ((n - 1) as f64 * v)).collect();
    if w.iter().any(|x| !x.is_finite()) {
        fail(&mut b, "A group doesn't vary after winsorizing, so the test is undefined.");
        return Ok(b);
    }
    let u: f64 = w.iter().sum();
    let xt: f64 = w.iter().zip(&stats).map(|(wi, s)| wi * s.0).sum::<f64>() / u;
    let jf = j as f64;
    let a = w.iter().zip(&stats).map(|(wi, s)| wi * (s.0 - xt).powi(2)).sum::<f64>() / (jf - 1.0);
    let sum: f64 = w.iter().zip(&stats).map(|(wi, s)| (1.0 - wi / u).powi(2) / (s.2 - 1) as f64).sum();
    let bb = 2.0 * (jf - 2.0) / (jf * jf - 1.0) * sum;
    let f = a / (1.0 + bb);
    let df1 = jf - 1.0;
    let df2 = 1.0 / (3.0 / (jf * jf - 1.0) * sum);
    let pv = f_sf(f, df1, df2);
    for (k, v) in [("F", f), ("df1", df1), ("df2", df2), ("p", pv), ("n", analyzed as f64)] {
        set(&mut b, k, v);
    }
    let mut rows = Vec::new();
    for (i, (l, s)) in levels.iter().zip(&stats).enumerate() {
        set_text(&mut b, format!("group.{}.label", i + 1), l.label.clone());
        set(&mut b, format!("group.{}.tmean", i + 1), s.0);
        rows.push(vec![text(&l.label), count(s.3), num(s.0, dec(s.0)), num(s.1.sqrt(), dec(s.0))]);
    }
    b.tables.push(Table { id: "groups".into(), title: "Trimmed means".into(), columns: vec![f_var.display_name().into(), "N".into(), format!("{pct}% trimmed mean"), "Winsorized SD".into()], rows, footnotes: Vec::new() });
    // The explanatory measure of effect size, ξ (PS-87).
    let power = explanatory_power(&groups, spec.trim);
    let xi = power.max(0.0).sqrt();
    set(&mut b, "xi", xi);
    let equal = groups.iter().all(|g| g.len() == groups[0].len());
    b.tables.push(Table {
        id: "test".into(),
        title: "Robust ANOVA".into(),
        columns: vec!["F".into(), "df1".into(), "df2".into(), "p".into(), "Explanatory effect size (ξ)".into()],
        rows: vec![vec![num(f, 3), num(df1, 0), num(df2, 2), p(pv), num(xi, 3)]],
        footnotes: vec![format!(
            "ξ is Wilcox and Tian's explanatory measure (as WRS2::t1way): the square root of the variance of the trimmed means over the winsorized variance of all the values{}. Wilcox suggests reading .10, .30 and .50 as small, medium and large.",
            if equal { "" } else { ", averaged over 100 random equal-size subsamples of the groups (seeded, so the same data give the same value)" }
        )],
    });
    if spec.pairwise && j > 2 {
        pairwise(&mut b, &stats, levels.iter().map(|l| l.label.clone()).collect::<Vec<_>>().as_slice(), &pct);
    }
    let smallest = stats.iter().map(|s| s.3).min().unwrap_or(0);
    b.diagnostics.push(size_diagnostic(smallest, format!("The smallest group has {smallest} cases")));
    b.diagnostics.push(not_assessed("shape", "Shape and outliers", "Trimming makes the test robust to outliers and skew in the tails, but look at a box plot of each group before relying on it."));
    Ok(b)
}
