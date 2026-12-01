//! Firth's penalized logistic regression against a direct maximization of the penalized likelihood in base R
//! (reference/make_firth_reference.R): estimates, standard errors, penalized likelihood-ratio tests, profile intervals
//! and the model test, on ordinary data and on completely separated data.

use prism_engine::analysis::firth;
use prism_engine::import::read_file;

fn dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("reference")
}

fn close(a: f64, b: f64, tol: f64, what: &str) {
    assert!((a - b).abs() <= tol * b.abs().max(1.0), "{what}: {a} vs R {b}");
}

#[test]
fn firth_matches_the_penalized_likelihood_maximized_in_r() {
    let r: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir().join("firth_reference.json")).unwrap()).unwrap();
    for (file, spec, key) in [
        ("firth_data.csv", serde_json::json!({ "dependent": "y", "covariates": ["x1", "x2"] }), "main"),
        ("firth_separated.csv", serde_json::json!({ "dependent": "y", "covariates": ["x"] }), "separated"),
    ] {
        let (ds, _) = read_file(&dir().join(file)).unwrap();
        let b = firth::run(&ds, &serde_json::from_value(spec).unwrap()).unwrap();
        assert!(!matches!(b.status, prism_engine::result::Status::Failed { .. }), "{key}: {:?}", b.status);
        let want = &r[key];
        let k = want["b"].as_array().unwrap().len();
        for j in 0..k {
            let f = if j == 0 { "b0".to_string() } else { format!("term.{j}") };
            let g = |n: &str| b.number(&format!("{f}.{n}")).unwrap_or_else(|| panic!("{key} {f}.{n}"));
            close(g("b"), want["b"][j].as_f64().unwrap(), 1e-5, &format!("{key} b{j}"));
            close(g("se"), want["se"][j].as_f64().unwrap(), 1e-5, &format!("{key} se{j}"));
            close(g("chi2"), want["chi"][j].as_f64().unwrap(), 1e-5, &format!("{key} chi{j}"));
            close(g("lower"), want["lower"][j].as_f64().unwrap(), 1e-4, &format!("{key} lower{j}"));
            close(g("upper"), want["upper"][j].as_f64().unwrap(), 1e-4, &format!("{key} upper{j}"));
        }
        close(b.number("chi2").unwrap(), want["model_chi"].as_f64().unwrap(), 1e-5, &format!("{key} model"));
        close(b.number("pl").unwrap(), want["pl"].as_f64().unwrap(), 1e-8, &format!("{key} penalized log-likelihood"));
    }
}
