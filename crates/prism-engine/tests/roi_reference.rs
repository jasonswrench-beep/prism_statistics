//! Level 5 of the training evaluation, return on investment, against figures worked out by hand on small data sets
//! (each one is in the comment above its numbers).

use prism_engine::analysis::kirkpatrick::{self, Credit, Pair, Roi, Spec};
use prism_engine::model::Column;
use prism_engine::{Dataset, ResultBundle};

fn col(ds: &mut Dataset, name: &str, v: &[Option<f64>]) {
    ds.add_variable(name, Column::Numeric(v.to_vec())).unwrap();
}

fn some(v: &[f64]) -> Vec<Option<f64>> {
    v.iter().map(|x| Some(*x)).collect()
}

/// Four participants' errors per month before and after; the fourth has no before.
fn four() -> Dataset {
    let mut ds = Dataset::new("roi");
    col(&mut ds, "errors_pre", &[Some(10.0), Some(8.0), Some(12.0), None]);
    col(&mut ds, "errors_post", &some(&[6.0, 8.0, 7.0, 5.0]));
    col(&mut ds, "share", &some(&[60.0, 100.0, 50.0, 80.0]));
    col(&mut ds, "confidence", &[Some(50.0), Some(80.0), Some(100.0), None]);
    ds
}

fn roi(credit: Credit) -> Roi {
    Roi { values: vec![-50.0], cost: Some(1000.0), cost_variable: None, credit, covers_months: 1.0, months: 12.0, currency: "$".into(), resamples: 2000, seed: 7 }
}

fn spec(r: Roi) -> Spec {
    Spec { results: vec![Pair { pre: "errors_pre".into(), post: "errors_post".into() }], roi: Some(r), level: 0.95, ..Default::default() }
}

fn near(b: &ResultBundle, key: &str, want: f64) {
    let got = b.number(key).unwrap_or_else(|| panic!("{key} missing"));
    assert!((got - want).abs() < 1e-9 * want.abs().max(1.0), "{key}: got {got}, want {want}");
}

#[test]
fn a_typed_share_gives_the_hand_worked_return() {
    // Changes −4, 0, −5 (the fourth has no before: no benefit). Each error is worth −$50, half the change is credited:
    // 0.5 × −50 × (−4 + 0 − 5) = $225 a month, × 12 months = $2,700 against $1,000: ratio 2.70, ROI 170%, payback
    // 1,000 / (2,700 / 12) = 4.444 months.
    let b = kirkpatrick::run(&four(), &spec(roi(Credit::Share { share: 0.5 }))).unwrap();
    near(&b, "roi.benefit", 2700.0);
    near(&b, "roi.cost", 1000.0);
    near(&b, "roi.net", 1700.0);
    near(&b, "roi.bcr", 2.7);
    near(&b, "roi.percent", 170.0);
    near(&b, "roi.payback.months", 1000.0 / 225.0);
    near(&b, "roi.with_data", 3.0);
    near(&b, "roi.participants", 4.0);
    let (lo, hi) = (b.number("roi.percent.ci.lower").unwrap(), b.number("roi.percent.ci.upper").unwrap());
    assert!(lo <= 170.0 && 170.0 <= hi, "[{lo}, {hi}]");
    let t = b.tables.iter().find(|t| t.id == "roi").unwrap();
    assert!(t.footnotes.iter().any(|f| f.contains("the other 1 counts as no benefit")), "{:?}", t.footnotes);
    let p = prism_engine::templates::paragraph(&b).unwrap();
    assert!(p.contains("The training was evaluated at Kirkpatrick level 4, with its return on investment."), "{p}");
    assert!(p.contains("Counting 12 months of benefit, the changes in the results were worth $2,700 against costs of $1,000, a benefit-cost ratio of 2.70 and a return on investment of 170% (95% CI ["), "{p}");
    assert!(p.contains("paying back in 4.4 months. These figures rest on values typed in rather than measured (−$50 for each unit more of errors_post), and a typed 50% of each change is credited to the training."), "{p}");
    assert!(p.contains("The participant without the results data was counted as no benefit."), "{p}");
}

#[test]
fn participants_estimates_times_confidence_are_credited() {
    // Credits 0.6 × 0.5 = .30, 1.0 × 0.8 = .80, 0.5 × 1.0 = .50: −50 × (.30 × −4 + .80 × 0 + .50 × −5) = $185 a month,
    // $2,220 a year; ROI (2,220 − 1,000) / 1,000 = 122%.
    let b = kirkpatrick::run(&four(), &spec(roi(Credit::Estimates { share: "share".into(), confidence: "confidence".into() }))).unwrap();
    near(&b, "roi.benefit", 2220.0);
    near(&b, "roi.percent", 122.0);
}

#[test]
fn a_comparison_group_takes_its_change_off_and_costs_add_up() {
    // Trained (group 1) changes −4, 0, −5; comparison (group 2) −1, 0, −1, mean −2/3. Credited: −10/3, 2/3, −13/3,
    // sum −7; × −50 = $350 a month, $4,200 a year. Costs 300 + 300 + 400 = $1,000: ratio 4.2, ROI 320%.
    let mut ds = Dataset::new("roi");
    col(&mut ds, "errors_pre", &some(&[10.0, 8.0, 12.0, 9.0, 11.0, 10.0]));
    col(&mut ds, "errors_post", &some(&[6.0, 8.0, 7.0, 8.0, 11.0, 9.0]));
    col(&mut ds, "group", &some(&[1.0, 1.0, 1.0, 2.0, 2.0, 2.0]));
    col(&mut ds, "cost", &[Some(300.0), Some(300.0), Some(400.0), None, None, None]);
    let r = Roi { cost: None, cost_variable: Some("cost".into()), ..roi(Credit::Comparison { group: "group".into(), trained: "1".into() }) };
    let b = kirkpatrick::run(&ds, &spec(r)).unwrap();
    near(&b, "roi.benefit", 4200.0);
    near(&b, "roi.cost", 1000.0);
    near(&b, "roi.bcr", 4.2);
    near(&b, "roi.percent", 320.0);
    near(&b, "roi.participants", 3.0);
}

#[test]
fn the_same_seed_gives_the_same_interval() {
    let a = kirkpatrick::run(&four(), &spec(roi(Credit::Share { share: 0.5 }))).unwrap();
    let b = kirkpatrick::run(&four(), &spec(roi(Credit::Share { share: 0.5 }))).unwrap();
    assert_eq!(a.number("roi.percent.ci.lower"), b.number("roi.percent.ci.lower"));
    assert_eq!(a.number("roi.percent.ci.upper"), b.number("roi.percent.ci.upper"));
}

#[test]
fn what_is_missing_is_refused_in_words() {
    let no_pairs = Spec { results: Vec::new(), results_items: vec!["errors_post".into()], ..spec(roi(Credit::Share { share: 0.5 })) };
    let e = kirkpatrick::run(&four(), &no_pairs).unwrap_err().to_string();
    assert!(e.contains("Level 4, Results: before and after"), "{e}");
    let two = Roi { values: vec![-50.0, 10.0], ..roi(Credit::Share { share: 0.5 }) };
    let e = kirkpatrick::run(&four(), &spec(two)).unwrap_err().to_string();
    assert!(e.contains("2 values for 1 pair"), "{e}");
    let none = Roi { cost: None, ..roi(Credit::Share { share: 0.5 }) };
    assert!(kirkpatrick::run(&four(), &spec(none)).unwrap_err().to_string().contains("Give the training's cost"));
    let over = roi(Credit::Share { share: 1.5 });
    assert!(kirkpatrick::run(&four(), &spec(over)).unwrap_err().to_string().contains("at most 100%"));
}

#[test]
fn money_is_grouped_by_thousands() {
    assert_eq!(kirkpatrick::money("$", 1234567.4), "$1,234,567");
    assert_eq!(kirkpatrick::money("$", -300.0), "\u{2212}$300");
    assert_eq!(kirkpatrick::money("€", 999.6), "€1,000");
}

#[test]
fn every_p_value_in_the_paragraph_keeps_its_symbol() {
    let b = kirkpatrick::run(&four(), &spec(roi(Credit::Share { share: 0.5 }))).unwrap();
    let text = prism_engine::templates::paragraph(&b).unwrap();
    let shown: String = prism_engine::export::runs(&text).iter().map(|r| if r.italic { format!("_{}_", r.text) } else { r.text.clone() }).collect();
    assert!(shown.contains("_t_(") && shown.contains("_p_ "), "{shown}");
    assert!(!shown.contains(", = ") && !shown.contains(", < "), "{shown}");
}

#[test]
fn single_measures_are_in_the_paragraph() {
    // Errors after the training only, with no before (PS-113): M = (6 + 8 + 7 + 5) / 4 = 6.50.
    let b = kirkpatrick::run(&four(), &Spec { results_items: vec!["errors_post".into()], level: 0.95, ..Default::default() }).unwrap();
    let text = prism_engine::templates::paragraph(&b).unwrap();
    assert!(text.contains("Measured after the training only, the results measure was errors_post (*M* = 6.50, *SD* = 1.29, *n* = 4)."), "{text}");
}
