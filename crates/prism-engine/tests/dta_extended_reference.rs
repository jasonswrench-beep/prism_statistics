//! A .dta file with extended missing values (.a to .z) against R's haven (reference/make_dta_extended.R): every cell
//! haven reads as missing, plain or extended, arrives empty; the other values are the same; the opening message counts
//! the cells that held an extended code; and a value label on an extended code is left out, the others kept.

use prism_engine::import::read_file;
use prism_engine::model::Column;

#[test]
fn extended_missing_values_match_haven() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("reference");
    let (ds, report) = read_file(&dir.join("dta_extended.dta")).unwrap();
    let r: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join("dta_extended_reference.json")).unwrap()).unwrap();
    for name in ["score", "count", "rating"] {
        let Column::Numeric(v) = &ds.columns[ds.find(name).unwrap()] else { panic!("{name} is numeric") };
        let want: Vec<Option<f64>> = r["values"][name].as_array().unwrap().iter().map(|x| x.as_f64()).collect();
        assert_eq!(v, &want, "{name}");
    }
    let tagged = r["tagged"].as_u64().unwrap();
    assert!(report.notes.iter().any(|n| n.starts_with(&format!("{tagged} cells held a special missing code"))), "{:?}", report.notes);
    let rating = ds.variable("rating").unwrap();
    assert_eq!(rating.value_labels.iter().map(|l| (l.value, l.label.as_str())).collect::<Vec<_>>(), [(1.0, "Low"), (5.0, "High")]);
}
