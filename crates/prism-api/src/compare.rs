//! Output › Duplicate and Compare versions (SCR07): a result copied so its settings can be changed while the original
//! stays, and two versions of a result set side by side: what their settings and data were, how many cases each used,
//! and which numbers differ. A result can also be compared with a fresh run of its analysis on the data as they are now,
//! which shows what an out-of-date result would become.

use prism_engine::project::{Project, StoredResult};
use prism_engine::result::{Cell, ResultBundle, Table};
use serde_json::{json, Value};

use crate::Session;

/// Numbers closer than this (relative) count as the same: what a rerun on another machine may change in the last bits.
const SAME: f64 = 1e-9;

fn cell_text(c: &Cell) -> String {
    match c {
        Cell::Text { text } => text.clone(),
        Cell::Number { value, .. } | Cell::Bare { value, .. } | Cell::P { value } if !value.is_finite() => "—".into(),
        Cell::Number { value, decimals } => format!("{value:.*}", *decimals as usize),
        Cell::Bare { value, decimals } => format!("{value:.*}", *decimals as usize).replacen("0.", ".", 1),
        Cell::P { value } if *value < 0.001 => "< .001".into(),
        Cell::P { value } => format!("{value:.3}").trim_start_matches('0').to_string(),
        Cell::Count { value } => value.to_string(),
        Cell::Empty => String::new(),
    }
}

fn same_cell(a: &Cell, b: &Cell) -> bool {
    let close = |x: f64, y: f64| (x.is_nan() && y.is_nan()) || x == y || (x - y).abs() <= SAME * x.abs().max(y.abs());
    match (a, b) {
        (Cell::Number { value: x, .. }, Cell::Number { value: y, .. }) | (Cell::Bare { value: x, .. }, Cell::Bare { value: y, .. }) | (Cell::P { value: x }, Cell::P { value: y }) => close(*x, *y),
        _ => a == b,
    }
}

/// A row's label: its first cell's text, when it is text, else its position.
fn row_key(row: &[Cell], i: usize) -> String {
    match row.first() {
        Some(Cell::Text { text }) if !text.trim().is_empty() => text.clone(),
        _ => format!("row {}", i + 1),
    }
}

/// The differences between two tables of the same name: cells that changed (rows matched by label, columns by name),
/// and rows only one of them has.
fn keyed(t: &Table) -> Vec<(String, &Vec<Cell>)> {
    {
        let mut seen: Vec<String> = Vec::new();
        t.rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let mut k = row_key(r, i);
                // Rows with the same label (the second "Total") are told apart by their order.
                let n = seen.iter().filter(|s| **s == k).count();
                seen.push(k.clone());
                if n > 0 {
                    k = format!("{k} ({})", n + 1);
                }
                (k, r)
            })
            .collect()
    }
}

fn table_diff(a: &Table, b: &Table) -> Value {
    let (ra, rb) = (keyed(a), keyed(b));
    let mut changed = Vec::new();
    for (k, row_a) in &ra {
        let Some((_, row_b)) = rb.iter().find(|(kb, _)| kb == k) else { continue };
        for (j, col) in a.columns.iter().enumerate() {
            let Some(jb) = b.columns.iter().position(|c| c == col) else { continue };
            let (ca, cb) = (row_a.get(j).unwrap_or(&Cell::Empty), row_b.get(jb).unwrap_or(&Cell::Empty));
            if !same_cell(ca, cb) {
                changed.push(json!({ "row": k, "column": col, "a": cell_text(ca), "b": cell_text(cb) }));
            }
        }
    }
    let only = |x: &[(String, &Vec<Cell>)], y: &[(String, &Vec<Cell>)]| x.iter().filter(|(k, _)| !y.iter().any(|(kb, _)| kb == k)).map(|(k, _)| k.clone()).collect::<Vec<_>>();
    let cols_a: Vec<&String> = a.columns.iter().filter(|c| !b.columns.contains(c)).collect();
    let cols_b: Vec<&String> = b.columns.iter().filter(|c| !a.columns.contains(c)).collect();
    json!({
        "title": a.title,
        "changed": changed,
        "only_a": only(&ra, &rb),
        "only_b": only(&rb, &ra),
        "columns_only_a": cols_a,
        "columns_only_b": cols_b,
    })
}

/// The settings that differ, as key paths: "dependent", "options.level".
fn settings_diff(a: &Value, b: &Value) -> Vec<Value> {
    fn walk(path: &str, a: &Value, b: &Value, out: &mut Vec<Value>) {
        match (a, b) {
            (Value::Object(x), Value::Object(y)) => {
                let mut keys: Vec<&String> = x.keys().chain(y.keys()).collect();
                keys.sort();
                keys.dedup();
                for k in keys {
                    let p = if path.is_empty() { k.clone() } else { format!("{path}.{k}") };
                    walk(&p, x.get(k).unwrap_or(&Value::Null), y.get(k).unwrap_or(&Value::Null), out);
                }
            }
            _ if a != b => out.push(json!({ "setting": path, "a": shown(a), "b": shown(b) })),
            _ => {}
        }
    }
    fn shown(v: &Value) -> String {
        match v {
            Value::Null => "(not set)".into(),
            Value::String(s) => s.clone(),
            Value::Array(a) if a.iter().all(Value::is_string) => a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "),
            other => other.to_string(),
        }
    }
    let mut out = Vec::new();
    walk("", a, b, &mut out);
    out
}

/// Two versions of a result compared.
pub(crate) fn compare(a: &ResultBundle, b: &ResultBundle, args_a: &Value, args_b: &Value) -> Value {
    let mut tables = Vec::new();
    for (i, ta) in a.tables.iter().enumerate() {
        let tb = b.tables.iter().find(|t| t.id == ta.id).or_else(|| b.tables.get(i).filter(|t| t.title == ta.title));
        match tb {
            Some(tb) => {
                let d = table_diff(ta, tb);
                if d["changed"].as_array().is_some_and(|c| !c.is_empty()) || ["only_a", "only_b", "columns_only_a", "columns_only_b"].iter().any(|k| d[k].as_array().is_some_and(|x| !x.is_empty())) {
                    tables.push(d);
                }
            }
            None => tables.push(json!({ "title": ta.title, "missing": "b" })),
        }
    }
    for tb in b.tables.iter().filter(|tb| !a.tables.iter().any(|ta| ta.id == tb.id)) {
        tables.push(json!({ "title": tb.title, "missing": "a" }));
    }
    let settings = settings_diff(args_a, args_b);
    let cases = json!({ "a": { "analyzed": a.cases.analyzed, "total": a.cases.total }, "b": { "analyzed": b.cases.analyzed, "total": b.cases.total } });
    let status = |r: &ResultBundle| match &r.status {
        prism_engine::result::Status::Ok => "computed".to_string(),
        prism_engine::result::Status::Failed { reason } => format!("not computed: {reason}"),
    };
    let same = tables.is_empty() && a.cases.analyzed == b.cases.analyzed && a.cases.total == b.cases.total && a.status == b.status && a.method_version == b.method_version;
    json!({
        "same_numbers": same,
        "settings": settings,
        "cases": cases,
        "status": { "a": status(a), "b": status(b) },
        "method_version": { "a": a.method_version, "b": b.method_version },
        "tables": tables,
    })
}

/// Two fitted models of the same cases with a log-likelihood and a parameter count (IRT models, say): the likelihood-
/// ratio test of the one with fewer parameters against the other. It is valid only when the smaller model is the larger
/// one with some parameters fixed (the Rasch model within the 2PL), which the reader judges; the note says so.
fn likelihood_ratio(a: &ResultBundle, b: &ResultBundle) -> Option<Value> {
    let (la, lb) = (a.number("logl")?, b.number("logl")?);
    let (ka, kb) = (a.number("npar")?, b.number("npar")?);
    if !(a.is_ok() && b.is_ok()) || a.number("n")? != b.number("n")? || a.cases.analyzed != b.cases.analyzed || ka == kb {
        return None;
    }
    let ((ls, ks, small), (lbig, kbig)) = if ka < kb { ((la, ka, "a"), (lb, kb)) } else { ((lb, kb, "b"), (la, ka)) };
    let chi2 = (2.0 * (lbig - ls)).max(0.0);
    let df = kbig - ks;
    let p = prism_engine::dist::chisq_sf(chi2, df);
    Some(json!({
        "chi2": chi2, "df": df, "p": p, "smaller": small,
        "text": format!("Likelihood-ratio test of the model with fewer parameters: χ²({}) = {}, p {}. It holds only if that model is the other with some parameters fixed (the Rasch model within the 2PL, say) and both used the same cases.", prism_engine::apa::df(df), prism_engine::apa::num(chi2, 2), prism_engine::apa::p_clause(p)),
    }))
}

impl Session {
    /// The result and the settings that made it.
    fn result_and_args(&self, id: u32) -> Result<(&StoredResult, &Value, &str), String> {
        let p = self.project()?;
        let r = p.results.iter().find(|r| r.id == id).ok_or_else(|| format!("Result {id} is no longer in the output."))?;
        let op = p.operations.iter().find(|o| o.seq == r.operation).ok_or("The settings for this result are missing.")?;
        Ok((r, &op.args, &op.command))
    }

    /// Output › Duplicate: the result's analysis recorded again with the same settings, and its results copied as they
    /// are (not run again), so the copy matches the original until one of them is changed or run again.
    pub(crate) fn duplicate_result(&mut self, id: u32) -> Result<Value, String> {
        let p = self.project()?;
        let r = p.results.iter().find(|r| r.id == id).ok_or("That result is no longer in the output.")?;
        let op = p.operations.iter().find(|o| o.seq == r.operation).ok_or("The settings for this result are missing.")?.clone();
        if !crate::ANALYSES.contains(&op.command.as_str()) {
            return Err("Only an analysis's result can be duplicated.".into());
        }
        let originals: Vec<StoredResult> = p.results.iter().filter(|x| x.operation == op.seq).cloned().collect();
        let seq = self.record(&op.command, op.args.clone())?;
        let p = self.project_mut()?;
        let at = p.results.iter().rposition(|x| x.operation == op.seq).map_or(p.results.len(), |i| i + 1);
        let mut next = p.results.iter().map(|x| x.id).max().unwrap_or(0);
        let copies: Vec<StoredResult> = originals
            .into_iter()
            .map(|mut c| {
                next += 1;
                c.id = next;
                c.operation = seq;
                // The AI draft and checks belong to the original; the copy starts without them.
                c.ai = None;
                c.checked = None;
                c
            })
            .collect();
        let ids: Vec<u32> = copies.iter().map(|c| c.id).collect();
        p.results.splice(at..at, copies);
        Ok(json!({ "ids": ids, "results": self.outputs() }))
    }

    /// Output › Compare versions: two results, or one result and a fresh run of its analysis on the data as they are now.
    pub(crate) fn compare_results(&self, a: u32, b: Option<u32>) -> Result<Value, String> {
        let p: &Project = self.project()?;
        let (ra, args_a, cmd_a) = self.result_and_args(a)?;
        let (bundle_b, args_b, label_b, made_b): (ResultBundle, Value, String, Option<String>) = match b {
            Some(b) => {
                let (rb, args_b, cmd_b) = self.result_and_args(b)?;
                if rb.bundle.method_id != ra.bundle.method_id || cmd_a != cmd_b {
                    return Err("Only versions of the same analysis can be compared.".into());
                }
                (rb.bundle.clone(), args_b.clone(), format!("Result {b}"), crate::made_from(p, rb))
            }
            None => {
                let made = crate::run_command(&p.dataset, cmd_a, args_a)?;
                // The run that matches this result: the same position among its operation's results (a split file makes
                // one result per group).
                let k = p.results.iter().filter(|r| r.operation == ra.operation).position(|r| r.id == a).unwrap_or(0);
                let fresh = made.into_iter().nth(k).ok_or("Running the analysis again gave no result to compare.")?;
                (fresh, args_a.clone(), "A fresh run on the data as they are now".into(), Some("the data as they are now".into()))
            }
        };
        let mut out = compare(&ra.bundle, &bundle_b, args_a, &args_b);
        if let Some(lr) = likelihood_ratio(&ra.bundle, &bundle_b) {
            out["likelihood_ratio"] = lr;
        }
        out["a"] = json!({ "label": format!("Result {a}"), "title": ra.bundle.title, "made_from": crate::made_from(p, ra) });
        out["b"] = json!({ "label": label_b, "title": bundle_b.title, "made_from": made_b });
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Session;

    fn session() -> Session {
        let mut s = Session::new();
        s.handle("open_text", json!({ "name": "d.csv", "text": "g,y,z\n1,3,1\n1,4,2\n1,6,2\n2,5,3\n2,7,5\n2,9,4\n2,8,6\n" })).unwrap();
        s.handle("update_variable", json!({ "name": "g", "measure": "nominal" })).unwrap();
        s
    }

    #[test]
    fn a_duplicate_is_the_same_result_until_one_is_changed() {
        let mut s = session();
        let made = s.handle("ttest_independent", json!({ "test_variables": ["y"], "grouping_variable": "g", "groups": [1.0, 2.0] })).unwrap();
        let id = made[0]["id"].as_u64().unwrap() as u32;
        let d = s.handle("duplicate_result", json!({ "id": id })).unwrap();
        let copy = d["ids"][0].as_u64().unwrap() as u32;
        assert_ne!(copy, id);
        let c = s.handle("compare_results", json!({ "a": id, "b": copy })).unwrap();
        assert_eq!(c["same_numbers"], true, "{c}");
        assert!(c["settings"].as_array().unwrap().is_empty());
        // Undo takes the copy away.
        assert_eq!(s.project().unwrap().results.len(), 2);
        s.handle("undo", json!({})).unwrap();
        assert_eq!(s.project().unwrap().results.len(), 1);
    }

    #[test]
    fn two_versions_show_their_settings_and_the_numbers_that_differ() {
        let mut s = session();
        let a = s.handle("ttest_independent", json!({ "test_variables": ["y"], "grouping_variable": "g", "groups": [1.0, 2.0] })).unwrap()[0]["id"].as_u64().unwrap() as u32;
        let b = s.handle("ttest_independent", json!({ "test_variables": ["z"], "grouping_variable": "g", "groups": [1.0, 2.0] })).unwrap()[0]["id"].as_u64().unwrap() as u32;
        let c = s.handle("compare_results", json!({ "a": a, "b": b })).unwrap();
        assert_eq!(c["same_numbers"], false);
        assert!(c["settings"].as_array().unwrap().iter().any(|x| x["setting"] == "test_variables" && x["a"] == "y" && x["b"] == "z"), "{}", c["settings"]);
        assert!(c["tables"].as_array().unwrap().iter().any(|t| t["changed"].as_array().is_some_and(|x| !x.is_empty())), "{}", c["tables"]);
        // A different analysis can't be compared.
        let f = s.handle("frequencies", json!({ "variables": ["g"] })).unwrap()[0]["id"].as_u64().unwrap() as u32;
        assert!(s.handle("compare_results", json!({ "a": a, "b": f })).unwrap_err().contains("same analysis"));
    }

    #[test]
    fn an_out_of_date_result_is_compared_with_a_fresh_run() {
        let mut s = session();
        let a = s.handle("ttest_independent", json!({ "test_variables": ["y"], "grouping_variable": "g", "groups": [1.0, 2.0] })).unwrap()[0]["id"].as_u64().unwrap() as u32;
        let now = s.handle("compare_results", json!({ "a": a })).unwrap();
        assert_eq!(now["same_numbers"], true, "{now}");
        s.handle("set_cell", json!({ "row": 0, "name": "y", "value": "30" })).unwrap();
        let now = s.handle("compare_results", json!({ "a": a })).unwrap();
        assert_eq!(now["same_numbers"], false);
        assert_eq!(now["b"]["label"], "A fresh run on the data as they are now");
        assert!(now["a"]["made_from"].as_str().unwrap().contains("data version"), "{}", now["a"]);
    }
}
