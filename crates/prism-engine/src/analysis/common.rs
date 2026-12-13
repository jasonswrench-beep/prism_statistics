//! What the analyses share: reading a variable's cells with missing values told apart, categories of a grouping
//! variable (numeric codes or text), counting why cases were left out, table cells, and the diagnostics most tests carry.

use crate::error::{Error, Result};
use crate::model::{format_code, Column, Dataset, NumericCell};
use crate::result::{
    CaseAccounting, Cell, Diagnostic, DiagnosticState, Exclusion, Field, ResultBundle, Status, Table,
};

/// One case's value for one variable.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Slot<T> {
    Valid(T),
    Empty,
    UserMissing,
}

impl<T: Copy> Slot<T> {
    pub fn value(&self) -> Option<T> {
        match self {
            Slot::Valid(v) => Some(*v),
            _ => None,
        }
    }
}

/// The largest size of value an analysis takes: squares and cross-products of larger ones overflow (10^308), which
/// would turn a standard deviation or a sum of squares into infinity.
pub const MAX_MAGNITUDE: f64 = 1e100;

/// The cells of a numeric variable. Text variables are refused with a plain message, and so are values too large to
/// compute with ([`MAX_MAGNITUDE`]).
pub fn numeric(ds: &Dataset, name: &str) -> Result<Vec<Slot<f64>>> {
    let cells: Vec<Slot<f64>> = ds
        .numeric_cells(name)?
        .into_iter()
        .map(|c| match c {
            NumericCell::Value(v) => Slot::Valid(v),
            NumericCell::SystemMissing => Slot::Empty,
            NumericCell::UserMissing(_) => Slot::UserMissing,
        })
        .collect();
    if let Some(big) = cells.iter().filter_map(Slot::value).find(|v| v.abs() > MAX_MAGNITUDE) {
        let shown = ds.variable(name).map(|v| v.display_name().to_string()).unwrap_or_else(|_| name.to_string());
        return Err(Error::Invalid(format!("{shown} holds values as large as {big:.3e}, too large to compute with accurately (the limit is 1e100). Rescale it, for example by dividing it by a power of ten with Transform › Compute Variable, and run the analysis again.")));
    }
    Ok(cells)
}

/// The first of these columns whose values are all the same (or that has none), by its label: such a variable has no
/// variance, so no correlation, standardized coefficient or R² can be computed with it.
pub fn constant<'a>(cols: &[Vec<f64>], labels: &'a [String]) -> Option<&'a str> {
    cols.iter().zip(labels).find(|(c, _)| c.first().is_none_or(|f| c.iter().all(|v| v == f))).map(|(_, l)| l.as_str())
}

/// The plain reason for [`constant`].
pub fn constant_reason(label: &str) -> String {
    format!("{label} has the same value for every case used, so it has no variance and the analysis can't be computed with it. Leave it out, or check that the right variable and cases were chosen.")
}

/// One category of a grouping variable: its code (numeric variables) or its text, and the label output shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Level {
    pub code: Option<f64>,
    pub label: String,
}

impl Level {
    /// How the category is written in settings and fields: the code, or the text itself.
    pub fn key(&self) -> String {
        self.code.map_or_else(|| self.label.clone(), format_code)
    }
}

/// More categories than this and the variable is not a grouping variable.
pub const MAX_LEVELS: usize = 50;

/// The categories of a variable and each case's category. Numeric variables are grouped by code (in code order, labeled
/// with their value labels); text variables by their text (in alphabetical order).
pub fn categories(ds: &Dataset, name: &str) -> Result<(Vec<Slot<usize>>, Vec<Level>)> {
    categories_up_to(ds, name, MAX_LEVELS)
}

/// The clusters of a multilevel model (people, teams, schools): as `categories`, with no limit on how many there are,
/// since a longitudinal study or a large survey has hundreds.
pub fn clusters(ds: &Dataset, name: &str) -> Result<(Vec<Slot<usize>>, Vec<Level>)> {
    categories_up_to(ds, name, usize::MAX)
}

fn categories_up_to(ds: &Dataset, name: &str, max: usize) -> Result<(Vec<Slot<usize>>, Vec<Level>)> {
    let i = ds
        .find(name)
        .ok_or_else(|| Error::UnknownVariable(name.to_string()))?;
    let var = &ds.variables[i];
    let (slots, levels) = match &ds.columns[i] {
        Column::Numeric(_) => {
            let cells = numeric(ds, name)?;
            let mut codes: Vec<f64> = cells.iter().filter_map(Slot::value).collect();
            codes.sort_by(f64::total_cmp);
            codes.dedup();
            let slots = cells
                .iter()
                .map(|c| match c {
                    Slot::Valid(v) => Slot::Valid(
                        codes
                            .iter()
                            .position(|k| k == v)
                            .expect("every valid code is listed"),
                    ),
                    Slot::Empty => Slot::Empty,
                    Slot::UserMissing => Slot::UserMissing,
                })
                .collect();
            (
                slots,
                codes
                    .iter()
                    .map(|&c| Level {
                        code: Some(c),
                        label: var.value_text(c),
                    })
                    .collect::<Vec<_>>(),
            )
        }
        Column::Text(values) => {
            let mut texts: Vec<&str> = values
                .iter()
                .flatten()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .collect();
            texts.sort_unstable();
            texts.dedup();
            let slots = values
                .iter()
                .map(|v| match v.as_deref().map(str::trim) {
                    Some(s) if !s.is_empty() => Slot::Valid(
                        texts
                            .iter()
                            .position(|t| *t == s)
                            .expect("every text is listed"),
                    ),
                    _ => Slot::Empty,
                })
                .collect();
            (
                slots,
                texts
                    .iter()
                    .map(|t| Level {
                        code: None,
                        label: t.to_string(),
                    })
                    .collect(),
            )
        }
    };
    if levels.len() > max {
        return Err(Error::Invalid(format!(
            "{} has {} different values, which is too many to be a grouping variable.",
            var.display_name(),
            levels.len()
        )));
    }
    Ok((slots, levels))
}

/// Counts the reasons cases were left out, keeping the order in which they first appear.
#[derive(Debug, Default, Clone)]
pub struct Tally(Vec<(String, usize)>);

impl Tally {
    pub fn add(&mut self, reason: impl Into<String>) {
        let reason = reason.into();
        match self.0.iter_mut().find(|(r, _)| *r == reason) {
            Some((_, n)) => *n += 1,
            None => self.0.push((reason, 1)),
        }
    }

    /// Adds the reason a slot is missing, if it is. Returns true when the case is to be left out.
    pub fn check<T>(&mut self, slot: &Slot<T>, role: &str) -> bool {
        match slot {
            Slot::Valid(_) => false,
            Slot::Empty => {
                self.add(format!("{role} empty"));
                true
            }
            Slot::UserMissing => {
                self.add(format!("{role} user-missing"));
                true
            }
        }
    }

    /// Lists the reasons in the order the cases are checked, not the order they first turned up, so that the same data
    /// always read the same: each reason goes by the first of `order` it starts with, and unmatched ones go last.
    pub fn in_order(mut self, order: &[&str]) -> Self {
        self.0.sort_by_key(|(r, _)| order.iter().position(|p| r.starts_with(p)).unwrap_or(order.len()));
        self
    }

    pub fn accounting(self, total: usize, analyzed: usize) -> CaseAccounting {
        CaseAccounting { by_variable: false,
            total,
            analyzed,
            excluded: self
                .0
                .into_iter()
                .map(|(reason, count)| Exclusion { reason, count })
                .collect(),
        }
    }
}

/// A result with no tables yet.
pub fn bundle(
    method_id: &str,
    method_version: u32,
    title: String,
    settings: serde_json::Value,
    cases: CaseAccounting,
    method_note: String,
) -> ResultBundle {
    ResultBundle {
        method_id: method_id.into(),
        method_version,
        title,
        settings,
        status: Status::Ok,
        cases,
        tables: Vec::new(),
        diagnostics: Vec::new(),
        method_note,
        fields: Default::default(),
        charts: Vec::new(),
    }
}

pub fn set(b: &mut ResultBundle, key: impl Into<String>, value: f64) {
    b.fields.insert(key.into(), Field::Number(value));
}

pub fn set_text(b: &mut ResultBundle, key: impl Into<String>, value: impl Into<String>) {
    b.fields.insert(key.into(), Field::Text(value.into()));
}

pub fn fail(b: &mut ResultBundle, reason: impl Into<String>) {
    b.status = Status::Failed {
        reason: reason.into(),
    };
}

pub fn text(s: impl Into<String>) -> Cell {
    Cell::Text { text: s.into() }
}

/// A number with `decimals` places, or an empty cell when it couldn't be computed.
pub fn num(value: f64, decimals: u8) -> Cell {
    if value.is_finite() {
        Cell::Number { value, decimals }
    } else {
        Cell::Empty
    }
}

/// A proportion with `decimals` places, written without a leading zero (APA), or an empty cell when it couldn't be
/// computed.
pub fn bare(value: f64, decimals: u8) -> Cell {
    if value.is_finite() {
        Cell::Bare { value, decimals }
    } else {
        Cell::Empty
    }
}

/// An interval bound: a number, or ∞ for the open end of a one-sided interval.
pub fn bound(value: f64, decimals: u8) -> Cell {
    if value.is_infinite() {
        text(if value > 0.0 { "∞" } else { "−∞" })
    } else {
        num(value, decimals)
    }
}

pub fn opt(value: Option<f64>, decimals: u8) -> Cell {
    value.map_or(Cell::Empty, |v| num(v, decimals))
}

pub fn count(value: usize) -> Cell {
    Cell::Count { value }
}

pub fn p(value: f64) -> Cell {
    if value.is_finite() {
        Cell::P { value }
    } else {
        Cell::Empty
    }
}

/// The confidence level as a heading: "95%".
pub fn level_text(level: f64) -> String {
    format!("{}%", crate::apa::num(level * 100.0, 0))
}

pub fn check_level(level: f64) -> Result<()> {
    if level > 0.0 && level < 1.0 {
        Ok(())
    } else {
        Err(Error::Invalid(
            "The confidence level must be between 0 and 100%.".into(),
        ))
    }
}

/// Below this many cases a test depends heavily on the shape of the data.
pub const SMALL: usize = 10;

/// "Sample size": review needed below [`SMALL`] cases (in the smallest group, when there are groups).
pub fn size_diagnostic(smallest: usize, detail: String) -> Diagnostic {
    // A message starts with a capital, whatever the caller wrote (PS-113).
    let mut chars = detail.chars();
    let detail: String = chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default();
    if smallest < SMALL {
        Diagnostic {
            id: "size".into(),
            title: "Sample size".into(),
            state: DiagnosticState::ReviewNeeded,
            message: format!("{detail}. With fewer than {SMALL} cases the result depends heavily on the shape of the data, so look at the values before relying on the p value."),
        }
    } else {
        Diagnostic {
            id: "size".into(),
            title: "Sample size".into(),
            state: DiagnosticState::NoConcernDetected,
            message: format!("{detail}."),
        }
    }
}

pub fn not_assessed(id: &str, title: &str, message: &str) -> Diagnostic {
    Diagnostic {
        id: id.into(),
        title: title.into(),
        state: DiagnosticState::NotAssessed,
        message: message.into(),
    }
}

/// Size, mean, SD and SE of valid values, as table cells after a label.
pub fn summary_row(label: &str, x: &[f64]) -> Vec<Cell> {
    let d = prismqda_stats::describe::descriptives(x, 0.95);
    vec![
        text(label),
        count(d.n),
        opt(d.mean, 3),
        opt(d.sd, 3),
        opt(d.se, 3),
    ]
}

pub fn median(x: &[f64]) -> Option<f64> {
    prismqda_stats::describe::percentile_sorted(&prismqda_stats::describe::sorted_finite(x), 0.5)
}

/// A training/test split for predictive models (build list item 38): the model is fitted, and cross-validated, on the
/// training cases only, and judged on the test cases it never saw.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Holdout {
    /// The share of cases held out for testing, drawn at random (seeded); ignored when `variable` is given.
    #[serde(default = "holdout_fraction")]
    pub fraction: f64,
    #[serde(default = "holdout_seed")]
    pub seed: u64,
    /// A variable marking the test cases: those with the value 1 (any other valid value is training).
    #[serde(default)]
    pub variable: Option<String>,
}

fn holdout_fraction() -> f64 {
    0.25
}

fn holdout_seed() -> u64 {
    20_270_101
}

impl Holdout {
    /// Which of the cases used (rows of the data, in order) are test cases.
    pub fn test_mask(&self, ds: &Dataset, used: &[usize]) -> Result<Vec<bool>> {
        if let Some(v) = &self.variable {
            let s = numeric(ds, v)?;
            return Ok(used.iter().map(|&r| s[r].value() == Some(1.0)).collect());
        }
        if !(0.05..=0.5).contains(&self.fraction) {
            return Err(Error::Invalid("Hold out from 5% to 50% of the cases for testing.".into()));
        }
        // A seeded shuffle; the first round(fraction × n) cases of it are the test cases.
        let n = used.len();
        let mut rng = prismqda_stats::rng::SplitMix64::new(self.seed);
        let mut idx: Vec<usize> = (0..n).collect();
        for i in (1..n).rev() {
            let j = rng.below(i + 1);
            idx.swap(i, j);
        }
        let k = (self.fraction * n as f64).round() as usize;
        let mut mask = vec![false; n];
        for &i in idx.iter().take(k) {
            mask[i] = true;
        }
        Ok(mask)
    }

    pub fn words(&self) -> String {
        match &self.variable {
            Some(v) => format!("the cases with {v} = 1 held out for testing"),
            None => format!("{}% of the cases held out at random for testing (seed {})", crate::apa::plain((self.fraction * 100.0).round()), self.seed),
        }
    }
}

/// The test-set performance table and fields: for a numeric outcome, RMSE, MAE and R² (1 − SSE/SST, with the test
/// cases' own mean); for categories, accuracy and the confusion counts. `pred` holds the predicted value or class index.
pub fn holdout_report(b: &mut ResultBundle, y: &[f64], pred: &[f64], classes: &[String], train_n: usize, how: &str) {
    let n = y.len();
    set(b, "test.n", n as f64);
    set(b, "train.n", train_n as f64);
    if n == 0 {
        b.diagnostics.push(Diagnostic { id: "holdout".into(), title: "Test set".into(), state: DiagnosticState::ReviewNeeded, message: "No case was held out for testing.".into() });
        return;
    }
    let mut rows = vec![vec![text("Training cases"), count(train_n)], vec![text("Test cases"), count(n)]];
    if classes.is_empty() {
        let mse = y.iter().zip(pred).map(|(a, p)| (a - p).powi(2)).sum::<f64>() / n as f64;
        let mae = y.iter().zip(pred).map(|(a, p)| (a - p).abs()).sum::<f64>() / n as f64;
        let m = y.iter().sum::<f64>() / n as f64;
        let sst: f64 = y.iter().map(|v| (v - m).powi(2)).sum();
        let r2 = 1.0 - mse * n as f64 / sst;
        for (k, v) in [("test.rmse", mse.sqrt()), ("test.mae", mae), ("test.r2", r2)] {
            set(b, k, v);
        }
        rows.extend([vec![text("RMSE"), num(mse.sqrt(), 4)], vec![text("MAE"), num(mae, 4)], vec![text("R² (test cases)"), num(r2, 3)]]);
    } else {
        let right = y.iter().zip(pred).filter(|(a, p)| (*a - *p).abs() < 0.5).count();
        let acc = right as f64 / n as f64;
        set(b, "test.accuracy", acc);
        rows.push(vec![text("Accuracy"), num(acc, 3)]);
        for (k, c) in classes.iter().enumerate() {
            let actual = y.iter().filter(|v| **v >= 0.0 && **v as usize == k).count();
            let hit = y.iter().zip(pred).filter(|(a, p)| **a >= 0.0 && **a as usize == k && **p as usize == k).count();
            set(b, format!("test.class.{}.recall", k + 1), if actual > 0 { hit as f64 / actual as f64 } else { f64::NAN });
            rows.push(vec![text(format!("{c}: correctly predicted")), text(format!("{hit} of {actual}"))]);
        }
    }
    b.tables.push(Table { id: "holdout".into(), title: "Performance on the test cases".into(), columns: vec!["".into(), "Value".into()], rows, footnotes: vec![format!("The model was fitted (and cross-validated) on the training cases only, with {how}; these numbers are for cases it never saw.")] });
}
