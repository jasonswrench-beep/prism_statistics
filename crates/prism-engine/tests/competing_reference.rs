//! Competing risks against R's survival package (reference/make_competing_reference.R): the Aalen-Johansen cumulative
//! incidence by group (survfit with a multi-state status) and Fine-Gray regression (finegray, then coxph with the robust
//! variance clustered by case). Gray's test against reference/make_gray_reference.R: Gray (1988) written in R from the
//! paper, the log-rank test (survdiff) it must equal with no ties and no competing events, and cmprsk::cuminc, whose
//! variance at tied times differs from the paper's.

use prism_engine::analysis::competing::{cumulative_incidence, gray_test, run};
use prism_engine::import::read_file;
use prism_engine::model::Column;

fn dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("reference")
}

fn close(a: f64, b: f64, tol: f64, what: &str) {
    assert!((a - b).abs() <= tol * b.abs().max(1.0), "{what}: {a} vs R {b}");
}

#[test]
fn cumulative_incidence_and_fine_gray_match_survival() {
    let (ds, _) = read_file(&dir().join("competing_data.csv")).unwrap();
    let r: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir().join("competing_reference.json")).unwrap()).unwrap();
    let col = |n: &str| match &ds.columns[ds.find(n).unwrap()] {
        Column::Numeric(v) => v.iter().map(|x| x.unwrap()).collect::<Vec<f64>>(),
        _ => panic!(),
    };
    let (t, s, g) = (col("time"), col("status"), col("grp"));
    for (gi, want) in r["cif"].as_array().unwrap().iter().enumerate() {
        let obs: Vec<(f64, u8)> = (0..t.len()).filter(|&i| g[i] == (gi + 1) as f64).map(|i| (t[i], s[i] as u8)).collect();
        let ci = cumulative_incidence(&obs);
        for (k, at) in want["time"].as_array().unwrap().iter().enumerate() {
            let at = at.as_f64().unwrap();
            let c = ci.iter().take_while(|c| c.0 <= at).last().unwrap();
            close(c.4, want["event"][k].as_f64().unwrap(), 1e-10, &format!("group {} event at {at}", gi + 1));
            close(c.5, want["other"][k].as_f64().unwrap(), 1e-10, &format!("group {} other at {at}", gi + 1));
        }
    }
    let b = run(&ds, &serde_json::from_value(serde_json::json!({ "time": "time", "status": "status", "events": [1], "competing": [2], "group": "grp", "covariates": ["x1"], "factors": [{ "name": "grp" }] })).unwrap()).unwrap();
    for j in 0..2 {
        close(b.number(&format!("term.{}.b", j + 1)).unwrap(), r["b"][j].as_f64().unwrap(), 1e-7, &format!("b{j}"));
        close(b.number(&format!("term.{}.se", j + 1)).unwrap(), r["se"][j].as_f64().unwrap(), 1e-6, &format!("robust se{j}"));
        close(b.number(&format!("term.{}.se.naive", j + 1)).unwrap(), r["se_naive"][j].as_f64().unwrap(), 1e-6, &format!("se{j}"));
    }
    close(b.number("loglik").unwrap(), r["loglik"].as_f64().unwrap(), 1e-8, "log partial likelihood");
    // Chosen times with the event's interval (PS-164), against summary(survfit(Surv(time, factor(status)) ~ grp),
    // times = c(2, 5)): risk, incidence, infinitesimal-jackknife SE and the log-scale 95% limits, and the competing
    // event's incidence and SE.
    let t = run(&ds, &serde_json::from_value(serde_json::json!({ "time": "time", "status": "status", "events": [1], "competing": [2], "group": "grp", "times": [2, 5] })).unwrap()).unwrap();
    let want = [
        ("1", 1, 52.0, 0.217391304347826, 0.0496556731061009, 0.138935757949862, 0.340149864249515, 0.115942028985507, 0.0385421799621562),
        ("1", 2, 17.0, 0.353859142959385, 0.0583564098801039, 0.256126886339634, 0.488883829594948, 0.353378287707998, 0.0595670603298778),
        ("2", 1, 47.0, 0.333333333333333, 0.0523782800878924, 0.244977008352205, 0.453557302615787, 0.160493827160494, 0.0407848250955240),
        ("2", 2, 20.0, 0.455335603803037, 0.0564547995429638, 0.357104529955856, 0.580587740279591, 0.232277919682134, 0.0483208719097163),
    ];
    for (g, q, risk, e, se, lo, hi, c, cse) in want {
        let k = format!("cif.{g}.at.{q}");
        let v = |f: &str| t.number(&format!("{k}.{f}")).unwrap_or_else(|| panic!("no {k}.{f}"));
        close(v("risk"), risk, 0.0, &format!("{k} risk"));
        for (f, w) in [("event", e), ("event.se", se), ("event.lower", lo), ("event.upper", hi), ("competing", c), ("competing.se", cse)] {
            close(v(f), w, 1e-9, &format!("{k}.{f}"));
        }
    }
}

#[test]
fn grays_test_follows_the_paper_and_is_the_log_rank_test_without_ties_or_competing_events() {
    let r: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(dir().join("gray_reference.json")).unwrap()).unwrap();
    let want = |k: &str| r[k].as_f64().unwrap_or_else(|| panic!("no {k}"));
    let groups_of = |file: &str, by: &str| -> Vec<Vec<(f64, u8)>> {
        let (ds, _) = read_file(&dir().join(file)).unwrap();
        let col = |n: &str| match &ds.columns[ds.find(n).unwrap()] {
            Column::Numeric(v) => v.iter().map(|x| x.unwrap()).collect::<Vec<f64>>(),
            _ => panic!(),
        };
        let (t, s) = (col("time"), col("status"));
        let g: Vec<usize> = if by == "grp" { col("grp").iter().map(|&x| x as usize - 1).collect() } else { col("x1").iter().map(|&x| if x <= -0.43 { 0 } else if x <= 0.43 { 1 } else { 2 }).collect() };
        let k = g.iter().max().unwrap() + 1;
        (0..k).map(|j| (0..t.len()).filter(|&i| g[i] == j).map(|i| (t[i], s[i] as u8)).collect()).collect()
    };
    for by in ["grp", "third"] {
        let groups = groups_of("competing_data.csv", by);
        for cause in [1u8, 2] {
            let (stat, df, z) = gray_test(&groups, cause).unwrap();
            assert_eq!(df, groups.len() - 1);
            // The paper's test, as written independently in R.
            close(stat, want(&format!("gray.paper.{by}.{cause}.stat")), 1e-9, &format!("{by} cause {cause} statistic"));
            close(z[0], want(&format!("gray.paper.{by}.{cause}.z1")), 1e-9, &format!("{by} cause {cause} score"));
            // cmprsk: the same score, a variance estimated differently at tied times; within 12% on these data.
            let c = want(&format!("gray.cmprsk.{by}.{cause}.stat"));
            assert!((stat - c).abs() <= 0.12 * c, "{by} cause {cause}: {stat} vs cmprsk {c}");
        }
        // No ties and no competing events: the log-rank test (survival::survdiff).
        let untied: Vec<Vec<(f64, u8)>> = groups_of("gray_untied.csv", by);
        let (stat, _, _) = gray_test(&untied, 1).unwrap();
        close(stat, want(&format!("gray.logrank.{by}.stat")), 1e-9, &format!("{by} log-rank"));
    }
    // Through the analysis: the table and the fields.
    let (ds, _) = read_file(&dir().join("competing_data.csv")).unwrap();
    let b = run(&ds, &serde_json::from_value(serde_json::json!({ "time": "time", "status": "status", "events": [1], "competing": [2], "group": "grp" })).unwrap()).unwrap();
    close(b.number("gray.event.chisq").unwrap(), want("gray.paper.grp.1.stat"), 1e-9, "event chi-square");
    close(b.number("gray.event.p").unwrap(), want("gray.paper.grp.1.p"), 1e-7, "event p");
    close(b.number("gray.competing.chisq").unwrap(), want("gray.paper.grp.2.stat"), 1e-9, "competing chi-square");
    let t = b.tables.iter().find(|t| t.id == "gray").unwrap();
    assert_eq!(t.rows.len(), 2);
    assert!(t.footnotes[0].contains("cmprsk") && b.method_note.contains("Gray's (1988)"), "{}", b.method_note);
}
