//! Firth's penalized logistic regression (`reg.firth`): logistic regression that stays finite when the predictors
//! separate the outcomes and that reduces the small-sample bias of maximum likelihood (Firth 1993; Heinze & Schemper
//! 2002), with the defaults of R's logistf.
//!
//! The estimate maximizes the penalized log-likelihood l(β) + ½ log|I(β)|, I the Fisher information X′WX, by Newton's
//! method on the modified score Σ (y_i − π_i + h_i (½ − π_i)) x_i (h the hat values), with step-halving on the penalized
//! likelihood and steps of at most 5. Standard errors are √diag(I(β̂)⁻¹). Each coefficient's p value is the penalized
//! likelihood-ratio test of fixing it at 0, and its interval the profile penalized likelihood interval, as logistf
//! reports them; the model test compares the full model's penalized likelihood with the intercept-only one's.

use prismqda_stats::dist::{chisq_quantile, chisq_sf};
use serde::{Deserialize, Serialize};

use super::common::{self, *};
use super::linalg::{invert, Mat};
use super::regression::Factor;
use crate::apa;
use crate::error::{Error, Result};
use crate::model::Dataset;
use crate::result::{Cell, ResultBundle, Table};

pub const METHOD_ID: &str = "reg.firth";
pub const METHOD_VERSION: u32 = 1;

fn d_level() -> f64 {
    0.95
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spec {
    pub dependent: String,
    /// The category modeled as the event, by code (or text). None: the second category.
    #[serde(default)]
    pub event: Option<String>,
    #[serde(default)]
    pub covariates: Vec<String>,
    #[serde(default)]
    pub factors: Vec<Factor>,
    #[serde(default = "d_level")]
    pub level: f64,
}

/// log det of a symmetric positive definite matrix, by Cholesky; None when it isn't.
fn logdet(a: &Mat) -> Option<f64> {
    let n = a.len();
    let mut l = vec![vec![0.0; n]; n];
    let mut s = 0.0;
    for i in 0..n {
        for j in 0..=i {
            let mut v = a[i][j];
            for k in 0..j {
                v -= l[i][k] * l[j][k];
            }
            if i == j {
                if v <= 0.0 {
                    return None;
                }
                l[i][i] = v.sqrt();
                s += 2.0 * l[i][i].ln();
            } else {
                l[i][j] = v / l[j][j];
            }
        }
    }
    Some(s)
}

struct Eval {
    pl: f64,
    score: Vec<f64>,
    info: Mat,
}

/// The penalized log-likelihood, the modified score and the Fisher information at β. `x` holds the rows (intercept
/// first).
fn eval(beta: &[f64], y: &[f64], x: &[Vec<f64>]) -> Option<Eval> {
    let p = beta.len();
    let n = y.len();
    let pi: Vec<f64> = x.iter().map(|r| 1.0 / (1.0 + (-r.iter().zip(beta).map(|(a, b)| a * b).sum::<f64>()).exp())).collect();
    let mut info = vec![vec![0.0; p]; p];
    let mut ll = 0.0;
    for i in 0..n {
        let w = pi[i] * (1.0 - pi[i]);
        for a in 0..p {
            for c in 0..p {
                info[a][c] += w * x[i][a] * x[i][c];
            }
        }
        ll += if y[i] == 1.0 { pi[i].ln() } else { (1.0 - pi[i]).ln() };
    }
    let ld = logdet(&info)?;
    let inv = invert(&info)?;
    let mut score = vec![0.0; p];
    for i in 0..n {
        let w = pi[i] * (1.0 - pi[i]);
        // h_i = w_i x_i′ I⁻¹ x_i
        let h = w * (0..p).map(|a| (0..p).map(|c| x[i][a] * inv[a][c] * x[i][c]).sum::<f64>()).sum::<f64>();
        for a in 0..p {
            score[a] += (y[i] - pi[i] + h * (0.5 - pi[i])) * x[i][a];
        }
    }
    Some(Eval { pl: ll + 0.5 * ld, score, info })
}

/// The penalized maximum, with the coefficients in `fixed` held at their values in `start`.
fn fit(y: &[f64], x: &[Vec<f64>], start: Vec<f64>, fixed: &[usize]) -> Option<(Vec<f64>, Eval)> {
    let p = start.len();
    let free: Vec<usize> = (0..p).filter(|j| !fixed.contains(j)).collect();
    let mut beta = start;
    let mut cur = eval(&beta, y, x)?;
    for _ in 0..200 {
        let k = free.len();
        if k == 0 {
            break;
        }
        let sub: Mat = free.iter().map(|&a| free.iter().map(|&c| cur.info[a][c]).collect()).collect();
        let inv = invert(&sub)?;
        let mut step: Vec<f64> = (0..k).map(|a| (0..k).map(|c| inv[a][c] * cur.score[free[c]]).sum()).collect();
        let big = step.iter().map(|s| s.abs()).fold(0.0, f64::max);
        if big > 5.0 {
            for s in &mut step {
                *s *= 5.0 / big;
            }
        }
        let mut t = 1.0;
        let mut moved = false;
        while t > 1e-10 {
            let mut nb = beta.clone();
            for (m, &j) in free.iter().enumerate() {
                nb[j] += t * step[m];
            }
            if let Some(e) = eval(&nb, y, x) {
                if e.pl >= cur.pl - 1e-12 {
                    beta = nb;
                    cur = e;
                    moved = true;
                    break;
                }
            }
            t /= 2.0;
        }
        let done = step.iter().all(|s| (t * s).abs() < 1e-10) || cur.score.iter().enumerate().filter(|(j, _)| free.contains(j)).all(|(_, s)| s.abs() < 1e-10);
        if !moved || done {
            break;
        }
    }
    Some((beta, cur))
}

/// One end of the profile penalized likelihood interval of coefficient j: where 2 (pl̂ − pl(β_j)) reaches `crit`.
fn profile_end(y: &[f64], x: &[Vec<f64>], best: &[f64], pl_max: f64, j: usize, se: f64, crit: f64, dir: f64) -> Option<f64> {
    let drop = |bj: f64| -> Option<f64> {
        let mut s = best.to_vec();
        s[j] = bj;
        let (_, e) = fit(y, x, s, &[j])?;
        Some(2.0 * (pl_max - e.pl) - crit)
    };
    // Bracket: step out from the estimate until the drop passes the critical value.
    let (mut lo, mut hi) = (best[j], best[j]);
    let mut width = se.max(1e-3);
    let mut found = false;
    for _ in 0..60 {
        hi = best[j] + dir * width;
        if drop(hi)? > 0.0 {
            found = true;
            break;
        }
        lo = hi;
        width *= 2.0;
    }
    if !found {
        return None;
    }
    // Bisection between lo (inside) and hi (outside).
    for _ in 0..200 {
        let mid = 0.5 * (lo + hi);
        if drop(mid)? > 0.0 {
            hi = mid;
        } else {
            lo = mid;
        }
        if (hi - lo).abs() < 1e-10 * (1.0 + mid.abs()) {
            break;
        }
    }
    Some(0.5 * (lo + hi))
}

pub fn run(ds: &Dataset, spec: &Spec) -> Result<ResultBundle> {
    check_level(spec.level)?;
    let y_var = ds.variable(&spec.dependent)?;
    let y_label = y_var.display_name().to_string();
    let (ys, ylev) = categories(ds, &spec.dependent)?;
    let reg = super::regression::Spec { dependent: spec.dependent.clone(), covariates: spec.covariates.clone(), factors: spec.factors.clone(), level: spec.level, blocks: Vec::new(), interactions: Vec::new(), center: false, plots: false, robust: Default::default(), bayes: Default::default(), prior_scale: Default::default(), leave_out: Vec::new() };
    let ycells: Vec<Slot<f64>> = ys.iter().map(|s| match s { Slot::Valid(i) => Slot::Valid(*i as f64), Slot::Empty => Slot::Empty, Slot::UserMissing => Slot::UserMissing }).collect();
    let pr = super::regression::prepare_with(ds, &reg, ycells)?;
    let n = pr.y.len();
    let lv = level_text(spec.level);
    let mut b = common::bundle(METHOD_ID, METHOD_VERSION, format!("Firth Logistic Regression: {y_label}"), serde_json::to_value(spec).expect("a spec always serializes"), pr.tally.accounting(pr.total, n), String::new());
    set_text(&mut b, "y.label", y_label.clone());
    set(&mut b, "n", n as f64);
    set(&mut b, "level", spec.level);
    let present: Vec<usize> = (0..ylev.len()).filter(|&l| pr.y.iter().any(|v| *v as usize == l)).collect();
    if present.len() != 2 {
        b.method_note = "Firth's penalized logistic regression. Computed by PrismStatistics.".into();
        fail(&mut b, format!("The outcome must have exactly two categories among the cases used; {y_label} has {}.", present.len()));
        return Ok(b);
    }
    let event = match &spec.event {
        None => present[1],
        Some(key) => present.iter().copied().find(|&l| ylev[l].key() == *key || ylev[l].code.is_some_and(|c| key.parse::<f64>().ok() == Some(c))).ok_or_else(|| Error::Invalid(format!("The event category {key} of {y_label} has no cases in the model.")))?,
    };
    let other = if present[0] == event { present[1] } else { present[0] };
    let (ev, nonev) = (ylev[event].label.clone(), ylev[other].label.clone());
    set_text(&mut b, "event.label", ev.clone());
    b.method_note = format!(
        "Firth's penalized logistic regression of {y_label} = {ev} (against {nonev}), as R's logistf: the penalized likelihood l(β) + ½ log|I(β)| is maximized, which keeps the estimates finite when the predictors separate the outcomes and reduces their small-sample bias. Standard errors are from the Fisher information; p values are penalized likelihood-ratio tests and the {lv} intervals are profile penalized likelihood intervals. {}Cases were used when every variable had a valid value. Computed by PrismStatistics.",
        if pr.references.is_empty() { String::new() } else { format!("Categorical predictors are dummy-coded against a reference category ({}). ", pr.references.join("; ")) }
    );
    let y: Vec<f64> = pr.y.iter().map(|v| if *v as usize == event { 1.0 } else { 0.0 }).collect();
    let p = pr.columns.len() + 1;
    let x: Vec<Vec<f64>> = (0..n).map(|i| std::iter::once(1.0).chain(pr.columns.iter().map(|c| c[i])).collect()).collect();
    if n <= p {
        fail(&mut b, format!("There are {n} cases for {p} coefficients; the model needs more cases than coefficients."));
        return Ok(b);
    }
    let Some((beta, best)) = fit(&y, &x, vec![0.0; p], &[]) else {
        fail(&mut b, "The model could not be fitted: a predictor is (almost) exactly predicted by the others.");
        return Ok(b);
    };
    let Some(cov) = invert(&best.info) else {
        fail(&mut b, "The model's information matrix could not be inverted: the predictors may be collinear.");
        return Ok(b);
    };
    let crit = chisq_quantile(spec.level, 1.0);
    let mut rows = Vec::new();
    for j in 0..p {
        let name = if j == 0 { "(Intercept)".to_string() } else { pr.names[j - 1].clone() };
        let se = cov[j][j].sqrt();
        let mut s0 = beta.clone();
        s0[j] = 0.0;
        let chi = fit(&y, &x, s0, &[j]).map(|(_, e)| (2.0 * (best.pl - e.pl)).max(0.0));
        let pv = chi.map(|c| chisq_sf(c, 1.0));
        let lo = profile_end(&y, &x, &beta, best.pl, j, se, crit, -1.0);
        let hi = profile_end(&y, &x, &beta, best.pl, j, se, crit, 1.0);
        let key = if j == 0 { "b0".to_string() } else { format!("term.{j}") };
        set_text(&mut b, format!("{key}.label"), name.clone());
        for (k, v) in [("b", Some(beta[j])), ("se", Some(se)), ("chi2", chi), ("p", pv), ("lower", lo), ("upper", hi)] {
            if let Some(v) = v {
                set(&mut b, format!("{key}.{k}"), v);
            }
        }
        let mut row = vec![text(&name), num(beta[j], 4), num(se, 4), chi.map_or(Cell::Empty, |c| num(c, 3)), pv.map_or(Cell::Empty, common::p)];
        if j == 0 {
            row.extend([Cell::Empty, Cell::Empty, Cell::Empty]);
        } else {
            set(&mut b, format!("{key}.ratio"), beta[j].exp());
            row.extend([num(beta[j].exp(), 3), lo.map_or(Cell::Empty, |v| num(v.exp(), 3)), hi.map_or(Cell::Empty, |v| num(v.exp(), 3))]);
            if let (Some(l), Some(h)) = (lo, hi) {
                set(&mut b, format!("{key}.ratio.lower"), l.exp());
                set(&mut b, format!("{key}.ratio.upper"), h.exp());
            }
        }
        rows.push(row);
    }
    b.tables.push(Table {
        id: "coefficients".into(),
        title: "Coefficients".into(),
        columns: vec!["Predictor".into(), "b".into(), "SE".into(), "Chi-square".into(), "p".into(), "Odds ratio".into(), format!("{lv} CI lower"), format!("{lv} CI upper")],
        rows,
        footnotes: vec![format!("The chi-square is the penalized likelihood-ratio test of the coefficient being 0 (1 df); the interval is the profile penalized likelihood interval. The model predicts the probability of {ev}.")],
    });
    // The model against the intercept only.
    let mut s0 = vec![0.0; p];
    s0[0] = beta[0];
    let fixed: Vec<usize> = (1..p).collect();
    if let Some((_, e0)) = fit(&y, &x, s0, &fixed) {
        let chi = (2.0 * (best.pl - e0.pl)).max(0.0);
        let df = (p - 1) as f64;
        let pv = chisq_sf(chi, df);
        for (k, v) in [("chi2", chi), ("df", df), ("p", pv), ("pl", best.pl)] {
            set(&mut b, k, v);
        }
        b.tables.push(Table {
            id: "omnibus".into(),
            title: "Test of the model".into(),
            columns: vec!["Test".into(), "Chi-square".into(), "df".into(), "p".into()],
            rows: vec![vec![text("Penalized likelihood ratio (model vs intercept only)"), num(chi, 3), num(df, 0), common::p(pv)]],
            footnotes: vec![format!("{} cases had {ev} and {} had {nonev}.", y.iter().filter(|v| **v == 1.0).count(), y.iter().filter(|v| **v == 0.0).count())],
        });
    }
    let _ = apa::num(0.0, 1);
    Ok(b)
}
