//! The ratings an agreement analysis compares, in the form Prism Reliability reads (its request, format 1), so that program
//! can open them. The cases are the ones the analysis itself would use, under Select Cases and Weight Cases.

use std::collections::BTreeMap;

use prism_engine::model::{Dataset, NumericCell, Variable};
use prism_engine::subset::{used_rows, DataSettings};
use serde_json::{json, Value};

/// The version of the form, which Prism Reliability checks.
const FORMAT: u32 = 1;

/// What Prism Reliability is given for `command` (kappa, fleiss, kripp or icc) with its arguments. Nominal and ordinal ratings
/// go as their value labels, the ordinal ones with their order; interval and ratio ratings go as numbers.
pub fn request(ds: &Dataset, settings: &DataSettings, command: &str, args: &Value) -> Result<Value, String> {
    let names: Vec<&str> = if command == "kappa" { vec![&args["rater1"], &args["rater2"]] } else { args["raters"].as_array().map(|a| a.iter().collect()).unwrap_or_default() }.into_iter().filter_map(Value::as_str).collect();
    if names.len() < 2 {
        return Err("Choose at least two raters.".into());
    }
    let measurement = match command {
        "kappa" if matches!(args["weights"].as_str(), Some("linear" | "quadratic")) => "ordinal",
        "kappa" | "fleiss" => "nominal",
        "kripp" => args["metric"].as_str().unwrap_or("nominal"),
        "icc" => "interval",
        other => return Err(format!("{other} has no ratings to open in Prism Reliability.")),
    };
    let raters = names.iter().map(|n| ds.variable(n)).collect::<Result<Vec<&Variable>, _>>().map_err(|e| e.to_string())?;
    let cells = names.iter().map(|n| ds.numeric_cells(n)).collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
    let value = |rater: usize, row: usize| match cells[rater][row] {
        NumericCell::Value(v) => Some(v),
        _ => None,
    };
    let mut rows = used_rows(ds, settings).map_err(|e| e.to_string())?;
    if command == "kappa" {
        // A case only one of two raters rated says nothing about agreement, and its code would add a step to the weights.
        rows.retain(|&r| (0..2).all(|k| value(k, r).is_some()));
    }

    let mut out = json!({ "format": FORMAT, "sent_by": "PrismStatistics", "measurement": measurement, "coders": distinct(raters.iter().map(|v| v.display_name().trim().to_string()).collect(), &names) });
    let as_labels = matches!(measurement, "nominal" | "ordinal");
    let mut codes: Vec<f64> = if as_labels { rows.iter().flat_map(|&r| (0..raters.len()).filter_map(move |k| value(k, r))).collect() } else { Vec::new() };
    codes.sort_by(f64::total_cmp);
    codes.dedup();
    // A code's label comes from the first rater whose variable gives it one.
    let labels = codes.iter().map(|&c| raters.iter().filter_map(|v| v.value_label(c)).map(str::trim).find(|l| !l.is_empty()).map_or_else(|| raters[0].number_text(c), String::from)).collect();
    let numbers: Vec<String> = codes.iter().map(|&c| raters[0].number_text(c)).collect();
    let labels = distinct(labels, &numbers.iter().map(String::as_str).collect::<Vec<_>>());
    if measurement == "ordinal" {
        out["categories"] = json!(labels);
    }
    let rating = |v: f64| if as_labels { json!(labels[codes.partition_point(|c| *c < v)]) } else { json!(v) };

    // A weighted case is there as many times as its weight.
    let mut times: BTreeMap<usize, usize> = BTreeMap::new();
    let units: Vec<Value> = rows
        .iter()
        .map(|&r| {
            let n = times.entry(r).or_default();
            *n += 1;
            let id = if *n == 1 { format!("Case {}", r + 1) } else { format!("Case {} ({n})", r + 1) };
            json!({ "id": id, "ratings": (0..raters.len()).map(|k| value(k, r).map(rating)).collect::<Vec<_>>() })
        })
        .collect();
    if units.is_empty() {
        return Err("No selected case has ratings to compare.".into());
    }
    out["units"] = json!(units);
    Ok(out)
}

/// The texts, each that more than one entry shares followed by that entry's own name.
fn distinct(texts: Vec<String>, own: &[&str]) -> Vec<String> {
    texts.iter().zip(own).map(|(t, o)| if texts.iter().filter(|x| *x == t).count() > 1 && t != o { format!("{t} ({o})") } else { t.clone() }).collect()
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Value};

    use crate::Session;

    fn session() -> Session {
        let mut s = Session::new();
        s.handle("open_text", json!({ "name": "r.csv", "text": "a,b,c,w,sex\n1,2,1,1,1\n3,3,,2,2\n2,2,2,1,1\n,1,1,1,2\n9,1,3,1,1\n" })).unwrap();
        s
    }

    fn data(s: &mut Session, command: &str, args: Value) -> Result<Value, String> {
        s.handle("reliability_data", json!({ "command": command, "args": args }))
    }

    #[test]
    fn each_analysis_sends_its_raters_at_its_level_of_measurement() {
        let mut s = session();
        let two = |w: &str| json!({ "rater1": "a", "rater2": "b", "weights": w });
        let d = data(&mut s, "kappa", two("none")).unwrap();
        assert_eq!((&d["format"], &d["sent_by"], &d["measurement"], &d["coders"]), (&json!(1), &json!("PrismStatistics"), &json!("nominal"), &json!(["a", "b"])));
        // The case only b rated isn't there.
        assert_eq!(d["units"].as_array().unwrap().iter().map(|u| u["id"].as_str().unwrap()).collect::<Vec<_>>(), ["Case 1", "Case 2", "Case 3", "Case 5"]);
        assert_eq!(d["units"][0]["ratings"], json!(["1", "2"]));
        let d = data(&mut s, "kappa", two("linear")).unwrap();
        assert_eq!((&d["measurement"], &d["categories"]), (&json!("ordinal"), &json!(["1", "2", "3", "9"])));
        let three = json!({ "raters": ["a", "b", "c"], "metric": "ratio" });
        assert_eq!(data(&mut s, "fleiss", three.clone()).unwrap()["measurement"], "nominal");
        assert_eq!(data(&mut s, "icc", three.clone()).unwrap()["measurement"], "interval");
        let d = data(&mut s, "kripp", three).unwrap();
        assert_eq!((&d["measurement"], &d["units"][1]["ratings"], &d["units"][3]["ratings"]), (&json!("ratio"), &json!([3.0, 3.0, null]), &json!([null, 1.0, 1.0])));
        assert!(data(&mut s, "ttest_paired", json!({ "raters": ["a", "b"] })).is_err());
        assert!(data(&mut s, "fleiss", json!({ "raters": ["a"] })).is_err());
        assert!(data(&mut s, "fleiss", json!({ "raters": ["a", "nobody"] })).is_err());
    }

    #[test]
    fn selection_weights_labels_and_missing_codes_are_applied() {
        let mut s = session();
        let p = s.project.as_mut().unwrap();
        let label = |value: f64, label: &str| prism_engine::model::ValueLabel { value, label: label.into() };
        let a = p.dataset.variable_mut("a").unwrap();
        a.missing_values = vec![9.0];
        a.value_labels = vec![label(1.0, "Low"), label(2.0, "High"), label(3.0, "High")];
        a.label = "Rater".into();
        p.dataset.variable_mut("b").unwrap().label = "Rater".into();
        s.handle("set_data_settings", json!({ "filter": "sex == 2 | b == 2", "weight": "w", "split": "sex" })).unwrap();
        let d = data(&mut s, "kripp", json!({ "raters": ["a", "b", "c"], "metric": "ordinal" })).unwrap();
        assert_eq!(d["coders"], json!(["Rater (a)", "Rater (b)", "c"]));
        assert_eq!(d["categories"], json!(["Low", "High (2)", "High (3)"]), "in the order of the codes");
        assert_eq!(
            d["units"],
            json!([
                { "id": "Case 1", "ratings": ["Low", "High (2)", "Low"] },
                { "id": "Case 2", "ratings": ["High (3)", "High (3)", null] },
                { "id": "Case 2 (2)", "ratings": ["High (3)", "High (3)", null] },
                { "id": "Case 3", "ratings": ["High (2)", "High (2)", "High (2)"] },
                { "id": "Case 4", "ratings": [null, "Low", "Low"] },
            ])
        );
        s.handle("set_data_settings", json!({})).unwrap();
        let d = data(&mut s, "kappa", json!({ "rater1": "a", "rater2": "b" })).unwrap();
        assert_eq!(d["units"].as_array().unwrap().len(), 3, "a missing code is no rating");
    }
}
