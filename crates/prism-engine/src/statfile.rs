//! Importing data files from other statistics programs: `.sav` / `.zsav`, `.dta`, `.sas7bdat` and JASP's `.jasp`
//! (data only), task T2-05 subset.
//!
//! Each reader is a pure-Rust library (MIT licensed), so nothing needs to be installed alongside PrismStatistics. Every
//! format is turned into the same intermediate columns and then into a dataset the same way, so the rules are shared:
//!
//! - Variable names are kept when they are valid and unique; otherwise they are repaired and listed in the report.
//! - Variable labels, value labels, user-missing codes and ranges, and measurement levels come across when the file has
//!   them. Value labels on text variables are dropped, with a note.
//! - Numeric cells the file marks as missing become empty. A format's special missing codes (such as `.a` to `.z`) are
//!   counted in the report, since they all become plain empty cells.
//! - Empty text cells are empty, as in a CSV file.
//! - Dates, dates with times, and times become date variables (dates.rs), named in the report.

use std::io::Cursor;

use crate::dates::{micro, DateKind, DAY};
use crate::error::{Error, Result};
use crate::import::{unique_name, ImportReport};
use crate::model::{Column, Dataset, Measure, ValueLabel};

/// One column as read from a file, before it becomes a variable.
struct Incoming {
    name: String,
    label: String,
    data: Data,
    value_labels: Vec<ValueLabel>,
    missing_values: Vec<f64>,
    missing_ranges: Vec<(f64, f64)>,
    measure: Option<Measure>,
    role: Option<crate::model::Role>,
    units: String,
    notes: String,
}

enum Data {
    Numeric(Vec<Option<f64>>),
    Text(Vec<Option<String>>),
    Date(DateKind, Vec<Option<f64>>),
}

impl Incoming {
    fn new(name: impl Into<String>, data: Data) -> Self {
        Incoming { name: name.into(), label: String::new(), data, value_labels: Vec::new(), missing_values: Vec::new(), missing_ranges: Vec::new(), measure: None, role: None, units: String::new(), notes: String::new() }
    }
}

/// Collects what the user should be told about the conversion.
#[derive(Default)]
struct Notes {
    dates: Vec<(String, DateKind)>,
    text_labels: Vec<String>,
    special_missing: usize,
    other: Vec<String>,
}

impl Notes {
    fn into_report(self, report: &mut ImportReport) {
        if !self.dates.is_empty() {
            report.notes.push(format!("Dates and times: {}.", self.dates.iter().map(|(n, k)| format!("{n} ({})", k.words())).collect::<Vec<_>>().join(", ")));
        }
        if !self.text_labels.is_empty() {
            report.notes.push(format!("Value labels on text variables were not kept: {}.", self.text_labels.join(", ")));
        }
        if self.special_missing > 0 {
            report.notes.push(format!("{} cell{} held a special missing code (such as .a to .z) and became empty.", self.special_missing, if self.special_missing == 1 { "" } else { "s" }));
        }
        report.notes.extend(self.other);
    }
}

/// Builds the dataset from the columns, repairing names as the CSV reader does.
fn assemble(name: &str, cols: Vec<Incoming>, notes: Notes) -> Result<(Dataset, ImportReport)> {
    let mut report = ImportReport::default();
    let mut ds = Dataset::new(name);
    // Variables the file gives no measurement level (PS-18): as with a text file, an identifier becomes nominal and
    // columns of a few codes stay scale but are named, so Data Health can change them.
    let (mut nominal, mut codes) = (Vec::new(), Vec::new());
    for (i, c) in cols.into_iter().enumerate() {
        let used = unique_name(&ds, &c.name, i);
        if used != c.name {
            report.renamed.push((c.name.clone(), used.clone()));
        }
        let mut kind = None;
        let column = match c.data {
            Data::Numeric(v) => Column::Numeric(v),
            Data::Date(k, v) => {
                kind = Some(k);
                Column::Numeric(v)
            }
            Data::Text(v) => Column::Text(v.into_iter().map(|s| s.filter(|t| !t.trim().is_empty())).collect()),
        };
        let numeric = matches!(column, Column::Numeric(_));
        ds.add_variable(&used, column)?;
        let v = ds.variable_mut(&used)?;
        v.label = c.label.trim().to_string();
        v.date = kind;
        if numeric {
            v.value_labels = c.value_labels;
            v.missing_values = c.missing_values;
            v.missing_ranges = c.missing_ranges;
        }
        v.role = c.role;
        v.units = c.units;
        v.notes = c.notes;
        if let Some(m) = c.measure {
            v.measure = m;
        } else if let Some(Column::Numeric(col)) = ds.find(&used).map(|j| &ds.columns[j]) {
            let vals: Vec<f64> = col.iter().flatten().copied().collect();
            if crate::health::looks_like_identifier(&used, &vals) {
                nominal.push(used.clone());
            } else if crate::health::two_codes(&vals) || crate::health::few_codes(&vals) {
                codes.push(used.clone());
            }
        }
    }
    for n in &nominal {
        ds.variable_mut(n)?.measure = Measure::Nominal;
    }
    let first = |names: &[String]| {
        let (shown, rest) = names.split_at(names.len().min(6));
        format!("{}{}", shown.join(", "), if rest.is_empty() { String::new() } else { format!(" and {} more", rest.len()) })
    };
    if !nominal.is_empty() {
        report.notes.push(format!("The file saves no measurement level for some variables. Measured as nominal (identifiers): {}.", first(&nominal)));
    }
    if !codes.is_empty() {
        report.notes.push(format!("The file saves no measurement level for some variables, so they are measured as scale; these hold only a few codes: {}. If they are categories or ratings, Data Health can set that (Chart Builder and some analyses use it).", first(&codes)));
    }
    report.rows = ds.n_rows();
    report.variables = ds.variables.len();
    notes.into_report(&mut report);
    Ok((ds, report))
}

/// The error for a file a reader couldn't make sense of, with the reader's own explanation.
fn unreadable<E: std::fmt::Display>(ext: &'static str) -> impl Fn(E) -> Error + Copy {
    move |e| Error::Invalid(format!("The .{ext} file could not be read: {e}"))
}

/// Days between 1960-01-01 (the epoch of the .dta and .sas7bdat formats) and 1970-01-01.
const DAYS_1960_TO_1970: f64 = 3653.0;
/// Whether the display part of a .dta %tc format (after "tc") shows a time of day only: hours, minutes, seconds and
/// their separators, with no year, month or day in it.
fn time_only(f: &str) -> bool {
    !f.is_empty() && !f.contains("Mon") && !f.contains("mon") && f.chars().all(|c| "HhMmSs:. 0123456789".contains(c))
}

/// Days between 1582-10-14 (the epoch of the .sav format) and 1970-01-01.
pub(crate) const DAYS_1582_TO_1970: f64 = 141_428.0;

/// A .sav date, date-time or time as stored (seconds since 1582-10-14, or seconds), in a date variable's unit.
fn from_sav(kind: DateKind, secs: f64) -> f64 {
    match kind {
        DateKind::Date => (secs / DAY).floor() - DAYS_1582_TO_1970,
        DateKind::DateTime => micro(secs - DAYS_1582_TO_1970 * DAY),
        DateKind::Time => micro(secs),
    }
}

/// The same the other way, to write a .sav file.
pub(crate) fn to_sav_seconds(kind: DateKind, x: f64) -> f64 {
    match kind {
        DateKind::Date => (x + DAYS_1582_TO_1970) * DAY,
        DateKind::DateTime => x + DAYS_1582_TO_1970 * DAY,
        DateKind::Time => x,
    }
}

// ---------------------------------------------------------------- .sav and .zsav

pub fn read_sav(bytes: &[u8], name: &str) -> Result<(Dataset, ImportReport)> {
    use arrow_array::cast::AsArray;
    use arrow_array::types::{Date32Type, DurationMicrosecondType, Float64Type, TimestampMicrosecondType};
    use arrow_array::Array;
    use arrow_schema::{DataType, TimeUnit};

    let damaged = unreadable("sav");
    crate::limits::check_zsav(bytes)?;
    let (batch, meta) = ambers::read_sav_from_reader(Cursor::new(bytes)).map_err(damaged)?;
    let mut notes = Notes::default();
    notes.other.extend(meta.warnings.iter().map(|w| format!("The file may be damaged: {w}")));
    // PrismStatistics declares missing values on numbers only, so a cell holding a text variable's missing code is made
    // empty (system missing), and the message counts them.
    let mut text_missing: Vec<String> = Vec::new();
    let mut cols = Vec::new();
    for (i, field) in batch.schema().fields().iter().enumerate() {
        let a = batch.column(i);
        let var = field.name().clone();
        let n = a.len();
        let data = match a.data_type() {
            DataType::Float64 => {
                let p = a.as_primitive::<Float64Type>();
                Data::Numeric((0..n).map(|r| p.is_valid(r).then(|| p.value(r)).filter(|v| v.is_finite())).collect())
            }
            DataType::Date32 => {
                notes.dates.push((var.clone(), DateKind::Date));
                let p = a.as_primitive::<Date32Type>();
                Data::Date(DateKind::Date, (0..n).map(|r| p.is_valid(r).then(|| f64::from(p.value(r)))).collect())
            }
            DataType::Timestamp(TimeUnit::Microsecond, _) => {
                notes.dates.push((var.clone(), DateKind::DateTime));
                let p = a.as_primitive::<TimestampMicrosecondType>();
                Data::Date(DateKind::DateTime, (0..n).map(|r| p.is_valid(r).then(|| p.value(r) as f64 / 1e6)).collect())
            }
            DataType::Duration(TimeUnit::Microsecond) => {
                notes.dates.push((var.clone(), DateKind::Time));
                let p = a.as_primitive::<DurationMicrosecondType>();
                Data::Date(DateKind::Time, (0..n).map(|r| p.is_valid(r).then(|| p.value(r) as f64 / 1e6)).collect())
            }
            DataType::Utf8View => {
                let s = a.as_string_view();
                Data::Text((0..n).map(|r| s.is_valid(r).then(|| s.value(r).trim_end().to_string())).collect())
            }
            DataType::Utf8 => {
                let s = a.as_string::<i32>();
                Data::Text((0..n).map(|r| s.is_valid(r).then(|| s.value(r).trim_end().to_string())).collect())
            }
            other => return Err(Error::Invalid(format!("Variable {var} in the .sav file has a type PrismStatistics can't read yet ({other})."))),
        };
        let mut c = Incoming::new(var.clone(), data);
        c.label = meta.variable_labels.get(&var).cloned().unwrap_or_default();
        if let Some(labels) = meta.variable_value_labels.get(&var) {
            let numeric: Vec<ValueLabel> = labels
                .iter()
                .filter_map(|(k, l)| match k {
                    ambers::Value::Numeric(v) => Some(ValueLabel { value: *v, label: l.clone() }),
                    ambers::Value::String(_) => None,
                })
                .collect();
            if matches!(c.data, Data::Text(_)) && !labels.is_empty() {
                notes.text_labels.push(var.clone());
            }
            c.value_labels = numeric;
            if let Data::Date(k, _) = &c.data {
                c.value_labels.iter_mut().for_each(|l| l.value = from_sav(*k, l.value));
            }
            c.value_labels.sort_by(|a, b| a.value.total_cmp(&b.value));
        }
        let mut text_codes: Vec<String> = Vec::new();
        for spec in meta.variable_missing_values.get(&var).into_iter().flatten() {
            match spec {
                ambers::MissingSpec::Value(v) => c.missing_values.push(if let Data::Date(k, _) = &c.data { from_sav(*k, *v) } else { *v }),
                ambers::MissingSpec::Range { lo, hi } => c.missing_ranges.push(if let Data::Date(k, _) = &c.data { (from_sav(*k, *lo), from_sav(*k, *hi)) } else { (*lo, *hi) }),
                ambers::MissingSpec::StringValue(s) => text_codes.push(s.trim_end().to_string()),
            }
        }
        if !text_codes.is_empty() {
            let mut blanked = 0;
            if let Data::Text(cells) = &mut c.data {
                for cell in cells.iter_mut().filter(|t| t.as_ref().is_some_and(|t| text_codes.contains(t))) {
                    *cell = None;
                    blanked += 1;
                }
            }
            text_missing.push(format!("{var} ({}: {})", text_codes.join(", "), crate::codebook::cells_word(blanked)));
        }
        c.measure = match meta.variable_measures.get(&var) {
            Some(ambers::Measure::Nominal) => Some(Measure::Nominal),
            Some(ambers::Measure::Ordinal) => Some(Measure::Ordinal),
            Some(ambers::Measure::Scale) => Some(Measure::Scale),
            _ => None,
        };
        // PrismStatistics's own attributes first; otherwise only the format's Target (outcome) says anything, since
        // every variable is Input unless someone chose otherwise.
        let attr = |k: &str| meta.variable_attributes.get(&var).and_then(|a| a.get(k)).map(|v| v.join("\n").trim().to_string()).filter(|s| !s.is_empty());
        c.role = attr("prism_role").and_then(|w| crate::model::Role::from_word(&w)).or_else(|| matches!(meta.variable_roles.get(&var), Some(ambers::constants::Role::Target)).then_some(crate::model::Role::Outcome));
        c.units = attr("units").unwrap_or_default();
        c.notes = attr("notes").unwrap_or_default();
        cols.push(c);
    }
    if !text_missing.is_empty() {
        notes.other.push(format!("{} {}.", crate::codebook::TEXT_CODES_BLANKED, text_missing.join("; ")));
    }
    assemble(name, cols, notes)
}

// ---------------------------------------------------------------- .dta

pub fn read_dta(bytes: &[u8], name: &str) -> Result<(Dataset, ImportReport)> {
    // The reader's module paths carry the format's original name; these two lines are its only mention.
    use dta::stata::dta::{characteristic::CharacteristicTarget, dta_reader::DtaReader, long_string_ref::LongStringRef, long_string_table::LongStringTable, value::Value, variable_type::VariableType};
    use dta::stata::{missing_value::MissingValue, stata_byte::StataByte as B, stata_double::StataDouble as D, stata_float::StataFloat as F, stata_int::StataInt as I, stata_long::StataLong as L};

    let damaged = unreadable("dta");
    let schema_reader = DtaReader::new().from_reader(Cursor::new(bytes)).read_header().map_err(damaged)?;
    let mut characteristics = schema_reader.read_schema().map_err(damaged)?;
    // Characteristics are kept for one purpose: Prism Codebook records in `prismcodebook_missing` which declared
    // missing code each extended missing value stands for (`a=99|Prefer not to answer`), so the codes come back.
    let mut codebook_missing: Vec<(String, Vec<(u8, f64)>)> = Vec::new();
    while let Some(ch) = characteristics.read_characteristic().map_err(damaged)? {
        if let (CharacteristicTarget::Variable(var), "prismcodebook_missing") = (ch.target(), ch.name()) {
            codebook_missing.push((var.clone(), codebook_codes(ch.value())));
        }
    }
    let mut records = characteristics.into_record_reader().map_err(damaged)?;
    let schema = records.schema().clone();
    let vars = schema.variables();

    enum Cell {
        /// A number, or a missing value with its letter (`.a` is 1, `.` is 0).
        Num(Option<f64>, u8),
        Text(Option<String>),
        Long(LongStringRef),
    }
    let mut special = 0usize;
    let mut rows: Vec<Vec<Cell>> = Vec::new();
    while let Some(record) = records.read_record().map_err(damaged)? {
        let mut row = Vec::with_capacity(vars.len());
        for v in record.values() {
            let (present, missing) = match v {
                Value::Byte(x) => (x.present().map(f64::from), if let B::Missing(m) = x { Some(*m) } else { None }),
                Value::Int(x) => (x.present().map(f64::from), if let I::Missing(m) = x { Some(*m) } else { None }),
                Value::Long(x) => (x.present().map(f64::from), if let L::Missing(m) = x { Some(*m) } else { None }),
                Value::Float(x) => (x.present().map(f64::from), if let F::Missing(m) = x { Some(*m) } else { None }),
                Value::Double(x) => (x.present(), if let D::Missing(m) = x { Some(*m) } else { None }),
                Value::String(s) => {
                    row.push(Cell::Text(Some(s.to_string())));
                    continue;
                }
                Value::LongStringRef(r) => {
                    row.push(Cell::Long(*r));
                    continue;
                }
            };
            special += usize::from(missing.is_some_and(|m| m != MissingValue::System));
            row.push(Cell::Num(present, missing.map_or(0, |m| m.code())));
        }
        rows.push(row);
    }
    let mut long_reader = records.into_long_string_reader().map_err(damaged)?;
    let encoding = long_reader.encoding();
    let mut table = LongStringTable::for_reading();
    long_reader.read_remaining_into(&mut table).map_err(damaged)?;
    let mut label_reader = long_reader.into_value_label_reader().map_err(damaged)?;
    let mut sets = Vec::new();
    while let Some(set) = label_reader.read_value_label_set().map_err(damaged)? {
        sets.push(set);
    }

    let mut notes = Notes::default();
    let codes_of = |name: &str| codebook_missing.iter().find(|(n, _)| n == name).map_or(&[][..], |(_, c)| c.as_slice());
    let mut restored = 0usize;
    let mut cols = Vec::new();
    for (j, v) in vars.iter().enumerate() {
        let text = matches!(v.variable_type(), VariableType::FixedString(_) | VariableType::LongString);
        let fmt = v.format().trim_start_matches('%').trim_start_matches('-');
        let data = if text {
            Data::Text(
                rows.iter()
                    .map(|r| match &r[j] {
                        Cell::Text(s) => s.clone(),
                        Cell::Long(rf) => table.get(rf).and_then(|l| l.data_str(encoding).map(|s| s.trim_end_matches('\0').to_string())),
                        Cell::Num(..) => None,
                    })
                    .collect(),
            )
        } else {
            // Prism Codebook's declared codes come back as the numbers they were; they are declared missing below.
            let codes = codes_of(v.name());
            let nums = rows.iter().map(|r| match &r[j] {
                Cell::Num(None, k) if *k > 0 => codes.iter().find(|(l, _)| l == k).map(|(_, x)| *x),
                Cell::Num(x, _) => *x,
                _ => None,
            });
            if fmt.starts_with("td") || fmt.starts_with('d') {
                notes.dates.push((v.name().to_string(), DateKind::Date));
                Data::Date(DateKind::Date, nums.map(|x| x.map(|d| d.floor() - DAYS_1960_TO_1970)).collect())
            } else if (fmt.starts_with("tc") || fmt.starts_with("tC")) && time_only(&fmt[2..]) {
                // A clock format with no date in it, as PrismStatistics writes a span of time: milliseconds since the
                // format's epoch, read as a span.
                notes.dates.push((v.name().to_string(), DateKind::Time));
                Data::Date(DateKind::Time, nums.map(|x| x.map(|ms| micro(ms / 1000.0))).collect())
            } else if fmt.starts_with("tc") || fmt.starts_with("tC") {
                notes.dates.push((v.name().to_string(), DateKind::DateTime));
                Data::Date(DateKind::DateTime, nums.map(|x| x.map(|ms| micro(ms / 1000.0 - DAYS_1960_TO_1970 * DAY))).collect())
            } else {
                Data::Numeric(nums.collect())
            }
        };
        let mut c = Incoming::new(v.name(), data);
        c.label = v.label().to_string();
        let codes = codes_of(v.name());
        if matches!(c.data, Data::Numeric(_)) && !codes.is_empty() {
            c.missing_values = codes.iter().map(|(_, x)| *x).collect();
            restored += rows.iter().filter(|r| matches!(&r[j], Cell::Num(None, k) if codes.iter().any(|(l, _)| l == k))).count();
        }
        let set_name = v.value_label_name();
        if !set_name.is_empty() {
            if let Some(set) = sets.iter().find(|s| s.name() == set_name) {
                if matches!(c.data, Data::Date(..)) {
                    // A label on a date's number names no date here.
                } else if matches!(c.data, Data::Numeric(_)) {
                    // Labels on the extended missing codes (stored above 2,147,483,620) name cells that arrive empty,
                    // so they are left out, as haven leaves them out of the codes.
                    c.value_labels = set.entries().iter().filter(|e| e.value() <= 2_147_483_620).map(|e| ValueLabel { value: f64::from(e.value()), label: e.label().to_string() }).collect();
                    // A Prism Codebook code's label sits on its letter (.a is stored as 2,147,483,621): it goes to the code.
                    for (letter, code) in codes {
                        let at = 2_147_483_620 + i32::from(*letter);
                        if let Some(e) = set.entries().iter().find(|e| e.value() == at) {
                            if !c.value_labels.iter().any(|l| l.value == *code) {
                                c.value_labels.push(ValueLabel { value: *code, label: e.label().to_string() });
                            }
                        }
                    }
                    c.value_labels.sort_by(|a, b| a.value.total_cmp(&b.value));
                } else {
                    notes.text_labels.push(v.name().to_string());
                }
            }
        }
        cols.push(c);
    }
    notes.special_missing = special - restored;
    if restored > 0 {
        notes.other.push(format!("The file was written by Prism Codebook: {restored} extended missing value{} came back as the declared missing codes they stand for, and those codes are declared missing.", if restored == 1 { "" } else { "s" }));
    }
    assemble(name, cols, notes)
}

/// Reads Prism Codebook's `prismcodebook_missing` characteristic, `a=99|Prefer not to answer;b=98|Don't know` (a `;`
/// or `\` in a meaning has a `\` before it), as (letter, code) pairs, `.a` being 1.
fn codebook_codes(s: &str) -> Vec<(u8, f64)> {
    let mut entries = vec![String::new()];
    let mut esc = false;
    for ch in s.chars() {
        match (esc, ch) {
            (true, _) => {
                entries.last_mut().unwrap().push(ch);
                esc = false;
            }
            (false, '\\') => esc = true,
            (false, ';') => entries.push(String::new()),
            _ => entries.last_mut().unwrap().push(ch),
        }
    }
    entries
        .iter()
        .filter_map(|e| {
            let (l, rest) = e.split_once('=')?;
            let l = l.trim().as_bytes();
            if l.len() != 1 || !l[0].is_ascii_lowercase() {
                return None;
            }
            let code = rest.split('|').next()?.trim().parse::<f64>().ok()?;
            Some((l[0] - b'a' + 1, code))
        })
        .collect()
}

// ---------------------------------------------------------------- .sas7bdat

pub fn read_sas7bdat(bytes: &[u8], name: &str) -> Result<(Dataset, ImportReport)> {
    use sas7bdat::{CellValue, Dataset as SasFile, LogicalType};
    use std::ops::ControlFlow;

    let damaged = unreadable("sas7bdat");
    let file = SasFile::from_bytes(bytes.to_vec()).map_err(damaged)?;
    let metas = file.columns().to_vec();
    let mut notes = Notes::default();
    let mut data: Vec<Data> = metas
        .iter()
        .map(|m| match m.logical_type {
            LogicalType::String | LogicalType::Bytes => Data::Text(Vec::new()),
            // The reader knows a date format by its bare name (DATE); a file may hold it with its width (DATE9.).
            LogicalType::Integer | LogicalType::Float => match m.format.as_deref().and_then(sas7bdat_date_kind) {
                Some(k) => Data::Date(k, Vec::new()),
                None => Data::Numeric(Vec::new()),
            },
            LogicalType::Date => Data::Date(DateKind::Date, Vec::new()),
            LogicalType::DateTime => Data::Date(DateKind::DateTime, Vec::new()),
            LogicalType::Time => Data::Date(DateKind::Time, Vec::new()),
        })
        .collect();
    for (m, d) in metas.iter().zip(&data) {
        if let Data::Date(k, _) = d {
            notes.dates.push((m.name.clone(), *k));
        }
    }
    // The raw number of a date column's cell, for one the reader hands over as a number.
    let raw = |k: DateKind, x: f64| match k {
        DateKind::Date => x.floor() - DAYS_1960_TO_1970,
        DateKind::DateTime => micro(x - DAYS_1960_TO_1970 * DAY),
        DateKind::Time => micro(x),
    };
    file.visit_rows(|row| {
        for (j, cell) in row.iter().enumerate() {
            match (&mut data[j], cell) {
                (Data::Numeric(v), CellValue::Int32(x)) => v.push(Some(f64::from(*x))),
                (Data::Numeric(v), CellValue::Int64(x)) => v.push(Some(*x as f64)),
                (Data::Numeric(v), CellValue::Float64(x)) => v.push(Some(*x).filter(|x| x.is_finite())),
                (Data::Numeric(v), _) => v.push(None),
                (Data::Text(v), CellValue::Str(s)) => v.push(Some(s.trim_end().to_string())),
                (Data::Text(v), CellValue::Bytes(b)) => v.push(Some(String::from_utf8_lossy(b).trim_end().to_string())),
                (Data::Date(k, v), CellValue::Date(d)) => v.push(Some(raw(*k, f64::from(d.days_since_sas_epoch)))),
                (Data::Date(k, v), CellValue::DateTime(t)) => v.push(Some(raw(*k, t.seconds_since_sas_epoch as f64))),
                (Data::Date(k, v), CellValue::Time(t)) => v.push(Some(raw(*k, f64::from(t.seconds_since_midnight)))),
                (Data::Date(k, v), CellValue::Int32(x)) => v.push(Some(raw(*k, f64::from(*x)))),
                (Data::Date(k, v), CellValue::Int64(x)) => v.push(Some(raw(*k, *x as f64))),
                (Data::Date(k, v), CellValue::Float64(x)) => v.push(Some(*x).filter(|x| x.is_finite()).map(|x| raw(*k, x))),
                (Data::Date(_, v), _) => v.push(None),
                (Data::Text(v), CellValue::Date(_) | CellValue::DateTime(_) | CellValue::Time(_)) => v.push(None),
                (Data::Text(v), CellValue::Int32(x)) => v.push(Some(x.to_string())),
                (Data::Text(v), CellValue::Int64(x)) => v.push(Some(x.to_string())),
                (Data::Text(v), CellValue::Float64(x)) => v.push(Some(crate::model::format_code(*x))),
                (Data::Text(v), CellValue::Null) => v.push(None),
            }
        }
        Ok(ControlFlow::Continue(()))
    })
    .map_err(damaged)?;
    let cols = metas
        .iter()
        .zip(data)
        .map(|(m, d)| {
            let mut c = Incoming::new(m.name.clone(), d);
            c.label = m.label.clone().unwrap_or_default();
            c
        })
        .collect();
    let (ds, mut report) = assemble(name, cols, notes)?;
    // Keep each variable's format name (under its name in PrismStatistics) for the catalog's value labels.
    for (m, v) in metas.iter().zip(&ds.variables) {
        if let Some(f) = m.format.as_deref().map(sas7bdat::catalog::normalize_format_name).filter(|f| !f.is_empty()) {
            report.sas_formats.push((v.name.clone(), f));
        }
    }
    Ok((ds, report))
}

/// The kind of date a .sas7bdat column format shows (DATE9., MMDDYY10., DATETIME20., TIME8.), if it shows one.
fn sas7bdat_date_kind(format: &str) -> Option<DateKind> {
    let name = format.trim().to_ascii_uppercase();
    let name = name.trim_end_matches(|c: char| c == '.' || c.is_ascii_digit());
    match name {
        "DATE" | "WEEKDATE" | "WEEKDATX" | "WORDDATE" | "WORDDATX" | "E8601DA" | "B8601DA" | "IS8601DA" | "MONYY" | "NLDATE" | "JULIAN" => Some(DateKind::Date),
        "DATETIME" | "E8601DT" | "B8601DT" | "IS8601DT" | "DATEAMPM" | "NLDATM" | "DTDATE" => Some(DateKind::DateTime),
        "TIME" | "HHMM" | "TOD" | "TIMEAMPM" | "E8601TM" | "B8601TM" | "IS8601TM" | "MMSS" => Some(DateKind::Time),
        n if ["MMDDYY", "DDMMYY", "YYMMDD"].iter().any(|p| n.strip_prefix(p).is_some_and(|rest| rest.len() <= 1)) => Some(DateKind::Date),
        _ => None,
    }
}

/// The value-label sets of a format catalog (.sas7bcat).
pub fn read_sas_catalog(bytes: &[u8]) -> Result<Vec<sas7bdat::LabelSet>> {
    let layout = sas7bdat::catalog::parse_catalog(&mut Cursor::new(bytes)).map_err(|e| Error::Invalid(format!("This file isn't a format catalog (.sas7bcat), or it is damaged ({e}).")))?;
    Ok(layout.label_sets)
}

/// What attaching a catalog did, in plain words for the import report.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CatalogOutcome {
    /// Variables that got value labels.
    pub labeled: Vec<String>,
    /// Text variables whose format has labels; PrismStatistics keeps value labels for numeric codes only.
    pub text_skipped: Vec<String>,
    /// Format names the data use that the catalog doesn't define (built-in formats such as BEST12 are not listed).
    pub missing: Vec<String>,
}

/// Attaches value labels from catalog label sets to the variables whose format names them. Existing labels for the
/// same code are replaced; others are kept. Special missing codes (.A to .Z) have no numeric code here and are skipped.
pub fn apply_sas_labels(ds: &mut Dataset, formats: &[(String, String)], sets: &[sas7bdat::LabelSet]) -> CatalogOutcome {
    let mut out = CatalogOutcome::default();
    for (var, format) in formats {
        let Some(set) = sets.iter().find(|s| sas7bdat::catalog::normalize_format_name(&s.name) == *format) else {
            // Built-in formats (BEST, DATE, $CHAR, ...) aren't in a user catalog; only name the ones that look custom.
            if !is_builtin_format(format) && !out.missing.contains(format) {
                out.missing.push(format.clone());
            }
            continue;
        };
        let Ok(v) = ds.variable(var) else { continue };
        let i = ds.find(var).expect("found");
        if matches!(ds.columns[i], Column::Text(_)) || set.value_type == sas7bdat::ValueType::String {
            out.text_skipped.push(v.display_name().to_string());
            continue;
        }
        let v = ds.variable_mut(var).expect("found");
        let mut added = false;
        for l in &set.labels {
            let code = match l.key {
                sas7bdat::ValueKey::Numeric(x) => x,
                sas7bdat::ValueKey::Integer(x) => f64::from(x),
                _ => continue,
            };
            v.value_labels.retain(|x| x.value != code);
            v.value_labels.push(ValueLabel { value: code, label: l.label.trim_end().to_string() });
            added = true;
        }
        v.value_labels.sort_by(|a, b| a.value.total_cmp(&b.value));
        if added {
            out.labeled.push(v.display_name().to_string());
        }
    }
    out
}

/// The built-in formats, which never come from a catalog.
fn is_builtin_format(f: &str) -> bool {
    let base = f.trim_start_matches('$').trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    ["BEST", "F", "W", "COMMA", "COMMAX", "DOLLAR", "PERCENT", "Z", "E", "CHAR", "DATE", "DATETIME", "TIME", "MMDDYY", "DDMMYY", "YYMMDD", "WEEKDATE", "WORDDATE", "MONYY", "YEAR", "HHMM", "NLNUM", "BESTD", "UPCASE", "HEX", "ROMAN", "WORDS", "", "IS8601DA", "IS8601DT", "E8601DA", "E8601DT", "B8601DA"]
        .contains(&base)
}

/// The outcome as sentences for the import report.
pub fn catalog_notes(o: &CatalogOutcome, file: &str) -> Vec<String> {
    let mut n = Vec::new();
    if !o.labeled.is_empty() {
        n.push(format!("Value labels for {} came from {file}.", crate::apa::series(&o.labeled)));
    } else {
        n.push(format!("{file} had no value labels for these variables' formats."));
    }
    if !o.text_skipped.is_empty() {
        n.push(format!("{} {} text, and PrismStatistics keeps value labels for numeric codes only, so {} labels were not attached.", crate::apa::series(&o.text_skipped), if o.text_skipped.len() == 1 { "is" } else { "are" }, if o.text_skipped.len() == 1 { "its" } else { "their" }));
    }
    if !o.missing.is_empty() {
        n.push(format!("{file} doesn't define the format{} {}.", if o.missing.len() == 1 { "" } else { "s" }, o.missing.join(", ")));
    }
    n
}

// ---------------------------------------------------------------- .jasp (data only)

/// The data of a JASP file (version 0.17 and later): a zip archive whose `internal.sqlite` database holds the columns.
/// Each cell is stored twice, as a number and as a key into the column's labels, whose `originalValueJson` is the value
/// as it was entered (a number or text). The analyses in the file are not read.
pub fn read_jasp(bytes: &[u8], name: &str) -> Result<(Dataset, ImportReport)> {

    let not_jasp = || Error::Invalid("This file isn't a .jasp file, or it is damaged.".into());
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| not_jasp())?;
    let db = match zip.by_name("internal.sqlite") {
        Ok(f) => crate::limits::read_capped(f, "This .jasp file")?,
        Err(_) => {
            return Err(Error::Invalid(
                "This .jasp file was saved by a version older than 0.17, which keeps its data differently. Open it in a current version of the program that made it and save it again, or export the data as CSV.".into(),
            ))
        }
    };
    // SQLite reads from a file, so the database is copied to a temporary one that is removed afterwards. Its name is
    // unpredictable and it must be new, so nothing else can be put in its place.
    let (tmp, mut file) = new_temp_file()?;
    std::io::Write::write_all(&mut file, &db)?;
    drop(file);
    let result = read_jasp_db(&tmp, name);
    let _ = std::fs::remove_file(&tmp);
    result
}

static JASP_COUNTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// A new file in the temporary folder with a random name, created only if nothing has that name.
fn new_temp_file() -> Result<(std::path::PathBuf, std::fs::File)> {
    use std::hash::{BuildHasher, Hasher};
    for _ in 0..16 {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u32(JASP_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
        let path = std::env::temp_dir().join(format!("prism-jasp-{:016x}.sqlite", h.finish()));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(f) => return Ok((path, f)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err(Error::Invalid("A temporary file for the .jasp data could not be made.".into()))
}

/// A value as it was entered in JASP.
#[derive(Clone)]
enum Orig {
    Num(f64),
    Text(String),
}

struct JaspColumn {
    id: i64,
    name: String,
    title: String,
    kind: String,
    empty: Option<Vec<String>>,
    computed: bool,
}

fn json_strings(j: Option<&str>) -> Option<Vec<String>> {
    let v: serde_json::Value = serde_json::from_str(j?).ok()?;
    Some(v.get("strings")?.as_array()?.iter().filter_map(|s| s.as_str().map(str::to_string)).collect())
}

fn read_jasp_db(path: &std::path::Path, name: &str) -> Result<(Dataset, ImportReport)> {
    use rusqlite::{types::Value as Sql, Connection, OpenFlags};
    use serde_json::Value as J;

    let sql = |e: rusqlite::Error| Error::Invalid(format!("The data in this .jasp file could not be read: {e}"));
    let c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(sql)?;
    // The database comes from the file, so its schema is not trusted: no functions or views from it run with side
    // effects, and defensive mode refuses writes to its internals.
    c.pragma_update(None, "trusted_schema", "OFF").map_err(sql)?;
    c.set_db_config(rusqlite::config::DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true).map_err(sql)?;
    let (ds_id, empty_json): (i64, Option<String>) = c.query_row("SELECT id, emptyValuesJson FROM DataSets ORDER BY id LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?))).map_err(sql)?;
    let empty_ds = json_strings(empty_json.as_deref()).unwrap_or_default();
    let table = format!("DataSet_{ds_id}");

    let mut stmt = c.prepare("SELECT id, name, title, columnType, emptyValuesJson, codeType FROM Columns WHERE dataSet = ?1 ORDER BY colIdx").map_err(sql)?;
    let cols: Vec<JaspColumn> = stmt
        .query_map([ds_id], |r| {
            let ev: Option<String> = r.get(4)?;
            let custom = ev.as_deref().and_then(|s| serde_json::from_str::<J>(s).ok()).is_some_and(|v| v.get("custom").and_then(J::as_bool) == Some(true));
            Ok(JaspColumn {
                id: r.get(0)?,
                name: r.get(1)?,
                title: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                kind: r.get::<_, Option<String>>(3)?.unwrap_or_default(),
                empty: if custom { json_strings(ev.as_deref()) } else { None },
                computed: r.get::<_, Option<String>>(5)?.is_some_and(|t| !t.is_empty()),
            })
        })
        .map_err(sql)?
        .collect::<std::result::Result<_, _>>()
        .map_err(sql)?;

    let mut notes = Notes::default();
    let filtered: i64 = c.query_row(&format!("SELECT COUNT(*) FROM \"{table}\" WHERE Filter_1 = 0"), [], |r| r.get(0)).unwrap_or(0);
    if filtered > 0 {
        notes.other.push(format!("The .jasp file had a filter that hid {filtered} row{}. Every row was imported; the filter was not.", if filtered == 1 { "" } else { "s" }));
    }
    let computed: Vec<&str> = cols.iter().filter(|c| c.computed).map(|c| c.name.as_str()).collect();
    if !computed.is_empty() {
        notes.other.push(format!("Computed columns were imported as plain values: {}.", computed.join(", ")));
    }
    let mut out = Vec::new();
    for col in &cols {
        let empty = col.empty.as_ref().unwrap_or(&empty_ds);
        let mut labels: Vec<(i64, String, Orig)> = Vec::new();
        let mut ls = c.prepare("SELECT value, label, originalValueJson FROM Labels WHERE columnId = ?1 ORDER BY ordering").map_err(sql)?;
        let rows = ls
            .query_map([col.id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?.unwrap_or_default(), r.get::<_, Option<String>>(2)?.unwrap_or_default())))
            .map_err(sql)?;
        for row in rows {
            let (key, label, orig) = row.map_err(sql)?;
            let orig = match serde_json::from_str::<J>(&orig) {
                Ok(J::Number(n)) => n.as_f64().map_or(Orig::Text(orig.trim().to_string()), Orig::Num),
                Ok(J::String(s)) => Orig::Text(s),
                _ => Orig::Text(orig.trim().to_string()),
            };
            labels.push((key, label, orig));
        }
        let mut cells: Vec<Option<Orig>> = Vec::new();
        let mut rs = c.prepare(&format!("SELECT \"Column_{0}_DBL\", \"Column_{0}_INT\" FROM \"{table}\" ORDER BY rowNumber", col.id)).map_err(sql)?;
        let rows = rs.query_map([], |r| Ok((r.get::<_, Sql>(0)?, r.get::<_, Option<i64>>(1)?))).map_err(sql)?;
        for row in rows {
            let (dbl, key) = row.map_err(sql)?;
            let labelled = key.filter(|k| *k != -1).and_then(|k| labels.iter().find(|l| l.0 == k));
            cells.push(match labelled {
                Some((_, _, Orig::Text(t))) if t.is_empty() || empty.contains(t) => None,
                Some((_, _, o)) => Some(o.clone()),
                None => match dbl {
                    Sql::Real(x) if x.is_finite() => Some(Orig::Num(x)),
                    Sql::Integer(x) => Some(Orig::Num(x as f64)),
                    _ => None,
                },
            });
        }
        let numeric = cells.iter().flatten().all(|o| matches!(o, Orig::Num(_)));
        let data = if numeric {
            Data::Numeric(cells.iter().map(|o| if let Some(Orig::Num(x)) = o { Some(*x) } else { None }).collect())
        } else {
            // Text categories show their label, which is what the JASP user sees.
            Data::Text(
                cells
                    .iter()
                    .map(|o| {
                        o.as_ref().map(|o| match o {
                            Orig::Num(x) => crate::model::format_code(*x),
                            Orig::Text(t) => labels.iter().find(|l| matches!(&l.2, Orig::Text(u) if u == t)).map_or_else(|| t.clone(), |l| l.1.clone()),
                        })
                    })
                    .collect(),
            )
        };
        let mut inc = Incoming::new(col.name.clone(), data);
        if !col.title.trim().is_empty() && col.title != col.name {
            inc.label = col.title.clone();
        }
        if numeric {
            inc.value_labels = labels
                .iter()
                .filter_map(|(_, l, o)| match o {
                    Orig::Num(x) if !l.is_empty() && *l != crate::model::format_code(*x) => Some(ValueLabel { value: *x, label: l.clone() }),
                    _ => None,
                })
                .collect();
            inc.value_labels.sort_by(|a, b| a.value.total_cmp(&b.value));
        }
        inc.measure = match col.kind.as_str() {
            "scale" if numeric => Some(Measure::Scale),
            "ordinal" => Some(Measure::Ordinal),
            "nominal" | "nominalText" => Some(Measure::Nominal),
            _ => None,
        };
        out.push(inc);
    }
    notes.other.push("Only the data were read from the .jasp file; its analyses can be run again from the Analyze menu.".into());
    assemble(name, out, notes)
}

#[cfg(test)]
mod codebook_tests {
    #[test]
    fn reads_prism_codebooks_missing_characteristic() {
        assert_eq!(super::codebook_codes("a=99|Prefer not to answer;b=98|Don't know"), vec![(1, 99.0), (2, 98.0)]);
        assert_eq!(super::codebook_codes(r"a=-9|One\;two;c=7|x\\"), vec![(1, -9.0), (3, 7.0)]);
        assert!(super::codebook_codes("something else").is_empty());
    }
}

#[cfg(test)]
mod text_missing_tests {
    use std::sync::Arc;

    use arrow_array::{ArrayRef, RecordBatch, StringArray};
    use arrow_schema::{DataType, Field, Schema};

    use crate::model::Column;

    #[test]
    fn a_text_missing_code_in_a_sav_file_is_made_empty() {
        let mut meta = ambers::SpssMetadata::default();
        meta.variable_names.push("city".into());
        meta.variable_formats.insert("city".into(), "A6".into());
        meta.variable_storage_widths.insert("city".into(), 6);
        meta.variable_missing_values.insert("city".into(), vec![ambers::MissingSpec::StringValue("n/a".into())]);
        meta.number_columns = 1;
        meta.number_rows = Some(3);
        let city: ArrayRef = Arc::new(StringArray::from(vec![Some("Ottawa"), Some("n/a"), Some("Nome")]));
        let batch = RecordBatch::try_new(Arc::new(Schema::new(vec![Field::new("city", DataType::Utf8, true)])), vec![city]).unwrap();
        let mut buf = std::io::Cursor::new(Vec::new());
        ambers::write_sav_to_writer(&mut buf, &batch, &meta, ambers::Compression::None, None).unwrap();
        let (ds, report) = super::read_sav(&buf.into_inner(), "t").unwrap();
        assert_eq!(ds.columns[0], Column::Text(vec![Some("Ottawa".into()), None, Some("Nome".into())]));
        assert!(report.notes.iter().any(|n| n.contains("were made empty") && n.contains("city (n/a: 1 cell)")), "{:?}", report.notes);
    }
}
