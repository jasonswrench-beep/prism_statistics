//! The independent-samples t test against R (reference/ttest_reference.json, made by make_ttest_reference.R).
//!
//! The data include every kind of case the test must leave out: an empty grouping cell, a user-missing group code,
//! a third group, an empty score and a user-missing score. R gets the same exclusions written out by hand, so the test
//! checks the case handling as well as the numbers.

use std::path::PathBuf;

use prism_engine::analysis::ttest_independent::{run, Estimator, Spec};
use prism_engine::apa;
use prism_engine::import::read_file;
use prism_engine::model::ValueLabel;
use prism_engine::result::{DiagnosticState, Status};
use prism_engine::Dataset;

fn reference_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests").join("reference")
}

fn reference() -> serde_json::Value {
    let text = std::fs::read_to_string(reference_dir().join("ttest_reference.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn dataset() -> Dataset {
    let (mut ds, _) = read_file(&reference_dir().join("two_groups.csv")).unwrap();
    let site = ds.variable_mut("site").unwrap();
    site.label = "Site".into();
    site.value_labels = vec![
        ValueLabel { value: 1.0, label: "Urban".into() },
        ValueLabel { value: 2.0, label: "Rural".into() },
        ValueLabel { value: 3.0, label: "Online".into() },
    ];
    site.missing_values = vec![9.0];
    let stress = ds.variable_mut("stress").unwrap();
    stress.label = "stress score".into();
    stress.missing_values = vec![-99.0];
    ds
}

fn spec(estimator: Estimator, level: f64) -> Spec {
    Spec { equivalence: None, test_variables: vec!["stress".into()], grouping_variable: "site".into(), groups: (1.0, 2.0), estimator, level, alternative: Default::default(), bayes: Default::default(), prior_scale: Default::default() }
}

#[track_caller]
fn close(got: f64, want: &serde_json::Value, tol: f64) {
    let want = want.as_f64().unwrap();
    let err = (got - want).abs() / want.abs().max(1.0);
    assert!(err <= tol, "got {got}, R gives {want} (relative error {err:e})");
}

#[test]
fn welch_matches_r() {
    let r = reference();
    let out = run(&dataset(), &spec(Estimator::Welch, 0.95)).unwrap();
    assert_eq!(out.len(), 1);
    let b = &out[0];
    assert_eq!(b.status, Status::Ok);
    assert_eq!(b.cases.total as f64, r["n_total"].as_f64().unwrap());
    close(b.number("g1.n").unwrap(), &r["n1"], 0.0);
    close(b.number("g2.n").unwrap(), &r["n2"], 0.0);
    close(b.number("g1.mean").unwrap(), &r["mean1"], 1e-12);
    close(b.number("g1.sd").unwrap(), &r["sd1"], 1e-12);
    close(b.number("g2.mean").unwrap(), &r["mean2"], 1e-12);
    close(b.number("g2.sd").unwrap(), &r["sd2"], 1e-12);
    close(b.number("t").unwrap(), &r["welch_t"], 1e-10);
    close(b.number("df").unwrap(), &r["welch_df"], 1e-10);
    close(b.number("ci.lower").unwrap(), &r["welch_lo"], 1e-9);
    close(b.number("ci.upper").unwrap(), &r["welch_hi"], 1e-9);
    let p = b.number("p").unwrap();
    let rp = r["welch_p"].as_f64().unwrap();
    assert!((p - rp).abs() / rp < 1e-7, "p {p} vs R {rp}");
    close(b.number("d").unwrap(), &r["d"], 1e-10);
    close(b.number("g").unwrap(), &r["g"], 1e-10);
}

#[test]
fn student_at_90_percent_matches_r() {
    let r = reference();
    let b = &run(&dataset(), &spec(Estimator::Student, 0.90)).unwrap()[0];
    close(b.number("t").unwrap(), &r["student_t"], 1e-10);
    close(b.number("df").unwrap(), &r["student_df"], 0.0);
    close(b.number("ci.lower").unwrap(), &r["student90_lo"], 1e-9);
    close(b.number("ci.upper").unwrap(), &r["student90_hi"], 1e-9);
    let p = b.number("p").unwrap();
    let rp = r["student_p"].as_f64().unwrap();
    assert!((p - rp).abs() / rp < 1e-7, "p {p} vs R {rp}");
}

#[test]
fn every_excluded_case_has_one_reason() {
    let b = &run(&dataset(), &spec(Estimator::Welch, 0.95)).unwrap()[0];
    let excluded: usize = b.cases.excluded.iter().map(|e| e.count).sum();
    assert_eq!(b.cases.analyzed + excluded, b.cases.total);
    let reasons: Vec<&str> = b.cases.excluded.iter().map(|e| e.reason.as_str()).collect();
    for want in ["site empty", "site user-missing", "in neither compared group", "stress empty", "stress user-missing"] {
        assert!(reasons.contains(&want), "missing reason {want}: {reasons:?}");
    }
}

#[test]
fn yuen_counts_and_lists_left_out_cases_as_welch_does() {
    let welch = &run(&dataset(), &spec(Estimator::Welch, 0.95)).unwrap()[0];
    let ys = prism_engine::analysis::trimmed::YuenSpec { test_variables: vec!["stress".into()], grouping_variable: "site".into(), groups: (1.0, 2.0), trim: 0.2, level: 0.95 };
    let yuen = &prism_engine::analysis::trimmed::yuen(&dataset(), &ys).unwrap()[0];
    let list = |b: &prism_engine::result::ResultBundle| b.cases.excluded.iter().map(|e| (e.reason.clone(), e.count)).collect::<Vec<_>>();
    assert_eq!(list(yuen), list(welch));
    assert_eq!((yuen.cases.total, yuen.cases.analyzed), (welch.cases.total, welch.cases.analyzed));
}

#[test]
fn swapping_groups_flips_the_sign_only() {
    let a = &run(&dataset(), &spec(Estimator::Welch, 0.95)).unwrap()[0];
    let mut s = spec(Estimator::Welch, 0.95);
    s.groups = (2.0, 1.0);
    let b = &run(&dataset(), &s).unwrap()[0];
    assert!((a.number("t").unwrap() + b.number("t").unwrap()).abs() < 1e-12);
    assert!((a.number("p").unwrap() - b.number("p").unwrap()).abs() < 1e-15);
    assert_eq!(b.text("g1.label"), Some("Rural"));
}

#[test]
fn template_paragraph_reads_correctly() {
    let b = &run(&dataset(), &spec(Estimator::Welch, 0.95)).unwrap()[0];
    let text = prism_engine::templates::paragraph(b).unwrap();
    assert!(text.starts_with("An independent-samples *t* test (Welch's unequal-variances t test) compared stress score between the Urban and Rural groups."), "{text}");
    assert!(text.contains("Stress score was higher in the Urban group (*M* = 5.91, *SD* = 1.20) than in the Rural group (*M* = 5.03, *SD* = 1.62)"), "{text}");
    assert!(text.contains("*t*(205.23) = 4.54, *p* < .001"), "{text}");
    assert_eq!(text.matches("In total, 47 cases were excluded").count(), 1, "said once: {text}");
}

#[test]
fn too_few_cases_fails_without_numbers() {
    let mut ds = Dataset::new("tiny");
    ds.add_variable("g", prism_engine::Column::Numeric(vec![Some(1.0), Some(2.0), Some(2.0)])).unwrap();
    ds.add_variable("y", prism_engine::Column::Numeric(vec![Some(3.0), Some(4.0), Some(5.0)])).unwrap();
    let s = Spec { equivalence: None, test_variables: vec!["y".into()], grouping_variable: "g".into(), groups: (1.0, 2.0), estimator: Estimator::Welch, level: 0.95, alternative: Default::default(), bayes: Default::default(), prior_scale: Default::default() };
    let b = &run(&ds, &s).unwrap()[0];
    assert!(matches!(b.status, Status::Failed { .. }));
    assert!(b.number("t").is_none());
    assert!(apa::independent_t_paragraph(b).is_none());
}

#[test]
fn small_groups_are_flagged() {
    let mut ds = Dataset::new("small");
    let g: Vec<_> = (0..12).map(|i| Some(if i < 6 { 1.0 } else { 2.0 })).collect();
    let y: Vec<_> = (0..12).map(|i| Some(i as f64 * 1.3 % 5.0)).collect();
    ds.add_variable("g", prism_engine::Column::Numeric(g)).unwrap();
    ds.add_variable("y", prism_engine::Column::Numeric(y)).unwrap();
    let s = Spec { equivalence: None, test_variables: vec!["y".into()], grouping_variable: "g".into(), groups: (1.0, 2.0), estimator: Estimator::Welch, level: 0.95, alternative: Default::default(), bayes: Default::default(), prior_scale: Default::default() };
    let b = &run(&ds, &s).unwrap()[0];
    let size = b.diagnostics.iter().find(|d| d.id == "group_size").unwrap();
    assert_eq!(size.state, DiagnosticState::ReviewNeeded);
}

#[test]
fn equivalence_tost_matches_r() {
    // R: t.test(x, y, mu = bound, alternative = "greater" / "less"), and the 90% interval from conf.level = 0.90.
    let near = |got: f64, want: f64, tol: f64| assert!((got - want).abs() <= tol * want.abs().max(1e-300), "got {got}, R gives {want}");
    let mut s = spec(Estimator::Welch, 0.95);
    s.equivalence = Some((-1.5, 1.5));
    let b = &run(&dataset(), &s).unwrap()[0];
    near(b.number("tost.lower.t").unwrap(), 12.2733894204397, 1e-10);
    near(b.number("tost.upper.t").unwrap(), -3.19945575560607, 1e-10);
    near(b.number("tost.upper.p").unwrap(), 0.000797632407148629, 1e-7);
    near(b.number("tost.lower.p").unwrap(), 1.25430347683445e-26, 1e-5);
    near(b.number("tost.p").unwrap(), 0.000797632407148629, 1e-7);
    near(b.number("tost.df").unwrap(), 205.231638450739, 1e-10);
    near(b.number("tost.ci.lower").unwrap(), 0.559300124159485, 1e-9);
    near(b.number("tost.ci.upper").unwrap(), 1.20002730946883, 1e-9);
    assert_eq!(b.text("tost.equivalent"), Some("yes"));
    let para = prism_engine::templates::paragraph(b).unwrap();
    assert!(para.contains("equivalence test (two one-sided tests) against bounds of \u{2212}1.50 and 1.50 gave *t*(205.23) = \u{2212}3.20, *p* < .001, 90% CI [0.56, 1.20], so the difference was statistically equivalent"), "{para}");
    // Narrower bounds: the difference (0.88) is not shown to be inside ±1.
    s.equivalence = Some((-1.0, 1.0));
    let b = &run(&dataset(), &s).unwrap()[0];
    near(b.number("tost.p").unwrap(), 0.267759860168082, 1e-7);
    assert_eq!(b.text("tost.equivalent"), Some("no"));
    assert!(b.tables.iter().any(|t| t.id == "equivalence" && t.footnotes[1].contains("not shown")));
    // Student's test uses its own df.
    let mut s = spec(Estimator::Student, 0.95);
    s.equivalence = Some((-2.0, 2.0));
    let b = &run(&dataset(), &s).unwrap()[0];
    near(b.number("tost.lower.t").unwrap(), 14.5940010122547, 1e-10);
    near(b.number("tost.upper.p").unwrap(), 2.23975785204011e-08, 1e-6);
    // Bounds the wrong way round are refused.
    s.equivalence = Some((1.0, -1.0));
    assert!(run(&dataset(), &s).is_err());
}

#[test]
fn yuen_robust_d_matches_wrs2() {
    // WRS2::akp.effect(stress ~ site, tr = 0.2 and 0.1)$AKPeffect on the same cases.
    for (trim, want) in [(0.2, 0.476411826450097), (0.1, 0.559480433577343)] {
        let ys = prism_engine::analysis::trimmed::YuenSpec { test_variables: vec!["stress".into()], grouping_variable: "site".into(), groups: (1.0, 2.0), trim, level: 0.95 };
        let b = &prism_engine::analysis::trimmed::yuen(&dataset(), &ys).unwrap()[0];
        let got = b.number("akp").unwrap();
        assert!((got - want).abs() < 1e-8, "trim {trim}: got {got}, WRS2 gives {want}");
        assert!(b.diagnostics.iter().any(|d| d.id == "shape"));
    }
}
