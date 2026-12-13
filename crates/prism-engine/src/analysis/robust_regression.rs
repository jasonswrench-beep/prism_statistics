//! Robust regression by Huber M-estimation (PS-199): the same model as Linear Regression, with cases weighted down
//! when their residual is large, so a few outlying or influential cases can't pull the fit far.
//!
//! As R's MASS::rlm with its defaults: Huber's ψ with k = 1.345, the scale re-estimated at each step as the median
//! absolute residual over 0.6745, started from least squares and iterated by reweighted least squares (here until the
//! residuals change by less than 1e-10 rather than rlm's 1e-4, so the estimates are converged further). Standard errors
//! are Huber's (1981) with his small-sample correction, as summary.rlm gives them: K²·[Σψ²/(n − p)]/(mean ψ′)²·(XᵀX)⁻¹
//! with K = 1 + (p/n)·var(ψ′)/(mean ψ′)². t tests and intervals use n − p degrees of freedom.
use prismqda_stats::dist::{t_quantile, t_two_sided};

use super::common::{self, *};
use super::linalg::invert;
use super::regression::{self, Prepared, Spec};
use crate::error::Result;
use crate::model::Dataset;
use crate::result::{Diagnostic, DiagnosticState, ResultBundle, Table};

pub const METHOD_ID: &str = "regression.robust";
pub const METHOD_VERSION: u32 = 1;
const K: f64 = 1.345;

/// Weighted least squares on the rows of `x` (each with its intercept): the coefficients.
fn wls(x: &[Vec<f64>], y: &[f64], w: &[f64]) -> Option<Vec<f64>> {
    let p = x[0].len();
    let mut xtx = vec![vec![0.0; p]; p];
    let mut xty = vec![0.0; p];
    for ((row, &yi), &wi) in x.iter().zip(y).zip(w) {
        for a in 0..p {
            xty[a] += wi * row[a] * yi;
            for c in 0..p {
                xtx[a][c] += wi * row[a] * row[c];
            }
        }
    }
    let inv = invert(&xtx)?;
    Some((0..p).map(|a| (0..p).map(|c| inv[a][c] * xty[c]).sum()).collect())
}

fn residuals(x: &[Vec<f64>], y: &[f64], b: &[f64]) -> Vec<f64> {
    x.iter().zip(y).map(|(row, yi)| yi - row.iter().zip(b).map(|(a, c)| a * c).sum::<f64>()).collect()
}

fn mad_scale(r: &[f64]) -> f64 {
    let a: Vec<f64> = r.iter().map(|v| v.abs()).collect();
    common::median(&a).unwrap_or(f64::NAN) / 0.6745
}

pub fn run(ds: &Dataset, spec: &Spec) -> Result<ResultBundle> {
    check_level(spec.level)?;
    let Prepared { used, total, tally, y, y_label, columns, names, references, .. } = regression::prepare(ds, spec)?;
    let lv = level_text(spec.level);
    let note = format!(
        "Robust regression by Huber M-estimation (k = 1.345), as R's MASS::rlm: the scale is the median absolute residual over 0.6745, re-estimated at each step of iteratively reweighted least squares started from ordinary least squares. Standard errors are Huber's with his small-sample correction (as summary.rlm); t tests and {lv} confidence intervals use n − p degrees of freedom. {}",
        if references.is_empty() { String::new() } else { format!("Categorical predictors are dummy-coded against a reference category ({}).", references.join("; ")) },
    );
    let mut b = common::bundle(METHOD_ID, METHOD_VERSION, format!("Robust Regression: {y_label}"), serde_json::to_value(spec).expect("a spec always serializes"), tally.accounting(total, used.len()), note);
    set_text(&mut b, "y.label", y_label.clone());
    set(&mut b, "level", spec.level);
    let n = y.len();
    let p = names.len() + 1;
    set(&mut b, "n", n as f64);
    if n <= p + 1 {
        fail(&mut b, format!("There are {n} cases for {p} coefficients; robust regression needs more cases than that."));
        return Ok(b);
    }
    let x: Vec<Vec<f64>> = (0..n).map(|i| std::iter::once(1.0).chain(columns.iter().map(|c| c[i])).collect()).collect();
    let Some(mut coef) = wls(&x, &y, &vec![1.0; n]) else {
        fail(&mut b, "The predictors are (almost) exactly collinear, so the coefficients can't be separated.");
        return Ok(b);
    };
    let mut resid = residuals(&x, &y, &coef);
    let mut scale = mad_scale(&resid);
    let mut iterations = 0;
    let mut converged = false;
    for it in 1..=200 {
        iterations = it;
        scale = mad_scale(&resid);
        if !(scale.is_finite() && scale > 0.0) {
            break;
        }
        let w: Vec<f64> = resid.iter().map(|r| (K / (r / scale).abs()).min(1.0)).collect();
        let Some(c) = wls(&x, &y, &w) else { break };
        let new = residuals(&x, &y, &c);
        let num: f64 = resid.iter().zip(&new).map(|(a, c)| (a - c).powi(2)).sum();
        let den: f64 = resid.iter().map(|a| a * a).sum::<f64>().max(1e-20);
        coef = c;
        resid = new;
        if (num / den).sqrt() <= 1e-10 {
            converged = true;
            break;
        }
    }
    if !(scale.is_finite() && scale > 0.0) {
        fail(&mut b, "Half or more of the cases are fitted exactly, so the residual scale is zero and the robust weights can't be formed.");
        return Ok(b);
    }
    // Huber's standard errors (summary.rlm, method "XtX").
    let u: Vec<f64> = resid.iter().map(|r| r / scale).collect();
    let psi: Vec<f64> = u.iter().map(|v| v.clamp(-K, K)).collect();
    let dpsi: Vec<f64> = u.iter().map(|v| if v.abs() <= K { 1.0 } else { 0.0 }).collect();
    let nf = n as f64;
    let rdf = (n - p) as f64;
    let s2: f64 = psi.iter().map(|v| (v * scale).powi(2)).sum::<f64>() / rdf;
    let mn = dpsi.iter().sum::<f64>() / nf;
    let var_d = dpsi.iter().map(|v| (v - mn).powi(2)).sum::<f64>() / (nf - 1.0);
    if mn <= 0.0 {
        fail(&mut b, "Every case was weighted down, so the standard errors can't be computed.");
        return Ok(b);
    }
    let kappa = 1.0 + p as f64 * var_d / (nf * mn * mn);
    let sd = s2.sqrt() * kappa / mn;
    let xtx: Vec<Vec<f64>> = (0..p).map(|a| (0..p).map(|c| x.iter().map(|r| r[a] * r[c]).sum()).collect()).collect();
    let Some(xi) = invert(&xtx) else {
        fail(&mut b, "The predictors are (almost) exactly collinear, so the coefficients can't be separated.");
        return Ok(b);
    };
    let tq = t_quantile(1.0 - (1.0 - spec.level) / 2.0, rdf);
    let mut rows = Vec::new();
    let labels: Vec<String> = std::iter::once("(Intercept)".to_string()).chain(names.iter().cloned()).collect();
    for (k, label) in labels.iter().enumerate() {
        let se = sd * xi[k][k].sqrt();
        let t = coef[k] / se;
        let pv = t_two_sided(t, rdf);
        let key = format!("coef.{k}");
        set_text(&mut b, format!("{key}.name"), label.clone());
        for (f, v) in [("b", coef[k]), ("se", se), ("t", t), ("p", pv), ("lower", coef[k] - tq * se), ("upper", coef[k] + tq * se)] {
            set(&mut b, format!("{key}.{f}"), v);
        }
        rows.push(vec![text(label.clone()), num(coef[k], 3), num(se, 3), num(t, 2), common::p(pv), num(coef[k] - tq * se, 3), num(coef[k] + tq * se, 3)]);
    }
    let down = u.iter().filter(|v| v.abs() > K).count();
    set(&mut b, "scale", scale);
    set(&mut b, "df", rdf);
    set(&mut b, "downweighted", down as f64);
    set(&mut b, "iterations", iterations as f64);
    b.tables.push(Table {
        id: "coefficients".into(),
        title: "Coefficients".into(),
        columns: vec!["Term".into(), "B".into(), "SE".into(), "t".into(), "p".into(), format!("{lv} CI lower"), format!("{lv} CI upper")],
        rows,
        footnotes: vec![format!("Residual scale {} on {} df. {down} of {n} cases had residuals beyond 1.345 scale units and were weighted down (weight k/|u| below 1).", crate::apa::num(scale, 3), rdf)],
    });
    // The cases weighted down most.
    let mut low: Vec<(usize, f64)> = u.iter().enumerate().map(|(i, v)| (i, (K / v.abs()).min(1.0))).filter(|x| x.1 < 1.0).collect();
    low.sort_by(|a, c| a.1.total_cmp(&c.1));
    if !low.is_empty() {
        let rows: Vec<_> = low.iter().take(10).map(|&(i, w)| vec![count(used[i] + 1), num(resid[i], 3), num(w, 3)]).collect();
        b.tables.push(Table { id: "weights".into(), title: "Cases weighted down most".into(), columns: vec!["Case".into(), "Residual".into(), "Weight".into()], rows, footnotes: vec!["Up to ten cases with the lowest final weights; a case with weight 1 counts fully, as in least squares.".into()] });
    }
    b.diagnostics.push(if converged {
        Diagnostic { id: "convergence".into(), title: "Convergence".into(), state: DiagnosticState::NoConcernDetected, message: format!("The reweighting converged in {iterations} steps.") }
    } else {
        Diagnostic { id: "convergence".into(), title: "Convergence".into(), state: DiagnosticState::ReviewNeeded, message: format!("The reweighting had not converged after {iterations} steps; the estimates may not be final.") }
    });
    Ok(b)
}
