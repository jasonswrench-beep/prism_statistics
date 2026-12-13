//! Competing risks (`surv.competing`): when another event can happen first and prevent the one studied (death from
//! another cause before relapse), Kaplan-Meier treats it as censoring and overstates the event's probability.
//!
//! * **Cumulative incidence** of the event, and of the competing events, overall or by group: the Aalen-Johansen
//!   estimate, F_k(t) = Σ_{t_j ≤ t} S(t_j−) d_kj / n_j with S the Kaplan-Meier estimate of being free of every event, as
//!   R's survfit gives for a multi-state status (its `pstate`).
//! * **Fine-Gray regression** of the subdistribution hazard (when predictors are given): a Cox model in which a case
//!   that had a competing event stays in the risk set, weighted by G(t−)/G(T_i−), G the Kaplan-Meier estimate of
//!   remaining uncensored (censoring after events at tied times), as R's survival::finegray builds it; Efron's
//!   handling of ties, and the robust (sandwich) variance clustered by case, as coxph(..., cluster = id) on those data.
//!   exp(b) is the subdistribution hazard ratio.
//!
//! * **Gray's test** (with groups) of equal cumulative incidence across the groups, for the event and for the competing
//!   events, as Gray (1988) gives it: the score (2.6) with ρ = 0 (weights R_k) and the variance (2.10), with F_1^0 by
//!   (2.11) and each S_r^0 estimated under the null as 1 − F_1^0 − F_2r (left limits). With no competing event and no tied
//!   times it is the log-rank test. R's cmprsk::cuminc has the same score but estimates the variance at tied times in a
//!   discrete-time way the paper doesn't give, so its statistic can differ somewhat; the output says so.

use prismqda_stats::dist::{norm_quantile, norm_two_sided};
use serde::{Deserialize, Serialize};

use super::common::{self, *};
use super::linalg::{invert, Mat};
use super::regression::{self, Factor};
use crate::apa;
use crate::chart::{self, Chart};
use crate::error::{Error, Result};
use crate::model::Dataset;
use crate::result::{Cell, Diagnostic, DiagnosticState, ResultBundle, Table};

pub const METHOD_ID: &str = "surv.competing";
pub const METHOD_VERSION: u32 = 4;

fn d_level() -> f64 {
    0.95
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spec {
    pub time: String,
    pub status: String,
    /// The status codes of the event studied.
    pub events: Vec<f64>,
    /// The status codes of the competing events. Any other code is censoring.
    pub competing: Vec<f64>,
    /// Cumulative incidence by the categories of this variable.
    #[serde(default)]
    pub group: Option<String>,
    /// Fine-Gray predictors.
    #[serde(default)]
    pub covariates: Vec<String>,
    #[serde(default)]
    pub factors: Vec<Factor>,
    #[serde(default = "d_level")]
    pub level: f64,
    /// The times the cumulative incidence table gives (PS-164); empty, each quarter of the follow-up.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub times: Vec<f64>,
}

/// 0 censored, 1 the event, 2 a competing event.
type Obs = (f64, u8);

/// Gray's (1988) K-sample test of equal cumulative incidence of `cause` (1 or 2) across the groups, ρ = 0: the
/// chi-square statistic, its degrees of freedom (groups − 1) and the scores z_k. `None` with fewer than two groups, no
/// event of that cause, or a variance that can't be inverted.
pub fn gray_test(groups: &[Vec<Obs>], cause: u8) -> Option<(f64, usize, Vec<f64>)> {
    let k_n = groups.len();
    if k_n < 2 {
        return None;
    }
    let n = groups.iter().map(Vec::len).sum::<usize>() as f64;
    let mut ts: Vec<f64> = groups.iter().flatten().filter(|o| o.1 != 0).map(|o| o.0).collect();
    ts.sort_by(f64::total_cmp);
    ts.dedup();
    let m = ts.len();
    // By group, at each event time: at risk, S(t−), F1(t−), F2(t−), events of the cause, other events.
    let zeros = || vec![vec![0.0; k_n]; m];
    let (mut y, mut s_m, mut f1, mut f2, mut d1, mut d2) = (zeros(), zeros(), zeros(), zeros(), zeros(), zeros());
    for (k, g) in groups.iter().enumerate() {
        let mut sorted: Vec<Obs> = g.clone();
        sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut s, mut a1, mut a2, mut at) = (1.0, 0.0, 0.0, 0usize);
        for (i, &t) in ts.iter().enumerate() {
            while at < sorted.len() && sorted[at].0 < t {
                at += 1;
            }
            let risk = (sorted.len() - at) as f64;
            let here = sorted[at..].iter().take_while(|o| o.0 == t);
            let (e1, e2) = here.fold((0.0, 0.0), |(e1, e2), o| if o.1 == cause { (e1 + 1.0, e2) } else if o.1 != 0 { (e1, e2 + 1.0) } else { (e1, e2) });
            y[i][k] = risk;
            s_m[i][k] = s;
            f1[i][k] = a1;
            f2[i][k] = a2;
            d1[i][k] = e1;
            d2[i][k] = e2;
            if risk > 0.0 {
                a1 += s * e1 / risk;
                a2 += s * e2 / risk;
                s *= 1.0 - (e1 + e2) / risk;
            }
        }
    }
    if d1.iter().flatten().sum::<f64>() == 0.0 {
        return None;
    }
    // (2.3) for the other cause, and the weights R_k.
    let df2: Vec<Vec<f64>> = (0..m).map(|i| (0..k_n).map(|k| if y[i][k] > 0.0 { s_m[i][k] * d2[i][k] / y[i][k] } else { 0.0 }).collect()).collect();
    let rw: Vec<Vec<f64>> = (0..m).map(|i| (0..k_n).map(|k| if y[i][k] > 0.0 { y[i][k] * (1.0 - f1[i][k]) / s_m[i][k] } else { 0.0 }).collect()).collect();
    // (2.11), with S_r^0 = 1 − F_1^0 − F_2r, built forward in time.
    let mut h = zeros();
    let (mut df10, mut g10) = (vec![0.0; m], vec![0.0; m]);
    let mut f = 0.0;
    for i in 0..m {
        g10[i] = 1.0 - f;
        for r in 0..k_n {
            let s0 = 1.0 - f - f2[i][r];
            h[i][r] = if y[i][r] > 0.0 && s0 > 0.0 { y[i][r] / s0 / n } else { 0.0 };
        }
        let hs: f64 = h[i].iter().sum();
        df10[i] = if hs > 0.0 { d1[i].iter().sum::<f64>() / (n * hs) } else { 0.0 };
        f += df10[i];
    }
    let hd: Vec<f64> = h.iter().map(|r| r.iter().sum()).collect();
    let dgam: Vec<f64> = (0..m).map(|i| if g10[i] > 0.0 { df10[i] / g10[i] } else { 0.0 }).collect();
    // (2.6): z_k = Σ dN_1k − R_k / R. dN_1.
    let z: Vec<f64> = (0..k_n)
        .map(|k| {
            (0..m)
                .map(|i| {
                    let rs: f64 = rw[i].iter().sum();
                    d1[i][k] - if rs > 0.0 { rw[i][k] / rs * d1[i].iter().sum::<f64>() } else { 0.0 }
                })
                .sum()
        })
        .collect();
    // (2.10).
    let tau: Vec<usize> = (0..k_n).map(|k| (0..m).rev().find(|&i| y[i][k] > 0.0).unwrap_or(0)).collect();
    let mut a = vec![vec![vec![0.0; m]; k_n]; k_n];
    let mut b2 = a.clone();
    for k in 0..k_n {
        for r in 0..k_n {
            let dk: Vec<f64> = (0..m)
                .map(|i| if hd[i] > 0.0 && g10[i] > 0.0 { (rw[i][k] / n) * (f64::from(u8::from(k == r)) - h[i][r] / hd[i]) / g10[i] } else { 0.0 })
                .collect();
            let mut cc = vec![0.0; m];
            let mut acc = 0.0;
            for i in 0..m {
                acc += dk[i] * dgam[i];
                cc[i] = acc;
            }
            let ctau = cc[tau[k]];
            for i in 0..m {
                let s0 = g10[i] - f2[i][r];
                let ratio = if s0 > 0.0 { g10[i] / s0 } else { 0.0 };
                a[k][r][i] = dk[i] + (1.0 - ratio) * (ctau - cc[i]);
                b2[k][r][i] = -ratio * (ctau - cc[i]);
            }
        }
    }
    let mut v = vec![vec![0.0; k_n]; k_n];
    for k in 0..k_n {
        for kk in 0..k_n {
            let mut sum = 0.0;
            for r in 0..k_n {
                for i in 0..m {
                    if h[i][r] > 0.0 {
                        sum += (a[k][r][i] * a[kk][r][i] * df10[i] + b2[k][r][i] * b2[kk][r][i] * df2[i][r]) / h[i][r];
                    }
                }
            }
            v[k][kk] = n * sum;
        }
    }
    let q = k_n - 1;
    let sub: Mat = (0..q).map(|i| v[i][..q].to_vec()).collect();
    let inv = invert(&sub)?;
    let stat: f64 = (0..q).map(|i| (0..q).map(|j| z[i] * inv[i][j] * z[j]).sum::<f64>()).sum();
    stat.is_finite().then_some((stat, q, z))
}

/// Aalen-Johansen cumulative incidence at each distinct event time: (time, at risk, events, competing, F1, F2).
pub fn cumulative_incidence(d: &[Obs]) -> Vec<(f64, usize, usize, usize, f64, f64)> {
    let mut times: Vec<f64> = d.iter().filter(|o| o.1 > 0).map(|o| o.0).collect();
    times.sort_by(f64::total_cmp);
    times.dedup();
    let (mut s, mut f1, mut f2) = (1.0, 0.0, 0.0);
    let mut out = Vec::new();
    for t in times {
        let n = d.iter().filter(|o| o.0 >= t).count();
        let d1 = d.iter().filter(|o| o.0 == t && o.1 == 1).count();
        let d2 = d.iter().filter(|o| o.0 == t && o.1 == 2).count();
        f1 += s * d1 as f64 / n as f64;
        f2 += s * d2 as f64 / n as f64;
        s *= 1.0 - (d1 + d2) as f64 / n as f64;
        out.push((t, n, d1, d2, f1, f2));
    }
    out
}

/// The cumulative incidences at time `at` with their standard errors (PS-164): (at risk, F1, SE1, F2, SE2). The SE is
/// survival's for a multi-state survfit: the infinitesimal jackknife, the square root of the summed squared derivatives
/// of the Aalen-Johansen estimate with respect to each case's weight, carried through the product exactly.
pub fn incidence_at(d: &[Obs], at: f64) -> (usize, f64, f64, f64, f64) {
    let mut times: Vec<f64> = d.iter().filter(|o| o.1 > 0 && o.0 <= at).map(|o| o.0).collect();
    times.sort_by(f64::total_cmp);
    times.dedup();
    let n = d.len();
    let (mut s, mut f1, mut f2) = (1.0, 0.0, 0.0);
    let (mut ds, mut df1, mut df2) = (vec![0.0; n], vec![0.0; n], vec![0.0; n]);
    for t in times {
        let nr = d.iter().filter(|o| o.0 >= t).count() as f64;
        let d1 = d.iter().filter(|o| o.0 == t && o.1 == 1).count() as f64;
        let d2 = d.iter().filter(|o| o.0 == t && o.1 == 2).count() as f64;
        for (i, o) in d.iter().enumerate() {
            let dn = if o.0 >= t { 1.0 } else { 0.0 };
            let (e1, e2) = (if o.0 == t && o.1 == 1 { 1.0 } else { 0.0 }, if o.0 == t && o.1 == 2 { 1.0 } else { 0.0 });
            df1[i] += ds[i] * d1 / nr + s * (e1 / nr - d1 * dn / (nr * nr));
            df2[i] += ds[i] * d2 / nr + s * (e2 / nr - d2 * dn / (nr * nr));
            ds[i] = ds[i] * (1.0 - (d1 + d2) / nr) + s * (-(e1 + e2) / nr + (d1 + d2) * dn / (nr * nr));
        }
        f1 += s * d1 / nr;
        f2 += s * d2 / nr;
        s *= 1.0 - (d1 + d2) / nr;
    }
    let se = |v: &[f64]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
    (d.iter().filter(|o| o.0 >= at).count(), f1, se(&df1), f2, se(&df2))
}

/// The censoring distribution G(t) as a step function: (time, G just after it), censoring counted after events at
/// tied times.
fn censoring_km(d: &[Obs]) -> Vec<(f64, f64)> {
    let mut times: Vec<f64> = d.iter().filter(|o| o.1 == 0).map(|o| o.0).collect();
    times.sort_by(f64::total_cmp);
    times.dedup();
    let mut g = 1.0;
    let mut out = Vec::new();
    for t in times {
        let at_risk = d.iter().filter(|o| o.0 > t || (o.0 == t && o.1 == 0)).count();
        let c = d.iter().filter(|o| o.0 == t && o.1 == 0).count();
        if at_risk > 0 {
            g *= 1.0 - c as f64 / at_risk as f64;
        }
        out.push((t, g));
    }
    out
}

/// G(t−): the censoring survival just before t.
fn g_before(g: &[(f64, f64)], t: f64) -> f64 {
    g.iter().take_while(|(s, _)| *s < t).last().map_or(1.0, |x| x.1)
}

pub(crate) struct FineGray {
    pub beta: Vec<f64>,
    pub naive: Mat,
    pub robust: Mat,
    pub loglik: f64,
}

/// Fine-Gray by Newton's method on the weighted Efron partial likelihood; `x[j][i]` is predictor j of case i.
pub(crate) fn fine_gray(d: &[Obs], x: &[Vec<f64>]) -> Option<FineGray> {
    let n = d.len();
    let p = x.len();
    let g = censoring_km(d);
    let last = d.iter().map(|o| o.0).fold(f64::NEG_INFINITY, f64::max);
    let mut times: Vec<f64> = d.iter().filter(|o| o.1 == 1).map(|o| o.0).collect();
    times.sort_by(f64::total_cmp);
    times.dedup();
    // Each case's weight in the risk set at time t, or 0 when it isn't in it.
    let weight = |i: usize, t: f64| -> f64 {
        let (ti, s) = d[i];
        if ti >= t {
            1.0
        } else if s == 2 && t <= last {
            g_before(&g, t) / g_before(&g, ti)
        } else {
            0.0
        }
    };
    let wt: Vec<Vec<f64>> = times.iter().map(|&t| (0..n).map(|i| weight(i, t)).collect()).collect();
    let eval = |beta: &[f64], resid: bool| -> (f64, Vec<f64>, Mat, Vec<Vec<f64>>) {
        let r: Vec<f64> = (0..n).map(|i| (0..p).map(|j| beta[j] * x[j][i]).sum::<f64>().exp()).collect();
        let mut ll = 0.0;
        let mut gr = vec![0.0; p];
        let mut h = vec![vec![0.0; p]; p];
        let mut res = vec![vec![0.0; p]; if resid { n } else { 0 }];
        for (k, &t) in times.iter().enumerate() {
            let w = &wt[k];
            let dead: Vec<usize> = (0..n).filter(|&i| d[i].0 == t && d[i].1 == 1).collect();
            let dd = dead.len() as f64;
            let risk: Vec<usize> = (0..n).filter(|&i| w[i] > 0.0).collect();
            let s0r: f64 = risk.iter().map(|&i| w[i] * r[i]).sum();
            let s0d: f64 = dead.iter().map(|&i| w[i] * r[i]).sum();
            let s1r: Vec<f64> = (0..p).map(|j| risk.iter().map(|&i| w[i] * r[i] * x[j][i]).sum()).collect();
            let s1d: Vec<f64> = (0..p).map(|j| dead.iter().map(|&i| w[i] * r[i] * x[j][i]).sum()).collect();
            let s2r: Mat = (0..p).map(|a| (0..p).map(|c| risk.iter().map(|&i| w[i] * r[i] * x[a][i] * x[c][i]).sum()).collect()).collect();
            let s2d: Mat = (0..p).map(|a| (0..p).map(|c| dead.iter().map(|&i| w[i] * r[i] * x[a][i] * x[c][i]).sum()).collect()).collect();
            for &i in &dead {
                ll += r[i].ln();
                for j in 0..p {
                    gr[j] += x[j][i];
                }
            }
            let mut xbars = Vec::new();
            for l in 0..dead.len() {
                let f = l as f64 / dd;
                let den = s0r - f * s0d;
                ll -= den.ln();
                let a: Vec<f64> = (0..p).map(|j| (s1r[j] - f * s1d[j]) / den).collect();
                for j in 0..p {
                    gr[j] -= a[j];
                    for c in 0..p {
                        h[j][c] -= (s2r[j][c] - f * s2d[j][c]) / den - a[j] * a[c];
                    }
                }
                xbars.push((f, den, a));
            }
            if resid {
                // Score residuals as coxph computes them for Efron's method, each times the case's weight at t.
                let mean_xbar: Vec<f64> = (0..p).map(|j| xbars.iter().map(|xb| xb.2[j]).sum::<f64>() / dd).collect();
                for &i in &risk {
                    let is_dead = d[i].0 == t && d[i].1 == 1;
                    for j in 0..p {
                        let mut v = 0.0;
                        if is_dead {
                            v += x[j][i] - mean_xbar[j];
                        }
                        for (f, den, a) in &xbars {
                            let haz = 1.0 / den;
                            let share = if is_dead { 1.0 - f } else { 1.0 };
                            v -= r[i] * share * haz * (x[j][i] - a[j]);
                        }
                        res[i][j] += w[i] * v;
                    }
                }
            }
        }
        (ll, gr, h, res)
    };
    let mut beta = vec![0.0; p];
    let (mut ll, _, _, _) = eval(&beta, false);
    for _ in 0..100 {
        let (_, gr, h, _) = eval(&beta, false);
        let info: Mat = h.iter().map(|row| row.iter().map(|v| -v).collect()).collect();
        let inv = invert(&info)?;
        let step: Vec<f64> = (0..p).map(|a| (0..p).map(|c| inv[a][c] * gr[c]).sum()).collect();
        let mut t = 1.0;
        let mut moved = false;
        while t > 1e-8 {
            let nb: Vec<f64> = beta.iter().zip(&step).map(|(b, s)| b + t * s).collect();
            let (nl, _, _, _) = eval(&nb, false);
            if nl.is_finite() && nl >= ll - 1e-12 {
                let small = step.iter().all(|s| (t * s).abs() < 1e-10);
                beta = nb;
                ll = nl;
                moved = true;
                if small {
                    t = 0.0;
                }
                break;
            }
            t /= 2.0;
        }
        if !moved || t == 0.0 {
            break;
        }
    }
    let (ll, _, h, res) = eval(&beta, true);
    let info: Mat = h.iter().map(|row| row.iter().map(|v| -v).collect()).collect();
    let naive = invert(&info)?;
    let meat: Mat = (0..p).map(|a| (0..p).map(|c| res.iter().map(|r| r[a] * r[c]).sum()).collect()).collect();
    let robust: Mat = (0..p).map(|a| (0..p).map(|c| (0..p).map(|k| (0..p).map(|m| naive[a][k] * meat[k][m] * naive[m][c]).sum::<f64>()).sum()).collect()).collect();
    Some(FineGray { beta, naive, robust, loglik: ll })
}

pub fn run(ds: &Dataset, spec: &Spec) -> Result<ResultBundle> {
    check_level(spec.level)?;
    if spec.times.iter().any(|t| !t.is_finite() || *t < 0.0) {
        return Err(Error::Invalid("The times for the table must be numbers of zero or more.".into()));
    }
    if spec.events.is_empty() || spec.competing.is_empty() {
        return Err(Error::Invalid("Give the status codes of the event studied and of the competing events.".into()));
    }
    if spec.events.iter().any(|e| spec.competing.contains(e)) {
        return Err(Error::Invalid("A status code can't be both the event and a competing event.".into()));
    }
    let has_x = !spec.covariates.is_empty() || !spec.factors.is_empty();
    // Cases: time and status valid (and the predictors, when given), time not negative.
    let reg = regression::Spec { dependent: spec.time.clone(), covariates: spec.covariates.clone(), factors: spec.factors.clone(), level: spec.level, blocks: Vec::new(), interactions: Vec::new(), center: false, plots: false, robust: None, bayes: false, prior_scale: None, leave_out: Vec::new() };
    let (used, cols, names, mut tally, total, t_label) = if has_x {
        let pr = regression::prepare(ds, &reg)?;
        (pr.used, pr.columns, pr.names, pr.tally, pr.total, pr.y_label)
    } else {
        let ts = numeric(ds, &spec.time)?;
        let mut t = Tally::default();
        let used: Vec<usize> = (0..ts.len()).filter(|&r| !t.check(&ts[r], &spec.time)).collect();
        (used, Vec::new(), Vec::new(), t, ts.len(), ds.variable(&spec.time)?.display_name().to_string())
    };
    let ss = numeric(ds, &spec.status)?;
    let ts = numeric(ds, &spec.time)?;
    let groups = spec.group.as_ref().map(|g| categories(ds, g)).transpose()?;
    let mut keep = Vec::new();
    for (k, &r) in used.iter().enumerate() {
        if tally.check(&ss[r], &spec.status) {
            continue;
        }
        if let Some((gs, _)) = &groups {
            if tally.check(&gs[r], spec.group.as_deref().unwrap_or_default()) {
                continue;
            }
        }
        if ts[r].value().expect("checked") < 0.0 {
            tally.add("negative time");
            continue;
        }
        keep.push((k, r));
    }
    let obs: Vec<Obs> = keep
        .iter()
        .map(|&(_, r)| {
            let s = ss[r].value().expect("checked");
            (ts[r].value().expect("checked"), if spec.events.contains(&s) { 1 } else if spec.competing.contains(&s) { 2 } else { 0 })
        })
        .collect();
    let n = obs.len();
    let lv = level_text(spec.level);
    let note = format!(
        "Competing risks: cumulative incidence by the Aalen-Johansen estimator (as R's survfit with a multi-state status){}{}. Status codes other than the event's and the competing events' are censoring. Cases were used when time, status{} had valid values. Computed by PrismStatistics.",
        if spec.group.is_some() { "; Gray's (1988) test of equal cumulative incidence across the groups, with the paper's variance (R's cmprsk estimates it differently at tied times, so its result can differ somewhat)" } else { "" },
        if has_x { format!("; Fine-Gray regression of the subdistribution hazard, with the censoring weights of R's survival::finegray, Efron's method for ties and the robust variance clustered by case, with {lv} intervals") } else { String::new() },
        if has_x { ", every predictor" } else { "" }
    );
    let mut b = common::bundle(METHOD_ID, METHOD_VERSION, format!("Competing Risks: {t_label}"), serde_json::to_value(spec).expect("a spec always serializes"), tally.accounting(total, n), note);
    set(&mut b, "n", n as f64);
    set(&mut b, "level", spec.level);
    let n1 = obs.iter().filter(|o| o.1 == 1).count();
    let n2 = obs.iter().filter(|o| o.1 == 2).count();
    set(&mut b, "events", n1 as f64);
    set(&mut b, "competing", n2 as f64);
    if n1 == 0 {
        fail(&mut b, "No case had the event studied.");
        return Ok(b);
    }
    // Cumulative incidence, overall or by group.
    let parts: Vec<(String, String, Vec<Obs>)> = match &groups {
        Some((gs, levels)) => levels
            .iter()
            .enumerate()
            .map(|(li, lv)| (lv.label.clone(), lv.key(), keep.iter().zip(&obs).filter(|((_, r), _)| gs[*r].value() == Some(li)).map(|(_, o)| *o).collect::<Vec<_>>()))
            .filter(|p| !p.2.is_empty())
            .collect(),
        None => vec![("All cases".into(), "all".into(), obs.clone())],
    };
    let mut curves = Vec::new();
    let mut rows = Vec::new();
    let mut few_at_risk = false;
    for (label, key, part) in &parts {
        let ci = cumulative_incidence(part);
        let at_end = ci.last().map_or((0.0, 0.0), |c| (c.4, c.5));
        set(&mut b, format!("cif.{key}.event"), at_end.0);
        set(&mut b, format!("cif.{key}.competing"), at_end.1);
        for (j, c) in ci.iter().enumerate() {
            set(&mut b, format!("cif.{key}.{j}.time"), c.0);
            set(&mut b, format!("cif.{key}.{j}.event"), c.4);
            set(&mut b, format!("cif.{key}.{j}.competing"), c.5);
        }
        // A row at each time asked for, or at each quarter of the follow-up; the event's incidence with its interval on
        // the log scale, as survival's survfit (PS-164).
        let tmax = part.iter().map(|o| o.0).fold(0.0, f64::max);
        let ats: Vec<f64> = if spec.times.is_empty() { [0.25, 0.5, 0.75, 1.0].iter().map(|q| tmax * q).collect() } else { spec.times.clone() };
        let z = norm_quantile(1.0 - (1.0 - spec.level) / 2.0);
        for (q, at) in ats.iter().enumerate() {
            let (risk, e1, se1, e2, se2) = incidence_at(part, *at);
            let (lo, hi) = if e1 > 0.0 && se1 > 0.0 { (e1 * (-z * se1 / e1).exp(), (e1 * (z * se1 / e1).exp()).min(1.0)) } else { (e1, e1) };
            few_at_risk |= risk < 10;
            let k = format!("cif.{key}.at.{}", q + 1);
            for (f, v) in [("time", *at), ("risk", risk as f64), ("event", e1), ("event.se", se1), ("event.lower", lo), ("event.upper", hi), ("competing", e2), ("competing.se", se2)] {
                set(&mut b, format!("{k}.{f}"), v);
            }
            rows.push(vec![text(label), num(*at, 2), count(risk), num(e1, 3), num(lo, 3), num(hi, 3), num(e2, 3)]);
        }
        let mut pts = vec![(0.0, 0.0)];
        for c in &ci {
            let prev = pts.last().map_or(0.0, |p| p.1);
            pts.push((c.0, prev));
            pts.push((c.0, c.4));
        }
        pts.push((tmax, pts.last().map_or(0.0, |p| p.1)));
        curves.push((label.clone(), pts));
    }
    b.tables.push(Table {
        id: "cif".into(),
        title: "Cumulative incidence".into(),
        columns: vec!["Group".into(), t_label.clone(), "At risk".into(), "Event".into(), format!("{} CI lower", level_text(spec.level)), format!("{} CI upper", level_text(spec.level)), "Competing events".into()],
        rows,
        footnotes: {
            let mut f = vec![format!("The probability of having had the event (or a competing event) by each time ({}), from the Aalen-Johansen estimator; the event's interval is on the log scale with the infinitesimal-jackknife standard error, as R's survival::survfit. {n1} cases had the event and {n2} a competing event; the rest were censored. Unlike 1 − Kaplan-Meier, it doesn't count the competing events as censoring.", if spec.times.is_empty() { "each quarter of the follow-up" } else { "the times asked for" })];
            if few_at_risk {
                f.push("Rows with fewer than 10 cases at risk rest on few cases: read them with care.".into());
            }
            f
        },
    });
    let tmax = obs.iter().map(|o| o.0).fold(0.0, f64::max);
    let alt = format!("Cumulative incidence of the event over {t_label}{}, ending at {}.", spec.group.as_ref().map_or(String::new(), |_| " by group".into()), parts.iter().zip(&curves).map(|(p, c)| format!("{} {}", p.0, apa::num(c.1.last().map_or(0.0, |x| x.1), 2))).collect::<Vec<_>>().join(", "));
    b.charts.push(Chart { id: "cif".into(), title: "Cumulative incidence of the event".into(), alt: alt.clone(), svg: chart::curves_in(&[(0.0, 0.0), (tmax, 1.0)], &curves, &t_label, "Cumulative incidence", &alt) });
    // Gray's test across the groups (PS-164), for the event and for the competing events.
    if parts.len() >= 2 {
        let by: Vec<Vec<Obs>> = parts.iter().map(|p| p.2.clone()).collect();
        let mut rows = Vec::new();
        for (cause, label, key) in [(1u8, "Event", "event"), (2u8, "Competing events", "competing")] {
            if let Some((stat, df, _)) = gray_test(&by, cause) {
                let pv = prismqda_stats::dist::chisq_sf(stat, df as f64);
                for (f, v) in [("chisq", stat), ("df", df as f64), ("p", pv)] {
                    set(&mut b, format!("gray.{key}.{f}"), v);
                }
                rows.push(vec![text(label), num(stat, 3), count(df), common::p(pv)]);
            }
        }
        if !rows.is_empty() {
            b.tables.push(Table {
                id: "gray".into(),
                title: "Gray's test".into(),
                columns: vec!["Cumulative incidence of".into(), "χ²".into(), "df".into(), "p".into()],
                rows,
                footnotes: vec!["Gray's (1988) test that the cumulative incidence is the same in every group (ρ = 0), with the variance as the paper gives it. R's cmprsk::cuminc has the same score but estimates the variance at tied times in its own discrete-time way, so its χ² can differ somewhat; with no tied times and no competing events both are the log-rank test.".into()],
            });
        }
    }
    if has_x {
        let x: Vec<Vec<f64>> = cols.iter().map(|c| keep.iter().map(|&(k, _)| c[k]).collect()).collect();
        let Some(fg) = fine_gray(&obs, &x) else {
            fail(&mut b, "The Fine-Gray model could not be fitted: the predictors may be collinear, or a predictor separates the cases with the event.");
            return Ok(b);
        };
        let q = norm_quantile(1.0 - (1.0 - spec.level) / 2.0);
        let mut rows = Vec::new();
        for (j, name) in names.iter().enumerate() {
            let (est, se, se0) = (fg.beta[j], fg.robust[j][j].sqrt(), fg.naive[j][j].sqrt());
            let z = est / se;
            let pv = norm_two_sided(z);
            let key = format!("term.{}", j + 1);
            set_text(&mut b, format!("{key}.label"), name.clone());
            for (f, v) in [("b", est), ("se", se), ("se.naive", se0), ("z", z), ("p", pv), ("ratio", est.exp()), ("ratio.lower", (est - q * se).exp()), ("ratio.upper", (est + q * se).exp())] {
                set(&mut b, format!("{key}.{f}"), v);
            }
            rows.push(vec![text(name), num(est, 4), num(se, 4), num(z, 3), common::p(pv), num(est.exp(), 3), num((est - q * se).exp(), 3), num((est + q * se).exp(), 3)]);
        }
        set(&mut b, "loglik", fg.loglik);
        b.tables.push(Table {
            id: "finegray".into(),
            title: "Fine-Gray regression".into(),
            columns: vec!["Predictor".into(), "b".into(), "Robust SE".into(), "z".into(), "p".into(), "Subdistribution HR".into(), format!("{lv} CI lower"), format!("{lv} CI upper")],
            rows,
            footnotes: vec!["A subdistribution hazard ratio above 1 means the event's cumulative incidence rises faster with the predictor. It describes the incidence in the presence of the competing events, not the event's own (cause-specific) hazard.".into()],
        });
        let _ = Cell::Empty;
        // About ten events per predictor keep a regression's estimates stable (PS-198).
        let per = n1 as f64 / names.len() as f64;
        let said = format!("{n1} cases had the event, {} per predictor", apa::num(per, 1));
        b.diagnostics.push(if per < 10.0 {
            Diagnostic { id: "events".into(), title: "Events per predictor".into(), state: DiagnosticState::ReviewNeeded, message: format!("{said}. With fewer than about 10 the subdistribution hazard ratios can be biased and their intervals unreliable; use fewer predictors.") }
        } else {
            Diagnostic { id: "events".into(), title: "Events per predictor".into(), state: DiagnosticState::NoConcernDetected, message: format!("{said}.") }
        });
    } else {
        b.diagnostics.push(Diagnostic { id: "events".into(), title: "Events".into(), state: if n1 < 10 { DiagnosticState::ReviewNeeded } else { DiagnosticState::NoConcernDetected }, message: format!("{n1} cases had the event and {n2} a competing event.{}", if n1 < 10 { " With so few events the incidence curve is imprecise." } else { "" }) });
    }
    b.diagnostics.push(not_assessed("independent", "Censoring unrelated to the outcome", "The estimates assume that cases censored at a time had the same outlook as those still followed. That can't be tested from the data; consider why follow-up ended."));
    Ok(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_small_example_matches_survfit_and_finegray() {
        let d: Vec<Obs> = [(1.0, 1), (2.0, 2), (2.0, 0), (3.0, 1), (4.0, 2), (5.0, 1), (5.0, 0), (6.0, 2), (7.0, 1), (8.0, 0)].to_vec();
        let ci = cumulative_incidence(&d);
        let want = [(0.1, 0.0), (0.1, 0.1), (0.2142857, 0.1), (0.2142857, 0.2142857), (0.3285714, 0.2142857), (0.3285714, 0.3666667), (0.4809524, 0.3666667)];
        for (c, w) in ci.iter().zip(want) {
            assert!((c.4 - w.0).abs() < 1e-6 && (c.5 - w.1).abs() < 1e-6, "{c:?} vs {w:?}");
        }
        let x = vec![vec![0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0]];
        let fg = fine_gray(&d, &x).unwrap();
        assert!((fg.beta[0] + 0.2315106).abs() < 1e-6, "{}", fg.beta[0]);
        assert!((fg.naive[0][0].sqrt() - 1.003762).abs() < 1e-5, "{}", fg.naive[0][0].sqrt());
    }
}
