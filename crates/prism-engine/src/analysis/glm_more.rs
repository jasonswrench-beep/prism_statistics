//! More regression models for outcomes that aren't continuous (checklist B5):
//!
//! * Ordinal logistic regression (`reg.ordinal`): the proportional-odds cumulative logit model, logit P(Y ≤ j) =
//!   θⱼ − xβ, R's `MASS::polr` parametrization (a positive coefficient means higher categories are more likely).
//! * Multinomial logistic regression (`reg.multinomial`): a baseline-category logit for each category against the
//!   reference, as R's `nnet::multinom`, with a likelihood-ratio test of each predictor.
//! * Count regression (`reg.count`): Poisson (IRLS) or negative binomial (IRLS alternating with the maximum likelihood
//!   estimate of θ, as `MASS::glm.nb`), with an optional exposure variable entered as a log offset.
//!
//! Every model is fitted by Newton-Raphson (or IRLS) to tight convergence; standard errors come from the inverse of the
//! observed information. Predictors are entered as in linear regression: numeric covariates and dummy-coded factors.

use prismqda_stats::dist::{chisq_sf, norm_quantile, norm_two_sided};
use serde::{Deserialize, Serialize};

use super::common::{self, *};
use super::linalg::{invert, mul, Mat};
use super::regression::{self, Factor};
use crate::apa;
use crate::error::{Error, Result};
use crate::model::Dataset;
use crate::result::{Cell, Diagnostic, DiagnosticState, ResultBundle, Status, Table};

pub const ORDINAL: &str = "reg.ordinal";
pub const MULTINOMIAL: &str = "reg.multinomial";
pub const COUNT: &str = "reg.count";
pub const METHOD_VERSION: u32 = 2;

fn default_level() -> f64 {
    0.95
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spec {
    pub dependent: String,
    #[serde(default)]
    pub covariates: Vec<String>,
    #[serde(default)]
    pub factors: Vec<Factor>,
    /// Multinomial: the reference category of the outcome (code or text); the first when left out.
    #[serde(default)]
    pub reference: Option<String>,
    /// Count: the model.
    #[serde(default)]
    pub family: Family,
    /// Count: an exposure variable (time at risk, population), entered as log(exposure).
    #[serde(default)]
    pub exposure: Option<String>,
    /// Count: a second part for the zeros (PS-99): none, zero-inflation, or a hurdle.
    #[serde(default)]
    pub zeros: Zeros,
    #[serde(default = "default_level")]
    pub level: f64,
}

/// How a count model treats zeros (PS-99): as the count distribution gives them, with extra (structural) zeros from a
/// logistic part (zero-inflated, as R's pscl::zeroinfl), or with a logistic hurdle that every nonzero count crosses and a
/// zero-truncated count part beyond it (as pscl::hurdle).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Zeros {
    #[default]
    None,
    Inflated,
    Hurdle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Family {
    #[default]
    Poisson,
    NegativeBinomial,
}

fn logistic(z: f64) -> f64 {
    if z >= 0.0 { 1.0 / (1.0 + (-z).exp()) } else { let e = z.exp(); e / (1.0 + e) }
}

/// Newton-Raphson on a concave log-likelihood given by `f(params) -> (loglik, gradient, hessian)`, with step halving.
/// A log-likelihood with its gradient and Hessian.
type LogLik<'a> = &'a dyn Fn(&[f64]) -> Option<(f64, Vec<f64>, Mat)>;

fn newton(mut par: Vec<f64>, f: LogLik) -> Option<(Vec<f64>, f64, Mat)> {
    let (mut ll, mut g, mut h) = f(&par)?;
    for _ in 0..200 {
        let neg: Mat = h.iter().map(|r| r.iter().map(|v| -v).collect()).collect();
        let inv = invert(&neg)?;
        let step: Vec<f64> = inv.iter().map(|r| r.iter().zip(&g).map(|(a, b)| a * b).sum()).collect();
        let mut t = 1.0;
        let mut moved = false;
        for _ in 0..40 {
            let cand: Vec<f64> = par.iter().zip(&step).map(|(p, s)| p + t * s).collect();
            if let Some((lc, gc, hc)) = f(&cand) {
                if lc >= ll - 1e-12 {
                    let done = (lc - ll).abs() < 1e-12 * (1.0 + ll.abs()) && step.iter().map(|s| s.abs()).fold(0.0, f64::max) * t < 1e-10;
                    par = cand;
                    ll = lc;
                    g = gc;
                    h = hc;
                    moved = true;
                    if done {
                        return Some((par, ll, h));
                    }
                    break;
                }
            }
            t /= 2.0;
        }
        if !moved {
            break;
        }
        if g.iter().map(|v| v.abs()).fold(0.0, f64::max) < 1e-10 {
            break;
        }
    }
    Some((par, ll, h))
}

/// Shared setup: the design (with the outcome's categories or counts as `y`) and the bundle.
struct Setup {
    pr: regression::Prepared,
    levels: Vec<Level>,
}

fn setup(ds: &Dataset, spec: &Spec, categorical: bool) -> Result<Setup> {
    check_level(spec.level)?;
    let reg = regression::Spec { dependent: spec.dependent.clone(), covariates: spec.covariates.clone(), factors: spec.factors.clone(), level: spec.level, blocks: Vec::new(), interactions: Vec::new(), center: false, plots: false, robust: Default::default(), bayes: Default::default(), prior_scale: Default::default(), leave_out: Vec::new() };
    if categorical {
        let (ys, levels) = categories(ds, &spec.dependent)?;
        let cells: Vec<Slot<f64>> = ys.iter().map(|s| match s { Slot::Valid(i) => Slot::Valid(*i as f64), Slot::Empty => Slot::Empty, Slot::UserMissing => Slot::UserMissing }).collect();
        Ok(Setup { pr: regression::prepare_with(ds, &reg, cells)?, levels })
    } else {
        Ok(Setup { pr: regression::prepare(ds, &reg)?, levels: Vec::new() })
    }
}

/// A coefficient table row with the odds ratio (or rate ratio) and its interval.
#[allow(clippy::too_many_arguments)]
fn coef_cells(b: &mut ResultBundle, key: &str, name: &str, est: f64, se: f64, level: f64, ratio: bool, out: &mut Vec<Vec<Cell>>, first: Option<&str>) {
    let z = est / se;
    let pv = norm_two_sided(z);
    let q = norm_quantile(1.0 - (1.0 - level) / 2.0);
    for (f, v) in [("b", est), ("se", se), ("z", z), ("p", pv)] {
        set(b, format!("{key}.{f}"), v);
    }
    let mut row = Vec::new();
    if let Some(c) = first {
        row.push(text(c));
    }
    row.extend([text(name), num(est, 4), num(se, 4), num(z, 3), p(pv)]);
    if ratio {
        let (r, lo, hi) = (est.exp(), (est - q * se).exp(), (est + q * se).exp());
        set(b, format!("{key}.ratio"), r);
        set(b, format!("{key}.ratio.lower"), lo);
        set(b, format!("{key}.ratio.upper"), hi);
        row.extend([num(r, 3), num(lo, 3), num(hi, 3)]);
    }
    out.push(row);
}

fn pseudo_r2(b: &mut ResultBundle, ll: f64, ll0: f64, n: usize) {
    let mcf = 1.0 - ll / ll0;
    let cs = 1.0 - (2.0 * (ll0 - ll) / n as f64).exp();
    let nag = cs / (1.0 - (2.0 * ll0 / n as f64).exp());
    set(b, "mcfadden", mcf);
    set(b, "nagelkerke", nag);
}

// ---------------------------------------------------------------- Ordinal

/// The proportional-odds log-likelihood with gradient and Hessian, parameters (θ₁..θ_{K−1}, β).
fn ordinal_ll(par: &[f64], y: &[usize], x: &[Vec<f64>], k: usize) -> Option<(f64, Vec<f64>, Mat)> {
    let nt = k - 1;
    let np = par.len();
    let theta = &par[..nt];
    if theta.windows(2).any(|w| w[1] <= w[0]) {
        return None;
    }
    let beta = &par[nt..];
    let mut ll = 0.0;
    let mut g = vec![0.0; np];
    let mut h = vec![vec![0.0; np]; np];
    let fpdf = |z: f64| { let f = logistic(z); f * (1.0 - f) };
    let fd = |z: f64| { let f = logistic(z); f * (1.0 - f) * (1.0 - 2.0 * f) };
    for (i, &yi) in y.iter().enumerate() {
        let eta: f64 = beta.iter().enumerate().map(|(j, bj)| bj * x[j][i]).sum();
        let (fa, ga, da) = if yi < nt { let a = theta[yi] - eta; (logistic(a), fpdf(a), fd(a)) } else { (1.0, 0.0, 0.0) };
        let (fc, gc, dc) = if yi > 0 { let c = theta[yi - 1] - eta; (logistic(c), fpdf(c), fd(c)) } else { (0.0, 0.0, 0.0) };
        let pr = fa - fc;
        if pr <= 0.0 {
            return None;
        }
        ll += pr.ln();
        // da/du and dc/du as sparse vectors.
        let mut va = vec![0.0; np];
        let mut vc = vec![0.0; np];
        if yi < nt {
            va[yi] = 1.0;
        }
        if yi > 0 {
            vc[yi - 1] = 1.0;
        }
        for j in 0..beta.len() {
            va[nt + j] = -x[j][i];
            vc[nt + j] = -x[j][i];
        }
        let dp: Vec<f64> = (0..np).map(|u| ga * va[u] - gc * vc[u]).collect();
        for u in 0..np {
            g[u] += dp[u] / pr;
            for v in 0..np {
                h[u][v] += (da * va[u] * va[v] - dc * vc[u] * vc[v]) / pr - dp[u] * dp[v] / (pr * pr);
            }
        }
    }
    Some((ll, g, h))
}

/// Values a model gives each case it used, to save as new variables (PS-99): (name stem, label) for each value, and each
/// case's row with its values in that order.
#[derive(Debug, Default)]
pub struct CaseValues {
    pub values: Vec<(String, String)>,
    pub rows: Vec<(usize, Vec<f64>)>,
}

/// The values to save from an ordinal, multinomial or count regression: each category's predicted probability and the
/// most likely category, or the predicted count and the residual.
pub fn case_values(ds: &Dataset, spec: &Spec, command: &str) -> Result<CaseValues> {
    let mut keep = Some(CaseValues::default());
    let b = match command {
        "ordinal_regression" => ordinal_with(ds, spec, &mut keep)?,
        "multinomial_regression" => multinomial_with(ds, spec, &mut keep)?,
        _ => count_with(ds, spec, &mut keep)?,
    };
    match keep {
        Some(cv) if !cv.rows.is_empty() => Ok(cv),
        _ => Err(Error::Invalid(match b.status {
            Status::Failed { reason } => reason,
            _ => "The model could not be fitted, so there is nothing to save.".into(),
        })),
    }
}

/// The predicted probabilities and most likely category of each case, from a function of its design row.
fn keep_probabilities(keep: &mut Option<CaseValues>, used: &[usize], columns: &[Vec<f64>], cats: &[Level], probs: &dyn Fn(&[f64]) -> Vec<f64>) {
    let Some(cv) = keep.as_mut() else { return };
    let coded = cats.iter().all(|c| c.code.is_some());
    cv.values = cats.iter().enumerate().map(|(j, c)| (format!("PRP{}_", j + 1), format!("Predicted probability of {}", c.label))).collect();
    if coded {
        cv.values.push(("PCAT_".into(), "Most likely category".into()));
    }
    for (i, &row) in used.iter().enumerate() {
        let x: Vec<f64> = columns.iter().map(|c| c[i]).collect();
        let mut v = probs(&x);
        if coded {
            let best = (0..v.len()).max_by(|&a, &c| v[a].total_cmp(&v[c])).unwrap_or(0);
            v.push(cats[best].code.expect("coded"));
        }
        cv.rows.push((row, v));
    }
}

pub fn ordinal(ds: &Dataset, spec: &Spec) -> Result<ResultBundle> {
    ordinal_with(ds, spec, &mut None)
}

fn ordinal_with(ds: &Dataset, spec: &Spec, keep: &mut Option<CaseValues>) -> Result<ResultBundle> {
    let Setup { pr, levels } = setup(ds, spec, true)?;
    let n = pr.y.len();
    let present: Vec<usize> = (0..levels.len()).filter(|&l| pr.y.iter().any(|v| *v as usize == l)).collect();
    let y: Vec<usize> = pr.y.iter().map(|v| present.iter().position(|p| *p == *v as usize).expect("present")).collect();
    let k = present.len();
    let lv = level_text(spec.level);
    let note = format!("Ordinal logistic regression (proportional-odds cumulative logit model, as R's MASS::polr: logit P(Y ≤ j) = θⱼ − xβ, so a positive coefficient means higher categories are more likely), fitted by maximum likelihood. Odds ratios with {lv} Wald intervals. The categories are taken in code order. Cases were used when every variable had a valid value. Computed by PrismStatistics.");
    let mut b = common::bundle(ORDINAL, METHOD_VERSION, format!("Ordinal Logistic Regression: {}", pr.y_label), serde_json::to_value(spec).expect("a spec always serializes"), pr.tally.accounting(pr.total, n), note);
    set_text(&mut b, "y.label", pr.y_label.clone());
    set(&mut b, "n", n as f64);
    set(&mut b, "k", k as f64);
    set(&mut b, "level", spec.level);
    if k < 3 {
        fail(&mut b, format!("An ordinal outcome needs at least three categories among the cases used; {} has {k}. With two, use binary logistic regression.", pr.y_label));
        return Ok(b);
    }
    // Start: thresholds from the cumulative proportions, β = 0.
    let mut start = Vec::new();
    let mut cum = 0.0;
    for j in 0..k - 1 {
        cum += y.iter().filter(|&&v| v == j).count() as f64 / n as f64;
        start.push((cum / (1.0 - cum)).ln());
    }
    let null_ll: f64 = (0..k).map(|j| { let c = y.iter().filter(|&&v| v == j).count() as f64; if c > 0.0 { c * (c / n as f64).ln() } else { 0.0 } }).sum();
    start.extend(vec![0.0; pr.columns.len()]);
    let Some((par, ll, h)) = newton(start, &|p| ordinal_ll(p, &y, &pr.columns, k)) else {
        fail(&mut b, "The model could not be fitted: a predictor may separate the categories perfectly, or the predictors are collinear.");
        return Ok(b);
    };
    let Some(vcov) = invert(&h.iter().map(|r| r.iter().map(|v| -v).collect()).collect()) else {
        fail(&mut b, "The information matrix is singular, so standard errors can't be computed.");
        return Ok(b);
    };
    let mut rows = Vec::new();
    for (j, name) in pr.names.iter().enumerate() {
        let i = k - 1 + j;
        set_text(&mut b, format!("term.{}.label", j + 1), name.clone());
        coef_cells(&mut b, &format!("term.{}", j + 1), name, par[i], vcov[i][i].sqrt(), spec.level, true, &mut rows, None);
    }
    b.tables.push(Table {
        id: "coefficients".into(),
        title: "Coefficients".into(),
        columns: vec!["Predictor".into(), "b".into(), "SE".into(), "z".into(), "p".into(), "Odds ratio".into(), format!("{lv} CI lower"), format!("{lv} CI upper")],
        rows,
        footnotes: vec!["An odds ratio above 1 means higher values of the predictor go with higher categories of the outcome.".into()],
    });
    let mut rows_t = Vec::new();
    for j in 0..k - 1 {
        let name = format!("{} | {}", levels[present[j]].label, levels[present[j + 1]].label);
        set(&mut b, format!("theta.{}", j + 1), par[j]);
        rows_t.push(vec![text(name), num(par[j], 4), num(vcov[j][j].sqrt(), 4)]);
    }
    b.tables.push(Table { id: "thresholds".into(), title: "Thresholds".into(), columns: vec!["Between".into(), "θ".into(), "SE".into()], rows: rows_t, footnotes: Vec::new() });
    // Predicted probabilities at typical profiles (PS-99): P(Y ≤ j) = logistic(θⱼ − xβ).
    let ord_probs = |x: &[f64]| -> Vec<f64> {
        let xb: f64 = x.iter().zip(&par[k - 1..]).map(|(a, c)| a * c).sum();
        let cum: Vec<f64> = (0..k - 1).map(|j| 1.0 / (1.0 + (-(par[j] - xb)).exp())).chain(std::iter::once(1.0)).collect();
        (0..k).map(|j| cum[j] - if j == 0 { 0.0 } else { cum[j - 1] }).collect()
    };
    let cats: Vec<String> = present.iter().map(|&l| levels[l].label.clone()).collect();
    probability_table(&mut b, &profiles(&pr.columns, &pr.owner, &pr.names, pr.pred_labels.len(), spec.covariates.len()), &cats, &ord_probs);
    let cat_levels: Vec<Level> = present.iter().map(|&l| levels[l].clone()).collect();
    keep_probabilities(keep, &pr.used, &pr.columns, &cat_levels, &ord_probs);
    model_fit(&mut b, ll, null_ll, pr.columns.len() as f64, n);
    // Brant's test of proportional odds (PS-198, PS-99).
    match brant(&y, &pr.columns, k) {
        Some((omni, each)) => {
            let mut rows_b = vec![vec![text("Omnibus"), num(omni.0, 3), num(omni.1, 0), common::p(omni.2)]];
            set(&mut b, "brant.chi2", omni.0);
            set(&mut b, "brant.df", omni.1);
            set(&mut b, "brant.p", omni.2);
            for (j, (name, t)) in pr.names.iter().zip(&each).enumerate() {
                set(&mut b, format!("term.{}.brant.chi2", j + 1), t.0);
                set(&mut b, format!("term.{}.brant.p", j + 1), t.2);
                rows_b.push(vec![text(name), num(t.0, 3), num(t.1, 0), common::p(t.2)]);
            }
            b.tables.push(Table {
                id: "brant".into(),
                title: "Test of parallel lines (Brant)".into(),
                columns: vec!["Predictor".into(), "Chi-square".into(), "df".into(), "p".into()],
                rows: rows_b,
                footnotes: vec!["Brant's Wald test of whether each predictor's coefficient is the same in the binary logistic regressions at every cut of the outcome (Brant, 1990). A small p value means the effect changes across the categories, against the proportional-odds assumption.".into()],
            });
            let off: Vec<String> = pr.names.iter().zip(&each).filter(|(_, t)| t.2 < 0.05).map(|(n, t)| format!("{n} (χ²({}) = {}, p {})", apa::num(t.1, 0), apa::num(t.0, 2), apa::p_clause(t.2))).collect();
            let said = format!("Brant's test: χ²({}) = {}, p {}", apa::num(omni.1, 0), apa::num(omni.0, 2), apa::p_clause(omni.2));
            b.diagnostics.push(if omni.2 < 0.05 || !off.is_empty() {
                Diagnostic { id: "parallel".into(), title: "Proportional odds".into(), state: DiagnosticState::ReviewNeeded, message: format!("{said}.{} A predictor's effect differs across the thresholds; consider a multinomial model, or report the binary models at each cut.", if off.is_empty() { String::new() } else { format!(" Effects that differ: {}.", off.join(", ")) }) }
            } else {
                Diagnostic { id: "parallel".into(), title: "Proportional odds".into(), state: DiagnosticState::NoConcernDetected, message: format!("{said}: no predictor's effect differs detectably across the thresholds.") }
            });
        }
        None => b.diagnostics.push(not_assessed("parallel", "Proportional odds", "Brant's test could not be computed: a binary model at one of the cuts could not be fitted (often when a category is rare or a predictor separates the categories). Compare with a multinomial model to check.")),
    }
    Ok(b)
}

/// Profiles for predicted probabilities (PS-99): every numeric predictor at its mean and every categorical one at its
/// reference; then each numeric predictor one SD below and above its mean, and each other category of each categorical
/// predictor, the rest held as in the first. Each is (label, design row without the intercept).
fn profiles(columns: &[Vec<f64>], owner: &[usize], names: &[String], npred: usize, ncov: usize) -> Vec<(String, Vec<f64>)> {
    let m = columns.len();
    let mean = |c: &[f64]| c.iter().sum::<f64>() / c.len() as f64;
    let base: Vec<f64> = (0..m).map(|j| if owner[j] < ncov { mean(&columns[j]) } else { 0.0 }).collect();
    let mut out = vec![(if ncov < npred { "Numeric predictors at their means, categorical at the reference" } else { "Predictors at their means" }.to_string(), base.clone())];
    for j in 0..m {
        let name = names[j].split(" (vs ").next().unwrap_or(&names[j]).to_string();
        if owner[j] < ncov {
            let c = &columns[j];
            let mu = mean(c);
            let sd = (c.iter().map(|v| (v - mu).powi(2)).sum::<f64>() / (c.len() as f64 - 1.0)).sqrt();
            for (w, v) in [("1 SD below the mean", mu - sd), ("1 SD above the mean", mu + sd)] {
                let mut row = base.clone();
                row[j] = v;
                out.push((format!("{name} = {} ({w})", apa::num(v, 2)), row));
            }
        } else {
            let mut row = base.clone();
            row[j] = 1.0;
            out.push((name, row));
        }
    }
    out
}

/// The table of each outcome category's predicted probability at each profile.
fn probability_table(b: &mut ResultBundle, profiles: &[(String, Vec<f64>)], cats: &[String], probs: &dyn Fn(&[f64]) -> Vec<f64>) {
    let mut rows = Vec::new();
    for (r, (label, x)) in profiles.iter().enumerate() {
        let pr = probs(x);
        let mut row = vec![text(label)];
        for (j, v) in pr.iter().enumerate() {
            set(b, format!("prob.{}.{}", r + 1, j + 1), *v);
            row.push(num(*v, 3));
        }
        rows.push(row);
    }
    let mut columns = vec!["Profile".to_string()];
    columns.extend(cats.iter().cloned());
    b.tables.push(Table {
        id: "probabilities".into(),
        title: "Predicted probabilities".into(),
        columns,
        rows,
        footnotes: vec!["Each row is a typical case: numeric predictors at their means and categorical ones at the reference, with one predictor changed. Each row sums to 1.".into()],
    });
}

/// Brant's test (1990) of proportional odds, as R's brant package: a binary logistic regression of y > j at each cut j,
/// the covariance of the stacked estimates (cuts j < l share cases: Cov = (X′WⱼⱼX)⁻¹ X′WⱼₗX (X′WₗₗX)⁻¹ with
/// wⱼₗ = πₗ − πⱼπₗ), and a Wald test that each slope is the same at every cut: all slopes together, then each
/// predictor alone. Returns (chi-square, df, p) for the omnibus test and for each predictor.
fn brant(y: &[usize], cols: &[Vec<f64>], k: usize) -> Option<((f64, f64, f64), Vec<(f64, f64, f64)>)> {
    let n = y.len();
    let p = cols.len();
    let q = p + 1;
    let m = k - 1;
    if p == 0 || m < 2 {
        return None;
    }
    let zero = vec![0.0; n];
    let mut fits = Vec::new();
    for j in 0..m {
        let z: Vec<f64> = y.iter().map(|&v| if v > j { 1.0 } else { 0.0 }).collect();
        let f = super::glm::fit(&z, cols, &zero, super::glm::Family::Binomial, super::glm::Link::Logit)?;
        if f.beta.iter().any(|v| !v.is_finite() || v.abs() > 30.0) {
            return None;
        }
        fits.push(f);
    }
    let xrow = |i: usize| -> Vec<f64> { std::iter::once(1.0).chain(cols.iter().map(|c| c[i])).collect() };
    let mut v = vec![vec![0.0; m * q]; m * q];
    for j in 0..m {
        for l in j..m {
            let block: Mat = if j == l {
                fits[j].xtwx_inv.clone()
            } else {
                let mut mid = vec![vec![0.0; q]; q];
                for i in 0..n {
                    let (pj, pl) = (fits[j].mu[i], fits[l].mu[i]);
                    let w = pl - pj * pl;
                    let x = xrow(i);
                    for a in 0..q {
                        for c in 0..q {
                            mid[a][c] += w * x[a] * x[c];
                        }
                    }
                }
                mul(&mul(&fits[j].xtwx_inv, &mid), &fits[l].xtwx_inv)
            };
            for a in 0..q {
                for c in 0..q {
                    v[j * q + a][l * q + c] = block[a][c];
                    v[l * q + c][j * q + a] = block[a][c];
                }
            }
        }
    }
    let wald = |vars: &[usize]| -> Option<(f64, f64, f64)> {
        let rows: Vec<(usize, usize)> = (1..m).flat_map(|mm| vars.iter().map(move |&a| (mm, a))).collect();
        let idx = |mm: usize, a: usize| mm * q + 1 + a;
        let d: Vec<f64> = rows.iter().map(|&(mm, a)| fits[0].beta[1 + a] - fits[mm].beta[1 + a]).collect();
        let r = rows.len();
        let s: Mat = (0..r)
            .map(|u| {
                (0..r)
                    .map(|w| {
                        let ((m1, a1), (m2, a2)) = (rows[u], rows[w]);
                        v[idx(0, a1)][idx(0, a2)] - v[idx(0, a1)][idx(m2, a2)] - v[idx(m1, a1)][idx(0, a2)] + v[idx(m1, a1)][idx(m2, a2)]
                    })
                    .collect()
            })
            .collect();
        let si = invert(&s)?;
        let x2: f64 = (0..r).map(|u| (0..r).map(|w| d[u] * si[u][w] * d[w]).sum::<f64>()).sum();
        (x2.is_finite() && x2 >= 0.0).then(|| (x2, r as f64, chisq_sf(x2, r as f64)))
    };
    let all: Vec<usize> = (0..p).collect();
    let omni = wald(&all)?;
    let each = (0..p).map(|a| wald(&[a])).collect::<Option<Vec<_>>>()?;
    Some((omni, each))
}

/// The likelihood-ratio test against the intercept-only model, pseudo R² and AIC.
fn model_fit(b: &mut ResultBundle, ll: f64, ll0: f64, df: f64, n: usize) {
    let chi = 2.0 * (ll - ll0);
    let pv = chisq_sf(chi, df);
    for (k, v) in [("loglik", ll), ("loglik.null", ll0), ("chi2", chi), ("df", df), ("p", pv)] {
        set(b, k, v);
    }
    pseudo_r2(b, ll, ll0, n);
    b.tables.push(Table {
        id: "fit".into(),
        title: "Model fit".into(),
        columns: vec!["−2 log-likelihood".into(), "Chi-square".into(), "df".into(), "p".into(), "McFadden R²".into(), "Nagelkerke R²".into()],
        rows: vec![vec![num(-2.0 * ll, 3), num(chi, 3), num(df, 0), p(pv), num(1.0 - ll / ll0, 3), num(b.number("nagelkerke").unwrap_or(f64::NAN), 3)]],
        footnotes: vec!["The chi-square compares the model with one that has no predictors.".into()],
    });
}

// ---------------------------------------------------------------- Multinomial

/// The multinomial log-likelihood with gradient and Hessian; parameters are, for each non-reference category in turn,
/// the intercept then the slopes.
fn multinom_ll(par: &[f64], y: &[usize], x: &[Vec<f64>], k: usize) -> Option<(f64, Vec<f64>, Mat)> {
    let q = x.len() + 1;
    let np = par.len();
    let mut ll = 0.0;
    let mut g = vec![0.0; np];
    let mut h = vec![vec![0.0; np]; np];
    let n = y.len();
    for i in 0..n {
        let xi: Vec<f64> = std::iter::once(1.0).chain(x.iter().map(|c| c[i])).collect();
        let etas: Vec<f64> = (0..k - 1).map(|c| (0..q).map(|j| par[c * q + j] * xi[j]).sum()).collect();
        let mx = etas.iter().copied().fold(0.0f64, f64::max);
        let denom = (-mx).exp() + etas.iter().map(|e| (e - mx).exp()).sum::<f64>();
        let probs: Vec<f64> = etas.iter().map(|e| (e - mx).exp() / denom).collect();
        let p_ref = (-mx).exp() / denom;
        let yi = y[i];
        ll += if yi == 0 { p_ref.ln() } else { probs[yi - 1].ln() };
        for c in 0..k - 1 {
            let ind = if yi == c + 1 { 1.0 } else { 0.0 };
            for j in 0..q {
                g[c * q + j] += (ind - probs[c]) * xi[j];
            }
            for d in 0..k - 1 {
                let w = if c == d { probs[c] * (1.0 - probs[c]) } else { -probs[c] * probs[d] };
                for j in 0..q {
                    for l in 0..q {
                        h[c * q + j][d * q + l] -= w * xi[j] * xi[l];
                    }
                }
            }
        }
    }
    Some((ll, g, h))
}

pub fn multinomial(ds: &Dataset, spec: &Spec) -> Result<ResultBundle> {
    multinomial_with(ds, spec, &mut None)
}

fn multinomial_with(ds: &Dataset, spec: &Spec, keep: &mut Option<CaseValues>) -> Result<ResultBundle> {
    let Setup { pr, levels } = setup(ds, spec, true)?;
    let n = pr.y.len();
    let mut present: Vec<usize> = (0..levels.len()).filter(|&l| pr.y.iter().any(|v| *v as usize == l)).collect();
    let k = present.len();
    let lv = level_text(spec.level);
    let mut b = common::bundle(MULTINOMIAL, METHOD_VERSION, format!("Multinomial Logistic Regression: {}", pr.y_label), serde_json::to_value(spec).expect("a spec always serializes"), pr.tally.accounting(pr.total, n), String::new());
    set_text(&mut b, "y.label", pr.y_label.clone());
    set(&mut b, "n", n as f64);
    set(&mut b, "k", k as f64);
    set(&mut b, "level", spec.level);
    if k < 3 {
        b.method_note = "Multinomial logistic regression.".into();
        fail(&mut b, format!("A multinomial outcome needs at least three categories among the cases used; {} has {k}. With two, use binary logistic regression.", pr.y_label));
        return Ok(b);
    }
    // The reference category goes first.
    if let Some(r) = &spec.reference {
        let pos = present.iter().position(|&l| levels[l].key() == *r || levels[l].label == *r).ok_or_else(|| Error::Invalid(format!("{r} is not a category of {} among the cases used.", pr.y_label)))?;
        let refl = present.remove(pos);
        present.insert(0, refl);
    }
    let ref_label = levels[present[0]].label.clone();
    set_text(&mut b, "reference.label", ref_label.clone());
    b.method_note = format!("Multinomial logistic regression (baseline-category logits against {ref_label}, as R's nnet::multinom), fitted by maximum likelihood. Odds ratios with {lv} Wald intervals; each predictor also has a likelihood-ratio test. Cases were used when every variable had a valid value. Computed by PrismStatistics.");
    let y: Vec<usize> = pr.y.iter().map(|v| present.iter().position(|p| *p == *v as usize).expect("present")).collect();
    let q = pr.columns.len() + 1;
    let fit = |cols: &[Vec<f64>]| -> Option<(Vec<f64>, f64, Mat)> {
        let qq = cols.len() + 1;
        newton(vec![0.0; (k - 1) * qq], &|p| multinom_ll(p, &y, cols, k))
    };
    let null_ll: f64 = (0..k).map(|j| { let c = y.iter().filter(|&&v| v == j).count() as f64; if c > 0.0 { c * (c / n as f64).ln() } else { 0.0 } }).sum();
    let Some((par, ll, h)) = fit(&pr.columns) else {
        fail(&mut b, "The model could not be fitted: a predictor may separate the categories perfectly, or the predictors are collinear.");
        return Ok(b);
    };
    let Some(vcov) = invert(&h.iter().map(|r| r.iter().map(|v| -v).collect()).collect()) else {
        fail(&mut b, "The information matrix is singular (often complete separation), so standard errors can't be computed.");
        return Ok(b);
    };
    let mut rows = Vec::new();
    for c in 0..k - 1 {
        let cl = levels[present[c + 1]].label.clone();
        set_text(&mut b, format!("cat.{}.label", c + 1), cl.clone());
        for j in 0..q {
            let i = c * q + j;
            let name = if j == 0 { "(Intercept)".to_string() } else { pr.names[j - 1].clone() };
            set_text(&mut b, format!("cat.{}.term.{j}.label", c + 1), name.clone());
            coef_cells(&mut b, &format!("cat.{}.term.{j}", c + 1), &name, par[i], vcov[i][i].sqrt(), spec.level, j > 0, &mut rows, Some(if j == 0 { &cl } else { "" }));
            if j == 0 {
                // The intercept has no odds ratio; pad the row.
                if let Some(r) = rows.last_mut() {
                    r.extend([Cell::Empty, Cell::Empty, Cell::Empty]);
                }
            }
        }
    }
    b.tables.push(Table {
        id: "coefficients".into(),
        title: format!("Coefficients (each category against {ref_label})"),
        columns: vec!["Category".into(), "Predictor".into(), "b".into(), "SE".into(), "z".into(), "p".into(), "Odds ratio".into(), format!("{lv} CI lower"), format!("{lv} CI upper")],
        rows,
        footnotes: vec![format!("Odds ratios compare the odds of each category with {ref_label}.")],
    });
    // Likelihood-ratio test of each predictor.
    let mut rows_lr = Vec::new();
    for (pi, pl) in pr.pred_labels.iter().enumerate() {
        let keep: Vec<Vec<f64>> = pr.columns.iter().zip(&pr.owner).filter(|(_, o)| **o != pi).map(|(c, _)| c.clone()).collect();
        let dropped = pr.columns.len() - keep.len();
        if let Some((_, l0, _)) = fit(&keep) {
            let chi = 2.0 * (ll - l0);
            let dfv = (dropped * (k - 1)) as f64;
            let pv = chisq_sf(chi, dfv);
            set(&mut b, format!("lr.{}.chi2", pi + 1), chi);
            set(&mut b, format!("lr.{}.p", pi + 1), pv);
            set_text(&mut b, format!("lr.{}.label", pi + 1), pl.clone());
            rows_lr.push(vec![text(pl), num(chi, 3), num(dfv, 0), p(pv)]);
        }
    }
    b.tables.push(Table { id: "lr".into(), title: "Likelihood-ratio tests".into(), columns: vec!["Predictor".into(), "Chi-square".into(), "df".into(), "p".into()], rows: rows_lr, footnotes: vec!["Each compares the full model with one that leaves out that predictor.".into()] });
    // Predicted probabilities at typical profiles (PS-99), the reference category's from the softmax's 0.
    let mn_probs = |x: &[f64]| -> Vec<f64> {
        let etas: Vec<f64> = std::iter::once(0.0).chain((0..k - 1).map(|c| par[c * q] + x.iter().enumerate().map(|(j, v)| par[c * q + j + 1] * v).sum::<f64>())).collect();
        let mx = etas.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let tot: f64 = etas.iter().map(|e| (e - mx).exp()).sum();
        etas.iter().map(|e| (e - mx).exp() / tot).collect()
    };
    let cats: Vec<String> = present.iter().map(|&l| levels[l].label.clone()).collect();
    probability_table(&mut b, &profiles(&pr.columns, &pr.owner, &pr.names, pr.pred_labels.len(), spec.covariates.len()), &cats, &mn_probs);
    let cat_levels: Vec<Level> = present.iter().map(|&l| levels[l].clone()).collect();
    keep_probabilities(keep, &pr.used, &pr.columns, &cat_levels, &mn_probs);
    model_fit(&mut b, ll, null_ll, ((k - 1) * (q - 1)) as f64, n);
    // Checks (PS-99, PS-198): cases in each outcome category against the predictors, and estimates so large that a
    // predictor separates the categories.
    let counts: Vec<(String, usize)> = (0..k).map(|c| (levels[present[c]].label.clone(), y.iter().filter(|&&v| v == c).count())).collect();
    let (small_label, smallest) = counts.iter().min_by_key(|c| c.1).cloned().unwrap_or_default();
    let per = smallest as f64 / (q - 1).max(1) as f64;
    let listed = counts.iter().map(|(l, c)| format!("{l} {c}")).collect::<Vec<_>>().join(", ");
    b.diagnostics.push(if per < 10.0 && q > 1 {
        Diagnostic { id: "size".into(), title: "Cases per category".into(), state: DiagnosticState::ReviewNeeded, message: format!("Cases in each category: {listed}. The smallest, {small_label}, has {} per predictor term; with fewer than about 10 its coefficients are unstable. Combine rare categories or use fewer predictors.", apa::num(per, 1)) }
    } else {
        Diagnostic { id: "size".into(), title: "Cases per category".into(), state: DiagnosticState::NoConcernDetected, message: format!("Cases in each category: {listed}.") }
    });
    let huge: Vec<String> = (0..k - 1)
        .flat_map(|c| (1..q).map(move |j| (c, j)))
        .filter(|&(c, j)| { let i = c * q + j; par[i].abs() > 10.0 || vcov[i][i].sqrt() > 30.0 })
        .map(|(c, j)| format!("{} for {}", pr.names[j - 1], levels[present[c + 1]].label))
        .collect();
    b.diagnostics.push(if huge.is_empty() {
        Diagnostic { id: "separation".into(), title: "Separation".into(), state: DiagnosticState::NoConcernDetected, message: "No coefficient or standard error is implausibly large.".into() }
    } else {
        Diagnostic { id: "separation".into(), title: "Separation".into(), state: DiagnosticState::ReviewNeeded, message: format!("Implausibly large estimates or standard errors: {}. A predictor (nearly) separates a category from the reference, so its odds ratio and test can't be trusted. Combine categories or remove the predictor.", huge.join(", ")) }
    });
    Ok(b)
}

// ---------------------------------------------------------------- Count

/// log Γ, from the shared crate.
fn lgamma(x: f64) -> f64 {
    prismqda_stats::dist::ln_gamma(x)
}

fn digamma(mut x: f64) -> f64 {
    let mut r = 0.0;
    while x < 6.0 {
        r -= 1.0 / x;
        x += 1.0;
    }
    let f = 1.0 / (x * x);
    r + x.ln() - 0.5 / x - f * (1.0 / 12.0 - f * (1.0 / 120.0 - f * (1.0 / 252.0 - f * (1.0 / 240.0 - f / 132.0))))
}

fn trigamma(mut x: f64) -> f64 {
    let mut r = 0.0;
    while x < 6.0 {
        r += 1.0 / (x * x);
        x += 1.0;
    }
    let f = 1.0 / (x * x);
    r + 1.0 / x + f / 2.0 + f / x * (1.0 / 6.0 - f * (1.0 / 30.0 - f * (1.0 / 42.0 - f / 30.0)))
}

/// IRLS for a log-link GLM with variance μ + μ²/θ (θ = ∞ is Poisson). Returns β (intercept first), its covariance and μ.
fn irls(y: &[f64], x: &[Vec<f64>], offset: &[f64], theta: f64, start: Option<Vec<f64>>) -> Option<(Vec<f64>, Mat, Vec<f64>)> {
    let n = y.len();
    let q = x.len() + 1;
    let row = |i: usize| -> Vec<f64> { std::iter::once(1.0).chain(x.iter().map(|c| c[i])).collect() };
    let mut eta: Vec<f64> = match &start {
        Some(b) => (0..n).map(|i| row(i).iter().zip(b).map(|(a, c)| a * c).sum::<f64>() + offset[i]).collect(),
        None => y.iter().map(|v| (v + 0.1).ln()).collect(),
    };
    let mut beta = vec![0.0; q];
    let mut xtwx_inv = vec![vec![0.0; q]; q];
    let mut dev_old = f64::INFINITY;
    for _ in 0..100 {
        let mu: Vec<f64> = eta.iter().map(|e| e.exp()).collect();
        let w: Vec<f64> = mu.iter().map(|m| if theta.is_finite() { m / (1.0 + m / theta) } else { *m }).collect();
        let z: Vec<f64> = (0..n).map(|i| eta[i] - offset[i] + (y[i] - mu[i]) / mu[i]).collect();
        let mut xtwx = vec![vec![0.0; q]; q];
        let mut xtwz = vec![0.0; q];
        for i in 0..n {
            let r = row(i);
            for a in 0..q {
                xtwz[a] += w[i] * r[a] * z[i];
                for c in 0..q {
                    xtwx[a][c] += w[i] * r[a] * r[c];
                }
            }
        }
        xtwx_inv = invert(&xtwx)?;
        beta = xtwx_inv.iter().map(|r| r.iter().zip(&xtwz).map(|(a, c)| a * c).sum()).collect();
        eta = (0..n).map(|i| row(i).iter().zip(&beta).map(|(a, c)| a * c).sum::<f64>() + offset[i]).collect();
        let mu: Vec<f64> = eta.iter().map(|e| e.exp()).collect();
        let dev = deviance(y, &mu, theta);
        if (dev - dev_old).abs() < 1e-12 * (dev.abs() + 0.1) {
            break;
        }
        dev_old = dev;
    }
    let mu = eta.iter().map(|e| e.exp()).collect();
    Some((beta, xtwx_inv, mu))
}

fn deviance(y: &[f64], mu: &[f64], theta: f64) -> f64 {
    y.iter()
        .zip(mu)
        .map(|(&yi, &m)| {
            let t = if yi > 0.0 { yi * (yi / m).ln() } else { 0.0 };
            if theta.is_finite() { 2.0 * (t - (yi + theta) * ((yi + theta) / (m + theta)).ln()) } else { 2.0 * (t - (yi - m)) }
        })
        .sum()
}

fn count_ll(y: &[f64], mu: &[f64], theta: f64) -> f64 {
    y.iter()
        .zip(mu)
        .map(|(&yi, &m)| {
            if theta.is_finite() {
                lgamma(theta + yi) - lgamma(theta) - lgamma(yi + 1.0) + theta * (theta / (theta + m)).ln() + yi * (m / (theta + m)).ln()
            } else {
                yi * m.ln() - m - lgamma(yi + 1.0)
            }
        })
        .sum()
}

/// MASS::theta.ml: the maximum likelihood θ given μ.
fn theta_ml(y: &[f64], mu: &[f64]) -> f64 {
    let n = y.len() as f64;
    let mut t = n / y.iter().zip(mu).map(|(yi, m)| (yi / m - 1.0).powi(2)).sum::<f64>();
    for _ in 0..100 {
        let score: f64 = y.iter().zip(mu).map(|(&yi, &m)| digamma(t + yi) - digamma(t) + t.ln() + 1.0 - (t + m).ln() - (yi + t) / (m + t)).sum();
        let info: f64 = y.iter().zip(mu).map(|(&yi, &m)| -trigamma(t + yi) + trigamma(t) - 1.0 / t + 2.0 / (m + t) - (yi + t) / ((m + t) * (m + t))).sum();
        let step = score / info;
        t += step;
        if t <= 0.0 {
            t = 1e-4;
        }
        if step.abs() < 1e-12 * t {
            break;
        }
    }
    t
}

/// log(logistic(g)), without overflow.
fn log_logistic(g: f64) -> f64 {
    if g >= 0.0 { -(-g).exp().ln_1p() } else { g - g.exp().ln_1p() }
}

/// A zero-inflated or hurdle count model (PS-99), as R's pscl::zeroinfl and pscl::hurdle with the same predictors in both
/// parts: maximum likelihood by Newton's method on numerical derivatives, from the plain model's estimates.
#[allow(clippy::too_many_arguments)]
fn two_part(b: &mut ResultBundle, spec: &Spec, y: &[f64], columns: &[Vec<f64>], names: &[String], y_label: &str, offset: &[f64], nb: bool, exposure: Option<&str>) -> Option<Vec<f64>> {
    let hurdle = spec.zeros == Zeros::Hurdle;
    let n = y.len();
    let p = columns.len() + 1;
    let x: Vec<Vec<f64>> = (0..n).map(|i| std::iter::once(1.0).chain(columns.iter().map(|c| c[i])).collect()).collect();
    let dot = |a: &[f64], c: &[f64]| a.iter().zip(c).map(|(u, v)| u * v).sum::<f64>();
    // The count distribution's log probability of y, and of 0.
    let ln_f = |yi: f64, mu: f64, theta: f64| -> f64 {
        if theta.is_finite() {
            lgamma(yi + theta) - lgamma(theta) - lgamma(yi + 1.0) + theta * (theta / (theta + mu)).ln() + yi * (mu / (theta + mu)).ln()
        } else {
            yi * mu.ln() - mu - lgamma(yi + 1.0)
        }
    };
    let ln_f0 = |mu: f64, theta: f64| -> f64 { if theta.is_finite() { theta * (theta / (theta + mu)).ln() } else { -mu } };
    // Each case's log-likelihood; parameters β (count), γ (zero part), then log θ.
    let case_ll = |par: &[f64], i: usize| -> f64 {
        let theta = if par.len() > 2 * p { par[2 * p].exp() } else { f64::INFINITY };
        let mu = (dot(&par[..p], &x[i]) + offset[i]).exp();
        let g = dot(&par[p..2 * p], &x[i]);
        let (lp, lq) = (log_logistic(g), log_logistic(-g));
        if hurdle {
            if y[i] == 0.0 { lq } else { lp + ln_f(y[i], mu, theta) - (-ln_f0(mu, theta).exp()).ln_1p() }
        } else if y[i] == 0.0 {
            let (a, c) = (lp, lq + ln_f0(mu, theta));
            a.max(c) + (-(a - c).abs()).exp().ln_1p()
        } else {
            lq + ln_f(y[i], mu, theta)
        }
    };
    let nll = |par: &[f64]| -> f64 { -2.0 * (0..n).map(|i| case_ll(par, i)).sum::<f64>() };
    let dist = if nb { "negative binomial" } else { "Poisson" };
    let kind = if hurdle { "Hurdle" } else { "Zero-Inflated" };
    b.title = format!("{kind} {} Regression: {}", if nb { "Negative Binomial" } else { "Poisson" }, y_label);
    b.method_note = format!(
        "{} {dist} regression with a log link{}: {} The same predictors enter both parts. Fitted by maximum likelihood (Newton's method on numerical derivatives), as R's pscl::{}. Wald z tests and {} intervals. Cases were used when every variable had a valid value. Computed by PrismStatistics.",
        if hurdle { "Hurdle" } else { "Zero-inflated" },
        exposure.map_or(String::new(), |e| format!(" and log({e}) as an offset")),
        if hurdle { "a logistic model of whether a count is above zero, and a zero-truncated count model for the counts above zero." } else { "a logistic model of whether a zero is an extra (structural) zero, mixed with a count model whose own zeros are possible too." },
        if hurdle { "hurdle" } else { "zeroinfl" },
        level_text(spec.level)
    );
    set_text(b, "zeros", if hurdle { "hurdle" } else { "inflated" });
    // Start: the plain model's β, a zero part with only its intercept, and θ = 1.
    let Some((beta0, _, mu0)) = irls(y, &columns, offset, f64::INFINITY, None) else {
        fail(b, "The model could not be fitted: the predictors may be collinear, or the counts are all zero.");
        return None;
    };
    let zeros = y.iter().filter(|v| **v == 0.0).count() as f64;
    let mut x0 = beta0.clone();
    let share = if hurdle { (n as f64 - zeros) / n as f64 } else { ((zeros - mu0.iter().map(|m| (-m).exp()).sum::<f64>()) / n as f64).clamp(0.05, 0.95) };
    x0.push((share / (1.0 - share)).ln());
    x0.extend(vec![0.0; p - 1]);
    if zeros == 0.0 || zeros == n as f64 {
        fail(b, format!("{} has {} zeros, so there is no zero part to model.", y_label, if zeros == 0.0 { "no" } else { "only" }));
        return None;
    }
    // The Poisson version first; a negative binomial one then starts from it at several values of θ and keeps the best.
    let Some((pois, pois_dev)) = super::glmm::minimize(&nll, x0, f64::NEG_INFINITY) else {
        fail(b, "The model could not be fitted.");
        return None;
    };
    let (par, dev) = if nb {
        let fits: Vec<(Vec<f64>, f64)> = [-1.0f64, 0.0, 1.0, 3.0]
            .iter()
            .filter_map(|lt| {
                let mut start = pois.clone();
                start.push(*lt);
                super::glmm::minimize(&nll, start, f64::NEG_INFINITY)
            })
            .filter(|(_, d)| d.is_finite())
            .collect();
        match fits.into_iter().min_by(|a, c| a.1.total_cmp(&c.1)) {
            Some(best) => best,
            None => {
                fail(b, "The model could not be fitted.");
                return None;
            }
        }
    } else {
        (pois, pois_dev)
    };
    let h = super::glmm::hessian(&nll, &par);
    let Some(cov) = invert(&h).map(|m| m.iter().map(|r| r.iter().map(|v| 2.0 * v).collect::<Vec<f64>>()).collect::<Mat>()).filter(|c| (0..par.len()).all(|i| c[i][i] > 0.0)) else {
        fail(b, "The information matrix couldn't be inverted: a predictor may separate the zeros perfectly, or the predictors are collinear.");
        return None;
    };
    let ll = -dev / 2.0;
    let npar = par.len();
    let lv = level_text(spec.level);
    let name_of = |j: usize| if j == 0 { "(Intercept)".to_string() } else { names[j - 1].clone() };
    let mut rows = Vec::new();
    for j in 0..p {
        set_text(b, format!("count.term.{j}.label"), name_of(j));
        coef_cells(b, &format!("count.term.{j}"), &name_of(j), par[j], cov[j][j].sqrt(), spec.level, true, &mut rows, None);
    }
    b.tables.push(Table {
        id: "count".into(),
        title: if hurdle { "Count model (counts above zero)".into() } else { "Count model".into() },
        columns: vec!["Predictor".into(), "b".into(), "SE".into(), "z".into(), "p".into(), "Rate ratio".into(), format!("{lv} CI lower"), format!("{lv} CI upper")],
        rows,
        footnotes: vec![if hurdle { "Effects on the expected count among counts above zero (before truncation).".into() } else { "Effects on the expected count of the count part, for cases that are not structural zeros.".into() }],
    });
    let mut rows_z = Vec::new();
    for j in 0..p {
        set_text(b, format!("zero.term.{j}.label"), name_of(j));
        coef_cells(b, &format!("zero.term.{j}"), &name_of(j), par[p + j], cov[p + j][p + j].sqrt(), spec.level, true, &mut rows_z, None);
    }
    b.tables.push(Table {
        id: "zero".into(),
        title: if hurdle { "Hurdle model (a count above zero)".into() } else { "Zero-inflation model (an extra zero)".into() },
        columns: vec!["Predictor".into(), "b".into(), "SE".into(), "z".into(), "p".into(), "Odds ratio".into(), format!("{lv} CI lower"), format!("{lv} CI upper")],
        rows: rows_z,
        footnotes: vec![if hurdle { "Logistic: an odds ratio above 1 means a count above zero is more likely.".into() } else { "Logistic: an odds ratio above 1 means an extra (structural) zero is more likely.".into() }],
    });
    // The zeros the model expects, against those seen; and the plain model's AIC, for comparison.
    let expected_zeros: f64 = (0..n)
        .map(|i| {
            let theta = if nb { par[2 * p].exp() } else { f64::INFINITY };
            let mu = (dot(&par[..p], &x[i]) + offset[i]).exp();
            let pz = 1.0 / (1.0 + (-dot(&par[p..2 * p], &x[i])).exp());
            if hurdle { 1.0 - pz } else { pz + (1.0 - pz) * ln_f0(mu, theta).exp() }
        })
        .sum();
    let aic = dev + 2.0 * npar as f64;
    for (k, v) in [("loglik", ll), ("aic", aic), ("n", n as f64), ("zeros.observed", zeros), ("zeros.expected", expected_zeros)] {
        set(b, k, v);
    }
    let mut rows_f = vec![vec![text("Log-likelihood"), num(ll, 3)], vec![text("AIC"), num(aic, 3)], vec![text("Parameters"), common::count(npar)]];
    if nb {
        let theta = par[2 * p].exp();
        set(b, "theta", theta);
        rows_f.push(vec![text("θ (dispersion)"), num(theta, 4)]);
    }
    rows_f.push(vec![text("Zeros observed"), common::count(zeros as usize)]);
    rows_f.push(vec![text("Zeros expected by the model"), num(expected_zeros, 1)]);
    let plain_theta = if nb { theta_ml(y, &mu0) } else { f64::INFINITY };
    if let Some((_, _, mu1)) = irls(y, &columns, offset, plain_theta, Some(beta0)) {
        let plain_aic = -2.0 * count_ll(y, &mu1, plain_theta) + 2.0 * (p + usize::from(nb)) as f64;
        set(b, "plain.aic", plain_aic);
        rows_f.push(vec![text(format!("AIC without the zero part ({dist})")), num(plain_aic, 3)]);
    }
    b.tables.push(Table { id: "fit".into(), title: "Model fit".into(), columns: vec!["Statistic".into(), "Value".into()], rows: rows_f, footnotes: vec!["A lower AIC fits better for its number of parameters.".into()] });
    // Each case's expected count: (1 − π)μ with zero-inflation; p μ / (1 − f(0)) past a hurdle.
    let theta = if nb { par[2 * p].exp() } else { f64::INFINITY };
    Some(
        (0..n)
            .map(|i| {
                let mu = (dot(&par[..p], &x[i]) + offset[i]).exp();
                let pz = 1.0 / (1.0 + (-dot(&par[p..2 * p], &x[i])).exp());
                if hurdle { pz * mu / (1.0 - ln_f0(mu, theta).exp()) } else { (1.0 - pz) * mu }
            })
            .collect(),
    )
}

pub fn count(ds: &Dataset, spec: &Spec) -> Result<ResultBundle> {
    count_with(ds, spec, &mut None)
}

fn count_with(ds: &Dataset, spec: &Spec, keep: &mut Option<CaseValues>) -> Result<ResultBundle> {
    let Setup { mut pr, .. } = setup(ds, spec, false)?;
    // The exposure, on the same cases (cases without it are dropped too).
    let mut offset = vec![0.0; pr.y.len()];
    let mut exposure_label = None;
    if let Some(e) = &spec.exposure {
        let cells = numeric(ds, e)?;
        let keep: Vec<bool> = pr.used.iter().map(|&r| matches!(cells[r], Slot::Valid(v) if v > 0.0)).collect();
        if keep.iter().any(|k| !k) {
            let idx: Vec<usize> = (0..pr.used.len()).filter(|&i| keep[i]).collect();
            pr.y = idx.iter().map(|&i| pr.y[i]).collect();
            pr.columns = pr.columns.iter().map(|c| idx.iter().map(|&i| c[i]).collect()).collect();
            pr.used = idx.iter().map(|&i| pr.used[i]).collect();
        }
        offset = pr.used.iter().map(|&r| cells[r].value().expect("checked").ln()).collect();
        exposure_label = Some(ds.variable(e)?.display_name().to_string());
    }
    let n = pr.y.len();
    let nb = spec.family == Family::NegativeBinomial;
    let lv = level_text(spec.level);
    let note = format!(
        "{} regression with a log link{}, fitted by {}. Rate ratios with {lv} Wald intervals. Cases were used when every variable had a valid value. Computed by PrismStatistics.",
        if nb { "Negative binomial" } else { "Poisson" },
        exposure_label.as_ref().map_or(String::new(), |e| format!(" and log({e}) as an offset, so coefficients are effects on the rate per unit of {e}")),
        if nb { "iteratively reweighted least squares alternating with the maximum likelihood estimate of θ (as R's MASS::glm.nb); the variance is μ + μ²/θ" } else { "iteratively reweighted least squares (as R's glm)" }
    );
    let mut b = common::bundle(COUNT, METHOD_VERSION, format!("{} Regression: {}", if nb { "Negative Binomial" } else { "Poisson" }, pr.y_label), serde_json::to_value(spec).expect("a spec always serializes"), pr.tally.accounting(pr.total, n), note);
    set_text(&mut b, "y.label", pr.y_label.clone());
    set_text(&mut b, "family", if nb { "negative binomial" } else { "Poisson" });
    set(&mut b, "n", n as f64);
    set(&mut b, "level", spec.level);
    if pr.y.iter().any(|v| *v < 0.0 || v.fract() != 0.0) {
        fail(&mut b, format!("{} must be counts: whole numbers of zero or more.", pr.y_label));
        return Ok(b);
    }
    if spec.zeros != Zeros::None {
        if let Some(fitted) = two_part(&mut b, spec, &pr.y, &pr.columns, &pr.names, &pr.y_label, &offset, nb, exposure_label.as_deref()) {
            if let Some(cv) = keep.as_mut() {
                cv.values = vec![("PRE_".into(), "Predicted count (the mean of both parts)".into()), ("RES_".into(), "Residual (count minus predicted)".into())];
                cv.rows = pr.used.iter().enumerate().map(|(i, &row)| (row, vec![fitted[i], pr.y[i] - fitted[i]])).collect();
            }
        }
        return Ok(b);
    }
    let fit = |cols: &[Vec<f64>]| -> Option<(Vec<f64>, Mat, Vec<f64>, f64)> {
        let (mut beta, mut v, mut mu) = irls(&pr.y, cols, &offset, f64::INFINITY, None)?;
        if !nb {
            return Some((beta, v, mu, f64::INFINITY));
        }
        let mut theta = theta_ml(&pr.y, &mu);
        for _ in 0..50 {
            let (b2, v2, m2) = irls(&pr.y, cols, &offset, theta, Some(beta.clone()))?;
            let t2 = theta_ml(&pr.y, &m2);
            let done = (t2 - theta).abs() < 1e-10 * theta && b2.iter().zip(&beta).all(|(a, c)| (a - c).abs() < 1e-10);
            beta = b2;
            v = v2;
            mu = m2;
            theta = t2;
            if done {
                break;
            }
        }
        Some((beta, v, mu, theta))
    };
    let Some((beta, vcov, mu, theta)) = fit(&pr.columns) else {
        fail(&mut b, "The model could not be fitted: the predictors may be collinear, or the counts are all zero.");
        return Ok(b);
    };
    let ll = count_ll(&pr.y, &mu, theta);
    if let Some(cv) = keep.as_mut() {
        cv.values = vec![("PRE_".into(), "Predicted count".into()), ("RES_".into(), "Residual (count minus predicted)".into())];
        cv.rows = pr.used.iter().enumerate().map(|(i, &row)| (row, vec![mu[i], pr.y[i] - mu[i]])).collect();
    }
    let mut rows = Vec::new();
    for j in 0..beta.len() {
        let name = if j == 0 { "(Intercept)".to_string() } else { pr.names[j - 1].clone() };
        set_text(&mut b, format!("term.{j}.label"), name.clone());
        coef_cells(&mut b, &format!("term.{j}"), &name, beta[j], vcov[j][j].sqrt(), spec.level, j > 0, &mut rows, None);
        if j == 0 {
            if let Some(r) = rows.last_mut() {
                r.extend([Cell::Empty, Cell::Empty, Cell::Empty]);
            }
        }
    }
    b.tables.push(Table {
        id: "coefficients".into(),
        title: "Coefficients".into(),
        columns: vec!["Predictor".into(), "b".into(), "SE".into(), "z".into(), "p".into(), "Rate ratio".into(), format!("{lv} CI lower"), format!("{lv} CI upper")],
        rows,
        footnotes: vec!["A rate ratio is the factor by which the expected count changes for a one-unit increase (or against the reference category).".into()],
    });
    let dev = deviance(&pr.y, &mu, theta);
    let df_res = (n - beta.len()) as f64;
    let pearson: f64 = pr.y.iter().zip(&mu).map(|(yi, m)| (yi - m).powi(2) / if theta.is_finite() { m + m * m / theta } else { *m }).sum();
    let k_par = beta.len() as f64 + if nb { 1.0 } else { 0.0 };
    let aic = -2.0 * ll + 2.0 * k_par;
    for (kk, v) in [("deviance", dev), ("df.residual", df_res), ("pearson", pearson), ("dispersion", pearson / df_res), ("loglik", ll), ("aic", aic)] {
        set(&mut b, kk, v);
    }
    if nb {
        set(&mut b, "theta", theta);
    }
    // The model against the intercept-only model (θ re-estimated for the negative binomial).
    if let Some((_, _, mu0, th0)) = fit(&[]) {
        let ll0 = count_ll(&pr.y, &mu0, th0);
        let chi = 2.0 * (ll - ll0);
        let dfm = (beta.len() - 1) as f64;
        set(&mut b, "chi2", chi);
        set(&mut b, "df", dfm);
        set(&mut b, "p", chisq_sf(chi, dfm));
    }
    let mut rows_f = vec![vec![text("Deviance"), num(dev, 3), num(df_res, 0)], vec![text("Pearson chi-square"), num(pearson, 3), num(df_res, 0)], vec![text("Log-likelihood"), num(ll, 3), Cell::Empty], vec![text("AIC"), num(aic, 3), Cell::Empty]];
    if nb {
        rows_f.push(vec![text("θ (dispersion)"), num(theta, 4), Cell::Empty]);
    }
    if let (Some(c), Some(d), Some(pv)) = (b.number("chi2"), b.number("df"), b.number("p")) {
        rows_f.push(vec![text(format!("Likelihood-ratio chi-square ({} df), p {}", apa::df(d), apa::p_clause(pv))), num(c, 3), Cell::Empty]);
    }
    b.tables.push(Table { id: "fit".into(), title: "Model fit".into(), columns: vec!["Statistic".into(), "Value".into(), "df".into()], rows: rows_f, footnotes: Vec::new() });
    let disp = pearson / df_res;
    if !nb {
        b.diagnostics.push(if disp > 1.5 {
            crate::result::Diagnostic { id: "dispersion".into(), title: "Overdispersion".into(), state: crate::result::DiagnosticState::ReviewNeeded, message: format!("The Pearson chi-square is {} times its degrees of freedom: the counts vary more than a Poisson model allows, so its standard errors are too small. A negative binomial model is one click away.", apa::num(disp, 2)) }
        } else {
            crate::result::Diagnostic { id: "dispersion".into(), title: "Overdispersion".into(), state: crate::result::DiagnosticState::NoConcernDetected, message: format!("Pearson chi-square / df = {}.", apa::num(disp, 2)) }
        });
    }
    Ok(b)
}
