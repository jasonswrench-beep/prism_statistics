//! Propensity scores against base R with the sandwich package (reference/make_propensity_reference.R): weighting for the
//! ATE and the ATT, and 1:1 nearest-neighbor matching with and without a caliper; balance before and after, effective
//! sample sizes, and the effect with its robust or pair-clustered standard error.

use prism_engine::analysis::propensity;
use prism_engine::import::read_file;

fn dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("reference")
}

fn close(a: f64, b: f64, tol: f64, what: &str) {
    assert!((a - b).abs() <= tol * b.abs().max(1.0), "{what}: {a} vs R {b}");
}

#[test]
fn weighting_and_matching_match_r() {
    let (ds, _) = read_file(&dir().join("propensity_data.csv")).unwrap();
    let r: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir().join("propensity_reference.json")).unwrap()).unwrap();
    let base = serde_json::json!({ "treatment": "treat", "covariates": ["age", "sev"], "factors": [{ "name": "site" }], "outcome": "y" });
    let with = |extra: serde_json::Value| {
        let mut s = base.clone();
        for (k, v) in extra.as_object().unwrap() {
            s[k] = v.clone();
        }
        propensity::run(&ds, &serde_json::from_value(s).unwrap()).unwrap()
    };
    for (key, extra) in [
        ("ate", serde_json::json!({ "method": "weighting", "estimand": "ate" })),
        ("att", serde_json::json!({ "method": "weighting", "estimand": "att" })),
        ("match", serde_json::json!({ "method": "matching" })),
        ("caliper", serde_json::json!({ "method": "matching", "caliper": 0.1 })),
    ] {
        let b = with(extra);
        let w = &r[key];
        // The score comes from IRLS here and from glm there: agreement to about 1e-9 carries through.
        close(b.number("effect").unwrap(), w["effect"].as_f64().unwrap(), 1e-7, &format!("{key} effect"));
        close(b.number("effect.se").unwrap(), w["se"].as_f64().unwrap(), 1e-7, &format!("{key} se"));
        for j in 0..4 {
            close(b.number(&format!("smd.{}.before", j + 1)).unwrap(), w["before"][j].as_f64().unwrap(), 1e-9, &format!("{key} smd before {j}"));
            close(b.number(&format!("smd.{}.after", j + 1)).unwrap(), w["after"][j].as_f64().unwrap(), 1e-7, &format!("{key} smd after {j}"));
        }
        if let Some(e) = w["ess_t"].as_f64() {
            close(b.number("ess.treated").unwrap(), e, 1e-7, &format!("{key} ess treated"));
            close(b.number("ess.control").unwrap(), w["ess_c"].as_f64().unwrap(), 1e-7, &format!("{key} ess control"));
        }
        if let Some(p) = w["pairs"].as_f64() {
            assert_eq!(b.number("pairs").unwrap(), p, "{key} pairs");
        }
    }
}
