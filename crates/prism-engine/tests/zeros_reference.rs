//! Zero-inflated and hurdle count models (PS-99) against R's pscl::zeroinfl and pscl::hurdle on simulated data with
//! extra zeros (reference/make_zeros_reference.R).

use prism_engine::analysis::glm_more;
use prism_engine::import::read_file;

fn reference_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("reference")
}

fn close(a: f64, b: f64, tol: f64, what: &str) {
    assert!((a - b).abs() <= tol * b.abs().max(1.0), "{what}: {a} vs R {b}");
}

#[test]
fn zero_inflated_and_hurdle_models_match_pscl() {
    let (ds, _) = read_file(&reference_dir().join("zeros_data.csv")).unwrap();
    let r: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(reference_dir().join("zeros_reference.json")).unwrap()).unwrap();
    for (name, zeros, family) in [("zip", "inflated", "poisson"), ("zinb", "inflated", "negative_binomial"), ("hp", "hurdle", "poisson"), ("hnb", "hurdle", "negative_binomial")] {
        let spec: glm_more::Spec = serde_json::from_value(serde_json::json!({ "dependent": "y", "covariates": ["x1", "x2"], "family": family, "zeros": zeros })).unwrap();
        let b = glm_more::count(&ds, &spec).unwrap();
        assert!(!matches!(b.status, prism_engine::result::Status::Failed { .. }), "{name}: {:?}", b.status);
        let want = &r[name];
        close(b.number("loglik").unwrap(), want["loglik"].as_f64().unwrap(), 1e-8, &format!("{name} log-likelihood"));
        close(b.number("aic").unwrap(), want["aic"].as_f64().unwrap(), 1e-8, &format!("{name} AIC"));
        for part in ["count", "zero"] {
            for j in 0..3 {
                close(b.number(&format!("{part}.term.{j}.b")).unwrap(), want[format!("{part}_b")][j].as_f64().unwrap(), 1e-5, &format!("{name} {part} b{j}"));
                close(b.number(&format!("{part}.term.{j}.se")).unwrap(), want[format!("{part}_se")][j].as_f64().unwrap(), 1e-3, &format!("{name} {part} se{j}"));
            }
        }
        if family == "negative_binomial" {
            close(b.number("theta").unwrap(), want["theta"].as_f64().unwrap(), 1e-4, &format!("{name} theta"));
        }
        assert_eq!(b.number("zeros.observed"), Some(251.0));
        assert!(b.title.starts_with(if zeros == "hurdle" { "Hurdle" } else { "Zero-Inflated" }), "{}", b.title);
    }
}
