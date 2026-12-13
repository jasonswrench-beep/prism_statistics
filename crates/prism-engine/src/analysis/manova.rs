//! MANOVA (`anova.manova`, checklist B2b): two or more numeric outcomes compared across the groups of one factor, or of
//! the cells of two or more crossed factors (PS-86).
//!
//! The four multivariate tests (Pillai's trace, Wilks' lambda, the Hotelling-Lawley trace and Roy's largest root) come
//! from the eigenvalues of E⁻¹H, with the F approximations R's `summary.manova` uses. Box's M tests the equality of the
//! groups' covariance matrices (chi-square approximation). Each outcome's one-way ANOVA follows, and on request pairwise
//! comparisons of the groups on each outcome. With more than one factor the effects are tested with type III sums of
//! squares and cross-products and sum-to-zero contrasts (R's `car::Manova(type = 3)`), and every combination of the
//! factors needs cases. Cases are used when every outcome and factor are valid.

use prismqda_stats::dist::{chisq_sf, f_sf};
use serde::{Deserialize, Serialize};

use super::common::{self, *};
use super::linalg::{det, invert, mul, relative_eigenvalues, transpose, Mat};
use crate::apa;
use crate::error::{Error, Result};
use crate::model::Dataset;
use crate::result::{Diagnostic, DiagnosticState, ResultBundle, Table};

pub const METHOD_ID: &str = "anova.manova";
pub const METHOD_VERSION: u32 = 3;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spec {
    pub dependent: Vec<String>,
    pub factor: String,
    /// The test the paragraph reports; every test is in the table.
    #[serde(default)]
    pub test: Test,
    #[serde(default = "yes")]
    pub univariate: bool,
    /// Further factors crossed with the first, for a factorial MANOVA (PS-86).
    #[serde(default)]
    pub factors: Vec<String>,
    /// Pairwise comparisons of the groups on each outcome, for a one-way MANOVA (PS-86).
    #[serde(default)]
    pub post_hoc: super::anova_oneway::PostHoc,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Test {
    #[default]
    Pillai,
    Wilks,
    HotellingLawley,
    Roy,
}

/// A multivariate test: the statistic and its F approximation (R's `summary.manova`).
pub struct MvTest {
    pub stat: f64,
    pub f: f64,
    pub df1: f64,
    pub df2: f64,
    pub p: f64,
}

/// The four tests from the eigenvalues of E⁻¹H, `q` hypothesis and `df_res` error degrees of freedom.
pub fn tests(eig: &[f64], q: f64, df_res: f64) -> [MvTest; 4] {
    let p = eig.len() as f64;
    let s = p.min(q);
    let m = 0.5 * ((p - q).abs() - 1.0);
    let n = 0.5 * (df_res - p - 1.0);
    let make = |stat: f64, f: f64, df1: f64, df2: f64| MvTest { stat, f, df1, df2, p: f_sf(f, df1, df2) };
    let pillai = {
        let v: f64 = eig.iter().map(|e| e / (1.0 + e)).sum();
        let (t1, t2) = (2.0 * m + s + 1.0, 2.0 * n + s + 1.0);
        make(v, (t2 / t1 * v) / (s - v), s * t1, s * t2)
    };
    let wilks = {
        let l: f64 = eig.iter().map(|e| 1.0 / (1.0 + e)).product();
        let t1 = df_res - 0.5 * (p - q + 1.0);
        let t2 = (p * q - 2.0) / 4.0;
        let t3 = p * p + q * q - 5.0;
        let t3 = if t3 > 0.0 { (((p * q).powi(2) - 4.0) / t3).sqrt() } else { 1.0 };
        make(l, ((l.powf(-1.0 / t3) - 1.0) * (t1 * t3 - 2.0 * t2)) / p / q, p * q, t1 * t3 - 2.0 * t2)
    };
    let hotelling = {
        let t: f64 = eig.iter().sum();
        let t1 = 2.0 * m + s + 1.0;
        let t2 = 2.0 * (s * n + 1.0);
        make(t, (t2 * t) / s / s / t1, s * t1, t2)
    };
    let roy = {
        let r = eig.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let t1 = p.max(q);
        let t2 = df_res - t1 + q;
        make(r, (t2 * r) / t1, t1, t2)
    };
    [pillai, wilks, hotelling, roy]
}

/// One effect's hypothesis matrix and degrees of freedom, with its label.
struct Effect {
    label: String,
    h: Mat,
    q: f64,
}

/// The sum-to-zero (deviation) code of level `l` of `k` levels in column `c` (R's `contr.sum`).
fn sum_code(l: usize, k: usize, c: usize) -> f64 {
    if l == c {
        1.0
    } else if l == k - 1 {
        -1.0
    } else {
        0.0
    }
}

/// The type III effects of a full factorial design with sum-to-zero contrasts (R's `car::Manova(type = 3)` on
/// `contr.sum`), and the error matrix: `cell` gives each case's level index in each factor, `k` the levels of each.
fn factorial_effects(y: &[Vec<f64>], cell: &[Vec<usize>], k: &[usize], names: &[String]) -> Option<(Vec<Effect>, Mat, f64)> {
    let nf = k.len();
    let n = y.len();
    let pn = y[0].len();
    // Effects in order: the main effects, then the two-way interactions, and so on.
    let mut subsets: Vec<Vec<usize>> = (1..(1usize << nf)).map(|m| (0..nf).filter(|i| m & (1 << i) != 0).collect()).collect();
    subsets.sort_by(|a, b| a.len().cmp(&b.len()).then(a.cmp(b)));
    let mut columns: Vec<Vec<f64>> = vec![vec![1.0; n]];
    let mut spans = Vec::new();
    for sub in &subsets {
        let start = columns.len();
        // Every combination of the contrast columns of the factors in the subset.
        let mut combos: Vec<Vec<usize>> = vec![Vec::new()];
        for &f in sub {
            combos = combos.into_iter().flat_map(|c| (0..k[f] - 1).map(move |j| [c.clone(), vec![j]].concat())).collect();
        }
        for combo in combos {
            columns.push((0..n).map(|i| sub.iter().zip(&combo).map(|(&f, &c)| sum_code(cell[i][f], k[f], c)).product()).collect());
        }
        spans.push((start, columns.len()));
    }
    let m = columns.len();
    let xtx: Mat = (0..m).map(|a| (0..m).map(|b| (0..n).map(|i| columns[a][i] * columns[b][i]).sum()).collect()).collect();
    let xty: Mat = (0..m).map(|a| (0..pn).map(|j| (0..n).map(|i| columns[a][i] * y[i][j]).sum()).collect()).collect();
    let xtxi = invert(&xtx)?;
    let beta = mul(&xtxi, &xty);
    let yty: Mat = (0..pn).map(|a| (0..pn).map(|b| (0..n).map(|i| y[i][a] * y[i][b]).sum()).collect()).collect();
    let fitted = mul(&transpose(&xty), &beta);
    let e: Mat = (0..pn).map(|a| (0..pn).map(|b| yty[a][b] - fitted[a][b]).collect()).collect();
    let mut effects = Vec::new();
    for (sub, (lo, hi)) in subsets.iter().zip(spans) {
        let bs: Mat = beta[lo..hi].to_vec();
        let v: Mat = (lo..hi).map(|a| (lo..hi).map(|c| xtxi[a][c]).collect()).collect();
        let h = mul(&transpose(&bs), &mul(&invert(&v)?, &bs));
        let label = sub.iter().map(|&f| names[f].as_str()).collect::<Vec<_>>().join(" × ");
        effects.push(Effect { label, h, q: (hi - lo) as f64 });
    }
    Some((effects, e, (n - m) as f64))
}

/// Box's M test of equal covariance matrices across `k` groups (`y` each case's group), with the pooled error matrix `e`:
/// M, its chi-square approximation, df and p. None when a group has no more cases than variables.
pub(crate) fn box_m(x: &[Vec<f64>], y: &[usize], k: usize, e: &Mat) -> Option<(f64, f64, f64, f64)> {
    let pn = e.len();
    let n = x.len();
    let df_pool = (n - k) as f64;
    let pooled: Mat = e.iter().map(|r| r.iter().map(|v| v / df_pool).collect()).collect();
    let ld_pooled = det(&pooled).ln();
    let pf = pn as f64;
    let mut mstat = df_pool * ld_pooled;
    let mut inv_sum = 0.0;
    for g in 0..k {
        let rows: Vec<&Vec<f64>> = x.iter().zip(y).filter(|(_, &v)| v == g).map(|(r, _)| r).collect();
        if rows.len() <= pn {
            return None;
        }
        let ng = rows.len() as f64;
        let m: Vec<f64> = (0..pn).map(|j| rows.iter().map(|r| r[j]).sum::<f64>() / ng).collect();
        let cov: Mat = (0..pn).map(|a| (0..pn).map(|c| rows.iter().map(|r| (r[a] - m[a]) * (r[c] - m[c])).sum::<f64>() / (ng - 1.0)).collect()).collect();
        mstat -= (ng - 1.0) * det(&cov).ln();
        inv_sum += 1.0 / (ng - 1.0);
    }
    let q = (k - 1) as f64;
    let c = (inv_sum - 1.0 / df_pool) * (2.0 * pf * pf + 3.0 * pf - 1.0) / (6.0 * (pf + 1.0) * q);
    let chi = mstat * (1.0 - c);
    let dfb = pf * (pf + 1.0) * q / 2.0;
    (ld_pooled.is_finite() && chi.is_finite()).then(|| (mstat, chi, dfb, chisq_sf(chi, dfb)))
}

pub fn run(ds: &Dataset, spec: &Spec) -> Result<ResultBundle> {
    let pn = spec.dependent.len();
    if pn < 2 {
        return Err(Error::Invalid("Choose at least two dependent variables (for one, use one-way ANOVA).".into()));
    }
    let factor_names: Vec<String> = std::iter::once(spec.factor.clone()).chain(spec.factors.iter().cloned()).collect();
    let names: Vec<&String> = spec.dependent.iter().chain(factor_names.iter()).collect();
    for (i, a) in names.iter().enumerate() {
        if names[..i].iter().any(|b| ds.find(a) == ds.find(b)) {
            return Err(Error::Invalid(format!("{a} is used more than once.")));
        }
    }
    let nf = factor_names.len();
    let labels: Vec<String> = spec.dependent.iter().map(|n| ds.variable(n).map(|v| v.display_name().to_string())).collect::<Result<_>>()?;
    let f_labels: Vec<String> = factor_names.iter().map(|n| ds.variable(n).map(|v| v.display_name().to_string())).collect::<Result<_>>()?;
    let f_label = f_labels.join(" × ");
    let cells: Vec<Vec<Slot<f64>>> = spec.dependent.iter().map(|n| numeric(ds, n)).collect::<Result<_>>()?;
    let cats: Vec<(Vec<Slot<usize>>, Vec<Level>)> = factor_names.iter().map(|n| categories(ds, n)).collect::<Result<_>>()?;
    let total = cells[0].len();
    let mut tally = Tally::default();
    let mut rows = Vec::new();
    for r in 0..total {
        if cells.iter().zip(&spec.dependent).any(|(c, n)| tally.check(&c[r], n)) || cats.iter().zip(&factor_names).any(|((s, _), n)| tally.check(&s[r], n)) {
            continue;
        }
        rows.push(r);
    }
    // The levels of each factor among the cases used, and each case's index among them.
    let present: Vec<Vec<usize>> = cats
        .iter()
        .map(|(s, _)| {
            let mut v: Vec<usize> = rows.iter().map(|&r| s[r].value().expect("checked")).collect();
            v.sort_unstable();
            v.dedup();
            v
        })
        .collect();
    let k: Vec<usize> = present.iter().map(Vec::len).collect();
    let case_cell: Vec<Vec<usize>> = rows.iter().map(|&r| (0..nf).map(|f| present[f].iter().position(|&l| Some(l) == cats[f].0[r].value()).expect("present")).collect()).collect();
    // The groups: the levels of the one factor, or every combination of the factors' levels.
    let mut combos: Vec<Vec<usize>> = vec![Vec::new()];
    for &kf in &k {
        combos = combos.into_iter().flat_map(|c| (0..kf).map(move |j| [c.clone(), vec![j]].concat())).collect();
    }
    let group_label = |c: &[usize]| c.iter().enumerate().map(|(f, &l)| cats[f].1[present[f][l]].label.clone()).collect::<Vec<_>>().join(", ");
    let g = combos.len();
    let n = rows.len();
    let ys: Vec<Vec<f64>> = rows.iter().map(|&r| cells.iter().map(|c| c[r].value().expect("checked")).collect()).collect();
    let groups: Vec<Vec<Vec<f64>>> = combos.iter().map(|c| ys.iter().zip(&case_cell).filter(|(_, cc)| *cc == c).map(|(y, _)| y.clone()).collect()).collect();
    let design = if nf == 1 { "One-way".to_string() } else { format!("{nf}-way factorial") };
    let note = format!(
        "{design} multivariate analysis of variance of {pn} outcomes across the groups of {f_label}: Pillai's trace, Wilks' lambda, the Hotelling-Lawley trace and Roy's largest root, with the F approximations R's summary.manova uses (Roy's is an upper bound, so its p value is a lower bound).{} Box's M tests equal covariance matrices (chi-square approximation). Effect size: partial eta squared for each test (V / s, 1 − Λ^(1/s), (T / s) / (1 + T / s), λ₁ / (1 + λ₁), λ₁ the largest eigenvalue). Cases were used when every outcome and {} had valid values. Computed by PrismStatistics.",
        if nf > 1 { " The effects are tested with type III sums of squares and cross-products and sum-to-zero contrasts (R's car::Manova, type = 3)." } else { "" },
        if nf == 1 { "the factor" } else { "factor" }
    );
    let mut b = common::bundle(METHOD_ID, METHOD_VERSION, format!("MANOVA: {} by {f_label}", labels.join(", ")), serde_json::to_value(spec).expect("a spec always serializes"), tally.accounting(total, n), note);
    set_text(&mut b, "factor.label", f_label.clone());
    set(&mut b, "factors", nf as f64);
    set(&mut b, "p", pn as f64);
    set(&mut b, "g", g as f64);
    set(&mut b, "n", n as f64);
    for (j, l) in labels.iter().enumerate() {
        set_text(&mut b, format!("dv.{}.label", j + 1), l.clone());
    }
    // Group means.
    let mean = |rows: &[Vec<f64>], j: usize| rows.iter().map(|r| r[j]).sum::<f64>() / rows.len() as f64;
    let mut desc = Vec::new();
    for (gi, grp) in groups.iter().enumerate() {
        let gl = group_label(&combos[gi]);
        set_text(&mut b, format!("group.{}.label", gi + 1), gl.clone());
        set(&mut b, format!("group.{}.n", gi + 1), grp.len() as f64);
        if grp.is_empty() {
            continue;
        }
        for (j, l) in labels.iter().enumerate() {
            let col: Vec<f64> = grp.iter().map(|r| r[j]).collect();
            let mut row = vec![text(l), text(&gl)];
            row.extend(summary_row("", &col).into_iter().skip(1));
            desc.push(row);
        }
    }
    b.tables.push(Table { id: "descriptives".into(), title: "Descriptive statistics".into(), columns: vec!["Outcome".into(), f_label.clone(), "N".into(), "Mean".into(), "SD".into(), "SE of mean".into()], rows: desc, footnotes: Vec::new() });
    if let Some(gi) = groups.iter().position(Vec::is_empty) {
        fail(&mut b, &format!("Every combination of the factors needs cases for a factorial MANOVA; {} has none.", group_label(&combos[gi])));
        return Ok(b);
    }
    if k.iter().any(|&kf| kf < 2) || n < g + pn {
        fail(&mut b, if k.iter().any(|&kf| kf < 2) { "Each factor needs at least two groups with cases.".to_string() } else { format!("There are too few cases ({n}) for {pn} outcomes in {g} groups: the error degrees of freedom must be at least the number of outcomes.") });
        return Ok(b);
    }
    // The within-group matrices, for Box's M (and, with one factor, the error matrix).
    let mut e: Mat = vec![vec![0.0; pn]; pn];
    let mut covs = Vec::new();
    for grp in &groups {
        let m: Vec<f64> = (0..pn).map(|j| mean(grp, j)).collect();
        let mut s: Mat = vec![vec![0.0; pn]; pn];
        for r in grp {
            for a in 0..pn {
                for c in 0..pn {
                    s[a][c] += (r[a] - m[a]) * (r[c] - m[c]);
                }
            }
        }
        for a in 0..pn {
            for c in 0..pn {
                e[a][c] += s[a][c];
            }
        }
        covs.push((grp.len(), s));
    }
    let (effects, df_res) = if nf == 1 {
        let grand: Vec<f64> = (0..pn).map(|j| mean(&ys, j)).collect();
        let mut h: Mat = vec![vec![0.0; pn]; pn];
        for grp in &groups {
            let m: Vec<f64> = (0..pn).map(|j| mean(grp, j)).collect();
            for a in 0..pn {
                for c in 0..pn {
                    h[a][c] += grp.len() as f64 * (m[a] - grand[a]) * (m[c] - grand[c]);
                }
            }
        }
        (vec![Effect { label: f_label.clone(), h, q: (g - 1) as f64 }], (n - g) as f64)
    } else {
        let Some((effects, e_fit, df)) = factorial_effects(&ys, &case_cell, &k, &f_labels) else {
            fail(&mut b, "The factorial model could not be fitted: the design matrix is singular.");
            return Ok(b);
        };
        // In a full factorial design the error matrix is the pooled within-cell matrix.
        debug_assert!((e_fit[0][0] - e[0][0]).abs() <= 1e-6 * e[0][0].abs().max(1.0));
        (effects, df)
    };
    let names = ["Pillai's trace", "Wilks' lambda", "Hotelling-Lawley trace", "Roy's largest root"];
    let keys = ["pillai", "wilks", "hotelling", "roy"];
    set_text(&mut b, "test", match spec.test { Test::Pillai => "pillai", Test::Wilks => "wilks", Test::HotellingLawley => "hotelling", Test::Roy => "roy" });
    let mut rows_t = Vec::new();
    let mut pes_notes = Vec::new();
    for (ei, eff) in effects.iter().enumerate() {
        let Some(eig) = relative_eigenvalues(&eff.h, &e) else {
            fail(&mut b, "The outcomes are perfectly related within the groups (the error matrix is singular), so the multivariate tests are undefined. Drop an outcome that is a combination of the others.");
            return Ok(b);
        };
        let ts = tests(&eig, eff.q, df_res);
        let s = (pn as f64).min(eff.q);
        // Each test's own partial eta squared, by the usual formulas: V / s, 1 − Λ^(1/s), (T / s) / (1 + T / s) and
        // λ₁ / (1 + λ₁), λ₁ being the largest eigenvalue.
        let all_pes = [ts[0].stat / s, 1.0 - ts[1].stat.powf(1.0 / s), (ts[2].stat / s) / (1.0 + ts[2].stat / s), ts[3].stat / (1.0 + ts[3].stat)];
        // With one factor the fields keep their plain names; with several each effect has its own.
        let prefix = if nf == 1 { String::new() } else { format!("effect.{}.", ei + 1) };
        if nf > 1 {
            set_text(&mut b, format!("effect.{}.label", ei + 1), eff.label.clone());
        }
        for (((t, name), key), pes) in ts.iter().zip(names).zip(keys).zip(all_pes) {
            for (kk, v) in [("stat", t.stat), ("F", t.f), ("df1", t.df1), ("df2", t.df2), ("p", t.p), ("pes", pes)] {
                set(&mut b, format!("{prefix}{key}.{kk}"), v);
            }
            let mut row = if nf > 1 { vec![text(if name == names[0] { eff.label.as_str() } else { "" })] } else { Vec::new() };
            row.extend([text(name), num(t.stat, 4), num(t.f, 3), num(t.df1, 2), num(t.df2, 2), p(t.p), num(pes, 3)]);
            rows_t.push(row);
        }
        if ei == 0 {
            pes_notes.push(format!("s = min(outcomes, effect df){}.", if nf == 1 { format!(" = {s}") } else { String::new() }));
        }
    }
    let mut columns = if nf > 1 { vec!["Effect".to_string()] } else { Vec::new() };
    columns.extend(["Test", "Value", "F", "df1", "df2", "p", "Partial η²"].map(String::from));
    b.tables.push(Table {
        id: "multivariate".into(),
        title: format!("Multivariate tests: {f_label}"),
        columns,
        rows: rows_t,
        footnotes: vec![format!("Partial η² from Pillai's trace (V / s), Wilks' lambda (1 − Λ^(1/s)), the Hotelling-Lawley trace ((T / s) / (1 + T / s)) and Roy's largest root (λ₁ / (1 + λ₁), λ₁ the largest eigenvalue), {}", pes_notes.join(" "))],
    });

    // Box's M across the groups (the cells, with several factors).
    let q_box = (g - 1) as f64;
    let df_box = (n - g) as f64;
    let pooled: Mat = e.iter().map(|r| r.iter().map(|v| v / df_box).collect()).collect();
    let ld_pooled = det(&pooled).ln();
    let fine = covs.iter().all(|(ni, _)| *ni > pn);
    if fine && ld_pooled.is_finite() {
        let pf = pn as f64;
        let mut mstat = df_box * ld_pooled;
        let mut inv_sum = 0.0;
        for (ni, s) in &covs {
            let dfi = (*ni - 1) as f64;
            let cov: Mat = s.iter().map(|r| r.iter().map(|v| v / dfi).collect()).collect();
            mstat -= dfi * det(&cov).ln();
            inv_sum += 1.0 / dfi;
        }
        let c = (inv_sum - 1.0 / df_box) * (2.0 * pf * pf + 3.0 * pf - 1.0) / (6.0 * (pf + 1.0) * q_box);
        let chi = mstat * (1.0 - c);
        let dfb = pf * (pf + 1.0) * q_box / 2.0;
        let pv = chisq_sf(chi, dfb);
        for (kk, v) in [("boxm.M", mstat), ("boxm.chi2", chi), ("boxm.df", dfb), ("boxm.p", pv)] {
            set(&mut b, kk, v);
        }
        // The table as well as the check (PS-86).
        b.tables.push(Table {
            id: "boxm".into(),
            title: "Box's test of equal covariance matrices".into(),
            columns: vec!["Box's M".into(), "χ²".into(), "df".into(), "p".into()],
            rows: vec![vec![num(mstat, 3), num(chi, 3), num(dfb, 0), p(pv)]],
            footnotes: vec![format!("Compares the covariance matrices of the outcomes across the {g} groups{}, by the chi-square approximation. Box's M is very sensitive, so it is usually judged at .001.", if nf > 1 { " (every combination of the factors)" } else { "" })],
        });
        b.diagnostics.push(Diagnostic {
            id: "covariances".into(),
            title: "Equal covariance matrices".into(),
            state: if pv < 0.001 { DiagnosticState::ReviewNeeded } else { DiagnosticState::NoConcernDetected },
            message: format!(
                "Box's M = {}, χ²({}) = {}, p {}.{}",
                apa::num(mstat, 2),
                apa::df(dfb),
                apa::num(chi, 2),
                apa::p_clause(pv),
                if pv < 0.001 { " Box's M is conventionally judged at .001 because it is very sensitive; the groups' covariance matrices differ, so Pillai's trace, the most robust test, is the one to report." } else { " Box's M is sensitive to non-normality, so a significant result at .001 is the usual threshold." }
            ),
        });
    } else {
        b.diagnostics.push(not_assessed("covariances", "Equal covariance matrices", "Box's M needs more cases than outcomes in every group."));
    }

    if spec.univariate {
        let mut rows_u = Vec::new();
        for (j, l) in labels.iter().enumerate() {
            for (ei, eff) in effects.iter().enumerate() {
                let (ssh, sse) = (eff.h[j][j], e[j][j]);
                let f = (ssh / eff.q) / (sse / df_res);
                let pv = f_sf(f, eff.q, df_res);
                let key = if nf == 1 { format!("dv.{}", j + 1) } else { format!("dv.{}.effect.{}", j + 1, ei + 1) };
                set(&mut b, format!("{key}.F"), f);
                set(&mut b, format!("{key}.p"), pv);
                set(&mut b, format!("{key}.pes"), ssh / (ssh + sse));
                let mut row = vec![text(if ei == 0 { l.as_str() } else { "" })];
                if nf > 1 {
                    row.push(text(&eff.label));
                }
                row.extend([num(ssh, 3), num(eff.q, 0), num(sse, 3), num(df_res, 0), num(f, 3), p(pv), num(ssh / (ssh + sse), 3)]);
                rows_u.push(row);
            }
        }
        let mut columns = vec!["Outcome".to_string()];
        if nf > 1 {
            columns.push("Effect".into());
        }
        columns.extend([if nf > 1 { "SS (effect)" } else { "SS (between)" }, "df", "SS (error)", "df (error)", "F", "p", "Partial η²"].map(String::from));
        b.tables.push(Table {
            id: "univariate".into(),
            title: "Univariate tests of each outcome".into(),
            columns,
            rows: rows_u,
            footnotes: vec![if nf > 1 { "Each outcome's factorial ANOVA, type III sums of squares; they are not adjusted for the number of outcomes.".into() } else { "Each is the one-way ANOVA of that outcome; they are not adjusted for the number of outcomes.".into() }],
        });
    }

    // Pairwise comparisons of the groups on each outcome (PS-86), for a one-way design.
    if let Some(method) = spec.post_hoc.into_stats() {
        if nf > 1 {
            b.diagnostics.push(not_assessed("posthoc", "Pairwise comparisons", "Pairwise comparisons are given for a one-way MANOVA; with several factors, compare the cells with Factorial ANOVA's simple effects for each outcome."));
        } else {
            let method_name = match spec.post_hoc {
                super::anova_oneway::PostHoc::Tukey => "Tukey's HSD",
                super::anova_oneway::PostHoc::GamesHowell => "Games-Howell",
                super::anova_oneway::PostHoc::Bonferroni => "Bonferroni",
                super::anova_oneway::PostHoc::Holm => "Holm",
                super::anova_oneway::PostHoc::Scheffe => "Scheffé",
                super::anova_oneway::PostHoc::None => "",
            };
            let mut rows_p = Vec::new();
            for (j, l) in labels.iter().enumerate() {
                let samples: Vec<Vec<f64>> = groups.iter().map(|grp| grp.iter().map(|r| r[j]).collect()).collect();
                let Some(ow) = prismqda_stats::anova::one_way(&samples) else { continue };
                for (c, pw) in prismqda_stats::anova::compare_pairs(&ow, method, 0.95).iter().enumerate() {
                    let pair = format!("{} − {}", group_label(&combos[pw.a]), group_label(&combos[pw.b]));
                    let key = format!("posthoc.{}.{}", j + 1, c + 1);
                    set(&mut b, format!("{key}.diff"), pw.difference);
                    set(&mut b, format!("{key}.p"), pw.p_adjusted);
                    rows_p.push(vec![text(if c == 0 { l.as_str() } else { "" }), text(pair), num(pw.difference, 3), num(pw.se, 3), p(pw.p_adjusted), num(pw.ci.0, 3), num(pw.ci.1, 3)]);
                }
            }
            b.tables.push(Table {
                id: "posthoc".into(),
                title: format!("Pairwise comparisons of {f_label} on each outcome ({method_name})"),
                columns: vec!["Outcome".into(), "Comparison".into(), "Difference".into(), "SE".into(), "p (adjusted)".into(), "95% CI lower".into(), "95% CI upper".into()],
                rows: rows_p,
                footnotes: vec![format!("Each outcome's groups compared by {method_name}, adjusted for the comparisons within that outcome but not across outcomes. Read them for the outcomes whose univariate test matters, after a multivariate test that does.")],
            });
        }
    }
    let smallest = groups.iter().map(Vec::len).min().unwrap_or(0);
    b.diagnostics.push(size_diagnostic(smallest, format!("The smallest group has {smallest} cases")));
    Ok(b)
}
