//! Leave-one-out cross-validation by Pareto-smoothed importance sampling (PSIS-LOO), as R's loo package computes it
//! (`loo::loo` on a matrix of casewise log-likelihoods, with `r_eff` from `loo::relative_eff`; Vehtari, Gelman & Gabry,
//! 2017; Vehtari et al., 2024).
//!
//! Followed exactly, including the details that change the numbers:
//! - Relative efficiency: `posterior::ess_mean` of each case's likelihood over split chains (Geyer's initial monotone
//!   sequence, the autocorrelations from the mean autocovariance across chains), divided by the number of draws. A
//!   case whose likelihoods are all within machine epsilon of each other has no ESS (NA), and loo then uses 1.
//! - Tail length: ceiling(min(0.2 S, 3 √(S / r_eff))); no smoothing (k = ∞) when it is under 5.
//! - The generalized Pareto fit of the tail (Zhang & Stephens, 2009) with loo's weakly informative prior on k
//!   (k ← (n k + 5) / (n + 10)), 30 + ⌊√n⌋ grid points and prior 3; the tail replaced by the fitted quantiles at
//!   (i − ½)/n; the log weights then truncated at the largest raw log ratio.
//! - The Pareto k threshold min(1 − 1/log₁₀ S, 0.7).

/// PSIS-LOO estimates (sums over cases, with loo's standard errors √(N · var)) and each case's Pareto k.
#[derive(Debug, Clone)]
pub struct Loo {
    pub elpd: f64,
    pub se_elpd: f64,
    pub p_loo: f64,
    pub se_p_loo: f64,
    pub looic: f64,
    pub se_looic: f64,
    pub pareto_k: Vec<f64>,
    /// loo's threshold for a reliable k given the number of draws.
    pub k_threshold: f64,
}

impl Loo {
    /// Cases whose Pareto k is above the threshold.
    pub fn bad(&self) -> usize {
        self.pareto_k.iter().filter(|k| **k > self.k_threshold).count()
    }
}

/// loo's `ps_khat_threshold`.
pub fn k_threshold(s: usize) -> f64 {
    (1.0 - 1.0 / (s as f64).log10()).min(0.7)
}

fn var(x: &[f64]) -> f64 {
    let n = x.len() as f64;
    let m = x.iter().sum::<f64>() / n;
    x.iter().map(|v| (v - m).powi(2)).sum::<f64>() / (n - 1.0)
}

fn log_sum_exp(x: impl Iterator<Item = f64> + Clone) -> f64 {
    let m = x.clone().fold(f64::NEG_INFINITY, f64::max);
    if m == f64::NEG_INFINITY {
        return m;
    }
    m + x.map(|v| (v - m).exp()).sum::<f64>().ln()
}

/// `posterior::ess_mean` of draws given chain by chain (equal lengths), or None where it gives NA.
pub fn ess_mean(chains: &[&[f64]]) -> Option<f64> {
    // Split each chain in half (an odd chain loses its middle draw).
    let niter = chains.first()?.len();
    let mut cols: Vec<&[f64]> = Vec::new();
    if niter == 1 {
        cols = chains.to_vec();
    } else {
        let h = niter / 2;
        let second = niter.div_ceil(2);
        for c in chains {
            cols.push(&c[..h]);
            cols.push(&c[second..]);
        }
    }
    let n = cols[0].len();
    if n < 3 {
        return None;
    }
    let all = cols.iter().flat_map(|c| c.iter());
    if all.clone().any(|v| !v.is_finite()) {
        return None;
    }
    let (lo, hi) = all.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(*v), b.max(*v)));
    if (hi - lo).abs() < f64::EPSILON {
        return None;
    }
    let m = cols.len();
    let nf = n as f64;
    // Each column's centred values (columns with no variance have zero autocovariance, as in posterior).
    let centred: Vec<Option<Vec<f64>>> = cols
        .iter()
        .map(|c| {
            if var(c) == 0.0 {
                return None;
            }
            let mean = c.iter().sum::<f64>() / nf;
            Some(c.iter().map(|v| v - mean).collect())
        })
        .collect();
    // The mean autocovariance at lag t (biased, divided by n), computed as needed.
    let acov = |t: usize| -> f64 { centred.iter().map(|c| c.as_ref().map_or(0.0, |y| (0..n - t).map(|i| y[i] * y[i + t]).sum::<f64>() / nf)).sum::<f64>() / m as f64 };
    let a0 = acov(0);
    let mean_var = a0 * nf / (nf - 1.0);
    let mut var_plus = mean_var * (nf - 1.0) / nf;
    if m > 1 {
        let means: Vec<f64> = cols.iter().map(|c| c.iter().sum::<f64>() / nf).collect();
        var_plus += var(&means);
    }
    let rho_at = |t: usize| 1.0 - (mean_var - if t == 0 { a0 } else { acov(t) }) / var_plus;
    let mut rho = vec![0.0; n];
    let mut t = 0usize;
    let mut even = 1.0;
    rho[0] = even;
    let mut odd = rho_at(1);
    rho[1] = odd;
    while t + 5 < n && !(even + odd).is_nan() && even + odd > 0.0 {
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
    // Geyer's initial monotone sequence.
    let mut t = 0usize;
    while t + 4 <= max_t {
        t += 2;
        if rho[t] + rho[t + 1] > rho[t - 2] + rho[t - 1] {
            rho[t] = (rho[t - 2] + rho[t - 1]) / 2.0;
            rho[t + 1] = rho[t];
        }
    }
    let ess = (m * n) as f64;
    // R's rho_hat_t[1:max_t] is rho[0] alone when max_t is 0.
    let head = if max_t == 0 { rho[0] } else { rho[..max_t].iter().sum::<f64>() };
    let mut tau = -1.0 + 2.0 * head + rho[max_t];
    let bound = 1.0 / ess.log10();
    if tau < bound {
        tau = bound;
    }
    Some(ess / tau)
}

/// `loo::relative_eff(exp(ll), chain_id)`: each case's ESS of its likelihood over the number of draws, with loo's
/// replacement of NA by 1. `ll[i]` holds case i's log-likelihoods, chain by chain, `chains` chains of equal length.
pub fn relative_eff(ll: &[Vec<f64>], chains: usize) -> Vec<f64> {
    ll.iter()
        .map(|li| {
            let s = li.len();
            let lik: Vec<f64> = li.iter().map(|v| v.exp()).collect();
            let per = s / chains;
            let parts: Vec<&[f64]> = (0..chains).map(|c| &lik[c * per..(c + 1) * per]).collect();
            ess_mean(&parts).map_or(1.0, |e| e / s as f64)
        })
        .collect()
}

/// `posterior::gpdfit(x, sort_x = FALSE)` on sorted x: (k, σ), with k = NaN where it gives NA.
pub fn gpdfit(x: &[f64]) -> (f64, f64) {
    let n = x.len();
    let nf = n as f64;
    let prior = 3.0;
    let m = 30 + (nf.sqrt().floor() as usize);
    let xstar = x[((nf / 4.0 + 0.5).floor() as usize).max(1) - 1];
    if !(xstar > x[0]) {
        return (f64::NAN, f64::NAN);
    }
    let theta: Vec<f64> = (1..=m).map(|j| 1.0 / x[n - 1] + (1.0 - (m as f64 / (j as f64 - 0.5)).sqrt()) / prior / xstar).collect();
    let l: Vec<f64> = theta
        .iter()
        .map(|&th| {
            let k = x.iter().map(|v| (-th * v).ln_1p()).sum::<f64>() / nf;
            nf * ((-th / k).ln() - k - 1.0)
        })
        .collect();
    let lse = log_sum_exp(l.iter().copied());
    let theta_hat: f64 = theta.iter().zip(&l).map(|(th, lv)| th * (lv - lse).exp()).sum();
    let mut k = x.iter().map(|v| (-theta_hat * v).ln_1p()).sum::<f64>() / nf;
    let sigma = -k / theta_hat;
    k = (k * nf + 0.5 * 10.0) / (nf + 10.0);
    if k.is_nan() {
        return (f64::INFINITY, f64::NAN);
    }
    (k, sigma)
}

/// `posterior::qgeneralized_pareto(p, 0, σ, k)`.
fn qgpd(p: f64, sigma: f64, k: f64) -> f64 {
    if sigma.is_nan() || sigma <= 0.0 {
        return f64::NAN;
    }
    if k == 0.0 {
        -sigma * (-p).ln_1p()
    } else {
        sigma * (-k * (-p).ln_1p()).exp_m1() / k
    }
}

/// loo's `do_psis_i`: the smoothed, truncated (unnormalized) log weights of one case and its Pareto k.
pub fn psis_one(log_ratios: &[f64], tail_len: usize) -> (Vec<f64>, f64) {
    let s = log_ratios.len();
    let mx = log_ratios.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let mut lw: Vec<f64> = log_ratios.iter().map(|v| v - mx).collect();
    let mut khat = f64::INFINITY;
    if tail_len >= 5 {
        // A stable ascending sort, as R's sort.int(index.return = TRUE).
        let mut ord: Vec<usize> = (0..s).collect();
        ord.sort_by(|&a, &b| lw[a].total_cmp(&lw[b]));
        let tail: Vec<f64> = ord[s - tail_len..].iter().map(|&i| lw[i]).collect();
        let (lo, hi) = (tail[0], tail[tail_len - 1]);
        if (hi - lo).abs() >= f64::EPSILON / 100.0 {
            let cutoff = lw[ord[s - tail_len - 1]];
            let ec = cutoff.exp();
            let x: Vec<f64> = tail.iter().map(|v| v.exp() - ec).collect();
            let (k, sigma) = gpdfit(&x);
            let k = if k.is_nan() { f64::INFINITY } else { k };
            if k.is_finite() {
                for (j, &i) in ord[s - tail_len..].iter().enumerate() {
                    let p = (j as f64 + 0.5) / tail_len as f64;
                    lw[i] = (qgpd(p, sigma, k) + ec).ln();
                }
            }
            khat = k;
        }
    }
    for v in &mut lw {
        if *v > 0.0 {
            *v = 0.0;
        }
        *v += mx;
    }
    (lw, khat)
}

/// `loo::loo(ll, r_eff = r_eff)` with `ll[i]` case i's log-likelihoods over the S draws.
pub fn loo(ll: &[Vec<f64>], r_eff: &[f64]) -> Loo {
    let n = ll.len();
    let s = ll[0].len();
    let sf = s as f64;
    let (mut elpd, mut p, mut ic) = (Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n));
    let mut ks = Vec::with_capacity(n);
    for (li, &r) in ll.iter().zip(r_eff) {
        let tail = (0.2 * sf).min(3.0 * (sf / r).sqrt()).ceil() as usize;
        let lr: Vec<f64> = li.iter().map(|v| -v).collect();
        let (lw, k) = psis_one(&lr, tail);
        let norm = log_sum_exp(lw.iter().copied());
        let e = log_sum_exp(li.iter().zip(&lw).map(|(l, w)| l + w - norm));
        let lpd = log_sum_exp(li.iter().copied()) - sf.ln();
        elpd.push(e);
        p.push(lpd - e);
        ic.push(-2.0 * e);
        ks.push(k);
    }
    let est = |x: &[f64]| (x.iter().sum::<f64>(), (n as f64 * var(x)).sqrt());
    let (e, se_e) = est(&elpd);
    let (pl, se_p) = est(&p);
    let (l, se_l) = est(&ic);
    Loo { elpd: e, se_elpd: se_e, p_loo: pl, se_p_loo: se_p, looic: l, se_looic: se_l, pareto_k: ks, k_threshold: k_threshold(s) }
}
