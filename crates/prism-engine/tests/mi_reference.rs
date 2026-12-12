//! Analyses with multiple imputation, checked against R's mice on the same completed datasets.
//!
//! The imputations are PrismStatistics's own (R's generator gives other draws), so each case's completed datasets are
//! written out as mice::complete(action = "long", include = TRUE) lays them out (reference/mi_<case>.csv), and
//! make_mi_reference.R reads them with mice::as.mids, fits each analysis with lm or glm, and pools with mice::pool and
//! mice::D1. The test checks the files are still what the engine makes, then compares every pooled number.
//!
//! After a change to the imputation: `PRISM_REWRITE=1 cargo test -p prism-engine --test mi_reference`, then
//! `Rscript make_mi_reference.R` in tests/reference, then the test again.

use prism_engine::analysis::mi_pool::{self, Spec};
use prism_engine::import::read_file;
use prism_engine::model::{Column, Dataset};

fn reference_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("reference")
}

/// birthwt with missing values, race as a code (1 white, 2 black, 3 other), as R's make_mi_reference.R expects.
fn data() -> Dataset {
    let (mut ds, _) = read_file(&reference_dir().join("birthwt_missing.csv")).unwrap();
    let race = ds.find("race").unwrap();
    let codes: Vec<Option<f64>> = match &ds.columns[race] {
        Column::Text(v) => v.iter().map(|s| s.as_deref().map(|s| match s {
            "white" => 1.0,
            "black" => 2.0,
            _ => 3.0,
        })).collect(),
        Column::Numeric(_) => panic!("race is text in the file"),
    };
    ds.add_variable("race_code", Column::Numeric(codes)).unwrap();
    ds
}

fn cases() -> Vec<(&'static str, serde_json::Value)> {
    vec![
        ("means", serde_json::json!({ "analysis": "descriptives", "variables": ["age", "lwt"], "auxiliary": ["bwt"] })),
        ("ttest", serde_json::json!({ "analysis": "ttest", "outcome": "bwt", "group": "smoke", "groups": [0, 1], "auxiliary": ["lwt", "age"] })),
        ("anova", serde_json::json!({ "analysis": "anova", "outcome": "lwt", "group": "race_code", "auxiliary": ["bwt", "age"] })),
        ("regression", serde_json::json!({ "analysis": "regression", "outcome": "bwt", "predictors": ["age", "lwt", "smoke"] })),
        ("logistic", serde_json::json!({ "analysis": "logistic", "outcome": "low", "predictors": ["age", "lwt", "smoke"] })),
    ]
}

fn close(a: f64, b: &serde_json::Value, tol: f64, what: &str) {
    let b = b.as_f64().unwrap_or_else(|| panic!("no reference for {what}"));
    assert!((a - b).abs() <= tol * b.abs().max(1.0), "{what}: {a} vs R {b}");
}

#[test]
fn pooled_results_match_mice_on_the_same_completed_datasets() {
    let ds = data();
    let rewrite = std::env::var("PRISM_REWRITE").is_ok();
    let r: serde_json::Value = if rewrite { serde_json::Value::Null } else { serde_json::from_str(&std::fs::read_to_string(reference_dir().join("mi_reference.json")).unwrap()).unwrap() };
    for (case, mut v) in cases() {
        v["imputations"] = serde_json::json!(5);
        v["iterations"] = serde_json::json!(5);
        v["seed"] = serde_json::json!(2027);
        let spec: Spec = serde_json::from_value(v).unwrap();
        // The completed datasets, as the analysis makes them.
        let names: Vec<String> = match case {
            "means" => vec!["age", "lwt", "bwt"],
            "ttest" => vec!["bwt", "smoke", "lwt", "age"],
            "anova" => vec!["lwt", "race_code", "bwt", "age"],
            _ => vec![if case == "logistic" { "low" } else { "bwt" }, "age", "lwt", "smoke"],
        }
        .into_iter()
        .map(String::from)
        .collect();
        let done = mi_pool::completed(&ds, &names, 5, 5, spec.method, 2027).unwrap();
        let csv = String::from_utf8(prism_engine::dataset_export::to_csv(&mi_pool::stacked(&done, case).unwrap(), false)).unwrap().replace("\r\n", "\n");
        let file = reference_dir().join(format!("mi_{case}.csv"));
        if rewrite {
            std::fs::write(&file, &csv).unwrap();
            continue;
        }
        assert_eq!(std::fs::read_to_string(&file).unwrap().replace("\r\n", "\n"), csv, "{case}: the completed datasets changed; see this file's header");
        let b = mi_pool::run(&ds, &spec).unwrap();
        let f = |k: &str| b.number(k).unwrap_or_else(|| panic!("{case}: no field {k}"));
        let rr = &r[case];
        for (key, row) in rr["terms"].as_object().unwrap() {
            for stat in ["b", "se", "df", "p", "lower", "upper", "fmi", "riv"] {
                close(f(&format!("{key}.{stat}")), &row[stat], 1e-7, &format!("{case} {key}.{stat}"));
            }
        }
        if case == "anova" {
            for stat in ["f", "df1", "df2", "p", "riv"] {
                close(f(&format!("d1.{stat}")), &rr["d1"][stat], 1e-7, &format!("anova D1 {stat}"));
            }
        }
    }
    assert!(!rewrite, "the reference files were written; now run make_mi_reference.R");
}

#[test]
fn variables_in_large_units_impute_as_well_as_small_ones() {
    // Pay in dollars beside ages and weights: the regressions behind each imputation must not fail on the scale.
    let mut ds = data();
    let bwt = ds.find("bwt").unwrap();
    let pay: Vec<Option<f64>> = match &ds.columns[bwt] {
        Column::Numeric(v) => v.iter().map(|x| x.map(|x| x * 1000.0)).collect(),
        Column::Text(_) => panic!("bwt is numeric"),
    };
    ds.add_variable("pay", Column::Numeric(pay)).unwrap();
    for method in ["pmm", "norm"] {
        let spec: Spec = serde_json::from_value(serde_json::json!({ "analysis": "descriptives", "variables": ["age", "pay"], "auxiliary": ["lwt"], "method": method, "imputations": 5, "iterations": 5, "seed": 2027 })).unwrap();
        let b = mi_pool::run(&ds, &spec).unwrap();
        assert!(b.is_ok(), "{method}: {:?}", b.status);
        // In thousands, the same draws give the same pooled mean, a thousandth the size.
        let small: Spec = serde_json::from_value(serde_json::json!({ "analysis": "descriptives", "variables": ["age", "bwt"], "auxiliary": ["lwt"], "method": method, "imputations": 5, "iterations": 5, "seed": 2027 })).unwrap();
        let s = mi_pool::run(&ds, &small).unwrap();
        use prism_engine::result::Cell;
        let mean = |b: &prism_engine::result::ResultBundle, k: &str| {
            let row = b.tables[0].rows.iter().find(|r| matches!(&r[0], Cell::Text { text } if text == k)).expect("a row for the variable");
            match row[1] { Cell::Number { value, .. } => value, _ => panic!("the estimate is a number") }
        };
        let (a, c) = (mean(&b, "pay"), mean(&s, "bwt"));
        assert!((a / 1000.0 - c).abs() < 1e-6 * c.abs(), "{method}: {a} vs {c}");
    }
}
