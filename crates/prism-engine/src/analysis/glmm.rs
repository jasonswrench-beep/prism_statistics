//! Generalized linear mixed models (`mixed.glmm`): a 0/1 outcome (logistic) or a count (Poisson, log link, with an
//! optional offset), fixed effects as in regression, and a random intercept for each group of one grouping variable.
//!
//! Estimation is maximum likelihood, as R's lme4::glmer: the marginal likelihood integrates each group's random
//! intercept u ~ N(0, σ²) out by the Laplace approximation (glmer's default, `nAGQ = 1`) or by adaptive Gauss-Hermite
//! quadrature with more points (`nAGQ` > 1), centred at each group's conditional mode and scaled by its curvature. The
//! fixed effects and log σ are found by Newton's method on numerical derivatives of the approximate log-likelihood.
//! Standard errors come from the inverse of its Hessian in (β, σ), the fixed effects' block, as glmer's `vcov` (from the
//! Hessian) gives them; tests are Wald z tests.
//!
//! Random slopes and crossed or nested grouping variables are not offered here.

#![allow(clippy::needless_range_loop)]

use prismqda_stats::dist::{chisq_sf, ln_gamma, norm_quantile, norm_two_sided};
use serde::{Deserialize, Serialize};

use super::common::{self, *};
use super::glm::{self as glm_fit, Link};
use super::linalg::{invert, Mat};
use super::regression::{self, Factor};
use crate::apa;
use crate::error::{Error, Result};
use crate::model::Dataset;
use crate::result::{Cell, Diagnostic, DiagnosticState, ResultBundle, Table};

pub const METHOD_ID: &str = "mixed.glmm";
pub const METHOD_VERSION: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Family {
    #[default]
    Binomial,
    Poisson,
}

fn one() -> usize {
    1
}
fn d_level() -> f64 {
    0.95
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spec {
    pub dependent: String,
    #[serde(default)]
    pub covariates: Vec<String>,
    #[serde(default)]
    pub factors: Vec<Factor>,
    /// The grouping variable.
    pub group: String,
    #[serde(default)]
    pub family: Family,
    /// Poisson: an offset variable, entered as it is (the log of an exposure).
    #[serde(default)]
    pub offset: Option<String>,
    /// Quadrature points per group: 1 is the Laplace approximation.
    #[serde(default = "one")]
    pub quadrature: usize,
    #[serde(default = "d_level")]
    pub level: f64,
}

/// Gauss-Hermite nodes and weights for ∫ e^{−x²} f(x) dx (Golub and Welsch's values by Newton on the Hermite
/// polynomials, as Numerical Recipes' gauher).
pub(crate) fn gauss_hermite(n: usize) -> (Vec<f64>, Vec<f64>) {
    if n == 1 {
        return (vec![0.0], vec![std::f64::consts::PI.sqrt()]);
    }
    let pim4 = std::f64::consts::PI.powf(-0.25);
    let m = n.div_ceil(2);
    let (mut x, mut w) = (vec![0.0; n], vec![0.0; n]);
    let mut z = 0.0f64;
    for i in 0..m {
        z = match i {
            0 => (2.0 * n as f64 + 1.0).sqrt() - 1.85575 * (2.0 * n as f64 + 1.0).powf(-1.0 / 6.0),
            1 => z - 1.14 * (n as f64).powf(0.426) / z,
            2 => 1.86 * z - 0.86 * x[0],
            3 => 1.91 * z - 0.91 * x[1],
            _ => 2.0 * z - x[i - 2],
        };
        let mut pp = 0.0;
        for _ in 0..100 {
            let (mut p1, mut p2) = (pim4, 0.0);
            for j in 0..n {
                let p3 = p2;
                p2 = p1;
                p1 = z * (2.0 / (j as f64 + 1.0)).sqrt() * p2 - (j as f64 / (j as f64 + 1.0)).sqrt() * p3;
            }
            pp = (2.0 * n as f64).sqrt() * p2;
            let z1 = z;
            z = z1 - p1 / pp;
            if (z - z1).abs() <= 1e-15 {
                break;
            }
        }
        x[i] = z;
        x[n - 1 - i] = -z;
        w[i] = 2.0 / (pp * pp);
        w[n - 1 - i] = w[i];
    }
    (x, w)
}

struct Cluster {
    y: Vec<f64>,
    /// The fixed part's design rows, intercept first.
    x: Mat,
    offset: Vec<f64>,
    /// Σ log y! for Poisson (the constant in its log-likelihood).
    constant: f64,
}

/// The conditional log-likelihood of one group given η = xβ + offset and its intercept u, with its first two
/// derivatives in u.
fn cond(fam: Family, c: &Cluster, eta0: &[f64], u: f64) -> (f64, f64, f64) {
    let (mut l, mut d1, mut d2) = (-c.constant, 0.0, 0.0);
    for j in 0..c.y.len() {
        let e = eta0[j] + u;
        match fam {
            Family::Binomial => {
                // log(1 + e^η), stably.
                let soft = if e > 0.0 { e + (-e).exp().ln_1p() } else { e.exp().ln_1p() };
                let mu = 1.0 / (1.0 + (-e).exp());
                l += c.y[j] * e - soft;
                d1 += c.y[j] - mu;
                d2 -= mu * (1.0 - mu);
            }
            Family::Poisson => {
                let mu = e.exp();
                l += c.y[j] * e - mu;
                d1 += c.y[j] - mu;
                d2 -= mu;
            }
        }
    }
    (l, d1, d2)
}

/// −2 × the approximate marginal log-likelihood at (β, log σ).
fn deviance(fam: Family, cl: &[Cluster], par: &[f64], gh: &(Vec<f64>, Vec<f64>)) -> f64 {
    let p = par.len() - 1;
    let sigma = par[p].exp();
    let s2 = sigma * sigma;
    let mut total = 0.0;
    for c in cl {
        let eta0: Vec<f64> = (0..c.y.len()).map(|j| c.offset[j] + (0..p).map(|a| c.x[j][a] * par[a]).sum::<f64>()).collect();
        // The conditional mode of u, by Newton's method.
        let mut u = 0.0;
        let mut curv = 1.0;
        for _ in 0..100 {
            let (_, d1, d2) = cond(fam, c, &eta0, u);
            let g = d1 - u / s2;
            let h = d2 - 1.0 / s2;
            curv = -h;
            let step = g / h;
            u -= step;
            if step.abs() < 1e-13 * (1.0 + u.abs()) {
                break;
            }
        }
        let (_, _, d2) = cond(fam, c, &eta0, u);
        curv = curv.max(-d2 + 1.0 / s2);
        let sd = 1.0 / curv.sqrt();
        // log ∫ exp(ℓ(v)) φ(v; 0, σ) dv ≈ log(√2 sd) + log Σ w e^{x²} exp(ℓ(û + √2 sd x)) φ(...)
        let terms: Vec<f64> = gh
            .0
            .iter()
            .zip(&gh.1)
            .map(|(x, w)| {
                let v = u + std::f64::consts::SQRT_2 * sd * x;
                let (l, _, _) = cond(fam, c, &eta0, v);
                w.ln() + x * x + l - 0.5 * (2.0 * std::f64::consts::PI * s2).ln() - v * v / (2.0 * s2)
            })
            .collect();
        let top = terms.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        let lse = top + terms.iter().map(|t| (t - top).exp()).sum::<f64>().ln();
        total += (std::f64::consts::SQRT_2 * sd).ln() + lse;
    }
    -2.0 * total
}

fn gradient(f: &dyn Fn(&[f64]) -> f64, x: &[f64]) -> Vec<f64> {
    (0..x.len())
        .map(|i| {
            let h = 1e-5 * (1.0 + x[i].abs());
            let (mut a, mut b) = (x.to_vec(), x.to_vec());
            a[i] += h;
            b[i] -= h;
            (f(&a) - f(&b)) / (2.0 * h)
        })
        .collect()
}

pub(crate) fn hessian(f: &dyn Fn(&[f64]) -> f64, x: &[f64]) -> Mat {
    let k = x.len();
    let f0 = f(x);
    let h: Vec<f64> = x.iter().map(|v| 1e-4 * (1.0 + v.abs())).collect();
    let mut m = vec![vec![0.0; k]; k];
    for i in 0..k {
        let mut a = x.to_vec();
        a[i] += h[i];
        let mut b = x.to_vec();
        b[i] -= h[i];
        m[i][i] = (f(&a) - 2.0 * f0 + f(&b)) / (h[i] * h[i]);
        for j in 0..i {
            let at = |si: f64, sj: f64| {
                let mut v = x.to_vec();
                v[i] += si * h[i];
                v[j] += sj * h[j];
                f(&v)
            };
            let v = (at(1.0, 1.0) - at(1.0, -1.0) - at(-1.0, 1.0) + at(-1.0, -1.0)) / (4.0 * h[i] * h[j]);
            m[i][j] = v;
            m[j][i] = v;
        }
    }
    m
}

/// Newton's method with step-halving on numerical derivatives. Returns the minimum, or None.
pub(crate) fn minimize(f: &dyn Fn(&[f64]) -> f64, mut x: Vec<f64>, floor: f64) -> Option<(Vec<f64>, f64)> {
    let k = x.len();
    let mut fx = f(&x);
    for _ in 0..200 {
        let g = gradient(f, &x);
        let h = hessian(f, &x);
        // A Hessian that isn't positive definite: a gradient step instead.
        let dir: Vec<f64> = match invert(&h).filter(|inv| (0..k).all(|i| inv[i][i] > 0.0)) {
            Some(inv) => (0..k).map(|i| -(0..k).map(|j| inv[i][j] * g[j]).sum::<f64>()).collect(),
            None => g.iter().map(|v| -v * 0.1).collect(),
        };
        let mut t = 1.0;
        let mut moved = false;
        while t > 1e-10 {
            let mut y: Vec<f64> = x.iter().zip(&dir).map(|(a, d)| a + t * d).collect();
            if y[k - 1] < floor {
                y[k - 1] = floor;
            }
            let fy = f(&y);
            if fy.is_finite() && fy <= fx + 1e-12 * fx.abs() {
                let small = x.iter().zip(&y).all(|(a, b)| (a - b).abs() < 1e-10 * (1.0 + a.abs()));
                x = y;
                fx = fy;
                moved = true;
                if small {
                    return Some((x, fx));
                }
                break;
            }
            t /= 2.0;
        }
        if !moved {
            return Some((x, fx));
        }
    }
    Some((x, fx))
}

pub fn run(ds: &Dataset, spec: &Spec) -> Result<ResultBundle> {
    check_level(spec.level)?;
    if ds.find(&spec.group) == ds.find(&spec.dependent) {
        return Err(Error::Invalid("The grouping variable can't be the outcome.".into()));
    }
    if !(1..=25).contains(&spec.quadrature) {
        return Err(Error::Invalid("Use 1 (the Laplace approximation) to 25 quadrature points.".into()));
    }
    let reg = regression::Spec { dependent: spec.dependent.clone(), covariates: spec.covariates.clone(), factors: spec.factors.clone(), level: spec.level, blocks: Vec::new(), interactions: Vec::new(), center: false, plots: false, robust: None, bayes: Default::default(), prior_scale: Default::default(), leave_out: Vec::new() };
    // With no predictors, the null model: the intercept and the random intercept alone (PS-155).
    let pr = if spec.covariates.is_empty() && spec.factors.is_empty() {
        let ys = numeric(ds, &spec.dependent)?;
        let mut tally = Tally::default();
        let used: Vec<usize> = (0..ys.len()).filter(|&r| !tally.check(&ys[r], &spec.dependent)).collect();
        regression::Prepared {
            y: used.iter().map(|&r| ys[r].value().expect("checked")).collect(),
            used,
            total: ys.len(),
            tally,
            y_label: ds.variable(&spec.dependent)?.display_name().to_string(),
            columns: Vec::new(),
            names: Vec::new(),
            owner: Vec::new(),
            references: Vec::new(),
            pred_labels: Vec::new(),
            block_ends: Vec::new(),
            centered: Vec::new(),
        }
    } else {
        regression::prepare(ds, &reg)?
    };
    let (gslots, _) = clusters(ds, &spec.group)?;
    let off_cells = spec.offset.as_ref().map(|o| numeric(ds, o)).transpose()?;
    let mut tally = pr.tally;
    let keep: Vec<usize> = (0..pr.used.len())
        .filter(|&i| {
            let r = pr.used[i];
            !tally.check(&gslots[r], &spec.group) && off_cells.as_ref().is_none_or(|o| !tally.check(&o[r], spec.offset.as_deref().unwrap_or_default()))
        })
        .collect();
    let y: Vec<f64> = keep.iter().map(|&i| pr.y[i]).collect();
    let cols: Vec<Vec<f64>> = pr.columns.iter().map(|c| keep.iter().map(|&i| c[i]).collect()).collect();
    let offset: Vec<f64> = keep.iter().map(|&i| off_cells.as_ref().map_or(0.0, |o| o[pr.used[i]].value().expect("checked"))).collect();
    let gidx: Vec<usize> = keep.iter().map(|&i| gslots[pr.used[i]].value().expect("checked")).collect();
    let nobs = y.len();
    let p = cols.len() + 1;
    let fam = spec.family;
    let g_label = ds.variable(&spec.group)?.display_name().to_string();
    let lv = level_text(spec.level);
    let how = if spec.quadrature == 1 { "the Laplace approximation (glmer's default, nAGQ = 1)".to_string() } else { format!("adaptive Gauss-Hermite quadrature with {} points (nAGQ = {})", spec.quadrature, spec.quadrature) };
    let note = format!(
        "Generalized linear mixed model: {} with a random intercept for each {g_label}, fitted by maximum likelihood with {how}, as R's lme4::glmer. Wald z tests and {lv} intervals for the fixed effects. Cases were used when the outcome, every predictor and the grouping variable had valid values. Computed by PrismStatistics.",
        match fam { Family::Binomial => "logistic (binomial, logit link)", Family::Poisson => "Poisson (log link)" }
    );
    let title = match fam { Family::Binomial => "Mixed Logistic Regression", Family::Poisson => "Mixed Poisson Regression" };
    let mut b = common::bundle(METHOD_ID, METHOD_VERSION, format!("{title}: {}", pr.y_label), serde_json::to_value(spec).expect("a spec always serializes"), tally.accounting(pr.total, nobs), note);
    set_text(&mut b, "y.label", pr.y_label.clone());
    set_text(&mut b, "group.label", g_label.clone());
    set_text(&mut b, "family", match fam { Family::Binomial => "logistic", Family::Poisson => "Poisson" });
    set(&mut b, "n", nobs as f64);
    set(&mut b, "level", spec.level);
    let bad = match fam {
        Family::Binomial => y.iter().any(|v| *v != 0.0 && *v != 1.0).then(|| format!("{} must be 0 or 1 for a mixed logistic regression.", pr.y_label)),
        Family::Poisson => y.iter().any(|v| *v < 0.0 || v.fract() != 0.0).then(|| format!("{} must be counts (whole numbers of zero or more).", pr.y_label)),
    };
    if let Some(why) = bad {
        fail(&mut b, why);
        return Ok(b);
    }
    let mut present = gidx.clone();
    present.sort_unstable();
    present.dedup();
    let k = present.len();
    if k < 2 || nobs <= p + 1 {
        fail(&mut b, format!("A mixed model needs at least two groups and more cases than parameters; there are {k} groups and {nobs} cases."));
        return Ok(b);
    }
    let mut clusters: Vec<Cluster> = (0..k).map(|_| Cluster { y: Vec::new(), x: Vec::new(), offset: Vec::new(), constant: 0.0 }).collect();
    for i in 0..nobs {
        let c = &mut clusters[present.binary_search(&gidx[i]).expect("present lists every group")];
        c.y.push(y[i]);
        c.x.push(std::iter::once(1.0).chain(cols.iter().map(|col| col[i])).collect());
        c.offset.push(offset[i]);
        if fam == Family::Poisson {
            c.constant += ln_gamma(y[i] + 1.0);
        }
    }
    set(&mut b, "groups", k as f64);
    // Start from the model without the random intercept.
    let (gf, link) = match fam { Family::Binomial => (glm_fit::Family::Binomial, Link::Logit), Family::Poisson => (glm_fit::Family::Poisson, Link::Log) };
    let Some(start) = glm_fit::fit(&y, &cols, &offset, gf, link) else {
        fail(&mut b, "The model could not be fitted: the predictors may be collinear, or an outcome category is perfectly predicted.");
        return Ok(b);
    };
    let ll_glm = match fam {
        Family::Binomial => y.iter().zip(&start.mu).map(|(y, m)| if *y == 1.0 { m.ln() } else { (1.0 - m).ln() }).sum::<f64>(),
        Family::Poisson => y.iter().zip(&start.mu).map(|(y, m)| y * m.ln() - m - ln_gamma(y + 1.0)).sum::<f64>(),
    };
    let gh = gauss_hermite(spec.quadrature);
    let obj = |par: &[f64]| deviance(fam, &clusters, par, &gh);
    let floor = -9.0; // σ = 1.2e-4: below this, the variance is taken as zero.
    let mut x0 = start.beta.clone();
    x0.push((0.5f64).ln());
    let Some((par, dev)) = minimize(&obj, x0, floor) else {
        fail(&mut b, "The model could not be fitted.");
        return Ok(b);
    };
    let sigma = par[p].exp();
    let singular = par[p] <= floor + 1e-6;
    let ll = -dev / 2.0;
    // The covariance of (β, σ), from the Hessian of −log L in σ (the fixed effects' block doesn't depend on whether
    // the variance is parametrized by σ or log σ at the maximum).
    let in_sigma = |q: &[f64]| {
        let mut v = q.to_vec();
        v[p] = q[p].max(1e-8).ln();
        obj(&v) / 2.0
    };
    let mut at = par.clone();
    at[p] = sigma;
    let h = hessian(&in_sigma, &at);
    let cov = if singular {
        // On the boundary: the fixed effects' covariance given σ = 0, as glmer reports a singular fit.
        let hb: Mat = (0..p).map(|i| (0..p).map(|j| h[i][j]).collect()).collect();
        invert(&hb).map(|m| {
            let mut full = vec![vec![0.0; p + 1]; p + 1];
            for i in 0..p {
                for j in 0..p {
                    full[i][j] = m[i][j];
                }
            }
            full
        })
    } else {
        invert(&h)
    };
    let Some(cov) = cov.filter(|c| (0..p).all(|i| c[i][i] > 0.0)) else {
        fail(&mut b, "The model's information matrix couldn't be inverted: a predictor may be constant within groups and collinear with another, or an outcome is perfectly predicted.");
        return Ok(b);
    };
    let q = norm_quantile(1.0 - (1.0 - spec.level) / 2.0);
    let ratio = match fam { Family::Binomial => "Odds ratio", Family::Poisson => "Rate ratio" };
    let mut rows = Vec::new();
    for j in 0..p {
        let name = if j == 0 { "(Intercept)".to_string() } else { pr.names[j - 1].clone() };
        let (est, se) = (par[j], cov[j][j].sqrt());
        let z = est / se;
        let pv = norm_two_sided(z);
        let key = format!("term.{j}");
        set_text(&mut b, format!("{key}.label"), name.clone());
        for (f, v) in [("b", est), ("se", se), ("z", z), ("p", pv), ("lower", est - q * se), ("upper", est + q * se)] {
            set(&mut b, format!("{key}.{f}"), v);
        }
        let mut row = vec![text(&name), num(est, 4), num(se, 4), num(z, 3), common::p(pv)];
        if j == 0 {
            row.extend([Cell::Empty, Cell::Empty, Cell::Empty]);
        } else {
            let (r, lo, hi) = (est.exp(), (est - q * se).exp(), (est + q * se).exp());
            set(&mut b, format!("{key}.ratio"), r);
            set(&mut b, format!("{key}.ratio.lower"), lo);
            set(&mut b, format!("{key}.ratio.upper"), hi);
            row.extend([num(r, 3), num(lo, 3), num(hi, 3)]);
        }
        rows.push(row);
    }
    b.tables.push(Table {
        id: "fixed".into(),
        title: "Fixed effects".into(),
        columns: vec!["Predictor".into(), "b".into(), "SE".into(), "z".into(), "p".into(), ratio.into(), format!("{lv} CI lower"), format!("{lv} CI upper")],
        rows,
        footnotes: vec![format!("Effects are conditional on the {g_label}: for cases in the same {g_label} (a random intercept of 0). The {} is exp(b).", ratio.to_lowercase())],
    });
    let s2 = sigma * sigma;
    set(&mut b, "re.variance", if singular { 0.0 } else { s2 });
    set(&mut b, "re.sd", if singular { 0.0 } else { sigma });
    let mut re_rows = vec![vec![text(format!("{g_label} (intercept)")), num(if singular { 0.0 } else { s2 }, 4), num(if singular { 0.0 } else { sigma }, 4)]];
    let mut foot = vec![format!("{k} groups.")];
    if fam == Family::Binomial {
        let icc = s2 / (s2 + std::f64::consts::PI.powi(2) / 3.0);
        set(&mut b, "icc", if singular { 0.0 } else { icc });
        re_rows.push(vec![text("Intraclass correlation (latent scale)"), num(if singular { 0.0 } else { icc }, 3), Cell::Empty]);
        foot.push("The intraclass correlation is σ² / (σ² + π²/3), on the scale of the latent continuous outcome a logistic model assumes.".into());
    }
    b.tables.push(Table { id: "random".into(), title: "Random effects".into(), columns: vec!["Group".into(), "Variance".into(), "SD".into()], rows: re_rows, footnotes: foot });
    let n_par = (p + 1) as f64;
    let aic = dev + 2.0 * n_par;
    let bic = dev + (nobs as f64).ln() * n_par;
    let lr = (2.0 * (ll - ll_glm)).max(0.0);
    let lr_p = 0.5 * chisq_sf(lr, 1.0);
    for (kk, v) in [("loglik", ll), ("deviance", dev), ("aic", aic), ("bic", bic), ("lr.chi2", lr), ("lr.p", lr_p)] {
        set(&mut b, kk, v);
    }
    b.tables.push(Table {
        id: "fit".into(),
        title: "Model fit".into(),
        columns: vec!["Statistic".into(), "Value".into()],
        rows: vec![
            vec![text("Log-likelihood"), num(ll, 3)],
            vec![text("Deviance (−2 log-likelihood)"), num(dev, 3)],
            vec![text("AIC"), num(aic, 3)],
            vec![text("BIC"), num(bic, 3)],
            vec![text(format!("Random intercept against none: χ²(1) = {}, p {}", apa::num(lr, 2), apa::p_clause(lr_p))), num(lr, 3)],
        ],
        footnotes: vec!["The test of the random intercept halves the chi-square p value, since a variance can't be below zero (a mixture of χ²(0) and χ²(1)).".into()],
    });
    let sizes: Vec<usize> = clusters.iter().map(|c| c.y.len()).collect();
    // Likelihood-ratio tests (PS-155): each predictor left out in turn, then all of them, refitted on the same cases
    // with the same random intercept, as R's drop1(fit, test = "Chisq") and anova(null, fit).
    if !pr.pred_labels.is_empty() {
        let refit = |keep: &[usize]| -> Option<f64> {
            let sub: Vec<Cluster> = clusters
                .iter()
                .map(|c| Cluster { y: c.y.clone(), x: c.x.iter().map(|row| std::iter::once(row[0]).chain(keep.iter().map(|&j| row[j + 1])).collect()).collect(), offset: c.offset.clone(), constant: c.constant })
                .collect();
            let sub_cols: Vec<Vec<f64>> = keep.iter().map(|&j| cols[j].clone()).collect();
            let st = glm_fit::fit(&y, &sub_cols, &offset, gf, link)?;
            let mut x0 = st.beta.clone();
            x0.push(par[p].max(floor + 0.5));
            let o = |q: &[f64]| deviance(fam, &sub, q, &gh);
            minimize(&o, x0, floor).map(|(_, d)| d)
        };
        let mut drops: Vec<(String, String, Vec<usize>)> = pr.pred_labels.iter().enumerate().map(|(k, l)| (format!("Without {l}"), format!("lrt.{}", k + 1), (0..cols.len()).filter(|&c| pr.owner[c] != k).collect())).collect();
        if pr.pred_labels.len() > 1 {
            drops.push(("Intercept only (null model)".into(), "lrt.all".into(), Vec::new()));
        }
        let full_par = p + 1;
        let mut lr_rows = vec![vec![text("Full model"), count(full_par), num(-dev / 2.0, 3), num(dev + 2.0 * full_par as f64, 3), Cell::Empty, Cell::Empty, Cell::Empty]];
        for (label, key, keep) in drops {
            let npar = keep.len() + 2;
            let Some(d0) = refit(&keep) else {
                lr_rows.push(vec![text(label), count(npar), Cell::Empty, Cell::Empty, Cell::Empty, Cell::Empty, Cell::Empty]);
                continue;
            };
            let df = cols.len() - keep.len();
            let chi2 = (d0 - dev).max(0.0);
            let pv = chisq_sf(chi2, df as f64);
            for (f, v) in [("chi2", chi2), ("df", df as f64), ("p", pv), ("aic", d0 + 2.0 * npar as f64)] {
                set(&mut b, format!("{key}.{f}"), v);
            }
            lr_rows.push(vec![text(label), count(npar), num(-d0 / 2.0, 3), num(d0 + 2.0 * npar as f64, 3), num(chi2, 3), count(df), common::p(pv)]);
        }
        b.tables.push(Table {
            id: "lrt".into(),
            title: "Likelihood-ratio tests".into(),
            columns: vec!["Model".into(), "Parameters".into(), "Log-likelihood".into(), "AIC".into(), "χ²".into(), "df".into(), "p".into()],
            rows: lr_rows,
            footnotes: vec![format!("Each smaller model is refitted on the same cases with the same random intercept for {g_label}; χ² is twice the drop in log-likelihood from the full model.")],
        });
    }
    b.diagnostics.push(super::mixed::groups_check(k, sizes.iter().copied().min().unwrap_or(0), sizes.iter().copied().max().unwrap_or(0), &g_label));
    // Poisson: the Pearson residuals around the conditional fitted values (each group's predicted intercept, its
    // conditional mode), against n − p − 1 degrees of freedom, as Bolker's overdisp_fun for glmer (PS-155, PS-198).
    if fam == Family::Poisson {
        let s2 = sigma * sigma;
        let (mut chi2, mut n_all) = (0.0, 0usize);
        for c in &clusters {
            let eta0: Vec<f64> = c.x.iter().zip(&c.offset).map(|(row, o)| row.iter().zip(&par[..p]).map(|(a, bb)| a * bb).sum::<f64>() + o).collect();
            let mut u = 0.0;
            if !singular {
                for _ in 0..200 {
                    let (_, d1, d2) = cond(fam, c, &eta0, u);
                    let step = (d1 - u / s2) / (d2 - 1.0 / s2);
                    u -= step;
                    if step.abs() < 1e-12 {
                        break;
                    }
                }
            }
            for (j, yv) in c.y.iter().enumerate() {
                let mu = (eta0[j] + u).exp();
                chi2 += (yv - mu).powi(2) / mu;
            }
            n_all += c.y.len();
        }
        let df = n_all as f64 - p as f64 - 1.0;
        if df > 0.0 {
            let ratio = chi2 / df;
            let pv = chisq_sf(chi2, df);
            set(&mut b, "dispersion", ratio);
            set(&mut b, "dispersion.chi2", chi2);
            set(&mut b, "dispersion.df", df);
            set(&mut b, "dispersion.p", pv);
            let said = format!("The Pearson chi-square around the fitted counts is {} times its degrees of freedom (χ²({}) = {}, p {})", apa::num(ratio, 2), apa::num(df, 0), apa::num(chi2, 2), apa::p_clause(pv));
            b.diagnostics.push(if pv < 0.05 && ratio > 1.0 {
                Diagnostic { id: "dispersion".into(), title: "Overdispersion".into(), state: DiagnosticState::ReviewNeeded, message: format!("{said}: the counts vary more than a Poisson model allows, so the standard errors are too small. Add a random effect for each case, or use a negative binomial model.") }
            } else {
                Diagnostic { id: "dispersion".into(), title: "Overdispersion".into(), state: DiagnosticState::NoConcernDetected, message: format!("{said}.") }
            });
        }
    }
    if !singular {
        b.diagnostics.push(Diagnostic { id: "singular".into(), title: "Singular fit".into(), state: DiagnosticState::NoConcernDetected, message: "The random intercept's variance is above zero.".into() });
    }
    if singular {
        b.diagnostics.push(Diagnostic { id: "singular".into(), title: "Singular fit".into(), state: DiagnosticState::ReviewNeeded, message: format!("The random intercept's variance is estimated at zero: the {g_label}s don't differ beyond what the fixed effects explain, and the model is the same as one without the random intercept.") });
    }
    if spec.quadrature == 1 && fam == Family::Binomial {
        let small = clusters.iter().map(|c| c.y.len()).sum::<usize>() as f64 / k as f64;
        if small < 5.0 {
            b.diagnostics.push(Diagnostic { id: "laplace".into(), title: "Laplace approximation with small groups".into(), state: DiagnosticState::ReviewNeeded, message: format!("Groups average {} cases with a 0/1 outcome; the Laplace approximation can understate the variance then. Adaptive quadrature with more points is more accurate.", apa::num(small, 1)) });
        }
    }
    Ok(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gauss_hermite_integrates_polynomials() {
        let (x, w) = gauss_hermite(10);
        // ∫ e^{-x²} x⁴ dx = 3√π / 4
        let v: f64 = x.iter().zip(&w).map(|(x, w)| w * x.powi(4)).sum();
        assert!((v - 3.0 * std::f64::consts::PI.sqrt() / 4.0).abs() < 1e-12);
        let s: f64 = w.iter().sum();
        assert!((s - std::f64::consts::PI.sqrt()).abs() < 1e-12);
    }
}
