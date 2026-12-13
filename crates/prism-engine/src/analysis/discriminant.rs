//! Linear discriminant analysis (`multivariate.discriminant`, PS-86): the functions of two or more numeric variables
//! that best separate the groups of one factor, and how well they classify the cases.
//!
//! The functions come from the eigenvectors of E⁻¹H (E the within-group and H the between-group sums of squares and
//! cross-products), scaled so the scores have unit pooled within-group variance, as R's `MASS::lda`. Each is tested with
//! Bartlett's chi-square for Wilks' lambda of it and the functions after it. Cases are classified to the group with the
//! largest posterior probability under a common covariance matrix, with the priors in proportion to the group sizes
//! (MASS::lda's default) or equal; leave-one-out classification refits without each case in turn (lda with CV = TRUE).

use prismqda_stats::dist::chisq_sf;
use serde::{Deserialize, Serialize};

use super::common::{self, *};
use super::linalg::{cholesky, invert, mul, symmetric_eigen, transpose, Mat};
use crate::apa;
use crate::error::{Error, Result};
use crate::model::Dataset;
use crate::result::{Diagnostic, DiagnosticState, ResultBundle, Table};

pub const METHOD_ID: &str = "multivariate.discriminant";
pub const METHOD_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spec {
    /// The grouping variable.
    pub group: String,
    /// The numeric variables the functions combine.
    pub variables: Vec<String>,
    #[serde(default)]
    pub priors: Priors,
    /// Leave-one-out classification as well as the classification of the cases the functions came from.
    #[serde(default = "yes")]
    pub leave_one_out: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Priors {
    /// In proportion to the group sizes.
    #[default]
    Proportional,
    Equal,
}

/// The group with the largest posterior probability, from each group's mean, the inverse pooled covariance and the log
/// priors.
fn classify(x: &[f64], means: &[Vec<f64>], wi: &Mat, log_prior: &[f64]) -> usize {
    let p = x.len();
    let score = |g: usize| {
        let d: Vec<f64> = (0..p).map(|j| x[j] - means[g][j]).collect();
        let q: f64 = (0..p).map(|a| (0..p).map(|c| d[a] * wi[a][c] * d[c]).sum::<f64>()).sum();
        log_prior[g] - 0.5 * q
    };
    (0..means.len()).max_by(|&a, &c| score(a).total_cmp(&score(c))).unwrap_or(0)
}

pub fn run(ds: &Dataset, spec: &Spec) -> Result<ResultBundle> {
    let nv = spec.variables.len();
    if nv == 0 {
        return Err(Error::Invalid("Choose at least one numeric variable for the discriminant functions.".into()));
    }
    let names: Vec<&String> = spec.variables.iter().chain(std::iter::once(&spec.group)).collect();
    for (i, a) in names.iter().enumerate() {
        if names[..i].iter().any(|b| ds.find(a) == ds.find(b)) {
            return Err(Error::Invalid(format!("{a} is used more than once.")));
        }
    }
    let labels: Vec<String> = spec.variables.iter().map(|n| ds.variable(n).map(|v| v.display_name().to_string())).collect::<Result<_>>()?;
    let g_label = ds.variable(&spec.group)?.display_name().to_string();
    let cols: Vec<Vec<Slot<f64>>> = spec.variables.iter().map(|n| numeric(ds, n)).collect::<Result<_>>()?;
    let (gslots, levels) = categories(ds, &spec.group)?;
    let total = gslots.len();
    let mut tally = Tally::default();
    let mut rows = Vec::new();
    for r in 0..total {
        if cols.iter().zip(&spec.variables).any(|(c, n)| tally.check(&c[r], n)) || tally.check(&gslots[r], &spec.group) {
            continue;
        }
        rows.push(r);
    }
    let mut present: Vec<usize> = rows.iter().map(|&r| gslots[r].value().expect("checked")).collect();
    present.sort_unstable();
    present.dedup();
    let k = present.len();
    let n = rows.len();
    let x: Vec<Vec<f64>> = rows.iter().map(|&r| cols.iter().map(|c| c[r].value().expect("checked")).collect()).collect();
    let y: Vec<usize> = rows.iter().map(|&r| present.iter().position(|&l| Some(l) == gslots[r].value()).expect("present")).collect();
    let note = format!(
        "Linear discriminant analysis of {g_label} from {}: the functions are the eigenvectors of E⁻¹H, scaled to unit pooled within-group variance (as R's MASS::lda), each tested by Bartlett's chi-square for Wilks' lambda of it and the functions after it. Cases are classified to the group with the largest posterior probability under a common covariance matrix, with {} priors{}. Cases were used when the group and every variable had valid values. Computed by PrismStatistics.",
        series_plain(&labels),
        match spec.priors { Priors::Proportional => "the group sizes as", Priors::Equal => "equal" },
        if spec.leave_one_out { "; leave-one-out classification refits the functions without each case in turn" } else { "" }
    );
    let mut b = common::bundle(METHOD_ID, METHOD_VERSION, format!("Discriminant Analysis: {g_label}"), serde_json::to_value(spec).expect("a spec always serializes"), tally.accounting(total, n), note);
    set_text(&mut b, "group.label", g_label.clone());
    set(&mut b, "n", n as f64);
    set(&mut b, "k", k as f64);
    set(&mut b, "p", nv as f64);
    for (j, l) in labels.iter().enumerate() {
        set_text(&mut b, format!("var.{}.label", j + 1), l.clone());
    }
    let sizes: Vec<usize> = (0..k).map(|g| y.iter().filter(|&&v| v == g).count()).collect();
    let glabels: Vec<String> = present.iter().map(|&l| levels[l].label.clone()).collect();
    if k < 2 || n <= k + nv {
        fail(&mut b, if k < 2 { format!("{g_label} needs at least two groups with cases.") } else { format!("There are too few cases ({n}) for {nv} variables in {k} groups.") });
        return Ok(b);
    }
    let means: Vec<Vec<f64>> = (0..k).map(|g| (0..nv).map(|j| x.iter().zip(&y).filter(|(_, &v)| v == g).map(|(r, _)| r[j]).sum::<f64>() / sizes[g] as f64).collect()).collect();
    let grand: Vec<f64> = (0..nv).map(|j| x.iter().map(|r| r[j]).sum::<f64>() / n as f64).collect();
    let mut e: Mat = vec![vec![0.0; nv]; nv];
    let mut h: Mat = vec![vec![0.0; nv]; nv];
    for (r, &g) in x.iter().zip(&y) {
        for a in 0..nv {
            for c in 0..nv {
                e[a][c] += (r[a] - means[g][a]) * (r[c] - means[g][c]);
            }
        }
    }
    for g in 0..k {
        for a in 0..nv {
            for c in 0..nv {
                h[a][c] += sizes[g] as f64 * (means[g][a] - grand[a]) * (means[g][c] - grand[c]);
            }
        }
    }
    let dfw = (n - k) as f64;
    let w: Mat = e.iter().map(|r| r.iter().map(|v| v / dfw).collect()).collect();
    let (Some(l), Some(wi)) = (cholesky(&e), invert(&w)) else {
        fail(&mut b, "The variables are perfectly related within the groups (the within-group matrix is singular). Drop a variable that is a combination of the others.");
        return Ok(b);
    };
    let li = invert(&l).expect("a Cholesky factor is invertible");
    let a = mul(&li, &mul(&h, &transpose(&li)));
    let sym: Mat = (0..nv).map(|i| (0..nv).map(|j| (a[i][j] + a[j][i]) / 2.0).collect()).collect();
    let (vals, vecs) = symmetric_eigen(&sym);
    let r = nv.min(k - 1);
    let lit = transpose(&li);
    // Raw coefficients: v = L⁻ᵀu has v'Ev = 1; times √(n − k) the scores have unit pooled within-group variance.
    let mut raw: Vec<Vec<f64>> = (0..r).map(|f| (0..nv).map(|j| (0..nv).map(|c| lit[j][c] * vecs[c][f]).sum::<f64>() * dfw.sqrt()).collect()).collect();
    let structure_of = |coef: &[f64]| -> Vec<f64> { (0..nv).map(|j| (0..nv).map(|c| w[j][c] * coef[c]).sum::<f64>() / w[j][j].sqrt()).collect() };
    // Each function's sign: the variable most related to it gets a positive structure coefficient.
    for coef in raw.iter_mut() {
        let st = structure_of(coef);
        let big = st.iter().copied().fold(0.0f64, |m, v| if v.abs() > m.abs() { v } else { m });
        if big < 0.0 {
            coef.iter_mut().for_each(|c| *c = -*c);
        }
    }
    let eig: Vec<f64> = vals[..r].iter().map(|v| v.max(0.0)).collect();
    let sum_eig: f64 = eig.iter().sum();
    let mut rows_e = Vec::new();
    let mut cum = 0.0;
    for (f, &ev) in eig.iter().enumerate() {
        let pct = 100.0 * ev / sum_eig;
        cum += pct;
        let rc = (ev / (1.0 + ev)).sqrt();
        set(&mut b, format!("fn.{}.eigen", f + 1), ev);
        set(&mut b, format!("fn.{}.pct", f + 1), pct);
        set(&mut b, format!("fn.{}.cancor", f + 1), rc);
        rows_e.push(vec![text(format!("{}", f + 1)), num(ev, 4), num(pct, 2), num(cum, 2), num(rc, 3)]);
    }
    b.tables.push(Table { id: "eigenvalues".into(), title: "Discriminant functions".into(), columns: vec!["Function".into(), "Eigenvalue".into(), "% of variance".into(), "Cumulative %".into(), "Canonical correlation".into()], rows: rows_e, footnotes: Vec::new() });
    let mut rows_w = Vec::new();
    let pf = nv as f64;
    let kf = k as f64;
    for f in 0..r {
        let lam: f64 = eig[f..].iter().map(|v| 1.0 / (1.0 + v)).product();
        let chi = -(n as f64 - 1.0 - (pf + kf) / 2.0) * lam.ln();
        let df = (pf - f as f64) * (kf - 1.0 - f as f64);
        let pv = chisq_sf(chi, df);
        for (kk, v) in [("lambda", lam), ("chi2", chi), ("df", df), ("p", pv)] {
            set(&mut b, format!("fn.{}.{kk}", f + 1), v);
        }
        rows_w.push(vec![text(if f + 1 == r { format!("{}", f + 1) } else { format!("{} through {r}", f + 1) }), num(lam, 4), num(chi, 3), num(df, 0), p(pv)]);
    }
    b.tables.push(Table { id: "wilks".into(), title: "Wilks' lambda".into(), columns: vec!["Test of functions".into(), "Wilks' Λ".into(), "χ²".into(), "df".into(), "p".into()], rows: rows_w, footnotes: vec!["Bartlett's chi-square: each row tests whether the functions from that one on separate the groups.".into()] });
    let fn_cols = |first: &str| -> Vec<String> { std::iter::once(first.to_string()).chain((1..=r).map(|f| format!("Function {f}"))).collect() };
    let mut rows_s = Vec::new();
    let mut rows_m = Vec::new();
    let structure: Vec<Vec<f64>> = raw.iter().map(|c| structure_of(c)).collect();
    for (j, lab) in labels.iter().enumerate() {
        let mut rs = vec![text(lab)];
        let mut rm = vec![text(lab)];
        for f in 0..r {
            let sc = raw[f][j] * w[j][j].sqrt();
            set(&mut b, format!("std.{}.{}", j + 1, f + 1), sc);
            set(&mut b, format!("str.{}.{}", j + 1, f + 1), structure[f][j]);
            rs.push(num(sc, 3));
            rm.push(num(structure[f][j], 3));
        }
        rows_s.push(rs);
        rows_m.push(rm);
    }
    b.tables.push(Table { id: "standardized".into(), title: "Standardized canonical discriminant function coefficients".into(), columns: fn_cols("Variable"), rows: rows_s, footnotes: vec!["Each variable's weight when the variables are in pooled within-group standard deviations.".into()] });
    b.tables.push(Table { id: "structure".into(), title: "Structure matrix".into(), columns: fn_cols("Variable"), rows: rows_m, footnotes: vec!["Pooled within-group correlations of each variable with each function, the usual guide to naming the functions.".into()] });
    let mut rows_raw = Vec::new();
    for (j, lab) in labels.iter().enumerate() {
        let mut row = vec![text(lab)];
        row.extend((0..r).map(|f| num(raw[f][j], 4)));
        rows_raw.push(row);
    }
    let mut constant = vec![text("(Constant)")];
    constant.extend((0..r).map(|f| num(-(0..nv).map(|j| raw[f][j] * grand[j]).sum::<f64>(), 4)));
    rows_raw.push(constant);
    b.tables.push(Table { id: "raw".into(), title: "Unstandardized coefficients".into(), columns: fn_cols("Variable"), rows: rows_raw, footnotes: vec!["A case's score on a function: the constant plus each variable times its coefficient (the scores average 0 over the cases).".into()] });
    let mut rows_c = Vec::new();
    for g in 0..k {
        let mut row = vec![text(&glabels[g])];
        for f in 0..r {
            let c: f64 = (0..nv).map(|j| raw[f][j] * (means[g][j] - grand[j])).sum();
            set(&mut b, format!("centroid.{}.{}", g + 1, f + 1), c);
            row.push(num(c, 3));
        }
        rows_c.push(row);
    }
    b.tables.push(Table { id: "centroids".into(), title: "Group centroids".into(), columns: fn_cols(&g_label), rows: rows_c, footnotes: vec!["Each group's mean score on each function.".into()] });

    // Classification.
    let log_prior: Vec<f64> = match spec.priors {
        Priors::Proportional => sizes.iter().map(|&s| (s as f64 / n as f64).ln()).collect(),
        Priors::Equal => vec![-(kf.ln()); k],
    };
    let mut table = vec![vec![0usize; k]; k];
    for (r_, &g) in x.iter().zip(&y) {
        table[g][classify(r_, &means, &wi, &log_prior)] += 1;
    }
    let mut cv_table = vec![vec![0usize; k]; k];
    if spec.leave_one_out {
        for (xi, &g) in x.iter().zip(&y) {
            if sizes[g] < 2 {
                continue;
            }
            // Without the case: its group's mean moves and the within-group matrix loses its term.
            let ng = sizes[g] as f64;
            let d: Vec<f64> = (0..nv).map(|j| xi[j] - means[g][j]).collect();
            let mut m2 = means.clone();
            m2[g] = (0..nv).map(|j| (ng * means[g][j] - xi[j]) / (ng - 1.0)).collect();
            let w2: Mat = (0..nv).map(|a| (0..nv).map(|c| (e[a][c] - ng / (ng - 1.0) * d[a] * d[c]) / (dfw - 1.0)).collect()).collect();
            let Some(wi2) = invert(&w2) else { continue };
            cv_table[g][classify(xi, &m2, &wi2, &log_prior)] += 1;
        }
    }
    let correct = (0..k).map(|g| table[g][g]).sum::<usize>() as f64 / n as f64;
    let cv_correct = (0..k).map(|g| cv_table[g][g]).sum::<usize>() as f64 / n as f64;
    set(&mut b, "correct", correct);
    let mut rows_k = Vec::new();
    for (name, t, key) in [("Original", &table, "class"), ("Leave-one-out", &cv_table, "cv")] {
        if key == "cv" && !spec.leave_one_out {
            continue;
        }
        for g in 0..k {
            let mut row = vec![text(if g == 0 { name } else { "" }), text(&glabels[g])];
            for c in 0..k {
                set(&mut b, format!("{key}.{}.{}", g + 1, c + 1), t[g][c] as f64);
                row.push(num(t[g][c] as f64, 0));
            }
            row.push(num(sizes[g] as f64, 0));
            row.push(num(100.0 * t[g][g] as f64 / sizes[g] as f64, 1));
            rows_k.push(row);
        }
    }
    if spec.leave_one_out {
        set(&mut b, "cv.correct", cv_correct);
    }
    let mut columns = vec!["".to_string(), format!("Actual {g_label}")];
    columns.extend(glabels.iter().map(|l| format!("Predicted {l}")));
    columns.extend(["Total".to_string(), "% correct".to_string()]);
    let largest = *sizes.iter().max().unwrap_or(&0) as f64 / n as f64;
    let mut foot = vec![format!(
        "{}% of the cases were classified correctly{}; assigning every case to the largest group would get {}%.",
        apa::num(100.0 * correct, 1),
        if spec.leave_one_out { format!(" ({}% leave-one-out, the fairer estimate for new cases)", apa::num(100.0 * cv_correct, 1)) } else { String::new() },
        apa::num(100.0 * largest, 1)
    )];
    foot.push(match spec.priors { Priors::Proportional => "Priors in proportion to the group sizes.".into(), Priors::Equal => "Equal priors.".into() });
    b.tables.push(Table { id: "classification".into(), title: "Classification results".into(), columns, rows: rows_k, footnotes: foot });

    // Checks: equal covariance matrices (Box's M) and group sizes.
    match super::manova::box_m(&x, &y, k, &e) {
        Some((mstat, chi, dfb, pv)) => b.diagnostics.push(Diagnostic {
            id: "covariances".into(),
            title: "Equal covariance matrices".into(),
            state: if pv < 0.001 { DiagnosticState::ReviewNeeded } else { DiagnosticState::NoConcernDetected },
            message: format!(
                "Box's M = {}, χ²({}) = {}, p {}.{}",
                apa::num(mstat, 2),
                apa::df(dfb),
                apa::num(chi, 2),
                apa::p_clause(pv),
                if pv < 0.001 { " The groups' covariance matrices differ, which linear discriminant analysis assumes they don't: the tests still hold reasonably in large groups, but classification may favour the more variable groups. Quadratic discriminant analysis (MASS::qda in Run R Code) drops the assumption." } else { " Box's M is sensitive to non-normality, so .001 is the usual threshold." }
            ),
        }),
        None => b.diagnostics.push(not_assessed("covariances", "Equal covariance matrices", "Box's M needs more cases than variables in every group.")),
    }
    let smallest = *sizes.iter().min().unwrap_or(&0);
    b.diagnostics.push(if smallest < 2 * nv {
        Diagnostic { id: "size".into(), title: "Sample size".into(), state: DiagnosticState::ReviewNeeded, message: format!("The smallest group has {smallest} cases for {nv} variables. Discriminant functions and classification are unstable when a group has few more cases than variables; aim for at least 20 per group.") }
    } else {
        size_diagnostic(smallest, format!("The smallest group has {smallest} cases"))
    });
    Ok(b)
}

fn series_plain(items: &[String]) -> String {
    match items.len() {
        0 => String::new(),
        1 => items[0].clone(),
        2 => format!("{} and {}", items[0], items[1]),
        _ => format!("{}, and {}", items[..items.len() - 1].join(", "), items[items.len() - 1]),
    }
}
