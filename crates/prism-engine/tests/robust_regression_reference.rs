//! Robust Regression against R's MASS::rlm (reference/make_robust_regression_reference.R): Huber M-estimation with
//! rlm's defaults, converged further, on R's stackloss data (PS-199).
use std::path::PathBuf;

use prism_engine::analysis::robust_regression;
use prism_engine::import::read_file;

fn reference_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests").join("reference")
}

fn r() -> serde_json::Map<String, serde_json::Value> {
    serde_json::from_str(&std::fs::read_to_string(reference_dir().join("robust_regression_reference.json")).unwrap()).unwrap()
}

#[test]
fn huber_m_estimation_matches_rlm() {
    let d = read_file(&reference_dir().join("stackloss.csv")).unwrap().0;
    let r = r();
    let want = |k: &str| r[k].as_f64().unwrap();
    let b = robust_regression::run(&d, &serde_json::from_value(serde_json::json!({ "dependent": "loss", "covariates": ["air", "temp", "acid"] })).unwrap()).unwrap();
    assert!(b.is_ok(), "{:?}", b.status);
    for k in 0..4 {
        for f in ["b", "se", "t"] {
            let (got, w) = (b.number(&format!("coef.{k}.{f}")).unwrap(), want(&format!("a.coef.{k}.{f}")));
            assert!((got - w).abs() <= 1e-6 * w.abs().max(1.0), "coef {k} {f}: {got} vs rlm {w}");
        }
    }
    assert!((b.number("scale").unwrap() - want("a.scale")).abs() < 1e-6);
    assert!(b.tables.iter().any(|t| t.id == "weights"));
    // With a factor (R's first level, low, as the reference): the same coefficients, in whatever order.
    let b = robust_regression::run(&d, &serde_json::from_value(serde_json::json!({ "dependent": "loss", "covariates": ["air"], "factors": [{ "name": "band", "reference": "low" }] })).unwrap()).unwrap();
    let mut got: Vec<(f64, f64)> = (0..4).map(|k| (b.number(&format!("coef.{k}.b")).unwrap(), b.number(&format!("coef.{k}.se")).unwrap())).collect();
    let mut exp: Vec<(f64, f64)> = (0..4).map(|k| (want(&format!("b.coef.{k}.b")), want(&format!("b.coef.{k}.se")))).collect();
    got.sort_by(|a, c| a.0.total_cmp(&c.0));
    exp.sort_by(|a, c| a.0.total_cmp(&c.0));
    for (g, e) in got.iter().zip(&exp) {
        assert!((g.0 - e.0).abs() <= 1e-6 * e.0.abs().max(1.0) && (g.1 - e.1).abs() <= 1e-6 * e.1.abs().max(1.0), "{g:?} vs rlm {e:?}");
    }
}
