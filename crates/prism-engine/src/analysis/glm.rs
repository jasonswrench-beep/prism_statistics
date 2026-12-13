//! Generalized linear models (`reg.glm`): a family and a link, fitted as R's `glm` fits them.
//!
//! Families: gaussian, binomial (a 0/1 outcome), Poisson, gamma and inverse Gaussian, with the variance functions 1,
//! μ(1 − μ), μ, μ² and μ³. Links: identity, log, logit, probit, complementary log-log, inverse (1/μ), 1/μ² and square
//! root; each family has R's canonical link as its default. Fitting is iteratively reweighted least squares from R's
//! starting values (`mustart`), with step-halving when a step leaves the family's range, until the deviance changes by
//! less than 10⁻¹² of itself and the coefficients by less than 10⁻¹¹.
//!
//! Standard errors are √(φ · (X′WX)⁻¹). For binomial and Poisson the dispersion φ is 1 and tests are z tests; for the
//! others φ is the Pearson chi-square over the residual df and tests are t tests on those df, as `summary.glm`. The
//! model test compares the deviance with the intercept-only model's: a chi-square when φ is 1, an F test (the change in
//! deviance per df over φ) otherwise, as `anova(fit, test = "F")`. AIC follows each family's `aic` in R. Intervals are
//! Wald intervals (`confint.default`), with t quantiles when φ is estimated.

use prismqda_stats::dist::{chisq_sf, f_sf, ln_gamma, norm_cdf, norm_quantile, norm_two_sided, t_quantile, t_two_sided};
use serde::{Deserialize, Serialize};

use super::common::{self, *};
use super::linalg::{invert, Mat};
use super::regression::{self, Factor};
use crate::apa;
use crate::error::Result;
use crate::model::Dataset;
use crate::result::{Cell, ResultBundle, Table};

pub const METHOD_ID: &str = "reg.glm";
/// 2: an inverse Gaussian fit that fails from the usual starting means starts again from a gamma fit.
pub const METHOD_VERSION: u32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Family {
    #[default]
    Gaussian,
    Binomial,
    Poisson,
    Gamma,
    InverseGaussian,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Link {
    Identity,
    Log,
    Logit,
    Probit,
    Cloglog,
    Inverse,
    InverseSquared,
    Sqrt,
}

impl Family {
    fn canonical(self) -> Link {
        match self {
            Family::Gaussian => Link::Identity,
            Family::Binomial => Link::Logit,
            Family::Poisson => Link::Log,
            Family::Gamma => Link::Inverse,
            Family::InverseGaussian => Link::InverseSquared,
        }
    }
    fn words(self) -> &'static str {
        match self {
            Family::Gaussian => "Gaussian",
            Family::Binomial => "binomial",
            Family::Poisson => "Poisson",
            Family::Gamma => "gamma",
            Family::InverseGaussian => "inverse Gaussian",
        }
    }
    fn fixed_dispersion(self) -> bool {
        matches!(self, Family::Binomial | Family::Poisson)
    }
    fn variance(self, mu: f64) -> f64 {
        match self {
            Family::Gaussian => 1.0,
            Family::Binomial => mu * (1.0 - mu),
            Family::Poisson => mu,
            Family::Gamma => mu * mu,
            Family::InverseGaussian => mu * mu * mu,
        }
    }
    fn valid_mu(self, mu: f64) -> bool {
        mu.is_finite()
            && match self {
                Family::Gaussian => true,
                Family::Binomial => mu > 0.0 && mu < 1.0,
                _ => mu > 0.0,
            }
    }
    /// The unit deviance of one case.
    fn dev(self, y: f64, mu: f64) -> f64 {
        let ylogy = |a: f64, b: f64| if a == 0.0 { 0.0 } else { a * (a / b).ln() };
        match self {
            Family::Gaussian => (y - mu).powi(2),
            Family::Binomial => 2.0 * (ylogy(y, mu) + ylogy(1.0 - y, 1.0 - mu)),
            Family::Poisson => 2.0 * (ylogy(y, mu) - (y - mu)),
            Family::Gamma => -2.0 * ((y / mu).ln() - (y - mu) / mu),
            Family::InverseGaussian => (y - mu).powi(2) / (y * mu * mu),
        }
    }
    /// R's `family$aic` (−2 log-likelihood, with the dispersion's own term where R adds it), before 2 × rank.
    fn aic(self, y: &[f64], mu: &[f64], dev: f64) -> f64 {
        let n = y.len() as f64;
        match self {
            Family::Gaussian => n * ((2.0 * std::f64::consts::PI * dev / n).ln() + 1.0) + 2.0,
            Family::Binomial => -2.0 * y.iter().zip(mu).map(|(y, m)| if *y == 1.0 { m.ln() } else { (1.0 - m).ln() }).sum::<f64>(),
            Family::Poisson => -2.0 * y.iter().zip(mu).map(|(y, m)| y * m.ln() - m - ln_gamma(y + 1.0)).sum::<f64>(),
            Family::Gamma => {
                let disp = dev / n;
                let shape = 1.0 / disp;
                // dgamma(y, shape, scale = μ·disp)
                -2.0 * y.iter().zip(mu).map(|(y, m)| {
                    let scale = m * disp;
                    (shape - 1.0) * y.ln() - y / scale - ln_gamma(shape) - shape * scale.ln()
                }).sum::<f64>() + 2.0
            }
            Family::InverseGaussian => {
                let disp = dev / n;
                n * ((disp * 2.0 * std::f64::consts::PI).ln() + 1.0) + 3.0 * y.iter().map(|v| v.ln()).sum::<f64>() + 2.0
            }
        }
    }
    /// R's starting means.
    fn start(self, y: f64) -> f64 {
        match self {
            Family::Binomial => (y + 0.5) / 2.0,
            Family::Poisson => y + 0.1,
            _ => y,
        }
    }
}

impl Link {
    fn words(self) -> &'static str {
        match self {
            Link::Identity => "identity",
            Link::Log => "log",
            Link::Logit => "logit",
            Link::Probit => "probit",
            Link::Cloglog => "complementary log-log",
            Link::Inverse => "inverse",
            Link::InverseSquared => "1/μ²",
            Link::Sqrt => "square root",
        }
    }
    fn r(self) -> &'static str {
        match self {
            Link::Identity => "identity",
            Link::Log => "log",
            Link::Logit => "logit",
            Link::Probit => "probit",
            Link::Cloglog => "cloglog",
            Link::Inverse => "inverse",
            Link::InverseSquared => "1/mu^2",
            Link::Sqrt => "sqrt",
        }
    }
    fn eta(self, mu: f64) -> f64 {
        match self {
            Link::Identity => mu,
            Link::Log => mu.ln(),
            Link::Logit => (mu / (1.0 - mu)).ln(),
            Link::Probit => norm_quantile(mu),
            Link::Cloglog => (-(1.0 - mu).ln()).ln(),
            Link::Inverse => 1.0 / mu,
            Link::InverseSquared => 1.0 / (mu * mu),
            Link::Sqrt => mu.sqrt(),
        }
    }
    /// μ from η, with R's guards against 0 and 1 for the binomial links.
    fn mu(self, eta: f64) -> f64 {
        let eps = f64::EPSILON;
        match self {
            Link::Identity => eta,
            Link::Log => eta.exp().max(eps),
            Link::Logit => {
                let e = (-eta).exp();
                (1.0 / (1.0 + e)).clamp(eps, 1.0 - eps)
            }
            Link::Probit => {
                let t = -norm_quantile(eps);
                norm_cdf(eta.clamp(-t, t))
            }
            Link::Cloglog => (-(-(eta.exp())).exp_m1()).clamp(eps, 1.0 - eps),
            Link::Inverse => 1.0 / eta,
            Link::InverseSquared => 1.0 / eta.sqrt(),
            Link::Sqrt => eta * eta,
        }
    }
    fn dmu(self, eta: f64) -> f64 {
        let eps = f64::EPSILON;
        match self {
            Link::Identity => 1.0,
            Link::Log => eta.exp().max(eps),
            Link::Logit => {
                let e = (-eta.abs()).exp();
                (e / (1.0 + e).powi(2)).max(eps)
            }
            Link::Probit => ((-0.5 * eta * eta).exp() / (2.0 * std::f64::consts::PI).sqrt()).max(eps),
            Link::Cloglog => {
                let e = eta.min(700.0);
                (e.exp() * (-(e.exp())).exp()).max(eps)
            }
            Link::Inverse => -1.0 / (eta * eta),
            Link::InverseSquared => -1.0 / (2.0 * eta.powf(1.5)),
            Link::Sqrt => 2.0 * eta,
        }
    }
    /// Whether exp(b) is a ratio people read (odds, rates or means).
    fn ratio(self) -> Option<&'static str> {
        match self {
            Link::Log => Some("Ratio"),
            Link::Logit => Some("Odds ratio"),
            _ => None,
        }
    }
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
    #[serde(default)]
    pub family: Family,
    /// The link; the family's canonical link when left out.
    #[serde(default)]
    pub link: Option<Link>,
    /// An offset variable, entered as it is (take its log for a log link's exposure first).
    #[serde(default)]
    pub offset: Option<String>,
    #[serde(default = "d_level")]
    pub level: f64,
}

pub(crate) struct Fit {
    pub beta: Vec<f64>,
    /// (X′WX)⁻¹ at the estimate.
    pub xtwx_inv: Mat,
    pub mu: Vec<f64>,
    pub deviance: f64,
    pub iterations: usize,
}

/// IRLS for a family and link. `cols` are the predictors (the intercept is added); `offset` enters η as it is.
///
/// The inverse Gaussian's first step from R's starting means often leaves its range (its variance grows as μ³), with no
/// earlier step to halve back to. Then, as R's glm can be started, it starts from a gamma fit with the same link.
pub(crate) fn fit(y: &[f64], cols: &[Vec<f64>], offset: &[f64], family: Family, link: Link) -> Option<Fit> {
    fit_from(y, cols, offset, family, link, None).or_else(|| {
        if family != Family::InverseGaussian {
            return None;
        }
        let g = fit_from(y, cols, offset, Family::Gamma, link, None)?;
        fit_from(y, cols, offset, family, link, Some(g.beta))
    })
}

fn fit_from(y: &[f64], cols: &[Vec<f64>], offset: &[f64], family: Family, link: Link, start: Option<Vec<f64>>) -> Option<Fit> {
    let n = y.len();
    let p = cols.len() + 1;
    let row = |i: usize| -> Vec<f64> { std::iter::once(1.0).chain(cols.iter().map(|c| c[i])).collect() };
    let x: Vec<Vec<f64>> = (0..n).map(row).collect();
    let mut eta: Vec<f64> = match &start {
        Some(b) => (0..n).map(|i| x[i].iter().zip(b).map(|(a, c)| a * c).sum::<f64>() + offset[i]).collect(),
        None => y.iter().map(|&v| link.eta(family.start(v))).collect(),
    };
    let mut mu: Vec<f64> = eta.iter().map(|&e| link.mu(e)).collect();
    if !mu.iter().all(|&v| family.valid_mu(v)) {
        return None;
    }
    let mut dev: f64 = y.iter().zip(&mu).map(|(a, m)| family.dev(*a, *m)).sum();
    let mut beta: Option<Vec<f64>> = start;
    let mut last_inv = None;
    for it in 1..=100 {
        // Working response and weights.
        let mut xtwx = vec![vec![0.0; p]; p];
        let mut xtwz = vec![0.0; p];
        for i in 0..n {
            let d = link.dmu(eta[i]);
            let w = d * d / family.variance(mu[i]);
            if !w.is_finite() || w <= 0.0 {
                return None;
            }
            let z = eta[i] - offset[i] + (y[i] - mu[i]) / d;
            for a in 0..p {
                xtwz[a] += w * x[i][a] * z;
                for c in 0..p {
                    xtwx[a][c] += w * x[i][a] * x[i][c];
                }
            }
        }
        let inv = invert(&xtwx)?;
        let mut b: Vec<f64> = (0..p).map(|a| (0..p).map(|c| inv[a][c] * xtwz[c]).sum()).collect();
        // Step-halving while the step leaves the family's range or the deviance isn't finite.
        let mut tries = 0;
        let (new_eta, new_mu, new_dev) = loop {
            let e: Vec<f64> = (0..n).map(|i| x[i].iter().zip(&b).map(|(a, c)| a * c).sum::<f64>() + offset[i]).collect();
            let m: Vec<f64> = e.iter().map(|&v| link.mu(v)).collect();
            let ok = m.iter().all(|&v| family.valid_mu(v)) && e.iter().all(|v| v.is_finite());
            let dv: f64 = if ok { y.iter().zip(&m).map(|(a, mm)| family.dev(*a, *mm)).sum() } else { f64::NAN };
            if ok && dv.is_finite() {
                break (e, m, dv);
            }
            tries += 1;
            let old = beta.clone()?;
            if tries > 30 {
                return None;
            }
            b = b.iter().zip(&old).map(|(nb, ob)| (nb + ob) / 2.0).collect();
        };
        // Converged when the deviance has stopped changing and so have the coefficients.
        let still = beta.as_ref().is_none_or(|o| o.iter().zip(&b).any(|(x, y)| (x - y).abs() > 1e-11 * y.abs().max(1.0)));
        let done = (new_dev - dev).abs() / (new_dev.abs() + 0.1) < 1e-12 && !still;
        eta = new_eta;
        mu = new_mu;
        dev = new_dev;
        beta = Some(b);
        last_inv = Some(inv);
        if done && it > 1 {
            // (X′WX)⁻¹ at the final estimate.
            let mut xtwx = vec![vec![0.0; p]; p];
            for i in 0..n {
                let d = link.dmu(eta[i]);
                let w = d * d / family.variance(mu[i]);
                for a in 0..p {
                    for c in 0..p {
                        xtwx[a][c] += w * x[i][a] * x[i][c];
                    }
                }
            }
            return Some(Fit { beta: beta?, xtwx_inv: invert(&xtwx)?, mu, deviance: dev, iterations: it });
        }
    }
    let _ = last_inv;
    None
}

pub fn run(ds: &Dataset, spec: &Spec) -> Result<ResultBundle> {
    check_level(spec.level)?;
    let reg = regression::Spec { dependent: spec.dependent.clone(), covariates: spec.covariates.clone(), factors: spec.factors.clone(), level: spec.level, blocks: Vec::new(), interactions: Vec::new(), center: false, plots: false, robust: Default::default(), bayes: Default::default(), prior_scale: Default::default(), leave_out: Vec::new() };
    let mut pr = regression::prepare(ds, &reg)?;
    let mut offset = vec![0.0; pr.y.len()];
    let mut offset_label = None;
    if let Some(o) = &spec.offset {
        let cells = numeric(ds, o)?;
        let idx: Vec<usize> = (0..pr.used.len()).filter(|&i| cells[pr.used[i]].value().is_some()).collect();
        if idx.len() < pr.used.len() {
            pr.y = idx.iter().map(|&i| pr.y[i]).collect();
            pr.columns = pr.columns.iter().map(|c| idx.iter().map(|&i| c[i]).collect()).collect();
            pr.used = idx.iter().map(|&i| pr.used[i]).collect();
        }
        offset = pr.used.iter().map(|&r| cells[r].value().expect("checked")).collect();
        offset_label = Some(ds.variable(o)?.display_name().to_string());
    }
    let family = spec.family;
    let link = spec.link.unwrap_or_else(|| family.canonical());
    let n = pr.y.len();
    let lv = level_text(spec.level);
    let fixed = family.fixed_dispersion();
    let note = format!(
        "Generalized linear model: {} family, {} link{}, fitted by iteratively reweighted least squares (as R's glm). {} Wald intervals ({lv}). Cases were used when every variable had a valid value. Computed by PrismStatistics.",
        family.words(),
        link.words(),
        offset_label.as_ref().map_or(String::new(), |o| format!(", {o} as an offset")),
        if fixed { "The dispersion is 1; tests are z tests." } else { "The dispersion is estimated from the Pearson chi-square; tests are t tests on the residual df." }
    );
    let mut b = common::bundle(METHOD_ID, METHOD_VERSION, format!("Generalized Linear Model: {}", pr.y_label), serde_json::to_value(spec).expect("a spec always serializes"), pr.tally.accounting(pr.total, n), note);
    set_text(&mut b, "y.label", pr.y_label.clone());
    set_text(&mut b, "family", family.words());
    set_text(&mut b, "link", link.r());
    set(&mut b, "n", n as f64);
    set(&mut b, "level", spec.level);
    let bad = match family {
        Family::Binomial => pr.y.iter().any(|v| *v != 0.0 && *v != 1.0).then(|| format!("{} must be 0 or 1 for a binomial model.", pr.y_label)),
        Family::Poisson => pr.y.iter().any(|v| *v < 0.0 || v.fract() != 0.0).then(|| format!("{} must be counts (whole numbers of zero or more) for a Poisson model.", pr.y_label)),
        Family::Gamma | Family::InverseGaussian => pr.y.iter().any(|v| *v <= 0.0).then(|| format!("{} must be above 0 for a {} model.", pr.y_label, family.words())),
        Family::Gaussian => None,
    };
    if let Some(why) = bad {
        fail(&mut b, why);
        return Ok(b);
    }
    let p = pr.columns.len() + 1;
    if n <= p {
        fail(&mut b, format!("The model has {p} coefficients and only {n} cases."));
        return Ok(b);
    }
    let Some(f) = fit(&pr.y, &pr.columns, &offset, family, link) else {
        fail(&mut b, "The model could not be fitted: the predictors may be collinear, or the link takes the means out of the family's range. Try the family's usual link.");
        return Ok(b);
    };
    let df_res = (n - p) as f64;
    let pearson: f64 = pr.y.iter().zip(&f.mu).map(|(y, m)| (y - m).powi(2) / family.variance(*m)).sum();
    let phi = if fixed { 1.0 } else { pearson / df_res };
    let q = if fixed { norm_quantile(1.0 - (1.0 - spec.level) / 2.0) } else { t_quantile(1.0 - (1.0 - spec.level) / 2.0, df_res) };
    let ratio = link.ratio();
    let mut rows = Vec::new();
    for j in 0..p {
        let name = if j == 0 { "(Intercept)".to_string() } else { pr.names[j - 1].clone() };
        let est = f.beta[j];
        let se = (phi * f.xtwx_inv[j][j]).sqrt();
        let stat = est / se;
        let pv = if fixed { norm_two_sided(stat) } else { t_two_sided(stat, df_res) };
        let key = format!("term.{j}");
        set_text(&mut b, format!("{key}.label"), name.clone());
        for (k, v) in [("b", est), ("se", se), (if fixed { "z" } else { "t" }, stat), ("p", pv), ("lower", est - q * se), ("upper", est + q * se)] {
            set(&mut b, format!("{key}.{k}"), v);
        }
        // 4 decimals, more when the SE would show fewer than two digits: a gamma model with an inverse link has
        // coefficients near 1e-5, which 4 decimals print as 0.0000.
        let d = (4..=10).find(|&d| !se.is_finite() || se == 0.0 || se * 10f64.powi(d as i32) >= 9.95).unwrap_or(10);
        let mut row = vec![text(&name), num(est, d), num(se, d), num(stat, 3), crate::analysis::common::p(pv), num(est - q * se, d), num(est + q * se, d)];
        if ratio.is_some() {
            if j == 0 {
                row.push(Cell::Empty);
            } else {
                set(&mut b, format!("{key}.ratio"), est.exp());
                row.push(num(est.exp(), 3));
            }
        }
        rows.push(row);
    }
    let mut columns = vec!["Predictor".to_string(), "b".into(), "SE".into(), if fixed { "z".into() } else { "t".into() }, "p".into(), format!("{lv} CI lower"), format!("{lv} CI upper")];
    if let Some(r) = ratio {
        columns.push(format!("{r} (exp b)"));
    }
    b.tables.push(Table {
        id: "coefficients".into(),
        title: "Coefficients".into(),
        columns,
        rows,
        footnotes: vec![format!("Coefficients are on the {} scale of the mean: the change in {} for a one-unit increase (or against the reference category).", link.words(), match link { Link::Identity => "the mean".to_string(), l => format!("{}(mean)", l.r()) })],
    });
    let aic = family.aic(&pr.y, &f.mu, f.deviance) + 2.0 * p as f64;
    for (k, v) in [("deviance", f.deviance), ("df.residual", df_res), ("pearson", pearson), ("dispersion", phi), ("aic", aic), ("iterations", f.iterations as f64)] {
        set(&mut b, k, v);
    }
    // Against the intercept-only model (with the same offset).
    // Each row: statistic, value, df, p (only the model test has one).
    let mut fit_rows = vec![vec![text("Residual deviance"), num(f.deviance, 3), num(df_res, 0), Cell::Empty]];
    if let Some(f0) = fit(&pr.y, &[], &offset, family, link) {
        let dfm = (p - 1) as f64;
        let change = f0.deviance - f.deviance;
        set(&mut b, "null.deviance", f0.deviance);
        fit_rows.insert(0, vec![text("Null deviance"), num(f0.deviance, 3), num(n as f64 - 1.0, 0), Cell::Empty]);
        if dfm > 0.0 {
            if fixed {
                let pv = chisq_sf(change, dfm);
                for (k, v) in [("chi2", change), ("df", dfm), ("p", pv)] {
                    set(&mut b, k, v);
                }
                fit_rows.push(vec![text("Change in deviance (χ² test against no predictors)"), num(change, 3), num(dfm, 0), crate::analysis::common::p(pv)]);
            } else {
                let fv = change / dfm / phi;
                let pv = f_sf(fv, dfm, df_res);
                for (k, v) in [("F", fv), ("df1", dfm), ("df2", df_res), ("p", pv)] {
                    set(&mut b, k, v);
                }
                fit_rows.push(vec![text("Change in deviance"), num(change, 3), num(dfm, 0), Cell::Empty]);
                fit_rows.push(vec![text("F test against no predictors"), num(fv, 3), text(format!("{}, {}", apa::df(dfm), apa::df(df_res))), crate::analysis::common::p(pv)]);
            }
        }
    }
    fit_rows.push(vec![text("Pearson chi-square"), num(pearson, 3), num(df_res, 0), Cell::Empty]);
    fit_rows.push(vec![text(if fixed { "Dispersion (fixed)" } else { "Dispersion (estimated)" }), num(phi, 4), Cell::Empty, Cell::Empty]);
    fit_rows.push(vec![text("AIC"), num(aic, 3), Cell::Empty, Cell::Empty]);
    b.tables.push(Table { id: "fit".into(), title: "Model fit".into(), columns: vec!["Statistic".into(), "Value".into(), "df".into(), "p".into()], rows: fit_rows, footnotes: Vec::new() });
    // Every family has Checks (PS-198): the dispersion for binomial and Poisson, the residuals for all.
    if fixed && pearson / df_res <= 1.5 {
        b.diagnostics.push(crate::result::Diagnostic { id: "dispersion".into(), title: "Overdispersion".into(), state: crate::result::DiagnosticState::NoConcernDetected, message: format!("The Pearson chi-square is {} times its degrees of freedom.", crate::apa::num(pearson / df_res, 2)) });
    }
    if !fixed {
        b.diagnostics.push(crate::result::Diagnostic { id: "dispersion".into(), title: "Dispersion".into(), state: crate::result::DiagnosticState::NoConcernDetected, message: format!("The dispersion is estimated from the data (φ = {}), so the standard errors allow for it.", crate::apa::num(phi, 4)) });
    }
    b.diagnostics.push(not_assessed("residuals", "Residuals", "The model assumes the chosen family and link describe the outcome: plot the deviance residuals against the fitted values (no curve or funnel) and look for cases with large residuals."));
    if fixed && pearson / df_res > 1.5 {
        b.diagnostics.push(crate::result::Diagnostic { id: "dispersion".into(), title: "Overdispersion".into(), state: crate::result::DiagnosticState::ReviewNeeded, message: format!("The Pearson chi-square is {} times its degrees of freedom: the outcome varies more than the {} family allows, so the standard errors are too small.", apa::num(pearson / df_res, 2), family.words()) });
    }
    Ok(b)
}
