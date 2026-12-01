//! Linked selection across charts (CHART-04, T7-10): cases brushed in one scatterplot (a rectangle of its two
//! variables' values) are emphasized in every other chart of the output that can show them, as long as the selection
//! lasts. The selection is a condition on the data ("x between a and b, and y between c and d"), so it can become a
//! variable (Compute Variable) or the cases selected (Select Cases), both recorded as any other step; the selection
//! itself is a view and isn't saved.

use serde::Deserialize;
use serde_json::{json, Value};

use crate::{parse, Session};

#[derive(Debug, Clone)]
pub(crate) struct Selection {
    /// The result brushed.
    pub source: u32,
    pub mask: Vec<bool>,
    /// The condition, in the formula language.
    pub condition: String,
}

/// A number written so the formula reads it back exactly.
fn lit(v: f64) -> String {
    let s = format!("{v}");
    if s.contains('e') { format!("{v:.17e}") } else { s }
}

impl Session {
    pub(crate) fn linked_command(&mut self, command: &str, args: Value) -> Result<Value, String> {
        match command {
            "brush" => {
                #[derive(Deserialize)]
                struct A {
                    id: u32,
                    x: [f64; 2],
                    y: [f64; 2],
                }
                let a: A = parse(args)?;
                let p = self.project()?;
                let r = p.results.iter().find(|r| r.id == a.id).ok_or("That result is no longer in the output.")?;
                let op = p.operations.iter().find(|o| o.seq == r.operation).ok_or("That result's settings aren't in the record.")?;
                if op.command != "chart" {
                    return Err("Only a scatterplot can be brushed.".into());
                }
                let spec: prism_engine::analysis::graphs::Spec = parse(op.args.clone())?;
                let rs = prism_engine::analysis::graphs::resolve(&p.dataset, &spec).map_err(|e| e.to_string())?;
                let (Some(xn), Some(yn)) = (rs.x.clone(), rs.y.clone()) else { return Err("Only a scatterplot can be brushed.".into()) };
                if rs.kind != prism_engine::analysis::graphs::Kind::Scatter {
                    return Err("Only a scatterplot can be brushed.".into());
                }
                let xs = prism_engine::analysis::common::numeric(&p.dataset, &xn).map_err(|e| e.to_string())?;
                let ys = prism_engine::analysis::common::numeric(&p.dataset, &yn).map_err(|e| e.to_string())?;
                let (x0, x1) = (a.x[0].min(a.x[1]), a.x[0].max(a.x[1]));
                let (y0, y1) = (a.y[0].min(a.y[1]), a.y[0].max(a.y[1]));
                let mask: Vec<bool> = (0..xs.len()).map(|i| matches!((xs[i].value(), ys[i].value()), (Some(x), Some(y)) if (x0..=x1).contains(&x) && (y0..=y1).contains(&y))).collect();
                let condition = format!("{xn} >= {} & {xn} <= {} & {yn} >= {} & {yn} <= {}", lit(x0), lit(x1), lit(y0), lit(y1));
                self.selection = Some(Selection { source: a.id, mask, condition });
                self.selection_view()
            }
            "selection_get" => self.selection_view(),
            "selection_clear" => {
                self.selection = None;
                Ok(json!({ "count": 0, "charts": [] }))
            }
            _ => Err(format!("Unknown command \"{command}\".")),
        }
    }

    /// The selection and every chart of the output drawn with it.
    fn selection_view(&self) -> Result<Value, String> {
        let Some(sel) = &self.selection else { return Ok(json!({ "count": 0, "charts": [] })) };
        let p = self.project()?;
        if sel.mask.len() != p.dataset.n_rows() {
            return Ok(json!({ "count": 0, "charts": [], "note": "The data changed, so the selection was cleared." }));
        }
        let mut charts = Vec::new();
        for r in &p.results {
            let Some(op) = p.operations.iter().find(|o| o.seq == r.operation && o.command == "chart") else { continue };
            let Ok(spec) = serde_json::from_value::<prism_engine::analysis::graphs::Spec>(op.args.clone()) else { continue };
            let Ok(drawn) = prism_engine::analysis::graphs::highlight(&p.dataset, &spec, &sel.mask) else { continue };
            // A chart result can hold several bundles; this result is one of them, matched by its charts' titles.
            let titles: Vec<&str> = r.bundle.charts.iter().map(|c| c.title.as_str()).collect();
            let all = prism_engine::analysis::graphs::run(&p.dataset, &spec).map_err(|e| e.to_string())?;
            let mut k = 0;
            for b in &all {
                for c in &b.charts {
                    if b.title == r.bundle.title && titles.contains(&c.title.as_str()) {
                        if let Some((svg, said)) = drawn.get(k) {
                            let index = r.bundle.charts.iter().position(|x| x.title == c.title).unwrap_or(0);
                            charts.push(json!({ "id": r.id, "index": index, "svg": svg, "said": said }));
                        }
                    }
                    k += 1;
                }
            }
        }
        Ok(json!({ "count": sel.mask.iter().filter(|m| **m).count(), "source": sel.source, "condition": sel.condition, "charts": charts }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_brushed_rectangle_is_shown_in_the_other_charts_and_becomes_a_variable() {
        let mut s = Session::new();
        s.handle("open_text", json!({ "name": "d.csv", "text": "x,y,g\n1,2,1\n2,3,1\n3,5,2\n4,4,2\n5,7,1\n6,6,2\n7,9,1\n8,8,2\n" })).unwrap();
        s.handle("update_variable", json!({ "name": "g", "measure": "nominal" })).unwrap();
        let sc = s.handle("chart", json!({ "builder": true, "kind": "scatter", "variables": ["x", "y"] })).unwrap()[0]["id"].as_u64().unwrap();
        s.handle("chart", json!({ "builder": true, "kind": "histogram", "variables": ["y"] })).unwrap();
        s.handle("chart", json!({ "builder": true, "kind": "bar", "variables": ["g"] })).unwrap();
        let v = s.handle("brush", json!({ "id": sc, "x": [2.5, 6.5], "y": [3.5, 9] })).unwrap();
        assert_eq!(v["count"], 4, "{v}");
        let charts = v["charts"].as_array().unwrap();
        assert_eq!(charts.len(), 3);
        assert!(charts.iter().all(|c| c["svg"].as_str().unwrap().contains("class=\"selection\"")), "every chart shows the selection");
        assert!(charts[2]["said"].as_str().unwrap().contains("Group") || charts[2]["said"].as_str().unwrap().contains("1 "), "{}", charts[2]["said"]);
        // The condition is a formula: as a variable it marks the same four cases.
        let cond = v["condition"].as_str().unwrap().to_string();
        s.handle("compute_variable", json!({ "target": "picked", "formula": format!("ifelse({cond}, 1, 0)") })).unwrap();
        let ds = &s.project.as_ref().unwrap().dataset;
        let prism_engine::model::Column::Numeric(col) = &ds.columns[ds.find("picked").unwrap()] else { panic!() };
        assert_eq!(col.iter().filter(|v| **v == Some(1.0)).count(), 4);
        assert!(s.handle("brush", json!({ "id": sc + 1, "x": [0, 1], "y": [0, 1] })).unwrap_err().contains("scatterplot"));
        s.handle("selection_clear", json!({})).unwrap();
        assert_eq!(s.handle("selection_get", json!({})).unwrap()["count"], 0);
    }
}
