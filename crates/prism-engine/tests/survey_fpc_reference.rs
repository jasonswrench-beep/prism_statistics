//! Survey designs sampled without replacement at the first stage (finite population correction), checked against R's
//! survey package (reference/make_survey_fpc_reference.R).

use prism_engine::analysis::survey;
use prism_engine::import::read_file;
use prism_engine::model::Column;

fn reference_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("reference")
}

fn val(v: &serde_json::Value) -> f64 {
    match v {
        serde_json::Value::Array(a) => val(&a[0]),
        other => other.as_f64().unwrap(),
    }
}

fn close(a: f64, b: &serde_json::Value, what: &str) {
    let b = val(b);
    assert!((a - b).abs() <= 1e-8 * b.abs().max(1.0), "{what}: {a} vs R {b}");
}

fn check(file: &str, design: serde_json::Value, r: &serde_json::Value, case: &str, fraction: bool) {
    let (mut ds, _) = read_file(&reference_dir().join(file)).unwrap();
    if fraction {
        // The same correction as a sampling fraction: 15 districts sampled of fpc.
        let i = ds.find("fpc").unwrap();
        let Column::Numeric(v) = &ds.columns[i] else { panic!() };
        let f: Vec<Option<f64>> = v.iter().map(|x| x.map(|n| 15.0 / n)).collect();
        ds.add_variable("fraction", Column::Numeric(f)).unwrap();
    }
    let mut e = design.clone();
    e["variables"] = serde_json::json!(["api00"]);
    let m = survey::estimates(&ds, &serde_json::from_value(e).unwrap()).unwrap();
    close(m.number("est.1.value").unwrap_or_else(|| panic!("{case}: fields {:?}", m.fields.keys().collect::<Vec<_>>())), &r["mean"], &format!("{case} mean"));
    let se_key = m.fields.keys().find(|k| k.ends_with(".se")).cloned().unwrap();
    close(m.number(&se_key).unwrap(), &r["mean_se"], &format!("{case} mean SE"));
    let mut t = design.clone();
    t["variables"] = serde_json::json!(["enroll"]);
    t["statistic"] = serde_json::json!("total");
    let tt = survey::estimates(&ds, &serde_json::from_value(t).unwrap()).unwrap();
    let se_key = tt.fields.keys().find(|k| k.ends_with(".se")).cloned().unwrap();
    close(tt.number(&se_key).unwrap(), &r["total_se"], &format!("{case} total SE"));
    let mut g = design;
    g["dependent"] = serde_json::json!("api00");
    g["covariates"] = serde_json::json!(["ell", "meals"]);
    let reg = survey::regression(&ds, &serde_json::from_value(g).unwrap()).unwrap();
    let ses: Vec<f64> = r["se"].as_array().unwrap().iter().map(val).collect();
    let mut se_keys: Vec<String> = reg.fields.keys().filter(|k| k.ends_with(".se")).cloned().collect();
    se_keys.sort();
    let mine: Vec<f64> = se_keys.iter().map(|k| reg.number(k).unwrap()).collect();
    for s in &ses {
        assert!(mine.iter().any(|m| (m - s).abs() <= 1e-8 * s.abs().max(1.0)), "{case}: regression SE {s} not among {mine:?}");
    }
}

#[test]
fn a_finite_population_correction_matches_svydesign() {
    let r: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(reference_dir().join("survey_fpc_reference.json")).unwrap()).unwrap();
    check("apistrat_fpc.csv", serde_json::json!({ "weight": "pw", "strata": "stype", "fpc": "fpc" }), &r["strat"], "stratified", false);
    check("apistrat_fpc.csv", serde_json::json!({ "weight": "pw", "strata": "stype" }), &r["strat_wr"], "stratified, with replacement", false);
    check("apiclus1_fpc.csv", serde_json::json!({ "weight": "pw", "cluster": "dnum", "fpc": "fpc" }), &r["clus"], "cluster", false);
    check("apiclus1_fpc.csv", serde_json::json!({ "weight": "pw", "cluster": "dnum", "fpc": "fraction" }), &r["clus_fraction"], "cluster, fraction", true);
}
