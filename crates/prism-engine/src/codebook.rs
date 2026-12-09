//! Files written by Prism Codebook, the suite's data-preparation tool. Its clean CSV comes with a dictionary beside it
//! (`<name>.dictionary.json`), and its workbook carries the same dictionary on a Variables sheet and a Value labels
//! sheet. When one is there, each variable is read as the dictionary says rather than guessed: an identifier stays
//! text (0007 keeps its zeros), text keeps its spaces, dates are dates, and the labels, measures, value labels and
//! missing codes come across.

use crate::dates::DateKind;
use crate::import::{date_column, iso_column, ImportReport, RawCell};
use crate::model::{format_code, Column, Dataset, Measure, Role, ValueLabel};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    Numeric,
    Text,
    Date,
}

/// One variable as the dictionary describes it.
#[derive(Debug, Clone)]
pub(crate) struct Entry {
    pub name: String,
    label: String,
    kind: Kind,
    level: Option<Measure>,
    identifier: bool,
    labels: Vec<ValueLabel>,
    /// Whether the dictionary labels text values, which are not kept here.
    text_labels: bool,
    num_codes: Vec<f64>,
    text_codes: Vec<String>,
    range: Option<(f64, f64)>,
    notes: String,
}

fn kind(word: &str) -> Option<Kind> {
    match word.trim() {
        "numeric" => Some(Kind::Numeric),
        "text" => Some(Kind::Text),
        "date" => Some(Kind::Date),
        _ => None,
    }
}

fn level(word: &str) -> Option<Measure> {
    match word.trim() {
        "nominal" => Some(Measure::Nominal),
        "ordinal" => Some(Measure::Ordinal),
        "scale" => Some(Measure::Scale),
        _ => None,
    }
}

/// The dictionary file Prism Codebook writes beside its CSV (`"format": "prism-codebook-dictionary"`, version 1).
pub(crate) fn from_json(bytes: &[u8]) -> Option<Vec<Entry>> {
    let doc: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    if doc.get("format")?.as_str()? != "prism-codebook-dictionary" || doc.get("formatVersion")?.as_u64()? != 1 {
        return None;
    }
    let mut out = Vec::new();
    for v in doc.get("variables")?.as_array()? {
        let text = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
        let kind = kind(&text("type"))?;
        let mut e = Entry {
            name: text("name"),
            label: text("label"),
            kind,
            level: level(&text("level")),
            identifier: text("role") == "identifier",
            labels: Vec::new(),
            text_labels: false,
            num_codes: Vec::new(),
            text_codes: Vec::new(),
            range: None,
            notes: v.get("notes").and_then(|n| n.as_array()).map(|n| n.iter().filter_map(|s| s.as_str()).collect::<Vec<_>>().join("\n")).unwrap_or_default(),
        };
        for l in v.get("valueLabels").and_then(|x| x.as_array()).into_iter().flatten() {
            let label = l.get("label").and_then(|x| x.as_str()).unwrap_or("").to_string();
            match l.get("value") {
                Some(serde_json::Value::Number(n)) => e.labels.push(ValueLabel { value: n.as_f64()?, label }),
                Some(_) => e.text_labels = true,
                None => {}
            }
        }
        if let Some(m) = v.get("missing") {
            for c in m.get("codes").and_then(|x| x.as_array()).into_iter().flatten() {
                match c.get("value") {
                    Some(serde_json::Value::Number(n)) => e.num_codes.push(n.as_f64()?),
                    Some(serde_json::Value::String(s)) => e.text_codes.push(s.clone()),
                    _ => {}
                }
            }
            if let Some(r) = m.get("range").and_then(|x| x.as_array()) {
                e.range = Some((r.first()?.as_f64()?, r.get(1)?.as_f64()?));
            }
        }
        out.push(e);
    }
    Some(out)
}

/// The heading of Prism Codebook's Variables sheet starts with these.
const VARIABLES_HEAD: [&str; 3] = ["ID", "Original name", "Name"];

pub(crate) fn cell_text(c: &RawCell) -> String {
    match c {
        RawCell::Empty => String::new(),
        RawCell::Text(s) => s.clone(),
        RawCell::Number(n) => format_code(*n),
        RawCell::Date { serial, .. } => crate::xlsx::serial_to_iso(*serial),
    }
}

/// Whether a sheet's first row is the heading of Prism Codebook's Variables sheet.
pub(crate) fn is_variables_sheet(rows: &[Vec<RawCell>]) -> bool {
    rows.first().is_some_and(|h| h.len() >= VARIABLES_HEAD.len() && h.iter().zip(VARIABLES_HEAD).all(|(c, w)| cell_text(c).trim() == w))
}

/// Splits a cell of Prism Codebook's missing values (`999 = Refused; 900 to 998`) at the semicolons that have no `\`
/// before them, and each part at its `=`, taking the escapes out.
fn missing_parts(s: &str) -> Vec<(String, Option<String>)> {
    let mut parts = vec![(String::new(), None::<String>)];
    let mut esc = false;
    for ch in s.chars() {
        let (value, meaning) = parts.last_mut().unwrap();
        match (esc, ch) {
            (false, '\\') => esc = true,
            (false, ';') => parts.push((String::new(), None)),
            (false, '=') if meaning.is_none() => *meaning = Some(String::new()),
            _ => {
                meaning.as_mut().unwrap_or(value).push(ch);
                esc = false;
            }
        }
    }
    parts.into_iter().map(|(v, m)| (v.trim().to_string(), m.map(|m| m.trim().to_string()))).filter(|(v, _)| !v.is_empty()).collect()
}

/// The dictionary from Prism Codebook's Variables and Value labels sheets.
pub(crate) fn from_sheets(variables: &[Vec<RawCell>], value_labels: &[Vec<RawCell>]) -> Option<Vec<Entry>> {
    if !is_variables_sheet(variables) {
        return None;
    }
    let head: Vec<String> = variables[0].iter().map(|c| cell_text(c).trim().to_string()).collect();
    let col = |w: &str| head.iter().position(|h| h == w);
    let (name, label, typ, lev, role, missing, notes) = (col("Name")?, col("Label"), col("Type")?, col("Level"), col("Role"), col("Missing values"), col("Notes"));
    let get = |row: &[RawCell], k: Option<usize>| k.and_then(|k| row.get(k)).map(cell_text).unwrap_or_default();
    let mut out = Vec::new();
    for row in variables.iter().skip(1).filter(|r| r.iter().any(|c| !matches!(c, RawCell::Empty))) {
        let kind = kind(&get(row, Some(typ)))?;
        let mut e = Entry {
            name: get(row, Some(name)),
            label: get(row, label),
            kind,
            level: level(&get(row, lev)),
            identifier: get(row, role).trim() == "identifier",
            labels: Vec::new(),
            text_labels: false,
            num_codes: Vec::new(),
            text_codes: Vec::new(),
            range: None,
            notes: get(row, notes),
        };
        for (value, meaning) in missing_parts(&get(row, missing)) {
            if meaning.is_none() && value == "blank is a valid answer" {
                continue;
            }
            let range = value.split_once(" to ").and_then(|(a, b)| Some((a.trim().parse::<f64>().ok()?, b.trim().parse::<f64>().ok()?)));
            match (kind, range, value.parse::<f64>()) {
                (Kind::Text, ..) => e.text_codes.push(value),
                (_, Some(r), _) if meaning.is_none() => e.range = Some(r),
                (_, _, Ok(x)) => e.num_codes.push(x),
                _ => return None,
            }
        }
        out.push(e);
    }
    let lhead: Vec<String> = value_labels.first().map(|h| h.iter().map(|c| cell_text(c).trim().to_string()).collect()).unwrap_or_default();
    let lcol = |w: &str| lhead.iter().position(|h| h == w);
    if let (Some(var), Some(value), Some(label)) = (lcol("Variable"), lcol("Value"), lcol("Label")) {
        for row in value_labels.iter().skip(1) {
            let Some(e) = out.iter_mut().find(|e| e.name == get(row, Some(var))) else { continue };
            let label = get(row, Some(label));
            match (e.kind, row.get(value)) {
                (Kind::Text, _) => e.text_labels = true,
                (_, Some(RawCell::Number(x))) => e.labels.push(ValueLabel { value: *x, label }),
                (_, Some(c)) => match cell_text(c).trim().parse::<f64>() {
                    Ok(x) => e.labels.push(ValueLabel { value: x, label }),
                    Err(_) => e.text_labels = true,
                },
                _ => {}
            }
        }
    }
    Some(out)
}

/// A CSV file's cells exactly as written (no spaces taken off), for reading with a dictionary; None if it isn't
/// UTF-8 or its rows don't all have the header's width.
pub(crate) fn csv_cells(bytes: &[u8]) -> Option<(Vec<String>, Vec<Vec<RawCell>>)> {
    let text = std::str::from_utf8(bytes).ok()?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut rdr = csv::ReaderBuilder::new().has_headers(true).from_reader(text.as_bytes());
    let headers: Vec<String> = rdr.headers().ok()?.iter().map(str::to_string).collect();
    let mut rows = Vec::new();
    for record in rdr.records() {
        let record = record.ok()?;
        rows.push(record.iter().map(|s| if s.is_empty() { RawCell::Empty } else { RawCell::Text(s.to_string()) }).collect());
    }
    Some((headers, rows))
}

/// The opening message's words for text missing codes, which are made empty because only numbers can be declared
/// missing here. Shared with the .sav reader.
pub(crate) const TEXT_CODES_BLANKED: &str = "Cells holding a missing code of a text variable were made empty, so they count as missing (only numbers can be declared missing here):";

/// "1 cell", "3 cells".
pub(crate) fn cells_word(n: usize) -> String {
    if n == 1 { "1 cell".into() } else { format!("{n} cells") }
}

/// The dataset, every column read as the dictionary says. None when the dictionary doesn't describe these columns (other
/// names, or a value that isn't what its type says), so the file is read the usual way.
pub(crate) fn build(name: &str, headers: &[String], rows: &[Vec<RawCell>], dict: &[Entry], report: &mut ImportReport) -> Option<Dataset> {
    if headers.len() != dict.len() || headers.iter().zip(dict).any(|(h, e)| h.trim() != e.name) {
        return None;
    }
    let mut ds = Dataset::new(name);
    let (mut text_codes, mut text_labels) = (Vec::new(), Vec::new());
    for (j, e) in dict.iter().enumerate() {
        let cells: Vec<RawCell> = rows.iter().map(|r| r.get(j).cloned().unwrap_or(RawCell::Empty)).collect();
        let (column, date) = match e.kind {
            Kind::Text => {
                // Only numbers can be declared missing here, so a cell holding one of the variable's text missing
                // codes is made empty (system missing), and the message counts them.
                let mut blanked = 0;
                let v: Vec<Option<String>> = cells
                    .iter()
                    .map(|c| (!matches!(c, RawCell::Empty)).then(|| cell_text(c)))
                    .map(|t| match t {
                        Some(t) if e.text_codes.contains(&t) => {
                            blanked += 1;
                            None
                        }
                        t => t,
                    })
                    .collect();
                if !e.text_codes.is_empty() {
                    text_codes.push(format!("{} ({}: {})", e.name, e.text_codes.join(", "), cells_word(blanked)));
                }
                (Column::Text(v), None)
            }
            Kind::Numeric => {
                let mut v = Vec::with_capacity(cells.len());
                for c in &cells {
                    v.push(match c {
                        RawCell::Empty => None,
                        RawCell::Number(x) => Some(*x),
                        RawCell::Text(s) => Some(s.trim().parse::<f64>().ok().filter(|x| x.is_finite())?),
                        RawCell::Date { .. } => return None,
                    });
                }
                (Column::Numeric(v), None)
            }
            Kind::Date if cells.iter().all(|c| matches!(c, RawCell::Empty)) => (Column::Numeric(vec![None; cells.len()]), Some(DateKind::Date)),
            Kind::Date => {
                let (k, v) = date_column(&cells).or_else(|| iso_column(&cells))?;
                (Column::Numeric(v), Some(k))
            }
        };
        ds.add_variable(&e.name, column).ok()?;
        let v = ds.variables.last_mut()?;
        v.label = e.label.clone();
        v.notes = e.notes.clone();
        v.date = date;
        if date.is_none() {
            if let Some(m) = e.level {
                v.measure = m;
            }
        }
        if e.identifier {
            v.role = Some(Role::Id);
            v.measure = Measure::Nominal;
        }
        if e.kind == Kind::Text {
            if e.text_labels {
                text_labels.push(e.name.clone());
            }
        } else {
            v.value_labels = e.labels.clone();
            v.value_labels.sort_by(|a, b| a.value.total_cmp(&b.value));
            v.missing_values = e.num_codes.clone();
            v.missing_ranges = e.range.into_iter().collect();
        }
    }
    report.rows = ds.n_rows();
    report.variables = ds.variables.len();
    if !text_labels.is_empty() {
        report.notes.push(format!("Value labels on text variables were not kept: {}.", text_labels.join(", ")));
    }
    if !text_codes.is_empty() {
        report.notes.push(format!("{} {}.", TEXT_CODES_BLANKED, text_codes.join("; ")));
    }
    Some(ds)
}

/// Reads a CSV file with the Prism Codebook dictionary written beside it. None when the dictionary isn't one or doesn't
/// fit the file; the caller then reads it the usual way and says so.
pub fn read_csv(bytes: &[u8], name: &str, dictionary: &[u8], dictionary_name: &str) -> Option<(Dataset, ImportReport)> {
    let dict = from_json(dictionary)?;
    let (headers, rows) = csv_cells(bytes)?;
    let mut report = ImportReport::default();
    let ds = build(name, &headers, &rows, &dict, &mut report)?;
    report.notes.insert(0, format!("The file was written by Prism Codebook, so each variable's type, label, measure, value labels and missing codes were read from {dictionary_name} beside it."));
    Some((ds, report))
}

/// The dictionary file Prism Codebook writes beside a CSV file: `clean.dictionary.json` for `clean.csv`.
pub fn dictionary_path(csv: &std::path::Path) -> Option<std::path::PathBuf> {
    if crate::import::extension(&csv.to_string_lossy()).as_deref() != Some("csv") {
        return None;
    }
    let stem = csv.file_stem()?.to_str()?;
    Some(csv.with_file_name(format!("{stem}.dictionary.json"))).filter(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    const DICT: &str = r#"{"format":"prism-codebook-dictionary","formatVersion":1,"variables":[
        {"name":"id","label":"","type":"text","level":"nominal","role":"identifier","valueLabels":[],"missing":{"codes":[]}},
        {"name":"visit","label":"","type":"date","level":"nominal","role":"normal","valueLabels":[],"missing":{"codes":[]}},
        {"name":"q1","label":"I like it","type":"numeric","level":"ordinal","role":"normal",
         "valueLabels":[{"value":1.0,"label":"No"},{"value":2.0,"label":"Yes"},{"value":99.0,"label":"Prefer not to answer"}],
         "missing":{"codes":[{"value":99.0,"meaning":"Prefer not to answer"}],"range":[90.0,98.0]},"notes":["Asked twice."]},
        {"name":"city","label":"","type":"text","level":"nominal","role":"normal","valueLabels":[],"missing":{"codes":[{"value":"n/a","meaning":"Not applicable"}]}}]}"#;

    #[test]
    fn a_codebook_csv_reads_as_its_dictionary_says() {
        let csv = "id,visit,q1,city\n0007,2025-01-01,2, Ottawa \n0010,,99,n/a\n";
        let (ds, report) = read_csv(csv.as_bytes(), "clean", DICT.as_bytes(), "clean.dictionary.json").unwrap();
        assert_eq!(ds.columns[0], Column::Text(vec![Some("0007".into()), Some("0010".into())]));
        assert_eq!(ds.variables[0].role, Some(Role::Id));
        assert!(ds.variables[1].date.is_some());
        let q1 = &ds.variables[2];
        assert_eq!((q1.label.as_str(), q1.measure, q1.missing_values.clone(), q1.missing_ranges.clone()), ("I like it", Measure::Ordinal, vec![99.0], vec![(90.0, 98.0)]));
        assert_eq!(q1.value_labels.len(), 3);
        assert_eq!(q1.notes, "Asked twice.");
        assert_eq!(ds.columns[3], Column::Text(vec![Some(" Ottawa ".into()), None]), "the text missing code is made empty");
        assert!(report.notes.iter().any(|n| n.contains("were made empty") && n.contains("city (n/a: 1 cell)")), "{:?}", report.notes);
    }

    #[test]
    fn a_dictionary_that_does_not_fit_is_not_used() {
        assert!(read_csv(b"id,other\n1,2\n", "x", DICT.as_bytes(), "d").is_none());
        assert!(read_csv(b"id,visit,q1,city\n1,2025-01-01,lots,x\n", "x", DICT.as_bytes(), "d").is_none());
        assert!(read_csv(b"id,visit,q1,city\n1,2025-01-01,1,x\n", "x", b"{\"format\":\"other\"}", "d").is_none());
    }

    #[test]
    fn a_codebook_workbook_reads_its_variables_sheet() {
        let t = |s: &str| if s.is_empty() { RawCell::Empty } else { RawCell::Text(s.into()) };
        let row = |cells: &[&str]| cells.iter().map(|s| t(s)).collect::<Vec<_>>();
        let vars = vec![
            row(&["ID", "Original name", "Name", "Label", "Type", "Level", "Role", "Missing values", "Blank cells", "Scales", "Reverse coded", "Scale min", "Scale max", "Origin", "Notes", "Explanation"]),
            row(&["v1", "id", "id", "", "text", "nominal", "identifier", "", "system missing"]),
            row(&["v2", "income", "income", "Income", "numeric", "ordinal", "", "999 = Refused; 900 to 998", "system missing"]),
            row(&["v3", "city", "city", "", "text", "nominal", "", "n/a = Not applicable", "system missing"]),
        ];
        let labels = vec![row(&["Variable", "Value", "Label", "Declared missing"]), vec![t("income"), RawCell::Number(999.0), t("Refused"), t("yes")]];
        let dict = from_sheets(&vars, &labels).unwrap();
        let headers = ["id".to_string(), "income".into(), "city".into()];
        let data = vec![vec![t("0007"), RawCell::Number(950.0), t("n/a")], vec![t("0010"), RawCell::Number(40.0), t(" Ottawa")]];
        let mut report = ImportReport::default();
        let ds = build("clean", &headers, &data, &dict, &mut report).unwrap();
        assert_eq!(ds.columns[0], Column::Text(vec![Some("0007".into()), Some("0010".into())]));
        let inc = &ds.variables[1];
        assert_eq!((inc.missing_values.clone(), inc.missing_ranges.clone(), inc.value_labels.len(), inc.measure), (vec![999.0], vec![(900.0, 998.0)], 1, Measure::Ordinal));
        assert_eq!(ds.columns[2], Column::Text(vec![None, Some(" Ottawa".into())]));
        assert!(report.notes.iter().any(|n| n.contains("city (n/a: 1 cell)")), "{:?}", report.notes);
        assert!(!is_variables_sheet(&labels));
    }

    #[test]
    fn missing_values_cells_split_at_unescaped_semicolons() {
        assert_eq!(missing_parts("999 = Refused; 900 to 998"), vec![("999".into(), Some("Refused".into())), ("900 to 998".into(), None)]);
        assert_eq!(missing_parts(r"x\;y = a \= b"), vec![("x;y".into(), Some("a = b".into()))]);
    }
}
