//! Bayesian SEM (checklist C4g), with blavaan's default priors, sampled by the No-U-Turn sampler.
//!
//! Priors (blavaan's defaults): normal(0, 10) on loadings and regressions, normal(0, 32) on observed intercepts and
//! normal(0, 10) on latent means; gamma(1, 0.5) on every standard deviation; and a uniform prior on correlations (LKJ(1)
//! among factors, beta(1, 1) on (ρ + 1)/2 for residual covariances), within positive-definite covariance matrices. As in
//! blavaan, there is no mean structure unless intercepts are written, and observed predictors' moments are fixed.
//!
//! Sampling is on an unconstrained scale (log standard deviations, Fisher-z correlations, with the Jacobians in the
//! density). The likelihood's gradient is the analytic one of the ML fit function. Each chain starts near the ML
//! estimates and runs NUTS (Hoffman & Gelman, 2014) with step sizes tuned by dual averaging and a diagonal metric
//! estimated during warm-up, from a seeded generator. Reported: posterior means, standard deviations and 95% equal-tail
//! intervals, split-R̂ (PSRF), the posterior predictive p (χ² discrepancy), DIC, WAIC and LOOIC (PSIS-LOO as R's loo,
//! see [`super::loo`], with its Pareto k diagnostics).

use prismqda_stats::rng::SplitMix64;

use super::estimate::{self, Block};
use super::model::{Matrix, Model};
use crate::analysis::linalg::{cholesky, Mat};

/// How a free parameter sits on the sampling scale.
#[derive(Debug, Clone, Copy)]
pub enum Kind {
    /// Loadings and regressions (prior sd 10), intercepts (prior sd 32 or 10).
    Normal(f64),
    /// A variance: θ = exp(2u), with a gamma(1, rate) prior on its standard deviation.
    Var(f64),
    /// A covariance between two variables: θ = tanh(u)·sd_a·sd_b, each sd from a free variance (its index) or fixed.
    Cov(Sd, Sd),
}

#[derive(Debug, Clone, Copy)]
pub enum Sd {
    Free(usize),
    Fixed(f64),
}

/// The priors' scales: normal sds on loadings and regressions and on intercepts (observed; latent means take the
/// paths' sd), and the gamma(1, rate) rate on standard deviations. blavaan's defaults are 10, 32 and 0.5 (PS-173).
#[derive(Debug, Clone, Copy)]
pub struct Priors {
    pub paths: f64,
    pub intercepts: f64,
    pub sd_rate: f64,
}

impl Default for Priors {
    fn default() -> Self {
        Priors { paths: 10.0, intercepts: 32.0, sd_rate: 0.5 }
    }
}

/// Each free parameter's kind with blavaan's default priors, or None when the model has a parameter the sampler can't
/// place.
pub fn kinds(model: &Model) -> Option<Vec<Kind>> {
    kinds_with(model, Priors::default())
}

pub fn kinds_with(model: &Model, pr: Priors) -> Option<Vec<Kind>> {
    let mut out = Vec::new();
    for k in 0..model.nfree {
        let p = model.params.iter().find(|p| p.free == Some(k))?;
        out.push(match p.mat {
            Matrix::A => Kind::Normal(pr.paths),
            Matrix::M => Kind::Normal(if p.i < model.p() { pr.intercepts } else { pr.paths }),
            Matrix::S if p.i == p.j => Kind::Var(pr.sd_rate),
            Matrix::S => {
                let sd = |v: usize| -> Option<Sd> {
                    let q = model.params.iter().find(|q| q.group == p.group && q.mat == Matrix::S && q.i == v && q.j == v)?;
                    Some(match q.free {
                        Some(f) => Sd::Free(f),
                        None => Sd::Fixed(q.value.max(0.0).sqrt()),
                    })
                };
                Kind::Cov(sd(p.i)?, sd(p.j)?)
            }
            Matrix::T => return None,
        });
    }
    Some(out)
}

pub struct Target<'a> {
    pub model: &'a Model,
    pub blocks: &'a [Block],
    pub n: f64,
    pub kinds: Vec<Kind>,
}

impl Target<'_> {
    pub fn theta(&self, u: &[f64]) -> Vec<f64> {
        let mut th = vec![0.0; u.len()];
        for (k, kind) in self.kinds.iter().enumerate() {
            th[k] = match kind {
                Kind::Normal(_) => u[k],
                Kind::Var(_) => (2.0 * u[k]).exp(),
                Kind::Cov(..) => 0.0,
            };
        }
        for (k, kind) in self.kinds.iter().enumerate() {
            if let Kind::Cov(a, b) = kind {
                th[k] = u[k].tanh() * self.sd(a, u) * self.sd(b, u);
            }
        }
        th
    }

    fn sd(&self, s: &Sd, u: &[f64]) -> f64 {
        match s {
            Sd::Free(i) => u[*i].exp(),
            Sd::Fixed(v) => *v,
        }
    }

    /// The scale of each parameter: u from θ.
    pub fn unconstrain(&self, th: &[f64]) -> Option<Vec<f64>> {
        let mut u = vec![0.0; th.len()];
        for (k, kind) in self.kinds.iter().enumerate() {
            u[k] = match kind {
                Kind::Normal(_) => th[k],
                Kind::Var(_) if th[k] > 0.0 => 0.5 * th[k].ln(),
                Kind::Var(_) => return None,
                Kind::Cov(..) => 0.0,
            };
        }
        for (k, kind) in self.kinds.iter().enumerate() {
            if let Kind::Cov(a, b) = kind {
                let r = th[k] / (self.sd(a, &u) * self.sd(b, &u));
                if r.abs() >= 1.0 {
                    return None;
                }
                u[k] = r.atanh();
            }
        }
        Some(u)
    }

    /// The log posterior (up to a constant) and its gradient on the sampling scale.
    pub fn logp(&self, u: &[f64], grad: bool) -> Option<(f64, Vec<f64>)> {
        let th = self.theta(u);
        // Covariance matrices must be positive definite.
        for g in 0..self.model.groups {
            let (_, s, _) = self.model.matrices(g, &th);
            let used: Vec<usize> = (0..s.len()).filter(|&i| s[i][i] > 0.0).collect();
            let sub: Mat = used.iter().map(|&i| used.iter().map(|&j| s[i][j]).collect()).collect();
            cholesky(&sub)?;
        }
        let f = estimate::objective(self.model, self.blocks, &th)?;
        let mut lp = -self.n / 2.0 * f;
        for (k, kind) in self.kinds.iter().enumerate() {
            lp += match kind {
                Kind::Normal(sd) => -u[k] * u[k] / (2.0 * sd * sd),
                Kind::Var(rate) => -rate * u[k].exp() + u[k],
                Kind::Cov(..) => (1.0 - u[k].tanh().powi(2)).max(1e-300).ln(),
            };
        }
        if !grad {
            return Some((lp, Vec::new()));
        }
        let gf = estimate::gradient(self.model, self.blocks, &th)?;
        let gth: Vec<f64> = gf.iter().map(|g| -self.n / 2.0 * g).collect();
        let mut gu = vec![0.0; u.len()];
        for (k, kind) in self.kinds.iter().enumerate() {
            match kind {
                Kind::Normal(sd) => gu[k] += gth[k] - u[k] / (sd * sd),
                Kind::Var(rate) => gu[k] += gth[k] * 2.0 * th[k] - rate * u[k].exp() + 1.0,
                Kind::Cov(a, b) => {
                    let r = u[k].tanh();
                    let (sa, sb) = (self.sd(a, u), self.sd(b, u));
                    gu[k] += gth[k] * (1.0 - r * r) * sa * sb - 2.0 * r;
                    // A covariance also moves with its variables' standard deviations.
                    for s in [a, b] {
                        if let Sd::Free(i) = s {
                            gu[*i] += gth[k] * th[k];
                        }
                    }
                }
            }
        }
        Some((lp, gu))
    }
}

pub struct Rng(SplitMix64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(SplitMix64::new(seed))
    }
    pub fn uniform(&mut self) -> f64 {
        ((self.0.next_u64() >> 11) as f64 + 0.5) / (1u64 << 53) as f64
    }
    pub fn normal(&mut self) -> f64 {
        let (a, b) = (self.uniform(), self.uniform());
        (-2.0 * a.ln()).sqrt() * (std::f64::consts::TAU * b).cos()
    }
}

struct State {
    u: Vec<f64>,
    r: Vec<f64>,
    g: Vec<f64>,
    lp: f64,
}

fn kinetic(r: &[f64], minv: &[f64]) -> f64 {
    0.5 * r.iter().zip(minv).map(|(x, m)| x * x * m).sum::<f64>()
}

fn leapfrog(t: &Target, s: &State, eps: f64, minv: &[f64]) -> Option<State> {
    let mut r: Vec<f64> = s.r.iter().zip(&s.g).map(|(r, g)| r + 0.5 * eps * g).collect();
    let u: Vec<f64> = s.u.iter().zip(&r).zip(minv).map(|((u, r), m)| u + eps * m * r).collect();
    let (lp, g) = t.logp(&u, true)?;
    for (ri, gi) in r.iter_mut().zip(&g) {
        *ri += 0.5 * eps * gi;
    }
    Some(State { u, r, g, lp })
}

struct Tree {
    minus: State,
    plus: State,
    prop: State,
    n: f64,
    s: bool,
    alpha: f64,
    n_alpha: f64,
    divergent: bool,
}

fn no_uturn(minus: &State, plus: &State, minv: &[f64]) -> bool {
    let du: Vec<f64> = plus.u.iter().zip(&minus.u).map(|(a, b)| a - b).collect();
    let dot = |r: &[f64]| du.iter().zip(r).zip(minv).map(|((d, r), m)| d * r * m).sum::<f64>();
    dot(&minus.r) >= 0.0 && dot(&plus.r) >= 0.0
}

fn clone(s: &State) -> State {
    State { u: s.u.clone(), r: s.r.clone(), g: s.g.clone(), lp: s.lp }
}

#[allow(clippy::too_many_arguments)]
fn build(t: &Target, s: &State, logu: f64, v: f64, j: u32, eps: f64, h0: f64, minv: &[f64], rng: &mut Rng) -> Tree {
    if j == 0 {
        let next = leapfrog(t, s, v * eps, minv);
        let Some(next) = next else {
            return Tree { minus: clone(s), plus: clone(s), prop: clone(s), n: 0.0, s: false, alpha: 0.0, n_alpha: 1.0, divergent: true };
        };
        let h = next.lp - kinetic(&next.r, minv);
        let n = f64::from(u8::from(logu <= h));
        let ok = logu < h + 1000.0;
        let alpha = (h - h0).exp().min(1.0);
        return Tree { minus: clone(&next), plus: clone(&next), prop: next, n, s: ok, alpha: if alpha.is_finite() { alpha } else { 0.0 }, n_alpha: 1.0, divergent: !ok };
    }
    let mut tr = build(t, s, logu, v, j - 1, eps, h0, minv, rng);
    if tr.s {
        let edge = if v < 0.0 { clone(&tr.minus) } else { clone(&tr.plus) };
        let t2 = build(t, &edge, logu, v, j - 1, eps, h0, minv, rng);
        if v < 0.0 {
            tr.minus = t2.minus;
        } else {
            tr.plus = t2.plus;
        }
        if t2.n > 0.0 && rng.uniform() < t2.n / (tr.n + t2.n) {
            tr.prop = t2.prop;
        }
        tr.alpha += t2.alpha;
        tr.n_alpha += t2.n_alpha;
        tr.n += t2.n;
        tr.divergent |= t2.divergent;
        tr.s = t2.s && no_uturn(&tr.minus, &tr.plus, minv);
    }
    tr
}

/// One NUTS transition. Returns the new state, the mean acceptance statistic and whether a divergence happened.
fn transition(t: &Target, cur: &State, eps: f64, minv: &[f64], rng: &mut Rng) -> (State, f64, bool) {
    let r: Vec<f64> = minv.iter().map(|m| rng.normal() / m.sqrt()).collect();
    let start = State { u: cur.u.clone(), r, g: cur.g.clone(), lp: cur.lp };
    let h0 = start.lp - kinetic(&start.r, minv);
    let logu = h0 + rng.uniform().ln();
    let (mut minus, mut plus) = (clone(&start), clone(&start));
    let mut prop = clone(cur);
    let (mut n, mut s, mut j) = (1.0, true, 0);
    let (mut alpha, mut n_alpha, mut div) = (0.0, 0.0, false);
    while s && j < 10 {
        let v = if rng.uniform() < 0.5 { -1.0 } else { 1.0 };
        let edge = if v < 0.0 { clone(&minus) } else { clone(&plus) };
        let tr = build(t, &edge, logu, v, j, eps, h0, minv, rng);
        if v < 0.0 {
            minus = tr.minus;
        } else {
            plus = tr.plus;
        }
        alpha = tr.alpha;
        n_alpha = tr.n_alpha;
        div |= tr.divergent;
        if tr.s && rng.uniform() < (tr.n / n).min(1.0) {
            prop = tr.prop;
        }
        n += tr.n;
        s = tr.s && no_uturn(&minus, &plus, minv);
        j += 1;
    }
    let stat = if n_alpha > 0.0 { alpha / n_alpha } else { 0.0 };
    (State { r: Vec::new(), ..prop }, stat, div)
}

/// A chain's draws (on the θ scale), and its count of divergent transitions.
pub fn chain(t: &Target, start: &[f64], minv0: &[f64], warmup: usize, samples: usize, seed: u64) -> Option<(Vec<Vec<f64>>, usize)> {
    let mut rng = Rng::new(seed);
    let mut minv = minv0.to_vec();
    let q = start.len();
    // Jitter the start (on the sampling scale) by a tenth of a posterior SD.
    let mut cur = None;
    for _ in 0..50 {
        let u: Vec<f64> = start.iter().zip(&minv).map(|(s, m)| s + 0.1 * m.sqrt() * rng.normal()).collect();
        if let Some((lp, g)) = t.logp(&u, true) {
            cur = Some(State { u, r: Vec::new(), g, lp });
            break;
        }
    }
    let mut cur = cur?;
    // Dual averaging of the step size (Stan's constants).
    let find_eps = |cur: &State, minv: &[f64], rng: &mut Rng| -> f64 {
        let mut eps = 0.1;
        let r: Vec<f64> = minv.iter().map(|m| rng.normal() / m.sqrt()).collect();
        let s0 = State { u: cur.u.clone(), r, g: cur.g.clone(), lp: cur.lp };
        let h0 = s0.lp - kinetic(&s0.r, minv);
        let accept = |eps: f64| leapfrog(t, &s0, eps, minv).map_or(0.0, |n| (n.lp - kinetic(&n.r, minv) - h0).exp());
        let up = accept(eps) > 0.5;
        for _ in 0..50 {
            let a = accept(eps);
            if up && a <= 0.5 || !up && a > 0.5 {
                break;
            }
            eps = if up { eps * 2.0 } else { eps / 2.0 };
        }
        eps
    };
    let mut eps = find_eps(&cur, &minv, &mut rng);
    let (delta, gamma, t0, kappa) = (0.8, 0.05, 10.0, 0.75);
    let mut mu = (10.0 * eps).ln();
    let (mut hbar, mut log_eps_bar, mut m_count) = (0.0, 0.0, 0.0);
    let first = (warmup as f64 * 0.15) as usize;
    let last = (warmup as f64 * 0.75) as usize;
    let mut window: Vec<Vec<f64>> = Vec::new();
    let mut draws = Vec::with_capacity(samples);
    let mut divergent = 0;
    for it in 0..warmup + samples {
        if crate::job::step(it, warmup + samples) {
            return None;
        }
        let (next, stat, div) = transition(t, &cur, eps, &minv, &mut rng);
        cur = next;
        if it < warmup {
            m_count += 1.0;
            let w = 1.0 / (m_count + t0);
            hbar = (1.0 - w) * hbar + w * (delta - stat);
            let log_eps = mu - m_count.sqrt() / gamma * hbar;
            let wk = m_count.powf(-kappa);
            log_eps_bar = wk * log_eps + (1.0 - wk) * log_eps_bar;
            eps = log_eps.exp();
            if it >= first && it < last {
                window.push(cur.u.clone());
            }
            if it + 1 == last && window.len() > 10 {
                let n = window.len() as f64;
                for k in 0..q {
                    let m = window.iter().map(|w| w[k]).sum::<f64>() / n;
                    let var = window.iter().map(|w| (w[k] - m).powi(2)).sum::<f64>() / (n - 1.0);
                    minv[k] = (n / (n + 5.0)) * var + 1e-3 * 5.0 / (n + 5.0);
                }
                eps = find_eps(&cur, &minv, &mut rng);
                mu = (10.0 * eps).ln();
                hbar = 0.0;
                log_eps_bar = 0.0;
                m_count = 0.0;
            }
            if it + 1 == warmup {
                eps = log_eps_bar.exp();
            }
        } else {
            if div {
                divergent += 1;
            }
            draws.push(t.theta(&cur.u));
        }
    }
    Some((draws, divergent))
}

/// Split-R̂ (the potential scale reduction factor) of one quantity over chains.
pub fn split_rhat(chains: &[Vec<f64>]) -> f64 {
    let mut halves: Vec<&[f64]> = Vec::new();
    for c in chains {
        let h = c.len() / 2;
        halves.push(&c[..h]);
        halves.push(&c[h..2 * h]);
    }
    let m = halves.len() as f64;
    let n = halves[0].len() as f64;
    if n < 2.0 {
        return f64::NAN;
    }
    let means: Vec<f64> = halves.iter().map(|h| h.iter().sum::<f64>() / n).collect();
    let grand = means.iter().sum::<f64>() / m;
    let b = n / (m - 1.0) * means.iter().map(|x| (x - grand).powi(2)).sum::<f64>();
    let w = halves.iter().zip(&means).map(|(h, mn)| h.iter().map(|x| (x - mn).powi(2)).sum::<f64>() / (n - 1.0)).sum::<f64>() / m;
    if w <= 0.0 {
        return 1.0;
    }
    (((n - 1.0) / n * w + b / n) / w).sqrt()
}

/// The effective sample size of draws from several chains, as R's posterior (`ess_basic`, Stan's estimate): the chains
/// split in halves, m·n over the integrated autocorrelation time, the autocorrelations combined across chains and
/// summed in pairs while the pairs stay positive, made monotone (Geyer's initial monotone sequence).
pub fn ess(chains: &[Vec<f64>]) -> f64 {
    let mut halves: Vec<&[f64]> = Vec::new();
    for c in chains {
        let h = c.len() / 2;
        halves.push(&c[..h]);
        halves.push(&c[h..2 * h]);
    }
    let m = halves.len();
    let n = halves.first().map_or(0, |h| h.len());
    if m == 0 || n < 4 {
        return f64::NAN;
    }
    let nf = n as f64;
    let means: Vec<f64> = halves.iter().map(|c| c.iter().sum::<f64>() / nf).collect();
    // Autocovariances of each half (divided by n), as posterior's autocovariance.
    let acov: Vec<Vec<f64>> = halves
        .iter()
        .zip(&means)
        .map(|(c, mu)| (0..n).map(|t| (0..n - t).map(|i| (c[i] - mu) * (c[i + t] - mu)).sum::<f64>() / nf).collect())
        .collect();
    let mean_acov = |t: usize| acov.iter().map(|a| a[t]).sum::<f64>() / m as f64;
    let mean_var = mean_acov(0) * nf / (nf - 1.0);
    let grand = means.iter().sum::<f64>() / m as f64;
    let mut var_plus = mean_var * (nf - 1.0) / nf;
    if m > 1 {
        var_plus += means.iter().map(|x| (x - grand).powi(2)).sum::<f64>() / (m as f64 - 1.0);
    }
    if !(var_plus > 0.0) {
        return f64::NAN;
    }
    let rho_at = |t: usize| 1.0 - (mean_var - mean_acov(t)) / var_plus;
    let mut rho = vec![0.0; n];
    rho[0] = 1.0;
    let mut even = 1.0;
    let mut odd = rho_at(1);
    rho[1] = odd;
    let mut t = 0;
    while t + 5 < n && (even + odd) > 0.0 {
        t += 2;
        even = rho_at(t);
        odd = rho_at(t + 1);
        if even + odd >= 0.0 {
            rho[t] = even;
            rho[t + 1] = odd;
        }
    }
    let max_t = t;
    if even > 0.0 {
        rho[max_t] = even;
    }
    // Monotone: each pair at most the one before.
    let mut t = 0;
    while t + 4 <= max_t {
        t += 2;
        if rho[t] + rho[t + 1] > rho[t - 2] + rho[t - 1] {
            rho[t] = (rho[t - 2] + rho[t - 1]) / 2.0;
            rho[t + 1] = rho[t];
        }
    }
    let draws = m as f64 * nf;
    let tau = (-1.0 + 2.0 * rho[..max_t].iter().sum::<f64>() + rho[max_t]).max(1.0 / draws.log10());
    draws / tau
}

// ------------------------------------------------------------------------------------------------- the analysis

use super::{core, prepare, Estimator, Missing, Spec};
use crate::analysis::common::{self, *};
use crate::error::{Error, Result};
use crate::model::Dataset;
use crate::result::{Diagnostic, DiagnosticState, ResultBundle, Table};

fn quantile(sorted: &[f64], p: f64) -> f64 {
    let h = (sorted.len() - 1) as f64 * p;
    let lo = h.floor() as usize;
    let hi = (lo + 1).min(sorted.len() - 1);
    sorted[lo] + (h - lo as f64) * (sorted[hi] - sorted[lo])
}

/// The starting metric: the ML variances (`v`, the ML covariance of the estimates) carried to the sampling scale.
fn start_metric(kinds: &[Kind], th: &[f64], start: &[f64], v: &Mat) -> Vec<f64> {
    kinds
        .iter()
        .enumerate()
        .map(|(k, kind)| {
            let d = match kind {
                Kind::Normal(_) => 1.0,
                Kind::Var(_) => 2.0 * th[k],
                Kind::Cov(..) => {
                    let r = start[k].tanh();
                    (1.0 - r * r) * (th[k] / r.abs().max(1e-6)).abs().max(1e-6)
                }
            };
            (v[k][k] / (d * d)).clamp(1e-8, 100.0)
        })
        .collect()
}

/// Each case's log-likelihood at θ under the model-implied mean and covariance (multivariate normal), as blavaan's
/// casewise log-likelihoods for its WAIC and LOO: without a mean structure the means are the sample means, and with
/// fixed predictors the likelihood is conditional on them (their own marginal density, at the sample moments, is
/// taken out). None when the implied covariance is not positive definite.
pub fn casewise_loglik(model: &Model, block: &Block, t: &[f64]) -> Option<Vec<f64>> {
    let p = model.p();
    let ln2pi = std::f64::consts::TAU.ln();
    let xs = &model.xvars;
    let px = xs.len() as f64;
    let sub = |m: &Mat| -> Mat { xs.iter().map(|&i| xs.iter().map(|&j| m[i][j]).collect()).collect() };
    let im = model.implied_full(0, t)?;
    let sig: Mat = (0..p).map(|i| (0..p).map(|j| im.full[i][j]).collect()).collect();
    let l = cholesky(&sig)?;
    let w = crate::analysis::linalg::invert(&sig)?;
    let ld = 2.0 * l.iter().enumerate().map(|(i, r)| r[i].ln()).sum::<f64>();
    let llx: Option<(f64, Mat)> = if xs.is_empty() {
        None
    } else {
        let sx = sub(&sig);
        Some((super::log_det(&sx)?, crate::analysis::linalg::invert(&sx)?))
    };
    let mu: Vec<f64> = if model.meanstructure { im.mean[..p].to_vec() } else { block.mean.clone() };
    Some(
        block
            .rows
            .iter()
            .map(|row| {
                let d: Vec<f64> = row.iter().zip(&mu).map(|(x, m)| x - m).collect();
                let q: f64 = (0..p).map(|a| d[a] * (0..p).map(|c| w[a][c] * d[c]).sum::<f64>()).sum();
                let mut v = -0.5 * (p as f64 * ln2pi + ld + q);
                if let Some(lx) = llx.as_ref() {
                    let dx: Vec<f64> = xs.iter().map(|&a| d[a]).collect();
                    let qx: f64 = (0..xs.len()).map(|a| dx[a] * (0..xs.len()).map(|c| lx.1[a][c] * dx[c]).sum::<f64>()).sum();
                    v += 0.5 * (px * ln2pi + lx.0 + qx);
                }
                v
            })
            .collect(),
    )
}

pub fn run(ds: &Dataset, spec: &Spec) -> Result<ResultBundle> {
    if spec.group.is_some() || spec.missing != Missing::Listwise || spec.cluster.is_some() {
        return Err(Error::Invalid("Bayesian SEM here fits one group to complete cases.".into()));
    }
    if !(1..=8).contains(&spec.chains) || spec.samples < 100 || spec.burnin < 100 {
        return Err(Error::Invalid("Use 1 to 8 chains with at least 100 warm-up and 100 sampled draws each.".into()));
    }
    // As blavaan: no mean structure unless intercepts are written; observed predictors' moments fixed at the sample
    // values (fixed.x), as in its bsem.
    let ml = Spec { estimator: Estimator::Ml, modindices: false, bootstrap: 0, reliability: false, ..spec.clone() };
    let pr = prepare(ds, &ml)?;
    let n = estimate::total_n(&pr.blocks);
    let lv = level_text(spec.level);
    let (pp, pi, pr_) = (spec.prior_paths.unwrap_or(10.0), spec.prior_intercepts.unwrap_or(32.0), spec.prior_sd_rate.unwrap_or(0.5));
    let custom = spec.prior_paths.is_some() || spec.prior_intercepts.is_some() || spec.prior_sd_rate.is_some();
    let prior_text = format!(
        "{} priors (normal(0, {}) on loadings and paths, normal(0, {}) on intercepts, gamma(1, {}) on standard deviations, uniform on correlations)",
        if custom { "these" } else { "blavaan's default" },
        crate::apa::num(pp, 3).trim_end_matches('0').trim_end_matches('.'),
        crate::apa::num(pi, 3).trim_end_matches('0').trim_end_matches('.'),
        crate::apa::num(pr_, 3).trim_end_matches('0').trim_end_matches('.'),
    );
    let note = format!(
        "Bayesian SEM with {prior_text}, sampled by the No-U-Turn sampler: {} chains of {} draws after {} of warm-up (seed {}), started near the ML estimates. Posterior means, standard deviations and {lv} equal-tail intervals; PSRF is the split R-hat and ESS the effective sample size (bulk, as Stan's basic estimate). PPP is the posterior predictive p of the χ² discrepancy; DIC, WAIC and LOOIC as blavaan (LOOIC by Pareto-smoothed importance sampling as R's loo, with relative efficiencies from the chains). Computed by PrismStatistics.",
        spec.chains, spec.samples, spec.burnin, spec.seed
    );
    let mut b = common::bundle(super::SEM, super::METHOD_VERSION, "Bayesian Structural Equation Model".into(), serde_json::to_value(spec).expect("a spec always serializes"), pr.tally.clone().accounting(pr.total, n as usize), note);
    set(&mut b, "n", n);
    set_text(&mut b, "estimator", "Bayes");
    let c = match core(&pr, &ml) {
        Ok(c) => c,
        Err(why) => {
            fail(&mut b, why);
            return Ok(b);
        }
    };
    let model = c.model;
    let priors = Priors { paths: spec.prior_paths.unwrap_or(10.0), intercepts: spec.prior_intercepts.unwrap_or(32.0), sd_rate: spec.prior_sd_rate.unwrap_or(0.5) };
    if [priors.paths, priors.intercepts, priors.sd_rate].iter().any(|v| !(v.is_finite() && *v > 0.0)) {
        return Err(Error::Invalid("Prior scales must be numbers above zero.".into()));
    }
    let Some(kinds) = kinds_with(&model, priors) else {
        fail(&mut b, "The model has a parameter the sampler can't place (such as a threshold).");
        return Ok(b);
    };
    let target = Target { model: &model, blocks: &pr.blocks, n, kinds };
    let Some(start) = target.unconstrain(&c.fit.theta) else {
        fail(&mut b, "The ML estimates have a negative variance (a Heywood case), so the sampler has no valid starting point.");
        return Ok(b);
    };
    let minv0 = start_metric(&target.kinds, &c.fit.theta, &start, &c.v);
    let mut chains: Vec<Vec<Vec<f64>>> = Vec::new();
    let mut divergent = 0;
    for ch in 0..spec.chains {
        if crate::job::cancelled() {
            break;
        }
        match chain(&target, &start, &minv0, spec.burnin, spec.samples, spec.seed.wrapping_add(ch as u64 * 7919)) {
            Some((d, dv)) => {
                chains.push(d);
                divergent += dv;
            }
            None => {
                fail(&mut b, "A chain could not start: no valid point was found near the ML estimates.");
                return Ok(b);
            }
        }
    }
    let draws: Vec<&Vec<f64>> = chains.iter().flatten().collect();
    let total_draws = draws.len();
    // Each parameter's value (and standardized value) in each draw.
    let est: Vec<Vec<f64>> = draws.iter().map(|t| super::unstandardized(&model, t)).collect();
    let std: Vec<Vec<f64>> = draws.iter().map(|t| super::standardized(&model, t)).collect();
    let names: Vec<String> = model.params.iter().map(|p| p.name()).chain(model.defined.iter().map(|(d, e)| format!("{d} := {}", super::show(e)))).collect();
    let free: Vec<bool> = model.params.iter().map(|p| p.free.is_some()).chain(model.defined.iter().map(|_| true)).collect();
    let mut rows = Vec::new();
    let mut max_rhat: f64 = 1.0;
    let mut min_ess = f64::INFINITY;
    for (k, name) in names.iter().enumerate() {
        let key = format!("par.{}", k + 1);
        set_text(&mut b, format!("{key}.label"), name.clone());
        let vals: Vec<f64> = est.iter().map(|e| e[k]).collect();
        let mean = vals.iter().sum::<f64>() / vals.len() as f64;
        let smean = std.iter().map(|e| e[k]).sum::<f64>() / std.len() as f64;
        set(&mut b, format!("{key}.mean"), mean);
        set(&mut b, format!("{key}.std"), smean);
        if !free[k] {
            rows.push(vec![text(name.clone()), num(mean, 3), text(""), text(""), text(""), text(""), text(""), num(smean, 3)]);
            continue;
        }
        let sd = (vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (vals.len() as f64 - 1.0)).sqrt();
        let mut sorted = vals.clone();
        sorted.sort_by(f64::total_cmp);
        let tail = (1.0 - spec.level) / 2.0;
        let (lo, hi) = (quantile(&sorted, tail), quantile(&sorted, 1.0 - tail));
        let per: Vec<Vec<f64>> = (0..chains.len()).map(|ci| est[ci * spec.samples..(ci + 1) * spec.samples].iter().map(|e| e[k]).collect()).collect();
        let rhat = split_rhat(&per);
        if rhat.is_finite() {
            max_rhat = max_rhat.max(rhat);
        }
        let n_eff = ess(&per);
        if n_eff.is_finite() {
            min_ess = min_ess.min(n_eff);
        }
        for (f, v) in [("sd", sd), ("lower", lo), ("upper", hi), ("rhat", rhat), ("ess", n_eff)] {
            set(&mut b, format!("{key}.{f}"), v);
        }
        rows.push(vec![text(name.clone()), num(mean, 3), num(sd, 3), num(lo, 3), num(hi, 3), num(rhat, 3), num(n_eff.round(), 0), num(smean, 3)]);
    }
    set(&mut b, "par.count", names.len() as f64);
    // Fit: DIC, WAIC and LOO (on about 4000 draws, thinned within each chain so that every chain keeps the same
    // number, as loo's relative efficiency needs) and the posterior predictive p.
    let thin = (total_draws / 4000).max(1);
    let used: Vec<&Vec<f64>> = chains.iter().flat_map(|c| c.iter().step_by(thin)).collect();
    let per_chain = spec.samples.div_ceil(thin);
    let dev = |t: &[f64]| estimate::objective(&model, &pr.blocks, t).map(|f| n * f);
    let mean_theta: Vec<f64> = (0..model.nfree).map(|k| draws.iter().map(|d| d[k]).sum::<f64>() / total_draws as f64).collect();
    let dbar = used.iter().filter_map(|t| dev(t)).sum::<f64>() / used.len() as f64;
    let dhat = dev(&mean_theta).unwrap_or(f64::NAN);
    let p_dic = dbar - dhat;
    let block = &pr.blocks[0];
    let p = model.p();
    let mut ll = vec![Vec::with_capacity(used.len()); block.rows.len()];
    let mut rng = Rng::new(spec.seed ^ 0xBA7E5);
    let (mut exceed, mut ppp_n) = (0.0f64, 0.0f64);
    let ln2pi = std::f64::consts::TAU.ln();
    // As blavaan with fixed predictors: likelihoods are conditional on them. Their moments are fixed at the sample
    // values, so their own log-likelihood is a constant taken out of DIC and WAIC, and the replicated χ² leaves out
    // the predictors' own (random) misfit.
    let xs = &model.xvars;
    let px = xs.len() as f64;
    let sub = |m: &Mat| -> Mat { xs.iter().map(|&i| xs.iter().map(|&j| m[i][j]).collect()).collect() };
    let logl_x = if xs.is_empty() { 0.0 } else { super::log_det(&sub(&block.cov)).map_or(f64::NAN, |ld| -n / 2.0 * (px * ln2pi + ld + px)) };
    for t in &used {
        let Some(li) = casewise_loglik(&model, block, t) else { continue };
        for (i, v) in li.into_iter().enumerate() {
            ll[i].push(v);
        }
        // The implied moments again, for the replicated data and the predictors' discrepancy (they exist, as the
        // casewise likelihood was computed from them).
        let Some(im) = model.implied_full(0, t) else { continue };
        let sig: Mat = (0..p).map(|i| (0..p).map(|j| im.full[i][j]).collect()).collect();
        let Some(l) = cholesky(&sig) else { continue };
        let llx: Option<(f64, Mat)> = if xs.is_empty() {
            None
        } else {
            let sx = sub(&sig);
            match (super::log_det(&sx), crate::analysis::linalg::invert(&sx)) {
                (Some(a), Some(b)) => Some((a, b)),
                _ => continue,
            }
        };
        let mu: Vec<f64> = if model.meanstructure { im.mean[..p].to_vec() } else { block.mean.clone() };
        // Replicated data from this draw.
        let nn = block.rows.len();
        let rep: Vec<Vec<f64>> = (0..nn)
            .map(|_| {
                let z: Vec<f64> = (0..p).map(|_| rng.normal()).collect();
                (0..p).map(|a| mu[a] + (0..=a).map(|c| l[a][c] * z[c]).sum::<f64>()).collect()
            })
            .collect();
        let rmean: Vec<f64> = (0..p).map(|j| rep.iter().map(|r| r[j]).sum::<f64>() / nn as f64).collect();
        let rcov: Mat = (0..p).map(|a| (0..p).map(|c| rep.iter().map(|r| (r[a] - rmean[a]) * (r[c] - rmean[c])).sum::<f64>() / nn as f64).collect()).collect();
        let sat = |s: &Mat| super::log_det(s).map(|ld| p as f64 * ln2pi + ld + p as f64);
        let rb = Block { group: 0, vars: (0..p).collect(), n: nn as f64, cov: rcov.clone(), mean: rmean, rows: Vec::new() };
        // The replicated predictors' own discrepancy (zero in the observed data, whose predictors fit exactly).
        let xmis = match llx.as_ref() {
            None => Some(0.0),
            Some((ldx, wx)) => {
                let sx = sub(&rcov);
                let tr: f64 = (0..xs.len()).map(|a| (0..xs.len()).map(|c| wx[a][c] * sx[c][a]).sum::<f64>()).sum();
                let mt: f64 = if model.meanstructure {
                    let dm: Vec<f64> = xs.iter().map(|&a| rb.mean[a] - mu[a]).collect();
                    (0..xs.len()).map(|a| dm[a] * (0..xs.len()).map(|c| wx[a][c] * dm[c]).sum::<f64>()).sum()
                } else {
                    0.0
                };
                super::log_det(&sx).map(|lds| ldx + tr + mt - lds - px)
            }
        };
        if let (Some(fo), Some(so), Some(fr), Some(sr), Some(xm)) = (estimate::objective(&model, &pr.blocks, t), sat(&block.cov), estimate::objective(&model, std::slice::from_ref(&rb), t), sat(&rcov), xmis) {
            ppp_n += 1.0;
            if fr - sr - xm >= fo - so {
                exceed += 1.0;
            }
        }
    }
    let (mut lppd, mut p_waic) = (0.0, 0.0);
    for li in &ll {
        let m = li.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let s = li.len() as f64;
        lppd += m + (li.iter().map(|x| (x - m).exp()).sum::<f64>() / s).ln();
        let mean = li.iter().sum::<f64>() / s;
        p_waic += li.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (s - 1.0);
    }
    let waic = -2.0 * (lppd - p_waic);
    // PSIS-LOO as blavaan (loo::loo on the casewise log-likelihoods, r_eff from the chains). Should a draw have been
    // skipped (an implied covariance that is not positive definite), the chains no longer line up and r_eff is 1,
    // loo's default.
    let whole = ll.iter().all(|li| li.len() == chains.len() * per_chain);
    let r_eff = if whole { super::loo::relative_eff(&ll, chains.len()) } else { vec![1.0; ll.len()] };
    let lo = super::loo::loo(&ll, &r_eff);
    let bad = lo.bad();
    let k_max = lo.pareto_k.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let dhat = dhat + 2.0 * logl_x;
    let ppp = exceed / ppp_n.max(1.0);
    for (k, v) in [
        ("fit.ppp", ppp),
        ("fit.dic", dhat + 2.0 * p_dic),
        ("fit.p_dic", p_dic),
        ("fit.waic", waic),
        ("fit.p_waic", p_waic),
        ("fit.looic", lo.looic),
        ("fit.se_loo", lo.se_looic),
        ("fit.p_loo", lo.p_loo),
        ("fit.se_p_loo", lo.se_p_loo),
        ("fit.elpd_loo", lo.elpd),
        ("fit.se_elpd_loo", lo.se_elpd),
        ("loo.k.max", k_max),
        ("loo.k.threshold", lo.k_threshold),
        ("loo.k.bad", bad as f64),
        ("loo.draws", used.len() as f64),
        ("npar", model.nfree as f64),
        ("divergent", divergent as f64),
        ("rhat.max", max_rhat),
        ("ess.min", min_ess),
        ("draws", total_draws as f64),
    ] {
        set(&mut b, k, v);
    }
    let small = |x: f64| crate::apa::no_leading_zero(x, 3);
    b.tables.push(Table {
        id: "fit".into(),
        title: "Model fit".into(),
        columns: vec!["Measure".into(), "Value".into()],
        rows: vec![
            vec![text("Posterior predictive p (PPP)"), text(small(ppp))],
            vec![text("DIC"), num(dhat + 2.0 * p_dic, 2)],
            vec![text("Effective parameters (DIC)"), num(p_dic, 2)],
            vec![text("WAIC"), num(waic, 2)],
            vec![text("Effective parameters (WAIC)"), num(p_waic, 2)],
            vec![text("LOOIC"), num(lo.looic, 2)],
            vec![text("SE of LOOIC"), num(lo.se_looic, 2)],
            vec![text("Effective parameters (LOO)"), num(lo.p_loo, 2)],
            vec![text("Largest Pareto k"), num(k_max, 2)],
            vec![text("Largest PSRF"), num(max_rhat, 3)],
            vec![text("Smallest ESS"), num(min_ess.round(), 0)],
            vec![text("Draws"), text(format!("{} chains × {}", spec.chains, spec.samples))],
            vec![text("Cases"), count(n as usize)],
        ],
        footnotes: vec![
            "A PPP near .5 means the model reproduces the data's covariances about as well as data simulated from it; values near 0 point to misfit. PSRF (split R-hat) above 1.05 means the chains have not mixed; an effective sample size (ESS) below 100 per chain means too few independent draws for stable means and intervals.".into(),
            format!("LOOIC is leave-one-out cross-validation by Pareto-smoothed importance sampling (as R's loo), from {} draws; a case's Pareto k above {} means its leave-one-out estimate is unreliable. Lower DIC, WAIC and LOOIC mean better expected predictive fit.", used.len(), crate::apa::num(lo.k_threshold, 2)),
        ],
    });
    b.tables.push(Table {
        id: "posterior".into(),
        title: "Posterior summary".into(),
        columns: vec!["Parameter".into(), "Mean".into(), "SD".into(), format!("{lv} interval lower"), format!("{lv} interval upper"), "PSRF".into(), "ESS".into(), "Standardized".into()],
        rows,
        footnotes: vec!["Parameters without a standard deviation are fixed.".into()],
    });
    // R² of each endogenous variable, draw by draw: its posterior mean and interval (PS-173).
    let mut r2_rows = Vec::new();
    for i in 0..model.t() {
        if !model.params.iter().any(|p| p.group == 0 && p.mat == Matrix::A && p.i == i) {
            continue;
        }
        let mut v: Vec<f64> = draws.iter().filter_map(|t| model.implied_full(0, t).map(|im| 1.0 - im.s[i][i] / im.full[i][i])).filter(|x| x.is_finite()).collect();
        if v.len() < 2 {
            continue;
        }
        v.sort_by(f64::total_cmp);
        let mean = v.iter().sum::<f64>() / v.len() as f64;
        let (lo, hi) = (quantile(&v, (1.0 - spec.level) / 2.0), quantile(&v, (1.0 + spec.level) / 2.0));
        let name = model.name_of(i);
        for (f, x) in [("", mean), (".lower", lo), (".upper", hi)] {
            set(&mut b, format!("r2.{name}{f}"), x);
        }
        r2_rows.push(vec![text(name), num(mean, 3), num(lo, 3), num(hi, 3)]);
    }
    if !r2_rows.is_empty() {
        b.tables.push(Table { id: "r2".into(), title: "Variance explained (R²)".into(), columns: vec!["Variable".into(), "Posterior mean".into(), format!("{lv} interval lower"), format!("{lv} interval upper")], rows: r2_rows, footnotes: vec!["R² computed from the model-implied variances in each draw, so it has a posterior distribution like any parameter.".into()] });
    }
    // Trace plots of the first free parameters, a line per chain (PS-173): chains that wander apart, or drift, haven't
    // converged.
    let traced: Vec<usize> = model.params.iter().enumerate().filter(|(_, p)| p.free.is_some()).map(|(j, _)| j).take(6).collect();
    for &j in &traced {
        let step = (spec.samples / 250).max(1);
        let curves: Vec<(String, Vec<(f64, f64)>)> = chains
            .iter()
            .enumerate()
            .map(|(c, ch)| (format!("Chain {}", c + 1), ch.iter().enumerate().step_by(step).map(|(d, t)| ((d + 1) as f64, super::unstandardized(&model, t)[j])).collect()))
            .collect();
        let ys: Vec<f64> = curves.iter().flat_map(|(_, p)| p.iter().map(|q| q.1)).collect();
        let (ymin, ymax) = (ys.iter().copied().fold(f64::INFINITY, f64::min), ys.iter().copied().fold(f64::NEG_INFINITY, f64::max));
        if !(ymin.is_finite() && ymax > ymin) {
            continue;
        }
        let alt = format!("Trace plot of {} across the {} sampled draws of each of {} chains.", names[j], spec.samples, chains.len());
        b.charts.push(crate::chart::Chart { id: format!("trace.{}", j + 1), title: format!("Trace: {}", names[j]), alt: alt.clone(), svg: crate::chart::curves_in(&[(0.0, ymin), (spec.samples as f64, ymax)], &curves, "Draw", &names[j], &alt) });
    }
    // R̂ alone can look fine for short chains; the effective sample size says whether there are enough independent
    // draws (Vehtari et al., 2021: at least 100 per chain).
    let ess_ok = min_ess >= 100.0 * spec.chains as f64;
    b.diagnostics.push(if max_rhat <= 1.05 && divergent == 0 && ess_ok {
        Diagnostic { id: "convergence".into(), title: "Convergence".into(), state: DiagnosticState::NoConcernDetected, message: format!("Every PSRF is at most {}, no transition diverged, and the smallest effective sample size is {}.", crate::apa::num(max_rhat, 3), crate::apa::num(min_ess.round(), 0)) }
    } else {
        Diagnostic { id: "convergence".into(), title: "Convergence".into(), state: DiagnosticState::ReviewNeeded, message: format!("The largest PSRF is {}, {divergent} transition{} diverged, and the smallest effective sample size is {} ({} wanted: 100 per chain); run longer chains before relying on the results.", crate::apa::num(max_rhat, 3), if divergent == 1 { "" } else { "s" }, crate::apa::num(min_ess.round(), 0), 100 * spec.chains) }
    });
    let kt = crate::apa::num(lo.k_threshold, 2);
    b.diagnostics.push(if bad == 0 {
        Diagnostic { id: "pareto_k".into(), title: "Pareto k (LOO)".into(), state: DiagnosticState::NoConcernDetected, message: format!("Every case's Pareto k is at most {kt} (the largest is {}), so the leave-one-out estimates are reliable.", crate::apa::num(k_max, 2)) }
    } else {
        let cases = if bad == 1 { "1 case has".to_string() } else { format!("{bad} cases have") };
        Diagnostic { id: "pareto_k".into(), title: "Pareto k (LOO)".into(), state: DiagnosticState::ReviewNeeded, message: format!("{cases} a Pareto k above {kt} (the largest is {}), so LOOIC may be unreliable (and WAIC with it): those cases are highly influential or poorly fitted by the model. Look at them before comparing models by these criteria; more draws help only when k is just above the threshold.", crate::apa::num(k_max, 2)) }
    });
    b.diagnostics.push(common::size_diagnostic(n as usize, format!("{} complete cases", n as usize)));
    Ok(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Column, Dataset};

    /// The effective sample size and split R̂ of three fixed chains are R's posterior::ess_basic and rhat_basic.
    #[test]
    fn ess_and_rhat_match_posterior() {
        let chains: Vec<Vec<f64>> = (1..=3)
            .map(|c| {
                let c = f64::from(c);
                (1..=200).map(|t| {
                    let t = f64::from(t);
                    (0.05 * t + c).sin() + 0.5 * (1.7 * t * c).cos() + 0.3 * (0.9 * t * t / 7.0 + c).sin()
                }).collect()
            })
            .collect();
        assert!((ess(&chains) - 25.541_410_906_808_7).abs() < 1e-8, "{}", ess(&chains));
        assert!((split_rhat(&chains) - 1.013_901_082_240_79).abs() < 1e-10, "{}", split_rhat(&chains));
    }

    /// The log posterior's gradient (likelihood, priors and Jacobians) agrees with central differences.
    #[test]
    fn gradient_matches_finite_differences() {
        let mut ds = Dataset::new("t");
        let mut rng = Rng::new(3);
        let f: Vec<f64> = (0..60).map(|_| rng.normal()).collect();
        let g: Vec<f64> = (0..60).map(|_| rng.normal()).collect();
        for (k, name) in ["a", "b", "c", "d", "e", "h"].iter().enumerate() {
            let col: Vec<Option<f64>> = (0..60).map(|i| Some(if k < 3 { f[i] } else { 0.5 * f[i] + g[i] } * (1.0 + 0.2 * k as f64) + rng.normal())).collect();
            ds.add_variable(name, Column::Numeric(col)).unwrap();
        }
        let spec = Spec { model: "f =~ a + b + c\ng =~ d + e + h".into(), fixed_x: false, modindices: false, reliability: false, ..Spec::default() };
        let pr = prepare(&ds, &spec).unwrap();
        let c = core(&pr, &spec).ok().unwrap();
        let t = Target { model: &c.model, blocks: &pr.blocks, n: 60.0, kinds: kinds(&c.model).unwrap() };
        let mut u = t.unconstrain(&c.fit.theta).unwrap();
        for (k, x) in u.iter_mut().enumerate() {
            *x += 0.05 * ((k % 3) as f64 - 1.0);
        }
        let (_, gr) = t.logp(&u, true).unwrap();
        for k in 0..u.len() {
            let h = 1e-6;
            let (mut up, mut dn) = (u.clone(), u.clone());
            up[k] += h;
            dn[k] -= h;
            let num = (t.logp(&up, false).unwrap().0 - t.logp(&dn, false).unwrap().0) / (2.0 * h);
            assert!((num - gr[k]).abs() < 1e-5 * num.abs().max(1.0), "parameter {k}: {num} vs {}", gr[k]);
        }
    }

    fn reference(file: &str) -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("reference").join(file)
    }

    fn loo_reference() -> serde_json::Map<String, serde_json::Value> {
        serde_json::from_str(&std::fs::read_to_string(reference("loo_reference.json")).unwrap()).unwrap()
    }

    fn ml_spec(model: &str) -> Spec {
        Spec { model: model.into(), modindices: false, reliability: false, ..Spec::default() }
    }

    /// The casewise log-likelihood matrix (cases × draws, chain by chain) of the path model on the first 40 cases
    /// of holzinger.csv, the last of them made an outlier on x4, from 3 chains of 101 draws: a small posterior, so that
    /// some Pareto k are large, and an odd chain length, so that the split chains drop their middle draws.
    fn fixture_draws() -> (Vec<Vec<f64>>, usize) {
        let hs = crate::import::read_file(&reference("holzinger.csv")).unwrap().0;
        let mut ds = Dataset::new("loo");
        for name in ["x1", "x2", "x4", "x9"] {
            let mut col: Vec<Option<f64>> = hs.numeric_cells(name).unwrap()[..40].iter().map(|c| if let crate::model::NumericCell::Value(v) = c { Some(*v) } else { None }).collect();
            if name == "x4" {
                col[39] = Some(9.0);
            }
            ds.add_variable(name, Column::Numeric(col)).unwrap();
        }
        let spec = ml_spec("x4 ~ x1 + x2\nx9 ~ x4 + x1");
        let pr = prepare(&ds, &spec).unwrap();
        let c = core(&pr, &spec).ok().unwrap();
        let t = Target { model: &c.model, blocks: &pr.blocks, n: estimate::total_n(&pr.blocks), kinds: kinds(&c.model).unwrap() };
        let start = t.unconstrain(&c.fit.theta).unwrap();
        let minv0 = start_metric(&t.kinds, &c.fit.theta, &start, &c.v);
        let mut ll = vec![Vec::new(); pr.blocks[0].rows.len()];
        for ch in 0..3u64 {
            let (draws, _) = chain(&t, &start, &minv0, 200, 101, 5 + ch * 7919).unwrap();
            for d in &draws {
                for (i, v) in casewise_loglik(&c.model, &pr.blocks[0], d).unwrap().into_iter().enumerate() {
                    ll[i].push(v);
                }
            }
        }
        (ll, 3)
    }

    /// Writes loo_fixture.csv for make_loo_reference.R (run with --ignored, then the R script).
    #[test]
    #[ignore = "writes the reference fixture"]
    fn write_loo_fixture() {
        let (ll, chains) = fixture_draws();
        let s = ll[0].len();
        let mut out = String::from("chain");
        for i in 0..ll.len() {
            out += &format!(",c{}", i + 1);
        }
        out.push('\n');
        for d in 0..s {
            out += &format!("{}", d / (s / chains) + 1);
            for li in &ll {
                out += &format!(",{:?}", li[d]);
            }
            out.push('\n');
        }
        std::fs::write(reference("loo_fixture.csv"), out).unwrap();
    }

    fn close(got: f64, want: f64, tol: f64) -> bool {
        (got - want).abs() <= tol * want.abs().max(1.0) || got == want
    }

    /// PSIS-LOO on the fixture's log-likelihoods against loo::loo(ll, r_eff = loo::relative_eff(exp(ll), chain_id)) on
    /// exactly that matrix (make_loo_reference.R).
    #[test]
    fn psis_loo_matches_r_loo() {
        let r = loo_reference();
        let text = std::fs::read_to_string(reference("loo_fixture.csv")).unwrap();
        let mut lines = text.lines();
        let n = lines.next().unwrap().split(',').count() - 1;
        let mut ll = vec![Vec::new(); n];
        let mut chain_ids = Vec::new();
        for line in lines {
            let mut f = line.split(',');
            chain_ids.push(f.next().unwrap().parse::<usize>().unwrap());
            for (i, v) in f.enumerate() {
                ll[i].push(v.parse::<f64>().unwrap());
            }
        }
        let chains = *chain_ids.iter().max().unwrap();
        let want = |k: &str| r[k].as_f64().unwrap_or_else(|| panic!("{k}"));
        let mut failures = Vec::new();
        let r_eff = super::super::loo::relative_eff(&ll, chains);
        for (i, v) in r_eff.iter().enumerate() {
            let w = want(&format!("r_eff.{}", i + 1));
            if !close(*v, w, 1e-8) {
                failures.push(format!("r_eff {}: {v} vs R {w}", i + 1));
            }
        }
        // Once with this r_eff, once with R's (the smoothing alone).
        let r_r_eff: Vec<f64> = (1..=n).map(|i| want(&format!("r_eff.{i}"))).collect();
        for (label, re) in [("own r_eff", &r_eff), ("R's r_eff", &r_r_eff)] {
            let lo = super::super::loo::loo(&ll, re);
            for (name, got) in [("elpd_loo", lo.elpd), ("se_elpd_loo", lo.se_elpd), ("p_loo", lo.p_loo), ("se_p_loo", lo.se_p_loo), ("looic", lo.looic), ("se_looic", lo.se_looic), ("k_threshold", lo.k_threshold), ("k_bad", lo.bad() as f64)] {
                if !close(got, want(name), 1e-8) {
                    failures.push(format!("{label} {name}: {got} vs R {}", want(name)));
                }
            }
            for (i, k) in lo.pareto_k.iter().enumerate() {
                let w = want(&format!("k.{}", i + 1));
                if !close(*k, w, 1e-8) {
                    failures.push(format!("{label} k {}: {k} vs R {w}", i + 1));
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
        // The fixture is meant to exercise the diagnostics: some k above loo's threshold for 303 draws (below 0.7).
        assert!(want("k_bad") >= 1.0 && want("k_threshold") < 0.7);
    }

    /// The fixture is reproducible from the seeded sampler (so it is PrismStatistics' own draws).
    #[test]
    fn loo_fixture_is_reproducible() {
        let (ll, _) = fixture_draws();
        let text = std::fs::read_to_string(reference("loo_fixture.csv")).unwrap();
        let second = text.lines().nth(1).unwrap();
        let got: Vec<f64> = second.split(',').skip(1).map(|v| v.parse().unwrap()).collect();
        // The same to 1e-9 relative: exp and ln may differ in the last bits on another platform's maths library (the
        // fixture was written on Windows; an Apple silicon Mac differs near the 11th digit).
        for (i, li) in ll.iter().enumerate() {
            assert!((li[0] - got[i]).abs() <= 1e-9 * got[i].abs().max(1.0), "case {}: {} against {}", i + 1, li[0], got[i]);
        }
    }

    /// Each case's log-likelihood at a fixed parameter vector (blavaan's posterior means) against mvtnorm::dmvnorm
    /// with lavaan's implied covariance (conditional on the fixed predictors in the path model).
    #[test]
    fn casewise_loglik_matches_r() {
        let r = loo_reference();
        let bayes: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(reference("bayes_sem_reference.json")).unwrap()).unwrap();
        let hs = crate::import::read_file(&reference("holzinger.csv")).unwrap().0;
        for (prefix, model) in [("bcfa", "visual =~ x1 + x2 + x3\ntextual =~ x4 + x5 + x6\nspeed =~ x7 + x8 + x9"), ("bpath", "x4 ~ x1 + x2\nx9 ~ x4 + x1")] {
            let spec = ml_spec(model);
            let pr = prepare(&hs, &spec).unwrap();
            let c = core(&pr, &spec).ok().unwrap();
            let theta: Vec<f64> = (0..c.model.nfree)
                .map(|k| {
                    let p = c.model.params.iter().find(|p| p.free == Some(k)).unwrap();
                    bayes[&format!("{prefix}.{}.mean", p.name().replace(' ', ""))].as_f64().unwrap()
                })
                .collect();
            let got = casewise_loglik(&c.model, &pr.blocks[0], &theta).unwrap();
            assert_eq!(got.len(), 301);
            for (i, g) in got.iter().enumerate() {
                let w = r[&format!("{prefix}.ll.{}", i + 1)].as_f64().unwrap();
                assert!(close(*g, w, 1e-10), "{prefix} case {}: {g} vs R {w}", i + 1);
            }
        }
    }
}
