//! Training evaluation by Kirkpatrick's four levels (`eval.kirkpatrick`, development list item 7).
//!
//! One report with a section for each level the data cover, each optional:
//! - **Level 1, Reaction**: rating items (a reaction survey). For each item and for all of them together: N, mean, SD
//!   and the percent favorable (ratings at or above a cut, by default the top two points of the scale); the scale mean
//!   per person (cases with every item, listwise) and Cronbach's alpha with two or more items.
//! - **Level 2, Learning**: test scores before and after, either paired (two variables, the same people) or as two
//!   groups (one score and a variable saying which administration it was, as when two classes' answer sheets from
//!   OpenAssess are added together without names). Paired: the mean gain with its interval, the paired t test and
//!   Cohen's d_z. Grouped: Welch's t test and Cohen's d with the pooled SD. With the points possible, Hake's normalized
//!   gain of the means, (post − pre) / (max − pre), and for paired data the mean of each person's normalized gain.
//! - **Level 3, Behavior** and **Level 4, Results**: before-and-after pairs (as Level 2, without the normalized gain)
//!   and single measures (N, mean, SD, lowest and highest).
//!
//! - **Level 5, Return on investment** (optional, after Phillips): the Level 4 before-and-after changes valued in
//!   money, credited to the training by a typed share, by each participant's own estimate times their confidence in it,
//!   or by a comparison group (the trained group's change less the comparison group's), counted over a period and set
//!   against the programme's cost. It reports the benefits, the costs, the benefit-cost ratio, the ROI percent and the
//!   payback, with percentile bootstrap intervals over participants. Participants without the data count as no
//!   benefit, the cautious rule, and the report keeps the typed assumptions apart from what was measured.
//!
//! Each section uses the cases complete on what it reads, so the levels can have different N, and the report says so.
//! None of it shows that the training caused a change: without a comparison group the report says that plainly.

use serde::{Deserialize, Serialize};

use super::common::{self, *};
use crate::apa;
use crate::error::{Error, Result};
use crate::model::Dataset;
use crate::result::{Cell, Diagnostic, DiagnosticState, ResultBundle, Table};

pub const METHOD_ID: &str = "eval.kirkpatrick";
pub const METHOD_VERSION: u32 = 2;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pair {
    pub pre: String,
    pub post: String,
}

/// Before and after as two groups of cases: one score and the variable whose codes say which is which.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Grouped {
    pub score: String,
    pub time: String,
    /// The codes (or texts) of the time variable for before and after.
    pub pre: String,
    pub post: String,
}

/// How much of the change Level 5 credits to the training.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Credit {
    /// A typed share of the change, above 0 and at most 1.
    Share { share: f64 },
    /// Each participant's estimate of the share of the change due to the training and their confidence in that
    /// estimate, both as percentages (0 to 100); the credit is their product.
    Estimates { share: String, confidence: String },
    /// A comparison group: the variable and the code (or text) of the trained cases; every other case with a code is
    /// the comparison, and the credited change is the trained case's change less the comparison group's mean change.
    Comparison { group: String, trained: String },
}

fn twelve() -> f64 {
    12.0
}

fn dollar() -> String {
    "$".into()
}

fn resamples2000() -> usize {
    2000
}

fn seed() -> u64 {
    20_260_101
}

/// Level 5: the money the Level 4 changes are worth against what the training cost.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Roi {
    /// The money one unit more of each Level 4 before-and-after measure is worth, in their order (negative when less is
    /// better, as with errors or complaints).
    pub values: Vec<f64>,
    /// The programme's whole cost, typed.
    #[serde(default)]
    pub cost: Option<f64>,
    /// Or each participant's cost, summed over the participants.
    #[serde(default)]
    pub cost_variable: Option<String>,
    pub credit: Credit,
    /// The months each results measure covers (1 for a monthly count, 12 for a yearly one).
    #[serde(default = "twelve")]
    pub covers_months: f64,
    /// The months of benefit counted (12, one year, is the cautious custom).
    #[serde(default = "twelve")]
    pub months: f64,
    #[serde(default = "dollar")]
    pub currency: String,
    #[serde(default = "resamples2000")]
    pub resamples: usize,
    #[serde(default = "seed")]
    pub seed: u64,
}

fn level95() -> f64 {
    0.95
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Spec {
    #[serde(default)]
    pub reaction: Vec<String>,
    /// A rating at or above this is favorable; by default the scale's highest point less one (top two boxes).
    #[serde(default)]
    pub favorable: Option<f64>,
    /// The rating scale's highest point; the highest rating seen when left out.
    #[serde(default)]
    pub reaction_max: Option<f64>,
    #[serde(default)]
    pub learning: Vec<Pair>,
    #[serde(default)]
    pub learning_groups: Option<Grouped>,
    /// The test's points possible, for the normalized gain.
    #[serde(default)]
    pub learning_max: Option<f64>,
    #[serde(default)]
    pub behavior: Vec<Pair>,
    #[serde(default)]
    pub behavior_items: Vec<String>,
    #[serde(default)]
    pub results: Vec<Pair>,
    #[serde(default)]
    pub results_items: Vec<String>,
    #[serde(default)]
    pub roi: Option<Roi>,
    #[serde(default = "level95")]
    pub level: f64,
}

fn mean(x: &[f64]) -> f64 {
    x.iter().sum::<f64>() / x.len() as f64
}

fn sd(x: &[f64]) -> f64 {
    let m = mean(x);
    (x.iter().map(|v| (v - m).powi(2)).sum::<f64>() / (x.len() as f64 - 1.0)).sqrt()
}

fn values(ds: &Dataset, name: &str) -> Result<Vec<Option<f64>>> {
    Ok(numeric(ds, name)?.iter().map(Slot::value).collect())
}

fn label(ds: &Dataset, name: &str) -> Result<String> {
    Ok(ds.variable(name)?.display_name().to_string())
}

/// A paired before-and-after comparison.
struct PairResult {
    n: usize,
    pre_mean: f64,
    pre_sd: f64,
    post_mean: f64,
    post_sd: f64,
    gain: f64,
    gain_sd: f64,
    t: f64,
    df: f64,
    p: f64,
    lo: f64,
    hi: f64,
    d: f64,
}

fn paired(pre: &[f64], post: &[f64], level: f64) -> Option<PairResult> {
    let n = pre.len();
    if n < 2 {
        return None;
    }
    let diff: Vec<f64> = post.iter().zip(pre).map(|(a, b)| a - b).collect();
    let (g, s) = (mean(&diff), sd(&diff));
    let df = n as f64 - 1.0;
    let se = s / (n as f64).sqrt();
    let t = g / se;
    let crit = prismqda_stats::dist::t_quantile(1.0 - (1.0 - level) / 2.0, df);
    Some(PairResult { n, pre_mean: mean(pre), pre_sd: sd(pre), post_mean: mean(post), post_sd: sd(post), gain: g, gain_sd: s, t, df, p: prismqda_stats::dist::t_two_sided(t, df), lo: g - crit * se, hi: g + crit * se, d: g / s })
}

/// Welch's comparison of an after group with a before group.
fn welch(pre: &[f64], post: &[f64], level: f64) -> Option<PairResult> {
    let (n1, n2) = (pre.len() as f64, post.len() as f64);
    if n1 < 2.0 || n2 < 2.0 {
        return None;
    }
    let (m1, m2, s1, s2) = (mean(pre), mean(post), sd(pre), sd(post));
    let (v1, v2) = (s1 * s1 / n1, s2 * s2 / n2);
    let se = (v1 + v2).sqrt();
    let df = (v1 + v2).powi(2) / (v1 * v1 / (n1 - 1.0) + v2 * v2 / (n2 - 1.0));
    let g = m2 - m1;
    let t = g / se;
    let crit = prismqda_stats::dist::t_quantile(1.0 - (1.0 - level) / 2.0, df);
    let pooled = (((n1 - 1.0) * s1 * s1 + (n2 - 1.0) * s2 * s2) / (n1 + n2 - 2.0)).sqrt();
    Some(PairResult { n: (n1 + n2) as usize, pre_mean: m1, pre_sd: s1, post_mean: m2, post_sd: s2, gain: g, gain_sd: f64::NAN, t, df, p: prismqda_stats::dist::t_two_sided(t, df), lo: g - crit * se, hi: g + crit * se, d: g / pooled })
}

/// Fields and a table row for one comparison.
fn record(b: &mut ResultBundle, key: &str, what: &str, r: &PairResult, lv: &str) -> Vec<Cell> {
    for (k, v) in [("n", r.n as f64), ("pre.mean", r.pre_mean), ("pre.sd", r.pre_sd), ("post.mean", r.post_mean), ("post.sd", r.post_sd), ("gain", r.gain), ("t", r.t), ("df", r.df), ("p", r.p), ("ci.lower", r.lo), ("ci.upper", r.hi), ("d", r.d)] {
        set(b, format!("{key}.{k}"), v);
    }
    if r.gain_sd.is_finite() {
        set(b, format!("{key}.gain.sd"), r.gain_sd);
    }
    let _ = lv;
    vec![text(what.to_string()), count(r.n), num(r.pre_mean, 2), num(r.pre_sd, 2), num(r.post_mean, 2), num(r.post_sd, 2), num(r.gain, 2), text(format!("[{}, {}]", apa::num(r.lo, 2), apa::num(r.hi, 2))), num(r.t, 2), num(r.df, if r.df.fract() == 0.0 { 0 } else { 2 }), p(r.p), num(r.d, 2)]
}

fn change_columns(lv: &str) -> Vec<String> {
    ["Measure", "N", "Before M", "Before SD", "After M", "After SD", "Change", &format!("{lv} CI"), "t", "df", "p", "d"].iter().map(|s| s.to_string()).collect()
}

/// The complete cases of a pair.
fn pair_values(ds: &Dataset, pr: &Pair) -> Result<(Vec<f64>, Vec<f64>)> {
    let (a, z) = (values(ds, &pr.pre)?, values(ds, &pr.post)?);
    Ok(a.iter().zip(&z).filter_map(|(x, y)| Some((((*x)?), (*y)?))).unzip())
}

/// Money with the currency and thousands separators, whole units ("$12,400", "−$300").
pub fn money(currency: &str, x: f64) -> String {
    let neg = x < 0.0 && x.abs().round() > 0.0;
    let digits = format!("{:.0}", x.abs());
    let mut grouped = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    format!("{}{currency}{grouped}", if neg { "\u{2212}" } else { "" })
}

/// R's type 7 quantile of sorted values.
fn quantile(sorted: &[f64], q: f64) -> f64 {
    let pos = q * (sorted.len() - 1) as f64;
    let (lo, hi) = (pos.floor() as usize, pos.ceil() as usize);
    sorted[lo] + (sorted[hi] - sorted[lo]) * (pos - lo as f64)
}

/// The figures Level 5 reports, from each participant's benefit per measure period (None: no data, no benefit), the
/// comparison group's changes (to subtract their mean), and the costs.
struct RoiFigures {
    benefit: f64,
    cost: f64,
}

fn roi_figures(changes: &[Option<Vec<f64>>], credit: &[f64], comparison: Option<&[Vec<f64>]>, values: &[f64], factor: f64, cost_each: Option<&[f64]>, cost_total: Option<f64>) -> RoiFigures {
    let base: Vec<f64> = match comparison {
        Some(c) if !c.is_empty() => (0..values.len()).map(|j| c.iter().map(|d| d[j]).sum::<f64>() / c.len() as f64).collect(),
        _ => vec![0.0; values.len()],
    };
    let per: f64 = changes.iter().zip(credit).filter_map(|(d, cr)| d.as_ref().map(|d| cr * d.iter().zip(&base).zip(values).map(|((x, b0), v)| v * (x - b0)).sum::<f64>())).sum();
    let cost = cost_total.unwrap_or_else(|| cost_each.map_or(0.0, |c| c.iter().sum()));
    RoiFigures { benefit: per * factor, cost }
}

fn roi_section(ds: &Dataset, spec: &Spec, roi: &Roi, b: &mut ResultBundle, summary: &mut Vec<Vec<Cell>>) -> Result<()> {
    if spec.results.is_empty() {
        return Err(Error::Invalid("Return on investment values the Level 4 before-and-after changes: move at least one pair into Level 4, Results: before and after.".into()));
    }
    if roi.values.len() != spec.results.len() {
        return Err(Error::Invalid(format!("Give one money value for each Level 4 before-and-after pair: {} {} for {} {}.", roi.values.len(), if roi.values.len() == 1 { "value" } else { "values" }, spec.results.len(), if spec.results.len() == 1 { "pair" } else { "pairs" })));
    }
    if roi.values.iter().any(|v| !v.is_finite()) {
        return Err(Error::Invalid("The money values must be numbers.".into()));
    }
    if !(roi.covers_months.is_finite() && roi.covers_months > 0.0 && roi.months.is_finite() && roi.months > 0.0) {
        return Err(Error::Invalid("The months must be numbers above zero.".into()));
    }
    match (roi.cost, &roi.cost_variable) {
        (Some(_), Some(_)) => return Err(Error::Invalid("Give the cost once: typed as a total, or as a variable with each participant's cost.".into())),
        (None, None) => return Err(Error::Invalid("Give the training's cost: typed as a total, or as a variable with each participant's cost.".into())),
        (Some(c), None) if !(c.is_finite() && c > 0.0) => return Err(Error::Invalid("The cost must be a number above zero.".into())),
        _ => {}
    }
    if !(roi.resamples >= 200 && roi.resamples <= 100_000) {
        return Err(Error::Invalid("Use between 200 and 100,000 bootstrap resamples.".into()));
    }
    let total = ds.n_rows();
    let cols: Vec<(Vec<Option<f64>>, Vec<Option<f64>>)> = spec.results.iter().map(|pr| Ok((values(ds, &pr.pre)?, values(ds, &pr.post)?))).collect::<Result<_>>()?;
    let change = |r: usize| -> Option<Vec<f64>> { cols.iter().map(|(a, z)| Some(z[r]? - a[r]?)).collect() };

    // Who took part, who is the comparison, and how much of each participant's change is credited.
    let (participants, comparison): (Vec<usize>, Vec<usize>) = match &roi.credit {
        Credit::Comparison { group, trained } => {
            let (codes, levels) = categories(ds, group)?;
            let t = levels.iter().position(|l| l.key() == *trained || l.label == *trained).ok_or_else(|| Error::Invalid(format!("{} has no category {trained}.", label(ds, group).unwrap_or_else(|_| group.clone()))))?;
            let part = (0..total).filter(|&r| codes[r].value() == Some(t)).collect();
            let comp = (0..total).filter(|&r| codes[r].value().is_some_and(|c| c != t)).collect();
            (part, comp)
        }
        _ => ((0..total).collect(), Vec::new()),
    };
    if participants.is_empty() {
        return Err(Error::Invalid("No case is in the trained group.".into()));
    }
    let comp_changes: Vec<Vec<f64>> = comparison.iter().filter_map(|&r| change(r)).collect();
    if matches!(roi.credit, Credit::Comparison { .. }) && comp_changes.len() < 2 {
        return Err(Error::Invalid("The comparison group needs at least two cases with every Level 4 measure before and after.".into()));
    }
    let credit: Vec<f64> = match &roi.credit {
        Credit::Share { share } => {
            if !(share.is_finite() && *share > 0.0 && *share <= 1.0) {
                return Err(Error::Invalid("The share of the change credited to the training must be above 0% and at most 100%.".into()));
            }
            vec![*share; participants.len()]
        }
        Credit::Estimates { share, confidence } => {
            let (sv, cv) = (values(ds, share)?, values(ds, confidence)?);
            let mut out = Vec::new();
            for &r in &participants {
                for (v, name) in [(sv[r], share), (cv[r], confidence)] {
                    if v.is_some_and(|x| !(0.0..=100.0).contains(&x)) {
                        return Err(Error::Invalid(format!("{} must be a percentage from 0 to 100.", label(ds, name)?)));
                    }
                }
                out.push(match (sv[r], cv[r]) { (Some(a), Some(c)) => a / 100.0 * c / 100.0, _ => f64::NAN });
            }
            out
        }
        Credit::Comparison { .. } => vec![1.0; participants.len()],
    };
    // A participant without every change (or without an estimate) counts as no benefit.
    let changes: Vec<Option<Vec<f64>>> = participants.iter().zip(&credit).map(|(&r, cr)| if cr.is_finite() { change(r) } else { None }).collect();
    let credit: Vec<f64> = credit.iter().map(|c| if c.is_finite() { *c } else { 0.0 }).collect();
    let with_data = changes.iter().filter(|c| c.is_some()).count();
    if with_data == 0 {
        return Err(Error::Invalid("No participant has every Level 4 measure before and after, so there is no benefit to value.".into()));
    }
    let cost_each: Option<Vec<f64>> = match &roi.cost_variable {
        Some(name) => {
            let v = values(ds, name)?;
            let missing = participants.iter().filter(|&&r| v[r].is_none()).count();
            if missing > 0 {
                return Err(Error::Invalid(format!("{} has no cost for {missing} {}; fill them in, or type the whole cost instead.", label(ds, name)?, if missing == 1 { "participant" } else { "participants" })));
            }
            Some(participants.iter().map(|&r| v[r].expect("checked")).collect())
        }
        None => None,
    };
    let factor = roi.months / roi.covers_months;
    let comp_ref = if comp_changes.is_empty() { None } else { Some(comp_changes.as_slice()) };
    let f = roi_figures(&changes, &credit, comp_ref, &roi.values, factor, cost_each.as_deref(), roi.cost);
    if !(f.cost > 0.0) {
        return Err(Error::Invalid("The participants' costs add up to zero or less, so a return can't be computed.".into()));
    }
    let bcr = f.benefit / f.cost;
    let pct = (f.benefit - f.cost) / f.cost * 100.0;
    let payback = if f.benefit > 0.0 { Some(f.cost / (f.benefit / roi.months)) } else { None };

    // Percentile bootstrap over participants (and the comparison group, drawn apart).
    let mut rng = prismqda_stats::rng::SplitMix64::new(roi.seed);
    let (mut bs, mut rs, mut ps) = (Vec::new(), Vec::new(), Vec::new());
    let np = participants.len();
    for _ in 0..roi.resamples {
        let pick: Vec<usize> = (0..np).map(|_| rng.below(np)).collect();
        let ch: Vec<Option<Vec<f64>>> = pick.iter().map(|&i| changes[i].clone()).collect();
        let cr: Vec<f64> = pick.iter().map(|&i| credit[i]).collect();
        let ce: Option<Vec<f64>> = cost_each.as_ref().map(|c| pick.iter().map(|&i| c[i]).collect());
        let comp: Vec<Vec<f64>> = (0..comp_changes.len()).map(|_| comp_changes[rng.below(comp_changes.len())].clone()).collect();
        let g = roi_figures(&ch, &cr, if comp.is_empty() { None } else { Some(comp.as_slice()) }, &roi.values, factor, ce.as_deref(), roi.cost);
        if g.cost > 0.0 {
            bs.push(g.benefit);
            rs.push((g.benefit - g.cost) / g.cost * 100.0);
            ps.push(g.benefit / g.cost);
        }
    }
    for v in [&mut bs, &mut rs, &mut ps] {
        v.sort_by(|a, z| a.total_cmp(z));
    }
    let (lo_q, hi_q) = ((1.0 - spec.level) / 2.0, 1.0 - (1.0 - spec.level) / 2.0);
    let ci = |v: &[f64]| (quantile(v, lo_q), quantile(v, hi_q));
    let (b_lo, b_hi) = ci(&bs);
    let (r_lo, r_hi) = ci(&rs);
    let (p_lo, p_hi) = ci(&ps);

    let cur = roi.currency.as_str();
    for (k, v) in [("roi.benefit", f.benefit), ("roi.benefit.ci.lower", b_lo), ("roi.benefit.ci.upper", b_hi), ("roi.cost", f.cost), ("roi.net", f.benefit - f.cost), ("roi.bcr", bcr), ("roi.bcr.ci.lower", p_lo), ("roi.bcr.ci.upper", p_hi), ("roi.percent", pct), ("roi.percent.ci.lower", r_lo), ("roi.percent.ci.upper", r_hi), ("roi.months", roi.months), ("roi.participants", np as f64), ("roi.with_data", with_data as f64), ("roi.resamples", roi.resamples as f64), ("roi.level", spec.level)] {
        set(b, k, v);
    }
    if let Some(m) = payback {
        set(b, "roi.payback.months", m);
    }
    set_text(b, "roi.currency", cur);
    let lv = level_text(spec.level);
    let range = |lo: f64, hi: f64, f: &dyn Fn(f64) -> String| format!("[{}, {}]", f(lo), f(hi));
    let m = |x: f64| money(cur, x);
    let mut rows = Vec::new();
    // Each measure's share of the benefit.
    let base: Vec<f64> = (0..roi.values.len()).map(|j| if comp_changes.is_empty() { 0.0 } else { comp_changes.iter().map(|d| d[j]).sum::<f64>() / comp_changes.len() as f64 }).collect();
    let mut valued = Vec::new();
    for (j, pr) in spec.results.iter().enumerate() {
        let part: f64 = changes.iter().zip(&credit).filter_map(|(d, cr)| d.as_ref().map(|d| cr * roi.values[j] * (d[j] - base[j]))).sum::<f64>() * factor;
        let what = format!("{} to {}", label(ds, &pr.pre)?, label(ds, &pr.post)?);
        set(b, format!("roi.measure.{}.benefit", j + 1), part);
        valued.push(format!("{} for each unit more of {}", m(roi.values[j]), label(ds, &pr.post)?));
        rows.push(vec![text(format!("Benefit from {what}")), text(m(part)), text(String::new())]);
    }
    rows.push(vec![text("Benefits counted"), text(m(f.benefit)), text(range(b_lo, b_hi, &m))]);
    rows.push(vec![text(if cost_each.is_some() { "Costs (participants' costs added)" } else { "Costs (typed total)" }), text(m(f.cost)), text(String::new())]);
    rows.push(vec![text("Net benefit"), text(m(f.benefit - f.cost)), text(String::new())]);
    rows.push(vec![text("Benefit-cost ratio"), num(bcr, 2), text(range(p_lo, p_hi, &|x| apa::num(x, 2)))]);
    rows.push(vec![text("ROI (%)"), text(money("", pct)), text(range(r_lo, r_hi, &|x| money("", x)))]);
    rows.push(vec![text("Payback (months)"), match payback { Some(p) => num(p, 1), None => text("none: no benefit") }, text(String::new())]);
    let credit_text = match &roi.credit {
        Credit::Share { share } => format!("a typed {}% of each change is credited to the training", apa::plain((share * 100.0 * 1e6).round() / 1e6)),
        Credit::Estimates { share, confidence } => format!("each participant's estimate of the share due to the training ({}) times their confidence in it ({}) is credited", label(ds, share)?, label(ds, confidence)?),
        Credit::Comparison { group, trained } => format!("the comparison group's mean change ({} other than {trained}, {} cases) is taken off each trained participant's change", label(ds, group)?, comp_changes.len()),
    };
    set_text(b, "roi.credit", match &roi.credit { Credit::Share { .. } => "share", Credit::Estimates { .. } => "estimates", Credit::Comparison { .. } => "comparison" });
    set_text(b, "roi.credit.text", credit_text.clone());
    set_text(b, "roi.valued", apa::series(&valued));
    let mut foot = vec![
        format!("Typed assumptions: {}; {}; each results measure covers {} {}, and {} {} of benefit are counted.", apa::series(&valued), credit_text, apa::plain(roi.covers_months), if roi.covers_months == 1.0 { "month" } else { "months" }, apa::plain(roi.months), if roi.months == 1.0 { "month" } else { "months" }),
        format!("Measured: the before-and-after changes of {} of the {} participants{}.", with_data, np, if with_data < np { format!("; the other {} {} as no benefit, the cautious rule", np - with_data, if np - with_data == 1 { "counts" } else { "count" }) } else { String::new() }),
        format!("ROI = (benefits − costs) / costs × 100; benefit-cost ratio = benefits / costs; payback = costs / benefits per month. {lv} intervals: percentile bootstrap over participants, {} resamples (seed {}){}.", roi.resamples, roi.seed, if roi.cost.is_some() { ", with the typed cost held fixed" } else { "" }),
    ];
    if bcr < 1.0 {
        foot.push("The benefits counted are less than the costs.".into());
    }
    b.tables.push(Table { id: "roi".into(), title: "Level 5: Return on investment".into(), columns: vec!["Measure".into(), "Value".into(), format!("{lv} CI")], rows, footnotes: std::mem::take(&mut foot) });
    summary.push(vec![text("5. ROI"), text(format!("ROI {}% (benefit-cost ratio {}), {} benefits against {} costs", money("", pct), apa::num(bcr, 2), m(f.benefit), m(f.cost))), count(np)]);
    b.diagnostics.push(Diagnostic { id: "roi".into(), title: "Return on investment".into(), state: DiagnosticState::NotAssessed, message: format!("The ROI rests on assumptions typed in, not measured: the money value of each unit of the results, how much of the change is credited to the training ({}), and the months of benefit counted. Change any of them and the ROI changes; the interval covers only the sampling of participants, not these choices.", match &roi.credit { Credit::Share { .. } => "a typed share", Credit::Estimates { .. } => "participants' own estimates", Credit::Comparison { .. } => "a comparison group" }) });
    Ok(())
}

pub fn run(ds: &Dataset, spec: &Spec) -> Result<ResultBundle> {
    check_level(spec.level)?;
    let any = !spec.reaction.is_empty() || !spec.learning.is_empty() || spec.learning_groups.is_some() || !spec.behavior.is_empty() || !spec.behavior_items.is_empty() || !spec.results.is_empty() || !spec.results_items.is_empty();
    if !any {
        return Err(Error::Invalid("Choose the variables for at least one level.".into()));
    }
    if let Some(m) = spec.learning_max {
        if !(m.is_finite() && m > 0.0) {
            return Err(Error::Invalid("The test's points possible must be a number above zero.".into()));
        }
    }
    let lv = level_text(spec.level);
    let total = ds.n_rows();
    let mut levels_used = Vec::new();
    let mut note = String::from("Each level uses the cases complete on its own measures, so the levels can have different numbers of cases. ");
    let mut b = common::bundle(METHOD_ID, METHOD_VERSION, "Training evaluation by Kirkpatrick level".into(), serde_json::to_value(spec).expect("a spec always serializes"), crate::result::CaseAccounting { by_variable: false, total, analyzed: total, excluded: Vec::new() }, String::new());
    let mut summary: Vec<Vec<Cell>> = Vec::new();
    let mut smallest = usize::MAX;

    // Level 1: Reaction.
    if !spec.reaction.is_empty() {
        levels_used.push(1);
        let cols: Vec<Vec<Option<f64>>> = spec.reaction.iter().map(|n| values(ds, n)).collect::<Result<_>>()?;
        let seen_max = cols.iter().flatten().flatten().cloned().fold(f64::NEG_INFINITY, f64::max);
        let top = spec.reaction_max.unwrap_or(seen_max);
        let cut = spec.favorable.unwrap_or(top - 1.0);
        set(&mut b, "reaction.favorable_at", cut);
        let mut rows = Vec::new();
        let (mut fav_all, mut n_all) = (0usize, 0usize);
        for (i, (name, col)) in spec.reaction.iter().zip(&cols).enumerate() {
            let v: Vec<f64> = col.iter().flatten().copied().collect();
            if v.is_empty() {
                return Err(Error::Invalid(format!("{} has no ratings.", label(ds, name)?)));
            }
            let fav = v.iter().filter(|x| **x >= cut).count();
            fav_all += fav;
            n_all += v.len();
            let k = format!("reaction.{}", i + 1);
            set(&mut b, format!("{k}.n"), v.len() as f64);
            set(&mut b, format!("{k}.mean"), mean(&v));
            set(&mut b, format!("{k}.sd"), if v.len() > 1 { sd(&v) } else { f64::NAN });
            set(&mut b, format!("{k}.favorable"), fav as f64 / v.len() as f64);
            set_text(&mut b, format!("{k}.label"), label(ds, name)?);
            rows.push(vec![text(label(ds, name)?), count(v.len()), num(mean(&v), 2), num(if v.len() > 1 { sd(&v) } else { f64::NAN }, 2), num(100.0 * fav as f64 / v.len() as f64, 1)]);
        }
        // Each person's mean of the items, when they rated all of them.
        let complete: Vec<usize> = (0..total).filter(|&r| cols.iter().all(|c| c[r].is_some())).collect();
        let person: Vec<f64> = complete.iter().map(|&r| mean(&cols.iter().map(|c| c[r].expect("complete")).collect::<Vec<_>>())).collect();
        set(&mut b, "reaction.favorable", fav_all as f64 / n_all as f64);
        let mut foot = vec![format!("Favorable: a rating of {} or more{}. The scale mean is each person's mean rating, for the {} who rated every item.", apa::plain(cut), if spec.favorable.is_none() { " (the top two points of the scale)" } else { "" }, complete.len())];
        if !person.is_empty() {
            set(&mut b, "reaction.scale.n", person.len() as f64);
            set(&mut b, "reaction.scale.mean", mean(&person));
            if person.len() > 1 {
                set(&mut b, "reaction.scale.sd", sd(&person));
            }
            smallest = smallest.min(person.len());
            let mut row = vec![text("Scale mean (all items)".to_string()), count(person.len()), num(mean(&person), 2), num(if person.len() > 1 { sd(&person) } else { f64::NAN }, 2), num(100.0 * fav_all as f64 / n_all as f64, 1)];
            if spec.reaction.len() >= 2 && complete.len() >= 3 {
                let items: Vec<Vec<f64>> = cols.iter().map(|c| complete.iter().map(|&r| c[r].expect("complete")).collect()).collect();
                let a = super::reliability::alpha(&items);
                if a.is_finite() {
                    set(&mut b, "reaction.alpha", a);
                    foot.push(format!("Cronbach's alpha of the {} items: {}.", spec.reaction.len(), apa::no_leading_zero(a, 2)));
                }
            }
            row.truncate(5);
            rows.push(row);
            summary.push(vec![text("1. Reaction"), text(format!("Mean rating {} of {} ({}% favorable)", apa::num(mean(&person), 2), apa::plain(top), apa::num(100.0 * fav_all as f64 / n_all as f64, 0))), count(person.len())]);
        }
        b.tables.push(Table { id: "reaction".into(), title: "Level 1: Reaction".into(), columns: vec!["Item".into(), "N".into(), "M".into(), "SD".into(), "% favorable".into()], rows, footnotes: foot });
    }

    // Level 2: Learning.
    if !spec.learning.is_empty() || spec.learning_groups.is_some() {
        levels_used.push(2);
        let mut rows = Vec::new();
        let mut gains = Vec::new();
        let mut foot = Vec::new();
        for (i, pr) in spec.learning.iter().enumerate() {
            let (a, z) = pair_values(ds, pr)?;
            let what = format!("{} to {}", label(ds, &pr.pre)?, label(ds, &pr.post)?);
            let key = format!("learning.{}", i + 1);
            let Some(r) = paired(&a, &z, spec.level) else {
                return Err(Error::Invalid(format!("{what}: fewer than two cases have both scores.")));
            };
            smallest = smallest.min(r.n);
            rows.push(record(&mut b, &key, &what, &r, &lv));
            if let Some(max) = spec.learning_max {
                let hake = (r.post_mean - r.pre_mean) / (max - r.pre_mean);
                set(&mut b, format!("{key}.hake"), hake);
                let ind: Vec<f64> = a.iter().zip(&z).filter(|(x, _)| **x < max).map(|(x, y)| (y - x) / (max - x)).collect();
                if !ind.is_empty() {
                    set(&mut b, format!("{key}.g_mean"), mean(&ind));
                }
                let at_max = a.len() - ind.len();
                foot.push(format!("{what}: normalized gain of the means g = {}; the mean of each person's normalized gain is {}{}.", apa::num(hake, 2), apa::num(mean(&ind), 2), if at_max > 0 { format!(" ({at_max} who scored {} before are left out of it)", apa::plain(max)) } else { String::new() }));
                gains.push(hake);
            }
            summary.push(vec![text("2. Learning"), text(format!("{}: mean gain {} points, dz = {}{}", what, apa::num(r.gain, 2), apa::num(r.d, 2), spec.learning_max.map_or(String::new(), |m| format!(", normalized gain {}", apa::num((r.post_mean - r.pre_mean) / (m - r.pre_mean), 2))))), count(r.n)]);
        }
        if let Some(g) = &spec.learning_groups {
            let (codes, levels) = categories(ds, &g.time)?;
            let find = |code: &str| levels.iter().position(|l| l.key() == code || l.label == code).ok_or_else(|| Error::Invalid(format!("{} has no category {code}.", g.time)));
            let (ipre, ipost) = (find(&g.pre)?, find(&g.post)?);
            let score = values(ds, &g.score)?;
            let pick = |want: usize| -> Vec<f64> { (0..total).filter(|&r| codes[r].value() == Some(want)).filter_map(|r| score[r]).collect() };
            let (a, z) = (pick(ipre), pick(ipost));
            let what = format!("{} ({} against {})", label(ds, &g.score)?, levels[ipost].label, levels[ipre].label);
            let Some(r) = welch(&a, &z, spec.level) else {
                return Err(Error::Invalid(format!("{what}: each group needs at least two scores.")));
            };
            smallest = smallest.min(a.len().min(z.len()));
            set(&mut b, "learning.groups.n.pre", a.len() as f64);
            set(&mut b, "learning.groups.n.post", z.len() as f64);
            rows.push(record(&mut b, "learning.groups", &what, &r, &lv));
            foot.push(format!("{what}: two groups of cases ({} before, {} after) compared by Welch's t test; d uses the pooled SD. The people need not be the same.", a.len(), z.len()));
            if let Some(max) = spec.learning_max {
                let hake = (r.post_mean - r.pre_mean) / (max - r.pre_mean);
                set(&mut b, "learning.groups.hake", hake);
                foot.push(format!("{what}: normalized gain of the means g = {}.", apa::num(hake, 2)));
            }
            summary.push(vec![text("2. Learning"), text(format!("{}: mean difference {} points, d = {}", what, apa::num(r.gain, 2), apa::num(r.d, 2))), count(r.n)]);
        }
        if spec.learning_max.is_some() {
            foot.push("The normalized gain (Hake) is the share of the possible improvement that was made: (after − before) / (points possible − before).".into());
        }
        foot.push("Paired rows: the paired t test of after − before, with Cohen's dz (the mean change over the SD of the changes).".into());
        let _ = gains;
        b.tables.push(Table { id: "learning".into(), title: "Level 2: Learning".into(), columns: change_columns(&lv), rows, footnotes: foot });
    }

    // Levels 3 and 4.
    for (lvl, name, pairs, items) in [(3usize, "Behavior", &spec.behavior, &spec.behavior_items), (4, "Results", &spec.results, &spec.results_items)] {
        if pairs.is_empty() && items.is_empty() {
            continue;
        }
        levels_used.push(lvl);
        let prefix = name.to_lowercase();
        if !pairs.is_empty() {
            let mut rows = Vec::new();
            for (i, pr) in pairs.iter().enumerate() {
                let (a, z) = pair_values(ds, pr)?;
                let what = format!("{} to {}", label(ds, &pr.pre)?, label(ds, &pr.post)?);
                let Some(r) = paired(&a, &z, spec.level) else {
                    return Err(Error::Invalid(format!("{what}: fewer than two cases have both values.")));
                };
                smallest = smallest.min(r.n);
                rows.push(record(&mut b, &format!("{prefix}.{}", i + 1), &what, &r, &lv));
                summary.push(vec![text(format!("{lvl}. {name}")), text(format!("{what}: mean change {}, dz = {}", apa::num(r.gain, 2), apa::num(r.d, 2))), count(r.n)]);
            }
            b.tables.push(Table { id: format!("{prefix}_change"), title: format!("Level {lvl}: {name}, before and after"), columns: change_columns(&lv), rows, footnotes: vec!["The paired t test of after − before, with Cohen's dz.".into()] });
        }
        if !items.is_empty() {
            let mut rows = Vec::new();
            for (i, n) in items.iter().enumerate() {
                let v: Vec<f64> = values(ds, n)?.into_iter().flatten().collect();
                if v.is_empty() {
                    return Err(Error::Invalid(format!("{} has no values.", label(ds, n)?)));
                }
                let k = format!("{prefix}.item.{}", i + 1);
                let (lo, hi) = v.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, z), x| (a.min(*x), z.max(*x)));
                set(&mut b, format!("{k}.n"), v.len() as f64);
                set(&mut b, format!("{k}.mean"), mean(&v));
                set_text(&mut b, format!("{k}.label"), label(ds, n)?.to_string());
                if v.len() > 1 {
                    set(&mut b, format!("{k}.sd"), sd(&v));
                }
                smallest = smallest.min(v.len());
                rows.push(vec![text(label(ds, n)?), count(v.len()), num(mean(&v), 2), num(if v.len() > 1 { sd(&v) } else { f64::NAN }, 2), num(lo, 2), num(hi, 2)]);
                summary.push(vec![text(format!("{lvl}. {name}")), text(format!("{}: M = {}", label(ds, n)?, apa::num(mean(&v), 2))), count(v.len())]);
            }
            b.tables.push(Table { id: format!("{prefix}_measures"), title: format!("Level {lvl}: {name}"), columns: vec!["Measure".into(), "N".into(), "M".into(), "SD".into(), "Lowest".into(), "Highest".into()], rows, footnotes: Vec::new() });
        }
    }

    if let Some(roi) = &spec.roi {
        levels_used.push(5);
        roi_section(ds, spec, roi, &mut b, &mut summary)?;
    }

    b.tables.insert(0, Table { id: "summary".into(), title: "Summary by level".into(), columns: vec!["Level".into(), "Finding".into(), "N".into()], rows: summary, footnotes: vec!["Levels with no measures chosen are left out.".into()] });
    set_text(&mut b, "levels", levels_used.iter().map(|l| l.to_string()).collect::<Vec<_>>().join(","));
    note += &format!("Paired before-and-after comparisons use the paired t test with a {lv} interval for the mean change and Cohen's dz; two groups of cases use Welch's t test and Cohen's d with the pooled SD.{} Computed by PrismStatistics.", if spec.roi.is_some() { " Level 5 values the Level 4 before-and-after changes in money and sets them against the cost (after Phillips), with percentile bootstrap intervals over participants." } else { "" });
    b.method_note = note;
    b.diagnostics.push(Diagnostic { id: "design".into(), title: "Cause".into(), state: DiagnosticState::NotAssessed, message: "Before-and-after differences show change, not that the training caused it: other events, practice with the test and regression toward the mean can move scores too. A comparison group that did not take the training is what would separate them.".into() });
    if smallest != usize::MAX {
        b.diagnostics.push(size_diagnostic(smallest, format!("the smallest section has {smallest} cases")));
    }
    let missing: Vec<usize> = (1..=4).filter(|l| !levels_used.contains(l)).collect();
    if !missing.is_empty() {
        b.diagnostics.push(Diagnostic { id: "levels".into(), title: "Levels covered".into(), state: DiagnosticState::NotAssessed, message: format!("No measures were chosen for level {}.", apa::series(&missing.iter().map(|l| l.to_string()).collect::<Vec<_>>())) });
    }
    Ok(b)
}
