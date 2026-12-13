//! The Chart Builder's computed charts against R (reference/graphs_reference.json, made by make_graphs_reference.R):
//! density curves as R's density() with its defaults, and correlation heatmaps as cor() with pairwise-complete cases.
//! Also: the chart a set of variables suggests, error bars, titles, and the tables behind the new kinds.

use std::path::PathBuf;

use prism_engine::analysis::graphs::{self, Spec};
use prism_engine::import::read_file;
use prism_engine::result::ResultBundle;
use prism_engine::Dataset;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests").join("reference")
}

fn r() -> serde_json::Map<String, serde_json::Value> {
    serde_json::from_str(&std::fs::read_to_string(dir().join("graphs_reference.json")).unwrap()).unwrap()
}

fn data(file: &str) -> Dataset {
    read_file(&dir().join(file)).unwrap().0
}

fn spec(v: serde_json::Value) -> Spec {
    serde_json::from_value(v).unwrap()
}

fn run(ds: &Dataset, v: serde_json::Value) -> Vec<ResultBundle> {
    graphs::run(ds, &spec(v)).unwrap()
}

#[test]
fn density_curves_match_r() {
    let r = r();
    let faithful = data("faithful.csv");
    let air = data("airquality.csv");
    let cases: [(&str, Vec<f64>); 4] = [
        ("eruptions", column(&faithful, "eruptions")),
        ("waiting", column(&faithful, "waiting")),
        ("ozone", column(&air, "Ozone")),
        ("small", vec![1.0, 2.0, 2.0, 3.0, 7.0]),
    ];
    for (p, v) in cases {
        let (points, bw) = graphs::density(&v).unwrap();
        let want = |k: &str| r[&format!("{p}.{k}")].as_f64().unwrap();
        assert!((bw - want("bw")).abs() <= 1e-12 * want("bw"), "{p} bandwidth {bw} vs {}", want("bw"));
        assert_eq!(points.len(), 512);
        let top = (0..512).map(|i| want(&format!("y.{i}"))).fold(0.0, f64::max);
        for (i, (x, y)) in points.iter().enumerate() {
            let (wx, wy) = (want(&format!("x.{i}")), want(&format!("y.{i}")));
            assert!((x - wx).abs() <= 1e-10 * wx.abs().max(1.0), "{p} x[{i}] {x} vs {wx}");
            // R's FFT leaves rounding of about 1e-17 times the peak; the direct sum doesn't.
            assert!((y - wy).abs() <= 1e-10 * top, "{p} y[{i}] {y} vs {wy}");
        }
    }
    // The chart: N, the bandwidth and the curve's table, with the missing values counted out.
    let b = &run(&air, serde_json::json!({ "kind": "density", "variables": ["Ozone"] }))[0];
    assert_eq!(b.number("n"), Some(116.0));
    assert!((b.number("bandwidth").unwrap() - r["ozone.bw"].as_f64().unwrap()).abs() < 1e-12);
    assert_eq!(b.cases.analyzed, 116);
    assert_eq!(b.tables[0].rows.len(), 33);
    assert!(b.charts[0].svg.contains("<polyline"));
}

fn column(ds: &Dataset, name: &str) -> Vec<f64> {
    match &ds.columns[ds.find(name).unwrap()] {
        prism_engine::Column::Numeric(v) => v.iter().flatten().copied().collect(),
        _ => panic!("{name} is not numeric"),
    }
}

#[test]
fn correlation_heatmaps_match_r() {
    let r = r();
    for (file, prefix, vars) in [("airquality.csv", "air", vec!["Ozone", "SolarR", "Wind", "Temp"]), ("holzinger_missing.csv", "hm", (1..=9).map(|i| ["x1", "x2", "x3", "x4", "x5", "x6", "x7", "x8", "x9"][i - 1]).collect())] {
        let ds = data(file);
        let b = &run(&ds, serde_json::json!({ "kind": "heatmap", "variables": vars }))[0];
        for a in &vars {
            for c in &vars {
                let (got, want) = (b.number(&format!("r.{a}.{c}")).unwrap(), r[&format!("{prefix}.r.{a}.{c}")].as_f64().unwrap());
                assert!((got - want).abs() < 1e-12, "{prefix} r({a}, {c}) {got} vs {want}");
            }
        }
        assert_eq!(b.tables[0].rows.len(), vars.len());
        // Every cell carries its r as text, so the shade is never the only sign of it.
        assert!(b.charts[0].svg.matches("<text").count() >= vars.len() * vars.len());
        assert!(prism_engine::svg_clean::clean(&b.charts[0].svg).is_some());
    }
}

#[test]
fn the_chart_is_suggested_from_the_variables() {
    let air = data("airquality.csv");
    let mut ds = data("iris.csv");
    let suggested = |ds: &Dataset, v: serde_json::Value| {
        let (s, why) = graphs::suggest(ds, &spec(v)).unwrap();
        (serde_json::to_value(s.kind).unwrap().as_str().unwrap().to_string(), why)
    };
    assert_eq!(suggested(&ds, serde_json::json!({ "kind": "auto", "variables": ["sepal_length"] })).0, "histogram");
    assert_eq!(suggested(&ds, serde_json::json!({ "kind": "auto", "variables": ["species"] })).0, "bar");
    let (k, why) = suggested(&ds, serde_json::json!({ "kind": "auto", "variables": ["sepal_length", "species"] }));
    assert_eq!(k, "boxplot");
    assert!(why.contains("box plot compares"), "{why}");
    assert_eq!(suggested(&ds, serde_json::json!({ "kind": "auto", "variables": ["sepal_length", "petal_length"] })).0, "scatter");
    assert_eq!(suggested(&air, serde_json::json!({ "kind": "auto", "variables": ["Ozone", "SolarR", "Wind"] })).0, "heatmap");
    // A number measured as nominal is a category.
    let fold = ds.find("fold").unwrap();
    ds.variables[fold].measure = prism_engine::Measure::Nominal;
    assert_eq!(suggested(&ds, serde_json::json!({ "kind": "auto", "variables": ["fold"] })).0, "bar");
    // A date and a number: a line chart of the mean over time.
    let (mut dated, _) = prism_engine::import::read_bytes("d.csv", "d", b"day,y\n2026-01-05,1\n2026-01-05,3\n2026-01-06,4\n2026-01-07,\n", None).unwrap();
    assert_eq!(suggested(&dated, serde_json::json!({ "kind": "auto", "variables": ["day", "y"] })).0, "line");
    let b = &run(&dated, serde_json::json!({ "kind": "auto", "variables": ["day", "y"] }))[0];
    assert!(b.method_note.starts_with("Suggested from the variables: day is a date"), "{}", b.method_note);
    assert_eq!(b.tables[0].rows.len(), 2, "the date with no value of y has no point");
    assert_eq!(b.tables[0].columns, ["day", "N", "Mean", "SD", "95% CI lower", "95% CI upper"]);
    // A mix with no suggestion says what would work.
    dated.variables[1].measure = prism_engine::Measure::Nominal;
    assert!(graphs::suggest(&dated, &spec(serde_json::json!({ "kind": "auto", "variables": ["day", "y"] }))).unwrap_err().to_string().contains("choose the kind of chart yourself"));
}

#[test]
fn error_bars_titles_and_tables() {
    let ds = data("iris.csv");
    let means = |error: &str| run(&ds, serde_json::json!({ "kind": "bar", "variables": ["species"], "bar_stat": "mean", "mean_of": "sepal_length", "error": error, "title": "Sepals", "y_label": "Mean length (cm)" })).remove(0);
    let ci = means("ci");
    let se = means("se");
    let sd = means("sd");
    let none = means("none");
    assert_eq!(ci.tables[0].columns[4], "95% CI lower");
    assert_eq!(se.tables[0].columns[4], "±1 SE lower");
    assert_eq!(sd.tables[0].columns[4], "±1 SD lower");
    assert_eq!(none.tables[0].columns.len(), 4);
    assert!(se.method_note.contains("one standard error") && sd.method_note.contains("one standard deviation") && ci.method_note.contains("95% confidence intervals"));
    // ±1 SD around the setosa mean 5.006 (SD 0.3525).
    let cell = |b: &ResultBundle, c: usize| serde_json::to_value(&b.tables[0].rows[0][c]).unwrap()["value"].as_f64().unwrap();
    assert!((cell(&sd, 4) - (5.006 - 0.352_489_7)).abs() < 1e-6);
    // A 0/1 mean gets Wilson's score interval: 9 of 10 is 0.9 with interval 0.5958 to 0.9821 (R's prop.test without
    // correction), not a t interval reaching past 1.
    let mut d = Dataset::new("yes");
    d.add_variable("g", prism_engine::Column::Numeric(vec![Some(1.0); 10])).unwrap();
    d.add_variable("y", prism_engine::Column::Numeric((0..10).map(|i| Some(if i == 0 { 0.0 } else { 1.0 })).collect())).unwrap();
    let w = run(&d, serde_json::json!({ "kind": "bar", "variables": ["g"], "bar_stat": "mean", "mean_of": "y", "error": "ci" })).remove(0);
    assert!((cell(&w, 4) - 0.595_850).abs() < 1e-5 && (cell(&w, 5) - 0.982_124).abs() < 1e-5, "{:?}", w.tables[0].rows[0]);
    assert_eq!(ci.charts[0].title, "Sepals");
    assert!(ci.charts[0].svg.contains("Mean length (cm)"));
    // A dot plot lists what it drew; a scatterplot lists its points.
    let dots = &run(&ds, serde_json::json!({ "kind": "strip", "variables": ["sepal_length"], "group": "species" }))[0];
    assert_eq!(dots.tables[0].rows.len(), 3);
    assert_eq!(dots.charts[0].svg.matches("<circle").count() > 30, true);
    let sc = &run(&ds, serde_json::json!({ "kind": "scatter", "variables": ["sepal_length", "petal_length"] }))[0];
    let points = sc.tables.iter().find(|t| t.id == "points").unwrap();
    assert_eq!(points.rows.len(), 150);
    assert_eq!(points.columns, ["sepal_length", "petal_length"]);
}

#[test]
fn a_line_of_means_keeps_to_the_observed_range_and_says_what_it_drew() {
    // Ratings from 0 to 10 with a group near the top: its interval passes 10, but the axis stops at 10 (PS-24).
    let mut d = Dataset::new("ln");
    let x = [1.0, 1.0, 1.0, 1.0, 2.0, 2.0, 2.0, 2.0];
    let y = [3.0, 5.0, 4.0, 6.0, 10.0, 8.0, 10.0, 9.0];
    d.add_variable("x", prism_engine::Column::Numeric(x.iter().map(|v| Some(*v)).collect())).unwrap();
    d.add_variable("y", prism_engine::Column::Numeric(y.iter().map(|v| Some(*v)).collect())).unwrap();
    let b = run(&d, serde_json::json!({ "kind": "line", "x": "x", "y": "y", "error": "ci", "title": "Ratings by wave" })).remove(0);
    let svg = &b.charts[0].svg;
    assert!(svg.contains(">10</text>") && !svg.contains(">12</text>") && !svg.contains(">11</text>"), "{svg}");
    assert!(b.charts[0].alt.starts_with("Ratings by wave. ") && b.charts[0].alt.contains("cut at the axis"), "{}", b.charts[0].alt);
    assert!(b.method_note.contains("the table gives them whole"));
    // A reference line's label has a halo, and the alt text says where the line is.
    let rl = run(&d, serde_json::json!({ "kind": "line", "x": "x", "y": "y", "appearance": { "lines": [{ "axis": "y", "value": 7, "label": "Target" }] } })).remove(0);
    assert!(rl.charts[0].svg.contains("paint-order=\"stroke\" stroke=\"#FFFFFF\" stroke-width=\"4\" stroke-linejoin=\"round\">Target</text>"));
    assert!(rl.charts[0].alt.contains("reference line marks 7 on the vertical axis (Target)"), "{}", rl.charts[0].alt);
}

#[test]
fn clustered_bars_count_and_average_each_cell() {
    // g has two categories, h two, y a value: counts, percentages within g, and means, cell by cell (PS-132).
    let mut d = Dataset::new("cl");
    let g = [1.0, 1.0, 1.0, 2.0, 2.0, 2.0, 2.0, 2.0];
    let h = [1.0, 1.0, 2.0, 1.0, 2.0, 2.0, 2.0, 2.0];
    let y = [2.0, 4.0, 9.0, 1.0, 3.0, 5.0, 7.0, 9.0];
    d.add_variable("g", prism_engine::Column::Numeric(g.iter().map(|v| Some(*v)).collect())).unwrap();
    d.add_variable("h", prism_engine::Column::Numeric(h.iter().map(|v| Some(*v)).collect())).unwrap();
    d.add_variable("y", prism_engine::Column::Numeric(y.iter().map(|v| Some(*v)).collect())).unwrap();
    let cells = |b: &ResultBundle, c: usize| -> Vec<f64> { b.tables.iter().find(|t| t.id == "cells").unwrap_or_else(|| panic!("{:?}", b.tables.iter().map(|t| &t.id).collect::<Vec<_>>())).rows.iter().map(|r| serde_json::to_value(&r[c]).unwrap()["value"].as_f64().unwrap_or_else(|| panic!("{:?}", r))).collect() };
    let counts = run(&d, serde_json::json!({ "kind": "bar", "variables": ["g"], "group": "h" })).remove(0);
    assert_eq!(cells(&counts, 3), [2.0, 1.0, 1.0, 4.0]);
    assert_eq!(counts.charts[0].svg.matches("data-s=").count(), 4);
    let pct = run(&d, serde_json::json!({ "kind": "bar", "variables": ["g"], "group": "h", "bar_stat": "percent" })).remove(0);
    let p = cells(&pct, 3);
    assert!((p[0] - 66.666_666).abs() < 1e-3 && (p[3] - 80.0).abs() < 1e-9, "{p:?}");
    let means = run(&d, serde_json::json!({ "kind": "bar", "variables": ["g"], "group": "h", "bar_stat": "mean", "mean_of": "y" })).remove(0);
    assert_eq!(cells(&means, 3), [3.0, 9.0, 1.0, 6.0]);
    assert!(means.charts[0].alt.contains("a bar for each category of h"), "{}", means.charts[0].alt);
    assert!(graphs::run(&d, &spec(serde_json::json!({ "kind": "bar", "variables": ["g"], "group": "g" }))).is_err());
}

#[test]
fn whole_numbers_over_a_short_range_get_a_bar_each() {
    // A 0 to 10 rating: eleven bars, centred on the values, and counts on whole-number ticks.
    let mut csv = String::from("jobsat\n");
    for i in 0..60 {
        csv += &format!("{}\n", [0, 1, 3, 5, 6, 7, 7, 8, 8, 8, 9, 10][i % 12]);
    }
    let (ds, _) = prism_engine::import::read_bytes("j.csv", "j", csv.as_bytes(), None).unwrap();
    let b = &run(&ds, serde_json::json!({ "kind": "histogram", "variables": ["jobsat"] }))[0];
    let t = b.tables.iter().find(|t| t.id == "bins").unwrap();
    assert_eq!(t.columns, ["Value", "Count"]);
    assert_eq!(t.rows.len(), 11, "one bar for each value from 0 to 10");
    assert_eq!(serde_json::to_value(&t.rows[8][1]).unwrap()["value"], 15, "the 8s alone");
    let svg = &b.charts[0].svg;
    for bad in [">2.5<", ">7.5<", ">12.5<"] {
        assert!(!svg.contains(bad), "a fractional count tick {bad}");
    }
}
