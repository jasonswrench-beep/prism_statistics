//! One-sided tests (checklist A10). `prismqda_stats` gives two-sided p values; this module gives the one-sided ones the
//! way R's `t.test`, `cor.test` and `wilcox.test` compute them, including the exact distributions of the rank tests.

use prismqda_stats::dist::{norm_cdf, norm_quantile, norm_sf, t_cdf, t_quantile, t_sf};
use prismqda_stats::rank::{rank_average, tie_sizes};
use serde::{Deserialize, Serialize};

/// The alternative hypothesis. `Greater` means the estimate (the first group or measure minus the second, or the
/// correlation) is above its null value; `Less` that it is below.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Alternative {
    #[default]
    TwoSided,
    Greater,
    Less,
}

impl Alternative {
    pub fn is_two_sided(self) -> bool {
        self == Alternative::TwoSided
    }

    /// "two-sided", "one-sided, greater" or "one-sided, less".
    pub fn words(self) -> &'static str {
        match self {
            Alternative::TwoSided => "two-sided",
            Alternative::Greater => "one-sided (greater)",
            Alternative::Less => "one-sided (less)",
        }
    }

    /// The words for a column heading that is already in parentheses: "p (one-sided, greater)", not "p (one-sided (greater))".
    pub fn header(self) -> &'static str {
        match self {
            Alternative::TwoSided => "two-sided",
            Alternative::Greater => "one-sided, greater",
            Alternative::Less => "one-sided, less",
        }
    }

    /// The key written to results: "two_sided", "greater" or "less".
    pub fn key(self) -> &'static str {
        match self {
            Alternative::TwoSided => "two_sided",
            Alternative::Greater => "greater",
            Alternative::Less => "less",
        }
    }
}

/// The p value of a t statistic for `alt`.
pub fn t_p(t: f64, df: f64, two_sided: f64, alt: Alternative) -> f64 {
    match alt {
        Alternative::TwoSided => two_sided,
        Alternative::Greater => t_sf(t, df),
        Alternative::Less => t_cdf(t, df),
    }
}

/// The p value of a standard normal statistic for `alt`.
pub fn z_p(z: f64, two_sided: f64, alt: Alternative) -> f64 {
    match alt {
        Alternative::TwoSided => two_sided,
        Alternative::Greater => norm_sf(z),
        Alternative::Less => norm_cdf(z),
    }
}

/// The interval of an estimate with a t distribution: two-sided, or open on one side (R's `t.test`).
pub fn t_interval(estimate: f64, se: f64, df: f64, level: f64, alt: Alternative) -> (f64, f64) {
    match alt {
        Alternative::TwoSided => {
            let q = t_quantile(1.0 - (1.0 - level) / 2.0, df);
            (estimate - q * se, estimate + q * se)
        }
        Alternative::Greater => (estimate - t_quantile(level, df) * se, f64::INFINITY),
        Alternative::Less => (f64::NEG_INFINITY, estimate + t_quantile(level, df) * se),
    }
}

/// A t test made one-sided: its p value and the interval of its estimate (open on one side). The effect-size intervals
/// stay two-sided.
pub fn apply_t(t: &mut prismqda_stats::ttest::TTest, alt: Alternative, level: f64) {
    if alt.is_two_sided() {
        return;
    }
    t.p = t_p(t.t, t.df, t.p, alt);
    t.ci = t_interval(t.estimate, t.se, t.df, level, alt);
}

/// A table's footnotes with the hypothesis of a one-sided test spelled out: `greater` and `less` complete "The test
/// asks whether …".
pub fn footnotes(alt: Alternative, first: &str, greater: &str, less: &str) -> Vec<String> {
    let mut out = vec![first.to_string()];
    match alt {
        Alternative::TwoSided => {}
        Alternative::Greater => out.push(format!("One-sided test: it asks whether {greater}. The interval is one-sided; effect-size intervals stay two-sided.")),
        Alternative::Less => out.push(format!("One-sided test: it asks whether {less}. The interval is one-sided; effect-size intervals stay two-sided.")),
    }
    out
}

/// Pearson's r: the one-sided Fisher-z interval (R's `cor.test`).
pub fn pearson_interval(r: f64, n: usize, level: f64, alt: Alternative) -> Option<(f64, f64)> {
    if n <= 3 || r.abs() >= 1.0 {
        return None;
    }
    let z = r.atanh();
    let se = 1.0 / (n as f64 - 3.0).sqrt();
    Some(match alt {
        Alternative::TwoSided => {
            let h = norm_quantile(1.0 - (1.0 - level) / 2.0) * se;
            ((z - h).tanh(), (z + h).tanh())
        }
        Alternative::Greater => ((z - norm_quantile(level) * se).tanh(), 1.0),
        Alternative::Less => (-1.0, (z + norm_quantile(level) * se).tanh()),
    })
}

/// The Fisher-z interval of a rank correlation with Bonett and Wright's (2000) standard errors: √((1 + r²/2)/(n − 3))
/// for Spearman's ρ and √(0.437/(n − 4)) for Kendall's τ. None when n is too small or the correlation is ±1.
pub fn rank_interval(r: f64, n: usize, level: f64, alt: Alternative, kendall: bool) -> Option<(f64, f64)> {
    if n <= if kendall { 4 } else { 3 } || r.abs() >= 1.0 {
        return None;
    }
    let z = r.atanh();
    let se = if kendall { (0.437 / (n as f64 - 4.0)).sqrt() } else { ((1.0 + r * r / 2.0) / (n as f64 - 3.0)).sqrt() };
    Some(match alt {
        Alternative::TwoSided => {
            let h = norm_quantile(1.0 - (1.0 - level) / 2.0) * se;
            ((z - h).tanh(), (z + h).tanh())
        }
        Alternative::Greater => ((z - norm_quantile(level) * se).tanh(), 1.0),
        Alternative::Less => (-1.0, (z + norm_quantile(level) * se).tanh()),
    })
}

/// The tail of S, the sum of squared rank differences of n untied pairs (R's `prho`, AS 89): P(S < is) when
/// `lower_tail`, otherwise P(S >= is). Exact up to 9 pairs, the Edgeworth series above.
fn prho(n: usize, is: f64, lower_tail: bool) -> f64 {
    let nf = n as f64;
    let n3 = nf * (nf * nf - 1.0) / 3.0;
    if is <= 0.0 {
        return if lower_tail { 0.0 } else { 1.0 };
    }
    if is > n3 {
        return if lower_tail { 1.0 } else { 0.0 };
    }
    if n <= 9 {
        let mut perm: Vec<usize> = (1..=n).collect();
        let (mut total, mut at_least) = (0u64, 0u64);
        let mut count = |p: &[usize]| {
            total += 1;
            let ise: usize = p.iter().enumerate().map(|(i, &v)| (i + 1).abs_diff(v).pow(2)).sum();
            if is <= ise as f64 {
                at_least += 1;
            }
        };
        let mut c = vec![0usize; n];
        count(&perm);
        let mut i = 0;
        while i < n {
            if c[i] < i {
                if i % 2 == 0 {
                    perm.swap(0, i);
                } else {
                    perm.swap(c[i], i);
                }
                count(&perm);
                c[i] += 1;
                i = 0;
            } else {
                c[i] = 0;
                i += 1;
            }
        }
        let all = total as f64;
        return if lower_tail { (all - at_least as f64) / all } else { at_least as f64 / all };
    }
    const C: [f64; 12] = [0.2274, 0.2531, 0.1745, 0.0758, 0.1033, 0.3932, 0.0879, 0.0151, 0.0072, 0.0831, 0.0131, 4.6e-4];
    let b = 1.0 / nf;
    let x = (6.0 * (is - 1.0) * b / (nf * nf - 1.0) - 1.0) * (1.0 / b - 1.0).sqrt();
    let mut y = x * x;
    let u = x * b * (C[0] + b * (C[1] + C[2] * b) + y * (-C[3] + b * (C[4] + C[5] * b) - y * b * (C[6] + C[7] * b - y * (C[8] - C[9] * b + y * b * (C[10] - C[11] * y)))));
    y = u / (y / 2.0).exp();
    let tail = if lower_tail { norm_cdf(x) } else { norm_sf(x) };
    (if lower_tail { -y } else { y } + tail).clamp(0.0, 1.0)
}

/// Spearman's rho without ties (the exact or Edgeworth test): the one-sided p value, as R's `cor.test`.
pub fn spearman_exact_p(n: usize, rho: f64, alt: Alternative) -> f64 {
    let nf = n as f64;
    let q = ((nf * nf * nf - nf) * (1.0 - rho) / 6.0).round();
    match alt {
        // A positive correlation is a small S.
        Alternative::Greater => prho(n, q + 2.0, true),
        // R uses q here (and q - 1 in its two-sided upper tail).
        Alternative::Less => prho(n, q, false),
        Alternative::TwoSided => {
            let p = if q > (nf * nf * nf - nf) / 6.0 { prho(n, q - 1.0, false) } else { prho(n, q + 2.0, true) };
            (2.0 * p).min(1.0)
        }
    }
}

/// P(at most q inversions) in a random ordering of n (Kendall's exact null distribution).
fn kendall_cdf(q: i64, n: usize) -> f64 {
    if q < 0 {
        return 0.0;
    }
    let max = n * (n - 1) / 2;
    let mut prob = vec![0.0; max + 1];
    prob[0] = 1.0;
    for i in 2..=n {
        let mut next = vec![0.0; max + 1];
        let mut window = 0.0;
        for (k, slot) in next.iter_mut().enumerate().take(i * (i - 1) / 2 + 1) {
            window += prob[k];
            if k >= i {
                window -= prob[k - i];
            }
            *slot = window / i as f64;
        }
        prob = next;
    }
    prob.iter().take(q.min(max as i64) as usize + 1).sum::<f64>().min(1.0)
}

/// Kendall's tau without ties and under 50 pairs (the exact test): the one-sided p value, as R's `cor.test`.
pub fn kendall_exact_p(n: usize, tau: f64, alt: Alternative) -> f64 {
    let nf = n as f64;
    let q = ((tau + 1.0) * nf * (nf - 1.0) / 4.0).round() as i64;
    match alt {
        Alternative::Greater => 1.0 - kendall_cdf(q - 1, n),
        Alternative::Less => kendall_cdf(q, n),
        Alternative::TwoSided => {
            let p = if q as f64 > nf * (nf - 1.0) / 4.0 { 1.0 - kendall_cdf(q - 1, n) } else { kendall_cdf(q, n) };
            (2.0 * p).min(1.0)
        }
    }
}

/// The continuity correction R's `wilcox.test` applies for each alternative.
fn correction(centred: f64, alt: Alternative) -> f64 {
    match alt {
        Alternative::TwoSided => 0.5 * if centred == 0.0 { 0.0 } else { centred.signum() },
        Alternative::Greater => 0.5,
        Alternative::Less => -0.5,
    }
}

/// How a rank test finds its p value (PS-140): `Auto` is exact below 50 values per group (or pairs) when there are no
/// ties, as R did before 4.6; `Exact` is exact below 50 with ties included, from the permutation distribution of the
/// midranks, as R 4.6 does; `Normal` is the normal approximation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PMethod {
    #[default]
    Auto,
    Exact,
    Normal,
}

/// A rank test's settings beyond the alternative.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RankOptions {
    pub method: PMethod,
    /// The continuity correction of the normal approximation.
    pub continuity: bool,
    /// Pratt's treatment of zero differences: ranked with the others, then set aside.
    pub pratt: bool,
}

impl Default for RankOptions {
    fn default() -> Self {
        RankOptions { method: PMethod::Auto, continuity: true, pratt: false }
    }
}

impl RankOptions {
    pub fn is_default(&self) -> bool {
        *self == RankOptions::default()
    }

    /// The sentence on how the p value was found, for a method note.
    pub fn words(&self, below: &str) -> String {
        let normal = if self.continuity { "the normal approximation with continuity and tie corrections" } else { "the normal approximation with the tie correction and no continuity correction" };
        match self.method {
            PMethod::Auto => format!("The p value is exact when {below} and there are no ties; otherwise it uses {normal}."),
            PMethod::Exact => format!("The p value is exact when {below}, from the permutation distribution of the ranks with any ties kept; otherwise it uses {normal}."),
            PMethod::Normal => format!("The p value uses {normal}."),
        }
    }
}

/// Whole doubled ranks (midranks are whole or half), for counting sums exactly.
fn doubled(ranks: &[f64]) -> Vec<usize> {
    ranks.iter().map(|r| (2.0 * r).round() as usize).collect()
}

/// How many ways `k` of the doubled ranks sum to each total.
fn subset_sums(r2: &[usize], k: usize) -> Vec<f64> {
    let top: usize = r2.iter().sum();
    let mut dp = vec![vec![0.0f64; top + 1]; k + 1];
    dp[0][0] = 1.0;
    for (i, &r) in r2.iter().enumerate() {
        for j in (1..=k.min(i + 1)).rev() {
            let (lo, hi) = dp.split_at_mut(j);
            for s in (r..=top).rev() {
                hi[0][s] += lo[j - 1][s - r];
            }
        }
    }
    dp.swap_remove(k)
}

/// How many of the 2^n sign patterns give each total of the doubled ranks marked positive.
fn sign_sums(r2: &[usize]) -> Vec<f64> {
    let top: usize = r2.iter().sum();
    let mut dp = vec![0.0f64; top + 1];
    dp[0] = 1.0;
    for &r in r2 {
        for s in (r..=top).rev() {
            dp[s] += dp[s - r];
        }
    }
    dp
}

/// The exact p value from counts over doubled totals, at the doubled statistic `at`; `center` is the doubled mean.
fn tail_p(counts: &[f64], at: usize, center: f64, alt: Alternative, two_by_smaller: bool) -> f64 {
    let total: f64 = counts.iter().sum();
    let lower = counts[..=at.min(counts.len() - 1)].iter().sum::<f64>() / total;
    let upper = counts[at.min(counts.len())..].iter().sum::<f64>() / total;
    match alt {
        Alternative::Greater => upper,
        Alternative::Less => lower,
        // R: the Mann-Whitney doubles the smaller tail; the signed-rank test doubles the tail on the statistic's side.
        Alternative::TwoSided if two_by_smaller => (2.0 * lower.min(upper)).min(1.0),
        Alternative::TwoSided => (2.0 * if at as f64 > center { upper } else { lower }).min(1.0),
    }
}

/// The Mann-Whitney test with its settings (PS-140): (p, z, exact). z is None for the exact test.
pub fn mann_whitney_with(x: &[f64], y: &[f64], alt: Alternative, o: RankOptions) -> Option<(f64, Option<f64>, bool)> {
    let (n1, n2) = (x.len(), y.len());
    if n1 == 0 || n2 == 0 {
        return None;
    }
    let all: Vec<f64> = x.iter().chain(y).copied().collect();
    let ties = tie_sizes(&all);
    let small = n1 < 50 && n2 < 50;
    let exact = match o.method {
        PMethod::Auto => small && ties.is_empty(),
        PMethod::Exact => small,
        PMethod::Normal => false,
    };
    if exact && !ties.is_empty() {
        let r2 = doubled(&rank_average(&all));
        let at: usize = r2[..n1].iter().sum();
        let counts = subset_sums(&r2, n1);
        return Some((tail_p(&counts, at, 0.0, alt, true), None, true));
    }
    if exact {
        return mann_whitney_p(x, y, alt).map(|(p, z)| (p, z, true));
    }
    let ranks = rank_average(&all);
    let (n1f, n2f) = (n1 as f64, n2 as f64);
    let u = ranks[..n1].iter().sum::<f64>() - n1f * (n1f + 1.0) / 2.0;
    let big_n = n1f + n2f;
    let tie_term: f64 = ties.iter().map(|&t| (t as f64).powi(3) - t as f64).sum();
    let sigma = (n1f * n2f / 12.0 * ((big_n + 1.0) - tie_term / (big_n * (big_n - 1.0)))).sqrt();
    if sigma == 0.0 {
        return None;
    }
    let centred = u - n1f * n2f / 2.0;
    let z = (centred - if o.continuity { correction(centred, alt) } else { 0.0 }) / sigma;
    Some((z_p(z, (2.0 * norm_cdf(z).min(norm_cdf(-z))).min(1.0), alt), Some(z), false))
}

/// The Wilcoxon signed-rank test with its settings (PS-140): (p, z, exact, V). With Pratt's method the zero
/// differences take part in the ranking and are then set aside; otherwise they are dropped first.
pub fn wilcoxon_with(diffs: &[f64], alt: Alternative, o: RankOptions) -> Option<(f64, Option<f64>, bool, f64)> {
    let zeros = diffs.iter().filter(|&&d| d == 0.0).count();
    let ranks: Vec<f64> = if o.pratt && zeros > 0 {
        let r = rank_average(&diffs.iter().map(|d| d.abs()).collect::<Vec<_>>());
        diffs.iter().zip(r).filter(|(d, _)| **d != 0.0).map(|(_, r)| r).collect()
    } else {
        rank_average(&diffs.iter().filter(|d| **d != 0.0).map(|d| d.abs()).collect::<Vec<_>>())
    };
    let nonzero: Vec<f64> = diffs.iter().copied().filter(|&d| d != 0.0).collect();
    let n = nonzero.len();
    if n == 0 {
        return None;
    }
    let v: f64 = nonzero.iter().zip(&ranks).filter(|(d, _)| **d > 0.0).map(|(_, r)| r).sum();
    let tied = tie_sizes(&ranks);
    let small = if o.pratt { diffs.len() < 50 } else { n < 50 };
    let simple = tied.is_empty() && (zeros == 0 || !o.pratt);
    let exact = match o.method {
        PMethod::Auto => small && tied.is_empty() && zeros == 0,
        PMethod::Exact => small,
        PMethod::Normal => false,
    };
    if exact {
        if simple && !o.pratt {
            let kept: Vec<f64> = nonzero.clone();
            return wilcoxon_p(&kept, alt).map(|(p, z)| (p, z, true, v));
        }
        let r2 = doubled(&ranks);
        let at = (2.0 * v).round() as usize;
        let center = r2.iter().sum::<usize>() as f64 / 2.0;
        return Some((tail_p(&sign_sums(&r2), at, center, alt, false), None, true, v));
    }
    // The permutation mean and variance of V: half the rank total, and a quarter of the squared ranks' total, which is
    // n(n + 1)(2n + 1)/24 less the tie term when no zeros were ranked.
    let (mean, var) = if o.pratt && zeros > 0 {
        (ranks.iter().sum::<f64>() / 2.0, ranks.iter().map(|r| r * r).sum::<f64>() / 4.0)
    } else {
        let nf = n as f64;
        let tie_term: f64 = tie_sizes(&nonzero.iter().map(|d| d.abs()).collect::<Vec<_>>()).iter().map(|&t| (t as f64).powi(3) - t as f64).sum();
        (nf * (nf + 1.0) / 4.0, nf * (nf + 1.0) * (2.0 * nf + 1.0) / 24.0 - tie_term / 48.0)
    };
    if var <= 0.0 {
        return None;
    }
    let centred = v - mean;
    let z = (centred - if o.continuity { correction(centred, alt) } else { 0.0 }) / var.sqrt();
    Some((z_p(z, (2.0 * norm_cdf(z).min(norm_cdf(-z))).min(1.0), alt), Some(z), false, v))
}

/// The Mann-Whitney test of x against y for `alt` ("greater": x tends to be larger): (p, z), with z None for the exact
/// test. The same choice of exact or normal test as `prismqda_stats::nonparametric::mann_whitney`.
pub fn mann_whitney_p(x: &[f64], y: &[f64], alt: Alternative) -> Option<(f64, Option<f64>)> {
    let (n1, n2) = (x.len(), y.len());
    if n1 == 0 || n2 == 0 {
        return None;
    }
    let all: Vec<f64> = x.iter().chain(y).copied().collect();
    let ranks = rank_average(&all);
    let (n1f, n2f) = (n1 as f64, n2 as f64);
    let u = ranks[..n1].iter().sum::<f64>() - n1f * (n1f + 1.0) / 2.0;
    let ties = tie_sizes(&all);
    if n1 < 50 && n2 < 50 && ties.is_empty() {
        // The Gaussian binomial generating function of U.
        let len = n1 * n2 + 1;
        let mut poly = vec![0i128; len];
        poly[0] = 1;
        for i in 1..=n1 {
            for k in (n2 + i..len).rev() {
                poly[k] -= poly[k - (n2 + i)];
            }
            for k in i..len {
                poly[k] += poly[k - i];
            }
        }
        let total: f64 = poly.iter().map(|&c| c as f64).sum();
        let dist: Vec<f64> = poly.into_iter().map(|c| c as f64 / total).collect();
        let at_most = |k: f64| -> f64 { if k < 0.0 { 0.0 } else { dist.iter().take(k as usize + 1).sum::<f64>().min(1.0) } };
        let p = match alt {
            Alternative::Greater => 1.0 - at_most(u - 1.0),
            Alternative::Less => at_most(u),
            Alternative::TwoSided => (2.0 * if u > n1f * n2f / 2.0 { 1.0 - at_most(u - 1.0) } else { at_most(u) }).min(1.0),
        };
        return Some((p, None));
    }
    let big_n = n1f + n2f;
    let tie_term: f64 = ties.iter().map(|&t| (t as f64).powi(3) - t as f64).sum();
    let sigma = (n1f * n2f / 12.0 * ((big_n + 1.0) - tie_term / (big_n * (big_n - 1.0)))).sqrt();
    if sigma == 0.0 {
        return None;
    }
    let centred = u - n1f * n2f / 2.0;
    let z = (centred - correction(centred, alt)) / sigma;
    Some((z_p(z, (2.0 * norm_cdf(z).min(norm_cdf(-z))).min(1.0), alt), Some(z)))
}

/// The Wilcoxon signed-rank test of the differences for `alt` ("greater": the differences tend to be positive): (p, z),
/// z None for the exact test. Zero differences are set aside, as `prismqda_stats::nonparametric::wilcoxon` does.
pub fn wilcoxon_p(diffs: &[f64], alt: Alternative) -> Option<(f64, Option<f64>)> {
    let zeros = diffs.iter().filter(|&&d| d == 0.0).count();
    let nonzero: Vec<f64> = diffs.iter().copied().filter(|&d| d != 0.0).collect();
    let n = nonzero.len();
    if n == 0 {
        return None;
    }
    let abs: Vec<f64> = nonzero.iter().map(|d| d.abs()).collect();
    let ranks = rank_average(&abs);
    let v: f64 = nonzero.iter().zip(&ranks).filter(|(d, _)| **d > 0.0).map(|(_, r)| r).sum();
    let nf = n as f64;
    let total = nf * (nf + 1.0) / 2.0;
    let ties = tie_sizes(&abs);
    if n < 50 && ties.is_empty() && zeros == 0 {
        let mut counts = vec![0u128; total as usize + 1];
        counts[0] = 1;
        for i in 1..=n {
            for s in (i..counts.len()).rev() {
                counts[s] += counts[s - i];
            }
        }
        let all = 2f64.powi(n as i32);
        let at_most = |k: f64| -> f64 { if k < 0.0 { 0.0 } else { counts.iter().take(k as usize + 1).map(|&c| c as f64).sum::<f64>() / all } };
        let p = match alt {
            Alternative::Greater => 1.0 - at_most(v - 1.0),
            Alternative::Less => at_most(v),
            Alternative::TwoSided => (2.0 * if v > total / 2.0 { 1.0 - at_most(v - 1.0) } else { at_most(v) }).min(1.0),
        };
        return Some((p, None));
    }
    let tie_term: f64 = ties.iter().map(|&t| (t as f64).powi(3) - t as f64).sum();
    let sigma = (nf * (nf + 1.0) * (2.0 * nf + 1.0) / 24.0 - tie_term / 48.0).sqrt();
    if sigma == 0.0 {
        return None;
    }
    let centred = v - total / 2.0;
    let z = (centred - correction(centred, alt)) / sigma;
    Some((z_p(z, (2.0 * norm_cdf(z).min(norm_cdf(-z))).min(1.0), alt), Some(z)))
}

#[cfg(test)]
mod rank_option_tests {
    use super::*;

    // R 4.6.1: wilcox.test(x, y, exact = TRUE), (..., exact = FALSE, correct = FALSE) and (d, exact = TRUE), which ranks
    // the zeros (Pratt); coin::wilcoxsign_test(zero.method = "Pratt", distribution = "asymptotic") for Pratt's normal p.
    #[test]
    fn exact_with_ties_continuity_and_pratt_match_r() {
        let x = [1.0, 2.0, 2.0, 3.0, 5.0, 5.0, 7.0];
        let y = [2.0, 3.0, 4.0, 4.0, 6.0, 8.0, 8.0, 9.0];
        let o = |method, continuity, pratt| RankOptions { method, continuity, pratt };
        let close = |a: f64, b: f64| assert!((a - b).abs() < 1e-12, "{a} vs R {b}");
        let (p, z, exact) = mann_whitney_with(&x, &y, Alternative::TwoSided, o(PMethod::Exact, true, false)).unwrap();
        assert!(exact && z.is_none());
        close(p, 0.161926961926962);
        close(mann_whitney_with(&x, &y, Alternative::Less, o(PMethod::Exact, true, false)).unwrap().0, 0.080963480963481);
        close(mann_whitney_with(&x, &y, Alternative::Greater, o(PMethod::Exact, true, false)).unwrap().0, 0.926184926184926);
        close(mann_whitney_with(&x, &y, Alternative::TwoSided, o(PMethod::Auto, false, false)).unwrap().0, 0.14510568048515);
        close(mann_whitney_with(&x, &y, Alternative::TwoSided, o(PMethod::Auto, true, false)).unwrap().0, 0.161885801206774);
        let d = [0.0, 1.0, -2.0, 2.0, 3.0, 0.0, 4.0, -1.0, 5.0, 3.0];
        close(wilcoxon_with(&d, Alternative::TwoSided, o(PMethod::Exact, true, false)).unwrap().0, 0.078125);
        let (p, _, exact, v) = wilcoxon_with(&d, Alternative::TwoSided, o(PMethod::Exact, true, true)).unwrap();
        assert!(exact);
        close(p, 0.1015625);
        close(v, 43.0);
        close(wilcoxon_with(&d, Alternative::Less, o(PMethod::Exact, true, true)).unwrap().0, 0.96875);
        close(wilcoxon_with(&d, Alternative::TwoSided, o(PMethod::Auto, false, false)).unwrap().0, 0.067685673432768);
        let (p, z, _, _) = wilcoxon_with(&d, Alternative::TwoSided, o(PMethod::Normal, false, true)).unwrap();
        close(p, 0.0805305687329976);
        close(z.unwrap(), 1.74761585094765);
    }
}
