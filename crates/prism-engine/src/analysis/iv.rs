//! Instrumental variables regression (`reg.iv`): two-stage least squares, for a predictor that is endogenous
//! (correlated with the error, through confounding, simultaneity or measurement error) when instruments are available:
//! variables that move the endogenous predictor but affect the outcome only through it.
//!
//! The estimate is b = (X′P_Z X)⁻¹ X′P_Z y, X the intercept, endogenous and exogenous predictors and Z the intercept,
//! exogenous predictors and instruments; residuals use X itself, σ² = e′e / (n − k), and the covariance σ²(X′P_Z X)⁻¹
//! (as R's ivreg). The diagnostics are those ivreg's summary gives:
//! * **Weak instruments**: for each endogenous predictor, the F test of the instruments in its first-stage regression.
//! * **Wu-Hausman**: whether the endogenous predictors really are endogenous, by the F test of their first-stage
//!   residuals added to the ordinary regression.
//! * **Sargan**: when there are more instruments than endogenous predictors, n R² of the 2SLS residuals on Z, a
//!   chi-square on the difference, testing that the instruments are uncorrelated with the error.

use prismqda_stats::dist::{chisq_sf, f_sf, t_quantile, t_two_sided};
use serde::{Deserialize, Serialize};

use super::common::{self, *};
use super::linalg::{invert, Mat};
use crate::apa;
use crate::error::{Error, Result};
use crate::model::Dataset;
use crate::result::{Diagnostic, DiagnosticState, ResultBundle, Table};

pub const METHOD_ID: &str = "reg.iv";
pub const METHOD_VERSION: u32 = 1;

fn d_level() -> f64 {
    0.95
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spec {
    pub dependent: String,
    /// Predictors correlated with the error.
    pub endogenous: Vec<String>,
    /// Predictors taken as uncorrelated with the error (they are their own instruments).
    #[serde(default)]
    pub exogenous: Vec<String>,
    /// The excluded instruments.
    pub instruments: Vec<String>,
    #[serde(default = "d_level")]
    pub level: f64,
}

fn rows_of(cols: &[&Vec<f64>], n: usize) -> Mat {
    (0..n).map(|i| std::iter::once(1.0).chain(cols.iter().map(|c| c[i])).collect()).collect()
}

fn xtx(a: &Mat, b: &Mat) -> Mat {
    let (p, q) = (a[0].len(), b[0].len());
    (0..p).map(|r| (0..q).map(|c| a.iter().zip(b).map(|(x, y)| x[r] * y[c]).sum()).collect()).collect()
}

fn mv(m: &Mat, v: &[f64]) -> Vec<f64> {
    m.iter().map(|r| r.iter().zip(v).map(|(a, b)| a * b).sum()).collect()
}

/// OLS of y on the design rows: coefficients and the residual sum of squares.
fn ols(y: &[f64], x: &Mat) -> Option<(Vec<f64>, f64)> {
    let inv = invert(&xtx(x, x))?;
    let xty: Vec<f64> = (0..x[0].len()).map(|j| x.iter().zip(y).map(|(r, v)| r[j] * v).sum()).collect();
    let b = mv(&inv, &xty);
    let rss = x.iter().zip(y).map(|(r, v)| (v - r.iter().zip(&b).map(|(a, c)| a * c).sum::<f64>()).powi(2)).sum();
    Some((b, rss))
}

pub fn run(ds: &Dataset, spec: &Spec) -> Result<ResultBundle> {
    check_level(spec.level)?;
    if spec.endogenous.is_empty() || spec.instruments.is_empty() {
        return Err(Error::Invalid("Give at least one endogenous predictor and at least one instrument.".into()));
    }
    if spec.instruments.len() < spec.endogenous.len() {
        return Err(Error::Invalid(format!("The model needs at least as many instruments as endogenous predictors: {} for {}.", spec.instruments.len(), spec.endogenous.len())));
    }
    let names: Vec<&String> = std::iter::once(&spec.dependent).chain(&spec.endogenous).chain(&spec.exogenous).chain(&spec.instruments).collect();
    for (i, a) in names.iter().enumerate() {
        if names[..i].iter().any(|b| ds.find(a) == ds.find(b)) {
            return Err(Error::Invalid(format!("{a} is used in more than one role.")));
        }
    }
    let cells: Vec<Vec<Slot<f64>>> = names.iter().map(|n| numeric(ds, n)).collect::<Result<_>>()?;
    let total = cells[0].len();
    let mut tally = Tally::default();
    let rows: Vec<usize> = (0..total).filter(|&r| !names.iter().zip(&cells).any(|(n, c)| tally.check(&c[r], n))).collect();
    let n = rows.len();
    let col = |k: usize| -> Vec<f64> { rows.iter().map(|&r| cells[k][r].value().expect("checked")).collect() };
    let y = col(0);
    let (ne, nx, nz) = (spec.endogenous.len(), spec.exogenous.len(), spec.instruments.len());
    let endo: Vec<Vec<f64>> = (1..=ne).map(col).collect();
    let exo: Vec<Vec<f64>> = (ne + 1..=ne + nx).map(col).collect();
    let inst: Vec<Vec<f64>> = (ne + nx + 1..=ne + nx + nz).map(col).collect();
    let label = |s: &String| ds.variable(s).map(|v| v.display_name().to_string());
    let y_label = label(&spec.dependent)?;
    let lv = level_text(spec.level);
    let note = format!("Instrumental variables regression by two-stage least squares (as R's ivreg), with {lv} intervals on the residual df. {} instrumented by {}{}. Diagnostics: the first-stage F test of the instruments, the Wu-Hausman test and, when over-identified, the Sargan test. Cases were used when every variable had a valid value. Computed by PrismStatistics.", apa::series(&spec.endogenous.iter().map(label).collect::<Result<Vec<_>>>()?), apa::series(&spec.instruments.iter().map(label).collect::<Result<Vec<_>>>()?), if nx > 0 { format!(", with {} as exogenous predictors", apa::series(&spec.exogenous.iter().map(label).collect::<Result<Vec<_>>>()?)) } else { String::new() });
    let mut b = common::bundle(METHOD_ID, METHOD_VERSION, format!("Instrumental Variables Regression: {y_label}"), serde_json::to_value(spec).expect("a spec always serializes"), tally.accounting(total, n), note);
    set_text(&mut b, "y.label", y_label.clone());
    set(&mut b, "n", n as f64);
    set(&mut b, "level", spec.level);
    let x = rows_of(&endo.iter().chain(&exo).collect::<Vec<_>>(), n);
    let z = rows_of(&exo.iter().chain(&inst).collect::<Vec<_>>(), n);
    let k = x[0].len();
    if n <= z[0].len() || n <= k {
        fail(&mut b, format!("There are {n} cases for {} instruments and predictors; the model needs more.", z[0].len()));
        return Ok(b);
    }
    // Projection of X on Z: X̂ = Z (Z′Z)⁻¹ Z′X.
    let Some(zz_inv) = invert(&xtx(&z, &z)) else {
        fail(&mut b, "The instruments and exogenous predictors are collinear.");
        return Ok(b);
    };
    let zx = xtx(&z, &x);
    let coef: Mat = (0..z[0].len()).map(|r| (0..k).map(|c| (0..z[0].len()).map(|m| zz_inv[r][m] * zx[m][c]).sum()).collect()).collect();
    let xhat: Mat = z.iter().map(|zr| (0..k).map(|c| zr.iter().zip(&coef).map(|(a, row)| a * row[c]).sum()).collect()).collect();
    let Some(a_inv) = invert(&xtx(&xhat, &x)) else {
        fail(&mut b, "The model can't be identified: the instruments don't move the endogenous predictors apart from the exogenous ones.");
        return Ok(b);
    };
    let xhy: Vec<f64> = (0..k).map(|j| xhat.iter().zip(&y).map(|(r, v)| r[j] * v).sum()).collect();
    let beta = mv(&a_inv, &xhy);
    let resid: Vec<f64> = x.iter().zip(&y).map(|(r, v)| v - r.iter().zip(&beta).map(|(a, c)| a * c).sum::<f64>()).collect();
    let rss: f64 = resid.iter().map(|e| e * e).sum();
    let df = (n - k) as f64;
    let s2 = rss / df;
    let mean = y.iter().sum::<f64>() / n as f64;
    let tss: f64 = y.iter().map(|v| (v - mean).powi(2)).sum();
    let q = t_quantile(1.0 - (1.0 - spec.level) / 2.0, df);
    let names_x: Vec<String> = spec.endogenous.iter().chain(&spec.exogenous).map(label).collect::<Result<_>>()?;
    let mut rows_t = Vec::new();
    for j in 0..k {
        let name = if j == 0 { "(Intercept)".to_string() } else { names_x[j - 1].clone() };
        let se = (s2 * a_inv[j][j]).sqrt();
        let t = beta[j] / se;
        let pv = t_two_sided(t, df);
        let key = if j == 0 { "b0".to_string() } else { format!("term.{j}") };
        set_text(&mut b, format!("{key}.label"), name.clone());
        for (f, v) in [("b", beta[j]), ("se", se), ("t", t), ("p", pv), ("lower", beta[j] - q * se), ("upper", beta[j] + q * se)] {
            set(&mut b, format!("{key}.{f}"), v);
        }
        rows_t.push(vec![text(format!("{name}{}", if j >= 1 && j <= ne { " (instrumented)" } else { "" })), num(beta[j], 4), num(se, 4), num(t, 3), common::p(pv), num(beta[j] - q * se, 4), num(beta[j] + q * se, 4)]);
    }
    b.tables.push(Table { id: "coefficients".into(), title: "Coefficients (two-stage least squares)".into(), columns: vec!["Predictor".into(), "b".into(), "SE".into(), "t".into(), "p".into(), format!("{lv} CI lower"), format!("{lv} CI upper")], rows: rows_t, footnotes: vec![format!("Residual SE = {} on {} df; R² = {} (it can be negative with two-stage least squares, and isn't a measure of fit to compare).", apa::num(s2.sqrt(), 3), apa::df(df), apa::num(1.0 - rss / tss, 3))] });
    // Wald test of every slope.
    let slopes: Vec<usize> = (1..k).collect();
    let vsub: Mat = slopes.iter().map(|&a| slopes.iter().map(|&c| s2 * a_inv[a][c]).collect()).collect();
    if let Some(vi) = invert(&vsub) {
        let bs: Vec<f64> = slopes.iter().map(|&j| beta[j]).collect();
        let w: f64 = (0..bs.len()).map(|a| (0..bs.len()).map(|c| bs[a] * vi[a][c] * bs[c]).sum::<f64>()).sum();
        let f = w / bs.len() as f64;
        for (kk, v) in [("wald.F", f), ("wald.df1", bs.len() as f64), ("wald.df2", df), ("wald.p", f_sf(f, bs.len() as f64, df))] {
            set(&mut b, kk, v);
        }
    }
    set(&mut b, "sigma", s2.sqrt());
    set(&mut b, "r2", 1.0 - rss / tss);
    let mut diag_rows = Vec::new();
    // Weak instruments: each endogenous predictor's first stage, the instruments' F.
    let zr = rows_of(&exo.iter().collect::<Vec<_>>(), n);
    let mut first_resid: Vec<Vec<f64>> = Vec::new();
    for (j, e) in endo.iter().enumerate() {
        let (Some((bf, rss_f)), Some((_, rss_r))) = (ols(e, &z), ols(e, &zr)) else { continue };
        let df2 = (n - z[0].len()) as f64;
        let f = ((rss_r - rss_f) / nz as f64) / (rss_f / df2);
        let pv = f_sf(f, nz as f64, df2);
        set(&mut b, format!("weak.{}.F", j + 1), f);
        set(&mut b, format!("weak.{}.p", j + 1), pv);
        set(&mut b, format!("weak.{}.df1", j + 1), nz as f64);
        set(&mut b, format!("weak.{}.df2", j + 1), df2);
        diag_rows.push(vec![text(format!("Weak instruments ({})", names_x[j])), num(f, 3), num(nz as f64, 0), num(df2, 0), common::p(pv)]);
        if f < 10.0 {
            b.diagnostics.push(Diagnostic { id: format!("weak{}", j + 1), title: "Weak instruments".into(), state: DiagnosticState::ReviewNeeded, message: format!("The instruments' first-stage F for {} is {} (below 10): with weak instruments, two-stage least squares is biased toward ordinary regression and its intervals are too narrow.", names_x[j], apa::num(f, 2)) });
        }
        first_resid.push(z.iter().zip(e).map(|(r, v)| v - r.iter().zip(&bf).map(|(a, c)| a * c).sum::<f64>()).collect());
    }
    // Wu-Hausman: the first-stage residuals added to the ordinary regression.
    if first_resid.len() == ne {
        let base = rows_of(&endo.iter().chain(&exo).collect::<Vec<_>>(), n);
        let aug = rows_of(&endo.iter().chain(&exo).chain(&first_resid).collect::<Vec<_>>(), n);
        if let (Some((_, r0)), Some((_, r1))) = (ols(&y, &base), ols(&y, &aug)) {
            let df2 = (n - k - ne) as f64;
            let f = ((r0 - r1) / ne as f64) / (r1 / df2);
            let pv = f_sf(f, ne as f64, df2);
            set(&mut b, "hausman.F", f);
            set(&mut b, "hausman.p", pv);
            set(&mut b, "hausman.df1", ne as f64);
            set(&mut b, "hausman.df2", df2);
            diag_rows.push(vec![text("Wu-Hausman (endogeneity)"), num(f, 3), num(ne as f64, 0), num(df2, 0), common::p(pv)]);
        }
    }
    // Sargan, when over-identified.
    if nz > ne {
        if let Some((_, r1)) = ols(&resid, &z) {
            let m = resid.iter().sum::<f64>() / n as f64;
            let t0: f64 = resid.iter().map(|e| (e - m).powi(2)).sum();
            let stat = n as f64 * (1.0 - r1 / t0);
            let d = (nz - ne) as f64;
            let pv = chisq_sf(stat, d);
            set(&mut b, "sargan.chi2", stat);
            set(&mut b, "sargan.p", pv);
            set(&mut b, "sargan.df", d);
            diag_rows.push(vec![text("Sargan (instruments' validity)"), num(stat, 3), num(d, 0), text(""), common::p(pv)]);
        }
    }
    b.tables.push(Table {
        id: "diagnostics".into(),
        title: "Diagnostic tests".into(),
        columns: vec!["Test".into(), "Statistic".into(), "df1".into(), "df2".into(), "p".into()],
        rows: diag_rows,
        footnotes: vec!["Weak instruments: an F below about 10 means the instruments barely move the endogenous predictor. Wu-Hausman: a small p says ordinary regression and 2SLS differ, so the predictor is endogenous. Sargan (chi-square): a small p says at least one instrument is correlated with the error. Instruments' validity (that they affect the outcome only through the endogenous predictor) can't be tested from the data when the model is exactly identified.".into()],
    });
    Ok(b)
}
