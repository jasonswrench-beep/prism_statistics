//! Propensity scores (`causal.propensity`): the probability of treatment given the covariates, estimated by logistic
//! regression, used to compare treated and untreated cases that are alike on those covariates.
//!
//! * **Weighting**: inverse probability weights, for the effect in everyone (ATE: 1/e for the treated, 1/(1 − e) for the
//!   rest) or in the treated (ATT: 1 for the treated, e/(1 − e) for the rest).
//! * **Matching** (ATT): each treated case, from the highest score down, takes the nearest untreated case not yet taken
//!   (on the score, ties to the first in the data), optionally within a caliper in SDs of the score: 1:1 nearest-neighbor
//!   matching without replacement, as MatchIt's defaults do it.
//! * **Balance**: each covariate's standardized mean difference before and after, with the same denominator for both
//!   (the treated group's SD for ATT, the pooled SD for ATE, from the unadjusted data), as cobalt reports it; and the
//!   effective sample sizes under weighting.
//! * **The effect**, when an outcome is given: the difference in (weighted) means, from a (weighted) regression of the
//!   outcome on the treatment, with the robust (HC0) standard error for weighting and the standard error clustered by
//!   matched pair (HC1, as sandwich::vcovCL) for matching. Neither accounts for the score having been estimated, which
//!   usually makes the weighted ATE's interval conservative.

use prismqda_stats::dist::{norm_quantile, norm_two_sided};
use serde::{Deserialize, Serialize};

use super::common::{self, *};
use super::glm::{self, Link};
use super::regression::{self, Factor};
use crate::apa;
use crate::chart::{self, Chart};
use crate::error::{Error, Result};
use crate::model::Dataset;
use crate::result::{Diagnostic, DiagnosticState, ResultBundle, Table};

pub const METHOD_ID: &str = "causal.propensity";
/// 2: the overlap check names the case with the largest weight and its share; under weighting the balance check no
/// longer suggests a caliper.
pub const METHOD_VERSION: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    #[default]
    Weighting,
    Matching,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Estimand {
    #[default]
    Ate,
    Att,
}

fn d_level() -> f64 {
    0.95
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spec {
    /// The two-category treatment variable.
    pub treatment: String,
    /// The treated category (code or text); the second when left out.
    #[serde(default)]
    pub treated: Option<String>,
    #[serde(default)]
    pub covariates: Vec<String>,
    #[serde(default)]
    pub factors: Vec<Factor>,
    #[serde(default)]
    pub outcome: Option<String>,
    #[serde(default)]
    pub method: Method,
    /// Weighting only; matching estimates the ATT.
    #[serde(default)]
    pub estimand: Estimand,
    /// Matching: the largest score difference allowed, in SDs of the score.
    #[serde(default)]
    pub caliper: Option<f64>,
    #[serde(default = "d_level")]
    pub level: f64,
}

fn wmean(x: &[f64], w: &[f64]) -> f64 {
    x.iter().zip(w).map(|(a, b)| a * b).sum::<f64>() / w.iter().sum::<f64>()
}

fn var(x: &[f64]) -> f64 {
    let m = x.iter().sum::<f64>() / x.len() as f64;
    x.iter().map(|v| (v - m).powi(2)).sum::<f64>() / (x.len() as f64 - 1.0)
}

/// Greedy 1:1 nearest-neighbor matching without replacement: (treated index, control index) pairs.
pub fn match_pairs(ps: &[f64], treated: &[bool], caliper: Option<f64>) -> Vec<(usize, usize)> {
    let mut order: Vec<usize> = (0..ps.len()).filter(|&i| treated[i]).collect();
    // From the highest score down; equal scores keep data order.
    order.sort_by(|&a, &b| ps[b].total_cmp(&ps[a]).then(a.cmp(&b)));
    let mut free: Vec<usize> = (0..ps.len()).filter(|&i| !treated[i]).collect();
    let mut pairs = Vec::new();
    for t in order {
        let best = free.iter().enumerate().min_by(|(_, &a), (_, &b)| (ps[a] - ps[t]).abs().total_cmp(&(ps[b] - ps[t]).abs()).then(a.cmp(&b)));
        let Some((k, &c)) = best else { break };
        if caliper.is_some_and(|cal| (ps[c] - ps[t]).abs() > cal) {
            continue;
        }
        pairs.push((t, c));
        free.remove(k);
    }
    pairs
}

pub fn run(ds: &Dataset, spec: &Spec) -> Result<ResultBundle> {
    check_level(spec.level)?;
    if spec.covariates.is_empty() && spec.factors.is_empty() {
        return Err(Error::Invalid("Choose the covariates the treatment groups should be balanced on.".into()));
    }
    if spec.caliper.is_some_and(|c| !(c > 0.0)) {
        return Err(Error::Invalid("A caliper must be above 0 (in standard deviations of the score).".into()));
    }
    let (ts, tlev) = categories(ds, &spec.treatment)?;
    let reg = regression::Spec { dependent: spec.treatment.clone(), covariates: spec.covariates.clone(), factors: spec.factors.clone(), level: spec.level, blocks: Vec::new(), interactions: Vec::new(), center: false, plots: false, robust: None, bayes: false, prior_scale: None, leave_out: Vec::new() };
    let tcells: Vec<Slot<f64>> = ts.iter().map(|s| match s { Slot::Valid(i) => Slot::Valid(*i as f64), Slot::Empty => Slot::Empty, Slot::UserMissing => Slot::UserMissing }).collect();
    let pr = regression::prepare_with(ds, &reg, tcells)?;
    let mut tally = pr.tally;
    let ys = spec.outcome.as_ref().map(|o| numeric(ds, o)).transpose()?;
    let keep: Vec<usize> = (0..pr.used.len()).filter(|&k| ys.as_ref().is_none_or(|y| !tally.check(&y[pr.used[k]], spec.outcome.as_deref().unwrap_or_default()))).collect();
    let t_label = ds.variable(&spec.treatment)?.display_name().to_string();
    let present: Vec<usize> = (0..tlev.len()).filter(|&l| keep.iter().any(|&k| pr.y[k] as usize == l)).collect();
    let n = keep.len();
    let estimand = if spec.method == Method::Matching { Estimand::Att } else { spec.estimand };
    let lv = level_text(spec.level);
    let what = match estimand { Estimand::Ate => "the average treatment effect (ATE)", Estimand::Att => "the average treatment effect in the treated (ATT)" };
    let how = match spec.method {
        Method::Weighting => "inverse probability weighting".to_string(),
        Method::Matching => format!("1:1 nearest-neighbor matching without replacement on the score{}", spec.caliper.map_or(String::new(), |c| format!(", within a caliper of {} SD", apa::num(c, 2)))),
    };
    let note = format!("Propensity scores from a logistic regression of {t_label} on the covariates; {how}, for {what}. Balance is the standardized mean difference before and after, each over the same unadjusted SD. {}Cases were used when the treatment, every covariate{} had valid values. Computed by PrismStatistics.", if spec.outcome.is_some() { format!("The effect is the difference in {}means, with {} and a {lv} normal interval; neither accounts for the score being estimated. ", if spec.method == Method::Weighting { "weighted " } else { "" }, if spec.method == Method::Weighting { "a robust (HC0) standard error" } else { "a standard error clustered by matched pair" }) } else { String::new() }, if spec.outcome.is_some() { " and the outcome" } else { "" });
    let mut b = common::bundle(METHOD_ID, METHOD_VERSION, format!("Propensity Scores: {t_label}"), serde_json::to_value(spec).expect("a spec always serializes"), tally.accounting(pr.total, n), note);
    set(&mut b, "n", n as f64);
    set(&mut b, "level", spec.level);
    if present.len() != 2 {
        fail(&mut b, format!("The treatment must have exactly two categories among the cases used; {t_label} has {}.", present.len()));
        return Ok(b);
    }
    let tr = match &spec.treated {
        None => present[1],
        Some(key) => present.iter().copied().find(|&l| tlev[l].key() == *key || tlev[l].code.is_some_and(|c| key.parse::<f64>().ok() == Some(c))).ok_or_else(|| Error::Invalid(format!("The treated category {key} of {t_label} has no cases.")))?,
    };
    let ctl = if present[0] == tr { present[1] } else { present[0] };
    set_text(&mut b, "treated.label", tlev[tr].label.clone());
    set_text(&mut b, "control.label", tlev[ctl].label.clone());
    let z: Vec<f64> = keep.iter().map(|&k| if pr.y[k] as usize == tr { 1.0 } else { 0.0 }).collect();
    let treated: Vec<bool> = z.iter().map(|v| *v == 1.0).collect();
    let cols: Vec<Vec<f64>> = pr.columns.iter().map(|c| keep.iter().map(|&k| c[k]).collect()).collect();
    let Some(f) = glm::fit(&z, &cols, &vec![0.0; n], glm::Family::Binomial, Link::Logit) else {
        fail(&mut b, "The propensity score model could not be fitted: the covariates may separate the treatment groups completely (no overlap), or be collinear.");
        return Ok(b);
    };
    let ps = f.mu.clone();
    let (nt, nc) = (treated.iter().filter(|t| **t).count(), treated.iter().filter(|t| !**t).count());
    // Weights: from the score, or 1 for each matched case and 0 for the rest.
    let mut pairs = Vec::new();
    let w: Vec<f64> = match spec.method {
        Method::Weighting => (0..n)
            .map(|i| match (estimand, treated[i]) {
                (Estimand::Ate, true) => 1.0 / ps[i],
                (Estimand::Ate, false) => 1.0 / (1.0 - ps[i]),
                (Estimand::Att, true) => 1.0,
                (Estimand::Att, false) => ps[i] / (1.0 - ps[i]),
            })
            .collect(),
        Method::Matching => {
            let sd = var(&ps).sqrt();
            pairs = match_pairs(&ps, &treated, spec.caliper.map(|c| c * sd));
            let mut w = vec![0.0; n];
            for &(t, c) in &pairs {
                w[t] = 1.0;
                w[c] = 1.0;
            }
            w
        }
    };
    // Overlap.
    let range = |sel: bool| {
        let v: Vec<f64> = (0..n).filter(|&i| treated[i] == sel).map(|i| ps[i]).collect();
        (v.iter().cloned().fold(f64::INFINITY, f64::min), v.iter().cloned().fold(f64::NEG_INFINITY, f64::max))
    };
    let (rt, rc) = (range(true), range(false));
    set(&mut b, "ps.treated.min", rt.0);
    set(&mut b, "ps.treated.max", rt.1);
    set(&mut b, "ps.control.min", rc.0);
    set(&mut b, "ps.control.max", rc.1);
    // Balance.
    let mut rows = Vec::new();
    let mut worst: f64 = 0.0;
    for (j, name) in pr.names.iter().enumerate() {
        let x = &cols[j];
        let pick = |sel: bool| -> (Vec<f64>, Vec<f64>) { (0..n).filter(|&i| treated[i] == sel).map(|i| (x[i], w[i])).unzip() };
        let ((xt, wt), (xc, wc)) = (pick(true), pick(false));
        let den = match estimand { Estimand::Att => var(&xt).sqrt(), Estimand::Ate => ((var(&xt) + var(&xc)) / 2.0).sqrt() };
        let (mt, mc) = (xt.iter().sum::<f64>() / xt.len() as f64, xc.iter().sum::<f64>() / xc.len() as f64);
        let before = (mt - mc) / den;
        let (amt, amc) = (wmean(&xt, &wt), wmean(&xc, &wc));
        let after = (amt - amc) / den;
        worst = worst.max(after.abs());
        set(&mut b, format!("smd.{}.before", j + 1), before);
        set(&mut b, format!("smd.{}.after", j + 1), after);
        set_text(&mut b, format!("smd.{}.label", j + 1), name.clone());
        rows.push(vec![text(name), num(mt, 3), num(mc, 3), num(before, 3), num(amt, 3), num(amc, 3), num(after, 3)]);
    }
    set(&mut b, "smd.max.after", worst);
    let tl = tlev[tr].label.clone();
    let cl = tlev[ctl].label.clone();
    b.tables.push(Table {
        id: "balance".into(),
        title: "Covariate balance".into(),
        columns: vec!["Covariate".into(), format!("{tl}: mean before"), format!("{cl}: mean before"), "SMD before".into(), format!("{tl}: mean after"), format!("{cl}: mean after"), "SMD after".into()],
        rows,
        footnotes: vec![format!("SMD: the standardized mean difference, over the {} SD of the unadjusted data, the same before and after. Below 0.1 in absolute value is the usual mark of good balance; a categorical covariate appears as its dummies.", if estimand == Estimand::Att { "treated group's" } else { "pooled" })],
    });
    let mut srows = vec![vec![text("Treated cases"), count(nt)], vec![text("Untreated cases"), count(nc)]];
    match spec.method {
        Method::Weighting => {
            let ess = |sel: bool| {
                let v: Vec<f64> = (0..n).filter(|&i| treated[i] == sel).map(|i| w[i]).collect();
                v.iter().sum::<f64>().powi(2) / v.iter().map(|x| x * x).sum::<f64>()
            };
            let (et, ec) = (ess(true), ess(false));
            set(&mut b, "ess.treated", et);
            set(&mut b, "ess.control", ec);
            srows.push(vec![text("Effective sample size, treated"), num(et, 1)]);
            srows.push(vec![text("Effective sample size, untreated"), num(ec, 1)]);
            let wmax = w.iter().cloned().fold(0.0, f64::max);
            srows.push(vec![text("Largest weight"), num(wmax, 2)]);
            set(&mut b, "weight.max", wmax);
        }
        Method::Matching => {
            set(&mut b, "pairs", pairs.len() as f64);
            srows.push(vec![text("Matched pairs"), count(pairs.len())]);
            srows.push(vec![text("Treated cases left unmatched"), count(nt - pairs.len())]);
        }
    }
    srows.push(vec![text(format!("Score range, {tl}")), text(format!("{} to {}", apa::num(rt.0, 3), apa::num(rt.1, 3)))]);
    srows.push(vec![text(format!("Score range, {cl}")), text(format!("{} to {}", apa::num(rc.0, 3), apa::num(rc.1, 3)))]);
    b.tables.push(Table { id: "sample".into(), title: "Samples and overlap".into(), columns: vec!["".into(), "Value".into()], rows: srows, footnotes: Vec::new() });
    if worst > 0.1 {
        b.diagnostics.push(Diagnostic { id: "balance".into(), title: "Balance".into(), state: DiagnosticState::ReviewNeeded, message: format!("After {}, a covariate's standardized mean difference is still {} (above 0.1). Add interactions or squares of covariates to the score model{}.", if spec.method == Method::Weighting { "weighting" } else { "matching" }, apa::num(worst, 2), if spec.method == Method::Matching { ", or use a (narrower) caliper" } else { "" }) });
    } else {
        b.diagnostics.push(Diagnostic { id: "balance".into(), title: "Balance".into(), state: DiagnosticState::NoConcernDetected, message: format!("Every standardized mean difference is within 0.1 after {}.", if spec.method == Method::Weighting { "weighting" } else { "matching" }) });
    }
    if spec.method == Method::Weighting && n > 0 {
        // Judged by the weights themselves: which case has the largest, and how much of its group's weight that is. A
        // score near 0 or 1 matters only where it makes a large weight (a treated case near 0, a control near 1).
        let imax = (0..n).fold(0, |a, i| if w[i] > w[a] { i } else { a });
        let group_total: f64 = (0..n).filter(|&i| treated[i] == treated[imax]).map(|i| w[i]).sum();
        let share = w[imax] / group_total;
        set(&mut b, "weight.max", w[imax]);
        set(&mut b, "weight.max.share", share);
        let who = if treated[imax] { tl.clone() } else { cl.clone() };
        if w[imax] > 10.0 || share > 0.1 {
            b.diagnostics.push(Diagnostic { id: "overlap".into(), title: "Overlap".into(), state: DiagnosticState::ReviewNeeded, message: format!("The largest weight is {} (a {who} case with a score of {}), {}% of its group's total weight, so the estimate leans on a few cases. Look at the score ranges, simplify the score model, or match instead.", apa::num(w[imax], 2), apa::no_leading_zero(ps[imax], 3), apa::num(100.0 * share, 1)) });
        } else {
            b.diagnostics.push(Diagnostic { id: "overlap".into(), title: "Overlap".into(), state: DiagnosticState::NoConcernDetected, message: format!("The largest weight is {} ({}% of its group's total weight).", apa::num(w[imax], 2), apa::num(100.0 * share, 1)) });
        }
    }
    // The scores of each group, as a dot plot.
    let groups = vec![(tl.clone(), (0..n).filter(|&i| treated[i]).map(|i| ps[i]).collect::<Vec<_>>()), (cl.clone(), (0..n).filter(|&i| !treated[i]).map(|i| ps[i]).collect::<Vec<_>>())];
    let alt = format!("Propensity scores of the {tl} cases ({} to {}) and the {cl} cases ({} to {}).", apa::num(rt.0, 2), apa::num(rt.1, 2), apa::num(rc.0, 2), apa::num(rc.1, 2));
    b.charts.push(Chart { id: "strip".into(), title: "Propensity scores by group".into(), alt: alt.clone(), svg: chart::strip(&groups, &t_label, "Propensity score", &alt, None) });
    // The effect.
    if let Some(y) = &ys {
        let yv: Vec<f64> = keep.iter().map(|&k| y[pr.used[k]].value().expect("checked")).collect();
        let idx: Vec<usize> = (0..n).filter(|&i| w[i] > 0.0).collect();
        // Weighted regression of y on [1, z].
        let (sw, swz, swzz) = (idx.iter().map(|&i| w[i]).sum::<f64>(), idx.iter().map(|&i| w[i] * z[i]).sum::<f64>(), idx.iter().map(|&i| w[i] * z[i] * z[i]).sum::<f64>());
        let (swy, swzy) = (idx.iter().map(|&i| w[i] * yv[i]).sum::<f64>(), idx.iter().map(|&i| w[i] * z[i] * yv[i]).sum::<f64>());
        let det = sw * swzz - swz * swz;
        let bread = [[swzz / det, -swz / det], [-swz / det, sw / det]];
        let b0 = (swzz * swy - swz * swzy) / det;
        let b1 = (sw * swzy - swz * swy) / det;
        let e: Vec<f64> = (0..n).map(|i| yv[i] - b0 - b1 * z[i]).collect();
        let meat = |groups: &[Vec<usize>]| -> [[f64; 2]; 2] {
            let mut m = [[0.0; 2]; 2];
            for g in groups {
                let u = [g.iter().map(|&i| w[i] * e[i]).sum::<f64>(), g.iter().map(|&i| w[i] * e[i] * z[i]).sum::<f64>()];
                for a in 0..2 {
                    for c in 0..2 {
                        m[a][c] += u[a] * u[c];
                    }
                }
            }
            m
        };
        let (m, adj) = match spec.method {
            Method::Weighting => (meat(&idx.iter().map(|&i| vec![i]).collect::<Vec<_>>()), 1.0),
            Method::Matching => {
                let g = pairs.len() as f64;
                let nn = (2 * pairs.len()) as f64;
                (meat(&pairs.iter().map(|&(t, c)| vec![t, c]).collect::<Vec<_>>()), g / (g - 1.0) * (nn - 1.0) / (nn - 2.0))
            }
        };
        let v11: f64 = (0..2).map(|a| (0..2).map(|c| bread[1][a] * m[a][c] * bread[c][1]).sum::<f64>()).sum::<f64>() * adj;
        let se = v11.sqrt();
        let zst = b1 / se;
        let q = norm_quantile(1.0 - (1.0 - spec.level) / 2.0);
        let pv = norm_two_sided(zst);
        let y_label = ds.variable(spec.outcome.as_ref().expect("given"))?.display_name().to_string();
        set_text(&mut b, "y.label", y_label.clone());
        for (k, v) in [("effect", b1), ("effect.se", se), ("effect.z", zst), ("effect.p", pv), ("effect.lower", b1 - q * se), ("effect.upper", b1 + q * se)] {
            set(&mut b, k, v);
        }
        let est = if estimand == Estimand::Ate { "ATE" } else { "ATT" };
        set_text(&mut b, "estimand", est);
        b.tables.push(Table {
            id: "effect".into(),
            title: format!("Effect of {t_label} on {y_label}"),
            columns: vec!["Estimand".into(), "Difference".into(), "SE".into(), "z".into(), "p".into(), format!("{lv} CI lower"), format!("{lv} CI upper")],
            rows: vec![vec![text(format!("{est}: {tl} − {cl}")), num(b1, 4), num(se, 4), num(zst, 3), common::p(pv), num(b1 - q * se, 4), num(b1 + q * se, 4)]],
            footnotes: vec!["The estimate assumes no unmeasured confounding: every variable that affects both the treatment and the outcome is among the covariates. Balance on the measured covariates can't show that.".into()],
        });
    }
    Ok(b)
}
