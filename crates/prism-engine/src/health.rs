//! Data health (DAT-05) and paste preview (SCR03).
//!
//! The health check reports, for every variable, its type, valid, missing and user-missing counts, unique values and
//! range, and lists findings: numbers stored as text, likely missing-value codes not marked as missing, constant and
//! empty variables, values without a value label in a labeled variable, duplicate identifiers and duplicate cases,
//! identifiers measured as scale, values far from the rest of a scale variable (outliers), and category spellings that
//! differ only in case or spaces. Three findings come
//! with a fix (convert text to numbers, mark codes as missing, set the measure to nominal); a fix is previewed first
//! (its scope, every value it changes) and only applied when asked. Nothing is ever changed by the check itself:
//! outliers, duplicate cases and spellings are reported, never removed or merged.
//!
//! Pasting a block of cells (tab-separated rows, as spreadsheets copy them) is planned first: every cell it changes
//! with its old and new value, cells whose text isn't a number in a numeric variable (left unchanged), values past
//! the last variable (left out) and the cases it adds past the last row.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::model::{format_code, Column, Dataset, Measure, Variable};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VarHealth {
    pub name: String,
    pub kind: &'static str,
    pub measure: Measure,
    pub valid: usize,
    pub missing: usize,
    pub user_missing: usize,
    pub unique: usize,
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// The lowest and highest, as dates, of a date variable.
    pub dates: Option<(String, String)>,
}

/// A fix a finding offers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Fix {
    /// Convert a text variable to numbers; text that isn't a number becomes empty.
    ToNumeric { name: String },
    /// Add codes to a variable's user-missing values.
    MarkMissing { name: String, codes: Vec<f64> },
    /// Set a variable's measure.
    SetMeasure { name: String, measure: Measure },
    /// Set several variables' measure.
    SetMeasures { names: Vec<String>, measure: Measure },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Finding {
    pub kind: &'static str,
    /// "review" findings may be problems; "note" findings are worth knowing.
    pub level: &'static str,
    pub variables: Vec<String>,
    pub message: String,
    /// Some of the cases concerned (1-based), at most 20.
    pub cases: Vec<usize>,
    pub fix: Option<Fix>,
    /// A second fix to choose instead of the first (nominal beside ordinal, when only the user knows which fits).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other: Option<Fix>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Health {
    pub rows: usize,
    pub variables: Vec<VarHealth>,
    pub findings: Vec<Finding>,
}

fn first20(v: impl Iterator<Item = usize>) -> Vec<usize> {
    v.take(20).map(|i| i + 1).collect()
}

/// An identifier: nearly every case a different whole number, either running as a sequence (such as 1 to n) or under
/// a name such as id or participant. Opening a text file or a workbook measures one as nominal, and Data Health flags
/// one measured as scale.
pub(crate) fn looks_like_identifier(name: &str, vals: &[f64]) -> bool {
    if vals.is_empty() || !vals.iter().all(|x| x.fract() == 0.0) {
        return false;
    }
    let mut uniq: Vec<u64> = vals.iter().map(|x| x.to_bits()).collect();
    uniq.sort_unstable();
    uniq.dedup();
    let nearly_all = uniq.len() * 10 >= vals.len() * 9;
    let (lo, hi) = (vals.iter().copied().fold(f64::INFINITY, f64::min), vals.iter().copied().fold(f64::NEG_INFINITY, f64::max));
    let sequence = vals.len() >= 10 && nearly_all && hi - lo + 1.0 <= 1.2 * uniq.len() as f64;
    sequence || id_like_name(name) && nearly_all
}

/// Two different whole numbers and no others, in ten cases or more: codes for two categories (0 and 1, 1 and 2).
pub(crate) fn two_codes(vals: &[f64]) -> bool {
    vals.len() >= 10 && vals.iter().all(|x| x.fract() == 0.0) && distinct(vals) == 2
}

/// Three to ten different whole numbers from 0 to 10, each used several times over, in 20 cases or more: perhaps a
/// rating or categories, perhaps a count.
pub(crate) fn few_codes(vals: &[f64]) -> bool {
    let k = distinct(vals);
    vals.len() >= 20 && (3..=10).contains(&k) && vals.len() >= 4 * k && vals.iter().all(|x| x.fract() == 0.0 && (0.0..=10.0).contains(x))
}

fn distinct(vals: &[f64]) -> usize {
    let mut u: Vec<u64> = vals.iter().map(|x| (x + 0.0).to_bits()).collect();
    u.sort_unstable();
    u.dedup();
    u.len()
}

fn id_like_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    // A name in camel case ending in Id or ID (ResponseId, StudentID): a lowercase letter, then the suffix.
    let camel = [name.strip_suffix("Id"), name.strip_suffix("ID")].into_iter().flatten().any(|stem| stem.chars().last().is_some_and(|c| c.is_ascii_lowercase()));
    n == "id" || n.ends_with("_id") || n.ends_with(".id") || n.ends_with("id") && n.len() <= 6 || camel || n.starts_with("id_") || ["key", "case", "caseid", "respondent", "responseid", "participant", "subject", "pid", "sid", "record"].contains(&n.as_str())
}

/// Common codes for "missing" in survey data.
const MISSING_CODES: [f64; 12] = [-99.0, -98.0, -97.0, -9.0, -8.0, -1.0, 99.0, 98.0, 999.0, 998.0, 9999.0, 99999.0];

pub fn check(ds: &Dataset) -> Health {
    let n = ds.n_rows();
    let mut vars = Vec::new();
    let mut findings = Vec::new();
    let mut few: Vec<String> = Vec::new();
    let mut two: Vec<String> = Vec::new();
    for (i, var) in ds.variables.iter().enumerate() {
        let name = var.name.clone();
        match &ds.columns[i] {
            Column::Numeric(v) => {
                let missing = v.iter().filter(|x| x.is_none()).count();
                let user = v.iter().filter(|x| x.is_some_and(|y| var.is_user_missing(y))).count();
                let vals: Vec<f64> = v.iter().flatten().copied().filter(|y| !var.is_user_missing(*y)).collect();
                let mut uniq: Vec<u64> = vals.iter().map(|x| x.to_bits()).collect();
                uniq.sort_unstable();
                uniq.dedup();
                let (min, max) = (vals.iter().copied().reduce(f64::min), vals.iter().copied().reduce(f64::max));
                vars.push(VarHealth { name: name.clone(), kind: var.date.map_or("numeric", |k| k.words()), measure: var.measure, valid: vals.len(), missing, user_missing: user, unique: uniq.len(), min, max, dates: var.date.and_then(|_| Some((var.number_text(min?), var.number_text(max?)))) });
                if vals.is_empty() {
                    findings.push(Finding { kind: "empty", level: "review", variables: vec![name.clone()], message: format!("{name} has no valid values."), cases: Vec::new(), fix: None, other: None });
                    continue;
                }
                if uniq.len() == 1 && n > 1 {
                    findings.push(Finding { kind: "constant", level: "note", variables: vec![name.clone()], message: format!("{name} has the same value ({}) in every case with a value; it can't explain differences.", var.number_text(vals[0])), cases: Vec::new(), fix: None, other: None });
                }
                // The checks below are of numbers: codes, identifiers and outliers.
                if var.date.is_some() {
                    continue;
                }
                // Likely missing-value codes: a common code, not marked missing, sitting outside the other values.
                let others: Vec<f64> = vals.iter().copied().filter(|x| !MISSING_CODES.contains(x)).collect();
                let mut flagged: Vec<f64> = Vec::new();
                if !others.is_empty() {
                    let (lo, hi) = (others.iter().copied().fold(f64::INFINITY, f64::min), others.iter().copied().fold(f64::NEG_INFINITY, f64::max));
                    let span = (hi - lo).max(1.0);
                    let mut codes: Vec<f64> = MISSING_CODES.iter().copied().filter(|c| vals.contains(c) && (*c < lo - 0.5 * span || *c > hi + 0.5 * span)).collect();
                    codes.sort_by(f64::total_cmp);
                    if !codes.is_empty() {
                        flagged = codes.clone();
                        let rows: Vec<usize> = (0..n).filter(|&r| v[r].is_some_and(|y| codes.contains(&y))).collect();
                        findings.push(Finding {
                            kind: "missing_codes",
                            level: "review",
                            variables: vec![name.clone()],
                            message: format!(
                                "{name} has {} case{} coded {}, far outside its other values ({} to {}); these look like missing-value codes but are counted as data.",
                                rows.len(),
                                if rows.len() == 1 { "" } else { "s" },
                                codes.iter().map(|c| var.value_label(*c).map_or_else(|| format_code(*c), |l| format!("{} ({l})", format_code(*c)))).collect::<Vec<_>>().join(", "),
                                format_code(lo),
                                format_code(hi)
                            ),
                            cases: first20(rows.into_iter()),
                            fix: Some(Fix::MarkMissing { name: name.clone(), codes }), other: None
                        });
                    }
                }
                // Values without a label in a labeled variable.
                if !var.value_labels.is_empty() && var.measure != Measure::Scale {
                    let mut bad: Vec<f64> = vals.iter().copied().filter(|x| var.value_label(*x).is_none()).collect();
                    bad.sort_by(f64::total_cmp);
                    bad.dedup();
                    if !bad.is_empty() {
                        let rows: Vec<usize> = (0..n).filter(|&r| v[r].is_some_and(|y| !var.is_user_missing(y) && var.value_label(y).is_none())).collect();
                        findings.push(Finding {
                            kind: "unlabeled",
                            level: "review",
                            variables: vec![name.clone()],
                            message: format!("{name} has value labels, but {} case{} hold{} codes without one ({}): typing errors, or labels still to add?", rows.len(), if rows.len() == 1 { "" } else { "s" }, if rows.len() == 1 { "s" } else { "" }, bad.iter().take(10).map(|c| format_code(*c)).collect::<Vec<_>>().join(", ")),
                            cases: first20(rows.into_iter()),
                            fix: None, other: None
                        });
                    }
                }
                // Identifiers.
                if id_like_name(&name) && uniq.len() < vals.len() {
                    dup_finding(&mut findings, &name, (0..n).map(|r| v[r].map(|x| x.to_bits().to_string())).collect());
                }
                let coded = two_codes(&vals) || few_codes(&vals);
                if var.measure == Measure::Scale && two_codes(&vals) {
                    two.push(name.clone());
                } else if var.measure == Measure::Scale && few_codes(&vals) {
                    few.push(name.clone());
                }
                let id = looks_like_identifier(&name, &vals);
                if var.measure == Measure::Scale && !coded && !id {
                    // Values already reported as likely missing codes are left out here.
                    let rest: Vec<f64> = vals.iter().copied().filter(|x| !flagged.contains(x)).collect();
                    let cells: Vec<Option<f64>> = v.iter().map(|x| x.filter(|y| !flagged.contains(y))).collect();
                    if let Some(f) = outliers(&name, var, &cells, &rest) {
                        findings.push(f);
                    }
                }
                if var.measure == Measure::Scale && id {
                    findings.push(Finding { kind: "identifier", level: "note", variables: vec![name.clone()], message: format!("{name} looks like an identifier (a different whole number for nearly every case) but is measured as scale, so it could be averaged by mistake."), cases: Vec::new(), fix: Some(Fix::SetMeasure { name: name.clone(), measure: Measure::Nominal }), other: None });
                }
            }
            Column::Text(v) => {
                let missing = v.iter().filter(|x| x.is_none()).count();
                let vals: Vec<&str> = v.iter().flatten().map(String::as_str).collect();
                let mut uniq: Vec<&str> = vals.clone();
                uniq.sort_unstable();
                uniq.dedup();
                vars.push(VarHealth { name: name.clone(), kind: "text", measure: var.measure, valid: vals.len(), missing, user_missing: 0, unique: uniq.len(), min: None, max: None, dates: None });
                if vals.is_empty() {
                    findings.push(Finding { kind: "empty", level: "review", variables: vec![name.clone()], message: format!("{name} has no values."), cases: Vec::new(), fix: None, other: None });
                    continue;
                }
                if uniq.len() == 1 && n > 1 {
                    findings.push(Finding { kind: "constant", level: "note", variables: vec![name.clone()], message: format!("{name} is \"{}\" in every case with a value.", uniq[0]), cases: Vec::new(), fix: None, other: None });
                }
                // Numbers stored as text.
                let numeric = vals.iter().filter(|t| t.trim().parse::<f64>().is_ok_and(f64::is_finite)).count();
                if numeric * 10 >= vals.len() * 9 && numeric > 0 {
                    let bad: Vec<usize> = (0..n).filter(|&r| v[r].as_ref().is_some_and(|t| !t.trim().parse::<f64>().is_ok_and(f64::is_finite))).collect();
                    findings.push(Finding {
                        kind: "numbers_as_text",
                        level: "review",
                        variables: vec![name.clone()],
                        message: if bad.is_empty() { format!("{name} holds numbers stored as text, so it can't be used where numbers are needed.") } else { format!("{name} is mostly numbers stored as text; {} case{} hold{} text that isn't a number.", bad.len(), if bad.len() == 1 { "" } else { "s" }, if bad.len() == 1 { "s" } else { "" }) },
                        cases: first20(bad.into_iter()),
                        fix: Some(Fix::ToNumeric { name: name.clone() }), other: None
                    });
                }
                // Spellings that differ only in case or spaces.
                let mut groups: HashMap<String, Vec<&str>> = HashMap::new();
                for u in &uniq {
                    groups.entry(u.trim().to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")).or_default().push(u);
                }
                let mut clash: Vec<String> = groups.values().filter(|g| g.len() > 1).map(|g| g.iter().map(|s| format!("\"{s}\"")).collect::<Vec<_>>().join(" / ")).collect();
                clash.sort();
                if !clash.is_empty() {
                    findings.push(Finding { kind: "spellings", level: "review", variables: vec![name.clone()], message: format!("{name} has categories that differ only in capitals or spaces, so they count as different categories: {}.", clash.into_iter().take(5).collect::<Vec<_>>().join("; ")), cases: Vec::new(), fix: None, other: None });
                }
                if id_like_name(&name) && uniq.len() < vals.len() {
                    dup_finding(&mut findings, &name, v.to_vec());
                }
            }
        }
    }
    // Duplicate cases: identical in every variable.
    if n > 1 && !ds.variables.is_empty() {
        let mut seen: HashMap<String, usize> = HashMap::new();
        let mut dups = Vec::new();
        for r in 0..n {
            let key: String = ds.columns.iter().map(|c| match c {
                Column::Numeric(v) => v[r].map_or("·".to_string(), |x| x.to_bits().to_string()),
                Column::Text(v) => v[r].clone().unwrap_or_else(|| "·".into()),
            }).collect::<Vec<_>>().join("\u{1f}");
            if seen.insert(key, r).is_some() {
                dups.push(r);
            }
        }
        if !dups.is_empty() {
            findings.push(Finding { kind: "duplicate_cases", level: "review", variables: Vec::new(), message: format!("{} case{} repeat{} an earlier case exactly, in every variable. Check whether they were entered twice; nothing is removed.", dups.len(), if dups.len() == 1 { "" } else { "s" }, if dups.len() == 1 { "s" } else { "" }), cases: first20(dups.into_iter()), fix: None, other: None });
        }
    }
    if !two.is_empty() {
        let one = two.len() == 1;
        findings.push(Finding {
            kind: "two_codes",
            level: "note",
            variables: two.clone(),
            message: format!(
                "{} {} just two whole numbers and {} measured as scale; two categories (yes and no, two groups) are nominal. The choice matters to decision trees, forests and boosting: an outcome that isn't scale is classified, and a nominal predictor is split by category.",
                two.join(", "),
                if one { "holds" } else { "hold" },
                if one { "is" } else { "are" },
            ),
            cases: Vec::new(),
            fix: Some(Fix::SetMeasures { names: two, measure: Measure::Nominal }), other: None
        });
    }
    // One finding for each variable, with both measures to choose from: a rating is ordinal but a set of categories
    // (gender, employment) is nominal, and only the user knows which a variable is.
    for name in few {
        let var = ds.variable(&name).expect("a variable just checked");
        let labels = if var.value_labels.is_empty() { String::new() } else { format!(" (labelled {})", var.value_labels.iter().take(3).map(|l| format!("{} = {}", format_code(l.value), l.label)).collect::<Vec<_>>().join(", ") + if var.value_labels.len() > 3 { ", …" } else { "" }) };
        findings.push(Finding {
            kind: "few_codes",
            level: "note",
            variables: vec![name.clone()],
            message: format!(
                "{name} holds a few whole numbers{labels} and is measured as scale. If it is a rating (such as 1 to 5), ordinal fits better; if its codes are categories with no order, nominal; a count stays scale. The choice matters to decision trees, forests and boosting (an outcome that isn't scale is classified) and to the estimator Confirmatory Factor Analysis starts with.",
            ),
            cases: Vec::new(),
            fix: Some(Fix::SetMeasure { name: name.clone(), measure: Measure::Ordinal }),
            other: Some(Fix::SetMeasure { name, measure: Measure::Nominal }),
        });
    }
    Health { rows: n, variables: vars, findings }
}

/// Values far from the rest of a scale variable: beyond three interquartile ranges below the first quartile or above
/// the third (Tukey's "far out" fences), in 20 cases or more. They are reported for a look, never removed.
fn outliers(name: &str, var: &Variable, v: &[Option<f64>], vals: &[f64]) -> Option<Finding> {
    if vals.len() < 20 {
        return None;
    }
    let mut s = vals.to_vec();
    s.sort_by(f64::total_cmp);
    let q = |p: f64| {
        let h = (s.len() - 1) as f64 * p;
        let (i, f) = (h.floor() as usize, h.fract());
        s[i] + f * (s[(i + 1).min(s.len() - 1)] - s[i])
    };
    let (q1, q3) = (q(0.25), q(0.75));
    let iqr = q3 - q1;
    if !(iqr > 0.0) {
        return None;
    }
    let (lo, hi) = (q1 - 3.0 * iqr, q3 + 3.0 * iqr);
    let far = |y: f64| !var.is_user_missing(y) && (y < lo || y > hi);
    let rows: Vec<usize> = (0..v.len()).filter(|&r| v[r].is_some_and(far)).collect();
    if rows.is_empty() {
        return None;
    }
    let mut shown: Vec<f64> = rows.iter().filter_map(|&r| v[r]).collect();
    shown.sort_by(|a, b| b.abs().total_cmp(&a.abs()));
    shown.dedup();
    let k = rows.len();
    Some(Finding {
        kind: "outliers",
        level: "review",
        variables: vec![name.to_string()],
        message: format!(
            "{name} has {k} case{} far from the rest ({}{}), beyond three interquartile ranges of the middle half ({} to {}). Check that {}; nothing is removed.",
            if k == 1 { "" } else { "s" },
            shown.iter().take(5).map(|x| var.number_text(*x)).collect::<Vec<_>>().join(", "),
            if shown.len() > 5 { ", …" } else { "" },
            var.number_text(q1),
            var.number_text(q3),
            if k == 1 { "it is a real value and not a typing error" } else { "they are real values and not typing errors" },
        ),
        cases: first20(rows.into_iter()),
        fix: None,
        other: None,
    })
}

fn dup_finding(findings: &mut Vec<Finding>, name: &str, keys: Vec<Option<String>>) {
    let mut first: HashMap<&str, usize> = HashMap::new();
    let mut rows = Vec::new();
    for (r, k) in keys.iter().enumerate() {
        if let Some(k) = k {
            if first.insert(k.as_str(), r).is_some() {
                rows.push(r);
            }
        }
    }
    if !rows.is_empty() {
        findings.push(Finding { kind: "duplicate_ids", level: "review", variables: vec![name.to_string()], message: format!("{name} looks like an identifier, but {} case{} repeat{} an earlier value.", rows.len(), if rows.len() == 1 { "" } else { "s" }, if rows.len() == 1 { "s" } else { "" }), cases: first20(rows.into_iter()), fix: None, other: None });
    }
}

/// What a fix would change: a summary, and up to 50 example changes (case, old, new).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FixPreview {
    pub summary: String,
    pub changes: Vec<(usize, String, String)>,
    pub count: usize,
}

/// Previews a fix, or with `apply` makes it.
pub fn fix(ds: &mut Dataset, f: &Fix, apply: bool) -> Result<FixPreview> {
    match f {
        Fix::ToNumeric { name } => {
            let i = ds.find(name).ok_or_else(|| Error::UnknownVariable(name.clone()))?;
            let Column::Text(v) = &ds.columns[i] else { return Err(Error::Invalid(format!("{name} already holds numbers."))) };
            let new: Vec<Option<f64>> = v.iter().map(|t| t.as_ref().and_then(|s| s.trim().parse::<f64>().ok().filter(|x| x.is_finite()))).collect();
            let lost: Vec<usize> = (0..v.len()).filter(|&r| v[r].is_some() && new[r].is_none()).collect();
            let changes = lost.iter().take(50).map(|&r| (r + 1, v[r].clone().unwrap_or_default(), "(empty)".to_string())).collect();
            let summary = format!(
                "{name} becomes a numeric variable: {} values convert{}.",
                new.iter().filter(|x| x.is_some()).count(),
                if lost.is_empty() { String::new() } else { format!(", and {} text value{} that {} not numbers become{} empty (listed)", lost.len(), if lost.len() == 1 { "" } else { "s" }, if lost.len() == 1 { "is" } else { "are" }, if lost.len() == 1 { "s" } else { "" }) }
            );
            if apply {
                ds.columns[i] = Column::Numeric(new);
                let var = &mut ds.variables[i];
                if var.measure == Measure::Nominal {
                    var.measure = Measure::Scale;
                }
            }
            Ok(FixPreview { summary, count: lost.len(), changes })
        }
        Fix::MarkMissing { name, codes } => {
            let i = ds.find(name).ok_or_else(|| Error::UnknownVariable(name.clone()))?;
            let Column::Numeric(v) = &ds.columns[i] else { return Err(Error::NotNumeric(name.clone())) };
            let rows: Vec<usize> = (0..v.len()).filter(|&r| v[r].is_some_and(|x| codes.contains(&x))).collect();
            let changes = rows.iter().take(50).map(|&r| (r + 1, format_code(v[r].unwrap_or(f64::NAN)), "user-missing".to_string())).collect();
            let summary = format!("{} become{} missing codes of {name}: {} case{} will count as missing in analyses (the values stay in the data).", codes.iter().map(|c| format_code(*c)).collect::<Vec<_>>().join(", "), if codes.len() == 1 { "s" } else { "" }, rows.len(), if rows.len() == 1 { "" } else { "s" });
            if apply {
                let var = &mut ds.variables[i];
                for c in codes {
                    if !var.missing_values.contains(c) {
                        var.missing_values.push(*c);
                    }
                }
            }
            Ok(FixPreview { summary, count: rows.len(), changes })
        }
        Fix::SetMeasures { names, measure } => {
            let word = match measure {
                Measure::Nominal => "nominal",
                Measure::Ordinal => "ordinal",
                Measure::Scale => "scale",
            };
            for name in names {
                ds.variable(name)?;
            }
            if apply {
                for name in names {
                    ds.variable_mut(name)?.measure = *measure;
                }
            }
            Ok(FixPreview { summary: format!("The measure of {} changes to {word}; the values stay as they are.", names.join(", ")), count: 0, changes: Vec::new() })
        }
        Fix::SetMeasure { name, measure } => {
            let var = ds.variable_mut(name)?;
            let word = |m: Measure| match m {
                Measure::Nominal => "nominal",
                Measure::Ordinal => "ordinal",
                Measure::Scale => "scale",
            };
            let summary = format!("The measure of {name} changes from {} to {}; its values stay as they are.", word(var.measure), word(*measure));
            if apply {
                var.measure = *measure;
            }
            Ok(FixPreview { summary, count: 0, changes: Vec::new() })
        }
    }
}

/// One cell a paste changes.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CellChange {
    pub row: usize,
    pub name: String,
    pub old: Option<String>,
    pub new: Option<String>,
    /// Why the cell is left unchanged (text that isn't a number in a numeric variable).
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PastePlan {
    pub changes: Vec<CellChange>,
    /// Cases added past the last row.
    pub new_cases: usize,
    /// Values past the last variable, left out.
    pub left_out: usize,
    pub problems: usize,
}

fn cell_text(var: &Variable, col: &Column, r: usize) -> Option<String> {
    match col {
        Column::Numeric(v) => v.get(r).copied().flatten().map(|x| var.number_text(x)),
        Column::Text(v) => v.get(r).cloned().flatten(),
    }
}

/// Plans (and with `apply`, makes) a paste of tab-separated rows at case `row`, variable `name`.
pub fn paste(ds: &mut Dataset, row: usize, name: &str, text: &str, apply: bool) -> Result<PastePlan> {
    let c0 = ds.find(name).ok_or_else(|| Error::UnknownVariable(name.to_string()))?;
    let n = ds.n_rows();
    if row > n {
        return Err(Error::Invalid(format!("There is no case {} (the data have {n}).", row + 1)));
    }
    let lines: Vec<&str> = text.trim_end_matches(['\r', '\n']).split('\n').map(|l| l.trim_end_matches('\r')).collect();
    if lines.is_empty() || (lines.len() == 1 && lines[0].is_empty()) {
        return Err(Error::Invalid("There is nothing to paste.".into()));
    }
    let nv = ds.variables.len();
    let mut changes = Vec::new();
    let (mut left_out, mut problems) = (0, 0);
    let last_row = row + lines.len();
    let new_cases = last_row.saturating_sub(n);
    for (dr, line) in lines.iter().enumerate() {
        for (dc, raw) in line.split('\t').enumerate() {
            let c = c0 + dc;
            if c >= nv {
                left_out += 1;
                continue;
            }
            let r = row + dr;
            let t = raw.trim();
            let new = if t.is_empty() { None } else { Some(t.to_string()) };
            let old = cell_text(&ds.variables[c], &ds.columns[c], r);
            let kind = ds.variables[c].date;
            let problem = match (&ds.columns[c], &new) {
                (Column::Numeric(_), Some(s)) if kind.is_some() => kind.and_then(|k| crate::dates::read(k, s, &ds.variables[c].name).err()).map(|e| format!("{e} The cell is left as it is.")),
                (Column::Numeric(_), Some(s)) if !s.parse::<f64>().is_ok_and(f64::is_finite) => Some(format!("\"{s}\" is not a number and {} is numeric; the cell is left as it is", ds.variables[c].name)),
                _ => None,
            };
            let same = match (&ds.columns[c], &old, &new) {
                (Column::Numeric(_), Some(a), Some(b)) if kind.is_some() => kind.is_some_and(|k| crate::dates::parse(k, a) == crate::dates::parse(k, b)),
                (Column::Numeric(_), Some(a), Some(b)) => a.parse::<f64>().ok() == b.parse::<f64>().ok() && a.parse::<f64>().is_ok(),
                (_, a, b) => a == b,
            };
            if problem.is_some() {
                problems += 1;
            } else if same && r < n {
                continue;
            }
            changes.push(CellChange { row: r, name: ds.variables[c].name.clone(), old, new, problem });
        }
    }
    let plan = PastePlan { changes, new_cases, left_out, problems };
    if apply {
        if new_cases > 0 {
            for col in ds.columns.iter_mut() {
                match col {
                    Column::Numeric(v) => v.extend(std::iter::repeat_n(None, new_cases)),
                    Column::Text(v) => v.extend(std::iter::repeat_n(None, new_cases)),
                }
            }
        }
        for ch in &plan.changes {
            if ch.problem.is_some() {
                continue;
            }
            let c = ds.find(&ch.name).expect("planned");
            let kind = ds.variables[c].date;
            match &mut ds.columns[c] {
                Column::Numeric(v) => v[ch.row] = ch.new.as_ref().and_then(|s| kind.map_or_else(|| s.parse::<f64>().ok(), |k| crate::dates::parse(k, s))),
                Column::Text(v) => v[ch.row] = ch.new.clone(),
            }
        }
    }
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifier_names() {
        for n in ["id", "ResponseId", "StudentID", "participant_id", "pid"] {
            assert!(id_like_name(n), "{n}");
        }
        for n in ["score", "Rapids", "Paidup"] {
            assert!(!id_like_name(n), "{n}");
        }
        // Unique whole numbers not in a run, under a name such as ResponseId.
        let vals: Vec<f64> = (0..50).map(|i| (1000 + i * 37) as f64).collect();
        assert!(looks_like_identifier("ResponseId", &vals));
        assert!(!looks_like_identifier("income", &vals));
    }
}
