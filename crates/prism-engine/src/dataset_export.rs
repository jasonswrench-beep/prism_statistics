//! The dataset itself, written out (development list item 8): File › Export › Data as CSV or .sav.
//!
//! - **CSV**: UTF-8 with a header row of variable names, the values as numbers or text, an empty field for an empty
//!   cell; a date is written as ISO text (2026-01-05). With `labels`, a numeric variable's value labels are written in place of the codes. User-missing codes are
//!   written as they are (they are values in the data), and a sidecar is not written: the CSV says what the data say.
//! - **.sav**: variable names, labels, measures, value labels and user-missing codes (up to three values, or one range
//!   and one value, as the format allows) are kept, with the data uncompressed (`.sav`) or compressed (`.zsav`). Text
//!   variables become string variables as wide as their longest value.
//!
//! Both write only what the dataset holds now. Select Cases and Split File are not applied: the whole dataset is
//! written, so nothing is lost by exporting while a filter is on.

use std::io::{Cursor, Write};
use std::sync::Arc;

use arrow_array::{Array, ArrayRef, Date32Array, DurationMicrosecondArray, Float64Array, RecordBatch, StringArray, TimestampMicrosecondArray};
use arrow_schema::{DataType, Field, Schema};

use crate::dates::DateKind;
use crate::error::{Error, Result};
use crate::model::{format_code, Column, Dataset, Measure, Variable};

/// A CSV field, quoted when it holds a comma, a quote or a line break (and a leading = + - @ is not altered: this is
/// data for statistics programs, not a spreadsheet formula).
fn quoted(s: &str, delimiter: char) -> String {
    if s.contains([delimiter, '"', '\n', '\r']) || s.starts_with(' ') || s.ends_with(' ') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// The dataset as CSV bytes.
pub fn to_csv(ds: &Dataset, labels: bool) -> Vec<u8> {
    delimited(ds, labels, ',')
}

/// The dataset as tab-separated text, codes as numbers.
pub fn to_tsv(ds: &Dataset) -> Vec<u8> {
    delimited(ds, false, '\t')
}

fn delimited(ds: &Dataset, labels: bool, delimiter: char) -> Vec<u8> {
    let field = |s: &str| quoted(s, delimiter);
    let sep = delimiter.to_string();
    let mut out = Vec::new();
    let header: Vec<String> = ds.variables.iter().map(|v| field(&v.name)).collect();
    out.extend_from_slice(header.join(&sep).as_bytes());
    out.extend_from_slice(b"\r\n");
    for r in 0..ds.n_rows() {
        let cells: Vec<String> = ds
            .variables
            .iter()
            .zip(ds.columns.iter())
            .map(|(v, c)| match c {
                Column::Numeric(x) => match x[r] {
                    None => String::new(),
                    Some(n) if labels => field(&v.value_label(n).map_or_else(|| shown(v, n), str::to_string)),
                    Some(n) => shown(v, n),
                },
                Column::Text(x) => x[r].as_deref().map(&field).unwrap_or_default(),
            })
            .collect();
        out.extend_from_slice(cells.join(&sep).as_bytes());
        out.extend_from_slice(b"\r\n");
    }
    out
}

/// A date as ISO text, any other number as [`number`].
fn shown(v: &Variable, n: f64) -> String {
    match v.date {
        Some(k) => crate::dates::format(k, n),
        None => number(n),
    }
}

/// A number written so that it reads back exactly: whole numbers without ".0", others in the shortest exact form.
fn number(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format_code(n)
    } else {
        format!("{n}")
    }
}

/// The dataset as .sav (or, with `zsav`, .zsav) bytes.
pub fn to_sav(ds: &Dataset, zsav: bool) -> Result<Vec<u8>> {
    use ambers::{Compression, MissingSpec, SpssMetadata, Value};
    let mut fields = Vec::new();
    let mut arrays: Vec<ArrayRef> = Vec::new();
    let mut meta = SpssMetadata::default();
    let mut notes = Vec::new();
    for (v, c) in ds.variables.iter().zip(ds.columns.iter()) {
        if v.name.len() > 64 {
            return Err(Error::Invalid(format!("{} is longer than the 64 characters a .sav file allows.", v.name)));
        }
        match c {
            Column::Numeric(x) => {
                // Labels and missing codes of a date variable are in the file's own unit, seconds since 1582-10-14.
                let stored = |n: f64| v.date.map_or(n, |k| crate::statfile::to_sav_seconds(k, n));
                let micros = |c: &Option<f64>| c.map(|s| (s * 1e6).round() as i64);
                let array: ArrayRef = match v.date {
                    None => Arc::new(Float64Array::from(x.clone())),
                    Some(DateKind::Date) => Arc::new(Date32Array::from(x.iter().map(|c| c.map(|d| d.floor() as i32)).collect::<Vec<_>>())),
                    Some(DateKind::DateTime) => Arc::new(TimestampMicrosecondArray::from(x.iter().map(micros).collect::<Vec<_>>())),
                    Some(DateKind::Time) => Arc::new(DurationMicrosecondArray::from(x.iter().map(micros).collect::<Vec<_>>())),
                };
                fields.push(Field::new(&v.name, array.data_type().clone(), true));
                arrays.push(array);
                if !v.value_labels.is_empty() {
                    meta.variable_value_labels.insert(v.name.clone(), v.value_labels.iter().map(|l| (Value::Numeric(stored(l.value)), l.label.clone())).collect());
                }
                let mut missing: Vec<MissingSpec> = Vec::new();
                match (v.missing_ranges.as_slice(), v.missing_values.as_slice()) {
                    ([], vals) => missing.extend(vals.iter().take(3).map(|m| MissingSpec::Value(stored(*m)))),
                    ([(lo, hi), ..], vals) => {
                        missing.push(MissingSpec::Range { lo: stored(*lo), hi: stored(*hi) });
                        missing.extend(vals.iter().take(1).map(|m| MissingSpec::Value(stored(*m))));
                    }
                }
                let kept = missing.len();
                let had = v.missing_values.len() + v.missing_ranges.len();
                if had > kept {
                    notes.push(format!("{} has {had} missing-value codes; a .sav file holds at most three values, or one range and one value, so the first {kept} were kept.", v.name));
                }
                if !missing.is_empty() {
                    meta.variable_missing_values.insert(v.name.clone(), missing);
                }
                let decimals = x.iter().flatten().map(|n| decimals(*n)).max().unwrap_or(0).min(16);
                let fractions = x.iter().flatten().any(|n| n.fract() != 0.0);
                meta.variable_formats.insert(
                    v.name.clone(),
                    match v.date {
                        Some(DateKind::Date) => "SDATE10".to_string(),
                        Some(DateKind::DateTime) => if fractions { "DATETIME26.5".into() } else { "DATETIME20".into() },
                        Some(DateKind::Time) => if fractions { "TIME16.5".into() } else { "TIME10".into() },
                        None => format!("F{}.{decimals}", (decimals + 10).min(40)),
                    },
                );
            }
            Column::Text(x) => {
                let width = x.iter().flatten().map(|s| s.len()).max().unwrap_or(1).max(1);
                fields.push(Field::new(&v.name, DataType::Utf8, true));
                arrays.push(Arc::new(StringArray::from(x.iter().map(|s| s.as_deref()).collect::<Vec<_>>())));
                meta.variable_formats.insert(v.name.clone(), format!("A{width}"));
                meta.variable_storage_widths.insert(v.name.clone(), width);
            }
        }
        if !v.label.is_empty() {
            meta.variable_labels.insert(v.name.clone(), v.label.clone());
        }
        meta.variable_measures.insert(
            v.name.clone(),
            match v.measure {
                Measure::Nominal => ambers::Measure::Nominal,
                Measure::Ordinal => ambers::Measure::Ordinal,
                Measure::Scale => ambers::Measure::Scale,
            },
        );
        // The format's role is coarser (Input, Target, None...); the exact role, units and notes go in attributes, which
        // other programs keep and show (Variable View's custom attributes).
        meta.variable_roles.insert(
            v.name.clone(),
            match v.role {
                Some(crate::model::Role::Outcome) => ambers::constants::Role::Target,
                Some(crate::model::Role::Predictor | crate::model::Role::Factor) | None => ambers::constants::Role::Input,
                Some(_) => ambers::constants::Role::None,
            },
        );
        let mut attrs: Vec<(String, Vec<String>)> = Vec::new();
        if let Some(r) = v.role {
            attrs.push(("prism_role".to_string(), vec![r.word().to_string()]));
        }
        if !v.units.is_empty() {
            attrs.push(("units".to_string(), vec![v.units.clone()]));
        }
        if !v.notes.is_empty() {
            attrs.push(("notes".to_string(), vec![v.notes.clone()]));
        }
        if !attrs.is_empty() {
            meta.variable_attributes.insert(v.name.clone(), attrs.into_iter().collect());
        }
        meta.variable_names.push(v.name.clone());
    }
    meta.number_columns = fields.len();
    meta.number_rows = Some(ds.n_rows() as i64);
    meta.file_label = ds.name.chars().take(64).collect();
    meta.notes = notes;
    let batch = RecordBatch::try_new(Arc::new(Schema::new(fields)), arrays).map_err(|e| Error::Invalid(format!("The data could not be prepared for the .sav file: {e}")))?;
    let mut buf = Cursor::new(Vec::new());
    ambers::write_sav_to_writer(&mut buf, &batch, &meta, if zsav { Compression::Zlib } else { Compression::None }, None).map_err(|e| Error::Invalid(format!("The .sav file could not be written: {e}")))?;
    buf.flush()?;
    Ok(buf.into_inner())
}

// ---------------------------------------------------------------- .dta

/// Days from 1960-01-01 (where a .dta date counts from) to 1970-01-01.
const DAYS_1960_TO_1970: f64 = 3653.0;

/// A name a .dta file takes: letters, digits and _, not starting with a digit, at most 32 characters, and not one of the
/// format's reserved words (str1 to str2045 among them).
fn dta_name(name: &str) -> String {
    const RESERVED: [&str; 21] = ["_all", "_b", "byte", "_coef", "_cons", "double", "float", "if", "in", "int", "long", "_n", "_N", "_pi", "_pred", "_rc", "_skip", "str#", "strL", "using", "with"];
    let mut s: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect();
    if s.is_empty() || s.starts_with(|c: char| c.is_ascii_digit()) {
        s.insert(0, 'v');
    }
    s.truncate(32);
    let str_n = s.strip_prefix("str").is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()));
    if RESERVED.contains(&s.as_str()) || str_n {
        s.insert(0, '_');
        s.truncate(32);
    }
    s
}

/// `n` bytes of `s` (cut at a character boundary), padded with NULs.
fn fixed(s: &str, n: usize) -> Vec<u8> {
    let mut end = s.len().min(n - 1);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    let mut b = s.as_bytes()[..end].to_vec();
    b.resize(n, 0);
    b
}

/// The dataset as a .dta file (format 118, the layout current releases read and write), with what it couldn't keep.
///
/// Kept: variable names (changed where the format needs it), labels, value labels on whole-number codes, dates (as %td
/// and %tc dates) and text of any length. A user-missing code becomes an extended missing value (.a, .b, ...), so it
/// stays missing in the other program; the notes say which code became which. Measures are not kept: the format has none.
pub fn to_dta(ds: &Dataset) -> Result<(Vec<u8>, Vec<String>)> {
    let mut notes = Vec::new();
    let n = ds.n_rows();
    let k = ds.variables.len();
    if k > 32_767 {
        return Err(Error::Invalid(format!("A .dta file holds at most 32,767 variables; this dataset has {k}.")));
    }
    // Names, made valid and unique.
    let mut names: Vec<String> = Vec::with_capacity(k);
    let mut renamed = Vec::new();
    for v in &ds.variables {
        let base = dta_name(&v.name);
        let mut name = base.clone();
        let mut i = 2;
        while names.iter().any(|m| m.eq_ignore_ascii_case(&name)) {
            let suffix = format!("_{i}");
            name = format!("{}{suffix}", &base[..base.len().min(32 - suffix.len())]);
            i += 1;
        }
        if name != v.name {
            renamed.push(format!("{} → {name}", v.name));
        }
        names.push(name);
    }
    if !renamed.is_empty() {
        notes.push(format!("Renamed to names a .dta file takes: {}.", renamed.join(", ")));
    }

    enum Kind {
        Double,
        Str(u16),
        StrL,
    }
    // Each variable's type, format, and its missing codes as extended missing values.
    let mut kinds = Vec::with_capacity(k);
    let mut formats = Vec::with_capacity(k);
    let mut extended: Vec<Vec<(f64, f64, u8)>> = Vec::with_capacity(k);
    let mut long_labels = Vec::new();
    let mut measures = false;
    let mut too_big = Vec::new();
    for (v, c) in ds.variables.iter().zip(ds.columns.iter()) {
        measures |= v.measure != Measure::Scale && matches!(c, Column::Numeric(_));
        if v.label.chars().count() > 80 {
            long_labels.push(v.name.clone());
        }
        match c {
            Column::Numeric(_) => {
                kinds.push(Kind::Double);
                formats.push(match v.date {
                    Some(DateKind::Date) => "%td".to_string(),
                    Some(DateKind::DateTime) => "%tc".to_string(),
                    Some(DateKind::Time) => "%tcHH:MM:SS".to_string(),
                    None => "%10.0g".to_string(),
                });
                // Codes first, then ranges, each taking the next letter (.a is 1).
                let mut list = Vec::new();
                let mut letter = 1u8;
                let mut said = Vec::new();
                for &m in &v.missing_values {
                    if letter <= 26 {
                        list.push((m, m, letter));
                        said.push(format!("{} → .{}", v.number_text(m), (b'a' + letter - 1) as char));
                        letter += 1;
                    } else {
                        said.push(format!("{} not kept: only 26 codes fit", v.number_text(m)));
                    }
                }
                for &(lo, hi) in &v.missing_ranges {
                    if letter <= 26 {
                        list.push((lo, hi, letter));
                        said.push(format!("{} to {} → .{}", v.number_text(lo), v.number_text(hi), (b'a' + letter - 1) as char));
                        letter += 1;
                    } else {
                        said.push(format!("{} to {} not kept: only 26 codes fit", v.number_text(lo), v.number_text(hi)));
                    }
                }
                if !said.is_empty() {
                    notes.push(format!("{}: missing-value codes became extended missing values ({}).", v.name, said.join(", ")));
                }
                if v.date == Some(DateKind::Time) {
                    notes.push(format!("{}: a .dta file has no type for a span of time, so it is a date and time on 1 January 1960 shown as HH:MM:SS; a span over 24 hours is shown without its days.", v.name));
                }
                if let Column::Numeric(x) = c {
                    // Above this a .dta double is one of its missing values.
                    if v.date.is_none() && x.iter().flatten().any(|&value| value > 8.988_465_674_311_579e307) {
                        too_big.push(v.name.clone());
                    }
                }
                extended.push(list);
            }
            Column::Text(x) => {
                let width = x.iter().flatten().map(|s| s.len()).max().unwrap_or(1).max(1);
                if width <= 2045 {
                    kinds.push(Kind::Str(width as u16));
                    formats.push(format!("%{}s", width.min(244)));
                } else {
                    kinds.push(Kind::StrL);
                    formats.push("%9s".to_string());
                }
                extended.push(Vec::new());
            }
        }
    }
    if measures {
        notes.push("Measures (nominal, ordinal, scale) aren't kept: a .dta file has no place for them.".into());
    }
    if ds.variables.iter().any(|v| v.role.is_some() || !v.units.is_empty() || !v.notes.is_empty()) {
        notes.push("Roles, units and notes aren't kept in a .dta file; a .sav file or a project keeps them.".into());
    }
    if !long_labels.is_empty() {
        notes.push(format!("Labels longer than 80 characters were shortened: {}.", long_labels.join(", ")));
    }
    if !too_big.is_empty() {
        notes.push(format!("Numbers above 8.988e307 are missing values in a .dta file, so they will read as missing: {}.", too_big.join(", ")));
    }

    // Value labels: whole-number codes in the format's range only.
    // A label on a missing-value code goes on the extended missing value the code became (. is 2,147,483,621 and .a the next).
    let mut sets: Vec<(usize, Vec<(i32, String)>)> = Vec::new();
    let mut dropped = Vec::new();
    let mut unlabelled = Vec::new();
    for (j, (v, c)) in ds.variables.iter().zip(ds.columns.iter()).enumerate() {
        if v.value_labels.is_empty() {
            continue;
        }
        if !matches!(c, Column::Numeric(_)) || v.date.is_some() {
            unlabelled.push(v.name.clone());
            continue;
        }
        let mut entries = Vec::new();
        for l in &v.value_labels {
            if let Some((_, _, letter)) = extended[j].iter().find(|(lo, hi, _)| l.value >= *lo && l.value <= *hi) {
                entries.push((2_147_483_621 + i32::from(*letter), l.label.clone()));
            } else if l.value.fract() == 0.0 && l.value >= -2_147_483_647.0 && l.value <= 2_147_483_620.0 {
                entries.push((l.value as i32, l.label.clone()));
            } else {
                dropped.push(format!("{} {}", v.name, v.number_text(l.value)));
            }
        }
        if !entries.is_empty() {
            entries.sort_by_key(|(value, _)| *value);
            entries.dedup_by_key(|(value, _)| *value);
            sets.push((j, entries));
        }
    }
    if !unlabelled.is_empty() {
        notes.push(format!("A .dta file has value labels on numbers only, so these variables' labels were left out: {}.", unlabelled.join(", ")));
    }
    if !dropped.is_empty() {
        notes.push(format!("A .dta value label needs a whole-number code, so these were left out: {}.", dropped.join(", ")));
    }

    let mut out: Vec<u8> = Vec::new();
    let mut map = [0u64; 14];
    let tag = |out: &mut Vec<u8>, t: &str| out.extend_from_slice(t.as_bytes());
    tag(&mut out, "<stata_dta><header><release>118</release><byteorder>LSF</byteorder><K>");
    out.extend_from_slice(&(k as u16).to_le_bytes());
    tag(&mut out, "</K><N>");
    out.extend_from_slice(&(n as u64).to_le_bytes());
    tag(&mut out, "</N><label>");
    let label = fixed(&ds.name, 81);
    let label_len = label.iter().position(|&b| b == 0).unwrap_or(80);
    out.extend_from_slice(&(label_len as u16).to_le_bytes());
    out.extend_from_slice(&label[..label_len]);
    tag(&mut out, "</label><timestamp>");
    out.push(0); // No time stamp, so the same data always give the same file.
    tag(&mut out, "</timestamp></header>");
    map[1] = out.len() as u64;
    tag(&mut out, "<map>");
    let map_at = out.len();
    out.extend_from_slice(&[0u8; 14 * 8]);
    tag(&mut out, "</map>");
    map[2] = out.len() as u64;
    tag(&mut out, "<variable_types>");
    for kind in &kinds {
        let code: u16 = match kind {
            Kind::Double => 65526,
            Kind::Str(w) => *w,
            Kind::StrL => 32768,
        };
        out.extend_from_slice(&code.to_le_bytes());
    }
    tag(&mut out, "</variable_types>");
    map[3] = out.len() as u64;
    tag(&mut out, "<varnames>");
    for name in &names {
        out.extend_from_slice(&fixed(name, 129));
    }
    tag(&mut out, "</varnames>");
    map[4] = out.len() as u64;
    tag(&mut out, "<sortlist>");
    out.extend_from_slice(&vec![0u8; (k + 1) * 2]);
    tag(&mut out, "</sortlist>");
    map[5] = out.len() as u64;
    tag(&mut out, "<formats>");
    for f in &formats {
        out.extend_from_slice(&fixed(f, 57));
    }
    tag(&mut out, "</formats>");
    map[6] = out.len() as u64;
    tag(&mut out, "<value_label_names>");
    for j in 0..k {
        out.extend_from_slice(&fixed(if sets.iter().any(|(i, _)| *i == j) { &names[j] } else { "" }, 129));
    }
    tag(&mut out, "</value_label_names>");
    map[7] = out.len() as u64;
    tag(&mut out, "<variable_labels>");
    for v in &ds.variables {
        let short: String = v.label.chars().take(80).collect();
        out.extend_from_slice(&fixed(&short, 321));
    }
    tag(&mut out, "</variable_labels>");
    map[8] = out.len() as u64;
    tag(&mut out, "<characteristics></characteristics>");
    map[9] = out.len() as u64;
    tag(&mut out, "<data>");
    const MISSING: u64 = 0x7FE0_0000_0000_0000;
    let mut strls: Vec<(u32, u64, Vec<u8>)> = Vec::new();
    for r in 0..n {
        for (j, (v, c)) in ds.variables.iter().zip(ds.columns.iter()).enumerate() {
            match (c, &kinds[j]) {
                (Column::Numeric(x), _) => {
                    let bits = match x[r] {
                        None => MISSING,
                        Some(value) => match extended[j].iter().find(|(lo, hi, _)| value >= *lo && value <= *hi) {
                            Some((_, _, letter)) => MISSING + (u64::from(*letter) << 40),
                            None => {
                                let stored = match v.date {
                                    Some(DateKind::Date) => value + DAYS_1960_TO_1970,
                                    Some(DateKind::DateTime) => (value + DAYS_1960_TO_1970 * crate::dates::DAY) * 1000.0,
                                    Some(DateKind::Time) => value * 1000.0,
                                    None => value,
                                };
                                stored.to_bits()
                            }
                        },
                    };
                    out.extend_from_slice(&bits.to_le_bytes());
                }
                (Column::Text(x), Kind::Str(w)) => out.extend_from_slice(&fixed_exact(x[r].as_deref().unwrap_or(""), *w as usize)),
                (Column::Text(x), _) => {
                    // A long text is a reference (variable, observation) to its entry in the strL section; an empty
                    // one is (0, 0).
                    let (vj, obs) = match x[r].as_deref() {
                        Some(s) if !s.is_empty() => {
                            strls.push((j as u32 + 1, r as u64 + 1, s.as_bytes().to_vec()));
                            (j as u64 + 1, r as u64 + 1)
                        }
                        _ => (0, 0),
                    };
                    out.extend_from_slice(&(vj as u16).to_le_bytes());
                    out.extend_from_slice(&obs.to_le_bytes()[..6]);
                }
            }
        }
    }
    tag(&mut out, "</data>");
    map[10] = out.len() as u64;
    tag(&mut out, "<strls>");
    for (vj, obs, data) in &strls {
        tag(&mut out, "GSO");
        out.extend_from_slice(&vj.to_le_bytes());
        out.extend_from_slice(&obs.to_le_bytes());
        out.push(130); // text, ending in a NUL that the length counts
        out.extend_from_slice(&(data.len() as u32 + 1).to_le_bytes());
        out.extend_from_slice(data);
        out.push(0);
    }
    tag(&mut out, "</strls>");
    map[11] = out.len() as u64;
    tag(&mut out, "<value_labels>");
    for (j, entries) in &sets {
        let mut offsets = Vec::new();
        let mut text = Vec::new();
        for (_, l) in entries {
            offsets.push(text.len() as u32);
            text.extend_from_slice(l.as_bytes());
            text.push(0);
        }
        let mut table = Vec::new();
        table.extend_from_slice(&(entries.len() as u32).to_le_bytes());
        table.extend_from_slice(&(text.len() as u32).to_le_bytes());
        for o in &offsets {
            table.extend_from_slice(&o.to_le_bytes());
        }
        for (value, _) in entries {
            table.extend_from_slice(&value.to_le_bytes());
        }
        table.extend_from_slice(&text);
        tag(&mut out, "<lbl>");
        out.extend_from_slice(&(table.len() as u32).to_le_bytes());
        out.extend_from_slice(&fixed(&names[*j], 129));
        out.extend_from_slice(&[0u8; 3]);
        out.extend_from_slice(&table);
        tag(&mut out, "</lbl>");
    }
    tag(&mut out, "</value_labels>");
    map[12] = out.len() as u64;
    tag(&mut out, "</stata_dta>");
    map[13] = out.len() as u64;
    for (i, m) in map.iter().enumerate() {
        out[map_at + i * 8..map_at + i * 8 + 8].copy_from_slice(&m.to_le_bytes());
    }
    Ok((out, notes))
}

/// `s` in exactly `n` bytes (a fixed-width text cell): cut at a character boundary, padded with NULs.
fn fixed_exact(s: &str, n: usize) -> Vec<u8> {
    let mut end = s.len().min(n);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    let mut b = s.as_bytes()[..end].to_vec();
    b.resize(n, 0);
    b
}

// ---------------------------------------------------------------- .xlsx

/// A column's letters: 0 is A, 26 is AA.
fn column_letters(mut j: usize) -> String {
    let mut s = Vec::new();
    loop {
        s.push(b'A' + (j % 26) as u8);
        if j < 26 {
            break;
        }
        j = j / 26 - 1;
    }
    s.reverse();
    String::from_utf8(s).expect("letters")
}

fn xml_text(s: &str) -> String {
    s.chars()
        .filter(|c| !matches!(c, '\u{0}'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}'))
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Days from 1899-12-30 (where a workbook's dates count from) to 1970-01-01.
const DAYS_1899_TO_1970: f64 = 25_569.0;

/// The dataset as an .xlsx workbook, with what it couldn't keep: a sheet "Data" with the names in the first row, and a
/// sheet "Variables" with each variable's label, measure, value labels and missing codes (a workbook has no place for
/// them in the data). Dates are workbook dates; a column with a date before 1 March 1900 or after 9999, or a negative
/// span of time, is written as ISO text, since workbooks can't count those.
pub fn to_xlsx(ds: &Dataset) -> Result<(Vec<u8>, Vec<String>)> {
    use zip::write::SimpleFileOptions;
    let n = ds.n_rows();
    if n + 1 > 1_048_576 || ds.variables.len() > 16_384 {
        return Err(Error::Invalid(format!("A workbook sheet holds at most 1,048,575 cases and 16,384 variables; this dataset has {n} cases and {} variables. Use .csv, .sav or .dta.", ds.variables.len())));
    }
    let mut notes = vec!["Labels, measures, value labels and missing codes are on the sheet \"Variables\"; opening the workbook again reads the data sheet only, so they would need setting again.".to_string()];
    // A date column with a date a workbook can't count (before 1 March 1900 or after 9999), or a span column with a
    // negative span, is written whole as ISO text: a column of dates and text reads as text everywhere, with the dates
    // as serial numbers.
    let serial = |kind: DateKind, value: f64| match kind {
        DateKind::Date => value + DAYS_1899_TO_1970,
        DateKind::DateTime => value / crate::dates::DAY + DAYS_1899_TO_1970,
        DateKind::Time => value / crate::dates::DAY,
    };
    let as_text: Vec<bool> = ds
        .variables
        .iter()
        .zip(ds.columns.iter())
        .map(|(v, c)| match (v.date, c) {
            (Some(kind), Column::Numeric(x)) => x.iter().flatten().filter(|value| value.is_finite()).any(|&value| {
                let s = serial(kind, value);
                if kind == DateKind::Time { s < 0.0 } else { !(61.0..2_958_466.0).contains(&s) }
            }),
            _ => false,
        })
        .collect();
    let mut sheet = String::from(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#);
    let inline = |r: &str, s: &str| format!(r#"<c r="{r}" t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#, xml_text(s));
    sheet += r#"<row r="1">"#;
    for (j, v) in ds.variables.iter().enumerate() {
        sheet += &inline(&format!("{}1", column_letters(j)), &v.name);
    }
    sheet += "</row>";
    for r in 0..n {
        sheet += &format!(r#"<row r="{}">"#, r + 2);
        for (j, (v, c)) in ds.variables.iter().zip(ds.columns.iter()).enumerate() {
            let at = format!("{}{}", column_letters(j), r + 2);
            match c {
                Column::Numeric(x) => match x[r] {
                    None => {}
                    Some(value) if !value.is_finite() => {}
                    Some(value) => match v.date {
                        None => sheet += &format!(r#"<c r="{at}"><v>{}</v></c>"#, number(value)),
                        Some(kind) if as_text[j] => sheet += &inline(&at, &crate::dates::format(kind, value)),
                        Some(kind) => {
                            let style = match kind {
                                DateKind::Date => 1,
                                DateKind::DateTime => 2,
                                DateKind::Time => 3,
                            };
                            sheet += &format!(r#"<c r="{at}" s="{style}"><v>{}</v></c>"#, number(serial(kind, value)));
                        }
                    },
                },
                Column::Text(x) => {
                    if let Some(s) = x[r].as_deref().filter(|s| !s.is_empty()) {
                        if s.chars().count() > 32_767 {
                            return Err(Error::Invalid(format!("{} has a text longer than the 32,767 characters a workbook cell holds. Use .csv, .sav or .dta.", v.name)));
                        }
                        sheet += &inline(&at, s);
                    }
                }
            }
        }
        sheet += "</row>";
    }
    sheet += "</sheetData></worksheet>";
    let texted = |time: bool| ds.variables.iter().zip(&as_text).filter(|(v, t)| **t && (v.date == Some(DateKind::Time)) == time).map(|(v, _)| v.name.clone()).collect::<Vec<_>>();
    let (early, negative) = (texted(false), texted(true));
    if !early.is_empty() {
        notes.push(format!("A workbook counts dates from 1 March 1900 to 9999 only, so these are written as text (2024-03-01): {}.", early.join(", ")));
    }
    if !negative.is_empty() {
        notes.push(format!("A workbook can't show a negative span of time, so these are written as text (-01:30:00): {}.", negative.join(", ")));
    }

    let mut vars = String::from(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1">"#);
    for (j, h) in ["Name", "Label", "Type", "Measure", "Value labels", "Missing codes"].iter().enumerate() {
        vars += &inline(&format!("{}1", column_letters(j)), h);
    }
    vars += "</row>";
    for (i, (v, c)) in ds.variables.iter().zip(ds.columns.iter()).enumerate() {
        let r = i + 2;
        let kind = match (c, v.date) {
            (Column::Text(_), _) => "Text".to_string(),
            (_, Some(k)) => k.words().to_string(),
            _ => "Numeric".to_string(),
        };
        let measure = match v.measure {
            Measure::Nominal => "Nominal",
            Measure::Ordinal => "Ordinal",
            Measure::Scale => "Scale",
        };
        let labels = v.value_labels.iter().map(|l| format!("{} = {}", v.number_text(l.value), l.label)).collect::<Vec<_>>().join("; ");
        let missing = v
            .missing_values
            .iter()
            .map(|m| v.number_text(*m))
            .chain(v.missing_ranges.iter().map(|(lo, hi)| format!("{} to {}", v.number_text(*lo), v.number_text(*hi))))
            .collect::<Vec<_>>()
            .join(", ");
        vars += &format!(r#"<row r="{r}">"#);
        for (j, cell) in [v.name.as_str(), &v.label, &kind, measure, &labels, &missing].iter().enumerate() {
            if !cell.is_empty() {
                vars += &inline(&format!("{}{r}", column_letters(j)), cell);
            }
        }
        vars += "</row>";
    }
    vars += "</sheetData></worksheet>";

    let files: [(&str, String); 7] = [
        ("[Content_Types].xml", r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/worksheets/sheet2.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/></Types>"#.into()),
        ("_rels/.rels", r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#.into()),
        ("xl/workbook.xml", r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" sheetId="1" r:id="rId1"/><sheet name="Variables" sheetId="2" r:id="rId2"/></sheets></workbook>"#.into()),
        ("xl/_rels/workbook.xml.rels", r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet2.xml"/><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#.into()),
        // Style 1 is a date (yyyy-mm-dd), 2 a date and time, 3 a span of hours ([h]:mm:ss, built-in format 46).
        ("xl/styles.xml", r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><numFmts count="2"><numFmt numFmtId="164" formatCode="yyyy-mm-dd"/><numFmt numFmtId="165" formatCode="yyyy-mm-dd hh:mm:ss"/></numFmts><fonts count="1"><font><sz val="11"/><name val="Calibri"/></font></fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="4"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="164" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/><xf numFmtId="165" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/><xf numFmtId="46" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/></cellXfs></styleSheet>"#.into()),
        ("xl/worksheets/sheet1.xml", sheet),
        ("xl/worksheets/sheet2.xml", vars),
    ];
    let mut zw = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, body) in files {
        zw.start_file(name, options).map_err(|e| Error::Invalid(format!("The workbook could not be written: {e}")))?;
        zw.write_all(body.as_bytes())?;
    }
    let bytes = zw.finish().map_err(|e| Error::Invalid(format!("The workbook could not be written: {e}")))?.into_inner();
    Ok((bytes, notes))
}

/// Decimal places a value needs, up to 16 (for the display format only; the stored value is the full double).
fn decimals(n: f64) -> usize {
    if !n.is_finite() || n.fract() == 0.0 {
        return 0;
    }
    let s = format!("{n}");
    s.split_once('.').map_or(0, |(_, f)| f.trim_end_matches('0').len())
}
