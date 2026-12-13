//! The joint display against R (reference/joint_display_reference.json, made by make_joint_display_reference.R): each
//! theme's cases, share and excerpts, the outcome's means with and without it and Welch's interval for the difference
//! (as t.test), and the share of each group's cases with each theme. Also: the evidence names cases only by ID unless
//! names are asked for, and the source project is named when the case table's part gives it.

use std::path::PathBuf;

use prism_engine::analysis::joint_display::{run, Spec};
use prism_engine::import::read_file;
use prism_engine::Dataset;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests").join("reference")
}

fn data() -> Dataset {
    read_file(&dir().join("joint_cases.csv")).unwrap().0
}

fn spec(v: serde_json::Value) -> Spec {
    serde_json::from_value(v).unwrap()
}

#[test]
fn the_display_matches_r() {
    let r: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(dir().join("joint_display_reference.json")).unwrap()).unwrap();
    let b = run(&data(), &spec(serde_json::json!({ "outcome": "score", "group": "role" }))).unwrap();
    let mut n = 0;
    for (k, want) in r.iter().filter(|(k, _)| !k.starts_with('_')) {
        let want = want.as_f64().unwrap();
        let got = b.number(k).unwrap_or_else(|| panic!("no field {k}"));
        assert!((got - want).abs() <= 1e-9 * want.abs().max(1.0), "{k}: {got} vs R {want}");
        n += 1;
    }
    assert_eq!(n, 3 * (10 + 3));
    // Every code in the data, in order; the five cases without documents are left out and counted.
    assert_eq!(b.tables[0].rows.len(), 3);
    assert_eq!((b.cases.total, b.cases.analyzed), (60, 55));
    assert_eq!(b.tables[1].rows.len(), 3);
}

#[test]
fn evidence_is_case_ids_unless_names_are_asked_for() {
    let ds = data();
    let b = run(&ds, &spec(serde_json::json!({ "themes": ["code_12_present"] }))).unwrap();
    let evidence = b.text("evidence").unwrap();
    assert!(evidence.starts_with("code_12_present: ") && !evidence.contains('P'), "{evidence}");
    assert!(b.method_note.contains("doesn't name"), "{}", b.method_note);
    let b = run(&ds, &spec(serde_json::json!({ "themes": ["code_12_present"], "names": true, "source": { "name": "Caregiver interviews", "id": "9f2c4e7a0b1d4c3e8a6f5b2d1c0e9a8b", "exported": "2026-11-15T21:04:00Z", "codebook_version": 3, "sub_codes_counted": true } }))).unwrap();
    assert!(b.text("evidence").unwrap().contains("(P"), "{:?}", b.text("evidence"));
    assert!(b.method_note.contains("\"Caregiver interviews\" (id 9f2c4e7a0b1d4c3e8a6f5b2d1c0e9a8b, case table made 2026-11-15T21:04:00Z, codebook version 3)") && b.method_note.contains("or with one of its sub-codes"), "{}", b.method_note);
    assert!(b.tables[0].footnotes[0].contains("open that project in PrismQDA"));
    // Plain refusals.
    let err = |v: serde_json::Value| run(&ds, &spec(v)).unwrap_err().to_string();
    assert!(err(serde_json::json!({ "themes": ["score"] })).contains("isn't one of PrismQDA's code variables"));
    let mut plain = Dataset::new("x");
    plain.add_variable("y", prism_engine::Column::Numeric(vec![Some(1.0)])).unwrap();
    assert!(run(&plain, &spec(serde_json::json!({}))).unwrap_err().to_string().contains("no PrismQDA codes"));
}

#[test]
fn the_document_count_tells_a_case_outside_the_project_from_one_not_yet_transcribed() {
    // PSTAT-1 revision 1.4: `documents` is empty (after a merge) for a case that isn't in the PrismQDA project, 0 for one that
    // is but holds no document. The five cases without documents: two outside the project, three not yet transcribed.
    let mut ds = data();
    let codes = ds.columns[ds.find("code_4_present").unwrap()].clone();
    let mut outside = 0;
    let docs: Vec<Option<f64>> = match &codes {
        prism_engine::Column::Numeric(v) => v
            .iter()
            .map(|x| match x {
                Some(_) => Some(1.0),
                None if outside < 2 => {
                    outside += 1;
                    None
                }
                None => Some(0.0),
            })
            .collect(),
        _ => unreachable!(),
    };
    ds.add_variable("documents", prism_engine::Column::Numeric(docs)).unwrap();
    let b = run(&ds, &spec(serde_json::json!({ "outcome": "score" }))).unwrap();
    assert_eq!((b.cases.total, b.cases.analyzed), (60, 55));
    let reasons: Vec<(&str, usize)> = b.cases.excluded.iter().map(|e| (e.reason.as_str(), e.count)).collect();
    assert!(reasons.contains(&("not a case in the PrismQDA project (no row of its case table; for example, not interviewed)", 2)), "{reasons:?}");
    assert!(reasons.contains(&("a case in the PrismQDA project with no document yet (for example, not yet transcribed)", 3)), "{reasons:?}");
    // Without the count (a case table from before 1.4), one reason says it can't tell.
    let b = run(&data(), &spec(serde_json::json!({}))).unwrap();
    assert_eq!(b.cases.excluded.len(), 1);
    assert!(b.cases.excluded[0].reason.contains("doesn't say which"), "{:?}", b.cases.excluded);
    // Cases whose documents carry none of the codes stay in, and a footnote counts them.
    assert_eq!(b.number("none_coded"), Some(16.0));
    assert!(b.tables[0].footnotes.iter().any(|f| f.starts_with("16 cases hold documents but none of these codes")), "{:?}", b.tables[0].footnotes);
}
