//! Analyses with multiple imputation (DAT-12): descriptives, the independent-samples t test, one-way ANOVA, linear and
//! logistic regression, each fitted to every completed dataset and pooled by Rubin's rules, as R's mice does.
//!
//! * Imputation is by chained equations (`completed`): each variable with missing values in turn, from all the others,
//!   repeated for the iterations asked, m times from a seeded generator. The default method is predictive mean matching
//!   (mice's "pmm", five donors, type-1 matching): a missing value takes an observed value from one of the five cases whose
//!   predicted values are closest, so a 0/1 outcome stays 0/1 and a group code stays a code. "norm" (Bayesian linear
//!   regression draws, as Multiple Imputation Regression uses) is offered for continuous variables.
//! * The completed datasets can be kept: [`stacked`] lays them out as mice::complete(action = "long", include = TRUE)
//!   does (.imp 0 for the data as they are, then 1..m, and .id), which Data › Impute Missing Values opens as data and R's
//!   mice::as.mids reads back.
//! * Pooling: each coefficient or mean by Rubin's rules with Barnard and Rubin's degrees of freedom (mice::pool); the
//!   one-way ANOVA's test of all groups at once by the D1 statistic of Li, Raghunathan and Rubin (1991), as mice::D1.
//!   tests/mi_reference.rs checks the pooled numbers against mice on the same completed datasets.

use prismqda_stats::dist::{f_sf, t_quantile, t_two_sided};
use prismqda_stats::rng::SplitMix64;
use serde::{Deserialize, Serialize};

use super::common::{self, *};
use super::linalg::{cholesky, invert, Mat};
use super::missing::{pool, Pooled};
use crate::apa;
use crate::error::{Error, Result};
use crate::model::Dataset;
use crate::result::{CaseAccounting, ResultBundle, Table};

pub const METHOD_ID: &str = "missing.mi_analysis";
pub const METHOD_VERSION: u32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Descriptives,
    Ttest,
    Anova,
    Regression,
    Logistic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    #[default]
    Pmm,
    Norm,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spec {
    pub analysis: Kind,
    /// Descriptives: the variables whose means are pooled.
    #[serde(default)]
    pub variables: Vec<String>,
    /// The outcome of a t test, ANOVA or regression.
    #[serde(default)]
    pub outcome: Option<String>,
    /// The grouping variable of a t test or ANOVA.
    #[serde(default)]
    pub group: Option<String>,
    /// The two codes a t test compares.
    #[serde(default)]
    pub groups: Option<[f64; 2]>,
    #[serde(default)]
    pub predictors: Vec<String>,
    /// Extra numeric variables used only to impute.
    #[serde(default)]
    pub auxiliary: Vec<String>,
    #[serde(default)]
    pub method: Method,
    #[serde(default = "default_m")]
    pub imputations: usize,
    #[serde(default = "default_iterations")]
    pub iterations: usize,
    #[serde(default = "default_seed")]
    pub seed: u64,
    #[serde(default = "default_level")]
    pub level: f64,
}

fn default_m() -> usize {
    20
}
fn default_iterations() -> usize {
    10
}
fn default_seed() -> u64 {
    20_260_101
}
fn default_level() -> f64 {
    0.95
}

/// Standard normal draws (Box-Muller), as the imputation uses.
fn normal(rng: &mut SplitMix64) -> f64 {
    let u = ((rng.next_u64() >> 11) as f64 + 0.5) / (1u64 << 53) as f64;
    let v = ((rng.next_u64() >> 11) as f64 + 0.5) / (1u64 << 53) as f64;
    (-2.0 * u.ln()).sqrt() * (2.0 * std::f64::consts::PI * v).cos()
}

fn chisq(rng: &mut SplitMix64, df: usize) -> f64 {
    (0..df).map(|_| normal(rng).powi(2)).sum()
}
/// A column's mean and standard deviation (1 when it has no spread), for centring and scaling a predictor.
fn center_scale(c: &[f64]) -> (f64, f64) {
    let n = c.len().max(1) as f64;
    let m = c.iter().sum::<f64>() / n;
    let sd = (c.iter().map(|v| (v - m).powi(2)).sum::<f64>() / n).sqrt();
    (m, if sd > 0.0 && sd.is_finite() { sd } else { 1.0 })
}


/// One completed dataset by chained equations.
fn impute_once(cols: &[Vec<Option<f64>>], iterations: usize, method: Method, rng: &mut SplitMix64) -> Option<Vec<Vec<f64>>> {
    let p = cols.len();
    let n = cols[0].len();
    let mut data: Vec<Vec<f64>> = cols
        .iter()
        .map(|c| {
            let obs: Vec<f64> = c.iter().flatten().copied().collect();
            c.iter().map(|v| v.unwrap_or_else(|| obs[rng.below(obs.len())])).collect()
        })
        .collect();
    let with_missing: Vec<usize> = (0..p).filter(|&j| cols[j].iter().any(Option::is_none)).collect();
    for _ in 0..iterations {
        for &j in &with_missing {
            let obs: Vec<usize> = (0..n).filter(|&i| cols[j][i].is_some()).collect();
            let preds: Vec<usize> = (0..p).filter(|&k| k != j).collect();
            // Each predictor centred and scaled, so that X'X stays well conditioned when a variable is in large units
            // (pay in dollars beside a 1-5 rating); the model and its fitted values are the same.
            let scale: Vec<(f64, f64)> = data.iter().map(|c| center_scale(c)).collect();
            let row = |data: &Vec<Vec<f64>>, i: usize| -> Vec<f64> { std::iter::once(1.0).chain(preds.iter().map(|&k| (data[k][i] - scale[k].0) / scale[k].1)).collect() };
            let k = preds.len() + 1;
            let mut xtx = vec![vec![0.0; k]; k];
            let mut xty = vec![0.0; k];
            for &i in &obs {
                let r = row(&data, i);
                for a in 0..k {
                    xty[a] += r[a] * data[j][i];
                    for c in 0..k {
                        xtx[a][c] += r[a] * r[c];
                    }
                }
            }
            for (a, rowv) in xtx.iter_mut().enumerate() {
                rowv[a] += 1e-5 * rowv[a].abs().max(1e-12);
            }
            let inv = invert(&xtx)?;
            let beta: Vec<f64> = inv.iter().map(|r| r.iter().zip(&xty).map(|(a, c)| a * c).sum()).collect();
            let fit = |r: &[f64], b: &[f64]| r.iter().zip(b).map(|(a, c)| a * c).sum::<f64>();
            let rss: f64 = obs.iter().map(|&i| (data[j][i] - fit(&row(&data, i), &beta)).powi(2)).sum();
            let dfr = obs.len().saturating_sub(k).max(1);
            let sigma = (rss / chisq(rng, dfr)).sqrt();
            let chol = cholesky(&inv)?;
            let z: Vec<f64> = (0..k).map(|_| normal(rng)).collect();
            let bstar: Vec<f64> = (0..k).map(|a| beta[a] + sigma * (0..=a).map(|c| chol[a][c] * z[c]).sum::<f64>()).collect();
            let missing: Vec<usize> = (0..n).filter(|&i| cols[j][i].is_none()).collect();
            let fills: Vec<(usize, f64)> = match method {
                Method::Norm => missing.iter().map(|&i| (i, fit(&row(&data, i), &bstar) + sigma * normal(rng))).collect(),
                Method::Pmm => {
                    // Type-1 matching: the observed cases' predictions use beta-hat, the missing ones' the drawn beta.
                    let yhat_obs: Vec<(f64, f64)> = obs.iter().map(|&i| (fit(&row(&data, i), &beta), data[j][i])).collect();
                    missing
                        .iter()
                        .map(|&i| {
                            let target = fit(&row(&data, i), &bstar);
                            let mut d: Vec<(f64, f64)> = yhat_obs.iter().map(|(h, v)| ((h - target).abs(), *v)).collect();
                            let donors = d.len().min(5);
                            d.select_nth_unstable_by(donors - 1, |a, b| a.0.total_cmp(&b.0));
                            d.truncate(donors);
                            d.sort_by(|a, b| a.0.total_cmp(&b.0));
                            (i, d[rng.below(donors)].1)
                        })
                        .collect()
                }
            };
            for (i, v) in fills {
                data[j][i] = v;
            }
        }
    }
    Some(data)
}

/// The imputation model's data: the variables in order, the cases kept (those with at least one value), and the m
/// completed datasets (each a column per variable).
pub struct Completed {
    pub names: Vec<String>,
    pub rows: Vec<usize>,
    pub original: Vec<Vec<Option<f64>>>,
    pub sets: Vec<Vec<Vec<f64>>>,
}

/// Imputes `names` m times (variables must be numeric; codes stand for categories).
pub fn completed(ds: &Dataset, names: &[String], m: usize, iterations: usize, method: Method, seed: u64) -> Result<Completed> {
    if !(2..=500).contains(&m) || !(1..=200).contains(&iterations) {
        return Err(Error::Invalid("Use 2 to 500 imputations and 1 to 200 iterations.".into()));
    }
    for (i, a) in names.iter().enumerate() {
        if names[..i].iter().any(|b| ds.find(a) == ds.find(b)) {
            return Err(Error::Invalid(format!("{a} is used more than once.")));
        }
    }
    let cols: Vec<Vec<Option<f64>>> = names.iter().map(|n| numeric(ds, n).map(|c| c.iter().map(Slot::value).collect())).collect::<Result<_>>()?;
    let n_all = cols.first().map_or(0, Vec::len);
    let rows: Vec<usize> = (0..n_all).filter(|&r| cols.iter().any(|c| c[r].is_some())).collect();
    let original: Vec<Vec<Option<f64>>> = cols.iter().map(|c| rows.iter().map(|&r| c[r]).collect()).collect();
    if let Some((j, _)) = original.iter().enumerate().find(|(_, c)| c.iter().flatten().count() < 3) {
        return Err(Error::Invalid(format!("{} needs at least three observed values to be imputed.", names[j])));
    }
    let mut rng = SplitMix64::new(seed);
    let mut sets = Vec::with_capacity(m);
    for k in 0..m {
        if crate::job::step(k, m) {
            return Err(Error::Invalid("The imputation was cancelled.".into()));
        }
        sets.push(impute_once(&original, iterations, method, &mut rng).ok_or_else(|| Error::Invalid("The imputation models could not be fitted: the variables may be collinear.".into()))?);
    }
    Ok(Completed { names: names.to_vec(), rows, original, sets })
}

/// The completed datasets one under another, as mice::complete(action = "long", include = TRUE): `.imp` 0 holds the
/// data as they are (missing values empty), then each imputation; `.id` is the case number in the original data.
pub fn stacked(c: &Completed, name: &str) -> Result<Dataset> {
    let mut ds = Dataset::new(name);
    let n = c.rows.len();
    let m = c.sets.len();
    let imp: Vec<Option<f64>> = (0..=m).flat_map(|k| std::iter::repeat_n(Some(k as f64), n)).collect();
    let id: Vec<Option<f64>> = (0..=m).flat_map(|_| c.rows.iter().map(|r| Some((r + 1) as f64))).collect();
    ds.add_variable("imp", crate::model::Column::Numeric(imp))?;
    ds.add_variable("id", crate::model::Column::Numeric(id))?;
    for (j, name) in c.names.iter().enumerate() {
        let values: Vec<Option<f64>> = c.original[j].iter().copied().chain(c.sets.iter().flat_map(|s| s[j].iter().map(|v| Some(*v)))).collect();
        ds.add_variable(name, crate::model::Column::Numeric(values))?;
    }
    ds.variables[0].label = "Imputation (0 = the data as they were)".into();
    ds.variables[1].label = "Case in the original data".into();
    ds.variables[0].measure = crate::model::Measure::Nominal;
    ds.variables[1].measure = crate::model::Measure::Nominal;
    Ok(ds)
}

/// Least squares: coefficients and their covariance matrix.
fn lm(y: &[f64], x: &[Vec<f64>]) -> Option<(Vec<f64>, Mat)> {
    let o = super::process::ols(y, x)?;
    Some((o.b, o.vcov))
}

/// Logistic regression by Newton-Raphson (as R's glm, binomial): coefficients and their covariance matrix.
fn logit(y: &[f64], x: &[Vec<f64>]) -> Option<(Vec<f64>, Mat)> {
    let n = y.len();
    let k = x.len() + 1;
    let row = |i: usize| -> Vec<f64> { std::iter::once(1.0).chain(x.iter().map(|c| c[i])).collect() };
    let mut b = vec![0.0; k];
    let mut cov = vec![vec![0.0; k]; k];
    let loglik = |b: &[f64]| -> f64 {
        (0..n)
            .map(|i| {
                let eta: f64 = row(i).iter().zip(b).map(|(a, c)| a * c).sum();
                // log(1 + e^eta), computed without overflow.
                let soft = if eta > 0.0 { eta + (-eta).exp().ln_1p() } else { eta.exp().ln_1p() };
                y[i] * eta - soft
            })
            .sum()
    };
    for _ in 0..100 {
        let mut h = vec![vec![0.0; k]; k];
        let mut g = vec![0.0; k];
        for i in 0..n {
            let r = row(i);
            let eta: f64 = r.iter().zip(&b).map(|(a, c)| a * c).sum();
            let p = 1.0 / (1.0 + (-eta).exp());
            let w = p * (1.0 - p);
            for a in 0..k {
                g[a] += r[a] * (y[i] - p);
                for c in 0..k {
                    h[a][c] += w * r[a] * r[c];
                }
            }
        }
        cov = invert(&h)?;
        let step: Vec<f64> = cov.iter().map(|r| r.iter().zip(&g).map(|(a, c)| a * c).sum()).collect();
        // Step halving, as glm does when the deviance would rise.
        let before = loglik(&b);
        let mut scale = 1.0;
        let mut next: Vec<f64> = b.iter().zip(&step).map(|(a, s)| a + s).collect();
        while loglik(&next) < before - 1e-12 && scale > 1e-6 {
            scale /= 2.0;
            next = b.iter().zip(&step).map(|(a, s)| a + scale * s).collect();
        }
        let moved = step.iter().map(|s| (s * scale).abs()).fold(0.0, f64::max);
        b = next;
        if moved < 1e-10 {
            break;
        }
    }
    // Coefficients still growing without bound mean the groups are separated: no estimate exists.
    if b.iter().any(|v| v.abs() > 30.0) {
        return None;
    }
    // The covariance at the estimate itself.
    let mut h = vec![vec![0.0; k]; k];
    for i in 0..n {
        let r = row(i);
        let eta: f64 = r.iter().zip(&b).map(|(a, c)| a * c).sum();
        let p = 1.0 / (1.0 + (-eta).exp());
        for a in 0..k {
            for c in 0..k {
                h[a][c] += p * (1.0 - p) * r[a] * r[c];
            }
        }
    }
    cov = invert(&h)?;
    b.iter().all(|v| v.is_finite()).then_some((b, cov))
}

/// The D1 test that several coefficients are all zero, pooled over imputations (Li, Raghunathan and Rubin 1991), as
/// mice::D1 computes it through mitml: the statistic, its numerator and denominator df, and the average relative
/// increase in variance. With the complete-data df (`dfcom`, mice's default) the denominator df are Reiter's (2007).
pub fn d1(qs: &[Vec<f64>], us: &[Mat], dfcom: Option<f64>) -> Option<(f64, f64, f64, f64)> {
    let m = qs.len() as f64;
    let k = qs.first()?.len();
    let qbar: Vec<f64> = (0..k).map(|a| qs.iter().map(|q| q[a]).sum::<f64>() / m).collect();
    let ubar: Mat = (0..k).map(|a| (0..k).map(|c| us.iter().map(|u| u[a][c]).sum::<f64>() / m).collect()).collect();
    let bmat: Mat = (0..k).map(|a| (0..k).map(|c| qs.iter().map(|q| (q[a] - qbar[a]) * (q[c] - qbar[c])).sum::<f64>() / (m - 1.0)).collect()).collect();
    let uinv = invert(&ubar)?;
    let tr: f64 = (0..k).map(|a| (0..k).map(|c| bmat[a][c] * uinv[c][a]).sum::<f64>()).sum();
    let r = (1.0 + 1.0 / m) * tr / k as f64;
    let quad: f64 = (0..k).map(|a| (0..k).map(|c| qbar[a] * uinv[a][c] * qbar[c]).sum::<f64>()).sum();
    let stat = quad / (k as f64 * (1.0 + r));
    let t = k as f64 * (m - 1.0);
    let df2 = match dfcom {
        Some(dfcom) => {
            let a = r * t / (t - 2.0);
            let vstar = (dfcom + 1.0) / (dfcom + 3.0) * dfcom;
            let c0 = 1.0 / (t - 4.0);
            let c1 = vstar - 2.0 * (1.0 + a);
            let c2 = vstar - 4.0 * (1.0 + a);
            let a2 = a * a;
            let z = 1.0 / c2 + c0 * (a2 * c1 / ((1.0 + a).powi(2) * c2)) + c0 * (8.0 * a2 * c1 / ((1.0 + a) * c2 * c2) + 4.0 * a2 / ((1.0 + a) * c2)) + c0 * (4.0 * a2 / (c2 * c1) + 16.0 * a2 * c1 / c2.powi(3)) + c0 * (8.0 * a2 / (c2 * c2));
            4.0 + 1.0 / z
        }
        None if t > 4.0 => 4.0 + (t - 4.0) * (1.0 + (1.0 - 2.0 / t) / r).powi(2),
        None => t * (1.0 + 1.0 / k as f64) * (1.0 + 1.0 / r).powi(2) / 2.0,
    };
    Some((stat, k as f64, df2, r))
}

fn row_of(name: String, pl: &Pooled, level: f64, odds: bool) -> (Vec<crate::result::Cell>, [(&'static str, f64); 9]) {
    let se = pl.total.sqrt();
    let t = pl.estimate / se;
    let pv = t_two_sided(t, pl.df);
    let qq = t_quantile(1.0 - (1.0 - level) / 2.0, pl.df);
    let (lo, hi) = (pl.estimate - qq * se, pl.estimate + qq * se);
    let mut cells = vec![text(name), num(pl.estimate, 4), num(se, 4), num(t, 3), num(pl.df, 2), p(pv), num(lo, 4), num(hi, 4), num(pl.fmi, 3)];
    if odds {
        cells.insert(2, num(pl.estimate.exp(), 3));
    }
    (cells, [("b", pl.estimate), ("se", se), ("t", t), ("df", pl.df), ("p", pv), ("lower", lo), ("upper", hi), ("fmi", pl.fmi), ("riv", pl.riv)])
}

pub fn run(ds: &Dataset, spec: &Spec) -> Result<ResultBundle> {
    check_level(spec.level)?;
    let need = |o: &Option<String>, what: &str| o.clone().ok_or_else(|| Error::Invalid(format!("Choose {what}.")));
    // The variables of the analysis, then the auxiliary ones; all are imputed together.
    let model: Vec<String> = match spec.analysis {
        Kind::Descriptives => {
            if spec.variables.is_empty() {
                return Err(Error::Invalid("Choose at least one variable.".into()));
            }
            spec.variables.clone()
        }
        Kind::Ttest | Kind::Anova => vec![need(&spec.outcome, "the outcome")?, need(&spec.group, "the grouping variable")?],
        Kind::Regression | Kind::Logistic => {
            if spec.predictors.is_empty() {
                return Err(Error::Invalid("Choose at least one predictor.".into()));
            }
            std::iter::once(need(&spec.outcome, "the outcome")?).chain(spec.predictors.iter().cloned()).collect()
        }
    };
    let names: Vec<String> = model.iter().chain(&spec.auxiliary).cloned().collect();
    let labels: Vec<String> = names.iter().map(|n| ds.variable(n).map(|v| v.display_name().to_string())).collect::<Result<_>>()?;
    let c = completed(ds, &names, spec.imputations, spec.iterations, spec.method, spec.seed)?;
    let n = c.rows.len();
    let n_all = ds.n_rows();
    let complete = (0..n).filter(|&r| c.original.iter().all(|col| col[r].is_some())).count();
    let lv = level_text(spec.level);
    let what = match spec.analysis {
        Kind::Descriptives => format!("Means: {}", labels[..model.len()].join(", ")),
        Kind::Ttest => format!("T Test: {} by {}", labels[0], labels[1]),
        Kind::Anova => format!("One-Way ANOVA: {} by {}", labels[0], labels[1]),
        Kind::Regression => format!("Linear Regression: {}", labels[0]),
        Kind::Logistic => format!("Logistic Regression: {}", labels[0]),
    };
    let fitted = match spec.analysis {
        Kind::Descriptives => "each mean was computed",
        Kind::Ttest => "the difference in means was estimated by least squares (pooled variance, as R's lm)",
        Kind::Anova => "the group means were estimated by least squares (as R's lm), and the test of all groups pooled by the D1 statistic (as mice::D1)",
        Kind::Regression => "the regression was fitted (as R's lm)",
        Kind::Logistic => "the logistic regression was fitted (as R's glm, binomial)",
    };
    let note = format!(
        "Multiple imputation by chained equations: each variable with missing values imputed from all the others by {}, {} imputations of {} iterations each (seed {}){}. In each completed dataset {fitted}; estimates were pooled by Rubin's rules with Barnard and Rubin's degrees of freedom; {lv} intervals. Computed by PrismStatistics.",
        match spec.method {
            Method::Pmm => "predictive mean matching (mice's \"pmm\", five donors)",
            Method::Norm => "Bayesian linear-regression draws (mice's \"norm\")",
        },
        spec.imputations,
        spec.iterations,
        spec.seed,
        if spec.auxiliary.is_empty() { String::new() } else { format!(", with {} auxiliary variable{}", spec.auxiliary.len(), if spec.auxiliary.len() == 1 { "" } else { "s" }) }
    );
    let excluded = if n < n_all { vec![crate::result::Exclusion { reason: "every variable missing".into(), count: n_all - n }] } else { Vec::new() };
    let mut b = common::bundle(METHOD_ID, METHOD_VERSION, format!("Multiple Imputation {what}"), serde_json::to_value(spec).expect("a spec always serializes"), CaseAccounting { by_variable: false, total: n_all, analyzed: n, excluded }, note);
    set(&mut b, "n", n as f64);
    set(&mut b, "m", spec.imputations as f64);
    set(&mut b, "complete", complete as f64);
    set(&mut b, "level", spec.level);
    set_text(&mut b, "kind", format!("{:?}", spec.analysis).to_lowercase());
    set_text(&mut b, "y.label", labels[0].clone());
    let m = c.sets.len();
    let columns = |odds: bool| {
        let mut cols = vec!["Term".to_string(), "Estimate".into(), "SE".into(), "t".into(), "df".into(), "p".into(), format!("{lv} CI lower"), format!("{lv} CI upper"), "FMI".into()];
        if odds {
            cols.insert(2, "Odds ratio".into());
        }
        cols
    };
    let foot = format!("FMI: fraction of missing information. {complete} of {n} cases had every variable; pooled over {m} imputations.");
    let mut rows = Vec::new();
    let mut put = |b: &mut ResultBundle, key: String, label: String, pl: &Pooled, odds: bool| {
        let (cells, values) = row_of(label.clone(), pl, spec.level, odds);
        set_text(b, format!("{key}.label"), label);
        for (f, v) in values {
            set(b, format!("{key}.{f}"), v);
        }
        rows.push(cells);
    };
    match spec.analysis {
        Kind::Descriptives => {
            for (j, label) in labels[..model.len()].iter().enumerate() {
                let q: Vec<f64> = c.sets.iter().map(|s| s[j].iter().sum::<f64>() / n as f64).collect();
                let u: Vec<f64> = c.sets.iter().map(|s| {
                    let mean = s[j].iter().sum::<f64>() / n as f64;
                    s[j].iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n as f64 - 1.0) / n as f64
                }).collect();
                let pl = pool(&q, &u, n as f64 - 1.0);
                put(&mut b, format!("mean.{}", j + 1), label.clone(), &pl, false);
            }
            b.tables.push(Table { id: "means".into(), title: "Pooled means".into(), columns: columns(false), rows: std::mem::take(&mut rows), footnotes: vec![foot.clone()] });
        }
        Kind::Ttest => {
            let [g1, g2] = spec.groups.ok_or_else(|| Error::Invalid("Choose the two groups to compare.".into()))?;
            let mut q = Vec::new();
            let mut u = Vec::new();
            let mut dfcom = 0.0;
            for s in &c.sets {
                let keep: Vec<usize> = (0..n).filter(|&i| s[1][i] == g1 || s[1][i] == g2).collect();
                let y: Vec<f64> = keep.iter().map(|&i| s[0][i]).collect();
                let x = vec![keep.iter().map(|&i| if s[1][i] == g2 { 1.0 } else { 0.0 }).collect::<Vec<f64>>()];
                let Some((bb, cov)) = lm(&y, &x) else {
                    fail(&mut b, "The two groups don't each have cases in every completed dataset.");
                    return Ok(b);
                };
                q.push(bb[1]);
                u.push(cov[1][1]);
                dfcom = keep.len() as f64 - 2.0;
            }
            let pl = pool(&q, &u, dfcom);
            let name = |g: f64| ds.variable(&model[1]).map(|v| v.value_text(g)).unwrap_or_else(|_| apa::num(g, 0));
            put(&mut b, "diff".into(), format!("Difference ({} minus {})", name(g2), name(g1)), &pl, false);
            set_text(&mut b, "g1.label", name(g1));
            set_text(&mut b, "g2.label", name(g2));
            b.tables.push(Table { id: "difference".into(), title: "Pooled difference in means".into(), columns: columns(false), rows: std::mem::take(&mut rows), footnotes: vec![foot.clone()] });
        }
        Kind::Anova => {
            // Groups: the codes observed in the original data; a dataset where one is imputed elsewhere still has it.
            let mut codes: Vec<f64> = c.original[1].iter().flatten().copied().collect();
            codes.sort_by(f64::total_cmp);
            codes.dedup();
            if codes.len() < 2 || codes.len() > 50 {
                fail(&mut b, "The grouping variable needs from 2 to 50 groups.");
                return Ok(b);
            }
            let k = codes.len() - 1;
            let mut qs = Vec::new();
            let mut us = Vec::new();
            let mut means: Vec<Vec<f64>> = vec![Vec::new(); codes.len()];
            let mut mean_u: Vec<Vec<f64>> = vec![Vec::new(); codes.len()];
            for s in &c.sets {
                let y = &s[0];
                let x: Vec<Vec<f64>> = codes[1..].iter().map(|g| s[1].iter().map(|v| if v == g { 1.0 } else { 0.0 }).collect()).collect();
                let Some((bb, cov)) = lm(y, &x) else {
                    fail(&mut b, "A group has no cases in a completed dataset.");
                    return Ok(b);
                };
                qs.push(bb[1..].to_vec());
                us.push((1..=k).map(|a| (1..=k).map(|cc| cov[a][cc]).collect()).collect::<Mat>());
                // Each group's mean and its variance: intercept, intercept plus a contrast.
                for (gi, _) in codes.iter().enumerate() {
                    let (mean, var) = if gi == 0 { (bb[0], cov[0][0]) } else { (bb[0] + bb[gi], cov[0][0] + cov[gi][gi] + 2.0 * cov[0][gi]) };
                    means[gi].push(mean);
                    mean_u[gi].push(var);
                }
            }
            let dfcom = n as f64 - codes.len() as f64;
            for (gi, g) in codes.iter().enumerate() {
                let pl = pool(&means[gi], &mean_u[gi], dfcom);
                let label = ds.variable(&model[1]).map(|v| v.value_text(*g)).unwrap_or_else(|_| apa::num(*g, 0));
                put(&mut b, format!("group.{}", gi + 1), label, &pl, false);
            }
            b.tables.push(Table { id: "means".into(), title: "Pooled group means".into(), columns: columns(false), rows: std::mem::take(&mut rows), footnotes: vec![foot.clone()] });
            let Some((f, df1, df2, r)) = d1(&qs, &us, Some(dfcom)) else {
                fail(&mut b, "The test of the groups could not be pooled.");
                return Ok(b);
            };
            let pv = f_sf(f, df1, df2);
            for (key, v) in [("f", f), ("df1", df1), ("df2", df2), ("p", pv), ("riv", r)] {
                set(&mut b, format!("d1.{key}"), v);
            }
            b.tables.push(Table {
                id: "test".into(),
                title: "Pooled test of the groups (D1)".into(),
                columns: vec!["Test".into(), "F".into(), "df1".into(), "df2".into(), "p".into(), "RIV".into()],
                rows: vec![vec![text("All group means equal"), num(f, 3), num(df1, 0), num(df2, 2), p(pv), num(r, 3)]],
                footnotes: vec!["D1: the Wald test of all group differences at once, pooled over imputations (Li, Raghunathan and Rubin, 1991); RIV: average relative increase in variance from missing data.".into()],
            });
        }
        Kind::Regression | Kind::Logistic => {
            let logistic = spec.analysis == Kind::Logistic;
            let kx = model.len() - 1;
            if logistic && c.original[0].iter().flatten().any(|v| *v != 0.0 && *v != 1.0) {
                fail(&mut b, "The outcome of a logistic regression must be coded 0 and 1 (1 for the event modeled).");
                return Ok(b);
            }
            let mut qs: Vec<Vec<f64>> = vec![Vec::new(); kx + 1];
            let mut us: Vec<Vec<f64>> = vec![Vec::new(); kx + 1];
            // Linear regression: each completed dataset's R², adjusted R² and standardized coefficients (PS-15).
            let mut r2s: Vec<(f64, f64)> = Vec::new();
            let mut betas: Vec<Vec<f64>> = vec![Vec::new(); kx];
            let sd = |v: &[f64]| { let m = v.iter().sum::<f64>() / v.len() as f64; (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (v.len() as f64 - 1.0)).sqrt() };
            for s in &c.sets {
                if !logistic {
                    if let Some(o) = super::process::ols(&s[0], &s[1..=kx].to_vec()) {
                        let adj = 1.0 - (1.0 - o.r2) * (n as f64 - 1.0) / (n as f64 - kx as f64 - 1.0);
                        r2s.push((o.r2, adj));
                        let sy = sd(&s[0]);
                        for j in 0..kx {
                            betas[j].push(o.b[j + 1] * sd(&s[1 + j]) / sy);
                        }
                    }
                }
                let x: Vec<Vec<f64>> = s[1..=kx].to_vec();
                let fit = if logistic { logit(&s[0], &x) } else { lm(&s[0], &x) };
                let Some((bb, cov)) = fit else {
                    fail(&mut b, "The model could not be fitted to a completed dataset: the predictors may be collinear, or an outcome group may be separated.");
                    return Ok(b);
                };
                for j in 0..=kx {
                    qs[j].push(bb[j]);
                    us[j].push(cov[j][j]);
                }
            }
            let dfcom = (n - kx - 1) as f64;
            for j in 0..=kx {
                let pl = pool(&qs[j], &us[j], dfcom);
                let label = if j == 0 { "(Intercept)".to_string() } else { labels[j].clone() };
                put(&mut b, if j == 0 { "b0".into() } else { format!("term.{j}") }, label, &pl, logistic);
            }
            b.tables.push(Table { id: "pooled".into(), title: if logistic { "Pooled coefficients (log odds)".into() } else { "Pooled coefficients".into() }, columns: columns(logistic), rows: std::mem::take(&mut rows), footnotes: vec![foot.clone()] });
            if !logistic && r2s.len() == m {
                // R² pooled as mice's pool.r.squared does (Harel, 2009): the mean of Fisher's z of each R's square
                // root, transformed back; each standardized coefficient is the mean over the imputations.
                let harel = |v: &mut dyn Iterator<Item = f64>| { let z: Vec<f64> = v.map(|r2| r2.max(0.0).sqrt().min(1.0 - 1e-15).atanh()).collect(); (z.iter().sum::<f64>() / z.len() as f64).tanh().powi(2) };
                let r2 = harel(&mut r2s.iter().map(|x| x.0));
                let adj = harel(&mut r2s.iter().map(|x| x.1));
                set(&mut b, "r2", r2);
                set(&mut b, "r2.adj", adj);
                let (lo, hi) = r2s.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), x| (l.min(x.0), h.max(x.0)));
                let mut srows = Vec::new();
                for j in 0..kx {
                    let beta = betas[j].iter().sum::<f64>() / m as f64;
                    set(&mut b, format!("term.{}.beta", j + 1), beta);
                    srows.push(vec![text(&labels[j + 1]), num(beta, 3)]);
                }
                b.tables.push(Table {
                    id: "standardized".into(),
                    title: "Standardized coefficients and R²".into(),
                    columns: vec!["Term".into(), "β".into()],
                    rows: srows,
                    footnotes: vec![format!(
                        "β: each completed dataset's standardized coefficient, averaged over the {m} imputations. Pooled R² = {}, adjusted R² = {} (Fisher's z of R, averaged and transformed back, as mice's pool.r.squared); R² ranged from {} to {} across imputations.",
                        apa::num(r2, 3), apa::num(adj, 3), apa::num(lo, 3), apa::num(hi, 3)
                    )],
                });
            }
        }
    }
    b.diagnostics.push(not_assessed("mar", "Missing at random", "Multiple imputation assumes the values are missing at random given the variables in the imputation model. Add auxiliary variables that predict missingness or the missing values."));
    Ok(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Column;

    fn data() -> Dataset {
        let mut ds = Dataset::new("mi");
        let y = vec![Some(3.0), Some(4.0), None, Some(6.0), Some(5.0), Some(7.0), None, Some(9.0), Some(8.0), Some(6.0), Some(4.0), Some(7.0)];
        let g = vec![Some(1.0), Some(1.0), Some(1.0), Some(2.0), None, Some(2.0), Some(2.0), Some(3.0), Some(3.0), Some(3.0), Some(1.0), Some(2.0)];
        let x = vec![Some(1.0), Some(2.0), Some(2.0), Some(3.0), Some(3.0), Some(4.0), Some(4.0), Some(5.0), None, Some(4.0), Some(2.0), Some(3.0)];
        let e = vec![Some(0.0), Some(1.0), Some(0.0), Some(1.0), Some(0.0), None, Some(1.0), Some(0.0), Some(1.0), Some(1.0), Some(0.0), Some(1.0)];
        for (n, c) in [("y", y), ("g", g), ("x", x), ("e", e)] {
            ds.add_variable(n, Column::Numeric(c)).unwrap();
        }
        ds
    }

    #[test]
    fn matching_keeps_codes_and_the_imputations_repeat_from_the_seed() {
        let ds = data();
        let names: Vec<String> = ["y", "g", "x", "e"].iter().map(|s| s.to_string()).collect();
        let c = completed(&ds, &names, 5, 5, Method::Pmm, 7).unwrap();
        for s in &c.sets {
            assert!(s[1].iter().all(|v| [1.0, 2.0, 3.0].contains(v)), "group codes stay codes");
            assert!(s[3].iter().all(|v| *v == 0.0 || *v == 1.0), "a 0/1 variable stays 0/1");
            // Observed values are kept.
            assert_eq!(s[0][0], 3.0);
        }
        let again = completed(&ds, &names, 5, 5, Method::Pmm, 7).unwrap();
        assert_eq!(c.sets, again.sets);
        let st = stacked(&c, "imputed").unwrap();
        assert_eq!(st.n_rows(), 12 * 6);
        assert_eq!(st.variables.iter().map(|v| v.name.as_str()).collect::<Vec<_>>(), ["imp", "id", "y", "g", "x", "e"]);
    }

    #[test]
    fn with_nothing_missing_the_pooled_results_are_the_complete_data_ones() {
        let mut ds = Dataset::new("full");
        ds.add_variable("y", Column::Numeric(vec![Some(3.0), Some(4.0), Some(5.0), Some(6.0), Some(5.0), Some(7.0), Some(8.0), Some(9.0)])).unwrap();
        ds.add_variable("g", Column::Numeric(vec![Some(1.0), Some(1.0), Some(1.0), Some(2.0), Some(2.0), Some(2.0), Some(3.0), Some(3.0)])).unwrap();
        let spec: Spec = serde_json::from_value(serde_json::json!({ "analysis": "anova", "outcome": "y", "group": "g", "imputations": 3 })).unwrap();
        let r = run(&ds, &spec).unwrap();
        // The classical one-way ANOVA: group means 4, 6, 8.5.
        assert!((r.number("group.1.b").unwrap() - 4.0).abs() < 1e-10);
        assert!((r.number("group.3.b").unwrap() - 8.5).abs() < 1e-10);
        // With no between-imputation variance, D1 is the classical one-way F.
        let f = r.number("d1.f").unwrap();
        let grand = 47.0 / 8.0;
        let between: f64 = [(3.0, 4.0), (3.0, 6.0), (2.0, 8.5)].iter().map(|&(k, m): &(f64, f64)| k * (m - grand).powi(2)).sum();
        let within: f64 = [(3.0, 4.0), (4.0, 4.0), (5.0, 4.0), (6.0, 6.0), (5.0, 6.0), (7.0, 6.0), (8.0, 8.5), (9.0, 8.5)].iter().map(|&(v, m): &(f64, f64)| (v - m).powi(2)).sum();
        let classical = (between / 2.0) / (within / 5.0);
        assert!((f - classical).abs() < 1e-6, "{f} vs {classical}");
        // Regression with nothing missing: R², adjusted R² and β are the complete-data ones (PS-15). y on x: y =
        // 3,4,5,6,5,7,8,9 and x = 1..8 give r = 0.9611 (R's cor), so R² = r² and β = r.
        ds.add_variable("x", Column::Numeric((1..=8).map(|i| Some(i as f64)).collect())).unwrap();
        let spec: Spec = serde_json::from_value(serde_json::json!({ "analysis": "regression", "outcome": "y", "predictors": ["x"], "imputations": 3 })).unwrap();
        let r = run(&ds, &spec).unwrap();
        let (y, x) = ([3.0, 4.0, 5.0, 6.0, 5.0, 7.0, 8.0, 9.0], [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]);
        let (my, mx) = (y.iter().sum::<f64>() / 8.0, 4.5);
        let sxy: f64 = y.iter().zip(&x).map(|(a, c)| (a - my) * (c - mx)).sum();
        let rr = sxy / (y.iter().map(|a| (a - my).powi(2)).sum::<f64>() * x.iter().map(|c| (c - mx).powi(2)).sum::<f64>()).sqrt();
        assert!((r.number("r2").unwrap() - rr * rr).abs() < 1e-10);
        assert!((r.number("r2.adj").unwrap() - (1.0 - (1.0 - rr * rr) * 7.0 / 6.0)).abs() < 1e-10);
        assert!((r.number("term.1.beta").unwrap() - rr).abs() < 1e-10);
        assert!(r.tables.iter().any(|t| t.id == "standardized"));
    }

    #[test]
    fn each_analysis_pools_and_says_what_it_did() {
        let ds = data();
        for (kind, extra) in [
            ("descriptives", serde_json::json!({ "variables": ["y", "x"] })),
            ("ttest", serde_json::json!({ "outcome": "y", "group": "g", "groups": [1, 2] })),
            ("anova", serde_json::json!({ "outcome": "y", "group": "g" })),
            ("regression", serde_json::json!({ "outcome": "y", "predictors": ["x"] })),
            ("logistic", serde_json::json!({ "outcome": "e", "predictors": ["x"] })),
        ] {
            let mut v = extra;
            v["analysis"] = serde_json::json!(kind);
            v["imputations"] = serde_json::json!(5);
            let r = run(&ds, &serde_json::from_value(v).unwrap()).unwrap();
            assert!(matches!(r.status, crate::result::Status::Ok), "{kind}: {:?}", r.status);
            assert!(!r.tables.is_empty());
        }
        let bad: Spec = serde_json::from_value(serde_json::json!({ "analysis": "logistic", "outcome": "y", "predictors": ["x"], "imputations": 5 })).unwrap();
        assert!(!matches!(run(&ds, &bad).unwrap().status, crate::result::Status::Ok), "a logistic outcome must be 0/1");
    }
}
