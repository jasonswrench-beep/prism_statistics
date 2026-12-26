//! Which cases an analysis sees (checklist D4–D6): Select cases (a filter formula), Split file (run separately for each
//! category of a variable), and Weight cases (frequency weights, each case counted as many times as its weight).
//!
//! The settings travel with each analysis when it runs, so running it again later (or checking whether it is out of date)
//! uses the same cases. Frequency weights must be whole numbers: a case with weight 3 is three identical cases, which is
//! what a frequency weight means, and every analysis then gives the weighted result. A case with a missing, zero or
//! negative weight is left out.

use prismqda_stats::formula::{self, Value};
use serde::{Deserialize, Serialize};

use crate::analysis::common::{categories, Slot};
use crate::error::{Error, Result};
use crate::model::{Column, Dataset, NumericCell};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataSettings {
    /// Keep the cases for which this formula is true, such as `age >= 18 & site == "North"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<String>,
    /// Run every analysis separately for each category of this variable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split: Option<String>,
    /// Frequency weights.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight: Option<String>,
}

impl DataSettings {
    pub fn is_empty(&self) -> bool {
        self.filter.is_none() && self.split.is_none() && self.weight.is_none()
    }

    /// Checks the settings against the data without running anything.
    pub fn check(&self, ds: &Dataset) -> Result<()> {
        parts(ds, self).map(|_| ())
    }
}

/// One part of the data an analysis runs on: all of it, or one category of the split variable.
pub struct Part {
    pub data: Dataset,
    /// "sex = Female" for a split; None otherwise.
    pub group: Option<String>,
    /// A sentence for the method note: which cases were used and how they were weighted.
    pub note: String,
    /// Select Cases without weights or a split: the condition, and how many cases the file holds and how many it left
    /// out, so the result's case line can count the cases not selected.
    pub selection: Option<(String, usize, usize)>,
}

/// The dataset with only `rows` (a row may repeat), keeping every variable's settings.
pub fn select_rows(ds: &Dataset, rows: &[usize]) -> Dataset {
    let mut out = ds.clone();
    out.columns = ds
        .columns
        .iter()
        .map(|c| match c {
            Column::Numeric(v) => Column::Numeric(rows.iter().map(|&r| v[r]).collect()),
            Column::Text(v) => Column::Text(rows.iter().map(|&r| v[r].clone()).collect()),
        })
        .collect();
    out
}

/// A lone `=` outside quotes, as in `setting = 1`, read as the comparison `==` it plainly means in a condition (it
/// otherwise selected nothing, silently). `==`, `<=`, `>=` and `!=` are left alone.
pub fn single_equals(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() + 4);
    let mut quote: Option<char> = None;
    for (i, &c) in chars.iter().enumerate() {
        match quote {
            Some(q) => {
                if c == q && (i == 0 || chars[i - 1] != '\\') {
                    quote = None;
                }
                out.push(c);
            }
            None => {
                if c == '"' || c == '\'' {
                    quote = Some(c);
                    out.push(c);
                } else if c == '=' && !matches!(i.checked_sub(1).map(|k| chars[k]), Some('=' | '<' | '>' | '!')) && chars.get(i + 1) != Some(&'=') {
                    out.push_str("==");
                } else {
                    out.push(c);
                }
            }
        }
    }
    out
}

/// The rows a filter keeps: those where the formula is true (or a nonzero number). Missing counts as not selected, as
/// R's `subset` does.
fn filtered(ds: &Dataset, text: &str) -> Result<Vec<usize>> {
    let text = &single_equals(text);
    let f = formula::parse(&crate::dates::expand(ds, text)?).map_err(|e| Error::Invalid(format!("The Select cases condition can't be read: {}.", e.message)))?;
    let names: Vec<String> = ds.variables.iter().map(|v| v.name.clone()).collect();
    let columns: Vec<Vec<Value>> = (0..ds.variables.len())
        .map(|i| {
            let var = &ds.variables[i];
            match &ds.columns[i] {
                Column::Numeric(v) => v.iter().map(|x| match x {
                    Some(x) if !var.is_user_missing(*x) => Value::Num(*x),
                    _ => Value::Na,
                }).collect(),
                Column::Text(v) => v.iter().map(|x| x.as_ref().map_or(Value::Na, |t| Value::Text(t.clone()))).collect(),
            }
        })
        .collect();
    let values = formula::evaluate_columns(&f, &names, &columns).map_err(|e| Error::Invalid(format!("The Select cases condition can't be worked out: {}.", e.message)))?;
    if values.iter().any(|v| matches!(v, Value::Text(_))) {
        return Err(Error::Invalid("The Select cases condition gives text; it should be true or false for each case, such as age >= 18.".into()));
    }
    let n = ds.n_rows();
    if values.len() != n {
        // A condition naming no variable is the same for every case.
        let keep = matches!(values.first(), Some(Value::Bool(true))) || matches!(values.first(), Some(Value::Num(x)) if *x != 0.0);
        return Ok(if keep { (0..n).collect() } else { Vec::new() });
    }
    Ok(values
        .iter()
        .enumerate()
        .filter(|(_, v)| match v {
            Value::Bool(b) => *b,
            Value::Num(x) => *x != 0.0,
            _ => false,
        })
        .map(|(i, _)| i)
        .collect())
}

/// How many cases a Select Cases condition keeps, of how many (for the dialog and the status bar).
pub fn selected_count(ds: &Dataset, condition: &str) -> Result<(usize, usize)> {
    let n = ds.n_rows();
    if condition.trim().is_empty() {
        return Ok((n, n));
    }
    Ok((filtered(ds, condition)?.len(), n))
}

/// The rows (0-based) a Select Cases condition leaves out, for Data View to mark.
pub fn excluded_rows(ds: &Dataset, condition: &str) -> Result<Vec<usize>> {
    if condition.trim().is_empty() {
        return Ok(Vec::new());
    }
    let kept = filtered(ds, condition)?;
    let mut out = Vec::new();
    let mut k = kept.iter().peekable();
    for r in 0..ds.n_rows() {
        if k.peek() == Some(&&r) {
            k.next();
        } else {
            out.push(r);
        }
    }
    Ok(out)
}

/// The rows (0-based) an analysis uses under Select Cases and Weight Cases, whatever Split File says: a weighted case is
/// there as many times as its weight.
pub fn used_rows(ds: &Dataset, settings: &DataSettings) -> Result<Vec<usize>> {
    used(ds, settings).map(|(rows, _, _)| rows)
}

type Selection = Option<(String, usize, usize)>;

/// The rows used, the sentences for the method note, and what Select Cases left out (see [`Part::selection`]).
fn used(ds: &Dataset, settings: &DataSettings) -> Result<(Vec<usize>, Vec<String>, Selection)> {
    let n = ds.n_rows();
    let mut rows: Vec<usize> = (0..n).collect();
    let mut notes = Vec::new();
    let mut selection = None;
    if let Some(f) = settings.filter.as_deref().filter(|f| !f.trim().is_empty()) {
        rows = filtered(ds, f)?;
        if settings.weight.is_none() && settings.split.is_none() {
            selection = Some((f.trim().to_string(), n, n - rows.len()));
        }
        notes.push(format!("Cases were selected by the condition {} ({} of {n} cases).", f.trim(), rows.len()));
    }
    if let Some(w) = &settings.weight {
        let cells = ds.numeric_cells(w).map_err(|_| Error::Invalid(format!("The weight variable {w} must be a numeric variable in the data.")))?;
        let mut weighted = Vec::new();
        let mut dropped = 0;
        for &r in &rows {
            match cells[r] {
                NumericCell::Value(v) if v > 0.0 => {
                    if v.fract() != 0.0 {
                        return Err(Error::Invalid(format!("Frequency weights must be whole numbers: {w} is {v} in case {}.", r + 1)));
                    }
                    weighted.extend(std::iter::repeat_n(r, v as usize));
                }
                _ => dropped += 1,
            }
        }
        notes.push(format!(
            "Cases were weighted by {} (frequency weights: each case counts as many times as its weight, so counts are weighted counts){}.",
            ds.variable(w)?.display_name(),
            if dropped > 0 { format!("; {dropped} case{} with a missing, zero or negative weight {} left out", if dropped == 1 { "" } else { "s" }, if dropped == 1 { "was" } else { "were" }) } else { String::new() }
        ));
        rows = weighted;
    }
    Ok((rows, notes, selection))
}

/// The parts an analysis runs on under `settings`.
pub fn parts(ds: &Dataset, settings: &DataSettings) -> Result<Vec<Part>> {
    let (rows, notes, selection) = used(ds, settings)?;
    let base = select_rows(ds, &rows);
    let note = notes.join(" ");
    let Some(split) = &settings.split else {
        return Ok(vec![Part { data: base, group: None, note, selection }]);
    };
    let (slots, levels) = categories(&base, split).map_err(|_| Error::Invalid(format!("There is no variable named {split} to split the file by.")))?;
    let label = base.variable(split)?.display_name().to_string();
    let mut out = Vec::new();
    for (k, level) in levels.iter().enumerate() {
        let these: Vec<usize> = slots.iter().enumerate().filter(|(_, s)| matches!(s, Slot::Valid(v) if *v == k)).map(|(i, _)| i).collect();
        let group = format!("{label} = {}", level.label);
        out.push(Part {
            data: select_rows(&base, &these),
            note: format!("{}{}Split file: these results are for the cases with {group}.", note, if note.is_empty() { "" } else { " " }),
            group: Some(group),
            selection: None,
        });
    }
    if out.is_empty() {
        return Err(Error::Invalid(format!("No selected case has a value of {label}, so there is nothing to split.")));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::single_equals;

    #[test]
    fn a_single_equals_sign_compares() {
        assert_eq!(single_equals("setting = 1"), "setting == 1");
        assert_eq!(single_equals("a == 1 & b <= 2 & c >= 3 & d != 4"), "a == 1 & b <= 2 & c >= 3 & d != 4");
        assert_eq!(single_equals("city = \"a=b\""), "city == \"a=b\"");
    }
}
