//! Robust maximum likelihood (checklist C1h) and the information matrices full-information ML needs (C1i).
//!
//! * MLM (Satorra-Bentler): sandwich standard errors E⁻¹ (Δ'WΓWΔ) E⁻¹ / N with the expected information E = Δ'WΔ and
//!   Γ the asymptotic covariance of the sample moments from the raw data; the test is scaled by
//!   c = tr(UΓ)/df = [tr(WΓ) − tr(E⁻¹ Δ'WΓWΔ)]/df. W is the normal-theory weight at the model-implied moments
//!   (lavaan's default, h1.information = "structured"), or at the sample moments ("unstructured", which some other
//!   packages use).
//! * MLR (Yuan-Bentler, the variant that is lavaan's default for MLR): sandwich standard errors A⁻¹ B A⁻¹ / N with the
//!   observed information A and the cross-products B of casewise scores; the test is scaled by
//!   c = [tr(A₁⁻¹B₁) − tr(A⁻¹B)]/df, where A₁ and B₁ are the same two matrices for the unrestricted (saturated) model at
//!   its own estimates.
//! * With fixed observed predictors (fixed.x), as lavaan: their own moments (means, and covariances with one another)
//!   drop out of W, A₁ and B₁, and Γ is that of each case's moments less those of its least-squares fitted values on
//!   the predictors.
//! * With missing data, the robust CFI, TLI and RMSEA of an MLR fit are the FIML-corrected ones of Zhang and Savalei
//!   (2020), as lavaan computes them ([`fiml_corrected`]).
//!
//! All matrices here are per case (divided by N).

use super::estimate::{gradient_info, total_n, Block};
use super::model::{Implied, Model, Place};
use crate::analysis::linalg::{cholesky, invert, Mat};

/// The unrestricted (saturated, "h1") moments of each group: the sample moments, or their EM estimates with missing
/// data.
#[derive(Debug, Clone)]
pub struct H1 {
    pub mean: Vec<Vec<f64>>,
    pub cov: Vec<Mat>,
}

fn matmul(a: &Mat, b: &Mat) -> Mat {
    let n = b.first().map_or(0, Vec::len);
    a.iter().map(|r| (0..n).map(|j| r.iter().zip(b).map(|(x, br)| x * br[j]).sum()).collect()).collect()
}

fn sub(m: &Mat, vars: &[usize]) -> Mat {
    vars.iter().map(|&i| vars.iter().map(|&j| m[i][j]).collect()).collect()
}

fn trace_ab(a: &Mat, b: &Mat) -> f64 {
    a.iter().enumerate().map(|(i, r)| r.iter().zip(b).map(|(x, br)| x * br[i]).sum::<f64>()).sum()
}

/// Per-parameter pieces for casewise scores in one block: M_k = W ∂Σ_k W, v_k = W ∂μ_k and tr(W ∂Σ_k).
struct ScoreParts {
    m: Vec<Mat>,
    v: Vec<Vec<f64>>,
    tr: Vec<f64>,
}

/// W is the inverse of the model-implied covariance matrix.
fn score_parts(model: &Model, imp: &[Implied], b: &Block, sets: &[Vec<Place>]) -> Option<ScoreParts> {
    let p = model.p();
    let im = &imp[b.group];
    let w = invert(&sub(&im.full, &b.vars))?;
    let (mut m, mut v, mut tr) = (Vec::new(), Vec::new(), Vec::new());
    for set in sets {
        let (mut dc, mut dm) = (vec![vec![0.0; p]; p], vec![0.0; p]);
        for pl in set.iter().filter(|pl| pl.group == b.group) {
            im.derivative(pl, p, &mut dc, &mut dm);
        }
        let dcs = sub(&dc, &b.vars);
        let dms: Vec<f64> = b.vars.iter().map(|&i| dm[i]).collect();
        let wd = matmul(&w, &dcs);
        tr.push((0..wd.len()).map(|i| wd[i][i]).sum());
        m.push(matmul(&wd, &w));
        v.push(w.iter().map(|r| r.iter().zip(&dms).map(|(a, c)| a * c).sum()).collect());
    }
    Some(ScoreParts { m, v, tr })
}

fn quad(m: &Mat, d: &[f64]) -> f64 {
    m.iter().zip(d).map(|(r, di)| di * r.iter().zip(d).map(|(a, c)| a * c).sum::<f64>()).sum()
}

/// The casewise scores of the model parameters, as cross-products: (1/N) Σᵢ sᵢ sᵢᵀ (the MLR meat). Without a mean
/// structure the means are the sample means.
pub fn first_order(model: &Model, blocks: &[Block], th: &[f64]) -> Option<Mat> {
    let sets = super::estimate::places(model);
    let q = sets.len();
    let n = total_n(blocks);
    let imp: Vec<Implied> = (0..model.groups).map(|g| model.implied_full(g, th)).collect::<Option<_>>()?;
    let mut b0 = vec![vec![0.0; q]; q];
    for b in blocks {
        let sp = score_parts(model, &imp, b, &sets)?;
        let mu: Vec<f64> = if model.meanstructure { b.vars.iter().map(|&i| imp[b.group].mean[i]).collect() } else { b.mean.clone() };
        for row in &b.rows {
            let d: Vec<f64> = row.iter().zip(&mu).map(|(x, m)| x - m).collect();
            let s: Vec<f64> = (0..q).map(|k| 0.5 * (quad(&sp.m[k], &d) - sp.tr[k]) + if model.meanstructure { sp.v[k].iter().zip(&d).map(|(a, c)| a * c).sum::<f64>() } else { 0.0 }).collect();
            for a in 0..q {
                for c in 0..q {
                    b0[a][c] += s[a] * s[c] / n;
                }
            }
        }
    }
    Some(b0)
}

/// The observed information per case, A = −(1/N) ∂² log L = ½ ∂²f, by central differences of the analytic gradient.
pub fn observed_info(model: &Model, blocks: &[Block], th: &[f64]) -> Option<Mat> {
    let q = th.len();
    let mut h = vec![vec![0.0; q]; q];
    for k in 0..q {
        let step = 1e-5 * th[k].abs().max(1.0);
        let (mut up, mut dn) = (th.to_vec(), th.to_vec());
        up[k] += step;
        dn[k] -= step;
        let (gu, _) = gradient_info(model, blocks, &up, &[])?;
        let (gd, _) = gradient_info(model, blocks, &dn, &[])?;
        for j in 0..q {
            h[j][k] = (gu[j] - gd[j]) / (2.0 * step);
        }
    }
    Some((0..q).map(|i| (0..q).map(|j| 0.25 * (h[i][j] + h[j][i])).collect()).collect())
}

/// MLM: the expected information E = Δ'WΔ, the Satorra-Bentler meat Δ'WΓWΔ and tr(WΓ), complete data only, with W
/// (the unrestricted model's expected information) at the model-implied moments or (`unstructured`) at the sample
/// moments, and Γ the asymptotic covariance of the sample moments. As lavaan, the fixed predictors' own moments are
/// left out of W.
pub fn satorra_bentler(model: &Model, blocks: &[Block], th: &[f64], unstructured: bool) -> Option<(Mat, Mat, f64)> {
    let q = model.nfree;
    let n = total_n(blocks);
    let p = model.p();
    let means = model.meanstructure;
    let (nm, cov) = h1_layout(p, means);
    let dim = nm + cov.len();
    let free = h1_free(model);
    let mut meat = vec![vec![0.0; q]; q];
    let mut e = vec![vec![0.0; q]; q];
    let mut tr_wg = 0.0;
    for b in blocks {
        let im = model.implied_full(b.group, th)?;
        let sigma = if unstructured { b.cov.clone() } else { sub(&im.full, &b.vars) };
        let mut w = h1_expected(&sigma, means, 1.0)?;
        for i in 0..dim {
            for j in 0..dim {
                if !free[i] || !free[j] {
                    w[i][j] = 0.0;
                }
            }
        }
        // Γ from the casewise deviations of the sample moments. With fixed predictors, as lavaan (Γ for fixed.x), each
        // case's moments less those of its fitted values from the least-squares regression of the other variables on
        // the predictors, so that the predictors' sampling variability drops out.
        let fitted = fitted_on_x(model, b)?;
        let mut us: Vec<Vec<f64>> = Vec::with_capacity(b.rows.len());
        for (row, fit) in b.rows.iter().zip(&fitted) {
            let d: Vec<f64> = row.iter().zip(&b.mean).map(|(x, m)| x - m).collect();
            let mut u = vec![0.0; dim];
            for i in 0..nm {
                u[i] = d[i] - fit[i];
            }
            for (k, &(a, c)) in cov.iter().enumerate() {
                u[nm + k] = d[a] * d[c] - fit[a] * fit[c];
            }
            us.push(u);
        }
        let ubar: Vec<f64> = (0..dim).map(|i| us.iter().map(|u| u[i]).sum::<f64>() / b.n).collect();
        let mut gamma = vec![vec![0.0; dim]; dim];
        for u in &us {
            for i in 0..dim {
                for j in 0..dim {
                    gamma[i][j] += (u[i] - ubar[i]) * (u[j] - ubar[j]) / b.n;
                }
            }
        }
        let d = h1_delta(model, th, b.group)?;
        let wd = matmul(&w, &d);
        let wdt = transpose(&wd);
        let fg = b.n / n;
        tr_wg += trace_ab(&w, &gamma);
        let m = matmul(&matmul(&wdt, &gamma), &wd);
        let ee = matmul(&transpose(&d), &wd);
        for a in 0..q {
            for c in 0..q {
                meat[a][c] += fg * m[a][c];
                e[a][c] += fg * ee[a][c];
            }
        }
    }
    Some((e, meat, tr_wg))
}

/// Each case's centered fitted values: for the fixed predictors their own deviations from the mean, for the other
/// variables those of their least-squares regression on the predictors (with an intercept), and zero for every variable
/// without fixed predictors.
fn fitted_on_x(model: &Model, b: &Block) -> Option<Vec<Vec<f64>>> {
    let p = b.vars.len();
    let xs: Vec<usize> = (0..p).filter(|&k| model.xvars.contains(&b.vars[k])).collect();
    if xs.is_empty() {
        return Some(vec![vec![0.0; p]; b.rows.len()]);
    }
    // Slopes from the centered moments: B = S_xx⁻¹ S_xy (the intercept makes the fitted values' mean the sample mean).
    let sxx: Mat = xs.iter().map(|&i| xs.iter().map(|&j| b.cov[i][j]).collect()).collect();
    let sxxi = invert(&sxx)?;
    let slope: Vec<Vec<f64>> = (0..p).map(|v| (0..xs.len()).map(|r| (0..xs.len()).map(|c| sxxi[r][c] * b.cov[xs[c]][v]).sum()).collect()).collect();
    Some(
        b.rows
            .iter()
            .map(|row| {
                let dx: Vec<f64> = xs.iter().map(|&i| row[i] - b.mean[i]).collect();
                (0..p).map(|v| if xs.contains(&v) { row[v] - b.mean[v] } else { slope[v].iter().zip(&dx).map(|(s, x)| s * x).sum() }).collect()
            })
            .collect(),
    )
}

/// Which of the unrestricted model's moments (in [`h1_layout`] order) are not the fixed predictors' own: their means and
/// their covariances with one another drop out of its information matrices, as in lavaan.
fn h1_free(model: &Model) -> Vec<bool> {
    let (nm, cov) = h1_layout(model.p(), model.meanstructure);
    let x = |i: usize| model.xvars.contains(&i);
    (0..nm).map(|i| !x(i)).chain(cov.iter().map(|&(a, c)| !(x(a) && x(c)))).collect()
}

/// Index pairs (a ≥ b) of the covariance parameters of the unrestricted model, after the means.
fn h1_layout(p: usize, means: bool) -> (usize, Vec<(usize, usize)>) {
    let mut cov = Vec::new();
    for a in 0..p {
        for b in 0..=a {
            cov.push((a, b));
        }
    }
    (if means { p } else { 0 }, cov)
}

/// ½ tr(W E_ab W E_cd) for symmetric unit matrices E (one entry when a = b).
fn half_tr(w: &Mat, (a, b): (usize, usize), (c, d): (usize, usize)) -> f64 {
    let e1: Vec<(usize, usize)> = if a == b { vec![(a, a)] } else { vec![(a, b), (b, a)] };
    let e2: Vec<(usize, usize)> = if c == d { vec![(c, c)] } else { vec![(c, d), (d, c)] };
    let mut s = 0.0;
    for &(i, j) in &e1 {
        for &(k, l) in &e2 {
            // tr(W e_i e_jᵀ W e_k e_lᵀ) = W[l][i] W[j][k]
            s += w[l][i] * w[j][k];
        }
    }
    0.5 * s
}

/// The total score of the unrestricted model over the blocks of one group, at moments (mu, sigma).
fn h1_gradient(blocks: &[&Block], mu: &[f64], sigma: &Mat, means: bool, p: usize) -> Option<Vec<f64>> {
    let (nm, cov) = h1_layout(p, means);
    let mut g = vec![0.0; nm + cov.len()];
    for b in blocks {
        let w = invert(&sub(sigma, &b.vars))?;
        let d: Vec<f64> = b.vars.iter().enumerate().map(|(k, &v)| b.mean[k] - mu[v]).collect();
        let pb = b.vars.len();
        // G = W (S_b + d dᵀ − Σ) W, embedded.
        let mid: Mat = (0..pb).map(|i| (0..pb).map(|j| b.cov[i][j] + d[i] * d[j] - sigma[b.vars[i]][b.vars[j]]).collect()).collect();
        let gm = matmul(&matmul(&w, &mid), &w);
        let mut full = vec![vec![0.0; p]; p];
        for i in 0..pb {
            for j in 0..pb {
                full[b.vars[i]][b.vars[j]] = gm[i][j];
            }
        }
        if means {
            for i in 0..pb {
                g[b.vars[i]] += b.n * (0..pb).map(|j| w[i][j] * d[j]).sum::<f64>();
            }
        }
        for (k, &(a, c)) in cov.iter().enumerate() {
            g[nm + k] += b.n * if a == c { 0.5 * full[a][a] } else { full[a][c] };
        }
    }
    Some(g)
}

/// The complete-data (expected) information of the unrestricted model at the moments (·, sigma), per case, times
/// `weight`.
fn h1_expected(sigma: &Mat, means: bool, weight: f64) -> Option<Mat> {
    let p = sigma.len();
    let (nm, cov) = h1_layout(p, means);
    let dim = nm + cov.len();
    let w = invert(sigma)?;
    let mut a = vec![vec![0.0; dim]; dim];
    if means {
        for i in 0..p {
            for j in 0..p {
                a[i][j] = w[i][j] * weight;
            }
        }
    }
    for (k, &e1) in cov.iter().enumerate() {
        for (l, &e2) in cov.iter().enumerate() {
            a[nm + k][nm + l] = half_tr(&w, e1, e2) * weight;
        }
    }
    Some(a)
}

/// tr(A₁⁻¹B₁) for the unrestricted model of every group (the first part of the Yuan-Bentler trace).
pub fn h1_trace(model: &Model, blocks: &[Block], h1: &H1, fiml: bool) -> Option<f64> {
    let mut total = 0.0;
    for g in 0..model.groups {
        let (a1, b1) = h1_parts(model, blocks, h1, g, fiml)?;
        // Parameters no case informs (a pair never observed together) drop out, as in lavaan, and so do the fixed
        // predictors' own moments.
        let free = h1_free(model);
        let keep: Vec<usize> = (0..a1.len()).filter(|&i| a1[i][i] != 0.0 && free[i]).collect();
        let a1k: Mat = keep.iter().map(|&i| keep.iter().map(|&j| a1[i][j]).collect()).collect();
        let b1k: Mat = keep.iter().map(|&i| keep.iter().map(|&j| b1[i][j]).collect()).collect();
        total += trace_ab(&invert(&a1k)?, &b1k);
    }
    Some(total)
}

/// The unrestricted model's A₁ and B₁ for group `g`, per case of the whole sample (lavaan's per-group matrices times
/// n_g/N): A₁ is the observed information with missing data (by central differences of the analytic score) and the
/// expected information at the sample moments without; B₁ holds the cross-products of the casewise scores.
fn h1_parts(model: &Model, blocks: &[Block], h1: &H1, g: usize, fiml: bool) -> Option<(Mat, Mat)> {
    let p = model.p();
    let n = total_n(blocks);
    let means = model.meanstructure;
    let (nm, cov) = h1_layout(p, means);
    let dim = nm + cov.len();
    let gb: Vec<&Block> = blocks.iter().filter(|b| b.group == g).collect();
    let (mu, sigma) = (&h1.mean[g], &h1.cov[g]);
    // A₁ per case of the whole sample.
    let a1: Mat = if fiml {
        let mut theta: Vec<f64> = Vec::with_capacity(dim);
        if means {
            theta.extend(mu.iter());
        }
        theta.extend(cov.iter().map(|&(a, c)| sigma[a][c]));
        let unpack = |t: &[f64]| -> (Vec<f64>, Mat) {
            let m = if means { t[..p].to_vec() } else { mu.clone() };
            let mut s = vec![vec![0.0; p]; p];
            for (k, &(a, c)) in cov.iter().enumerate() {
                s[a][c] = t[nm + k];
                s[c][a] = t[nm + k];
            }
            (m, s)
        };
        let mut h = vec![vec![0.0; dim]; dim];
        for k in 0..dim {
            let step = 1e-5 * theta[k].abs().max(1.0);
            let (mut up, mut dn) = (theta.clone(), theta.clone());
            up[k] += step;
            dn[k] -= step;
            let (mu_u, s_u) = unpack(&up);
            let (mu_d, s_d) = unpack(&dn);
            let gu = h1_gradient(&gb, &mu_u, &s_u, means, p)?;
            let gd = h1_gradient(&gb, &mu_d, &s_d, means, p)?;
            for j in 0..dim {
                h[j][k] = -(gu[j] - gd[j]) / (2.0 * step) / n;
            }
        }
        (0..dim).map(|i| (0..dim).map(|j| 0.5 * (h[i][j] + h[j][i])).collect()).collect()
    } else {
        h1_expected(sigma, means, gb.iter().map(|b| b.n).sum::<f64>() / n)?
    };
    // B₁: cross-products of the casewise unrestricted scores.
    let mut b1 = vec![vec![0.0; dim]; dim];
    for b in &gb {
        let w = invert(&sub(sigma, &b.vars))?;
        let pb = b.vars.len();
        for row in &b.rows {
            let d: Vec<f64> = b.vars.iter().zip(row).map(|(&v, x)| x - mu[v]).collect();
            let wd: Vec<f64> = (0..pb).map(|i| (0..pb).map(|j| w[i][j] * d[j]).sum()).collect();
            let mut full = vec![vec![0.0; p]; p];
            for i in 0..pb {
                for j in 0..pb {
                    full[b.vars[i]][b.vars[j]] = wd[i] * wd[j] - w[i][j];
                }
            }
            let mut s = vec![0.0; dim];
            if means {
                for i in 0..pb {
                    s[b.vars[i]] = wd[i];
                }
            }
            for (k, &(a, c)) in cov.iter().enumerate() {
                s[nm + k] = if a == c { 0.5 * full[a][a] } else { full[a][c] };
            }
            for i in 0..dim {
                if s[i] == 0.0 {
                    continue;
                }
                for j in 0..dim {
                    b1[i][j] += s[i] * s[j] / n;
                }
            }
        }
    }
    Some((a1, b1))
}

/// Δ for group `g`: the derivatives of the unrestricted moments (means, then the covariances as [`h1_layout`] orders
/// them) with respect to the free parameters, at `th`.
fn h1_delta(model: &Model, th: &[f64], g: usize) -> Option<Mat> {
    let p = model.p();
    let (nm, cov) = h1_layout(p, model.meanstructure);
    let im = model.implied_full(g, th)?;
    let sets = super::estimate::places(model);
    let mut d = vec![vec![0.0; sets.len()]; nm + cov.len()];
    for (k, set) in sets.iter().enumerate() {
        let (mut dc, mut dm) = (vec![vec![0.0; p]; p], vec![0.0; p]);
        for pl in set.iter().filter(|pl| pl.group == g) {
            im.derivative(pl, p, &mut dc, &mut dm);
        }
        for i in 0..nm {
            d[i][k] = dm[i];
        }
        for (r, &(a, c)) in cov.iter().enumerate() {
            d[nm + r][k] = dc[a][c];
        }
    }
    Some(d)
}

fn transpose(m: &Mat) -> Mat {
    let c = m.first().map_or(0, Vec::len);
    (0..c).map(|j| m.iter().map(|r| r[j]).collect()).collect()
}

fn add_to(acc: &mut Mat, m: &Mat) {
    for (ra, rm) in acc.iter_mut().zip(m) {
        for (a, v) in ra.iter_mut().zip(rm) {
            *a += v;
        }
    }
}

/// The FIML-corrected test of Zhang and Savalei (2020) for the model and for its baseline, which the robust CFI, TLI
/// and RMSEA use with missing data.
#[derive(Debug, Clone, Copy)]
pub struct FimlCorrected {
    /// The complete-data ML χ² at the FIML estimates against the unrestricted (EM) moments (lavaan's XX3).
    pub chisq: f64,
    /// Its scaling factor (c.hat3).
    pub c: f64,
    /// The same two for the baseline model at its FIML estimates (XX3.null, c.hat3.null).
    pub base_chisq: f64,
    pub base_c: f64,
}

/// The FIML-corrected χ² and scaling factors as lavaan computes them for a robust (MLR) fit with missing data
/// (lav_fit_fiml_corrected, version "V3"). With A the observed and B the first-order information of the unrestricted
/// model under missing data, C its complete-data information at the EM moments, and Δ the model's Jacobian of the
/// moments (all per case, block-diagonal over groups), E = Δ'AΔ and
///
///   k = tr(C A⁻¹ B A⁻¹) − 2 tr(Δ'B A⁻¹ C Δ E⁻¹) + tr(Δ'BΔ E⁻¹ Δ'CΔ E⁻¹),  c = k / df.
///
/// The χ² is N times the complete-data ML discrepancy of the FIML estimates from the EM moments (the estimates are not
/// refitted). The baseline uses its own estimates and Δ with the model's A, B and C.
#[allow(clippy::too_many_arguments)]
pub fn fiml_corrected(model: &Model, blocks: &[Block], h1: &H1, th: &[f64], base: &Model, th_base: &[f64], df: f64, base_df: f64) -> Option<FimlCorrected> {
    let p = model.p();
    let n = total_n(blocks);
    let ng: Vec<f64> = (0..model.groups).map(|g| blocks.iter().filter(|b| b.group == g).map(|b| b.n).sum()).collect();
    let mut parts = Vec::with_capacity(model.groups);
    let mut tr11 = 0.0;
    let mut f_sat = 0.0;
    // As lavaan, the moments of the fixed predictors (their means and their covariances with one another) drop out of
    // the unrestricted model's information matrices.
    let free = h1_free(model);
    let keep: Vec<usize> = (0..free.len()).filter(|&i| free[i]).collect();
    let pick = |m: &Mat| -> Mat { keep.iter().map(|&i| keep.iter().map(|&j| m[i][j]).collect()).collect() };
    for g in 0..model.groups {
        let (a, b) = h1_parts(model, blocks, h1, g, true)?;
        let (a, b) = (pick(&a), pick(&b));
        let c = pick(&h1_expected(&h1.cov[g], model.meanstructure, ng[g] / n)?);
        let ai = invert(&a)?;
        tr11 += trace_ab(&c, &matmul(&matmul(&ai, &b), &ai));
        let l = cholesky(&h1.cov[g])?;
        let ld = 2.0 * l.iter().enumerate().map(|(i, r)| r[i].ln()).sum::<f64>();
        f_sat += ng[g] / n * (p as f64 * 1.837_877_066_409_345_3 + ld + p as f64);
        parts.push((a, ai, b, c));
    }
    // The EM moments as complete data, one block per group.
    let tilde: Vec<Block> = (0..model.groups).map(|g| Block { group: g, vars: (0..p).collect(), n: ng[g], cov: h1.cov[g].clone(), mean: h1.mean[g].clone(), rows: Vec::new() }).collect();
    let one = |m: &Model, t: &[f64], dfm: f64| -> Option<(f64, f64)> {
        let chisq = n * (super::estimate::objective(m, &tilde, t)? - f_sat);
        let q = m.nfree;
        let zero = || vec![vec![0.0; q]; q];
        let (mut e, mut bd, mut cd, mut bac) = (zero(), zero(), zero(), zero());
        for (g, (a, ai, b, c)) in parts.iter().enumerate() {
            let d = h1_delta(m, t, g)?;
            let d: Mat = keep.iter().map(|&i| d[i].clone()).collect();
            let dt = transpose(&d);
            add_to(&mut e, &matmul(&matmul(&dt, a), &d));
            let dtb = matmul(&dt, b);
            add_to(&mut bd, &matmul(&dtb, &d));
            add_to(&mut cd, &matmul(&matmul(&dt, c), &d));
            add_to(&mut bac, &matmul(&matmul(&matmul(&dtb, ai), c), &d));
        }
        let ei = invert(&e)?;
        let k = tr11 - 2.0 * trace_ab(&bac, &ei) + trace_ab(&matmul(&bd, &ei), &matmul(&cd, &ei));
        Some((chisq, k / dfm))
    };
    let (chisq, c) = one(model, th, df)?;
    let (base_chisq, base_c) = one(base, th_base, base_df)?;
    Some(FimlCorrected { chisq, c, base_chisq, base_c })
}

/// tr(X⁻¹ Y).
pub fn trace_inv(x: &Mat, y: &Mat) -> Option<f64> {
    Some(trace_ab(&invert(x)?, y))
}

/// The sandwich X⁻¹ Y X⁻¹ / N.
pub fn sandwich(x: &Mat, y: &Mat, n: f64) -> Option<Mat> {
    let xi = invert(x)?;
    Some(matmul(&matmul(&xi, y), &xi).into_iter().map(|r| r.into_iter().map(|v| v / n).collect()).collect())
}
