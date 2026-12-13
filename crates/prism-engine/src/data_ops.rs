//! Changes to the data that make new variables from old ones (checklist D1–D3): compute a variable from a formula, recode
//! values into the same or new variables, and score a scale from its items (reverse-scored items, a mean or a sum, and a
//! minimum number of items answered). Each is recorded by the API like any other change, so results that used the old
//! values are marked out of date.
//!
//! Formulas use `prismqda_stats::formula`, a subset of R's syntax with R's rules for missing values, checked against R. A
//! user-missing code counts as missing in a formula and in a scale score, as it does in every analysis.

use prismqda_stats::formula::{self, Value};
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::model::{Column, Dataset, NumericCell};

fn invalid<T>(message: impl Into<String>) -> Result<T> {
    Err(Error::Invalid(message.into()))
}

/// What a change made, for the message after it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Report {
    /// The variables made or changed.
    pub names: Vec<String>,
    /// Cases given a value, and cases left missing (in the first variable).
    pub valid: usize,
    pub missing: usize,
}

/// A variable's values as a formula sees them: user-missing codes are missing.
fn formula_column(ds: &Dataset, index: usize) -> Vec<Value> {
    let var = &ds.variables[index];
    match &ds.columns[index] {
        Column::Numeric(v) => v.iter().map(|x| match x {
            Some(x) if !var.is_user_missing(*x) => Value::Num(*x),
            _ => Value::Na,
        }).collect(),
        Column::Text(v) => v.iter().map(|x| x.as_ref().map_or(Value::Na, |t| Value::Text(t.clone()))).collect(),
    }
}

/// Puts a column under `name`: a new variable, or (with `replace`) the existing one's values.
fn put(ds: &mut Dataset, name: &str, column: Column, label: Option<&str>, replace: bool) -> Result<()> {
    match ds.find(name) {
        Some(i) if replace => {
            ds.columns[i] = column;
            ds.variables[i].date = None;
        }
        Some(_) => return invalid(format!("There is already a variable named {name}. Choose another name, or choose to replace its values.")),
        None => {
            ds.add_variable(name, column)?;
        }
    }
    if let Some(l) = label.filter(|l| !l.trim().is_empty()) {
        ds.variable_mut(name)?.label = l.trim().to_string();
    }
    Ok(())
}

fn report(names: Vec<String>, column: &Column) -> Report {
    let valid = match column {
        Column::Numeric(v) => v.iter().filter(|x| x.is_some()).count(),
        Column::Text(v) => v.iter().filter(|x| x.is_some()).count(),
    };
    Report { names, valid, missing: column.len() - valid }
}

/// Whether the formula language can read `text`, with the reason when it can't (for the R script export, which rebuilds
/// a formula only after the engine has read it).
pub fn check_formula(text: &str) -> std::result::Result<(), String> {
    formula::parse(text).map(|_| ()).map_err(|e| e.message)
}

/// D1: computes `target` from a formula such as `(pre + post) / 2` or `ifelse(age >= 18, 1, 0)`. A formula giving true or
/// false makes 1 or 0; one giving text makes a text variable.
pub fn compute(ds: &mut Dataset, target: &str, text: &str, label: Option<&str>, replace: bool, seed: Option<u64>) -> Result<Report> {
    let column = compute_column(ds, target, text, replace, seed)?;
    let r = report(vec![target.to_string()], &column);
    put(ds, target, column, label, replace)?;
    Ok(r)
}

/// Each `rank(name)` in a formula: (start, end, the variable's name). `rank` takes one variable name, plain or in
/// backticks; quoted text is skipped. Err when a call holds anything else (PS-11).
pub fn rank_calls(text: &str) -> Result<Vec<(usize, usize, String)>> {
    let b = text.as_bytes();
    let ident = |c: u8| c.is_ascii_alphanumeric() || c == b'.' || c == b'_';
    let mut found = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            q @ (b'"' | b'\'') => {
                i += 1;
                while i < b.len() && b[i] != q {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
                i += 1;
            }
            b'`' => {
                i += 1;
                while i < b.len() && b[i] != b'`' {
                    i += 1;
                }
                i += 1;
            }
            _ if text[i..].starts_with("rank") && (i == 0 || !ident(b[i - 1])) && !b.get(i + 4).is_some_and(|c| ident(*c)) => {
                let start = i;
                let mut j = i + 4;
                while j < b.len() && b[j].is_ascii_whitespace() {
                    j += 1;
                }
                if b.get(j) != Some(&b'(') {
                    i += 4;
                    continue;
                }
                let close = text[j..].find(')').map(|k| j + k).ok_or_else(|| Error::Invalid("The formula can't be read: rank( is not closed.".into()))?;
                let inner = text[j + 1..close].trim();
                let name = inner.strip_prefix('`').and_then(|x| x.strip_suffix('`')).map_or(inner, |x| x);
                if name.is_empty() || (inner == name && !name.bytes().all(ident)) {
                    return invalid("rank() takes one variable name, such as rank(score).");
                }
                found.push((start, close + 1, name.to_string()));
                i = close + 1;
            }
            _ => i += 1,
        }
    }
    Ok(found)
}

/// The ranks of a variable's valid values, 1 for the smallest, ties sharing their average rank; a missing value stays
/// missing (as R's rank(x, na.last = "keep")).
fn ranks_of(values: &[Value]) -> Vec<Value> {
    let mut idx: Vec<(usize, f64)> = values.iter().enumerate().filter_map(|(i, v)| match v {
        Value::Num(x) if x.is_finite() => Some((i, *x)),
        Value::Bool(b) => Some((i, f64::from(u8::from(*b)))),
        _ => None,
    }).collect();
    idx.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut out = vec![Value::Na; values.len()];
    let mut k = 0;
    while k < idx.len() {
        let mut e = k;
        while e + 1 < idx.len() && idx[e + 1].1 == idx[k].1 {
            e += 1;
        }
        let avg = (k + e) as f64 / 2.0 + 1.0;
        for item in &idx[k..=e] {
            out[item.0] = Value::Num(avg);
        }
        k = e + 1;
    }
    out
}

/// What Compute would make, without changing the data: the column, worked out as [`compute`] works it out.
pub fn compute_column(ds: &Dataset, target: &str, text: &str, replace: bool, seed: Option<u64>) -> Result<Column> {
    let n = ds.n_rows();
    // Random draws (random.rs) come in as columns of their own.
    let (text, draws) = crate::random::expand(text, n, seed)?;
    let mut names: Vec<String> = ds.variables.iter().map(|v| v.name.clone()).collect();
    let mut columns: Vec<Vec<Value>> = (0..ds.variables.len()).map(|i| formula_column(ds, i)).collect();
    // rank(name) becomes a column of its own, as the random draws do.
    let mut text = text;
    let calls = rank_calls(&text)?;
    if !calls.is_empty() {
        let mut out = String::new();
        let mut at = 0;
        for (k, (start, end, name)) in calls.iter().enumerate() {
            let i = ds.find(name).ok_or_else(|| Error::Invalid(format!("There is no variable named {name} to rank.")))?;
            if matches!(ds.columns[i], Column::Text(_)) {
                return invalid(format!("{name} holds text; rank() ranks numbers."));
            }
            let col = format!(".rank{}", k + 1);
            out.push_str(&text[at..*start]);
            out.push_str(&format!("`{col}`"));
            at = *end;
            names.push(col);
            columns.push(ranks_of(&columns[i]));
        }
        out.push_str(&text[at..]);
        text = out;
    }
    let f = formula::parse(&crate::dates::expand(ds, &text)?).map_err(|e| Error::Invalid(format!("The formula can't be read: {}.", e.message)))?;
    for (name, values) in draws {
        names.push(name);
        columns.push(values.into_iter().map(Value::Num).collect());
    }
    let values = if columns.is_empty() {
        return invalid("Open data before computing a variable.");
    } else {
        formula::evaluate_columns(&f, &names, &columns).map_err(|e| Error::Invalid(format!("The formula can't be worked out: {}.", e.message)))?
    };
    // A formula that names no variable gives one value; every case gets it.
    let values = if values.len() == n { values } else { vec![values.into_iter().next().unwrap_or(Value::Na); n] };
    let texts = values.iter().any(|v| matches!(v, Value::Text(_)));
    let numbers = values.iter().any(|v| matches!(v, Value::Num(_) | Value::Bool(_)));
    if texts && numbers {
        return invalid("The formula gives numbers for some cases and text for others; a variable holds one or the other.");
    }
    let column = if texts {
        Column::Text(values.into_iter().map(|v| if let Value::Text(t) = v { Some(t) } else { None }).collect())
    } else {
        Column::Numeric(
            values
                .into_iter()
                .map(|v| match v {
                    Value::Num(x) if x.is_finite() => Some(x),
                    Value::Bool(b) => Some(if b { 1.0 } else { 0.0 }),
                    _ => None,
                })
                .collect(),
        )
    };
    if let Some(i) = ds.find(target) {
        if replace && matches!(ds.columns[i], Column::Numeric(_)) != matches!(column, Column::Numeric(_)) {
            return invalid(format!("{target} holds {} and the formula gives {}; compute into a new variable instead.", if matches!(ds.columns[i], Column::Numeric(_)) { "numbers" } else { "text" }, if texts { "text" } else { "numbers" }));
        }
    }
    Ok(column)
}

/// Which old values a recode rule matches.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum From {
    Value { value: f64 },
    /// From `lo` to `hi`, both included; a missing end means lowest or highest.
    Range {
        #[serde(default)]
        lo: Option<f64>,
        #[serde(default)]
        hi: Option<f64>,
    },
    /// An empty cell or a user-missing code.
    Missing,
    /// Every value no earlier rule matched.
    Else,
}

/// What a matched value becomes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum To {
    Value { value: f64 },
    Missing,
    /// The old value, unchanged.
    Copy,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub from: From,
    pub to: To,
}

/// D2: recodes numeric variables by `rules` (the first rule that matches a value applies). With `into`, the new values go
/// to new variables (one name for each), and a value no rule matches is left empty there; without it, the variables are
/// changed in place and unmatched values stay as they were.
pub fn recode(ds: &mut Dataset, variables: &[String], rules: &[Rule], into: Option<&[String]>, label: Option<&str>) -> Result<Report> {
    if variables.is_empty() {
        return invalid("Choose at least one variable to recode.");
    }
    if rules.is_empty() {
        return invalid("Add at least one rule: an old value and the new value it becomes.");
    }
    if let Some(into) = into {
        if into.len() != variables.len() {
            return invalid(format!("Give one new name for each variable: {} variables, {} names.", variables.len(), into.len()));
        }
    }
    let mut out = Vec::new();
    let mut first: Option<Column> = None;
    for (k, name) in variables.iter().enumerate() {
        let i = ds.find(name).ok_or_else(|| Error::Invalid(format!("There is no variable named {name}.")))?;
        let Column::Numeric(old) = &ds.columns[i] else {
            return invalid(format!("{name} holds text; recoding works on numeric variables."));
        };
        let var = &ds.variables[i];
        if var.date.is_some() && into.is_none() {
            return invalid(format!("{name} holds dates; recode it into a new variable instead of in place."));
        }
        let new: Vec<Option<f64>> = old
            .iter()
            .map(|x| {
                let missing = x.is_none_or(|v| var.is_user_missing(v));
                let rule = rules.iter().find(|r| match &r.from {
                    From::Value { value } => *x == Some(*value),
                    From::Range { lo, hi } => x.is_some_and(|v| !var.is_user_missing(v) && lo.is_none_or(|l| v >= l) && hi.is_none_or(|h| v <= h)),
                    From::Missing => missing,
                    From::Else => true,
                });
                match rule.map(|r| &r.to) {
                    Some(To::Value { value }) => Some(*value),
                    Some(To::Missing) => None,
                    Some(To::Copy) => *x,
                    None if into.is_some() => None,
                    None => *x,
                }
            })
            .collect();
        let column = Column::Numeric(new);
        match into {
            Some(into) => {
                let target = &into[k];
                let source_label = var.display_name().to_string();
                if first.is_none() {
                    first = Some(column.clone());
                }
                put(ds, target, column, Some(label.unwrap_or(&format!("{source_label} (recoded)"))), false)?;
                out.push(target.clone());
            }
            None => {
                if first.is_none() {
                    first = Some(column.clone());
                }
                ds.columns[i] = column;
                out.push(name.clone());
            }
        }
    }
    Ok(report(out, &first.expect("at least one variable")))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ScaleMethod {
    /// The mean of the items answered.
    #[default]
    Mean,
    /// The sum of the items answered.
    Sum,
    /// The mean of the items answered times the number of items: a sum on the full scale's range when some are skipped.
    ProratedSum,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScaleSpec {
    pub target: String,
    pub items: Vec<String>,
    #[serde(default)]
    pub method: ScaleMethod,
    /// Items scored in reverse: each becomes (scale_min + scale_max − value).
    #[serde(default)]
    pub reverse: Vec<String>,
    #[serde(default)]
    pub scale_min: Option<f64>,
    #[serde(default)]
    pub scale_max: Option<f64>,
    /// The fewest items a case must answer to get a score; every item when left out.
    #[serde(default)]
    pub min_items: Option<usize>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub replace: bool,
}

/// D3: a scale score from its items.
pub fn scale_score(ds: &mut Dataset, spec: &ScaleSpec) -> Result<Report> {
    let k = spec.items.len();
    if k < 2 {
        return invalid("Choose at least two items for a scale score.");
    }
    if let Some(r) = spec.reverse.iter().find(|r| !spec.items.contains(r)) {
        return invalid(format!("{r} is marked for reverse scoring but isn't one of the items."));
    }
    if !spec.reverse.is_empty() && (spec.scale_min.is_none() || spec.scale_max.is_none()) {
        return invalid("Reverse scoring needs the lowest and highest possible answers (such as 1 and 5).");
    }
    let need = spec.min_items.unwrap_or(k);
    if need == 0 || need > k {
        return invalid(format!("The minimum number of items answered must be between 1 and {k}."));
    }
    let n = ds.n_rows();
    let mut values: Vec<Vec<Option<f64>>> = Vec::new();
    for item in &spec.items {
        let cells = ds.numeric_cells(item)?;
        let flip = spec.reverse.contains(item);
        let (lo, hi) = (spec.scale_min.unwrap_or(0.0), spec.scale_max.unwrap_or(0.0));
        values.push(
            cells
                .into_iter()
                .map(|c| match c {
                    NumericCell::Value(v) => Some(if flip { lo + hi - v } else { v }),
                    _ => None,
                })
                .collect(),
        );
    }
    let col: Vec<Option<f64>> = (0..n)
        .map(|row| {
            let answered: Vec<f64> = values.iter().filter_map(|v| v[row]).collect();
            if answered.len() < need {
                return None;
            }
            let sum: f64 = answered.iter().sum();
            Some(match spec.method {
                ScaleMethod::Mean => sum / answered.len() as f64,
                ScaleMethod::Sum => sum,
                ScaleMethod::ProratedSum => sum / answered.len() as f64 * k as f64,
            })
        })
        .collect();
    let column = Column::Numeric(col);
    let r = report(vec![spec.target.clone()], &column);
    let label = spec.label.clone().unwrap_or_else(|| {
        format!(
            "{} of {}{}",
            match spec.method {
                ScaleMethod::Mean => "Mean",
                ScaleMethod::Sum => "Sum",
                ScaleMethod::ProratedSum => "Prorated sum",
            },
            spec.items.join(", "),
            if spec.reverse.is_empty() { String::new() } else { format!(" ({} reversed)", spec.reverse.join(", ")) }
        )
    });
    put(ds, &spec.target, column, Some(&label), spec.replace)?;
    Ok(r)
}

// ------------------------------------------------------------ Rename, delete and change type (PS-10)

/// Whether a formula (a Select Cases condition) names a variable, plain or in backticks; quoted text doesn't count.
pub fn formula_names(text: &str, name: &str) -> bool {
    let b: Vec<char> = text.chars().collect();
    let ident = |c: char| c.is_alphanumeric() || c == '.' || c == '_';
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            q @ ('"' | '\'') => {
                i += 1;
                while i < b.len() && b[i] != q {
                    i += if b[i] == '\\' { 2 } else { 1 };
                }
                i += 1;
            }
            '`' => {
                let start = i + 1;
                i = start;
                while i < b.len() && b[i] != '`' {
                    i += 1;
                }
                if b[start..i.min(b.len())].iter().collect::<String>().eq_ignore_ascii_case(name) {
                    return true;
                }
                i += 1;
            }
            c if ident(c) => {
                let start = i;
                while i < b.len() && ident(b[i]) {
                    i += 1;
                }
                if b[start..i].iter().collect::<String>().eq_ignore_ascii_case(name) {
                    return true;
                }
            }
            _ => i += 1,
        }
    }
    false
}

/// Gives a variable a new name; its label, codes and ID stay, so results already made keep pointing at it.
pub fn rename_variable(ds: &mut Dataset, from: &str, to: &str) -> Result<()> {
    let to = to.trim();
    let i = ds.find(from).ok_or_else(|| Error::UnknownVariable(from.to_string()))?;
    if !crate::model::valid_name(to) {
        return invalid(format!("\"{to}\" can't be a variable name: start with a letter, then letters, digits or underscores, up to 64 characters."));
    }
    if ds.find(to).is_some_and(|j| j != i) {
        return invalid(format!("There is already a variable named {to}."));
    }
    ds.variables[i].name = to.to_string();
    Ok(())
}

/// Removes variables and their values.
pub fn delete_variables(ds: &mut Dataset, names: &[String]) -> Result<()> {
    if names.is_empty() {
        return invalid("Choose the variables to delete.");
    }
    let mut idx: Vec<usize> = names.iter().map(|n| ds.find(n).ok_or_else(|| Error::UnknownVariable(n.clone()))).collect::<Result<_>>()?;
    idx.sort_unstable();
    idx.dedup();
    for i in idx.into_iter().rev() {
        ds.variables.remove(i);
        ds.columns.remove(i);
    }
    Ok(())
}

/// Removes cases by their row numbers (0 for the first); returns how many were removed.
pub fn delete_cases(ds: &mut Dataset, rows: &[usize]) -> Result<usize> {
    let n = ds.n_rows();
    if rows.is_empty() {
        return invalid("Choose the cases to delete.");
    }
    if let Some(r) = rows.iter().find(|r| **r >= n) {
        return invalid(format!("There is no case {} (the data have {n}).", r + 1));
    }
    let mut gone = vec![false; n];
    for r in rows {
        gone[*r] = true;
    }
    for c in ds.columns.iter_mut() {
        match c {
            Column::Numeric(v) => {
                let mut k = 0;
                v.retain(|_| { k += 1; !gone[k - 1] });
            }
            Column::Text(v) => {
                let mut k = 0;
                v.retain(|_| { k += 1; !gone[k - 1] });
            }
        }
    }
    Ok(gone.iter().filter(|g| **g).count())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValueType {
    Numeric,
    Text,
}

/// What changing a variable's type did: values kept, and values that could not be read as numbers (left empty), with
/// the first of them.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TypeReport {
    pub converted: usize,
    pub unreadable: usize,
    pub example: Option<String>,
}

/// Makes a variable numeric or text. Numbers become their codes as text (dates their ISO form); text becomes numbers
/// where it reads as one, and empty where it doesn't. Value labels, missing codes and the date kind go with a change to
/// text; text that becomes numbers is a scale variable.
pub fn change_type(ds: &mut Dataset, name: &str, to: ValueType) -> Result<TypeReport> {
    let i = ds.find(name).ok_or_else(|| Error::UnknownVariable(name.to_string()))?;
    let date = ds.variables[i].date;
    let (column, report) = match (&ds.columns[i], to) {
        (Column::Numeric(_), ValueType::Numeric) | (Column::Text(_), ValueType::Text) => return invalid(format!("{name} is already {}.", if to == ValueType::Numeric { "numeric" } else { "text" })),
        (Column::Numeric(v), ValueType::Text) => {
            let t: Vec<Option<String>> = v.iter().map(|x| x.map(|x| date.map_or_else(|| crate::model::format_code(x), |k| crate::dates::format(k, x)))).collect();
            let converted = t.iter().flatten().count();
            (Column::Text(t), TypeReport { converted, unreadable: 0, example: None })
        }
        (Column::Text(v), ValueType::Numeric) => {
            let mut unreadable = 0;
            let mut example = None;
            let x: Vec<Option<f64>> = v
                .iter()
                .map(|s| {
                    let s = s.as_deref()?.trim();
                    if s.is_empty() {
                        return None;
                    }
                    match s.parse::<f64>() {
                        Ok(x) if x.is_finite() => Some(x),
                        _ => {
                            unreadable += 1;
                            example.get_or_insert_with(|| s.to_string());
                            None
                        }
                    }
                })
                .collect();
            let converted = x.iter().flatten().count();
            (Column::Numeric(x), TypeReport { converted, unreadable, example })
        }
    };
    ds.columns.set(i, column);
    let v = &mut ds.variables[i];
    v.value_labels.clear();
    v.missing_values.clear();
    v.missing_ranges.clear();
    v.date = None;
    v.measure = if to == ValueType::Numeric { crate::model::Measure::Scale } else { crate::model::Measure::Nominal };
    Ok(report)
}

#[cfg(test)]
mod edit_tests {
    use super::*;

    fn ds() -> Dataset {
        let mut d = Dataset::new("t");
        d.add_variable("x", Column::Numeric(vec![Some(1.0), Some(2.5), None, Some(9.0)])).unwrap();
        d.add_variable("s", Column::Text(vec![Some("3".into()), Some(" 4.5 ".into()), Some("n/a".into()), None])).unwrap();
        d.variable_mut("x").unwrap().missing_values = vec![9.0];
        d
    }

    #[test]
    fn rename_delete_and_retype() {
        let mut d = ds();
        let id = d.variable("x").unwrap().id;
        rename_variable(&mut d, "x", "score").unwrap();
        assert_eq!(d.variable("score").unwrap().id, id, "the ID stays");
        assert!(rename_variable(&mut d, "score", "S").unwrap_err().to_string().contains("already"), "names are unique ignoring case");
        assert!(rename_variable(&mut d, "score", "2nd").is_err());
        let r = change_type(&mut d, "s", ValueType::Numeric).unwrap();
        assert_eq!((r.converted, r.unreadable, r.example.as_deref()), (2, 1, Some("n/a")));
        assert_eq!(d.columns[1], Column::Numeric(vec![Some(3.0), Some(4.5), None, None]));
        change_type(&mut d, "score", ValueType::Text).unwrap();
        assert_eq!(d.columns[0], Column::Text(vec![Some("1".into()), Some("2.5".into()), None, Some("9".into())]));
        assert!(d.variable("score").unwrap().missing_values.is_empty());
        assert!(change_type(&mut d, "score", ValueType::Text).is_err());
        assert_eq!(delete_cases(&mut d, &[0, 2]).unwrap(), 2);
        assert_eq!(d.n_rows(), 2);
        assert_eq!(d.columns[1], Column::Numeric(vec![Some(4.5), None]));
        assert!(delete_cases(&mut d, &[5]).is_err());
        delete_variables(&mut d, &["S".into()]).unwrap();
        assert_eq!(d.variables.len(), 1);
        d.check().unwrap();
        assert!(formula_names("score > 1 & `s` == 2", "S") && formula_names("Score > 1", "score") && !formula_names("t == \"score\"", "score") && !formula_names("scores > 1", "score"));
    }
}
