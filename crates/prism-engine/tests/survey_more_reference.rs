//! Design effects, the weighted R², the overall Wald test and logistic survey regression (PS-166), checked against R's
//! survey package (reference/make_survey_more_reference.R).

use prism_engine::analysis::survey;
use prism_engine::import::read_file;

fn reference_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("reference")
}

fn close(a: f64, b: f64, tol: f64, what: &str) {
    assert!((a - b).abs() <= tol * b.abs().max(1.0), "{what}: {a}, R gives {b}");
}

fn r() -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(reference_dir().join("survey_more_reference.json")).unwrap()).unwrap()
}

fn first(v: &serde_json::Value) -> f64 {
    v.as_f64().or_else(|| v[0][0].as_f64()).or_else(|| v[0].as_f64()).unwrap()
}

#[test]
fn design_effects_match_svymean() {
    let r = r();
    let (cl, _) = read_file(&reference_dir().join("apiclus1_more.csv")).unwrap();
    let e = survey::estimates(&cl, &serde_json::from_value(serde_json::json!({ "variables": ["api00"], "weight": "pw", "cluster": "dnum" })).unwrap()).unwrap();
    close(e.number("est.1.deff").unwrap(), first(&r["deff_clus"]), 1e-9, "deff, cluster sample");
    let (st, _) = read_file(&reference_dir().join("apistrat.csv")).unwrap();
    let e = survey::estimates(&st, &serde_json::from_value(serde_json::json!({ "variables": ["api00"], "weight": "pw", "strata": "stype" })).unwrap()).unwrap();
    close(e.number("est.1.deff").unwrap(), first(&r["deff_strat"]), 1e-9, "deff, stratified sample");
}

#[test]
fn regression_fit_and_wald_test_match_svyglm() {
    let r = r();
    let (cl, _) = read_file(&reference_dir().join("apiclus1_more.csv")).unwrap();
    let g = survey::regression(&cl, &serde_json::from_value(serde_json::json!({ "dependent": "api00", "covariates": ["ell", "meals"], "weight": "pw", "cluster": "dnum" })).unwrap()).unwrap();
    close(g.number("r2").unwrap(), first(&r["r2"]), 1e-9, "R²");
    close(g.number("wald.F").unwrap(), first(&r["wald_F"]), 1e-8, "Wald F");
    close(g.number("wald.df2").unwrap(), first(&r["wald_ddf"]), 0.0, "Wald ddf");
    close(g.number("wald.p").unwrap(), first(&r["wald_p"]), 1e-6, "Wald p");
    let l = survey::regression(&cl, &serde_json::from_value(serde_json::json!({ "dependent": "yes", "covariates": ["ell", "meals"], "weight": "pw", "cluster": "dnum", "family": "logistic" })).unwrap()).unwrap();
    for (j, key) in ["b0", "term.1", "term.2"].iter().enumerate() {
        close(l.number(&format!("{key}.b")).unwrap(), r["logit_b"][j].as_f64().unwrap(), 1e-7, "logistic b");
        close(l.number(&format!("{key}.se")).unwrap(), r["logit_se"][j].as_f64().unwrap(), 1e-6, "logistic SE");
        close(l.number(&format!("{key}.p")).unwrap(), r["logit_p"][j].as_f64().unwrap(), 1e-5, "logistic p");
    }
    close(l.number("wald.F").unwrap(), first(&r["logit_wald_F"]), 1e-6, "logistic Wald F");
    assert!(l.number("r2").is_none());
    // More than 50 PSUs are fine (PS-166): each school its own cluster.
    let many = survey::estimates(&cl, &serde_json::from_value(serde_json::json!({ "variables": ["api00"], "weight": "pw", "cluster": "api00" })).unwrap()).unwrap();
    assert!(many.number("est.1.se").is_some(), "{:?}", many.status);
}
