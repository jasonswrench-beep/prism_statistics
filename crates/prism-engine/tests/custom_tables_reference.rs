//! Custom Tables against R (reference/custom_tables_reference.json, made by make_custom_tables_reference.R): counts and
//! row, column and table percentages with nested and stacked rows and two column variables side by side, and N, mean,
//! SD, median, minimum, maximum and sum of numeric variables, with empty cells left out where each variable is used.

use std::path::PathBuf;

use prism_engine::analysis::custom_tables::{run, Spec};
use prism_engine::import::read_file;
use prism_engine::result::ResultBundle;
use prism_engine::Dataset;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests").join("reference")
}

fn data(file: &str) -> Dataset {
    read_file(&dir().join(file)).unwrap().0
}

fn table(ds: &Dataset, v: serde_json::Value) -> ResultBundle {
    run(ds, &serde_json::from_value::<Spec>(v).unwrap()).unwrap()
}

/// Every reference value under `prefix` against the result's field of the same key.
fn matches(b: &ResultBundle, prefix: &str) -> usize {
    let r: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(dir().join("custom_tables_reference.json")).unwrap()).unwrap();
    let mut n = 0;
    for (k, want) in r.iter().filter(|(k, _)| k.starts_with(&format!("{prefix}."))) {
        let key = &k[prefix.len() + 1..];
        let want = want.as_f64().unwrap();
        let got = b.number(key).unwrap_or_else(|| panic!("no field {key}"));
        assert!((got - want).abs() <= 1e-10 * want.abs().max(1.0), "{key}: {got} vs R {want}");
        n += 1;
    }
    n
}

#[test]
fn counts_and_percentages_match_r() {
    let hs = data("holzinger.csv");
    let all = ["count", "row_percent", "column_percent", "table_percent"];
    let b = table(&hs, serde_json::json!({ "rows": ["sex", "grade"], "nest": true, "columns": ["school"], "counts": all }));
    assert_eq!(matches(&b, "nest"), 43);
    // One table: sex, grade, statistic, the two schools and the total.
    assert_eq!(b.tables.len(), 1);
    assert_eq!(b.tables[0].columns, ["sex", "grade", "", "Grant-White", "Pasteur", "Total"]);
    // Four combinations and the total row, four statistics each.
    assert_eq!(b.tables[0].rows.len(), 5 * 4);
    // The case with no grade is left out and counted.
    assert_eq!((b.cases.total, b.cases.analyzed), (301, 300));
    let b = table(&hs, serde_json::json!({ "rows": ["grade"], "columns": ["school", "sex"], "counts": all }));
    assert!(matches(&b, "stack") > 30);
    assert_eq!(b.tables[0].columns[2..], ["school: Grant-White", "school: Pasteur", "sex: 1", "sex: 2", "Total"]);
}

#[test]
fn three_levels_of_nesting_and_layers_match_r() {
    let hs = data("holzinger.csv");
    let all = ["count", "row_percent", "column_percent", "table_percent"];
    let b = table(&hs, serde_json::json!({ "rows": ["sex", "grade", "ageyr"], "nest": true, "columns": ["school"], "counts": all }));
    assert!(matches(&b, "deep") > 100);
    assert_eq!(b.tables[0].columns[..4], ["sex", "grade", "ageyr", ""]);
    assert_eq!(b.tables[0].title, "ageyr within grade within sex");
    let b = table(&hs, serde_json::json!({ "rows": ["sex", "grade"], "nest": true, "columns": ["ageyr"], "layers": ["school"], "counts": all }));
    assert!(matches(&b, "layer") > 100);
    // A table for each school.
    assert_eq!(b.tables.len(), 2);
    assert!(b.tables[0].title.ends_with("school = Grant-White") && b.tables[1].title.ends_with("school = Pasteur"), "{}", b.tables[0].title);
    let s = table(&hs, serde_json::json!({ "rows": ["sex"], "layers": ["school"], "scale": ["x1"], "stats": ["n", "mean", "sd", "median", "min", "max", "sum"] }));
    assert!(matches(&s, "layerscale") > 10);
}

#[test]
fn summaries_of_numeric_variables_match_r() {
    let hs = data("holzinger.csv");
    let stats = ["n", "mean", "sd", "median", "min", "max", "sum"];
    let b = table(&hs, serde_json::json!({ "rows": ["sex"], "columns": ["school"], "scale": ["x1", "x4"], "stats": stats }));
    assert!(matches(&b, "scale") > 100);
    // Each row category (and the total) lists every statistic of each variable.
    assert_eq!(b.tables[0].rows.len(), 3 * 2 * 7);
    // A column variable with a missing value (grade): the total is the sum of its columns, so row percentages agree
    // with it (PS-38).
    let all = ["count", "row_percent", "column_percent", "table_percent"];
    let g = table(&hs, serde_json::json!({ "rows": ["sex"], "columns": ["grade"], "counts": all }));
    assert!(matches(&g, "gmiss") > 15);
    let g = table(&hs, serde_json::json!({ "rows": ["sex"], "columns": ["grade"], "scale": ["x1"], "stats": stats }));
    assert!(matches(&g, "gscale") > 40);
    let air = data("airquality.csv");
    let b = table(&air, serde_json::json!({ "rows": ["Month"], "scale": ["Ozone", "SolarR"], "stats": stats }));
    assert!(matches(&b, "air") > 60);
    // Without column variables the statistics run across: Month, then Ozone's seven and SolarR's seven (PS-38).
    assert_eq!(b.tables[0].columns.len(), 1 + 2 * 7);
    assert_eq!(b.tables[0].columns[1], "Ozone: N");
    assert_eq!(b.tables[0].rows.len(), 5 + 1);
    // Cases missing both variables are counted out once.
    let both = 2; // rows 5 and 27 of airquality have neither
    assert_eq!(b.cases.analyzed, 153 - both);
}

#[test]
fn plain_refusals() {
    let hs = data("holzinger.csv");
    let err = |v: serde_json::Value| run(&hs, &serde_json::from_value::<Spec>(v).unwrap()).unwrap_err().to_string();
    assert!(err(serde_json::json!({ "rows": [] })).contains("at least one row variable"));
    assert!(err(serde_json::json!({ "rows": ["sex"], "nest": true })).contains("two to six"));
    assert!(err(serde_json::json!({ "rows": ["sex"], "layers": ["sex"] })).contains("layer variable can't"));
    assert!(err(serde_json::json!({ "rows": ["sex"], "counts": [] })).contains("at least one statistic"));
    assert!(err(serde_json::json!({ "rows": ["sex"], "scale": ["sex"] })).contains("both a category"));
}
