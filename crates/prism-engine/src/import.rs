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

/// How to read a text file, as the import preview sets it (SCR02, DAT-04). A setting left out is detected as before:
/// UTF-8 or UTF-16 text by its marks and Windows-1252 otherwise; the delimiter from the extension and the first line;
/// a decimal point (or commas in a semicolon file); names in the first row; ISO dates.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct TextOptions {
    /// An encoding label: "utf-8", "windows-1252", "iso-8859-1", "utf-16le", "utf-16be", "macintosh", "shift_jis", ...
    #[serde(skip_serializing_if = "Option::is_none")]
    pub encoding: Option<String>,
    /// The delimiter: ",", ";", "tab", "|" or "space".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delimiter: Option<String>,
    /// The decimal mark: "." or ",".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decimal: Option<String>,
    /// The mark between thousands: ",", ".", "space", "'" or "" for none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thousands: Option<String>,
    /// Whether the first row read holds the variable names; without them they are V1, V2, ...
    #[serde(skip_serializing_if = "Option::is_none")]
    pub header: Option<bool>,
    /// Lines left out before the first row read (a title, notes).
    #[serde(skip_serializing_if = "is_zero")]
    pub skip: usize,
    /// How text dates are read: "iso" (2026-01-05, the default), "dmy" (05/01/2026), "mdy" (01/05/2026), "ymd"
    /// (2026/01/05) or "none" (kept as text).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dates: Option<String>,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

impl TextOptions {
    pub fn is_default(&self) -> bool {
        *self == TextOptions::default()
    }

    /// The delimiter as a byte, or an error naming the choices.
    fn delimiter_byte(&self) -> Result<Option<u8>> {
        Ok(match self.delimiter.as_deref() {
            None | Some("") => None,
            Some(",") => Some(b','),
            Some(";") => Some(b';'),
            Some("tab") | Some("\t") => Some(b'\t'),
            Some("|") => Some(b'|'),
            Some("space") | Some(" ") => Some(b' '),
            Some(other) => return Err(Error::Invalid(format!("\"{other}\" can't be a delimiter. Choose a comma, a semicolon, a tab, | or a space."))),
        })
    }

    fn mark(v: &Option<String>, what: &str) -> Result<Option<Option<u8>>> {
        Ok(match v.as_deref() {
            None => None,
            Some("") | Some("none") => Some(None),
            Some(".") => Some(Some(b'.')),
            Some(",") => Some(Some(b',')),
            Some("'") => Some(Some(b'\'')),
            Some("space") | Some(" ") => Some(Some(b' ')),
            Some(other) => return Err(Error::Invalid(format!("\"{other}\" can't be the {what} mark. Choose a point, a comma, an apostrophe or a space."))),
        })
    }
}

/// How the columns of a text file are read as dates.
#[derive(Debug, Clone, Copy, PartialEq)]
enum TextDates {
    /// Only workbook date cells are dates (not text).
    No,
    /// ISO text too: 2026-01-05, 2026-01-05T14:30:00, 14:30:00.
    Iso,
    /// Day, month and year in this order, separated by / - or . (with a time after a space, if any).
    Order(DateOrder),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum DateOrder {
    Dmy,
    Mdy,
    Ymd,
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
    read_text(&bytes, delimiter, name, &Marks::default())
}

/// The marks numbers are written with, and how the rest of a text file is read.
#[derive(Debug, Clone, Copy)]
struct Marks {
    decimal: u8,
    thousands: Option<u8>,
    /// Convert numbers written with these marks (a column converts only where every value has the shape); false reads
    /// only plain numbers (1234.5).
    convert: bool,
    header: bool,
    dates: TextDates,
}

impl Default for Marks {
    fn default() -> Self {
        Marks { decimal: b'.', thousands: None, convert: false, header: true, dates: TextDates::Iso }
    }
}

fn read_text(bytes: &[u8], delimiter: u8, name: &str, marks: &Marks) -> Result<(Dataset, ImportReport)> {
    let mut rdr = csv::ReaderBuilder::new().delimiter(delimiter).has_headers(marks.header).flexible(true).from_reader(bytes);
    let headers: Vec<String> = if marks.header {
        rdr.headers()?.iter().map(|h| h.trim().trim_start_matches('\u{feff}').to_string()).collect()
    } else {
        // Without names the first row is data; the variables are V1, V2, ... as wide as the widest of the first rows.
        let width = csv::ReaderBuilder::new().delimiter(delimiter).has_headers(false).flexible(true).from_reader(bytes).records().take(1000).filter_map(|r| r.ok()).map(|r| r.len()).max().unwrap_or(0);
        (1..=width).map(|i| format!("V{i}")).collect()
    };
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
            if marks.convert && marked_numbers(&mut cells, marks.decimal, marks.thousands) {
                commas.push(c);
            }
            cells
        },
        &mut report,
        marks.dates,
    )?;
    if !commas.is_empty() {
        let names: Vec<&str> = commas.iter().filter_map(|&c| ds.variables.get(c)).map(|v| v.name.as_str()).collect();
        let how = match (marks.decimal, marks.thousands) {
            (b',', None) => "Decimal commas were read as numbers".to_string(),
            (d, t) => format!("Numbers written with {}{} were read as numbers", if d == b',' { "a decimal comma" } else { "a decimal point" }, t.map(|t| format!(" and {} between thousands", mark_words(t))).unwrap_or_default()),
        };
        report.notes.push(format!("{how} in {}.", names.join(", ")));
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

fn mark_words(b: u8) -> &'static str {
    match b {
        b',' => "commas",
        b'.' => "points",
        b' ' => "spaces",
        _ => "apostrophes",
    }
}

/// A number written with these marks (1.234,5 with a decimal comma and a point between thousands; -0,5; 12 000), as
/// plain text Rust reads (1234.5), or None if it isn't one. Groups after the first must have three digits.
fn plain_number(s: &str, decimal: u8, thousands: Option<u8>) -> Option<String> {
    let (sign, t) = match s.as_bytes().first() {
        Some(b'-') => ("-", &s[1..]),
        Some(b'+') => ("", &s[1..]),
        _ => ("", s),
    };
    let (whole, frac) = match t.split_once(decimal as char) {
        Some((a, b)) => (a, Some(b)),
        None => (t, None),
    };
    let digits = |x: &str| !x.is_empty() && x.bytes().all(|c| c.is_ascii_digit());
    if let Some(f) = frac {
        if !digits(f) {
            return None;
        }
    }
    let whole_plain = match thousands {
        Some(th) if whole.contains(th as char) => {
            let parts: Vec<&str> = whole.split(th as char).collect();
            if !(digits(parts[0]) && parts[0].len() <= 3 && parts[1..].iter().all(|p| p.len() == 3 && digits(p))) {
                return None;
            }
            parts.concat()
        }
        _ if digits(whole) => whole.to_string(),
        _ => return None,
    };
    Some(match frac {
        Some(f) => format!("{sign}{whole_plain}.{f}"),
        None => format!("{sign}{whole_plain}"),
    })
}

/// Whether a column's every value is a number written with these marks, and at least one needs them (3,25 for a
/// decimal comma, 1,234 for a comma between thousands); if so, its values are made plain numbers.
fn marked_numbers(column: &mut [RawCell], decimal: u8, thousands: Option<u8>) -> bool {
    let texts = || column.iter().filter_map(|r| match r {
        RawCell::Text(s) => Some(s.as_str()),
        _ => None,
    });
    let needs = |s: &str| (decimal != b'.' && s.contains(decimal as char)) || thousands.is_some_and(|t| s.contains(t as char));
    if !(texts().any(needs) && texts().all(|s| plain_number(s, decimal, thousands).is_some())) {
        return false;
    }
    for r in column.iter_mut() {
        if let RawCell::Text(s) = r {
            *s = plain_number(s, decimal, thousands).expect("checked");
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
    build(name, headers, rows, report, TextDates::No)
}

/// [`build_dataset`]; `dates` also makes a column of date text (a text file's) a date variable.
fn build(name: &str, headers: &[String], rows: Vec<Vec<RawCell>>, report: &mut ImportReport, dates: TextDates) -> Result<Dataset> {
    let width = headers.len();
    let mut columns: Vec<Vec<RawCell>> = vec![Vec::with_capacity(rows.len()); width];
    for row in rows {
        let mut row = row.into_iter();
        for column in columns.iter_mut() {
            column.push(row.next().unwrap_or(RawCell::Empty));
        }
    }
    build_columns(name, headers, &mut |c| std::mem::take(&mut columns[c]), report, dates)
}

/// [`build`] from columns of raw cells, asked for one at a time (`column(c)`, once each, in order), so only one column's
/// cells need exist beside the finished ones.
fn build_columns(name: &str, headers: &[String], column: &mut dyn FnMut(usize) -> Vec<RawCell>, report: &mut ImportReport, dates: TextDates) -> Result<Dataset> {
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
        let text_dates = || match dates {
            TextDates::No => None,
            TextDates::Iso => iso_column(&cells),
            TextDates::Order(o) => ordered_date_column(&cells, o),
        };
        if let Some((kind, values)) = date_column(&cells).or_else(text_dates) {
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
    let dictionary = match crate::codebook::dictionary_path(path) {
        Some(p) => Some((p.file_name().and_then(|n| n.to_str()).unwrap_or("the dictionary").to_string(), std::fs::read(&p)?)),
        None => None,
    };
    read_bytes_dictionary(&path.to_string_lossy(), &name, &bytes, None, None, dictionary.as_ref().map(|(n, b)| (n.as_str(), b.as_slice())))
}

/// [`read_bytes_with`], for a file that may have Prism Codebook's dictionary beside it (`dictionary`: its file name and
/// bytes; `codebook::dictionary_path` finds it). Reading options set by hand leave the dictionary out.
pub fn read_bytes_dictionary(file_name: &str, name: &str, bytes: &[u8], sheet: Option<&str>, options: Option<&TextOptions>, dictionary: Option<(&str, &[u8])>) -> Result<(Dataset, ImportReport)> {
    if let (Some((dict_name, dict)), None) = (dictionary, options.filter(|o| !o.is_default())) {
        if let Some(read) = crate::codebook::read_csv(bytes, name, dict, dict_name) {
            return Ok(read);
        }
        let (ds, mut report) = read_bytes_with(file_name, name, bytes, sheet, options)?;
        report.notes.push(format!("{dict_name} is beside the file but doesn't describe it, so it was not used."));
        return Ok((ds, report));
    }
    read_bytes_with(file_name, name, bytes, sheet, options)
}

/// Reads a file's bytes, choosing the reader from the file name's extension. `sheet` picks a workbook sheet.
pub fn read_bytes(file_name: &str, name: &str, bytes: &[u8], sheet: Option<&str>) -> Result<(Dataset, ImportReport)> {
    read_bytes_with(file_name, name, bytes, sheet, None)
}

/// Whether a file is read as delimited text, so the import preview can show it first.
pub fn is_text(file_name: &str) -> bool {
    matches!(extension(file_name).as_deref(), None | Some("csv") | Some("tsv") | Some("tab") | Some("txt") | Some("dat") | Some("data"))
}

/// The delimiter a text file's extension implies: a tab, None for .csv (a comma, or a semicolon), 0 to detect.
fn default_delimiter(file_name: &str) -> Option<u8> {
    match extension(file_name).as_deref() {
        Some("tsv") | Some("tab") => Some(b'\t'),
        Some("csv") => None,
        _ => Some(0),
    }
}

/// [`read_bytes`], with a text file read as `options` say (the import preview). Options are refused for other files.
pub fn read_bytes_with(file_name: &str, name: &str, bytes: &[u8], sheet: Option<&str>, options: Option<&TextOptions>) -> Result<(Dataset, ImportReport)> {
    if let Some(o) = options.filter(|o| !o.is_default()) {
        if !is_text(file_name) {
            return Err(Error::Invalid("Reading options (encoding, delimiter, marks, names, dates) apply to text files only.".into()));
        }
        return text_data_with(bytes, default_delimiter(file_name), name, o);
    }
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
    text_data_with(bytes, delimiter, name, &TextOptions::default())
}

/// A text file's bytes as UTF-8 text, in the encoding chosen or the one detected, with the encoding's name and a note
/// when it was a guess.
fn decode<'a>(bytes: &'a [u8], encoding: Option<&str>) -> Result<(std::borrow::Cow<'a, [u8]>, &'static str, Option<&'static str>)> {
    let binary = || Error::Invalid(format!("This file isn't a text data file (it looks like a document, an archive or an image). PrismStatistics opens {OPENS} files."));
    if let Some(label) = encoding.map(str::trim).filter(|l| !l.is_empty()) {
        let enc = encoding_rs::Encoding::for_label(label.as_bytes()).ok_or_else(|| Error::Invalid(format!("\"{label}\" isn't an encoding PrismStatistics knows. Try UTF-8, Windows-1252 or ISO-8859-1.")))?;
        if enc != encoding_rs::UTF_16LE && enc != encoding_rs::UTF_16BE && looks_binary(bytes) {
            return Err(binary());
        }
        let (decoded, _) = enc.decode_with_bom_removal(bytes);
        return Ok((decoded.into_owned().into_bytes().into(), enc.name(), None));
    }
    Ok(if let Some((enc, _)) = encoding_rs::Encoding::for_bom(bytes).filter(|(e, _)| *e != encoding_rs::UTF_8) {
        let (decoded, _, _) = enc.decode(bytes);
        (decoded.into_owned().into_bytes().into(), enc.name(), None)
    } else if looks_binary(bytes) {
        return Err(binary());
    } else if std::str::from_utf8(bytes).is_ok() {
        (bytes.into(), "UTF-8", None)
    } else {
        let (decoded, _, _) = encoding_rs::WINDOWS_1252.decode(bytes);
        (decoded.into_owned().into_bytes().into(), "windows-1252", Some("The file isn't UTF-8 text, so it was read as Windows-1252 (Western European). If accented letters look wrong, choose its encoding in the import preview, or save it from its program as UTF-8 and open it again."))
    })
}

/// The standard name of an encoding label ("latin1" is "windows-1252"), or None for a label no encoding has.
pub fn encoding_name(label: &str) -> Option<&'static str> {
    encoding_rs::Encoding::for_label(label.trim().as_bytes()).map(|e| e.name())
}

/// Leaves out the first `n` lines.
fn skip_lines(text: &[u8], n: usize) -> &[u8] {
    let mut at = 0;
    for _ in 0..n {
        match text[at..].iter().position(|b| *b == b'\n') {
            Some(i) => at += i + 1,
            None => return &[],
        }
    }
    &text[at..]
}

/// What a text file's settings come to: the detected ones where none was chosen.
struct Settled {
    delimiter: u8,
    marks: Marks,
    semicolons: bool,
}

fn settle(text: &[u8], delimiter: Option<u8>, o: &TextOptions) -> Result<Settled> {
    let first = text.split(|b| *b == b'\n').next().unwrap_or(&[]);
    let chosen = o.delimiter_byte()?;
    let semicolons = chosen.is_none() && delimiter.is_none() && !first.contains(&b',') && first.contains(&b';');
    let delimiter = match chosen.or(delimiter) {
        Some(0) => sniff_delimiter(text),
        Some(d) => d,
        None if semicolons => b';',
        None => b',',
    };
    let decimal = TextOptions::mark(&o.decimal, "decimal")?;
    let thousands = TextOptions::mark(&o.thousands, "thousands")?;
    let dec = match decimal {
        Some(Some(d)) => d,
        Some(None) => return Err(Error::Invalid("Choose a decimal mark: a point or a comma.".into())),
        None if semicolons => b',',
        None => b'.',
    };
    let th = thousands.flatten();
    if th == Some(dec) {
        return Err(Error::Invalid("The decimal mark and the mark between thousands must differ.".into()));
    }
    let dates = match o.dates.as_deref() {
        None | Some("") | Some("iso") => TextDates::Iso,
        Some("none") => TextDates::No,
        Some("dmy") => TextDates::Order(DateOrder::Dmy),
        Some("mdy") => TextDates::Order(DateOrder::Mdy),
        Some("ymd") => TextDates::Order(DateOrder::Ymd),
        Some(other) => return Err(Error::Invalid(format!("\"{other}\" isn't a way of reading dates. Choose iso, dmy, mdy, ymd or none."))),
    };
    let convert = dec != b'.' || th.is_some();
    Ok(Settled { delimiter, marks: Marks { decimal: dec, thousands: th, convert, header: o.header.unwrap_or(true), dates }, semicolons })
}

fn text_data_with(bytes: &[u8], delimiter: Option<u8>, name: &str, o: &TextOptions) -> Result<(Dataset, ImportReport)> {
    let (decoded, _, note) = decode(bytes, o.encoding.as_deref())?;
    let text = skip_lines(&decoded, o.skip);
    let st = settle(text, delimiter, o)?;
    let (ds, mut report) = read_text(text, st.delimiter, name, &st.marks)?;
    if st.semicolons {
        report.notes.insert(0, "The file separates its values with semicolons, so they were read that way.".into());
    }
    if o.skip > 0 {
        report.notes.push(format!("The first {} left out, as chosen.", if o.skip == 1 { "line was".to_string() } else { format!("{} lines were", o.skip) }));
    }
    if let Some(n) = note {
        report.notes.insert(0, n.into());
    }
    Ok((ds, report))
}

/// What the import preview shows of a text file before it is read: its first lines as they are, the settings that
/// will be used (those chosen, the rest detected), and the first cases as they would be read.
#[derive(Debug, Clone, serde::Serialize)]
pub struct TextPreview {
    /// The first lines of the file, decoded.
    pub lines: Vec<String>,
    /// How many lines the file has in all.
    pub total_lines: usize,
    pub settings: TextOptions,
    /// The variables as the first rows read them.
    pub columns: Vec<PreviewColumn>,
    /// The first cases' values, as text.
    pub rows: Vec<Vec<Option<String>>>,
    pub notes: Vec<String>,
    /// Whether the preview read only the start of the file (a type can change once all of it is read).
    pub partial: bool,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct PreviewColumn {
    pub name: String,
    /// "number", "text", or a date kind's words.
    pub kind: String,
}

/// The preview of a text file (SCR02): how it will be read with `options`, from its first 500 rows.
pub fn preview_text(file_name: &str, bytes: &[u8], options: &TextOptions) -> Result<TextPreview> {
    const LINES: usize = 30;
    const ROWS: usize = 500;
    let (decoded, encoding, note) = decode(bytes, options.encoding.as_deref())?;
    let as_text = String::from_utf8_lossy(&decoded);
    let total_lines = as_text.lines().count();
    let lines: Vec<String> = as_text.lines().take(LINES).map(|l| l.chars().take(400).collect()).collect();
    let text = skip_lines(&decoded, options.skip);
    let st = settle(text, default_delimiter(file_name), options)?;
    // The start of the file, cut at a line end outside quotes: enough rows for the types to show.
    let cut = {
        let (mut quoted, mut n, mut at) = (false, 0usize, text.len());
        for (i, b) in text.iter().enumerate() {
            if *b == b'"' {
                quoted = !quoted;
            } else if *b == b'\n' && !quoted {
                n += 1;
                if n > ROWS {
                    at = i + 1;
                    break;
                }
            }
        }
        at
    };
    let partial = cut < text.len();
    let (ds, report) = read_text(&text[..cut], st.delimiter, "preview", &st.marks)?;
    let columns = ds
        .variables
        .iter()
        .zip(ds.columns.iter())
        .map(|(v, c)| PreviewColumn {
            name: v.name.clone(),
            kind: match (v.date, c) {
                (Some(k), _) => k.words().to_string(),
                (None, Column::Numeric(_)) => "number".into(),
                (None, Column::Text(_)) => "text".into(),
            },
        })
        .collect();
    let rows = (0..ds.n_rows().min(12))
        .map(|r| {
            ds.variables
                .iter()
                .zip(ds.columns.iter())
                .map(|(v, c)| match c {
                    Column::Numeric(x) => x[r].map(|x| match v.date {
                        Some(k) => crate::dates::format(k, x),
                        None => crate::model::format_code(x),
                    }),
                    Column::Text(x) => x[r].clone(),
                })
                .collect()
        })
        .collect();
    let mut notes = report.notes;
    if let Some(n) = note {
        notes.insert(0, n.into());
    }
    let mut settings = options.clone();
    settings.encoding = Some(encoding.to_string());
    settings.delimiter = Some(match st.delimiter {
        b'\t' => "tab".into(),
        b' ' => "space".into(),
        d => (d as char).to_string(),
    });
    settings.decimal = Some((st.marks.decimal as char).to_string());
    settings.thousands = Some(match st.marks.thousands {
        None => String::new(),
        Some(b' ') => "space".into(),
        Some(t) => (t as char).to_string(),
    });
    settings.header = Some(st.marks.header);
    settings.dates = Some(
        match st.marks.dates {
            TextDates::No => "none",
            TextDates::Iso => "iso",
            TextDates::Order(DateOrder::Dmy) => "dmy",
            TextDates::Order(DateOrder::Mdy) => "mdy",
            TextDates::Order(DateOrder::Ymd) => "ymd",
        }
        .into(),
    );
    Ok(TextPreview { lines, total_lines, settings, columns, rows, notes, partial })
}

pub fn extension(file_name: &str) -> Option<String> {
    Path::new(file_name).extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase)
}

/// A column whose every cell with a value is a date cell, as a date variable: times when all are times of day or spans,
/// dates when none has a time, dates with times otherwise.
pub(crate) fn date_column(cells: &[RawCell]) -> Option<(DateKind, Vec<Option<f64>>)> {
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
pub(crate) fn iso_column(cells: &[RawCell]) -> Option<(DateKind, Vec<Option<f64>>)> {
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

/// A text column whose every value is a date written day, month and year in `order` (05/01/2026, 5-1-2026,
/// 2026.01.05), with a time after a space if any (05/01/2026 14:30 or 14:30:05), as a date variable. Years need four
/// digits, since a two-digit year could be either century. Anything else leaves the column as text.
fn ordered_date_column(cells: &[RawCell], order: DateOrder) -> Option<(DateKind, Vec<Option<f64>>)> {
    let one = |s: &str| -> Option<(f64, bool)> {
        let (d, t) = match s.split_once(' ') {
            Some((d, t)) => (d, Some(t.trim())),
            None => (s, None),
        };
        let sep = d.chars().find(|c| matches!(c, '/' | '-' | '.'))?;
        let p: Vec<&str> = d.split(sep).collect();
        if p.len() != 3 || !p.iter().all(|x| !x.is_empty() && x.len() <= 4 && x.bytes().all(|b| b.is_ascii_digit())) {
            return None;
        }
        let (y, m, dd) = match order {
            DateOrder::Dmy => (p[2], p[1], p[0]),
            DateOrder::Mdy => (p[2], p[0], p[1]),
            DateOrder::Ymd => (p[0], p[1], p[2]),
        };
        if y.len() != 4 || m.len() > 2 || dd.len() > 2 {
            return None;
        }
        let (y, m, dd): (i64, i64, i64) = (y.parse().ok()?, m.parse().ok()?, dd.parse().ok()?);
        let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
        let days_in = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        if !(1..=12).contains(&m) || dd < 1 || dd > days_in[(m - 1) as usize] {
            return None;
        }
        let day = crate::transform::days_from_civil(y, m, dd) as f64;
        match t {
            None => Some((day, false)),
            Some(t) => {
                let q: Vec<&str> = t.split(':').collect();
                if !(2..=3).contains(&q.len()) || !q.iter().all(|x| x.len() == 2 && x.bytes().all(|b| b.is_ascii_digit())) {
                    return None;
                }
                let (h, mi): (f64, f64) = (q[0].parse().ok()?, q[1].parse().ok()?);
                let se: f64 = match q.get(2) {
                    Some(x) => x.parse().ok()?,
                    None => 0.0,
                };
                if h > 23.0 || mi > 59.0 || se > 59.0 {
                    return None;
                }
                Some((day * DAY + h * 3600.0 + mi * 60.0 + se, true))
            }
        }
    };
    let mut parsed = Vec::with_capacity(cells.len());
    let (mut any, mut timed) = (false, false);
    for c in cells {
        match c {
            RawCell::Empty => parsed.push(None),
            RawCell::Text(s) => {
                let (v, t) = one(s)?;
                any = true;
                timed |= t;
                parsed.push(Some((v, t)));
            }
            _ => return None,
        }
    }
    if !any {
        return None;
    }
    let kind = if timed { DateKind::DateTime } else { DateKind::Date };
    Some((kind, parsed.into_iter().map(|p| p.map(|(v, t)| if timed && !t { v * DAY } else { v })).collect()))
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
    fn the_import_preview_settings_are_used_when_reading() {
        // A title line, semicolons, decimal commas with points between thousands, day-first dates, no names.
        let text = "Survey export\n1.234,5;05/01/2026;x\n-12,25;31/12/2025;y\n7;;z\n";
        let o = TextOptions { skip: 1, delimiter: Some(";".into()), decimal: Some(",".into()), thousands: Some(".".into()), header: Some(false), dates: Some("dmy".into()), ..Default::default() };
        let (ds, report) = read_bytes_with("e.txt", "e", text.as_bytes(), None, Some(&o)).unwrap();
        assert_eq!(ds.variables.iter().map(|v| v.name.as_str()).collect::<Vec<_>>(), ["V1", "V2", "V3"]);
        assert_eq!(ds.columns[0], Column::Numeric(vec![Some(1234.5), Some(-12.25), Some(7.0)]));
        assert_eq!(ds.variables[1].date, Some(DateKind::Date));
        let day = |y, m, d| Some(crate::transform::days_from_civil(y, m, d) as f64);
        assert_eq!(ds.columns[1], Column::Numeric(vec![day(2026, 1, 5), day(2025, 12, 31), None]));
        assert!(report.notes.iter().any(|n| n.contains("first line was left out")), "{:?}", report.notes);
        // The same file month-first: 31/12 isn't a date, so the column stays text.
        let mdy = TextOptions { dates: Some("mdy".into()), ..o.clone() };
        let (ds, _) = read_bytes_with("e.txt", "e", text.as_bytes(), None, Some(&mdy)).unwrap();
        assert!(matches!(ds.columns[1], Column::Text(_)));
        // Dates kept as text, and a comma between thousands with a decimal point.
        let (ds, _) = read_bytes_with("n.csv", "n", b"a,d\n\"1,200.5\",2026-01-05\n3,2026-01-06\n", None, Some(&TextOptions { thousands: Some(",".into()), dates: Some("none".into()), ..Default::default() })).unwrap();
        assert_eq!(ds.columns[0], Column::Numeric(vec![Some(1200.5), Some(3.0)]));
        assert!(matches!(ds.columns[1], Column::Text(_)));
        // A group of the wrong size leaves the column as text.
        let (ds, _) = read_bytes_with("n.csv", "n", b"a\n\"1,20\"\n", None, Some(&TextOptions { thousands: Some(",".into()), ..Default::default() })).unwrap();
        assert!(matches!(ds.columns[0], Column::Text(_)));
        // A chosen encoding.
        let (ds, _) = read_bytes_with("l.csv", "l", b"name\nJos\xe9\n", None, Some(&TextOptions { encoding: Some("iso-8859-1".into()), ..Default::default() })).unwrap();
        assert_eq!(ds.columns[0], Column::Text(vec![Some("Jos\u{e9}".into())]));
        // Settings that can't work are refused in words.
        assert!(read_bytes_with("x.csv", "x", b"a\n1\n", None, Some(&TextOptions { decimal: Some(",".into()), thousands: Some(",".into()), ..Default::default() })).unwrap_err().to_string().contains("must differ"));
        assert!(read_bytes_with("x.csv", "x", b"a\n1\n", None, Some(&TextOptions { encoding: Some("klingon".into()), ..Default::default() })).unwrap_err().to_string().contains("encoding"));
        assert!(read_bytes_with("x.sav", "x", b"", None, Some(&TextOptions { skip: 1, ..Default::default() })).unwrap_err().to_string().contains("text files only"));
        // Default settings read as before.
        assert_eq!(read_bytes_with("x.csv", "x", b"a\n1\n", None, Some(&TextOptions::default())).unwrap(), read_bytes("x.csv", "x", b"a\n1\n", None).unwrap());
    }

    #[test]
    fn the_preview_shows_the_lines_the_settings_and_the_first_cases() {
        let text = "id;score\n1;3,5\n2;4,25\n";
        let p = preview_text("s.csv", text.as_bytes(), &TextOptions::default()).unwrap();
        assert_eq!(p.lines, ["id;score", "1;3,5", "2;4,25"]);
        assert_eq!((p.total_lines, p.partial), (3, false));
        assert_eq!((p.settings.delimiter.as_deref(), p.settings.decimal.as_deref(), p.settings.encoding.as_deref(), p.settings.header), (Some(";"), Some(","), Some("UTF-8"), Some(true)));
        assert_eq!(p.columns.iter().map(|c| (c.name.as_str(), c.kind.as_str())).collect::<Vec<_>>(), [("id", "number"), ("score", "number")]);
        assert_eq!(p.rows[1], [Some("2".to_string()), Some("4.25".to_string())]);
        // Chosen settings change the preview: no names, so the header row is a case.
        let p = preview_text("s.csv", text.as_bytes(), &TextOptions { header: Some(false), ..Default::default() }).unwrap();
        assert_eq!(p.columns.len(), 2);
        assert_eq!(p.rows.len(), 3);
        assert_eq!(p.columns[1].kind, "text");
        // A long file is previewed from its start.
        let long: String = std::iter::once("x\n".to_string()).chain((0..2000).map(|i| format!("{i}\n"))).collect();
        let p = preview_text("l.csv", long.as_bytes(), &TextOptions::default()).unwrap();
        assert!(p.partial);
        assert_eq!(p.total_lines, 2001);
        assert_eq!(p.lines.len(), 30);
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
