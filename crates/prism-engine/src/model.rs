//! Datasets and variables.
//!
//! A dataset is a set of equally long columns, one per variable. Numeric cells are `Option<f64>`: `None` is system
//! missing (an empty cell). User-missing codes (such as -99 for "refused") stay in the data as numbers and are listed on
//! the variable, so they can be shown, reported and switched off, but never silently used as real values (MIG-03).

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::dates::{self, DateKind};
use crate::error::{Error, Result};

/// The level of measurement shown in Variable View.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Measure {
    Nominal,
    Ordinal,
    Scale,
}

/// What a variable is for in an analysis (DAT-02): a hint that can fill a dialog's boxes, never a model imposed. Kept
/// apart from the storage type (numeric or text) and the measure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Outcome,
    Predictor,
    Factor,
    Id,
    Weight,
    Cluster,
    Time,
    Unused,
}

impl Role {
    pub const ALL: [Role; 8] = [Role::Outcome, Role::Predictor, Role::Factor, Role::Id, Role::Weight, Role::Cluster, Role::Time, Role::Unused];

    /// The word Variable View shows and a .sav file's attribute holds.
    pub fn word(self) -> &'static str {
        match self {
            Role::Outcome => "outcome",
            Role::Predictor => "predictor",
            Role::Factor => "factor",
            Role::Id => "id",
            Role::Weight => "weight",
            Role::Cluster => "cluster",
            Role::Time => "time",
            Role::Unused => "unused",
        }
    }

    pub fn from_word(s: &str) -> Option<Role> {
        Role::ALL.into_iter().find(|r| r.word().eq_ignore_ascii_case(s.trim()))
    }
}

/// One column of data.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "values", rename_all = "snake_case")]
pub enum Column {
    Numeric(Vec<Option<f64>>),
    Text(Vec<Option<String>>),
}

impl Column {
    pub fn len(&self) -> usize {
        match self {
            Column::Numeric(v) => v.len(),
            Column::Text(v) => v.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// A label for one value of a variable, stored by its code ("1" means "Female").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ValueLabel {
    pub value: f64,
    pub label: String,
}

/// A variable: its stable ID, name, label, measure, value labels and user-missing codes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Variable {
    /// Stable for the life of the dataset; renaming a variable keeps its ID, so results stay linked to it.
    pub id: u32,
    pub name: String,
    pub label: String,
    pub measure: Measure,
    pub value_labels: Vec<ValueLabel>,
    /// Codes that mean "missing" for this variable (user-missing), kept apart from empty cells (system missing).
    pub missing_values: Vec<f64>,
    /// Ranges of codes that mean "missing", inclusive at both ends (from files that declare them, such as .sav).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing_ranges: Vec<(f64, f64)>,
    /// The numbers are dates or times (dates.rs). Its column is numeric here, and ISO text in a project file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<DateKind>,
    /// What the variable is for (outcome, predictor, ID...), when the user said; optional members of a project's
    /// variable (CORE-REQUESTS R8), copied in the operation record too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
    /// The unit of measurement ("cm", "USD", "minutes"), shown beside the label.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub units: String,
    /// The user's notes on the variable: how it was collected, a caution, a source.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
}

impl Variable {
    /// The label if there is one, otherwise the name. This is what output shows.
    pub fn display_name(&self) -> &str {
        if self.label.trim().is_empty() {
            &self.name
        } else {
            &self.label
        }
    }

    pub fn value_label(&self, value: f64) -> Option<&str> {
        self.value_labels.iter().find(|l| l.value == value).map(|l| l.label.as_str())
    }

    /// The value label, or the value itself written without a needless ".0".
    pub fn value_text(&self, value: f64) -> String {
        match self.value_label(value) {
            Some(l) => l.to_string(),
            None => self.number_text(value),
        }
    }

    /// A value as it is shown without its label: a date as a date, a number without a needless ".0".
    pub fn number_text(&self, value: f64) -> String {
        match self.date {
            Some(k) => dates::format(k, value),
            None => format_code(value),
        }
    }

    pub fn is_user_missing(&self, value: f64) -> bool {
        self.missing_values.contains(&value) || self.missing_ranges.iter().any(|(lo, hi)| (*lo..=*hi).contains(&value))
    }
}

/// Writes a category code the way a person would type it: 1, not 1.0.
pub fn format_code(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

/// What a numeric cell holds once missing-value codes are taken into account.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NumericCell {
    /// An empty cell.
    SystemMissing,
    /// A value listed as a missing code on the variable.
    UserMissing(f64),
    Value(f64),
}

/// Checks a variable name: a letter first, then letters, digits or underscores, at most 64 characters.
pub fn valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if c.is_alphabetic() => {}
        _ => return false,
    }
    name.chars().count() <= 64 && chars.all(|c| c.is_alphanumeric() || c == '_')
}

/// A dataset's columns. Each is shared between copies of the dataset (Undo keeps one copy per change) and copied only
/// when a copy changes it, so editing one cell copies one column, not the whole dataset. Reading and writing look like
/// a `Vec<Column>`: `columns[i]`, `&mut columns[i]`, `iter()`, `push`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Columns(Vec<Arc<Column>>);

fn shared(c: &Arc<Column>) -> &Column {
    c
}

fn own(c: &mut Arc<Column>) -> &mut Column {
    Arc::make_mut(c)
}

impl Columns {
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn first(&self) -> Option<&Column> {
        self.0.first().map(shared)
    }

    pub fn get(&self, i: usize) -> Option<&Column> {
        self.0.get(i).map(shared)
    }

    pub fn get_mut(&mut self, i: usize) -> Option<&mut Column> {
        self.0.get_mut(i).map(own)
    }

    pub fn iter(&self) -> std::iter::Map<std::slice::Iter<'_, Arc<Column>>, fn(&Arc<Column>) -> &Column> {
        self.0.iter().map(shared)
    }

    /// Every column, each made this copy's own: use only to change them all.
    pub fn iter_mut(&mut self) -> std::iter::Map<std::slice::IterMut<'_, Arc<Column>>, fn(&mut Arc<Column>) -> &mut Column> {
        self.0.iter_mut().map(own)
    }

    pub fn push(&mut self, c: Column) {
        self.0.push(Arc::new(c));
    }

    /// Whether column `i` here and column `j` of `other` are one shared copy (so certainly the same values).
    pub fn shares(&self, i: usize, other: &Columns, j: usize) -> bool {
        Arc::ptr_eq(&self.0[i], &other.0[j])
    }

    /// Column `i` of `other`, shared rather than copied.
    pub(crate) fn push_from(&mut self, other: &Columns, i: usize) {
        self.0.push(Arc::clone(&other.0[i]));
    }

    /// Replaces a column (without copying the old one, as `columns[i] = c` would when it is shared).
    pub fn set(&mut self, i: usize, c: Column) {
        self.0[i] = Arc::new(c);
    }

    pub fn insert(&mut self, i: usize, c: Column) {
        self.0.insert(i, Arc::new(c));
    }

    pub fn remove(&mut self, i: usize) -> Column {
        Arc::unwrap_or_clone(self.0.remove(i))
    }

    pub fn pop(&mut self) -> Option<Column> {
        self.0.pop().map(Arc::unwrap_or_clone)
    }

    pub fn swap(&mut self, a: usize, b: usize) {
        self.0.swap(a, b);
    }

    pub fn truncate(&mut self, n: usize) {
        self.0.truncate(n);
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// Whether two datasets hold the very same column (the same shared copy), as after an undo copy that left it alone.
    pub fn same(&self, other: &Columns, i: usize) -> bool {
        matches!((self.0.get(i), other.0.get(i)), (Some(a), Some(b)) if Arc::ptr_eq(a, b))
    }
}

impl std::ops::Index<usize> for Columns {
    type Output = Column;
    fn index(&self, i: usize) -> &Column {
        &self.0[i]
    }
}

impl std::ops::IndexMut<usize> for Columns {
    fn index_mut(&mut self, i: usize) -> &mut Column {
        Arc::make_mut(&mut self.0[i])
    }
}

impl<'a> IntoIterator for &'a Columns {
    type Item = &'a Column;
    type IntoIter = std::iter::Map<std::slice::Iter<'a, Arc<Column>>, fn(&Arc<Column>) -> &Column>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<'a> IntoIterator for &'a mut Columns {
    type Item = &'a mut Column;
    type IntoIter = std::iter::Map<std::slice::IterMut<'a, Arc<Column>>, fn(&mut Arc<Column>) -> &mut Column>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}

impl FromIterator<Column> for Columns {
    fn from_iter<I: IntoIterator<Item = Column>>(it: I) -> Self {
        Columns(it.into_iter().map(Arc::new).collect())
    }
}

impl From<Vec<Column>> for Columns {
    fn from(v: Vec<Column>) -> Self {
        v.into_iter().collect()
    }
}

impl Serialize for Columns {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.collect_seq(self.iter())
    }
}

impl<'de> Deserialize<'de> for Columns {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        Vec::<Column>::deserialize(d).map(Columns::from)
    }
}

/// A rectangular dataset.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "DatasetFile", into = "DatasetFile")]
pub struct Dataset {
    pub name: String,
    pub variables: Vec<Variable>,
    pub columns: Columns,
    next_id: u32,
}

/// A dataset as a project file holds it: date variables as ISO text, so a reader that doesn't know their kind shows the
/// dates as text and nothing is lost (dates.rs).
#[derive(Clone, Serialize, Deserialize)]
struct DatasetFile {
    name: String,
    variables: Vec<Variable>,
    columns: Columns,
    next_id: u32,
}

impl From<Dataset> for DatasetFile {
    fn from(mut d: Dataset) -> Self {
        for i in 0..d.variables.len().min(d.columns.len()) {
            if let (Some(k), Column::Numeric(v)) = (d.variables[i].date, &d.columns[i]) {
                let text = dates::to_text(k, v);
                d.columns.set(i, Column::Text(text));
            }
        }
        DatasetFile { name: d.name, variables: d.variables, columns: d.columns, next_id: d.next_id }
    }
}

impl From<DatasetFile> for Dataset {
    fn from(f: DatasetFile) -> Self {
        let mut d = Dataset { name: f.name, variables: f.variables, columns: f.columns, next_id: f.next_id };
        for i in 0..d.variables.len().min(d.columns.len()) {
            if let (Some(k), Column::Text(t)) = (d.variables[i].date, &d.columns[i]) {
                match dates::from_text(k, t) {
                    Some(v) => d.columns.set(i, Column::Numeric(v)),
                    // Text that isn't dates stays text: the file was changed elsewhere, and its values are kept.
                    None => d.variables[i].date = None,
                }
            }
        }
        d
    }
}

impl Dataset {
    pub fn new(name: impl Into<String>) -> Self {
        Dataset { name: name.into(), variables: Vec::new(), columns: Columns::default(), next_id: 1 }
    }

    /// The ID the next new variable will get.
    pub fn next_id(&self) -> u32 {
        self.next_id
    }

    /// A dataset from its parts, as a data version rebuilds one (versions.rs); check it before use.
    pub(crate) fn from_parts(name: String, variables: Vec<Variable>, columns: Columns, next_id: u32) -> Self {
        Dataset { name, variables, columns, next_id }
    }

    pub fn n_rows(&self) -> usize {
        self.columns.first().map_or(0, Column::len)
    }

    /// Whether the dataset holds together, as one read from a project file must: one column per variable, every column
    /// the same length, valid and distinct names, distinct IDs, and finite codes in the value labels and missing values.
    pub fn check(&self) -> Result<()> {
        let bad = |m: String| Err(Error::Invalid(m));
        if self.variables.len() != self.columns.len() {
            return bad(format!("it lists {} variables but holds {} columns", self.variables.len(), self.columns.len()));
        }
        let n = self.n_rows();
        let mut names = std::collections::HashSet::new();
        let mut ids = std::collections::HashSet::new();
        for (v, c) in self.variables.iter().zip(&self.columns) {
            if c.len() != n {
                return bad(format!("{} has {} cases where the others have {n}", v.name, c.len()));
            }
            if !valid_name(&v.name) || !names.insert(v.name.to_ascii_lowercase()) {
                return bad(format!("the variable name {:?} isn't valid or is used twice", v.name));
            }
            if !ids.insert(v.id) {
                return bad(format!("two variables share the number {}", v.id));
            }
            if v.value_labels.iter().any(|l| !l.value.is_finite()) || v.missing_values.iter().any(|m| !m.is_finite()) || v.missing_ranges.iter().any(|(a, b)| !a.is_finite() || !b.is_finite()) {
                return bad(format!("{} has a value label or missing code that isn't a number", v.name));
            }
        }
        Ok(())
    }

    /// Adds a variable with its data and returns its new ID. Numeric columns start as scale, text as nominal.
    pub fn add_variable(&mut self, name: &str, column: Column) -> Result<u32> {
        if !valid_name(name) {
            return Err(Error::InvalidName(name.to_string()));
        }
        if self.find(name).is_some() {
            return Err(Error::DuplicateVariable(name.to_string()));
        }
        if !self.columns.is_empty() && column.len() != self.n_rows() {
            return Err(Error::RowCount { expected: self.n_rows(), got: column.len() });
        }
        if self.next_id == 0 {
            self.next_id = 1;
        }
        let id = self.next_id;
        self.next_id += 1;
        let measure = match column {
            Column::Numeric(_) => Measure::Scale,
            Column::Text(_) => Measure::Nominal,
        };
        self.variables.push(Variable { id, name: name.to_string(), label: String::new(), measure, value_labels: Vec::new(), missing_values: Vec::new(), missing_ranges: Vec::new(), date: None, role: None, units: String::new(), notes: String::new() });
        self.columns.push(column);
        Ok(id)
    }

    /// Finds a variable by name, ignoring case (names are unique ignoring case).
    pub fn find(&self, name: &str) -> Option<usize> {
        self.variables.iter().position(|v| v.name.eq_ignore_ascii_case(name))
    }

    pub fn variable(&self, name: &str) -> Result<&Variable> {
        self.find(name).map(|i| &self.variables[i]).ok_or_else(|| Error::UnknownVariable(name.to_string()))
    }

    pub fn variable_mut(&mut self, name: &str) -> Result<&mut Variable> {
        match self.find(name) {
            Some(i) => Ok(&mut self.variables[i]),
            None => Err(Error::UnknownVariable(name.to_string())),
        }
    }

    /// The numeric cells of a variable, each classified as a value, user-missing or system missing.
    pub fn numeric_cells(&self, name: &str) -> Result<Vec<NumericCell>> {
        let i = self.find(name).ok_or_else(|| Error::UnknownVariable(name.to_string()))?;
        let var = &self.variables[i];
        match &self.columns[i] {
            Column::Numeric(values) => Ok(values
                .iter()
                .map(|v| match v {
                    None => NumericCell::SystemMissing,
                    Some(x) if var.is_user_missing(*x) => NumericCell::UserMissing(*x),
                    Some(x) => NumericCell::Value(*x),
                })
                .collect()),
            Column::Text(_) => Err(Error::NotNumeric(var.name.clone())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_shares_the_columns_it_does_not_change() {
        let mut a = Dataset::new("t");
        a.add_variable("x", Column::Numeric(vec![Some(1.0), Some(2.0)])).unwrap();
        a.add_variable("y", Column::Numeric(vec![Some(3.0), Some(4.0)])).unwrap();
        a.add_variable("s", Column::Text(vec![Some("a".into()), None])).unwrap();
        let before = a.clone();
        if let Column::Numeric(v) = &mut a.columns[1] {
            v[0] = Some(9.0);
        }
        assert!(a.columns.same(&before.columns, 0) && a.columns.same(&before.columns, 2), "untouched columns stay shared");
        assert!(!a.columns.same(&before.columns, 1), "the edited column is this copy's own");
        assert_eq!(before.columns[1], Column::Numeric(vec![Some(3.0), Some(4.0)]), "the copy kept the old values");
        assert_eq!(a.columns[1], Column::Numeric(vec![Some(9.0), Some(4.0)]));
        // Saved and read back as a plain list of columns.
        let json = serde_json::to_string(&a).unwrap();
        assert_eq!(serde_json::from_str::<Dataset>(&json).unwrap(), a);
    }
}
