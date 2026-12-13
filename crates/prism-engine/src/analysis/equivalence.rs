//! Equivalence testing by two one-sided tests (TOST, Schuirmann 1987; Lakens 2017), for the t tests. A null result
//! can't show that an effect is negligible; TOST can, by testing the difference against the smallest effect of
//! interest on each side: it is "equivalent" when both one-sided tests reject at alpha, which is the same as the
//! 1 − 2·alpha confidence interval lying inside the bounds. Each one-sided test is R's
//! `t.test(..., mu = bound, alternative = "greater" / "less")`.

use prismqda_stats::dist::{norm_cdf, norm_quantile, t_cdf, t_quantile, t_sf};

use crate::result::{Cell, Field, ResultBundle, Table};

/// The equivalence bounds: the smallest differences of interest below and above zero, in the variable's own units.
pub type Bounds = (f64, f64);

/// TOST for a Pearson correlation (PS-196), on Fisher's z scale with SE 1/√(n − 3): one z test against each bound,
/// the larger p deciding, and the 1 − 2·alpha interval back on the r scale. Sets `{key}.tost.*` and returns the row
/// for the equivalence table.
pub fn correlation(b: &mut ResultBundle, key: &str, pair: &str, (lo, hi): Bounds, r: f64, n: usize, alpha: f64) -> Option<Vec<Cell>> {
    if n < 4 || !(r.abs() < 1.0) {
        return None;
    }
    let (z, se) = (r.atanh(), 1.0 / (n as f64 - 3.0).sqrt());
    let (z_lo, z_hi) = ((z - lo.atanh()) / se, (z - hi.atanh()) / se);
    let (p_lo, p_hi) = (1.0 - norm_cdf(z_lo), norm_cdf(z_hi));
    let p = p_lo.max(p_hi);
    let q = norm_quantile(1.0 - alpha);
    let (ci_lo, ci_hi) = ((z - q * se).tanh(), (z + q * se).tanh());
    for (k, v) in [("lower.z", z_lo), ("lower.p", p_lo), ("upper.z", z_hi), ("upper.p", p_hi), ("p", p), ("ci.lower", ci_lo), ("ci.upper", ci_hi)] {
        b.fields.insert(format!("{key}.tost.{k}"), Field::Number(v));
    }
    let n3 = |v: f64| Cell::Number { value: v, decimals: 3 };
    let pc = |v: f64| crate::analysis::common::p(v);
    Some(vec![Cell::Text { text: pair.to_string() }, n3(r), n3(z_lo), pc(p_lo), n3(z_hi), pc(p_hi), n3(ci_lo), n3(ci_hi), Cell::Text { text: if p < alpha { "Yes".into() } else { "No".into() } }])
}

/// The table of the correlations' equivalence tests.
pub fn correlation_table(b: &mut ResultBundle, rows: Vec<Vec<Cell>>, (lo, hi): Bounds, alpha: f64) {
    let level = crate::apa::num((1.0 - 2.0 * alpha) * 100.0, 0);
    let a = crate::apa::num(alpha, 2).trim_start_matches('0').to_string();
    b.tables.push(Table {
        id: "equivalence".into(),
        title: "Equivalence tests (two one-sided tests)".into(),
        columns: vec!["Pair".into(), "r".into(), "z (lower)".into(), "p (lower)".into(), "z (upper)".into(), "p (upper)".into(), format!("{level}% CI lower"), format!("{level}% CI upper"), "Equivalent".into()],
        rows,
        footnotes: vec![format!("Bounds r = {} and {}, the smallest correlations of interest, set before looking at the data. Each one-sided test is a z test on Fisher's z scale (SE 1/√(n − 3)); a pair is equivalent to no correlation when both reject at α = {a}, that is when the {level}% interval lies inside the bounds.", crate::apa::num(lo, 2), crate::apa::num(hi, 2))],
    });
    b.method_note.push_str(&format!(" Equivalence: two one-sided tests of each Pearson correlation against bounds of {} and {} (Fisher's z).", crate::apa::num(lo, 2), crate::apa::num(hi, 2)));
}

/// Checks correlation bounds: inside (−1, 1), lower below upper.
pub fn check_r(b: Option<Bounds>) -> crate::error::Result<()> {
    match b {
        Some((lo, hi)) if !(lo > -1.0 && hi < 1.0 && lo < hi) => Err(crate::error::Error::Invalid("The equivalence bounds for a correlation need −1 < lower < upper < 1 (for example −0.3 and 0.3).".into())),
        _ => Ok(()),
    }
}

/// Checks the bounds a dialog or script gave.
pub fn check(b: Option<Bounds>) -> crate::error::Result<()> {
    match b {
        Some((lo, hi)) if !(lo.is_finite() && hi.is_finite() && lo < hi) => Err(crate::error::Error::Invalid("The equivalence bounds need a lower bound below the upper bound (for example −0.5 and 0.5).".into())),
        _ => Ok(()),
    }
}

/// Adds the TOST table and fields (`tost.*`) for an estimate with its standard error and degrees of freedom. `what`
/// names the estimate ("Mean difference"); `alpha` is 1 minus the analysis's confidence level.
pub fn add(b: &mut ResultBundle, (lo, hi): Bounds, estimate: f64, se: f64, df: f64, alpha: f64, what: &str) {
    if !(se > 0.0 && se.is_finite() && df > 0.0) {
        return;
    }
    let t_lo = (estimate - lo) / se;
    let t_hi = (estimate - hi) / se;
    let (p_lo, p_hi) = (t_sf(t_lo, df), t_cdf(t_hi, df));
    let p = p_lo.max(p_hi);
    let q = t_quantile(1.0 - alpha, df);
    let (ci_lo, ci_hi) = (estimate - q * se, estimate + q * se);
    let equivalent = p < alpha;
    for (k, v) in [("tost.lower", lo), ("tost.upper", hi), ("tost.lower.t", t_lo), ("tost.lower.p", p_lo), ("tost.upper.t", t_hi), ("tost.upper.p", p_hi), ("tost.p", p), ("tost.df", df), ("tost.ci.lower", ci_lo), ("tost.ci.upper", ci_hi)] {
        b.fields.insert(k.into(), Field::Number(v));
    }
    b.fields.insert("tost.equivalent".into(), Field::Text(if equivalent { "yes" } else { "no" }.into()));
    let level = crate::apa::num((1.0 - 2.0 * alpha) * 100.0, 0);
    let a = crate::apa::num(alpha, 2).trim_start_matches('0').to_string();
    let n = |v: f64| crate::apa::num(v, 3);
    b.tables.push(Table {
        id: "equivalence".into(),
        title: "Equivalence test (two one-sided tests)".into(),
        columns: vec!["Test".into(), "Bound".into(), "t".into(), "df".into(), "p (one-sided)".into()],
        rows: vec![
            vec![Cell::Text { text: format!("{what} above the lower bound") }, Cell::Number { value: lo, decimals: 3 }, Cell::Number { value: t_lo, decimals: 3 }, Cell::Number { value: df, decimals: if df.fract() == 0.0 { 0 } else { 2 } }, Cell::P { value: p_lo }],
            vec![Cell::Text { text: format!("{what} below the upper bound") }, Cell::Number { value: hi, decimals: 3 }, Cell::Number { value: t_hi, decimals: 3 }, Cell::Number { value: df, decimals: if df.fract() == 0.0 { 0 } else { 2 } }, Cell::P { value: p_hi }],
        ],
        footnotes: vec![
            format!("The bounds are the smallest differences of interest, set before looking at the data. {what} = {}, {level}% CI [{}, {}].", n(estimate), n(ci_lo), n(ci_hi)),
            if equivalent {
                format!("Both one-sided tests are significant at α = {a} (the larger p {}), so the {level}% interval lies inside the bounds: the difference is statistically equivalent to zero, smaller than either bound.", crate::apa::p_clause(p))
            } else {
                format!("The larger p {} (α = {a}), so equivalence is not shown: the {level}% interval reaches past a bound. This does not show a difference either; see the t test above.", crate::apa::p_clause(p))
            },
        ],
    });
    b.method_note.push_str(&format!(" Equivalence: two one-sided t tests (TOST) against bounds of {} and {}, with the {level}% interval.", n(lo), n(hi)));
}
