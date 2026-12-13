//! Item response theory (checklist C4f), as R's mirt fits unidimensional models: the Rasch model, the two-parameter
//! logistic model, the three-parameter logistic model (with a lower asymptote for guessing; PS-112) and Samejima's
//! graded response model, by marginal maximum likelihood.
//!
//! The latent trait is integrated over mirt's fixed grid of 61 points from −6 to 6 with normal weights (normalized to
//! sum to 1), so the same function is maximized; estimation is Newton's method with an analytic gradient and the
//! Hessian from it by central differences, which also gives the observed-information standard errors (mirt's Oakes
//! standard errors are the same quantity). Model fit (M2, with RMSEA, SRMSR, TLI and CFI) and item fit (S-X²) are in
//! `irt_fit.rs`, as mirt's M2() and itemfit() compute them. Items are in slope-intercept form, P(Y ≥ k | θ) = 1 / (1 + exp(−(aθ + d_k))),
//! with the IRT form b_k = −d_k / a and its standard errors by the delta method. A two-category item in the graded
//! model is the 2PL. In the Rasch model every slope is 1 and the variance of θ is estimated. In the 3PL,
//! P(Y = 1 | θ) = g + (1 − g) / (1 + exp(−(aθ + d))), with g estimated on the logit scale as mirt does. Each case's trait
//! score is its expected a posteriori (EAP) θ on the same grid, with the posterior standard deviation as its standard
//! error (mirt's fscores()), and the marginal reliability is var(θ̂) / (var(θ̂) + mean SE²) (mirt's empirical_rxx()).

use prismqda_stats::dist::norm_two_sided;
use serde::{Deserialize, Serialize};

use super::common::{self, *};
use super::linalg::{cholesky, invert, Mat};
use crate::error::{Error, Result};
use crate::model::Dataset;
use crate::result::{Diagnostic, DiagnosticState, ResultBundle, Table};

pub const IRT: &str = "irt.model";
/// 2: item fit (S-X²) and limited-information model fit (M2, RMSEA, SRMSR, TLI, CFI) added.
/// 3: the 3PL, trait scores and item information (PS-112).
pub const METHOD_VERSION: u32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ItemModel {
    Rasch,
    /// The 2PL for two-category items; the graded response model for more.
    #[default]
    Graded,
    /// The three-parameter logistic model, for two-category items.
    #[serde(rename = "3pl")]
    ThreePl,
}

fn level95() -> f64 {
    0.95
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spec {
    pub items: Vec<String>,
    #[serde(default)]
    pub model: ItemModel,
    #[serde(default = "level95")]
    pub level: f64,
}

const QUAD: usize = 61;

struct Data {
    /// Response patterns (category indices) and counts.
    patterns: Vec<Vec<usize>>,
    counts: Vec<f64>,
    k: Vec<usize>,
}

/// Parameter layout: for each item its slope (unless Rasch) then its K − 1 intercepts and, in the 3PL, the logit of its
/// lower asymptote; then the variance (Rasch).
struct Layout {
    a: Vec<Option<usize>>,
    d: Vec<Vec<usize>>,
    g: Vec<Option<usize>>,
    var: Option<usize>,
    q: usize,
}

fn layout(k: &[usize], rasch: bool, guessing: bool) -> Layout {
    let mut q = 0;
    let (mut a, mut d, mut g) = (Vec::new(), Vec::new(), Vec::new());
    for &kk in k {
        if rasch {
            a.push(None);
        } else {
            a.push(Some(q));
            q += 1;
        }
        d.push((q..q + kk - 1).collect());
        q += kk - 1;
        if guessing {
            g.push(Some(q));
            q += 1;
        } else {
            g.push(None);
        }
    }
    let var = rasch.then(|| {
        q += 1;
        q - 1
    });
    Layout { a, d, g, var, q }
}

fn sigmoid(x: f64) -> f64 {
    1.0 / (1.0 + (-x).exp())
}

/// The grid and its normalized weights for a trait variance.
fn grid(var: f64) -> (Vec<f64>, Vec<f64>) {
    let th: Vec<f64> = (0..QUAD).map(|i| -6.0 + 12.0 * i as f64 / (QUAD - 1) as f64).collect();
    let w: Vec<f64> = th.iter().map(|t| (-t * t / (2.0 * var)).exp()).collect();
    let s: f64 = w.iter().sum();
    (th, w.into_iter().map(|x| x / s).collect())
}

/// P*(k) = P(Y ≥ k) for k = 0..=K (1 at 0, 0 at K), with lower asymptote g (0 but in the 3PL).
fn cum(a: f64, d: &[f64], g: f64, t: f64) -> Vec<f64> {
    let mut v = vec![1.0];
    v.extend(d.iter().map(|dk| g + (1.0 - g) * sigmoid(a * t + dk)));
    v.push(0.0);
    v
}

/// ∂P*(k)/∂d_k for k = 0..=K (0 at both ends): (1 − g) s (1 − s), s the logistic part.
fn dcum(a: f64, d: &[f64], g: f64, t: f64) -> Vec<f64> {
    let mut v = vec![0.0];
    v.extend(d.iter().map(|dk| {
        let s = sigmoid(a * t + dk);
        (1.0 - g) * s * (1.0 - s)
    }));
    v.push(0.0);
    v
}

fn slope(lay: &Layout, j: usize, p: &[f64]) -> f64 {
    lay.a[j].map_or(1.0, |i| p[i])
}

/// The lower asymptote of item j (0 unless the 3PL).
fn guess(lay: &Layout, j: usize, p: &[f64]) -> f64 {
    lay.g[j].map_or(0.0, |i| sigmoid(p[i]))
}

/// Category probabilities of item j at θ.
fn item_probs(lay: &Layout, j: usize, p: &[f64], t: f64) -> Vec<f64> {
    let dd: Vec<f64> = lay.d[j].iter().map(|&i| p[i]).collect();
    let c = cum(slope(lay, j, p), &dd, guess(lay, j, p), t);
    (0..c.len() - 1).map(|k| (c[k] - c[k + 1]).max(1e-300)).collect()
}

/// Fisher information of item j at θ: Σ (∂P_k/∂θ)² / P_k.
fn item_info(lay: &Layout, j: usize, p: &[f64], t: f64) -> f64 {
    let a = slope(lay, j, p);
    let dd: Vec<f64> = lay.d[j].iter().map(|&i| p[i]).collect();
    let g = guess(lay, j, p);
    let c = cum(a, &dd, g, t);
    let dc = dcum(a, &dd, g, t);
    (0..c.len() - 1).map(|k| {
        let pk = (c[k] - c[k + 1]).max(1e-300);
        let dp = a * (dc[k] - dc[k + 1]);
        dp * dp / pk
    }).sum()
}

/// The log-likelihood and its gradient.
fn loglik(d: &Data, lay: &Layout, p: &[f64], grad: bool) -> Option<(f64, Vec<f64>)> {
    let var = lay.var.map_or(1.0, |i| p[i]);
    if var <= 0.0 {
        return None;
    }
    let (th, pw) = grid(var);
    let m2: f64 = th.iter().zip(&pw).map(|(t, w)| t * t * w).sum();
    let items = d.k.len();
    // Category probabilities per item, grid point and category.
    let probs: Vec<Vec<Vec<f64>>> = (0..items).map(|j| th.iter().map(|&t| item_probs(lay, j, p, t)).collect()).collect();
    let mut ll = 0.0;
    let mut g = vec![0.0; lay.q];
    for (y, n) in d.patterns.iter().zip(&d.counts) {
        let joint: Vec<f64> = (0..QUAD).map(|q| pw[q] * y.iter().enumerate().map(|(j, &k)| probs[j][q][k]).product::<f64>()).collect();
        let l: f64 = joint.iter().sum();
        if l.is_nan() || l <= 0.0 {
            return None;
        }
        ll += n * l.ln();
        if !grad {
            continue;
        }
        for q in 0..QUAD {
            let w = n * joint[q] / l;
            if w == 0.0 {
                continue;
            }
            let t = th[q];
            for (j, &k) in y.iter().enumerate() {
                let dd: Vec<f64> = lay.d[j].iter().map(|&i| p[i]).collect();
                let gj = guess(lay, j, p);
                let dc = dcum(slope(lay, j, p), &dd, gj, t);
                let pk = probs[j][q][k];
                let (up, lo) = (dc[k], dc[k + 1]);
                if let Some(gi) = lay.g[j] {
                    // ∂P*(1)/∂logit(g) = (1 − s) g (1 − g); it raises P(1) and lowers P(0).
                    let s = sigmoid(slope(lay, j, p) * t + dd[0]);
                    let dgam = (1.0 - s) * gj * (1.0 - gj);
                    g[gi] += w * if k == 1 { dgam } else { -dgam } / pk;
                }
                if k >= 1 {
                    g[lay.d[j][k - 1]] += w * up / pk;
                }
                if k + 1 < d.k[j] {
                    g[lay.d[j][k]] -= w * lo / pk;
                }
                if let Some(ai) = lay.a[j] {
                    g[ai] += w * (up - lo) * t / pk;
                }
            }
            if let Some(vi) = lay.var {
                g[vi] += w * (t * t - m2) / (2.0 * var * var);
            }
        }
    }
    Some((ll, g))
}

fn hessian(d: &Data, lay: &Layout, p: &[f64]) -> Option<Mat> {
    let q = p.len();
    let mut h = vec![vec![0.0; q]; q];
    for k in 0..q {
        let step = 1e-5 * p[k].abs().max(1.0);
        let (mut up, mut dn) = (p.to_vec(), p.to_vec());
        up[k] += step;
        dn[k] -= step;
        let (_, gu) = loglik(d, lay, &up, true)?;
        let (_, gd) = loglik(d, lay, &dn, true)?;
        for j in 0..q {
            h[j][k] = (gu[j] - gd[j]) / (2.0 * step);
        }
    }
    Some((0..q).map(|i| (0..q).map(|j| 0.5 * (h[i][j] + h[j][i])).collect()).collect())
}

fn maximize(d: &Data, lay: &Layout, mut p: Vec<f64>) -> Option<(Vec<f64>, f64, usize, bool)> {
    let (mut ll, _) = loglik(d, lay, &p, false)?;
    let q = p.len();
    let mut converged = false;
    let mut iterations = 0;
    for it in 0..500 {
        iterations = it + 1;
        let (_, g) = loglik(d, lay, &p, true)?;
        if g.iter().all(|v| v.abs() < 1e-9) {
            converged = true;
            break;
        }
        let h = hessian(d, lay, &p)?;
        let mut ridge = 0.0;
        let mut step = None;
        for _ in 0..40 {
            let m: Mat = (0..q).map(|i| (0..q).map(|j| -h[i][j] + if i == j { ridge } else { 0.0 }).collect()).collect();
            if cholesky(&m).is_some() {
                let mi = invert(&m)?;
                step = Some(mi.iter().map(|r| r.iter().zip(&g).map(|(a, b)| a * b).sum::<f64>()).collect::<Vec<f64>>());
                break;
            }
            ridge = if ridge == 0.0 { 1e-6 * (0..q).map(|i| h[i][i].abs()).fold(1.0, f64::max) } else { ridge * 10.0 };
        }
        let step = step?;
        let mut alpha = 1.0;
        let mut moved = false;
        while alpha > 1e-12 {
            let cand: Vec<f64> = p.iter().zip(&step).map(|(t, s)| t + alpha * s).collect();
            if let Some((lc, _)) = loglik(d, lay, &cand, false) {
                if lc >= ll - 1e-12 * ll.abs() {
                    converged = step.iter().all(|s| (alpha * s).abs() < 1e-11);
                    p = cand;
                    ll = lc;
                    moved = true;
                    break;
                }
            }
            alpha /= 2.0;
        }
        if !moved || converged {
            converged = converged || g.iter().all(|v| v.abs() < 1e-6);
            break;
        }
    }
    Some((p, ll, iterations, converged))
}

pub fn run(ds: &Dataset, spec: &Spec) -> Result<ResultBundle> {
    run_with(ds, spec, &mut None)
}

/// Each case's trait score (EAP θ) and its standard error, to save as new variables (PS-112).
pub fn case_values(ds: &Dataset, spec: &Spec) -> Result<super::glm_more::CaseValues> {
    let mut keep = Some(super::glm_more::CaseValues::default());
    let b = run_with(ds, spec, &mut keep)?;
    match keep {
        Some(cv) if !cv.rows.is_empty() => Ok(cv),
        _ => Err(Error::Invalid(match b.status {
            crate::result::Status::Failed { reason } => reason,
            _ => "The model could not be fitted, so there is nothing to save.".into(),
        })),
    }
}

fn run_with(ds: &Dataset, spec: &Spec, keep: &mut Option<super::glm_more::CaseValues>) -> Result<ResultBundle> {
    check_level(spec.level)?;
    if spec.items.len() < 2 {
        return Err(Error::Invalid("Choose at least two items.".into()));
    }
    let cats: Vec<(Vec<Slot<usize>>, Vec<Level>)> = spec.items.iter().map(|v| categories(ds, v)).collect::<Result<_>>()?;
    let rasch = spec.model == ItemModel::Rasch;
    if rasch && cats.iter().any(|(_, l)| l.len() != 2) {
        return Err(Error::Invalid("The Rasch model here is for two-category items; use the graded response model for items with more categories.".into()));
    }
    let three = spec.model == ItemModel::ThreePl;
    if three && cats.iter().any(|(_, l)| l.len() != 2) {
        return Err(Error::Invalid("The 3PL is for two-category (right or wrong) items; use the graded response model for items with more categories.".into()));
    }
    let total = ds.n_rows();
    let mut tally = Tally::default();
    let (mut patterns, mut counts): (Vec<Vec<usize>>, Vec<f64>) = (Vec::new(), Vec::new());
    // Each case used and its response pattern, for the trait scores.
    let mut case_pattern: Vec<(usize, usize)> = Vec::new();
    'case: for r in 0..total {
        let mut y = Vec::with_capacity(cats.len());
        for ((slots, _), name) in cats.iter().zip(&spec.items) {
            if tally.check(&slots[r], name) {
                continue 'case;
            }
            y.push(slots[r].value().expect("checked"));
        }
        match patterns.iter().position(|p| *p == y) {
            Some(i) => {
                counts[i] += 1.0;
                case_pattern.push((r, i));
            }
            None => {
                patterns.push(y);
                counts.push(1.0);
                case_pattern.push((r, patterns.len() - 1));
            }
        }
    }
    let k: Vec<usize> = cats.iter().map(|(_, l)| l.len()).collect();
    let n: f64 = counts.iter().sum();
    let d = Data { patterns, counts, k: k.clone() };
    let lay = layout(&k, rasch, three);
    let what = match (rasch, three, k.iter().all(|&x| x == 2)) {
        (true, _, _) => "Rasch model",
        (_, true, _) => "three-parameter logistic (3PL) model",
        (false, false, true) => "two-parameter logistic (2PL) model",
        (false, false, false) => "graded response model",
    };
    let lv = level_text(spec.level);
    let note = format!(
        "Unidimensional {what} by marginal maximum likelihood, as R's mirt: θ integrated over 61 points from −6 to 6 with normal weights; Newton's method; standard errors from the observed information (as mirt's Oakes standard errors); z tests and {lv} Wald intervals. Slope-intercept form P(Y ≥ k) = 1/(1 + exp(−(aθ + d_k))) and IRT form b_k = −d_k/a (delta-method standard errors){}. Computed by PrismStatistics.",
        if rasch { "; slopes fixed at 1 and the variance of θ estimated" } else if three { "; θ standard normal; each item's lower asymptote g estimated on the logit scale; trait scores are EAP estimates" } else { "; θ standard normal; trait scores are EAP estimates" }
    );
    let title = match what {
        "Rasch model" => "Rasch Model",
        "graded response model" => "Graded Response Model",
        "three-parameter logistic (3PL) model" => "Three-Parameter Logistic Model",
        _ => "Two-Parameter Logistic Model",
    };
    let mut b = common::bundle(IRT, METHOD_VERSION, title.into(), serde_json::to_value(spec).expect("a spec always serializes"), tally.accounting(total, n as usize), note);
    set(&mut b, "n", n);
    if n < 10.0 {
        fail(&mut b, "There are too few complete cases.");
        return Ok(b);
    }
    if k.iter().any(|&x| x < 2) {
        fail(&mut b, "Every item needs at least two categories in the cases analyzed.");
        return Ok(b);
    }
    // Starting values: intercepts from the cumulative proportions, slopes 1, variance 1.
    let mut p0 = vec![1.0; lay.q];
    for j in 0..k.len() {
        let mut freq = vec![0.0; k[j]];
        for (y, c) in d.patterns.iter().zip(&d.counts) {
            freq[y[j]] += c;
        }
        for kk in 1..k[j] {
            let above: f64 = freq[kk..].iter().sum::<f64>() / n;
            let pr = above.clamp(0.01, 0.99);
            p0[lay.d[j][kk - 1]] = 1.7 * (pr / (1.0 - pr)).ln();
        }
    }
    // The 3PL starts from the 2PL's estimates and a few lower asymptotes, and keeps the best.
    let fitted = if three {
        let lay2 = layout(&k, false, false);
        let mut p2 = vec![1.0; lay2.q];
        for j in 0..k.len() {
            p2[lay2.d[j][0]] = p0[lay.d[j][0]];
        }
        let base = maximize(&d, &lay2, p2).map(|f| f.0);
        let mut best: Option<(Vec<f64>, f64, usize, bool)> = None;
        for gamma in [-1.5f64, -3.0, -0.5] {
            let mut start = vec![1.0; lay.q];
            for j in 0..k.len() {
                let (a2, d2) = base.as_ref().map_or((1.0, p0[lay.d[j][0]]), |b| (b[lay2.a[j].expect("2PL slope")], b[lay2.d[j][0]]));
                start[lay.a[j].expect("3PL slope")] = a2;
                start[lay.d[j][0]] = d2 - 0.5;
                start[lay.g[j].expect("3PL asymptote")] = gamma;
            }
            if let Some(f) = maximize(&d, &lay, start) {
                if best.as_ref().map_or(true, |b| f.1 > b.1 + 1e-9) {
                    best = Some(f);
                }
            }
        }
        best
    } else {
        maximize(&d, &lay, p0)
    };
    let Some((p, ll, iterations, converged)) = fitted else {
        fail(&mut b, "The model could not be estimated (an item may have an empty category or separate the cases perfectly).");
        return Ok(b);
    };
    let Some(h) = hessian(&d, &lay, &p) else {
        fail(&mut b, "The information matrix could not be computed.");
        return Ok(b);
    };
    let Some(v) = invert(&h.iter().map(|r| r.iter().map(|x| -x).collect()).collect()) else {
        fail(&mut b, "The information matrix is singular, so standard errors can't be computed.");
        return Ok(b);
    };
    let npar = lay.q as f64;
    for (key, val) in [("logl", ll), ("aic", -2.0 * ll + 2.0 * npar), ("bic", -2.0 * ll + n.ln() * npar), ("npar", npar)] {
        set(&mut b, key, val);
    }
    let se = |i: usize| v[i][i].max(0.0).sqrt();
    let mut rows = Vec::new();
    for (j, name) in spec.items.iter().enumerate() {
        let a = slope(&lay, j, &p);
        set(&mut b, format!("a1.{name}"), a);
        let mut row = vec![text(ds.variable(name)?.display_name().to_string()), num(a, 3), lay.a[j].map_or(text(""), |ai| num(se(ai), 3))];
        if let Some(ai) = lay.a[j] {
            set(&mut b, format!("a1.se.{name}"), se(ai));
        }
        let mut bs = Vec::new();
        for (kk, &di) in lay.d[j].iter().enumerate() {
            let suffix = if k[j] == 2 { String::new() } else { (kk + 1).to_string() };
            let dv = p[di];
            set(&mut b, format!("d{suffix}.{name}"), dv);
            set(&mut b, format!("d{suffix}.se.{name}"), se(di));
            let bv = -dv / a;
            // Delta method: ∂b/∂d = −1/a, ∂b/∂a = d/a².
            let var_b = match lay.a[j] {
                Some(ai) => v[di][di] / (a * a) + (dv / (a * a)).powi(2) * v[ai][ai] - 2.0 * (1.0 / a) * (dv / (a * a)) * v[di][ai],
                None => v[di][di],
            };
            let seb = var_b.max(0.0).sqrt();
            set(&mut b, format!("b{suffix}.{name}"), bv);
            set(&mut b, format!("b{suffix}.se.{name}"), seb);
            set(&mut b, format!("b{suffix}.p.{name}"), norm_two_sided(bv / seb));
            bs.push(format!("{} ({})", crate::apa::num(bv, 3), crate::apa::num(seb, 3)));
        }
        row.push(text(bs.join("; ")));
        if let Some(gi) = lay.g[j] {
            // g = logistic(γ); its SE by the delta method, g(1 − g) SE(γ).
            let g = sigmoid(p[gi]);
            set(&mut b, format!("g.{name}"), g);
            set(&mut b, format!("g.se.{name}"), g * (1.0 - g) * se(gi));
            set(&mut b, format!("logit_g.se.{name}"), se(gi));
            row.push(text(format!("{} ({})", crate::apa::num(g, 3), crate::apa::num(g * (1.0 - g) * se(gi), 3))));
        }
        rows.push(row);
    }
    if let Some(vi) = lay.var {
        set(&mut b, "var", p[vi]);
        set(&mut b, "var.se", se(vi));
    } else {
        set(&mut b, "var", 1.0);
    }
    b.tables.push(Table {
        id: "fit".into(),
        title: "Model fit".into(),
        columns: vec!["Measure".into(), "Value".into()],
        rows: vec![
            vec![text("Log-likelihood"), num(ll, 2)],
            vec![text("Free parameters"), count(lay.q)],
            vec![text("AIC"), num(-2.0 * ll + 2.0 * npar, 2)],
            vec![text("BIC"), num(-2.0 * ll + n.ln() * npar, 2)],
            vec![text("Cases"), count(n as usize)],
        ]
        .into_iter()
        .chain(lay.var.map(|vi| vec![text("Variance of θ (SE)"), text(format!("{} ({})", crate::apa::num(p[vi], 3), crate::apa::num(se(vi), 3)))]))
        .collect(),
        footnotes: Vec::new(),
    });
    b.tables.push(Table {
        id: "items".into(),
        title: "Item parameters".into(),
        columns: {
            let mut c: Vec<String> = vec!["Item".into(), "Discrimination a".into(), "SE".into(), if k.iter().all(|&x| x == 2) { "Difficulty b (SE)".into() } else { "Thresholds b₁, b₂, … (SE)".into() }];
            if three {
                c.push("Guessing g (SE)".into());
            }
            c
        },
        rows,
        footnotes: vec![if rasch { "In the Rasch model every discrimination is fixed at 1.".into() } else if three { "g is the chance of a right answer at the lowest trait levels (guessing); b is where the logistic part is halfway, so the chance of a right answer there is (1 + g) / 2.".into() } else { "b is the trait level at which a response at or above each category becomes more likely than not; a is the slope at that point.".into() }],
    });
    // Curves: expected item scores, and the test information.
    let pts: Vec<f64> = (0..=80).map(|i| -4.0 + 0.1 * i as f64).collect();
    let mut item_curves = Vec::new();
    let mut item_info_curves = Vec::new();
    let mut info = vec![0.0; pts.len()];
    for (j, name) in spec.items.iter().enumerate() {
        let mut curve = Vec::new();
        let mut icurve = Vec::new();
        for (q, &t) in pts.iter().enumerate() {
            let pr = item_probs(&lay, j, &p, t);
            curve.push((t, pr.iter().enumerate().map(|(kk, v)| kk as f64 * v).sum::<f64>()));
            let ii = item_info(&lay, j, &p, t);
            icurve.push((t, ii));
            info[q] += ii;
        }
        let label = ds.variable(name)?.display_name().to_string();
        item_curves.push((label.clone(), curve));
        item_info_curves.push((label, icurve));
    }
    // Information at a few trait levels, as fields (mirt's testinfo() and iteminfo()).
    for (ti, t) in [-2.0f64, -1.0, 0.0, 1.0, 2.0].iter().enumerate() {
        set(&mut b, format!("info.{}", ti + 1), (0..k.len()).map(|j| item_info(&lay, j, &p, *t)).sum::<f64>());
        for (j, name) in spec.items.iter().enumerate() {
            set(&mut b, format!("info.{}.{name}", ti + 1), item_info(&lay, j, &p, *t));
        }
    }
    let alt_items = format!("Expected score on each of {} items across the trait, from −4 to 4{}.", spec.items.len(), if spec.items.len() > 8 { "; each item is named beside a dot where its curve passes the middle of the scale" } else { "" });
    b.charts.push(crate::chart::Chart { id: "icc".into(), title: if k.iter().all(|&x| x == 2) { "Item characteristic curves".into() } else { "Expected item scores".into() }, svg: crate::chart::curves_marked(&item_curves, "Trait (θ)", if k.iter().all(|&x| x == 2) { "P(correct)" } else { "Expected score" }, &alt_items, &[], if item_curves.len() > 8 { crate::chart::CurveNames::Middle } else { crate::chart::CurveNames::Legend }), alt: alt_items });
    let peak = pts.iter().zip(&info).fold((0.0, 0.0), |m, (t, i)| if *i > m.1 { (*t, *i) } else { m });
    let alt_info = format!("Test information across the trait, highest ({}) at θ = {}.", crate::apa::num(peak.1, 2), crate::apa::num(peak.0, 1));
    b.charts.push(crate::chart::Chart { id: "information".into(), title: "Test information".into(), svg: crate::chart::scatter_curves(&[], &[("Information".to_string(), pts.iter().copied().zip(info.iter().copied()).collect())], "Trait (θ)", "Information", &alt_info), alt: alt_info });
    set(&mut b, "info.peak", peak.0);
    // Each item's information (PS-112).
    let alt_items_info = format!("Information of each of {} items across the trait, from −4 to 4.", spec.items.len());
    b.charts.push(crate::chart::Chart { id: "item_information".into(), title: "Item information".into(), svg: crate::chart::curves_marked(&item_info_curves, "Trait (θ)", "Information", &alt_items_info, &[], if item_info_curves.len() > 8 { crate::chart::CurveNames::Middle } else { crate::chart::CurveNames::Legend }), alt: alt_items_info });
    // Trait scores (PS-112): each response pattern's EAP θ and posterior SD on the estimation grid.
    let (th, pw) = grid(lay.var.map_or(1.0, |i| p[i]));
    let probs: Vec<Vec<Vec<f64>>> = (0..k.len()).map(|j| th.iter().map(|&t| item_probs(&lay, j, &p, t)).collect()).collect();
    let eap: Vec<(f64, f64)> = d
        .patterns
        .iter()
        .map(|y| {
            let post: Vec<f64> = (0..QUAD).map(|q| pw[q] * y.iter().enumerate().map(|(j, &kk)| probs[j][q][kk]).product::<f64>()).collect();
            let tot: f64 = post.iter().sum();
            let m: f64 = post.iter().zip(&th).map(|(w, t)| w * t).sum::<f64>() / tot;
            let v: f64 = post.iter().zip(&th).map(|(w, t)| w * (t - m) * (t - m)).sum::<f64>() / tot;
            (m, v.sqrt())
        })
        .collect();
    let scores: Vec<(f64, f64)> = case_pattern.iter().map(|&(_, pi)| eap[pi]).collect();
    let nn = scores.len() as f64;
    let mean_t = scores.iter().map(|s| s.0).sum::<f64>() / nn;
    let var_t = scores.iter().map(|s| (s.0 - mean_t).powi(2)).sum::<f64>() / (nn - 1.0);
    let mean_se2 = scores.iter().map(|s| s.1 * s.1).sum::<f64>() / nn;
    let rxx = var_t / (var_t + mean_se2);
    for (key, v) in [("theta.mean", mean_t), ("theta.sd", var_t.sqrt()), ("theta.se.mean", mean_se2.sqrt()), ("theta.rxx", rxx)] {
        set(&mut b, key, v);
    }
    for (i, (m, se)) in scores.iter().take(5).enumerate() {
        set(&mut b, format!("theta.{}", i + 1), *m);
        set(&mut b, format!("theta.se.{}", i + 1), *se);
    }
    b.tables.push(Table {
        id: "scores".into(),
        title: "Trait scores".into(),
        columns: vec!["Measure".into(), "Value".into()],
        rows: vec![
            vec![text("Mean of the EAP scores"), num(mean_t, 3)],
            vec![text("SD of the EAP scores"), num(var_t.sqrt(), 3)],
            vec![text("Root mean square SE"), num(mean_se2.sqrt(), 3)],
            vec![text("Marginal reliability"), num(rxx, 3)],
        ],
        footnotes: vec!["Each case's trait score is its expected a posteriori (EAP) θ, with the posterior standard deviation as its standard error. Marginal reliability is var(θ̂) / (var(θ̂) + mean SE²). Save values on the result adds each case's θ and SE to the data.".into()],
    });
    if let Some(cv) = keep.as_mut() {
        cv.values = vec![("THETA_".into(), "Trait score (EAP θ)".into()), ("THSE_".into(), "Standard error of the trait score".into())];
        cv.rows = case_pattern.iter().map(|&(row, pi)| (row, vec![eap[pi].0, eap[pi].1])).collect();
    }
    b.diagnostics.push(if converged {
        Diagnostic { id: "convergence".into(), title: "Convergence".into(), state: DiagnosticState::NoConcernDetected, message: format!("The estimates converged in {iterations} iterations.") }
    } else {
        Diagnostic { id: "convergence".into(), title: "Convergence".into(), state: DiagnosticState::ReviewNeeded, message: "The estimation stopped before converging.".into() }
    });
    // Fit: M2 for the model, S-X² for each item (irt_fit.rs).
    let fitted = super::irt_fit::Model {
        k: &k,
        a: (0..k.len()).map(|j| slope(&lay, j, &p)).collect(),
        d: (0..k.len()).map(|j| lay.d[j].iter().map(|&i| p[i]).collect()).collect(),
        g: (0..k.len()).map(|j| guess(&lay, j, &p)).collect(),
        guessing: three,
        var: lay.var.map_or(1.0, |i| p[i]),
        slopes_estimated: !rasch,
        group_params: usize::from(lay.var.is_some()),
    };
    let labels: Vec<String> = spec.items.iter().map(|nm| ds.variable(nm).map(|v| v.display_name().to_string())).collect::<Result<_>>()?;
    let m2 = super::irt_fit::m2(&fitted, &d.patterns, &d.counts);
    let mut misfit = Vec::new();
    // M2 needs more moments than parameters; with none left it tests nothing (PS-112).
    let moments = k.len() + k.len() * (k.len() - 1) / 2;
    let m2 = m2.filter(|m| m.df > 0.0);
    if let Some(m) = &m2 {
        for (key, v) in [("m2", m.m2), ("m2.df", m.df), ("m2.p", m.p), ("m2.rmsea", m.rmsea), ("m2.rmsea_5", m.rmsea_lower), ("m2.rmsea_95", m.rmsea_upper), ("m2.srmsr", m.srmsr)] {
            set(&mut b, key, v);
        }
        if let Some(t) = m.tli {
            set(&mut b, "m2.tli", t);
        }
        if let Some(c) = m.cfi {
            set(&mut b, "m2.cfi", c);
        }
        let mut rows = vec![
            vec![text(if k.iter().all(|&x| x == 2) { "M2" } else { "M2*" }), num(m.m2, 2)],
            vec![text("df"), num(m.df, 0)],
            vec![text("p"), common::p(m.p)],
            vec![text("RMSEA [90% CI]"), text(format!("{} [{}, {}]", crate::apa::num(m.rmsea, 3), crate::apa::num(m.rmsea_lower, 3), crate::apa::num(m.rmsea_upper, 3)))],
            vec![text("SRMSR"), num(m.srmsr, 3)],
        ];
        if let (Some(t), Some(c)) = (m.tli, m.cfi) {
            rows.push(vec![text("TLI"), num(t, 3)]);
            rows.push(vec![text("CFI"), num(c, 3)]);
        }
        b.tables.push(Table {
            id: "m2".into(),
            title: "Limited-information model fit".into(),
            columns: vec!["Measure".into(), "Value".into()],
            rows,
            footnotes: vec![format!("M2{} compares the observed means and cross-products of the item scores with the model's (Maydeu-Olivares and Joe; mirt's default). TLI and CFI are against the model in which the items are independent. They are not shown when that model fits better.", if k.iter().all(|&x| x == 2) { "" } else { "* (Cai and Hansen's version for ordered items)" })],
        });
    }
    let sx2 = super::irt_fit::s_x2(&fitted, &d.patterns, &d.counts);
    let mut fit_rows = Vec::new();
    for ((name, label), f) in spec.items.iter().zip(&labels).zip(&sx2) {
        match f {
            Some(f) => {
                set(&mut b, format!("sx2.{name}"), f.x2);
                set(&mut b, format!("sx2.df.{name}"), f.df);
                set(&mut b, format!("sx2.rmsea.{name}"), f.rmsea);
                set(&mut b, format!("sx2.p.{name}"), f.p);
                if f.p < 0.05 {
                    misfit.push(label.clone());
                }
                fit_rows.push(vec![text(label.clone()), num(f.x2, 2), num(f.df, 0), num(f.rmsea, 3), common::p(f.p)]);
            }
            None => fit_rows.push(vec![text(label.clone()), text("—"), text("—"), text("—"), text("—")]),
        }
    }
    b.tables.push(Table {
        id: "itemfit".into(),
        title: "Item fit".into(),
        columns: vec!["Item".into(), "S-X²".into(), "df".into(), "RMSEA".into(), "p".into()],
        rows: fit_rows,
        footnotes: vec!["S-X² (Orlando and Thissen) compares each item's observed and expected answers at each summed score, with sparse cells pooled as mirt pools them. A dash: no degrees of freedom are left after pooling. The p values are not adjusted for testing every item.".into()],
    });
    b.diagnostics.push(match &m2 {
        None if moments <= lay.q => common::not_assessed("fit", "Model fit", &format!("{} uses the {} items' means and cross-products: {moments} moments, and the model has {} free parameters, so no degrees of freedom are left to test fit. Items with many categories spend a parameter on each threshold; with more items, or fewer categories, it can be computed. The item fit (S-X²) table still applies.", if k.iter().all(|&x| x == 2) { "M2" } else { "M2*" }, k.len(), lay.q)),
        None => common::not_assessed("fit", "Model fit", "M2 could not be computed for this model (its covariance matrix is singular)."),
        Some(m) if m.rmsea > 0.08 || m.srmsr > 0.08 => Diagnostic { id: "fit".into(), title: "Model fit".into(), state: DiagnosticState::ReviewNeeded, message: format!("RMSEA is {} and SRMSR {}; values above about .08 suggest the one-dimensional model misses some of what the items share.", crate::apa::num(m.rmsea, 3), crate::apa::num(m.srmsr, 3)) },
        Some(m) => Diagnostic { id: "fit".into(), title: "Model fit".into(), state: DiagnosticState::NoConcernDetected, message: format!("RMSEA is {} and SRMSR {}.", crate::apa::num(m.rmsea, 3), crate::apa::num(m.srmsr, 3)) },
    });
    b.diagnostics.push(if misfit.is_empty() {
        Diagnostic { id: "itemfit".into(), title: "Item fit".into(), state: DiagnosticState::NoConcernDetected, message: "No item's S-X² is significant at .05.".into() }
    } else {
        Diagnostic { id: "itemfit".into(), title: "Item fit".into(), state: DiagnosticState::ReviewNeeded, message: format!("{} {} S-X² significant at .05 (not adjusted for testing every item). Look at how {} answered at each score before dropping {}.", crate::apa::series(&misfit), if misfit.len() == 1 { "has an" } else { "have" }, if misfit.len() == 1 { "it was" } else { "they were" }, if misfit.len() == 1 { "it" } else { "them" }) }
    });
    b.diagnostics.push(common::size_diagnostic(n as usize, format!("{} complete cases", n as usize)));
    Ok(b)
}
