//! Survival analysis (checklist B11a–b) and ROC analysis (B11c).
//!
//! * Kaplan-Meier (`surv.km`): the product-limit estimate overall or by group, Greenwood standard errors and intervals on
//!   the log scale (R's survfit default), median survival with its interval, and the log-rank test (survdiff).
//! * Cox regression (`surv.cox`): the proportional hazards model with Efron's handling of tied times (R's coxph default),
//!   hazard ratios, and the likelihood-ratio, Wald and score tests.
//! * ROC analysis (`roc.analysis`): for each test variable, the area under the ROC curve with DeLong's standard error and
//!   interval, the cutoff that maximizes Youden's J, and the curve.

use prismqda_stats::dist::{chisq_sf, norm_quantile, norm_two_sided};
use serde::{Deserialize, Serialize};

use super::common::{self, *};
use super::linalg::{invert, Mat};
use super::regression::{self, Factor};
use crate::apa;
use crate::chart::{self, Chart};
use crate::error::{Error, Result};
use crate::model::Dataset;
use crate::result::{Cell, Diagnostic, DiagnosticState, ResultBundle, Table};

pub const KM: &str = "surv.km";
pub const COX: &str = "surv.cox";
pub const ROC: &str = "roc.analysis";
/// 2: Cox regression tests proportional hazards (as cox.zph).
pub const METHOD_VERSION: u32 = 4;

fn default_level() -> f64 {
    0.95
}

/// The cases' times and whether the event happened (the status equals one of the event codes).
fn time_status(ds: &Dataset, time: &str, status: &str, events: &[f64], tally: &mut Tally, rows: &[usize]) -> Result<Vec<(usize, f64, bool)>> {
    if events.is_empty() {
        return Err(Error::Invalid("Give the status code (or codes) that mean the event happened.".into()));
    }
    let (ts, ss) = (numeric(ds, time)?, numeric(ds, status)?);
    let mut out = Vec::new();
    for &r in rows {
        if tally.check(&ts[r], time) || tally.check(&ss[r], status) {
            continue;
        }
        let t = ts[r].value().expect("checked");
        if t < 0.0 {
            tally.add("negative time");
            continue;
        }
        out.push((r, t, events.contains(&ss[r].value().expect("checked"))));
    }
    Ok(out)
}

/// The Kaplan-Meier checks (PS-198): how much of each group is censored, the assumption that censoring is unrelated
/// to the outcome, and with two groups whether the curves cross (the log-rank test then loses power).
fn km_checks(b: &mut ResultBundle, shares: &[(String, usize, usize)], steps: &[Vec<(f64, f64)>]) {
    let pct = |c: usize, n: usize| if n == 0 { 0.0 } else { 100.0 * c as f64 / n as f64 };
    let listed: Vec<String> = shares.iter().map(|(g, n, c)| if shares.len() > 1 { format!("{g} {}%", apa::num(pct(*c, *n), 0)) } else { format!("{}%", apa::num(pct(*c, *n), 0)) }).collect();
    let (lo, hi) = shares.iter().map(|(_, n, c)| pct(*c, *n)).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, z), v| (a.min(v), z.max(v)));
    let what = if shares.len() > 1 { format!("Censored: {}.", listed.join(", ")) } else { format!("{} of the cases are censored.", listed[0]) };
    b.diagnostics.push(if shares.len() > 1 && hi - lo > 20.0 {
        Diagnostic { id: "censoring".into(), title: "Censoring".into(), state: DiagnosticState::ReviewNeeded, message: format!("{what} The groups differ by more than 20 points: if follow-up ended for reasons tied to the outcome, the comparison is biased. Check why cases were censored in each group.") }
    } else if hi > 80.0 {
        Diagnostic { id: "censoring".into(), title: "Censoring".into(), state: DiagnosticState::ReviewNeeded, message: format!("{what} With most cases censored the curves rest on few events, and their later parts on few cases.") }
    } else {
        Diagnostic { id: "censoring".into(), title: "Censoring".into(), state: DiagnosticState::NoConcernDetected, message: what }
    });
    b.diagnostics.push(not_assessed("independent", "Censoring unrelated to the outcome", "The curves assume that cases censored at a time had the same outlook as those still followed. That can't be tested from the data; consider why follow-up ended."));
    if steps.len() == 2 {
        let at = |s: &[(f64, f64)], t: f64| s.iter().rev().find(|p| p.0 <= t).map_or(1.0, |p| p.1);
        let mut times: Vec<f64> = steps.iter().flat_map(|s| s.iter().map(|p| p.0)).collect();
        times.sort_by(f64::total_cmp);
        let diffs: Vec<f64> = times.iter().map(|&t| at(&steps[0], t) - at(&steps[1], t)).collect();
        let (most_above, most_below) = diffs.iter().fold((0.0f64, 0.0f64), |(a, z), d| (a.max(*d), z.min(*d)));
        b.diagnostics.push(if most_above > 0.05 && most_below < -0.05 {
            Diagnostic { id: "crossing".into(), title: "Crossing curves".into(), state: DiagnosticState::ReviewNeeded, message: format!("The curves cross: {} is higher by up to {} at some times and {} by up to {} at others. The log-rank test can miss such a difference; compare the weighted tests, and describe when each group does better.", shares[0].0, apa::num(most_above, 2), shares[1].0, apa::num(-most_below, 2)) }
        } else {
            Diagnostic { id: "crossing".into(), title: "Crossing curves".into(), state: DiagnosticState::NoConcernDetected, message: "The curves don't cross by more than 0.05.".into() }
        });
    }
}

/// One Kaplan-Meier curve: (time, at risk, events, censored, survival, SE of log S) at each distinct time with an event.
pub struct Curve {
    pub steps: Vec<(f64, usize, usize, usize, f64, f64)>,
    pub n: usize,
    pub events: usize,
}

pub fn kaplan_meier(data: &[(f64, bool)]) -> Curve {
    let mut d: Vec<(f64, bool)> = data.to_vec();
    d.sort_by(|a, b| a.0.total_cmp(&b.0));
    let n = d.len();
    let mut at_risk = n;
    let mut s = 1.0;
    let mut gw = 0.0;
    let mut steps = Vec::new();
    let mut i = 0;
    while i < n {
        let t = d[i].0;
        let mut j = i;
        let (mut ev, mut cen) = (0, 0);
        while j < n && d[j].0 == t {
            if d[j].1 { ev += 1 } else { cen += 1 }
            j += 1;
        }
        if ev > 0 {
            s *= 1.0 - ev as f64 / at_risk as f64;
            if at_risk > ev {
                gw += ev as f64 / (at_risk as f64 * (at_risk - ev) as f64);
            }
            steps.push((t, at_risk, ev, cen, s, if s > 0.0 { gw.sqrt() } else { f64::NAN }));
        }
        at_risk -= ev + cen;
        i = j;
    }
    Curve { events: data.iter().filter(|x| x.1).count(), steps, n }
}

/// The time a curve first reaches `p` (the median for 0.5), as R's survfit finds it: where the curve is exactly at `p`
/// over an interval, the midpoint of that interval.
fn quantile_time(times: &[f64], surv: &[f64], p: f64) -> Option<f64> {
    for (k, &sv) in surv.iter().enumerate() {
        if (sv - p).abs() < 1e-12 {
            return Some(match times.get(k + 1) { Some(next) => (times[k] + next) / 2.0, None => times[k] });
        }
        if sv < p {
            return Some(times[k]);
        }
    }
    None
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KmSpec {
    pub time: String,
    pub status: String,
    /// The status codes that mean the event happened (the others are censored).
    pub events: Vec<f64>,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default = "yes")]
    pub plot: bool,
    #[serde(default = "default_level")]
    pub level: f64,
    /// Times at which to show survival in the survival table, in place of every event time (PS-167); empty for every
    /// event time.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub times: Vec<f64>,
    /// Shade each curve's pointwise confidence interval on the plot (PS-167).
    #[serde(default)]
    pub bands: bool,
}

fn yes() -> bool {
    true
}

pub fn km(ds: &Dataset, spec: &KmSpec) -> Result<ResultBundle> {
    check_level(spec.level)?;
    let total = ds.n_rows();
    let mut tally = Tally::default();
    let all: Vec<usize> = (0..total).collect();
    let rows = time_status(ds, &spec.time, &spec.status, &spec.events, &mut tally, &all)?;
    let (gslots, levels) = match &spec.group {
        Some(g) => {
            let (s, l) = categories(ds, g)?;
            (Some(s), l)
        }
        None => (None, Vec::new()),
    };
    let rows: Vec<(usize, f64, bool)> = rows.into_iter().filter(|(r, _, _)| gslots.as_ref().is_none_or(|gs| !tally.check(&gs[*r], spec.group.as_deref().unwrap_or_default()))).collect();
    let t_label = ds.variable(&spec.time)?.display_name().to_string();
    let g_label = spec.group.as_ref().map(|g| ds.variable(g).map(|v| v.display_name().to_string())).transpose()?;
    let lv = level_text(spec.level);
    let z = norm_quantile(1.0 - (1.0 - spec.level) / 2.0);
    let note = format!("Kaplan-Meier estimates with Greenwood standard errors and {lv} intervals on the log scale (as R's survfit); the median is the first time survival falls below 0.5. {}Computed by PrismStatistics.", if g_label.is_some() { "Groups are compared by the log-rank test (as R's survdiff), with Breslow, Tarone-Ware and Peto-Peto tests beside it. " } else { "" });
    let mut b = common::bundle(KM, METHOD_VERSION, match &g_label { Some(g) => format!("Kaplan-Meier: {t_label} by {g}"), None => format!("Kaplan-Meier: {t_label}") }, serde_json::to_value(spec).expect("a spec always serializes"), tally.accounting(total, rows.len()), note);
    set_text(&mut b, "time.label", t_label.clone());
    set(&mut b, "n", rows.len() as f64);
    set(&mut b, "level", spec.level);
    if rows.is_empty() {
        fail(&mut b, "No case has a valid time and status.");
        return Ok(b);
    }
    // The groups present, in code order.
    let group_of = |r: usize| gslots.as_ref().map_or(0, |gs| gs[r].value().expect("checked"));
    let mut present: Vec<usize> = rows.iter().map(|(r, _, _)| group_of(*r)).collect();
    present.sort_unstable();
    present.dedup();
    let mut summary = Vec::new();
    let mut steps_rows = Vec::new();
    let mut curves = Vec::new();
    // Each curve's confidence band as an outline: the upper limit forward, the lower limit back.
    let mut bands: Vec<Vec<(f64, f64)>> = Vec::new();
    // Each censored time, at the curve's height there, for the plot's ticks.
    let mut censored: Vec<(f64, f64)> = Vec::new();
    // Each group's name, cases and censored cases, and its survival steps, for the checks.
    let mut shares: Vec<(String, usize, usize)> = Vec::new();
    let mut stepfns: Vec<Vec<(f64, f64)>> = Vec::new();
    for (gi, &g) in present.iter().enumerate() {
        let data: Vec<(f64, bool)> = rows.iter().filter(|(r, _, _)| group_of(*r) == g).map(|(_, t, e)| (*t, *e)).collect();
        let c = kaplan_meier(&data);
        let name = if gslots.is_some() { levels[g].label.clone() } else { "All cases".to_string() };
        let key = format!("group.{}", gi + 1);
        set_text(&mut b, format!("{key}.label"), name.clone());
        set(&mut b, format!("{key}.n"), c.n as f64);
        set(&mut b, format!("{key}.events"), c.events as f64);
        let times: Vec<f64> = c.steps.iter().map(|s| s.0).collect();
        let surv: Vec<f64> = c.steps.iter().map(|s| s.4).collect();
        let lower: Vec<f64> = c.steps.iter().map(|s| if s.4 > 0.0 { (s.4.ln() - z * s.5).exp() } else { 0.0 }).collect();
        let upper: Vec<f64> = c.steps.iter().map(|s| if s.4 > 0.0 { ((s.4.ln() + z * s.5).exp()).min(1.0) } else { 0.0 }).collect();
        let med = quantile_time(&times, &surv, 0.5);
        // The lower confidence curve reaches 0.5 first, so it gives the lower limit.
        let med_lo = quantile_time(&times, &lower, 0.5);
        let med_hi = quantile_time(&times, &upper, 0.5);
        for (f, v) in [("median", med), ("median.lower", med_lo), ("median.upper", med_hi)] {
            if let Some(v) = v {
                set(&mut b, format!("{key}.{f}"), v);
            }
        }
        // Times recorded as whole numbers are shown as such (29, not 29.00).
        let d = if times.iter().all(|t| t.fract() == 0.0) { 0 } else { 2 };
        summary.push(vec![text(&name), count(c.n), count(c.events), opt(med, d), opt(med_lo, d), opt(med_hi, d)]);
        for (k, s) in c.steps.iter().enumerate() {
            if k == 0 {
                set(&mut b, format!("{key}.first.surv"), s.4);
            }
            if spec.times.is_empty() {
                steps_rows.push(vec![if k == 0 { text(&name) } else { Cell::Empty }, num(s.0, 2), count(s.1), count(s.2), num(s.4, 4), num(s.4 * s.5, 4), num(lower[k], 4), num(upper[k], 4)]);
            }
        }
        // At chosen times, as R's summary(fit, times = ...): the curve's value at the last event time at or before
        // each, the cases still at risk then, and the events since the time before.
        let mut prev_t = f64::NEG_INFINITY;
        for (k, &t) in spec.times.iter().enumerate() {
            let at = c.steps.iter().rposition(|s| s.0 <= t);
            let risk = data.iter().filter(|x| x.0 >= t).count();
            let events = data.iter().filter(|x| x.1 && x.0 > prev_t && x.0 <= t).count();
            prev_t = t;
            let (sv, se, lo, hi) = match at {
                Some(i) => (c.steps[i].4, c.steps[i].4 * c.steps[i].5, lower[i], upper[i]),
                None => (1.0, 0.0, 1.0, 1.0),
            };
            set(&mut b, format!("{key}.at.{}.surv", k + 1), sv);
            set(&mut b, format!("{key}.at.{}.risk", k + 1), risk as f64);
            steps_rows.push(vec![if k == 0 { text(&name) } else { Cell::Empty }, num(t, 2), count(risk), count(events), num(sv, 4), num(se, 4), num(lo, 4), num(hi, 4)]);
        }
        if let Some(last) = c.steps.last() {
            set(&mut b, format!("{key}.last.surv"), last.4);
        }
        // The step curve, from 1 at time 0.
        let mut pts = vec![(0.0, 1.0)];
        let mut prev = 1.0;
        for s in &c.steps {
            pts.push((s.0, prev));
            pts.push((s.0, s.4));
            prev = s.4;
        }
        if let Some(maxt) = data.iter().map(|x| x.0).fold(None, |m: Option<f64>, t| Some(m.map_or(t, |v| v.max(t)))) {
            pts.push((maxt, prev));
        }
        for (t, _) in data.iter().filter(|x| !x.1) {
            let sv = c.steps.iter().rev().find(|s| s.0 <= *t).map_or(1.0, |s| s.4);
            censored.push((*t, sv));
        }
        if let (Some(first), Some(maxt)) = (c.steps.first(), data.iter().map(|x| x.0).fold(None, |m: Option<f64>, t| Some(m.map_or(t, |v: f64| v.max(t))))) {
            let end = maxt.max(c.steps.last().map_or(first.0, |s| s.0));
            let mut up = Vec::new();
            let mut lo = Vec::new();
            for (k, s) in c.steps.iter().enumerate() {
                let next = c.steps.get(k + 1).map_or(end, |n| n.0);
                up.push((s.0, upper[k]));
                up.push((next, upper[k]));
                lo.push((s.0, lower[k]));
                lo.push((next, lower[k]));
            }
            lo.reverse();
            up.extend(lo);
            bands.push(up);
        }
        shares.push((name.clone(), c.n, c.n - c.events));
        stepfns.push(c.steps.iter().map(|s| (s.0, s.4)).collect());
        curves.push((name, pts));
    }
    b.tables.push(Table { id: "summary".into(), title: "Survival summary".into(), columns: vec![g_label.clone().unwrap_or_else(|| "Group".into()), "N".into(), "Events".into(), "Median".into(), format!("{lv} CI lower"), format!("{lv} CI upper")], rows: summary, footnotes: vec!["A blank median means survival never fell below 0.5.".into()] });
    b.tables.push(Table {
        id: "steps".into(),
        title: if spec.times.is_empty() { "Survival table".into() } else { "Survival at chosen times".into() },
        columns: vec!["Group".into(), "Time".into(), "At risk".into(), "Events".into(), "Survival".into(), "SE".into(), format!("{lv} CI lower"), format!("{lv} CI upper")],
        rows: steps_rows,
        footnotes: if spec.times.is_empty() { Vec::new() } else { vec!["Survival at each time is the curve's value at the last event at or before it; Events counts those since the time before (as R's summary of survfit with times).".into()] },
    });
    // Log-rank.
    if present.len() >= 2 {
        let k = present.len();
        let gidx = |r: usize| present.iter().position(|&g| g == group_of(r)).expect("present");
        let mut times: Vec<f64> = rows.iter().filter(|x| x.2).map(|x| x.1).collect();
        times.sort_by(f64::total_cmp);
        times.dedup();
        let mut o = vec![0.0; k];
        let mut e = vec![0.0; k];
        let mut v = vec![vec![0.0; k]; k];
        // The weighted tests (PS-167): Breslow's generalized Wilcoxon (weight: the number at risk), Tarone and Ware's
        // (its square root) and Peto and Peto's (the pooled survival just before the time, as survdiff's rho = 1).
        let mut wo: Vec<Vec<f64>> = vec![vec![0.0; k]; 3];
        let mut wv: Vec<Vec<Vec<f64>>> = vec![vec![vec![0.0; k]; k]; 3];
        let mut pooled_s = 1.0;
        for &t in &times {
            let risk: Vec<f64> = (0..k).map(|g| rows.iter().filter(|x| x.1 >= t && gidx(x.0) == g).count() as f64).collect();
            let dth: Vec<f64> = (0..k).map(|g| rows.iter().filter(|x| x.1 == t && x.2 && gidx(x.0) == g).count() as f64).collect();
            let (nt, dt): (f64, f64) = (risk.iter().sum(), dth.iter().sum());
            let weights = [nt, nt.sqrt(), pooled_s];
            for g in 0..k {
                o[g] += dth[g];
                e[g] += dt * risk[g] / nt;
                for (w, ww) in weights.iter().enumerate() {
                    wo[w][g] += ww * (dth[g] - dt * risk[g] / nt);
                }
                if nt > 1.0 {
                    for h in 0..k {
                        let vv = dt * (nt - dt) / (nt - 1.0) * risk[g] / nt * (if g == h { 1.0 } else { 0.0 } - risk[h] / nt);
                        v[g][h] += vv;
                        for (w, ww) in weights.iter().enumerate() {
                            wv[w][g][h] += ww * ww * vv;
                        }
                    }
                }
            }
            pooled_s *= 1.0 - dt / nt;
        }
        let sub: Mat = v[..k - 1].iter().map(|r| r[..k - 1].to_vec()).collect();
        if let Some(inv) = invert(&sub) {
            let dvec: Vec<f64> = (0..k - 1).map(|g| o[g] - e[g]).collect();
            let chi: f64 = (0..k - 1).map(|a| (0..k - 1).map(|c| dvec[a] * inv[a][c] * dvec[c]).sum::<f64>()).sum();
            let df = (k - 1) as f64;
            let pv = chisq_sf(chi, df);
            set(&mut b, "logrank.chi2", chi);
            set(&mut b, "logrank.df", df);
            set(&mut b, "logrank.p", pv);
            b.tables.push(Table {
                id: "logrank".into(),
                title: "Log-rank test".into(),
                columns: vec!["Group".into(), "Observed events".into(), "Expected events".into()],
                rows: (0..k).map(|g| vec![text(&levels[present[g]].label), num(o[g], 0), num(e[g], 2)]).collect(),
                footnotes: vec![format!("χ²({}) = {}, p {}.", apa::df(df), apa::num(chi, 3), apa::p_clause(pv))],
            });
            let mut trows = vec![vec![text("Log-rank (Mantel-Cox)"), num(chi, 3), num(df, 0), p(pv)]];
            for (w, (key, name)) in [("breslow", "Breslow (generalized Wilcoxon)"), ("tarone", "Tarone-Ware"), ("peto", "Peto-Peto")].iter().enumerate() {
                let sub: Mat = wv[w][..k - 1].iter().map(|r| r[..k - 1].to_vec()).collect();
                let Some(inv) = invert(&sub) else { continue };
                let d: Vec<f64> = wo[w][..k - 1].to_vec();
                let x2: f64 = (0..k - 1).map(|a| (0..k - 1).map(|c| d[a] * inv[a][c] * d[c]).sum::<f64>()).sum();
                let pw = chisq_sf(x2, df);
                set(&mut b, format!("{key}.chi2"), x2);
                set(&mut b, format!("{key}.p"), pw);
                trows.push(vec![text(*name), num(x2, 3), num(df, 0), p(pw)]);
            }
            b.tables.push(Table {
                id: "tests".into(),
                title: "Tests of equal survival".into(),
                columns: vec!["Test".into(), "Chi-square".into(), "df".into(), "p".into()],
                rows: trows,
                footnotes: vec!["The log-rank test weights every event time equally; Breslow's weights early times by the number at risk, Tarone-Ware's by its square root, and Peto-Peto's by the pooled survival just before each time (R's survdiff with rho = 1), so they are more sensitive to early differences. Choose one before looking at the results.".into()],
            });
        }
    }
    km_checks(&mut b, &shares, &stepfns);
    if spec.plot {
        let alt = format!("Kaplan-Meier survival curves of {t_label}{}.", g_label.as_ref().map_or(String::new(), |g| format!(" by {g}")));
        let svg = chart::curves_in(&[(0.0, 0.0), (curves.iter().flat_map(|c| c.1.iter().map(|p| p.0)).fold(0.0, f64::max), 1.0)], &curves, &t_label, "Survival probability", &alt);
        censored.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        censored.dedup();
        let svg = if spec.bands { chart::add_bands(&svg, &bands) } else { svg };
        let mut alt = alt;
        if spec.bands {
            alt.push_str(&format!(" Shading shows each curve's pointwise {lv} confidence interval (log scale)."));
        }
        b.charts.push(Chart { id: "km".into(), title: "Survival curves".into(), alt: if censored.is_empty() { alt.clone() } else { format!("{} Tick marks show censored times.", alt) }, svg: chart::add_ticks(&svg, &censored) });
    }
    Ok(b)
}

// ---------------------------------------------------------------- Cox regression

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoxSpec {
    pub time: String,
    pub status: String,
    pub events: Vec<f64>,
    #[serde(default)]
    pub covariates: Vec<String>,
    #[serde(default)]
    pub factors: Vec<Factor>,
    #[serde(default = "default_level")]
    pub level: f64,
}

/// Efron's partial log-likelihood with gradient and Hessian.
fn cox_ll(beta: &[f64], t: &[f64], e: &[bool], x: &[Vec<f64>]) -> (f64, Vec<f64>, Mat) {
    let p = beta.len();
    let n = t.len();
    let eta: Vec<f64> = (0..n).map(|i| (0..p).map(|j| beta[j] * x[j][i]).sum()).collect();
    let w: Vec<f64> = eta.iter().map(|v| v.exp()).collect();
    let mut times: Vec<f64> = (0..n).filter(|&i| e[i]).map(|i| t[i]).collect();
    times.sort_by(f64::total_cmp);
    times.dedup();
    let mut ll = 0.0;
    let mut g = vec![0.0; p];
    let mut h = vec![vec![0.0; p]; p];
    for &tt in &times {
        let risk: Vec<usize> = (0..n).filter(|&i| t[i] >= tt).collect();
        let dead: Vec<usize> = (0..n).filter(|&i| t[i] == tt && e[i]).collect();
        let d = dead.len() as f64;
        let s0r: f64 = risk.iter().map(|&i| w[i]).sum();
        let s0d: f64 = dead.iter().map(|&i| w[i]).sum();
        let s1r: Vec<f64> = (0..p).map(|j| risk.iter().map(|&i| w[i] * x[j][i]).sum()).collect();
        let s1d: Vec<f64> = (0..p).map(|j| dead.iter().map(|&i| w[i] * x[j][i]).sum()).collect();
        let s2r: Mat = (0..p).map(|a| (0..p).map(|c| risk.iter().map(|&i| w[i] * x[a][i] * x[c][i]).sum()).collect()).collect();
        let s2d: Mat = (0..p).map(|a| (0..p).map(|c| dead.iter().map(|&i| w[i] * x[a][i] * x[c][i]).sum()).collect()).collect();
        for &i in &dead {
            ll += eta[i];
            for j in 0..p {
                g[j] += x[j][i];
            }
        }
        for l in 0..dead.len() {
            let f = l as f64 / d;
            let phi = s0r - f * s0d;
            ll -= phi.ln();
            let a: Vec<f64> = (0..p).map(|j| (s1r[j] - f * s1d[j]) / phi).collect();
            for j in 0..p {
                g[j] -= a[j];
                for k in 0..p {
                    h[j][k] -= (s2r[j][k] - f * s2d[j][k]) / phi - a[j] * a[k];
                }
            }
        }
    }
    (ll, g, h)
}

/// The proportional-hazards test of R's cox.zph (survival 3, transform "km"): a score test, at the fitted
/// coefficients, for adding each predictor times g(t), with g the left-continuous Kaplan-Meier curve of all cases at the
/// event time. Within a time every case shares g(t), so the scores and information of the added terms are each event
/// time's own (Efron's for ties) weighted by g(t) and g(t)². Returns each predictor's chi-square (1 df) and the global
/// one (p df).
fn ph_test(beta: &[f64], t: &[f64], e: &[bool], x: &[Vec<f64>]) -> Option<(Vec<f64>, f64)> {
    let p = beta.len();
    let n = t.len();
    let w: Vec<f64> = (0..n).map(|i| (0..p).map(|j| beta[j] * x[j][i]).sum::<f64>().exp()).collect();
    let mut times: Vec<f64> = (0..n).filter(|&i| e[i]).map(|i| t[i]).collect();
    times.sort_by(f64::total_cmp);
    times.dedup();
    let q = 2 * p;
    let mut u = vec![0.0; q];
    let mut info = vec![vec![0.0; q]; q];
    let mut km = 1.0;
    for &tt in &times {
        let risk: Vec<usize> = (0..n).filter(|&i| t[i] >= tt).collect();
        let dead: Vec<usize> = (0..n).filter(|&i| t[i] == tt && e[i]).collect();
        let d = dead.len() as f64;
        let g = km;
        km *= 1.0 - d / risk.len() as f64;
        let s0r: f64 = risk.iter().map(|&i| w[i]).sum();
        let s0d: f64 = dead.iter().map(|&i| w[i]).sum();
        let s1r: Vec<f64> = (0..p).map(|j| risk.iter().map(|&i| w[i] * x[j][i]).sum()).collect();
        let s1d: Vec<f64> = (0..p).map(|j| dead.iter().map(|&i| w[i] * x[j][i]).sum()).collect();
        let mut ut = vec![0.0; p];
        let mut it = vec![vec![0.0; p]; p];
        for &i in &dead {
            for j in 0..p {
                ut[j] += x[j][i];
            }
        }
        for l in 0..dead.len() {
            let f = l as f64 / d;
            let phi = s0r - f * s0d;
            let a: Vec<f64> = (0..p).map(|j| (s1r[j] - f * s1d[j]) / phi).collect();
            for j in 0..p {
                ut[j] -= a[j];
                for k in 0..p {
                    let s2 = risk.iter().map(|&i| w[i] * x[j][i] * x[k][i]).sum::<f64>() - f * dead.iter().map(|&i| w[i] * x[j][i] * x[k][i]).sum::<f64>();
                    it[j][k] += s2 / phi - a[j] * a[k];
                }
            }
        }
        for j in 0..p {
            u[j] += ut[j];
            u[p + j] += g * ut[j];
            for k in 0..p {
                info[j][k] += it[j][k];
                info[j][p + k] += g * it[j][k];
                info[p + j][k] += g * it[j][k];
                info[p + j][p + k] += g * g * it[j][k];
            }
        }
    }
    // The coefficients' own scores are zero at the fit; they stay free in each test.
    let test = |idx: &[usize]| -> Option<f64> {
        let m: Mat = idx.iter().map(|&a| idx.iter().map(|&c| info[a][c]).collect()).collect();
        let inv = invert(&m)?;
        Some(idx.iter().enumerate().map(|(a, &ia)| idx.iter().enumerate().map(|(c, &ic)| u[ia] * inv[a][c] * u[ic]).sum::<f64>()).sum())
    };
    let each: Option<Vec<f64>> = (0..p).map(|j| test(&(0..p).chain([p + j]).collect::<Vec<_>>())).collect();
    Some((each?, test(&(0..q).collect::<Vec<_>>())?))
}

pub fn cox(ds: &Dataset, spec: &CoxSpec) -> Result<ResultBundle> {
    check_level(spec.level)?;
    if spec.covariates.is_empty() && spec.factors.is_empty() {
        return Err(Error::Invalid("Choose at least one predictor.".into()));
    }
    // The design, with time as the outcome so its missing values are handled, then the status.
    let reg = regression::Spec { dependent: spec.time.clone(), covariates: spec.covariates.clone(), factors: spec.factors.clone(), level: spec.level, blocks: Vec::new(), interactions: Vec::new(), center: false, plots: false, robust: None, bayes: false, prior_scale: None, leave_out: Vec::new() };
    let pr = regression::prepare(ds, &reg)?;
    let mut tally = pr.tally;
    let rows = time_status(ds, &spec.time, &spec.status, &spec.events, &mut tally, &pr.used)?;
    let keep: Vec<usize> = rows.iter().map(|(r, _, _)| pr.used.iter().position(|u| u == r).expect("used")).collect();
    let t: Vec<f64> = rows.iter().map(|x| x.1).collect();
    let e: Vec<bool> = rows.iter().map(|x| x.2).collect();
    let x: Vec<Vec<f64>> = pr.columns.iter().map(|c| keep.iter().map(|&i| c[i]).collect()).collect();
    let n = t.len();
    let p = x.len();
    let lv = level_text(spec.level);
    let note = format!("Cox proportional hazards regression with Efron's method for tied times (as R's coxph); hazard ratios with {lv} Wald intervals. Cases were used when time, status and every predictor had valid values. Computed by PrismStatistics.");
    let mut b = common::bundle(COX, METHOD_VERSION, format!("Cox Regression: {}", pr.y_label), serde_json::to_value(spec).expect("a spec always serializes"), tally.accounting(pr.total, n), note);
    let events = e.iter().filter(|v| **v).count();
    set(&mut b, "n", n as f64);
    set(&mut b, "events", events as f64);
    set(&mut b, "level", spec.level);
    set_text(&mut b, "time.label", pr.y_label.clone());
    if events < 2 || n <= p {
        fail(&mut b, format!("The model needs at least two events and more cases than predictors; there are {events} events among {n} cases."));
        return Ok(b);
    }
    let (ll0, g0, h0) = cox_ll(&vec![0.0; p], &t, &e, &x);
    let mut beta = vec![0.0; p];
    let (mut ll, mut g, mut h) = (ll0, g0.clone(), h0.clone());
    for _ in 0..100 {
        let Some(inv) = invert(&h.iter().map(|r| r.iter().map(|v| -v).collect()).collect()) else { break };
        let step: Vec<f64> = inv.iter().map(|r| r.iter().zip(&g).map(|(a, c)| a * c).sum()).collect();
        let mut tt = 1.0;
        let mut moved = false;
        for _ in 0..30 {
            let cand: Vec<f64> = beta.iter().zip(&step).map(|(a, s)| a + tt * s).collect();
            let (lc, gc, hc) = cox_ll(&cand, &t, &e, &x);
            if lc >= ll - 1e-12 {
                beta = cand;
                ll = lc;
                g = gc;
                h = hc;
                moved = true;
                break;
            }
            tt /= 2.0;
        }
        if !moved || g.iter().map(|v| v.abs()).fold(0.0, f64::max) < 1e-10 {
            break;
        }
    }
    let Some(vcov) = invert(&h.iter().map(|r| r.iter().map(|v| -v).collect()).collect()) else {
        fail(&mut b, "The information matrix is singular: a predictor may separate the event times perfectly, or the predictors are collinear.");
        return Ok(b);
    };
    let q = norm_quantile(1.0 - (1.0 - spec.level) / 2.0);
    let mut rows_t = Vec::new();
    for j in 0..p {
        let se = vcov[j][j].sqrt();
        let z = beta[j] / se;
        let pv = norm_two_sided(z);
        let key = format!("term.{}", j + 1);
        set_text(&mut b, format!("{key}.label"), pr.names[j].clone());
        for (f, v) in [("b", beta[j]), ("se", se), ("z", z), ("p", pv), ("hr", beta[j].exp()), ("hr.lower", (beta[j] - q * se).exp()), ("hr.upper", (beta[j] + q * se).exp())] {
            set(&mut b, format!("{key}.{f}"), v);
        }
        rows_t.push(vec![text(&pr.names[j]), num(beta[j], 4), num(se, 4), num(z, 3), common::p(pv), num(beta[j].exp(), 3), num((beta[j] - q * se).exp(), 3), num((beta[j] + q * se).exp(), 3)]);
    }
    b.tables.push(Table { id: "coefficients".into(), title: "Coefficients".into(), columns: vec!["Predictor".into(), "b".into(), "SE".into(), "z".into(), "p".into(), "Hazard ratio".into(), format!("{lv} CI lower"), format!("{lv} CI upper")], rows: rows_t, footnotes: vec!["A hazard ratio above 1 means a higher hazard (earlier events) for higher values or against the reference category.".into()] });
    let lr = 2.0 * (ll - ll0);
    let info: Mat = h.iter().map(|r| r.iter().map(|v| -v).collect()).collect();
    let wald: f64 = (0..p).map(|a| (0..p).map(|c| beta[a] * info[a][c] * beta[c]).sum::<f64>()).sum();
    let score = invert(&h0.iter().map(|r| r.iter().map(|v| -v).collect()).collect()).map(|i0| (0..p).map(|a| (0..p).map(|c| g0[a] * i0[a][c] * g0[c]).sum::<f64>()).sum::<f64>());
    let df = p as f64;
    let mut rows_f = Vec::new();
    for (name, key, v) in [("Likelihood ratio", "lr", Some(lr)), ("Wald", "wald", Some(wald)), ("Score (log-rank)", "score", score)] {
        if let Some(v) = v {
            set(&mut b, format!("{key}.chi2"), v);
            set(&mut b, format!("{key}.p"), chisq_sf(v, df));
            rows_f.push(vec![text(name), num(v, 3), num(df, 0), common::p(chisq_sf(v, df))]);
        }
    }
    set(&mut b, "df", df);
    set(&mut b, "loglik", ll);
    b.tables.push(Table { id: "tests".into(), title: "Tests of the model".into(), columns: vec!["Test".into(), "Chi-square".into(), "df".into(), "p".into()], rows: rows_f, footnotes: Vec::new() });
    match ph_test(&beta, &t, &e, &x) {
        Some((each, global)) => {
            let mut rows_ph = Vec::new();
            let mut flagged = Vec::new();
            for j in 0..p {
                let pv = chisq_sf(each[j], 1.0);
                set(&mut b, format!("term.{}.ph.chi2", j + 1), each[j]);
                set(&mut b, format!("term.{}.ph.p", j + 1), pv);
                if pv < 0.05 {
                    flagged.push(pr.names[j].clone());
                }
                rows_ph.push(vec![text(&pr.names[j]), num(each[j], 3), num(1.0, 0), common::p(pv)]);
            }
            let gp = chisq_sf(global, df);
            set(&mut b, "ph.chi2", global);
            set(&mut b, "ph.p", gp);
            rows_ph.push(vec![text("Global"), num(global, 3), num(df, 0), common::p(gp)]);
            b.tables.push(Table { id: "ph".into(), title: "Test of proportional hazards".into(), columns: vec!["Predictor".into(), "Chi-square".into(), "df".into(), "p".into()], rows: rows_ph, footnotes: vec!["Score tests for each predictor's effect changing with time (times the Kaplan-Meier curve), as R's cox.zph. A small p value suggests the hazard ratio is not the same at every time.".into()] });
            let (state, message) = if flagged.is_empty() && gp >= 0.05 {
                (DiagnosticState::NoConcernDetected, format!("No predictor's effect changed detectably with time (global χ²({}) = {}, p {}).", apa::plain(df), apa::num(global, 2), apa::p_clause(gp)))
            } else {
                (DiagnosticState::ReviewNeeded, format!("The hazard ratio may change with time{} (global χ²({}) = {}, p {}). Look at the Kaplan-Meier curves by group, model the effect as changing with time, or stratify by that variable.", if flagged.is_empty() { String::new() } else { format!(" for {}", apa::series(&flagged)) }, apa::plain(df), apa::num(global, 2), apa::p_clause(gp)))
            };
            b.diagnostics.push(Diagnostic { id: "ph".into(), title: "Proportional hazards".into(), state, message });
        }
        None => b.diagnostics.push(not_assessed("ph", "Proportional hazards", "The test of proportional hazards could not be computed (its information matrix is singular). Compare Kaplan-Meier curves by group: curves that cross suggest the assumption fails.")),
    }
    Ok(b)
}

// ---------------------------------------------------------------- ROC

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RocSpec {
    /// Test variables (higher values should point to the positive state).
    pub variables: Vec<String>,
    pub state: String,
    /// The state variable's code for the positive state.
    pub positive: f64,
    #[serde(default = "yes")]
    pub plot: bool,
    #[serde(default = "default_level")]
    pub level: f64,
}

pub fn roc(ds: &Dataset, spec: &RocSpec) -> Result<ResultBundle> {
    if spec.variables.is_empty() {
        return Err(Error::Invalid("Choose at least one test variable.".into()));
    }
    check_level(spec.level)?;
    let state = numeric(ds, &spec.state)?;
    let s_label = ds.variable(&spec.state)?.display_name().to_string();
    let pos_label = ds.variable(&spec.state)?.value_text(spec.positive);
    let lv = level_text(spec.level);
    let note = format!("ROC analysis of each test variable against {s_label}, with {pos_label} as the positive state and higher test values taken to point to it. The area under the curve has DeLong's standard error and {lv} interval (as R's pROC); the test of AUC = 0.5 uses that standard error. The best cutoff maximizes Youden's J (sensitivity + specificity − 1). Cases were used when the state and that test variable were valid. Computed by PrismStatistics.");
    let mut tally = Tally::default();
    let total = state.len();
    let mut b = common::bundle(ROC, METHOD_VERSION, format!("ROC Analysis: {s_label}"), serde_json::to_value(spec).expect("a spec always serializes"), CaseAccountingShim::all(total), note);
    set_text(&mut b, "state.label", s_label.clone());
    set_text(&mut b, "positive.label", pos_label.clone());
    set(&mut b, "level", spec.level);
    let z = norm_quantile(1.0 - (1.0 - spec.level) / 2.0);
    let mut rows = Vec::new();
    let mut curves = Vec::new();
    let mut analyzed = 0;
    let mut below_half: Vec<String> = Vec::new();
    let mut smallest = usize::MAX;
    for (k, v) in spec.variables.iter().enumerate() {
        let lab = ds.variable(v)?.display_name().to_string();
        let xs = numeric(ds, v)?;
        let (mut pos, mut neg) = (Vec::new(), Vec::new());
        for (s, x) in state.iter().zip(&xs) {
            if tally.check(s, &spec.state) || tally.check(x, v) {
                continue;
            }
            if s.value() == Some(spec.positive) { pos.push(x.value().expect("checked")) } else { neg.push(x.value().expect("checked")) }
        }
        analyzed = analyzed.max(pos.len() + neg.len());
        let key = format!("var.{}", k + 1);
        set_text(&mut b, format!("{key}.label"), lab.clone());
        set(&mut b, format!("{key}.n.pos"), pos.len() as f64);
        set(&mut b, format!("{key}.n.neg"), neg.len() as f64);
        let Some((auc, se)) = super::logistic::delong(&pos, &neg) else {
            rows.push(vec![text(&lab), Cell::Empty, Cell::Empty, Cell::Empty, Cell::Empty, Cell::Empty, Cell::Empty, Cell::Empty, Cell::Empty, Cell::Empty, Cell::Empty]);
            continue;
        };
        let (lo, hi) = ((auc - z * se).max(0.0), (auc + z * se).min(1.0));
        let pv = norm_two_sided((auc - 0.5) / se);
        // Youden's J over the cutoffs: positive when the value is at least the cutoff.
        let mut cuts: Vec<f64> = pos.iter().chain(&neg).copied().collect();
        cuts.sort_by(f64::total_cmp);
        cuts.dedup();
        let mut best = (f64::NEG_INFINITY, 0.0, 0.0, 0.0);
        let mut pts = vec![(0.0, 0.0)];
        for w in cuts.windows(2).map(|w| (w[0] + w[1]) / 2.0).chain(std::iter::once(cuts[0] - 1.0)) {
            let sens = pos.iter().filter(|x| **x >= w).count() as f64 / pos.len() as f64;
            let spec_ = neg.iter().filter(|x| **x < w).count() as f64 / neg.len() as f64;
            pts.push((1.0 - spec_, sens));
            if sens + spec_ - 1.0 > best.0 + 1e-12 {
                best = (sens + spec_ - 1.0, w, sens, spec_);
            }
        }
        pts.push((1.0, 1.0));
        pts.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        // Predictive values at the best cutoff, with the sample's share of positive cases as the prevalence.
        let prev = pos.len() as f64 / (pos.len() + neg.len()) as f64;
        let ppv = best.2 * prev / (best.2 * prev + (1.0 - best.3) * (1.0 - prev));
        let npv = best.3 * (1.0 - prev) / (best.3 * (1.0 - prev) + (1.0 - best.2) * prev);
        for (f, val) in [("auc", auc), ("se", se), ("lower", lo), ("upper", hi), ("p", pv), ("youden", best.0), ("cutoff", best.1), ("sens", best.2), ("spec", best.3), ("ppv", ppv), ("npv", npv)] {
            set(&mut b, format!("{key}.{f}"), val);
        }
        rows.push(vec![text(&lab), num(auc, 3), num(se, 3), num(lo, 3), num(hi, 3), p(pv), num(best.1, 3), num(best.2, 3), num(best.3, 3), num(ppv, 3), num(npv, 3)]);
        if auc < 0.5 {
            below_half.push(lab.clone());
        }
        smallest = smallest.min(pos.len().min(neg.len()));
        curves.push((lab, pts));
    }
    b.cases = tally.accounting(total, analyzed);
    b.tables.push(Table {
        id: "auc".into(),
        title: "Area under the curve".into(),
        columns: vec!["Test variable".into(), "AUC".into(), "SE".into(), format!("{lv} CI lower"), format!("{lv} CI upper"), "p (AUC = 0.5)".into(), "Best cutoff".into(), "Sensitivity".into(), "Specificity".into(), "PPV".into(), "NPV".into()],
        rows,
        footnotes: vec![
            format!("A case counts as positive for {pos_label} when its value is at or above the cutoff. The best cutoff maximizes Youden's J; it lies halfway between two observed values, as R's pROC reports it."),
            "PPV and NPV: the positive and negative predictive values at the best cutoff, at the sample's share of positive cases; at another prevalence they differ.".into(),
        ],
    });
    // Two or more test variables: DeLong's test of each pair's difference in AUC, on the cases valid on both (PS-189).
    if spec.variables.len() > 1 {
        let cols: Vec<Vec<common::Slot<f64>>> = spec.variables.iter().map(|v| numeric(ds, v)).collect::<Result<_>>()?;
        let labels: Vec<String> = spec.variables.iter().map(|v| ds.variable(v).map(|x| x.display_name().to_string())).collect::<Result<_>>()?;
        let mut crow = Vec::new();
        let mut k = 0;
        for i in 0..cols.len() {
            for j in i + 1..cols.len() {
                let (mut pos, mut neg): (Vec<(f64, f64)>, Vec<(f64, f64)>) = (Vec::new(), Vec::new());
                for r in 0..state.len() {
                    let (Some(st), Some(a), Some(c)) = (state[r].value(), cols[i][r].value(), cols[j][r].value()) else { continue };
                    if st == spec.positive { pos.push((a, c)) } else { neg.push((a, c)) }
                }
                let Some(d) = delong_paired(&pos, &neg) else { continue };
                k += 1;
                let key = format!("compare.{k}");
                let pv = norm_two_sided(d.z);
                for (f, v) in [("auc1", d.auc1), ("auc2", d.auc2), ("diff", d.auc1 - d.auc2), ("se", d.se), ("z", d.z), ("p", pv), ("n", (pos.len() + neg.len()) as f64)] {
                    set(&mut b, format!("{key}.{f}"), v);
                }
                set_text(&mut b, format!("{key}.label"), format!("{} vs {}", labels[i], labels[j]));
                crow.push(vec![text(&labels[i]), text(&labels[j]), count(pos.len() + neg.len()), num(d.auc1, 3), num(d.auc2, 3), num(d.auc1 - d.auc2, 3), num(d.se, 3), num(d.z, 2), p(pv)]);
            }
        }
        if !crow.is_empty() {
            set(&mut b, "compare.count", k as f64);
            b.tables.push(Table {
                id: "compare".into(),
                title: "Comparison of AUCs (DeLong)".into(),
                columns: vec!["Test (I)".into(), "Test (J)".into(), "N".into(), "AUC (I)".into(), "AUC (J)".into(), "Difference (I − J)".into(), "SE".into(), "z".into(), "p".into()],
                rows: crow,
                footnotes: vec![format!("DeLong, DeLong and Clarke-Pearson's test for two correlated AUCs (as R's pROC::roc.test, paired), on the cases valid on both variables, so an AUC here can differ from the one above.{}", if k > 1 { format!(" The {k} p values are not adjusted for the number of comparisons.") } else { String::new() })],
            });
        }
    }
    if !below_half.is_empty() {
        b.diagnostics.push(Diagnostic { id: "direction".into(), title: "Direction".into(), state: DiagnosticState::ReviewNeeded, message: format!("The AUC of {} is below .5: higher values point away from {pos_label}, not toward it. Reverse the variable (or read 1 − AUC) if lower values were meant to signal the positive state.", apa::series(&below_half)) });
    } else if smallest != usize::MAX {
        b.diagnostics.push(Diagnostic { id: "direction".into(), title: "Direction".into(), state: DiagnosticState::NoConcernDetected, message: format!("Every AUC is at least .5: higher values point toward {pos_label}.") });
    }
    if smallest != usize::MAX {
        b.diagnostics.push(size_diagnostic(smallest, format!("The smaller state has {smallest} cases")));
    }
    if spec.plot && !curves.is_empty() {
        let alt = format!("ROC curves for predicting {pos_label} on {s_label}, with the diagonal of chance.");
        let mut all = curves.clone();
        all.push(("Chance".to_string(), vec![(0.0, 0.0), (1.0, 1.0)]));
        b.charts.push(Chart { id: "roc".into(), title: "ROC curves".into(), alt: alt.clone(), svg: chart::curves_in(&[(0.0, 0.0), (1.0, 1.0)], &all, "1 − specificity", "Sensitivity", &alt) });
    }
    Ok(b)
}

/// Two AUCs on the same cases and DeLong's test of their difference.
pub struct PairedAuc {
    pub auc1: f64,
    pub auc2: f64,
    pub se: f64,
    pub z: f64,
}

/// DeLong's covariance of two AUCs measured on the same cases (DeLong, DeLong and Clarke-Pearson, 1988): the
/// structural components of each test, their sample covariances among the positive and the negative cases.
pub fn delong_paired(pos: &[(f64, f64)], neg: &[(f64, f64)]) -> Option<PairedAuc> {
    let (m, n) = (pos.len(), neg.len());
    if m < 2 || n < 2 {
        return None;
    }
    let psi = |x: f64, y: f64| if x > y { 1.0 } else if x == y { 0.5 } else { 0.0 };
    let comp = |t: usize| -> (Vec<f64>, Vec<f64>) {
        let g = |p: &(f64, f64)| if t == 0 { p.0 } else { p.1 };
        let v10 = pos.iter().map(|x| neg.iter().map(|y| psi(g(x), g(y))).sum::<f64>() / n as f64).collect();
        let v01 = neg.iter().map(|y| pos.iter().map(|x| psi(g(x), g(y))).sum::<f64>() / m as f64).collect();
        (v10, v01)
    };
    let ((a10, a01), (b10, b01)) = (comp(0), comp(1));
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
    let cov = |u: &[f64], v: &[f64]| { let (mu, mv) = (mean(u), mean(v)); u.iter().zip(v).map(|(a, b)| (a - mu) * (b - mv)).sum::<f64>() / (u.len() - 1) as f64 };
    let (auc1, auc2) = (mean(&a10), mean(&b10));
    let var = (cov(&a10, &a10) + cov(&b10, &b10) - 2.0 * cov(&a10, &b10)) / m as f64 + (cov(&a01, &a01) + cov(&b01, &b01) - 2.0 * cov(&a01, &b01)) / n as f64;
    if !(var > 0.0) {
        return None;
    }
    let se = var.sqrt();
    Some(PairedAuc { auc1, auc2, se, z: (auc1 - auc2) / se })
}

/// A placeholder accounting, replaced once the cases are counted.
struct CaseAccountingShim;
impl CaseAccountingShim {
    fn all(total: usize) -> crate::result::CaseAccounting {
        crate::result::CaseAccounting { by_variable: false, total, analyzed: total, excluded: Vec::new() }
    }
}
