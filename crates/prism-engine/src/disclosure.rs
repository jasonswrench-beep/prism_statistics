//! What an export contains, and disclosure control before it leaves the program (SEC-02, CHART-03).
//!
//! * **Contents**: for each result, its tables and charts, how many counts are small (below the threshold), which
//!   tables list individual cases' values, which charts draw individual cases, and whether it has a paragraph.
//! * **Small-cell suppression**: a count from 1 to k − 1 in any table is shown as "< k" (0 stays, since an empty cell
//!   discloses nothing about a person). This is primary suppression only: a suppressed count can sometimes be worked
//!   out from totals or percentages in the same table, and each table that was changed says so. A result with
//!   suppressed counts leaves its paragraph out, since the paragraph may quote them, and its charts, since a bar or a
//!   histogram's bin can show them.
//! * **Case-level content**: tables listing individual values and charts that draw individual cases (scatterplots,
//!   dot plots, Q-Q plots, a density curve's rug, box plots' outliers) can be left out.

use serde::{Deserialize, Serialize};

use crate::result::{Cell, ResultBundle};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Disclosure {
    /// Counts from 1 to this − 1 are suppressed; None (or below 2) suppresses nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_count: Option<usize>,
    /// Leave out tables and charts that show individual cases.
    #[serde(default)]
    pub leave_out_cases: bool,
}

impl Disclosure {
    pub fn is_off(&self) -> bool {
        self.min_count.is_none_or(|k| k < 2) && !self.leave_out_cases
    }
}

/// Tables that list individual cases' values.
fn case_table(id: &str) -> bool {
    matches!(id, "points" | "values")
}

/// Charts that draw individual cases.
fn case_chart(id: &str) -> bool {
    matches!(id, "scatter" | "strip" | "qq" | "density" | "boxplot" | "resid_fitted" | "resid_qq" | "influence" | "curves" | "funnel" | "series")
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Contents {
    pub tables: usize,
    pub charts: usize,
    /// Counts from 1 to the threshold − 1, in all the tables.
    pub small_counts: usize,
    pub case_tables: Vec<String>,
    pub case_charts: Vec<String>,
    pub paragraph: bool,
}

pub fn contents(b: &ResultBundle, paragraph: bool, k: usize) -> Contents {
    let small = b.tables.iter().flat_map(|t| t.rows.iter().flatten()).filter(|c| matches!(c, Cell::Count { value } if *value > 0 && *value < k)).count();
    Contents {
        tables: b.tables.len(),
        charts: b.charts.len(),
        small_counts: small,
        case_tables: b.tables.iter().filter(|t| case_table(&t.id)).map(|t| t.title.clone()).collect(),
        case_charts: b.charts.iter().filter(|c| case_chart(&c.id)).map(|c| c.title.clone()).collect(),
        paragraph,
    }
}

/// What applying the settings changed in one result.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Applied {
    pub suppressed: usize,
    pub tables_left_out: usize,
    pub charts_left_out: usize,
    pub paragraph_left_out: bool,
}

/// The result as it may leave the program under the settings.
pub fn apply(b: &ResultBundle, d: &Disclosure) -> (ResultBundle, Applied) {
    let mut out = b.clone();
    let mut done = Applied::default();
    if d.leave_out_cases {
        let before = (out.tables.len(), out.charts.len());
        out.tables.retain(|t| !case_table(&t.id));
        out.charts.retain(|c| !case_chart(&c.id));
        done.tables_left_out = before.0 - out.tables.len();
        done.charts_left_out = before.1 - out.charts.len();
    }
    if let Some(k) = d.min_count.filter(|k| *k >= 2) {
        for t in &mut out.tables {
            let mut n = 0;
            for c in t.rows.iter_mut().flatten() {
                if matches!(c, Cell::Count { value } if *value > 0 && *value < k) {
                    *c = Cell::Text { text: format!("< {k}") };
                    n += 1;
                }
            }
            if n > 0 {
                t.footnotes.push(format!("Counts from 1 to {} are shown as \"< {k}\" (small-cell suppression). Totals and percentages are not suppressed, so a suppressed count can sometimes be worked out from them.", k - 1));
                done.suppressed += n;
            }
        }
        done.paragraph_left_out = done.suppressed > 0;
        // A chart of a result with suppressed counts can show them (a bar's height, a histogram's bin).
        if done.suppressed > 0 && !out.charts.is_empty() {
            done.charts_left_out += out.charts.len();
            out.charts.clear();
        }
    }
    (out, done)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::result::Table;

    fn bundle() -> ResultBundle {
        let mut b = crate::analysis::common::bundle("x", 1, "X".into(), serde_json::Value::Null, crate::result::CaseAccounting { by_variable: false, total: 0, analyzed: 0, excluded: Vec::new() }, String::new());
        b.tables.push(Table { id: "counts".into(), title: "Counts".into(), columns: vec!["a".into(), "n".into()], rows: vec![vec![Cell::Text { text: "A".into() }, Cell::Count { value: 3 }], vec![Cell::Text { text: "B".into() }, Cell::Count { value: 0 }], vec![Cell::Text { text: "C".into() }, Cell::Count { value: 12 }]], footnotes: Vec::new() });
        b.tables.push(Table { id: "points".into(), title: "Points".into(), columns: vec![], rows: vec![], footnotes: Vec::new() });
        b.charts.push(crate::chart::Chart { id: "scatter".into(), title: "S".into(), alt: String::new(), svg: String::new() });
        b
    }

    #[test]
    fn small_counts_are_suppressed_and_case_listings_left_out() {
        let b = bundle();
        let c = contents(&b, true, 5);
        assert_eq!((c.small_counts, c.case_tables.len(), c.case_charts.len()), (1, 1, 1));
        let (out, done) = apply(&b, &Disclosure { min_count: Some(5), leave_out_cases: true });
        assert_eq!(out.tables[0].rows[0][1], Cell::Text { text: "< 5".into() });
        assert_eq!(out.tables[0].rows[1][1], Cell::Count { value: 0 }, "an empty cell stays");
        assert_eq!(out.tables[0].rows[2][1], Cell::Count { value: 12 });
        assert!(out.tables[0].footnotes[0].contains("small-cell suppression"));
        assert_eq!((out.tables.len(), out.charts.len()), (1, 0));
        assert!(done.paragraph_left_out && done.suppressed == 1 && done.tables_left_out == 1 && done.charts_left_out == 1);
        assert!(Disclosure::default().is_off());
        assert_eq!(apply(&b, &Disclosure::default()).0, b);
    }
}
