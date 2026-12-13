//! Survey design (checklist B13): estimates that account for sampling weights, strata and clusters, as R's survey
//! package computes them.
//!
//! * Survey estimates (`survey.estimates`): weighted means, totals, and the proportions of a categorical variable's
//!   categories.
//! * Survey regression (`survey.regression`): linear regression by weighted least squares, or logistic regression by
//!   weighted maximum likelihood, with design-based standard errors (as svyglm, with quasibinomial for logistic), the
//!   overall Wald F test of the predictors (as regTermTest) and, for a linear model, the weighted R².
//!
//! Variances are by linearization with the "ultimate cluster" estimator: each estimate's influence values are summed
//! within each cluster (PSU), and the PSU totals vary around their stratum mean, V = Σₕ nₕ/(nₕ−1) Σᵢ (zₕᵢ − z̄ₕ)². With no
//! clusters each case is its own PSU; with no strata there is one stratum. Without a finite population correction the
//! first stage is treated as sampled with replacement. With one (DAT-13), it was sampled without replacement: each
//! stratum's term is multiplied by (1 − f), f the share of the stratum's PSUs sampled, from the `fpc` variable as a
//! population size (more than 1: f = PSUs sampled / PSUs in the population) or as the sampling fraction (1 or less), as
//! R's svydesign takes it. Tests use the design's degrees of freedom: PSUs minus strata.

use prismqda_stats::dist::{f_sf, norm_quantile, t_quantile, t_two_sided};
use serde::{Deserialize, Serialize};

use super::common::{self, *};
use super::linalg::{invert, Mat};
use super::regression::{self, Factor};
use crate::apa;
use crate::error::{Error, Result};
use crate::model::{Column, Dataset};
use crate::result::{Diagnostic, DiagnosticState, ResultBundle, Table};

pub const ESTIMATES: &str = "survey.estimates";
pub const REGRESSION: &str = "survey.regression";
pub const METHOD_VERSION: u32 = 3;

fn default_level() -> f64 {
    0.95
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Design {
    pub weight: String,
    #[serde(default)]
    pub strata: Option<String>,
    #[serde(default)]
    pub cluster: Option<String>,
    /// Finite population correction: the population size of each stratum in PSUs, or the sampling fraction, constant
    /// within a stratum. None: the first stage was sampled with replacement.
    #[serde(default)]
    pub fpc: Option<String>,
}

/// Each case's weight, stratum and PSU (as category indices), for the cases with them valid.
struct DesignRows {
    rows: Vec<usize>,
    w: Vec<f64>,
    stratum: Vec<usize>,
    psu: Vec<usize>,
    n_strata: usize,
    n_psu: usize,
    /// Each case's finite population correction value, when the design has one.
    fpc: Option<Vec<f64>>,
}

fn design_rows(ds: &Dataset, d: &Design, tally: &mut Tally, candidates: &[usize]) -> Result<DesignRows> {
    let wc = numeric(ds, &d.weight)?;
    // A survey has hundreds of PSUs, and may have many strata: no limit on how many (PS-166).
    let st = d.strata.as_ref().map(|s| clusters(ds, s)).transpose()?;
    let cl = d.cluster.as_ref().map(|c| clusters(ds, c)).transpose()?;
    let fc = d.fpc.as_ref().map(|f| numeric(ds, f)).transpose()?;
    let mut fpc = Vec::new();
    let (mut rows, mut w, mut stratum, mut psu_raw) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for &r in candidates {
        if tally.check(&wc[r], &d.weight) {
            continue;
        }
        let wv = wc[r].value().expect("checked");
        if wv <= 0.0 {
            tally.add(format!("{} zero or below", d.weight));
            continue;
        }
        let s = match &st {
            Some((slots, _)) => {
                if tally.check(&slots[r], d.strata.as_deref().unwrap_or_default()) {
                    continue;
                }
                slots[r].value().expect("checked")
            }
            None => 0,
        };
        let c = match &cl {
            Some((slots, _)) => {
                if tally.check(&slots[r], d.cluster.as_deref().unwrap_or_default()) {
                    continue;
                }
                Some(slots[r].value().expect("checked"))
            }
            None => None,
        };
        if let Some(f) = &fc {
            if tally.check(&f[r], d.fpc.as_deref().unwrap_or_default()) {
                continue;
            }
            let v = f[r].value().expect("checked");
            if v <= 0.0 {
                return Err(Error::Invalid(format!("The finite population correction must be a population size or a sampling fraction above 0; case {} has {}.", r + 1, apa::num(v, 3))));
            }
            fpc.push(v);
        }
        rows.push(r);
        w.push(wv);
        stratum.push(s);
        psu_raw.push(c.unwrap_or(rows.len() - 1 + 1_000_000));
    }
    // PSUs are nested in strata: a PSU is the pair (stratum, cluster).
    let mut keys: Vec<(usize, usize)> = stratum.iter().copied().zip(psu_raw.iter().copied()).collect();
    let mut uniq = keys.clone();
    uniq.sort_unstable();
    uniq.dedup();
    let psu: Vec<usize> = keys.iter_mut().map(|k| uniq.binary_search(k).expect("present")).collect();
    let mut strata_used = stratum.clone();
    strata_used.sort_unstable();
    strata_used.dedup();
    // The correction is the stratum's: the same for every case in it.
    if fc.is_some() {
        for s in &strata_used {
            let vals: Vec<f64> = (0..rows.len()).filter(|&i| stratum[i] == *s).map(|i| fpc[i]).collect();
            if vals.iter().any(|v| (v - vals[0]).abs() > 1e-9 * vals[0].abs().max(1.0)) {
                return Err(Error::Invalid("The finite population correction must be the same for every case in a stratum.".into()));
            }
        }
    }
    Ok(DesignRows { n_strata: strata_used.len(), n_psu: uniq.len(), rows, w, stratum, psu, fpc: fc.map(|_| fpc) })
}

/// The ultimate-cluster covariance of estimators with influence values `z` (cases × parameters).
fn ultimate_cluster(z: &[Vec<f64>], d: &DesignRows) -> Option<Mat> {
    let k = z[0].len();
    // PSU totals and each PSU's stratum.
    let mut tot = vec![vec![0.0; k]; d.n_psu];
    let mut psu_stratum = vec![0usize; d.n_psu];
    let mut psu_fpc = vec![None; d.n_psu];
    for (i, zi) in z.iter().enumerate() {
        for (a, v) in zi.iter().enumerate() {
            tot[d.psu[i]][a] += v;
        }
        psu_stratum[d.psu[i]] = d.stratum[i];
        psu_fpc[d.psu[i]] = d.fpc.as_ref().map(|f| f[i]);
    }
    let mut strata: Vec<usize> = psu_stratum.clone();
    strata.sort_unstable();
    strata.dedup();
    let mut v = vec![vec![0.0; k]; k];
    for s in strata {
        let members: Vec<usize> = (0..d.n_psu).filter(|&p| psu_stratum[p] == s).collect();
        let nh = members.len() as f64;
        if nh < 2.0 {
            return None;
        }
        let mean: Vec<f64> = (0..k).map(|a| members.iter().map(|&p| tot[p][a]).sum::<f64>() / nh).collect();
        // Without replacement: (1 - f), f = PSUs sampled / PSUs in the stratum's population, or the fraction given.
        let keep = match psu_fpc[members[0]] {
            Some(n) if n > 1.0 => 1.0 - nh / n,
            Some(f) => 1.0 - f,
            None => 1.0,
        };
        for &p in &members {
            for a in 0..k {
                for c in 0..k {
                    v[a][c] += keep * nh / (nh - 1.0) * (tot[p][a] - mean[a]) * (tot[p][c] - mean[c]);
                }
            }
        }
    }
    Some(v)
}

/// The design's checks (PS-198): the degrees of freedom its PSUs leave for the variance, and what unequal weights
/// cost in precision (Kish's design effect of weighting, n Σw² / (Σw)², and the effective sample size it implies).
fn design_checks(b: &mut ResultBundle, dr: &DesignRows) {
    let df = dr.n_psu as f64 - dr.n_strata as f64;
    let said = format!("{} PSUs in {} strat{} leave {} degrees of freedom for the standard errors", dr.n_psu, dr.n_strata, if dr.n_strata == 1 { "um" } else { "a" }, apa::num(df, 0));
    b.diagnostics.push(if df < 20.0 {
        Diagnostic { id: "design_df".into(), title: "Design degrees of freedom".into(), state: DiagnosticState::ReviewNeeded, message: format!("{said}. With fewer than 20 the variance estimate is itself imprecise, and intervals from the normal distribution are too narrow.") }
    } else {
        Diagnostic { id: "design_df".into(), title: "Design degrees of freedom".into(), state: DiagnosticState::NoConcernDetected, message: format!("{said}.") }
    });
    let n = dr.w.len() as f64;
    let sw: f64 = dr.w.iter().sum();
    let sw2: f64 = dr.w.iter().map(|w| w * w).sum();
    if n > 0.0 && sw > 0.0 {
        let deff = n * sw2 / (sw * sw);
        set(b, "deff.weights", deff);
        set(b, "n.effective", n / deff);
        let said = format!("Unequal weights give a design effect of {} (Kish's n Σw² / (Σw)²): the {} cases carry about as much information as {} equally weighted ones. Clustering adds its own design effect on top", apa::num(deff, 2), n as usize, apa::num(n / deff, 0));
        b.diagnostics.push(if deff > 2.0 {
            Diagnostic { id: "weights".into(), title: "Weights".into(), state: DiagnosticState::ReviewNeeded, message: format!("{said}. Weights this uneven cost more than half the sample's precision; check for extreme weights, or trim them.") }
        } else {
            Diagnostic { id: "weights".into(), title: "Weights".into(), state: DiagnosticState::NoConcernDetected, message: format!("{said}.") }
        });
    }
}

fn describe_design(ds: &Dataset, d: &Design, dr: &DesignRows) -> Result<String> {
    Ok(format!(
        "Weights: {}{}{}{}; {} PSUs in {} strat{} (design df = {}).",
        ds.variable(&d.weight)?.display_name(),
        d.strata.as_ref().map(|s| ds.variable(s).map(|v| format!("; strata: {}", v.display_name()))).transpose()?.unwrap_or_default(),
        d.cluster.as_ref().map(|c| ds.variable(c).map(|v| format!("; clusters (PSUs): {}", v.display_name()))).transpose()?.unwrap_or_default(),
        d.fpc.as_ref().map(|f| ds.variable(f).map(|v| format!("; sampled without replacement at the first stage, finite population correction from {}", v.display_name()))).transpose()?.unwrap_or_default(),
        dr.n_psu,
        dr.n_strata,
        if dr.n_strata == 1 { "um" } else { "a" },
        dr.n_psu - dr.n_strata
    ))
}

const LONELY: &str = "A stratum has only one PSU, so its variance can't be estimated (R's survey package stops here too). Merge it with a similar stratum.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Statistic {
    #[default]
    Mean,
    Total,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EstimatesSpec {
    pub variables: Vec<String>,
    #[serde(flatten)]
    pub design: Design,
    #[serde(default)]
    pub statistic: Statistic,
    #[serde(default = "default_level")]
    pub level: f64,
}

pub fn estimates(ds: &Dataset, spec: &EstimatesSpec) -> Result<ResultBundle> {
    if spec.variables.is_empty() {
        return Err(Error::Invalid("Choose at least one variable.".into()));
    }
    check_level(spec.level)?;
    let total = ds.n_rows();
    let mut tally = Tally::default();
    let all: Vec<usize> = (0..total).collect();
    let dr = design_rows(ds, &spec.design, &mut tally, &all)?;
    let lv = level_text(spec.level);
    let what = if spec.statistic == Statistic::Mean { "means (and proportions)" } else { "totals" };
    let design_text = describe_design(ds, &spec.design, &dr)?;
    let note = format!("Design-based {what} with linearization standard errors (ultimate-cluster variance, {} at the first stage), as R's survey package; {lv} intervals use the normal distribution, as its confint. {design_text} Each variable uses the cases where it is valid. Computed by PrismStatistics.", if spec.design.fpc.is_some() { "without replacement" } else { "with replacement" });
    let mut b = common::bundle(ESTIMATES, METHOD_VERSION, format!("Survey Estimates: {}", spec.variables.join(", ")), serde_json::to_value(spec).expect("a spec always serializes"), tally.accounting(total, dr.rows.len()), note);
    set(&mut b, "level", spec.level);
    set(&mut b, "psu", dr.n_psu as f64);
    set(&mut b, "strata", dr.n_strata as f64);
    design_checks(&mut b, &dr);
    let z = norm_quantile(1.0 - (1.0 - spec.level) / 2.0);
    let mut rows = Vec::new();
    let mut k = 0;
    for name in &spec.variables {
        let var = ds.variable(name)?;
        let lab = var.display_name().to_string();
        let i = ds.find(name).expect("found");
        // Indicators for each category of a categorical variable; the value itself otherwise.
        let numeric_var = matches!(ds.columns[i], Column::Numeric(_)) && var.value_labels.is_empty();
        let (cols, names): (Vec<Vec<Option<f64>>>, Vec<String>) = if numeric_var {
            let c = numeric(ds, name)?;
            (vec![dr.rows.iter().map(|&r| c[r].value()).collect()], vec![lab.clone()])
        } else {
            let (slots, levels) = categories(ds, name)?;
            let cols = (0..levels.len()).map(|l| dr.rows.iter().map(|&r| slots[r].value().map(|v| if v == l { 1.0 } else { 0.0 })).collect()).collect();
            (cols, levels.iter().map(|l| format!("{lab}: {}", l.label)).collect())
        };
        // Cases where this variable is valid; a mean's influence is zero elsewhere (as survey's na.rm subsetting).
        let valid: Vec<bool> = cols[0].iter().map(Option::is_some).collect();
        let sw: f64 = dr.w.iter().zip(&valid).filter(|(_, v)| **v).map(|(w, _)| w).sum();
        for (col, nm) in cols.iter().zip(&names) {
            let y: Vec<f64> = col.iter().map(|v| v.unwrap_or(0.0)).collect();
            let est = if spec.statistic == Statistic::Mean {
                dr.w.iter().zip(&y).zip(&valid).filter(|(_, v)| **v).map(|((w, yv), _)| w * yv).sum::<f64>() / sw
            } else {
                dr.w.iter().zip(&y).zip(&valid).filter(|(_, v)| **v).map(|((w, yv), _)| w * yv).sum::<f64>()
            };
            let infl: Vec<Vec<f64>> = (0..dr.rows.len())
                .map(|i| vec![if !valid[i] { 0.0 } else if spec.statistic == Statistic::Mean { dr.w[i] * (y[i] - est) / sw } else { dr.w[i] * y[i] }])
                .collect();
            let Some(v) = ultimate_cluster(&infl, &dr) else {
                fail(&mut b, LONELY);
                return Ok(b);
            };
            let se = v[0][0].sqrt();
            // The design effect (PS-166): the variance against a simple random sample's of the same size, without
            // replacement from a population of Σw, as survey's deff = TRUE: s² = Σw(y − ȳ)²/Σw · n/(n − 1).
            let nv = valid.iter().filter(|v| **v).count() as f64;
            let ybar = dr.w.iter().zip(&y).zip(&valid).filter(|(_, v)| **v).map(|((w, yv), _)| w * yv).sum::<f64>() / sw;
            let s2 = dr.w.iter().zip(&y).zip(&valid).filter(|(_, v)| **v).map(|((w, yv), _)| w * (yv - ybar).powi(2)).sum::<f64>() / sw * nv / (nv - 1.0);
            let srs = (1.0 - nv / sw) * s2 / nv * if spec.statistic == Statistic::Mean { 1.0 } else { sw * sw };
            let deff = if srs > 0.0 && nv > 1.0 { v[0][0] / srs } else { f64::NAN };
            k += 1;
            let key = format!("est.{k}");
            set_text(&mut b, format!("{key}.label"), nm.clone());
            for (f, val) in [("value", est), ("se", se), ("lower", est - z * se), ("upper", est + z * se), ("deff", deff)] {
                set(&mut b, format!("{key}.{f}"), val);
            }
            rows.push(vec![text(nm), num(est, 4), num(se, 4), num(est - z * se, 4), num(est + z * se, 4), if deff.is_finite() { num(deff, 2) } else { text("") }, count(valid.iter().filter(|v| **v).count())]);
        }
    }
    set(&mut b, "count", k as f64);
    b.tables.push(Table {
        id: "estimates".into(),
        title: if spec.statistic == Statistic::Mean { "Weighted means and proportions".into() } else { "Weighted totals".into() },
        columns: vec!["".into(), if spec.statistic == Statistic::Mean { "Estimate".into() } else { "Total".into() }, "SE".into(), format!("{lv} CI lower"), format!("{lv} CI upper"), "Design effect".into(), "Cases".into()],
        rows,
        footnotes: vec![design_text, "The design effect is the estimate's variance under this design divided by its variance in a simple random sample of the same size (as R's survey package with deff = TRUE): it counts weighting, clustering and stratification together. Above 1, the design loses precision; the effective sample size is the cases divided by it.".into()],
    });
    Ok(b)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RegressionSpec {
    pub dependent: String,
    #[serde(default)]
    pub covariates: Vec<String>,
    #[serde(default)]
    pub factors: Vec<Factor>,
    #[serde(flatten)]
    pub design: Design,
    #[serde(default = "default_level")]
    pub level: f64,
    /// Linear (the default) or logistic, for an outcome coded 0 and 1 (PS-166).
    #[serde(default)]
    pub family: Family,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Family {
    #[default]
    Linear,
    Logistic,
}

pub fn regression(ds: &Dataset, spec: &RegressionSpec) -> Result<ResultBundle> {
    check_level(spec.level)?;
    let reg = regression::Spec { dependent: spec.dependent.clone(), covariates: spec.covariates.clone(), factors: spec.factors.clone(), level: spec.level, blocks: Vec::new(), interactions: Vec::new(), center: false, plots: false, robust: None, bayes: false, prior_scale: None, leave_out: Vec::new() };
    let pr = regression::prepare(ds, &reg)?;
    let mut tally = pr.tally;
    let dr = design_rows(ds, &spec.design, &mut tally, &pr.used)?;
    let pos: Vec<usize> = dr.rows.iter().map(|r| pr.used.iter().position(|u| u == r).expect("used")).collect();
    let y: Vec<f64> = pos.iter().map(|&i| pr.y[i]).collect();
    let x: Vec<Vec<f64>> = pos.iter().map(|&i| std::iter::once(1.0).chain(pr.columns.iter().map(|c| c[i])).collect()).collect();
    let n = y.len();
    let p = x.first().map_or(1, Vec::len);
    let lv = level_text(spec.level);
    let design_text = describe_design(ds, &spec.design, &dr)?;
    let df = (dr.n_psu as f64 - dr.n_strata as f64) - p as f64 + 1.0;
    let logistic = spec.family == Family::Logistic;
    if logistic && y.iter().any(|v| *v != 0.0 && *v != 1.0) {
        return Err(Error::Invalid(format!("A logistic survey regression needs an outcome coded 0 and 1; {} has other values.", pr.y_label)));
    }
    let what = if logistic { "logistic regression (weighted maximum likelihood, as svyglm with the quasibinomial family; coefficients are log odds)" } else { "linear regression (weighted least squares)" };
    let note = format!("Survey-weighted {what} with design-based standard errors by linearization, as R's svyglm; t tests and {lv} intervals on the design's residual degrees of freedom ({}). {design_text} Computed by PrismStatistics.", apa::df(df));
    let mut b = common::bundle(REGRESSION, METHOD_VERSION, format!("Survey Regression: {}", pr.y_label), serde_json::to_value(spec).expect("a spec always serializes"), tally.accounting(pr.total, n), note);
    set_text(&mut b, "y.label", pr.y_label.clone());
    set(&mut b, "n", n as f64);
    set(&mut b, "df", df);
    design_checks(&mut b, &dr);
    set(&mut b, "level", spec.level);
    if n <= p || df < 1.0 {
        fail(&mut b, "There are too few cases or PSUs for this many predictors.");
        return Ok(b);
    }
    // Weighted least squares, or for a logistic model iteratively reweighted least squares to the weighted maximum
    // likelihood; `inv` is the inverse of the weighted information and `mu` the fitted values.
    let mut beta = vec![0.0; p];
    let mut inv: Mat = Vec::new();
    let mut mu: Vec<f64> = vec![0.0; n];
    for iteration in 0..100 {
        let eta: Vec<f64> = x.iter().map(|xi| xi.iter().zip(&beta).map(|(a, c)| a * c).sum()).collect();
        mu = if logistic { eta.iter().map(|e| 1.0 / (1.0 + (-e).exp())).collect() } else { eta.clone() };
        let wk: Vec<f64> = (0..n).map(|i| dr.w[i] * if logistic { mu[i] * (1.0 - mu[i]) } else { 1.0 }).collect();
        let mut info = vec![vec![0.0; p]; p];
        let mut score = vec![0.0; p];
        for i in 0..n {
            for a in 0..p {
                score[a] += dr.w[i] * x[i][a] * (y[i] - mu[i]);
                for c in 0..p {
                    info[a][c] += wk[i] * x[i][a] * x[i][c];
                }
            }
        }
        let Some(m) = invert(&info) else {
            fail(&mut b, "The predictors are collinear, or a predictor separates the outcome's two values.");
            return Ok(b);
        };
        let step: Vec<f64> = m.iter().map(|r| r.iter().zip(&score).map(|(a, c)| a * c).sum()).collect();
        inv = m;
        beta.iter_mut().zip(&step).for_each(|(bv, d)| *bv += d);
        if !logistic || step.iter().zip(&beta).all(|(d, bv)| d.abs() <= 1e-10 * (1.0 + bv.abs())) {
            if logistic {
                let eta: Vec<f64> = x.iter().map(|xi| xi.iter().zip(&beta).map(|(a, c)| a * c).sum()).collect();
                mu = eta.iter().map(|e| 1.0 / (1.0 + (-e).exp())).collect();
            } else {
                mu = x.iter().map(|xi| xi.iter().zip(&beta).map(|(a, c)| a * c).sum()).collect();
            }
            break;
        }
        if iteration == 99 || beta.iter().any(|v| !v.is_finite()) {
            fail(&mut b, "The logistic model did not converge: a predictor may separate the outcome's two values.");
            return Ok(b);
        }
    }
    let infl: Vec<Vec<f64>> = (0..n)
        .map(|i| {
            let e = y[i] - mu[i];
            (0..p).map(|a| (0..p).map(|c| inv[a][c] * x[i][c]).sum::<f64>() * dr.w[i] * e).collect()
        })
        .collect();
    let Some(v) = ultimate_cluster(&infl, &dr) else {
        fail(&mut b, LONELY);
        return Ok(b);
    };
    let q = t_quantile(1.0 - (1.0 - spec.level) / 2.0, df);
    let mut rows = Vec::new();
    for j in 0..p {
        let se = v[j][j].sqrt();
        let t = beta[j] / se;
        let pv = t_two_sided(t, df);
        let name = if j == 0 { "(Intercept)".to_string() } else { pr.names[j - 1].clone() };
        let key = if j == 0 { "b0".to_string() } else { format!("term.{j}") };
        if j > 0 {
            set_text(&mut b, format!("{key}.label"), name.clone());
        }
        for (f, val) in [("b", beta[j]), ("se", se), ("t", t), ("p", pv), ("lower", beta[j] - q * se), ("upper", beta[j] + q * se)] {
            set(&mut b, format!("{key}.{f}"), val);
        }
        rows.push(vec![text(name), num(beta[j], 4), num(se, 4), num(t, 3), common::p(pv), num(beta[j] - q * se, 4), num(beta[j] + q * se, 4)]);
    }
    // The overall Wald test of the predictors (as regTermTest's Wald F, on the design's residual df), and for a linear
    // model the weighted R², 1 − Σw e² / Σw (y − ȳ)² (PS-166).
    let mut fit_rows = Vec::new();
    if p > 1 {
        let vb: Mat = (1..p).map(|a| (1..p).map(|c| v[a][c]).collect()).collect();
        if let Some(vi) = invert(&vb) {
            let q = (p - 1) as f64;
            let w2: f64 = (1..p).map(|a| (1..p).map(|c| beta[a] * vi[a - 1][c - 1] * beta[c]).sum::<f64>()).sum();
            let f = w2 / q;
            let fp = f_sf(f, q, df);
            for (k, val) in [("wald.F", f), ("wald.df1", q), ("wald.df2", df), ("wald.p", fp)] {
                set(&mut b, k, val);
            }
            fit_rows.push(vec![text("Wald test of all predictors"), text(format!("F({}, {}) = {}", apa::df(q), apa::df(df), apa::num(f, 2))), common::p(fp)]);
        }
    }
    if !logistic {
        let sw: f64 = dr.w.iter().sum();
        let ybar = dr.w.iter().zip(&y).map(|(w, v)| w * v).sum::<f64>() / sw;
        let sse: f64 = (0..n).map(|i| dr.w[i] * (y[i] - mu[i]).powi(2)).sum();
        let sst: f64 = (0..n).map(|i| dr.w[i] * (y[i] - ybar).powi(2)).sum();
        let r2 = 1.0 - sse / sst;
        set(&mut b, "r2", r2);
        fit_rows.push(vec![text("Weighted R²"), num(r2, 3), text("")]);
    }
    if !fit_rows.is_empty() {
        b.tables.push(Table { id: "fit".into(), title: "Model fit".into(), columns: vec!["".into(), "Value".into(), "p".into()], rows: fit_rows, footnotes: vec!["The Wald test asks whether all the predictors together explain anything, with the design-based covariance of their coefficients (as R's survey::regTermTest). The weighted R² is the share of the weighted variation in the outcome the model accounts for.".into()] });
    }
    b.tables.push(Table { id: "coefficients".into(), title: "Coefficients".into(), columns: vec!["Term".into(), "B".into(), "SE (design-based)".into(), "t".into(), "p".into(), format!("{lv} CI lower"), format!("{lv} CI upper")], rows, footnotes: vec![design_text] });
    Ok(b)
}
