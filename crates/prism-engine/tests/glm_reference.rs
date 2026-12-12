//! Generalized linear models with a family and a link, checked against R's glm (reference/make_glm_reference.R).

use prism_engine::analysis::glm;
use prism_engine::import::read_file;

fn reference_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("reference")
}

fn close(a: f64, b: f64, what: &str) {
    assert!((a - b).abs() <= 1e-7 * b.abs().max(1.0), "{what}: {a} vs R {b}");
}

#[test]
fn families_and_links_match_glm() {
    let (ds, _) = read_file(&reference_dir().join("glm_data.csv")).unwrap();
    let r: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(reference_dir().join("glm_reference.json")).unwrap()).unwrap();
    let cases = [
        ("gamma_inverse", serde_json::json!({ "dependent": "ypos", "covariates": ["x1", "x2"], "factors": [{ "name": "g" }], "family": "gamma" })),
        ("gamma_log", serde_json::json!({ "dependent": "ypos", "covariates": ["x1", "x2"], "factors": [{ "name": "g" }], "family": "gamma", "link": "log" })),
        ("inverse_gaussian", serde_json::json!({ "dependent": "yig", "covariates": ["x1", "x2"], "family": "inverse_gaussian", "link": "log" })),
        ("inverse_gaussian_canonical", serde_json::json!({ "dependent": "yig", "covariates": ["x2"], "family": "inverse_gaussian" })),
        ("probit", serde_json::json!({ "dependent": "ybin", "covariates": ["x1", "x2"], "family": "binomial", "link": "probit" })),
        ("cloglog", serde_json::json!({ "dependent": "ybin", "covariates": ["x1", "x2"], "family": "binomial", "link": "cloglog" })),
        ("poisson_sqrt", serde_json::json!({ "dependent": "ycount", "covariates": ["x1", "x2"], "family": "poisson", "link": "sqrt" })),
        ("poisson_offset", serde_json::json!({ "dependent": "ycount", "covariates": ["x1", "x2"], "family": "poisson", "offset": "logt" })),
        ("gaussian_log", serde_json::json!({ "dependent": "ynum", "covariates": ["x1", "x2"], "family": "gaussian", "link": "log" })),
        ("gaussian", serde_json::json!({ "dependent": "ynum", "covariates": ["x1", "x2"], "factors": [{ "name": "g" }] })),
    ];
    for (name, spec) in cases {
        let b = glm::run(&ds, &serde_json::from_value(spec).unwrap()).unwrap();
        assert!(!matches!(b.status, prism_engine::result::Status::Failed { .. }), "{name}: {:?}", b.status);
        let want = &r[name];
        for (j, (bv, sv)) in want["b"].as_array().unwrap().iter().zip(want["se"].as_array().unwrap()).enumerate() {
            close(b.number(&format!("term.{j}.b")).unwrap(), bv.as_f64().unwrap(), &format!("{name} b{j}"));
            close(b.number(&format!("term.{j}.se")).unwrap(), sv.as_f64().unwrap(), &format!("{name} se{j}"));
        }
        for (mine, theirs) in [("deviance", "deviance"), ("null.deviance", "null_deviance"), ("aic", "aic"), ("dispersion", "dispersion"), ("df.residual", "df_residual")] {
            close(b.number(mine).unwrap(), want[theirs].as_f64().unwrap(), &format!("{name} {mine}"));
        }
    }
}

#[test]
fn an_outcome_outside_the_family_is_refused() {
    let (ds, _) = read_file(&reference_dir().join("glm_data.csv")).unwrap();
    let b = glm::run(&ds, &serde_json::from_value(serde_json::json!({ "dependent": "x1", "covariates": ["x2"], "family": "gamma" })).unwrap()).unwrap();
    assert!(matches!(&b.status, prism_engine::result::Status::Failed { reason } if reason.contains("above 0")));
}

#[test]
fn inverse_gaussian_fits_an_outcome_in_large_units() {
    // The same outcome in units 10,000 times smaller (dollars, not tens of thousands): under the log link the slopes and
    // their standard errors are R's, and the intercept moves by ln 10,000. From R's starting means the first step leaves
    // the family's range; the fit starts again from a gamma fit, as R's glm can be started.
    let (mut ds, _) = read_file(&reference_dir().join("glm_data.csv")).unwrap();
    let r: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(reference_dir().join("glm_data.csv").with_file_name("glm_reference.json")).unwrap()).unwrap();
    let col = ds.find("yig").unwrap();
    let big: Vec<Option<f64>> = match &ds.columns[col] {
        prism_engine::model::Column::Numeric(v) => v.iter().map(|x| x.map(|x| x * 1e4)).collect(),
        prism_engine::model::Column::Text(_) => panic!("yig is numeric"),
    };
    ds.add_variable("yig_big", prism_engine::model::Column::Numeric(big)).unwrap();
    let b = glm::run(&ds, &serde_json::from_value(serde_json::json!({ "dependent": "yig_big", "covariates": ["x1", "x2"], "family": "inverse_gaussian", "link": "log" })).unwrap()).unwrap();
    assert!(!matches!(b.status, prism_engine::result::Status::Failed { .. }), "{:?}", b.status);
    let want = &r["inverse_gaussian"];
    for (j, (bv, sv)) in want["b"].as_array().unwrap().iter().zip(want["se"].as_array().unwrap()).enumerate() {
        let shift = if j == 0 { 1e4f64.ln() } else { 0.0 };
        close(b.number(&format!("term.{j}.b")).unwrap(), bv.as_f64().unwrap() + shift, &format!("b{j}"));
        close(b.number(&format!("term.{j}.se")).unwrap(), sv.as_f64().unwrap(), &format!("se{j}"));
    }
}
