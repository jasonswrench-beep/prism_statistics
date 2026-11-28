//! Reading files into datasets: CSV, TSV and `.xlsx` (see `xlsx.rs`). `.sav`, `.dta`, `.sas7bdat`, `.jasp` data and
//! online spreadsheets follow (decision D06).

use std::io::Read;
use std::path::Path;

use crate::dates::{DateKind, DAY};
use crate::error::{Error, Result};
use crate::model::{valid_name, Column, Dataset};

/// What happened during an import, for the import report shown to the user.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ImportReport {
    pub rows: usize,
    pub variables: usize,
    /// Header names that had to be changed to be valid, unique variable names: (original, used).
    pub renamed: Vec<(String, String)>,
    /// Rows that were shorter than the header and were padded with empty cells.
    pub short_rows: usize,
    /// Rows that had more fields than the header; the extra fields were left out.
    #[serde(default)]
    pub long_rows: usize,
    /// Blank lines (text files) or fully empty rows (workbooks) that were left out.
    #[serde(default)]
    pub skipped_blank_rows: usize,
    /// The sheet that was read, for a workbook.
    #[serde(default)]
    pub sheet: Option<String>,
    /// The workbook's other sheets, which were not read.
    #[serde(default)]
    pub other_sheets: Vec<String>,
    /// Anything else the user should know, in plain words.
    #[serde(default)]
    pub notes: Vec<String>,
    /// For a .sas7bdat file: each variable's format name (variable, format), so value labels from a catalog
    /// (.sas7bcat) can be attached, at import or later.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sas_formats: Vec<(String, String)>,
}

/// One cell as read from a file, before the column's type is decided.
#[derive(Debug, Clone, PartialEq)]
pub enum RawCell {
    Empty,
    Number(f64),
    Text(String),
    /// A workbook's date cell: its serial day number; `span` when it is formatted as a span of time.
    Date { serial: f64, span: bool },
}

/// Reads a delimited text file. The first row names the variables. A column whose non-empty cells all read as numbers
/// becomes numeric, and one whose non-empty cells are all ISO dates, dates with times or clock times (as PrismStatistics
/// writes them) becomes a date variable; any other column is text. Empty cells are system missing.
pub fn read_delimited<R: Read>(mut reader: R, delimiter: u8, name: &str) -> Result<(Dataset, ImportReport)> {
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes)?;
    read_text(&bytes, delimiter, name, false)
}

fn read_text(bytes: &[u8], delimiter: u8, name: &str, decimal_comma: bool) -> Result<(Dataset, ImportReport)> {
    let mut rdr = csv::ReaderBuilder::new().delimiter(delimiter).has_headers(true).flexible(true).from_reader(bytes);
    let headers: Vec<String> = rdr.headers()?.iter().map(|h| h.trim().trim_start_matches('\u{feff}').to_string()).collect();
    if headers.is_empty() || headers.iter().all(String::is_empty) {
        return Err(Error::NoHeader);
    }
    // The CSV reader skips an empty line without saying so; blank_lines counts them.
    let mut report = ImportReport { skipped_blank_rows: blank_lines(bytes, delimiter), ..Default::default() };
    // Each column's text is kept in one buffer, with where each cell ends, rather than as a string per cell: a
    // five-million-row file has tens of millions of cells, and a string each took several times the file's size. The
    // columns are made cells one at a time when their types are decided (`build_columns`).
    let width = headers.len();
    let mut texts: Vec<(String, Vec<usize>)> = vec![(String::new(), Vec::new()); width];
    let mut n_rows = 0usize;
    for record in rdr.records() {
        let record = record?;
        // A line of nothing but spaces is blank too. A row of delimiters (",,,") is a case with every cell empty, and
        // stays; so does an empty cell of a file with one column.
        if headers.len() > 1 && record.len() == 1 && record[0].trim().is_empty() {
            report.skipped_blank_rows += 1;
            continue;
        }
        if record.len() < headers.len() {
            report.short_rows += 1;
        } else if record.iter().skip(headers.len()).any(|f| !f.trim().is_empty()) {
            report.long_rows += 1;
        }
        for (c, (buf, ends)) in texts.iter_mut().enumerate() {
            buf.push_str(record.get(c).unwrap_or("").trim());
            ends.push(buf.len());
        }
        n_rows += 1;
    }
    let mut commas = Vec::new();
    let ds = build_columns(
        name,
        &headers,
        &mut |c| {
            let (buf, ends) = std::mem::take(&mut texts[c]);
            let mut start = 0;
            let mut cells: Vec<RawCell> = ends
                .iter()
                .map(|&end| {
                    let s = &buf[start..end];
                    start = end;
                    if s.is_empty() { RawCell::Empty } else { RawCell::Text(s.to_string()) }
                })
                .collect();
            debug_assert_eq!(cells.len(), n_rows);
            if decimal_comma && decimal_commas(&mut cells) {
                commas.push(c);
            }
            cells
        },
        &mut report,
        true,
    )?;
    if !commas.is_empty() {
        let names: Vec<&str> = commas.iter().filter_map(|&c| ds.variables.get(c)).map(|v| v.name.as_str()).collect();
        report.notes.push(format!("Decimal commas were read as numbers in {}.", names.join(", ")));
    }
    let rows = |n: usize| if n == 1 { "1 row".to_string() } else { format!("{n} rows") };
    if report.short_rows > 0 {
        report.notes.push(format!("{} had fewer fields than the header; the missing cells are empty.", rows(report.short_rows)));
    }
    if report.long_rows > 0 {
        report.notes.push(format!("{} had more fields than the header; the extra fields were left out. Check the delimiter and any quotes in those rows.", rows(report.long_rows)));
    }
    if report.skipped_blank_rows > 0 {
        let n = report.skipped_blank_rows;
        report.notes.push(if n == 1 { "1 blank line was left out.".to_string() } else { format!("{n} blank lines were left out.") });
    }
    Ok((ds, report))
}

/// Whether a column's every value is a number written with a decimal comma (3,25 or -0,5; at least one with the
/// comma, none with a point); if so, its values are made numbers with a decimal point.
fn decimal_commas(column: &mut [RawCell]) -> bool {
    let shape = |s: &str| {
        let t = s.strip_prefix('-').unwrap_or(s);
        let (a, b) = t.split_once(',').unwrap_or((t, "0"));
        !a.is_empty() && !b.is_empty() && a.bytes().all(|c| c.is_ascii_digit()) && b.bytes().all(|c| c.is_ascii_digit())
    };
    let texts = || column.iter().filter_map(|r| match r {
        RawCell::Text(s) => Some(s.as_str()),
        _ => None,
    });
    if !(texts().any(|s| s.contains(',')) && texts().all(shape)) {
        return false;
    }
    for r in column.iter_mut() {
        if let RawCell::Text(s) = r {
            *s = s.replace(',', ".");
        }
    }
    true
}

/// The empty lines between the header and the last row, outside quoted text: the lines the CSV reader skips. Empty
/// lines after the last row aren't counted.
fn blank_lines(bytes: &[u8], delimiter: u8) -> usize {
    let (mut counted, mut pending, mut seen_text) = (0, 0, false);
    let (mut line_empty, mut field_start, mut quoted) = (true, true, false);
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if quoted {
            if b == b'"' {
                if bytes.get(i + 1) == Some(&b'"') {
                    i += 1;
                } else {
                    quoted = false;
                }
            }
        } else if b == b'\n' || b == b'\r' {
            if b == b'\r' && bytes.get(i + 1) == Some(&b'\n') {
                i += 1;
            }
            if line_empty {
                pending += usize::from(seen_text);
            }
            (line_empty, field_start) = (true, true);
        } else {
            if line_empty {
                counted += pending;
                pending = 0;
                seen_text = true;
            }
            line_empty = false;
            quoted = field_start && b == b'"';
            field_start = b == delimiter;
        }
        i += 1;
    }
    counted
}

/// The delimiter of a text file whose extension doesn't say: tab, semicolon or comma, whichever the first line has
/// most of (comma when it has none).
fn sniff_delimiter(bytes: &[u8]) -> u8 {
    let first = bytes.split(|b| *b == b'\n').next().unwrap_or(&[]);
    let count = |d: u8| first.iter().filter(|b| **b == d).count();
    [b'\t', b';', b','].into_iter().max_by_key(|d| (count(*d), *d == b',')).filter(|d| count(*d) > 0).unwrap_or(b',')
}

/// Whether the bytes look like a binary file (a document, an archive, an image) rather than text.
fn looks_binary(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(8192)];
    head.starts_with(b"PK\x03\x04") || head.starts_with(b"%PDF") || head.starts_with(b"\xD0\xCF\x11\xE0") || head.contains(&0)
}

/// The file types the reader opens, for messages.
pub const OPENS: &str = ".csv, .tsv, .txt, .xlsx, .sav, .zsav, .dta, .sas7bdat and .jasp, and xAPI statements as .json,";

/// Builds a dataset from a header row and rows of raw cells, deciding each column's type and repairing names.
pub(crate) fn build_dataset(name: &str, headers: &[String], rows: Vec<Vec<RawCell>>, report: &mut ImportReport) -> Result<Dataset> {
    build(name, headers, rows, report, false)
}

/// [`build_dataset`]; `iso_text` also makes a column of ISO date text (a text file's) a date variable.
fn build(name: &str, headers: &[String], rows: Vec<Vec<RawCell>>, report: &mut ImportReport, iso_text: bool) -> Result<Dataset> {
    let width = headers.len();
    let mut columns: Vec<Vec<RawCell>> = vec![Vec::with_capacity(rows.len()); width];
    for row in rows {
        let mut row = row.into_iter();
        for column in columns.iter_mut() {
            column.push(row.next().unwrap_or(RawCell::Empty));
        }
    }
    build_columns(name, headers, &mut |c| std::mem::take(&mut columns[c]), report, iso_text)
}

/// [`build`] from columns of raw cells, asked for one at a time (`column(c)`, once each, in order), so only one column's
/// cells need exist beside the finished ones.
fn build_columns(name: &str, headers: &[String], column: &mut dyn FnMut(usize) -> Vec<RawCell>, report: &mut ImportReport, iso_text: bool) -> Result<Dataset> {
    let mut ds = Dataset::new(name);
    let (mut dated, mut nominal, mut codes): (Vec<String>, Vec<String>, Vec<String>) = Default::default();
    for (c, header) in headers.iter().enumerate() {
        let header = header.trim();
        let used = unique_name(&ds, header, c);
        if used != header {
            report.renamed.push((header.to_string(), used.clone()));
        }
        let last = ds.variables.len();
        let cells = column(c);
        if let Some((kind, values)) = date_column(&cells).or_else(|| if iso_text { iso_column(&cells) } else { None }) {
            ds.add_variable(&used, Column::Numeric(values))?;
            ds.variables[last].date = Some(kind);
            dated.push(format!("{used} ({})", kind.words()));
            continue;
        }
        ds.add_variable(&used, to_column(&cells))?;
        drop(cells);
        // Numbers are measured as scale, except an identifier (a different whole number for nearly every case). A few
        // codes (0 and 1, or a 1 to 5 rating) could be categories or numbers, and some analyses give other results for
        // a measure other than scale (a tree classifies such an outcome), so opening a file never decides that: the
        // message names them and Data Health offers the change.
        if let Column::Numeric(v) = &ds.columns[last] {
            let vals: Vec<f64> = v.iter().flatten().copied().collect();
            if crate::health::looks_like_identifier(&used, &vals) {
                ds.variables[last].measure = crate::model::Measure::Nominal;
                nominal.push(used.clone());
            } else if crate::health::two_codes(&vals) || crate::health::few_codes(&vals) {
                codes.push(used.clone());
            }
        }
    }
    if !dated.is_empty() {
        report.notes.push(format!("Dates and times: {}.", dated.join(", ")));
    }
    let first = |names: &[String]| {
        let (shown, rest) = names.split_at(names.len().min(6));
        format!("{}{}", shown.join(", "), if rest.is_empty() { String::new() } else { format!(" and {} more", rest.len()) })
    };
    if !nominal.is_empty() {
        report.notes.push(format!("Measured as nominal (identifiers): {}.", first(&nominal)));
    }
    if !codes.is_empty() {
        report.notes.push(format!("Measured as scale but holding only a few codes: {}. If they are categories or ratings, Data Health can set that.", first(&codes)));
    }
    report.rows = ds.n_rows();
    report.variables = ds.variables.len();
    Ok(ds)
}

/// Reads a `.csv`, `.tsv` or `.xlsx` file, choosing the reader from the extension.
pub fn read_file(path: &Path) -> Result<(Dataset, ImportReport)> {
    let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Dataset").to_string();
    let bytes = std::fs::read(path)?;
    read_bytes(&path.to_string_lossy(), &name, &bytes, None)
}

/// Reads a file's bytes, choosing the reader from the file name's extension. `sheet` picks a workbook sheet.
pub fn read_bytes(file_name: &str, name: &str, bytes: &[u8], sheet: Option<&str>) -> Result<(Dataset, ImportReport)> {
    match extension(file_name).as_deref() {
        Some("xlsx") | Some("xlsm") => crate::xlsx::read_xlsx(bytes, name, sheet),
        Some("xls") | Some("ods") => Err(Error::Invalid("Only .xlsx workbooks can be opened for now. Save the file as .xlsx or .csv and open that.".into())),
        Some("sav") | Some("zsav") => crate::statfile::read_sav(bytes, name),
        Some("dta") => crate::statfile::read_dta(bytes, name),
        Some("sas7bdat") => crate::statfile::read_sas7bdat(bytes, name),
        Some("jasp") => crate::statfile::read_jasp(bytes, name),
        // A project's dataset, so Add Cases and Add Variables can take one: a PrismQDA case table or an OpenAssess
        // results file, which are .pstat files (PSTAT-1). Its results and record stay in that project.
        Some("pstat") => {
            let p = crate::project::from_bytes(bytes)?;
            let mut notes = vec!["Only the project's data was read; its results stay in that project.".to_string()];
            if let Some(profile) = &p.profile {
                notes.push(format!("The file says it follows the profile \"{profile}\"."));
            }
            let report = ImportReport { rows: p.dataset.n_rows(), variables: p.dataset.variables.len(), notes, ..Default::default() };
            Ok((p.dataset, report))
        }
        Some("tsv") | Some("tab") => text_data(bytes, Some(b'\t'), name),
        Some("csv") => text_data(bytes, None, name),
        None | Some("txt") | Some("dat") | Some("data") => text_data(bytes, Some(0), name),
        // xAPI statements from a learning record store; any other JSON is refused.
        Some("json") | Some("jsonl") => match crate::xapi::parse(bytes).as_ref().and_then(crate::xapi::statements) {
            Some(list) => crate::xapi::read(&list, name),
            None => Err(Error::Invalid(format!("Only xAPI statements (a learning record store's export) can be opened from a JSON file. Save other tables as .csv and open that. PrismStatistics opens {OPENS} files."))),
        },
        Some(other) => Err(Error::Invalid(format!("PrismStatistics can't open .{other} files as data. It opens {OPENS} files."))),
    }
}

/// A delimited text file, refused when it isn't text at all. `delimiter`: the one a .tsv file has, 0 to take the one
/// its first line uses most (.txt), or None for a .csv file: a comma, unless its first line has semicolons and no comma
/// (as where the comma is the decimal mark), when decimal commas are read as numbers too.
///
/// UTF-8 is read as it is; UTF-16 (with its byte-order mark) is read too; other text is read as Windows-1252, the
/// Western European encoding older programs save in, and the report says so.
fn text_data(bytes: &[u8], delimiter: Option<u8>, name: &str) -> Result<(Dataset, ImportReport)> {
    let (text, note): (std::borrow::Cow<[u8]>, Option<&str>) = if let Some((enc, _)) = encoding_rs::Encoding::for_bom(bytes).filter(|(e, _)| *e != encoding_rs::UTF_8) {
        let (decoded, _, _) = enc.decode(bytes);
        (decoded.into_owned().into_bytes().into(), None)
    } else if looks_binary(bytes) {
        return Err(Error::Invalid(format!("This file isn't a text data file (it looks like a document, an archive or an image). PrismStatistics opens {OPENS} files.")));
    } else if std::str::from_utf8(bytes).is_ok() {
        (bytes.into(), None)
    } else {
        let (decoded, _, _) = encoding_rs::WINDOWS_1252.decode(bytes);
        (decoded.into_owned().into_bytes().into(), Some("The file isn't UTF-8 text, so it was read as Windows-1252 (Western European). If accented letters look wrong, save it from its program as UTF-8 and open it again."))
    };
    let first = text.split(|b| *b == b'\n').next().unwrap_or(&[]);
    let semicolons = delimiter.is_none() && !first.contains(&b',') && first.contains(&b';');
    let delimiter = match delimiter {
        Some(0) => sniff_delimiter(&text),
        Some(d) => d,
        None if semicolons => b';',
        None => b',',
    };
    let (ds, mut report) = read_text(&text, delimiter, name, semicolons)?;
    if semicolons {
        report.notes.insert(0, "The file separates its values with semicolons, so they were read that way.".into());
    }
    if let Some(n) = note {
        report.notes.insert(0, n.into());
    }
    Ok((ds, report))
}

pub fn extension(file_name: &str) -> Option<String> {
    Path::new(file_name).extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase)
}

/// A column whose every cell with a value is a date cell, as a date variable: times when all are times of day or spans,
/// dates when none has a time, dates with times otherwise.
fn date_column(cells: &[RawCell]) -> Option<(DateKind, Vec<Option<f64>>)> {
    let mut serials = Vec::new();
    for c in cells {
        match c {
            RawCell::Date { serial, span } if serial.is_finite() => serials.push((*serial, *span)),
            RawCell::Empty => {}
            _ => return None,
        }
    }
    if serials.is_empty() {
        return None;
    }
    let kind = if serials.iter().all(|(s, span)| *span || (0.0..1.0).contains(s)) {
        DateKind::Time
    } else if serials.iter().all(|(s, _)| s.fract() == 0.0) {
        DateKind::Date
    } else {
        DateKind::DateTime
    };
    // A serial is a day count from 1899-12-30, kept to about a hundredth of a second; whole seconds are meant.
    let epoch = crate::transform::days_from_civil(1899, 12, 30) as f64;
    let secs = |s: f64| {
        let x = s * DAY;
        if (x - x.round()).abs() < 0.0005 { x.round() } else { (x * 1000.0).round() / 1000.0 }
    };
    let value = |s: f64| match kind {
        DateKind::Date => s + epoch,
        DateKind::DateTime => secs(s) + epoch * DAY,
        DateKind::Time => secs(s),
    };
    Some((kind, cells.iter().map(|c| if let RawCell::Date { serial, .. } = c { Some(value(*serial)) } else { None }).collect()))
}

/// The shape of ISO text as [`crate::dates::format`] writes it: a date (2026-01-05, a year of four digits or more, a
/// minus for years before 1 BC), a date and time (2026-01-05T14:30:00, with a fraction of a second if any) or a clock
/// time (14:30:00, more than 24 hours or negative for a span).
fn iso_shape(s: &str) -> Option<DateKind> {
    let digits = |x: &str, n: std::ops::RangeInclusive<usize>| n.contains(&x.len()) && x.bytes().all(|b| b.is_ascii_digit());
    let day = |x: &str| {
        let x = x.strip_prefix('-').unwrap_or(x);
        let p: Vec<&str> = x.split('-').collect();
        p.len() == 3 && digits(p[0], 4..=7) && digits(p[1], 2..=2) && digits(p[2], 2..=2)
    };
    let clock = |x: &str| {
        let (whole, frac) = x.split_once('.').unwrap_or((x, "0"));
        let p: Vec<&str> = whole.split(':').collect();
        p.len() == 3 && digits(p[0], 2..=12) && digits(p[1], 2..=2) && digits(p[2], 2..=2) && digits(frac, 1..=9)
    };
    if let Some((d, t)) = s.split_once('T') {
        return (day(d) && clock(t)).then_some(DateKind::DateTime);
    }
    if day(s) {
        return Some(DateKind::Date);
    }
    clock(s.strip_prefix('-').unwrap_or(s)).then_some(DateKind::Time)
}

/// A text column whose every cell with a value is ISO date text, as a date variable: dates when every cell is a date,
/// dates with times when some have a time (the time is left out at midnight), times when every cell is a clock time.
/// Anything else, or a value that isn't a real date (2026-02-30), leaves the column as text.
fn iso_column(cells: &[RawCell]) -> Option<(DateKind, Vec<Option<f64>>)> {
    let mut kind = None;
    for c in cells {
        match c {
            RawCell::Empty => {}
            RawCell::Text(s) => {
                kind = Some(match (kind, iso_shape(s)?) {
                    (None, k) => k,
                    (Some(a), b) if a == b => a,
                    (Some(DateKind::Date), DateKind::DateTime) | (Some(DateKind::DateTime), DateKind::Date) => DateKind::DateTime,
                    _ => return None,
                });
            }
            _ => return None,
        }
    }
    let kind = kind?;
    let values: Option<Vec<Option<f64>>> = cells
        .iter()
        .map(|c| match c {
            RawCell::Text(s) => crate::dates::parse(kind, s).map(Some),
            _ => Some(None),
        })
        .collect();
    Some((kind, values?))
}

fn to_column(cells: &[RawCell]) -> Column {
    let as_number = |c: &RawCell| match c {
        RawCell::Number(n) => Some(*n),
        RawCell::Text(s) => parse_number(s),
        RawCell::Empty | RawCell::Date { .. } => None,
    };
    let numeric = cells.iter().all(|c| matches!(c, RawCell::Empty) || as_number(c).is_some());
    if numeric && cells.iter().any(|c| !matches!(c, RawCell::Empty)) {
        Column::Numeric(cells.iter().map(as_number).collect())
    } else {
        Column::Text(
            cells
                .iter()
                .map(|c| match c {
                    RawCell::Empty => None,
                    RawCell::Text(s) => Some(s.clone()),
                    RawCell::Number(n) => Some(crate::model::format_code(*n)),
                    RawCell::Date { serial, .. } => Some(crate::xlsx::serial_to_iso(*serial)),
                })
                .collect(),
        )
    }
}

fn parse_number(s: &str) -> Option<f64> {
    s.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Turns a header into a valid variable name that isn't taken yet.
pub(crate) fn unique_name(ds: &Dataset, header: &str, index: usize) -> String {
    let mut base: String = header.chars().map(|c| if c.is_alphanumeric() || c == '_' { c } else { '_' }).collect();
    base = base.trim_matches('_').to_string();
    if base.is_empty() {
        base = format!("V{}", index + 1);
    }
    if !base.chars().next().is_some_and(char::is_alphabetic) {
        base = format!("V_{base}");
    }
    base = base.chars().take(60).collect();
    let mut name = base.clone();
    let mut k = 2;
    while ds.find(&name).is_some() || !valid_name(&name) {
        name = format!("{base}_{k}");
        k += 1;
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_numbers_text_and_blanks() {
        let data = "id,group,score,note\n1,1,4.5,ok\n2,2,,\n3,1,-99,late\n";
        let (ds, report) = read_delimited(data.as_bytes(), b',', "t").unwrap();
        assert_eq!(report.rows, 3);
        assert_eq!(ds.columns[2], Column::Numeric(vec![Some(4.5), None, Some(-99.0)]));
        assert_eq!(ds.columns[3], Column::Text(vec![Some("ok".into()), None, Some("late".into())]));
    }

    #[test]
    fn repairs_bad_and_duplicate_headers() {
        let data = "Age (years),age,,2nd\n1,2,3,4\n";
        let (ds, report) = read_delimited(data.as_bytes(), b',', "t").unwrap();
        let names: Vec<_> = ds.variables.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names, ["Age__years", "age", "V3", "V_2nd"]);
        assert_eq!(report.renamed.len(), 3);
    }

    #[test]
    fn says_what_happened_to_short_long_and_blank_rows() {
        let data = "a,b,c,d\n1,2,3,4\n5,6\n\n   \n7,8,9,10,11\n12,13,14,15\n";
        let (ds, report) = read_bytes("t.csv", "t", data.as_bytes(), None).unwrap();
        assert_eq!((report.rows, report.short_rows, report.long_rows, report.skipped_blank_rows), (4, 1, 1, 2));
        assert_eq!(ds.n_rows(), 4);
        let notes = report.notes.join(" ");
        assert!(notes.contains("1 row had fewer fields") && notes.contains("1 row had more fields") && notes.contains("2 blank lines were left out."), "{notes}");
        // One empty line, the case first reported; empty lines at the end of a file are nothing to report.
        let (_, report) = read_bytes("t.csv", "t", b"a,b\r\n1,2\r\n\r\n3,4\r\n\r\n\r\n", None).unwrap();
        assert_eq!((report.rows, report.notes.join(" ").as_str()), (2, "1 blank line was left out."));
        let (_, report) = read_bytes("t.csv", "t", b"a,b\n1,2\n3,4\n\n", None).unwrap();
        assert_eq!((report.rows, report.notes.len()), (2, 0));
    }

    #[test]
    fn a_case_with_every_cell_empty_is_kept() {
        let (ds, report) = read_bytes("t.csv", "t", b"a,b,c\n1,2,3\n,,\n4,5,6\n", None).unwrap();
        assert_eq!((ds.n_rows(), report.skipped_blank_rows, report.notes.len()), (3, 0, 0));
        assert_eq!(ds.columns[0], Column::Numeric(vec![Some(1.0), None, Some(4.0)]));
        let (ds, report) = read_bytes("t.tsv", "t", b"a\tb\n1\t2\n\t\n3\t4\n", None).unwrap();
        assert_eq!((ds.n_rows(), report.skipped_blank_rows), (3, 0));
        // One column: a quoted empty cell is an empty cell.
        let (ds, _) = read_bytes("t.csv", "t", b"a\n1\n\"\"\n3\n", None).unwrap();
        assert_eq!(ds.n_rows(), 3);
    }

    #[test]
    fn an_empty_line_inside_quoted_text_is_not_a_blank_row() {
        let (ds, report) = read_bytes("t.csv", "t", b"a,b\n1,\"first\n\nsecond \"\"quoted\"\"\n\"\n2,x\"y\n3,z\n", None).unwrap();
        assert_eq!((ds.n_rows(), report.skipped_blank_rows), (3, 0));
    }

    #[test]
    fn refuses_files_that_are_not_data() {
        for (name, bytes) in [("notes.docx", &b"PK\x03\x04rest"[..]), ("a.json", b"{\"x\": 1}"), ("a.pdf", b"%PDF-1.7")] {
            let e = read_bytes(name, "t", bytes, None).unwrap_err().to_string();
            assert!(e.contains("opens .csv"), "{name}: {e}");
        }
        // A document renamed to .csv is refused too.
        let e = read_bytes("renamed.csv", "t", b"PK\x03\x04\0\0", None).unwrap_err().to_string();
        assert!(e.contains("isn't a text data file"), "{e}");
    }

    #[test]
    fn a_text_file_gets_the_delimiter_its_first_line_uses() {
        let (ds, _) = read_bytes("t.txt", "t", b"a\tb\tc\n1\t2\t3\n", None).unwrap();
        assert_eq!(ds.variables.len(), 3);
        let (ds, _) = read_bytes("t.txt", "t", b"a;b\n1,5;2\n", None).unwrap();
        assert_eq!(ds.variables.len(), 2);
    }

    #[test]
    fn iso_dates_in_a_text_file_open_as_dates() {
        let csv = b"when,at,clock,span,mixed,odd,slash\n2026-01-05,2026-01-05T14:30:00,14:30:00,-01:15:30.5,2026-01-05,2026-02-30,2026/01/05\n,2026-01-06,09:00:00,100:00:00,14:30:00,2026-03-01,2026/01/06\n-0044-03-15,2026-01-07T00:00:00.25,,00:00:00,2026-01-07,2026-03-02,2026/01/07\n";
        let (ds, report) = read_bytes("t.csv", "t", csv, None).unwrap();
        let at = |n: &str| ds.find(n).unwrap();
        assert_eq!(ds.variables[at("when")].date, Some(DateKind::Date));
        assert_eq!(ds.variables[at("at")].date, Some(DateKind::DateTime));
        assert_eq!(ds.variables[at("clock")].date, Some(DateKind::Time));
        assert_eq!(ds.variables[at("span")].date, Some(DateKind::Time));
        // A mix of dates and times, an impossible date, and a form that isn't ISO stay text.
        for n in ["mixed", "odd", "slash"] {
            assert_eq!(ds.variables[at(n)].date, None, "{n}");
            assert!(matches!(ds.columns[at(n)], Column::Text(_)), "{n}");
        }
        let col = |n: &str| match &ds.columns[at(n)] {
            Column::Numeric(v) => v.clone(),
            _ => panic!("{n} is not numeric"),
        };
        let jan5 = crate::transform::days_from_civil(2026, 1, 5) as f64;
        assert_eq!(col("when"), vec![Some(jan5), None, Some(crate::transform::days_from_civil(-44, 3, 15) as f64)]);
        assert_eq!(col("at"), vec![Some(jan5 * DAY + 14.0 * 3600.0 + 30.0 * 60.0), Some((jan5 + 1.0) * DAY), Some((jan5 + 2.0) * DAY + 0.25)]);
        assert_eq!(col("span"), vec![Some(-(3600.0 + 15.0 * 60.0 + 30.5)), Some(100.0 * 3600.0), Some(0.0)]);
        assert!(report.notes.iter().any(|n| n.starts_with("Dates and times: when (") && n.contains("at (") && n.contains("span (")), "{:?}", report.notes);
    }

    #[test]
    fn text_that_isnt_utf8_is_read_and_says_so() {
        // Windows-1252: é is one byte.
        let (ds, report) = read_bytes("t.csv", "t", b"name,x\nJos\xe9,1\n", None).unwrap();
        assert_eq!(ds.columns[0], Column::Text(vec![Some("Jos\u{e9}".into())]));
        assert!(report.notes[0].contains("Windows-1252"), "{:?}", report.notes);
        // UTF-16 with its byte-order mark, as "Unicode text" is saved: tab-separated here.
        let mut utf16 = vec![0xFF, 0xFE];
        for u in "name\tx\r\nJos\u{e9}\t2\r\n".encode_utf16() {
            utf16.extend_from_slice(&u.to_le_bytes());
        }
        let (ds, report) = read_bytes("t.txt", "t", &utf16, None).unwrap();
        assert_eq!(ds.variables.len(), 2);
        assert_eq!(ds.columns[0], Column::Text(vec![Some("Jos\u{e9}".into())]));
        assert_eq!(ds.columns[1], Column::Numeric(vec![Some(2.0)]));
        assert!(report.notes.is_empty(), "{:?}", report.notes);
        // UTF-8 with a byte-order mark needs no note.
        let (_, report) = read_bytes("t.csv", "t", b"\xef\xbb\xbfname,x\nJos\xc3\xa9,1\n", None).unwrap();
        assert!(report.notes.is_empty(), "{:?}", report.notes);
    }

    #[test]
    fn a_csv_file_with_semicolons_and_decimal_commas() {
        let (ds, report) = read_bytes("t.csv", "t", b"name;score;code;mixed\nAna;3,25;1;2,5\nBen;-0,5;2;3.5\nCy;;3;x\n", None).unwrap();
        assert_eq!(ds.variables.iter().map(|v| v.name.as_str()).collect::<Vec<_>>(), ["name", "score", "code", "mixed"]);
        assert_eq!(ds.columns[1], Column::Numeric(vec![Some(3.25), Some(-0.5), None]));
        assert_eq!(ds.columns[2], Column::Numeric(vec![Some(1.0), Some(2.0), Some(3.0)]));
        // A column with anything else in it stays text, as written.
        assert_eq!(ds.columns[3], Column::Text(vec![Some("2,5".into()), Some("3.5".into()), Some("x".into())]));
        assert!(report.notes.iter().any(|n| n.contains("semicolons")) && report.notes.iter().any(|n| n == "Decimal commas were read as numbers in score."), "{:?}", report.notes);
        assert_eq!(report.long_rows, 0);
        // A header with a comma keeps the comma, even with semicolons in it.
        let (ds, _) = read_bytes("t.csv", "t", b"a,b;c\n1,2\n", None).unwrap();
        assert_eq!(ds.variables.len(), 2);
    }

    /// A date variable written to .csv or tab-separated text is a date variable again when the file is opened.
    #[test]
    fn dates_written_to_text_are_dates_again() {
        let csv = b"d,dt,t\n2026-01-05,2026-01-05T14:30:00,14:30:00\n1969-12-31,1970-01-01,-00:00:01\n";
        let (ds, _) = read_bytes("t.csv", "t", csv, None).unwrap();
        assert!(ds.variables.iter().all(|v| v.date.is_some()));
        for (bytes, file) in [(crate::dataset_export::to_csv(&ds, false), "again.csv"), (crate::dataset_export::to_tsv(&ds), "again.tsv")] {
            let (back, _) = read_bytes(file, "again", &bytes, None).unwrap();
            assert_eq!(back.variables.iter().map(|v| v.date).collect::<Vec<_>>(), ds.variables.iter().map(|v| v.date).collect::<Vec<_>>(), "{file}");
            assert_eq!(back.columns, ds.columns, "{file}");
        }
    }
}
