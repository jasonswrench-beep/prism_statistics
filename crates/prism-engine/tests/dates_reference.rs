//! Date variables from .sav, .dta and .sas7bdat files, against R's own values and haven's reading of the same files
//! (reference/make_dates.R): every value's number, its text, the summaries, and what Compute, Select Cases and Sort make
//! of them; and what saving, exporting and merging keep.

use std::path::PathBuf;

use prism_engine::analysis::descriptives::{self, Statistic};
use prism_engine::dates::DateKind::{self, Date, DateTime, Time};
use prism_engine::import::{read_bytes, read_file};
use prism_engine::model::{Column, Measure};
use prism_engine::{data_ops, dataset_export, health, reshape, transform, Dataset};
use serde_json::Value;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests").join("reference")
}

fn reference() -> Value {
    serde_json::from_str(&std::fs::read_to_string(dir().join("dates_reference.json")).unwrap()).unwrap()
}

fn nums(v: &Value) -> Vec<Option<f64>> {
    v.as_array().unwrap().iter().map(Value::as_f64).collect()
}

fn column(ds: &Dataset, name: &str) -> Vec<Option<f64>> {
    match &ds.columns[ds.find(name).unwrap()] {
        Column::Numeric(v) => v.clone(),
        Column::Text(_) => panic!("{name} is text"),
    }
}

fn sav() -> Dataset {
    read_file(&dir().join("dates.sav")).unwrap().0
}

#[test]
fn every_format_gives_rs_dates() {
    let want = reference();
    for (file, kinds) in [("dates.sav", &[("d", Date), ("t", DateTime), ("h", Time)][..]), ("dates.dta", &[("d", Date), ("t", DateTime)]), ("dates.sas7bdat", &[("d", Date), ("t", DateTime), ("h", Time)])] {
        let (ds, report) = read_file(&dir().join(file)).unwrap();
        assert_eq!(ds.variables.len(), kinds.len(), "{file}");
        for (name, kind) in kinds {
            let var = ds.variable(name).unwrap();
            assert_eq!((var.date, var.measure), (Some(*kind), Measure::Scale), "{file} {name}");
            let got = column(&ds, name);
            assert_eq!(got, nums(&want[file][name]), "{file} {name} as haven reads it");
            assert_eq!(got, nums(&want[name]), "{file} {name} as R holds it");
            for (x, t) in got.iter().zip(want[format!("{name}_text")].as_array().unwrap()) {
                if let Some(x) = x {
                    assert_eq!(Some(var.value_text(*x).as_str()), t.as_str(), "{file} {name}");
                }
            }
            assert!(report.notes.iter().any(|n| n.starts_with("Dates and times:") && n.contains(&format!("{name} ({})", kind.words()))), "{:?}", report.notes);
        }
    }
}

#[test]
fn summaries_formulas_filters_and_sorting_match_r() {
    let want = reference();
    let mut ds = sav();
    let spec = descriptives::Spec { variables: vec!["d".into()], statistics: vec![Statistic::Mean, Statistic::Median, Statistic::Min, Statistic::Max, Statistic::Sd, Statistic::Range], level: 0.95 };
    let b = descriptives::run(&ds, &spec).unwrap();
    let shown: Vec<String> = b.tables[0].rows[0].iter().filter_map(|c| if let prism_engine::result::Cell::Text { text } = c { Some(text.clone()) } else { None }).collect();
    for k in ["mean", "median", "min", "max"] {
        assert!(shown.contains(&want[k].as_str().unwrap().to_string()), "{k}: {shown:?}");
    }
    assert!((b.number("d.sd").unwrap() - want["sd"].as_f64().unwrap()).abs() < 1e-9 * 62_744.0);
    assert_eq!(b.number("d.range"), want["range"].as_f64());
    assert!(b.tables[0].footnotes.iter().any(|f| f.contains("d in days")), "{:?}", b.tables[0].footnotes);

    data_ops::compute(&mut ds, "diff", "d - date(\"2000-01-01\")", None, false, None).unwrap();
    assert_eq!(column(&ds, "diff"), nums(&want["diff"]));
    assert_eq!(ds.variable("diff").unwrap().date, None, "a difference is a number of days");
    data_ops::compute(&mut ds, "after", "d >= \"2024-02-29\"", None, false, None).unwrap();
    assert_eq!(column(&ds, "after"), nums(&want["after"]));
    assert!(data_ops::compute(&mut ds, "x", "d >= \"soon\"", None, false, None).unwrap_err().to_string().contains("2026-01-05"));

    let settings = prism_engine::subset::DataSettings { filter: Some("d >= '2024-02-29'".into()), ..Default::default() };
    let parts = prism_engine::subset::parts(&ds, &settings).unwrap();
    assert_eq!(parts[0].data.n_rows(), 4);
    assert_eq!(parts[0].data.variable("d").unwrap().date, Some(Date));

    let order: Vec<usize> = nums(&want["order"]).into_iter().map(|x| x.unwrap() as usize - 1).collect();
    let before = column(&ds, "d");
    let keys: Vec<transform::SortKey> = serde_json::from_value(serde_json::json!([{ "name": "d" }])).unwrap();
    transform::sort_cases(&mut ds, &keys).unwrap();
    assert_eq!(column(&ds, "d"), order.iter().map(|&i| before[i]).collect::<Vec<_>>());
}

#[test]
fn a_saved_dataset_keeps_dates_and_an_older_reader_sees_text() {
    let ds = sav();
    // What a project file holds: text columns, as PrismStatistics 0.2.2 wrote them, and the kind beside the variable.
    let json = serde_json::to_value(&ds).unwrap();
    assert_eq!(json["columns"][0]["type"], "text");
    assert_eq!(json["columns"][0]["values"][0], "2026-01-05");
    assert_eq!(json["columns"][1]["values"][0], "2026-01-05T14:30:05");
    assert_eq!(json["columns"][2]["values"][3], "27:46:40");
    assert_eq!(json["variables"][2]["date"], "time");
    let back: Dataset = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(back, ds, "dates, date-times and spans read back exactly");
    // Saved by a tool that drops the kind: still text, nothing lost.
    let mut dropped = json.clone();
    for v in dropped["variables"].as_array_mut().unwrap() {
        v.as_object_mut().unwrap().remove("date");
    }
    let back: Dataset = serde_json::from_value(dropped).unwrap();
    assert!(back.variables.iter().all(|v| v.date.is_none()));
    assert!(matches!(&back.columns[0], Column::Text(t) if t[0].as_deref() == Some("2026-01-05") && t[4].is_none()));
    // A cell changed elsewhere to something that isn't a date: the column stays text, with that cell kept.
    let mut changed = json;
    changed["columns"][0]["values"][1] = "unknown".into();
    let back: Dataset = serde_json::from_value(changed).unwrap();
    assert_eq!(back.variables[0].date, None);
    assert!(matches!(&back.columns[0], Column::Text(t) if t[1].as_deref() == Some("unknown")));
    // A dataset without dates is written as it always was.
    let mut plain = Dataset::new("p");
    plain.add_variable("x", Column::Numeric(vec![Some(1.0)])).unwrap();
    assert!(!serde_json::to_string(&plain).unwrap().contains("date"));
}

#[test]
fn exports_keep_dates() {
    let mut ds = sav();
    ds.variable_mut("d").unwrap().missing_values = vec![-1.0];
    for zsav in [false, true] {
        let name = if zsav { "out.zsav" } else { "out.sav" };
        let bytes = dataset_export::to_sav(&ds, zsav).unwrap();
        let (back, _) = read_bytes(name, "x", &bytes, None).unwrap();
        for n in ["d", "t", "h"] {
            assert_eq!(back.variable(n).unwrap().date, ds.variable(n).unwrap().date, "{n}");
            assert_eq!(column(&back, n), column(&ds, n), "{n}");
        }
        assert_eq!(back.variable("d").unwrap().missing_values, vec![-1.0], "a missing code of a date comes back as the same date");
        // PRISM_WRITE_DATES=<folder>: the files, to read in R.
        if let Ok(out) = std::env::var("PRISM_WRITE_DATES") {
            std::fs::write(PathBuf::from(out).join(name), &bytes).unwrap();
        }
    }
    let csv = String::from_utf8(dataset_export::to_csv(&ds, false)).unwrap();
    assert_eq!(csv.lines().nth(1), Some("2026-01-05,2026-01-05T14:30:05,14:30:05"));
    assert_eq!(csv.lines().nth(5), Some(",,"));
}

#[test]
fn changing_and_combining_dates() {
    let mut ds = sav();
    // Paste: a date as typed, and text that isn't one.
    let plan = health::paste(&mut ds, 0, "d", "2026/2/3\nsoon", true).unwrap();
    assert_eq!((plan.problems, column(&ds, "d")[0], column(&ds, "d")[1]), (1, Some(20_487.0), Some(-1.0)));
    assert!(plan.changes[1].problem.as_ref().unwrap().contains("not a date"));
    // Recode in place would leave a mix of dates and codes.
    let rules = [data_ops::Rule { from: data_ops::From::Else, to: data_ops::To::Value { value: 1.0 } }];
    assert!(data_ops::recode(&mut ds, &["d".into()], &rules, None, None).unwrap_err().to_string().contains("new variable"));
    data_ops::recode(&mut ds, &["d".into()], &rules, Some(&["d1".into()]), None).unwrap();
    assert_eq!(ds.variable("d1").unwrap().date, None);
    // Append: dates onto dates, but not onto plain numbers.
    let mut a = sav();
    reshape::append(&mut a, &sav(), None).unwrap();
    assert_eq!((a.n_rows(), a.variable("d").unwrap().date), (16, Some(Date)));
    let mut plain = Dataset::new("p");
    plain.add_variable("d", Column::Numeric(vec![Some(1.0)])).unwrap();
    let e = reshape::append(&mut a, &plain, None).unwrap_err().to_string();
    assert!(e.contains("dates in one file and numbers in the other"), "{e}");
    // Data Health doesn't take consecutive dates for an identifier, and shows its range as dates.
    let h = health::check(&sav());
    assert!(h.findings.iter().all(|f| f.kind != "identifier" && f.kind != "missing_codes"), "{:?}", h.findings);
    assert_eq!(h.variables[0].dates, Some(("1583-01-01".to_string(), "2099-12-31".to_string())));
    // Parts of a date variable need no word about how it is stored.
    let mut p = sav();
    let spec = transform::DatePartsSpec { variable: "t".into(), source: transform::DateSource::TextYmd, parts: vec![transform::DatePart::Year, transform::DatePart::Hour, transform::DatePart::Date] };
    transform::date_parts(&mut p, &spec).unwrap();
    assert_eq!((column(&p, "t_year")[1], column(&p, "t_hour")[1], column(&p, "t_date")[1]), (Some(1969.0), Some(23.0), Some(-1.0)));
    assert_eq!(p.variable("t_date").unwrap().date, Some(DateKind::Date));
}

#[test]
fn opening_a_file_measures_only_identifiers_as_nominal() {
    let mut csv = String::from("id,sex,rating,score,visits\n");
    for i in 0..40 {
        csv += &format!("{},{},{},{},{}\n", 1001 + i, i % 2, i % 5 + 1, 50.5 + i as f64, i % 4);
    }
    let (mut ds, report) = read_bytes("t.csv", "t", csv.as_bytes(), None).unwrap();
    let measures: Vec<Measure> = ds.variables.iter().map(|v| v.measure).collect();
    assert_eq!(measures, [Measure::Nominal, Measure::Scale, Measure::Scale, Measure::Scale, Measure::Scale]);
    assert_eq!(report.notes, ["Measured as nominal (identifiers): id.", "Measured as scale but holding only a few codes: sex, rating, visits. If they are categories or ratings, Data Health can set that."]);
    // Few codes: offered, never set.
    let h = health::check(&ds);
    let two = h.findings.iter().find(|f| f.kind == "two_codes").expect("the finding");
    assert_eq!(two.variables, ["sex"]);
    health::fix(&mut ds, two.fix.as_ref().unwrap(), true).unwrap();
    assert_eq!(ds.variable("sex").unwrap().measure, Measure::Nominal);
    // One finding per variable, offering ordinal or nominal.
    let few: Vec<&Vec<String>> = h.findings.iter().filter(|f| f.kind == "few_codes").map(|f| &f.variables).collect();
    assert_eq!(few, [&vec!["rating".to_string()], &vec!["visits".to_string()]]);
    let f = h.findings.iter().find(|f| f.kind == "few_codes").expect("the finding");
    let preview = health::fix(&mut ds, f.fix.as_ref().unwrap(), false).unwrap();
    assert!(preview.summary.contains("rating") && preview.summary.contains("ordinal"), "{}", preview.summary);
    assert_eq!(ds.variable("rating").unwrap().measure, Measure::Scale, "a preview changes nothing");
    health::fix(&mut ds, f.fix.as_ref().unwrap(), true).unwrap();
    assert_eq!(ds.variable("rating").unwrap().measure, Measure::Ordinal);
    // Two codes in a handful of cases says nothing yet.
    let (small, _) = read_bytes("s.csv", "s", b"g\n1\n2\n1\n", None).unwrap();
    assert!(small.variables[0].measure == Measure::Scale && health::check(&small).findings.iter().all(|f| f.kind != "two_codes"));
}
