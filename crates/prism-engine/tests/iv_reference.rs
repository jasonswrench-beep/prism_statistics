//! Instrumental variables regression against two-stage least squares computed in base R as ivreg computes it
//! (reference/make_iv_reference.R): coefficients, standard errors, the residual SE, the first-stage F tests of the
//! instruments, the Wu-Hausman test and the Sargan test, for an over-identified and an exactly identified model.

use prism_engine::analysis::iv;
use prism_engine::import::read_file;

fn dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("reference")
}

fn close(a: f64, b: f64, what: &str) {
    assert!((a - b).abs() <= 1e-9 * b.abs().max(1.0), "{what}: {a} vs R {b}");
}

fn list(v: &serde_json::Value) -> Vec<f64> {
    match v {
        serde_json::Value::Array(a) => a.iter().map(|x| x.as_f64().unwrap()).collect(),
        x => vec![x.as_f64().unwrap()],
    }
}

#[test]
fn two_stage_least_squares_matches_r() {
    let (ds, _) = read_file(&dir().join("iv_data.csv")).unwrap();
    let r: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir().join("iv_reference.json")).unwrap()).unwrap();
    for (key, spec) in [
        ("over", serde_json::json!({ "dependent": "y", "endogenous": ["x1", "x2"], "exogenous": ["w"], "instruments": ["z1", "z2", "z3"] })),
        ("exact", serde_json::json!({ "dependent": "y", "endogenous": ["x1"], "exogenous": ["w", "x2"], "instruments": ["z1"] })),
    ] {
        let b = iv::run(&ds, &serde_json::from_value(spec).unwrap()).unwrap();
        let w = &r[key];
        for (j, (bv, sv)) in list(&w["b"]).into_iter().zip(list(&w["se"])).enumerate() {
            let f = if j == 0 { "b0".to_string() } else { format!("term.{j}") };
            close(b.number(&format!("{f}.b")).unwrap(), bv, &format!("{key} b{j}"));
            close(b.number(&format!("{f}.se")).unwrap(), sv, &format!("{key} se{j}"));
        }
        close(b.number("sigma").unwrap(), w["sigma"].as_f64().unwrap(), &format!("{key} sigma"));
        for (j, f) in list(&w["weak"]).into_iter().enumerate() {
            close(b.number(&format!("weak.{}.F", j + 1)).unwrap(), f, &format!("{key} weak {j}"));
        }
        close(b.number("hausman.F").unwrap(), w["hausman"].as_f64().unwrap(), &format!("{key} Wu-Hausman"));
        match w["sargan"].as_f64() {
            Some(s) => close(b.number("sargan.chi2").unwrap(), s, &format!("{key} Sargan")),
            None => assert!(b.number("sargan.chi2").is_none(), "{key}: no Sargan test when exactly identified"),
        }
    }
}
