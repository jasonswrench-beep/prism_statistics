//! File › Convert Files: a data file from one format to another without opening it, one file or many at once.
//!
//! Any file PrismStatistics opens can be converted to a project (`.pstat`), and a project, or any of those files, to
//! .csv, .tsv, .sav, .zsav, .dta or .xlsx. Each conversion says what the new format couldn't keep (a measure in a .dta
//! file, labels in a .csv file), so nothing is lost without a word. A .sas7bdat file can be read but not written: its
//! layout isn't published, and a file written from a guess at it could be misread without warning.

use serde::Serialize;

use crate::dataset_export;
use crate::error::{Error, Result};
use crate::import::{self, ImportReport};
use crate::model::{Column, Dataset, Measure};
use crate::project::{self, Project, Source};

/// A format a file can be converted to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Target {
    /// What the API and the command line call it.
    pub key: &'static str,
    /// The file extension written.
    pub ext: &'static str,
    /// What the dialog shows.
    pub words: &'static str,
}

pub const TARGETS: [Target; 8] = [
    Target { key: "pstat", ext: "pstat", words: "PrismStatistics project (.pstat)" },
    Target { key: "sav", ext: "sav", words: ".sav data file" },
    Target { key: "zsav", ext: "zsav", words: "Compressed .zsav data file" },
    Target { key: "dta", ext: "dta", words: ".dta data file" },
    Target { key: "xlsx", ext: "xlsx", words: "Workbook (.xlsx)" },
    Target { key: "csv", ext: "csv", words: "Comma-separated text (.csv), codes" },
    Target { key: "csv_labels", ext: "csv", words: "Comma-separated text (.csv), value labels in place of codes" },
    Target { key: "tsv", ext: "tsv", words: "Tab-separated text (.tsv)" },
];

pub fn target(key: &str) -> Result<Target> {
    TARGETS.iter().copied().find(|t| t.key == key || t.ext == key && key != "csv_labels").ok_or_else(|| {
        let keys: Vec<&str> = TARGETS.iter().map(|t| t.key).collect();
        Error::Invalid(format!("Files can't be converted to \"{key}\". Choose one of {}. A .sas7bdat file can be read but not written.", keys.join(", ")))
    })
}

/// A converted file: its bytes, the extension to give it, and what the new format didn't keep.
#[derive(Debug, Clone)]
pub struct Converted {
    pub bytes: Vec<u8>,
    pub ext: &'static str,
    pub notes: Vec<String>,
    pub rows: usize,
    pub variables: usize,
}

/// Converts a file's bytes (named `file_name`, which picks the reader) to `target`.
pub fn convert(file_name: &str, bytes: &[u8], to: Target) -> Result<(Converted, ImportReport)> {
    let stem = std::path::Path::new(file_name).file_stem().and_then(|s| s.to_str()).unwrap_or("Dataset").to_string();
    // A project keeps its results when it is a project again; any other target takes its data.
    if import::extension(file_name).as_deref() == Some(project::EXTENSION) && to.key == "pstat" {
        let p = project::from_bytes(bytes)?;
        let report = ImportReport { rows: p.dataset.n_rows(), variables: p.dataset.variables.len(), ..Default::default() };
        let bytes = project::to_bytes(&p)?;
        return Ok((Converted { bytes, ext: "pstat", notes: vec!["The project is written again as this version saves it.".into()], rows: report.rows, variables: report.variables }, report));
    }
    let (ds, report) = import::read_bytes(file_name, &stem, bytes, None)?;
    let source = Source { file_name: file_name.to_string(), report: report.clone() };
    let converted = write(&ds, Some(source), to)?;
    Ok((converted, report))
}

/// One file's conversion on disk: what was written, or why not.
#[derive(Debug, Clone, Serialize)]
pub struct Outcome {
    pub input: String,
    pub output: Option<String>,
    pub rows: usize,
    pub variables: usize,
    /// What the source file's reader said, then what the new format didn't keep.
    pub notes: Vec<String>,
    pub error: Option<String>,
}

/// Whether two paths name the same file: both resolved in full (a path that doesn't exist yet is compared as written),
/// and on Windows without regard to case, since DATA.SAV and DATA.sav are one file there.
pub fn same_file(a: &std::path::Path, b: &std::path::Path) -> bool {
    let full = |p: &std::path::Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let (a, b) = (full(a), full(b));
    if cfg!(windows) {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

/// Converts the file at `input` to `to`, written into `folder` (the input's own folder when `None`) under the input's
/// name with the new extension. An existing file is replaced only with `replace`, and never the input itself.
pub fn convert_path(input: &std::path::Path, to: Target, folder: Option<&std::path::Path>, replace: bool) -> Outcome {
    let shown = input.display().to_string();
    let fail = |e: String| Outcome { input: shown.clone(), output: None, rows: 0, variables: 0, notes: Vec::new(), error: Some(e) };
    let Some(file_name) = input.file_name().and_then(|n| n.to_str()) else {
        return fail("The file has no name.".into());
    };
    let stem = input.file_stem().and_then(|s| s.to_str()).unwrap_or("data");
    let dir = folder.map(std::path::Path::to_path_buf).or_else(|| input.parent().map(std::path::Path::to_path_buf)).unwrap_or_default();
    let output = dir.join(format!("{stem}.{}", to.ext));
    if same_file(&output, input) {
        return fail(format!("{file_name} is already a {} file. Choose another format or another folder.", to.ext));
    }
    if output.exists() && !replace {
        return fail(format!("{} already exists. Choose another folder, or let the conversion replace files.", output.display()));
    }
    let bytes = match std::fs::read(input) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return fail("There is no such file. Check the folder and the name.".into()),
        Err(e) => return fail(format!("Could not read the file: {e}")),
    };
    match convert(file_name, &bytes, to) {
        Err(e) => fail(e.to_string()),
        Ok((c, report)) => match project::write_atomic(&output, &c.bytes) {
            Err(e) => fail(format!("Could not save {}: {e}", output.display())),
            Ok(()) => Outcome { input: shown, output: Some(output.display().to_string()), rows: c.rows, variables: c.variables, notes: report.notes.into_iter().chain(c.notes).collect(), error: None },
        },
    }
}

/// The dataset written as `target`, with what that format doesn't keep.
pub fn write(ds: &Dataset, source: Option<Source>, to: Target) -> Result<Converted> {
    if ds.variables.is_empty() && to.key != "pstat" {
        return Err(Error::Invalid("There are no variables to write.".into()));
    }
    let (bytes, mut notes) = match to.key {
        "pstat" => (project::to_bytes(&Project::new(ds.clone(), source))?, Vec::new()),
        "sav" | "zsav" => (dataset_export::to_sav(ds, to.key == "zsav")?, sav_notes(ds)),
        "dta" => dataset_export::to_dta(ds)?,
        "xlsx" => dataset_export::to_xlsx(ds)?,
        "csv" => (dataset_export::to_csv(ds, false), text_notes(ds, false)),
        "csv_labels" => (dataset_export::to_csv(ds, true), text_notes(ds, true)),
        "tsv" => (dataset_export::to_tsv(ds), text_notes(ds, false)),
        other => return Err(Error::Invalid(format!("Unknown format {other}."))),
    };
    // Readers of workbooks leave out rows with nothing in them at the end, and so do readers of text files when a row
    // is an empty line (one variable).
    if to.key == "xlsx" || (matches!(to.key, "csv" | "csv_labels" | "tsv") && ds.variables.len() == 1) {
        let blank = (0..ds.n_rows()).rev().take_while(|&r| ds.columns.iter().all(|c| blank_cell(c, r))).count();
        if blank > 0 {
            let which = if blank == 1 { "case has".to_string() } else { format!("{blank} cases have") };
            let kind = if to.key == "xlsx" { "workbook" } else { "text file" };
            notes.push(format!("The last {which} no values, and programs reading a {kind} usually leave such rows out, so the file may read back with {} cases.", ds.n_rows() - blank));
        }
    }
    Ok(Converted { bytes, ext: to.ext, notes, rows: ds.n_rows(), variables: ds.variables.len() })
}

fn blank_cell(c: &Column, r: usize) -> bool {
    match c {
        Column::Numeric(x) => x[r].is_none(),
        Column::Text(x) => x[r].as_deref().map_or(true, |s| s.trim().is_empty()),
    }
}

/// What a .sav file can't keep: missing codes beyond three values, or one range and one value.
fn sav_notes(ds: &Dataset) -> Vec<String> {
    let mut notes = Vec::new();
    for v in &ds.variables {
        let had = v.missing_values.len() + v.missing_ranges.len();
        let room = if v.missing_ranges.is_empty() { 3 } else { 2 };
        if had > room || v.missing_ranges.len() > 1 {
            notes.push(format!("{}: a .sav file holds at most three missing-value codes, or one range and one value, so only the first were kept.", v.name));
        }
    }
    notes
}

/// What a text file can't keep: everything but the names and the values.
fn text_notes(ds: &Dataset, labels: bool) -> Vec<String> {
    let has = |f: &dyn Fn(&crate::model::Variable, &Column) -> bool| ds.variables.iter().zip(ds.columns.iter()).any(|(v, c)| f(v, c));
    let mut lost = Vec::new();
    if has(&|v, _| !v.label.trim().is_empty()) {
        lost.push("variable labels");
    }
    if !labels && has(&|v, _| !v.value_labels.is_empty()) {
        lost.push("value labels");
    }
    if has(&|v, c| v.measure != Measure::Scale && matches!(c, Column::Numeric(_))) {
        lost.push("measures");
    }
    if has(&|v, _| !v.missing_values.is_empty() || !v.missing_ranges.is_empty()) {
        lost.push("missing-value codes (the codes are written as ordinary values)");
    }
    if has(&|v, _| v.role.is_some() || !v.units.is_empty() || !v.notes.is_empty()) {
        lost.push("roles, units and notes");
    }
    let mut notes = Vec::new();
    if !lost.is_empty() {
        notes.push(format!("A text file holds names and values only, so these weren't kept: {}.", crate::apa::series(&lost.iter().map(|s| s.to_string()).collect::<Vec<_>>())));
    }
    if labels && has(&|v, _| !v.value_labels.is_empty()) {
        notes.push("Value labels are written in place of their codes, so the codes themselves aren't in the file.".into());
    }
    notes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dates::DateKind;
    use crate::model::ValueLabel;

    fn sample() -> Dataset {
        let mut ds = Dataset::new("Study one");
        ds.add_variable("id", Column::Numeric(vec![Some(1.0), Some(2.0), Some(3.0), Some(4.0)])).unwrap();
        ds.add_variable("group", Column::Numeric(vec![Some(1.0), Some(2.0), Some(-9.0), None])).unwrap();
        ds.add_variable("score", Column::Numeric(vec![Some(12.5), Some(-0.25), Some(1e-7), Some(98.0)])).unwrap();
        ds.add_variable("name", Column::Text(vec![Some("Ana".into()), Some("Bó, \"B\"".into()), None, Some("x".repeat(3000))])).unwrap();
        ds.add_variable("visit", Column::Numeric(vec![Some(20_458.0), Some(-1.0), None, Some(-25_000.0)])).unwrap();
        ds.add_variable("größe_zweite_messung_am_nachmittag", Column::Numeric(vec![Some(1.0), Some(2.0), Some(3.0), Some(4.0)])).unwrap();
        let g = &mut ds.variables[1];
        g.label = "Treatment group".into();
        g.measure = Measure::Nominal;
        g.value_labels = vec![ValueLabel { value: 1.0, label: "Control".into() }, ValueLabel { value: 2.0, label: "Treated".into() }, ValueLabel { value: 2.5, label: "Half".into() }];
        g.missing_values = vec![-9.0];
        ds.variables[4].date = Some(DateKind::Date);
        ds
    }

    fn back(c: &Converted, name: &str) -> Dataset {
        import::read_bytes(&format!("{name}.{}", c.ext), name, &c.bytes, None).expect("reads back").0
    }

    #[test]
    fn a_dta_file_reads_back_with_its_labels_dates_and_missing_codes() {
        let ds = sample();
        let c = write(&ds, None, target("dta").unwrap()).unwrap();
        let r = back(&c, "study");
        let names: Vec<&str> = r.variables.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names, ["id", "group", "score", "name", "visit", "gr__e_zweite_messung_am_nachmitt"]);
        assert_eq!(r.variables[1].label, "Treatment group");
        assert_eq!(r.variables[1].value_labels.len(), 2, "the label on 2.5 can't be kept");
        // -9 became .a, which reads as empty.
        assert_eq!(r.columns[1], Column::Numeric(vec![Some(1.0), Some(2.0), None, None]));
        assert_eq!(r.columns[2], ds.columns[2]);
        assert_eq!(r.columns[3], ds.columns[3], "text of any length");
        assert_eq!(r.variables[4].date, Some(DateKind::Date));
        assert_eq!(r.columns[4], ds.columns[4]);
        let said = c.notes.join(" ");
        for part in ["→ gr__e_zweite_messung_am_nachmitt", "-9 → .a", "Measures", "group 2.5"] {
            assert!(said.contains(part), "{part}: {said}");
        }
    }

    #[test]
    fn a_workbook_reads_back_with_its_dates_and_lists_the_variables() {
        let ds = sample();
        let c = write(&ds, None, target("xlsx").unwrap()).unwrap();
        let r = back(&c, "study");
        assert_eq!(r.n_rows(), 4);
        assert_eq!(r.columns[2], ds.columns[2]);
        assert_eq!(r.columns[3], ds.columns[3]);
        assert_eq!(r.variables[4].date, Some(DateKind::Date));
        // 1901-07-25 (-25,000) is a workbook date; only dates before 1 March 1900 need text.
        assert_eq!(r.columns[4], ds.columns[4]);
        let vars = import::read_bytes("study.xlsx", "v", &c.bytes, Some("Variables")).unwrap().0;
        assert_eq!(vars.n_rows(), 6);
        assert!(c.notes[0].contains("Variables"));
    }

    #[test]
    fn a_project_and_a_sav_file_keep_everything() {
        let ds = sample();
        for key in ["pstat", "sav"] {
            let c = write(&ds, None, target(key).unwrap()).unwrap();
            let r = back(&c, "study");
            assert_eq!(r.columns, ds.columns, "{key}");
            assert_eq!(r.variables[1].value_labels, ds.variables[1].value_labels, "{key}");
            assert_eq!(r.variables[1].missing_values, [-9.0], "{key}");
            assert_eq!(r.variables[1].measure, Measure::Nominal, "{key}");
        }
    }

    #[test]
    fn a_text_file_says_what_it_left_out() {
        let ds = sample();
        let c = write(&ds, None, target("tsv").unwrap()).unwrap();
        assert!(c.notes[0].contains("variable labels, value labels, measures, and missing-value codes"), "{:?}", c.notes);
        let r = back(&c, "study");
        assert_eq!(r.columns[3], ds.columns[3]);
    }

    #[test]
    fn a_file_converts_to_a_project_and_back() {
        let ds = sample();
        let sav = write(&ds, None, target("sav").unwrap()).unwrap();
        let (p, report) = convert("study.sav", &sav.bytes, target("pstat").unwrap()).unwrap();
        assert_eq!(report.rows, 4);
        let project = project::from_bytes(&p.bytes).unwrap();
        assert_eq!(project.source.as_ref().unwrap().file_name, "study.sav");
        let (again, _) = convert("study.pstat", &p.bytes, target("sav").unwrap()).unwrap();
        assert_eq!(back(&again, "study").columns, ds.columns);
        assert!(target("sas7bdat").unwrap_err().to_string().contains("can be read but not written"));
    }

    #[test]
    fn a_conversion_never_writes_over_its_own_input() {
        let ds = sample();
        let sav = write(&ds, None, target("sav").unwrap()).unwrap();
        let dir = std::env::temp_dir().join(format!("prism-convert-self-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // The same folder written another way: the output path differs from the input as written.
        let lower = dir.join("data.sav");
        std::fs::write(&lower, &sav.bytes).unwrap();
        let o = convert_path(&lower, target("sav").unwrap(), Some(&dir.join(".")), true);
        assert!(o.error.as_deref().is_some_and(|e| e.contains("already a sav file")), "{:?}", o.error);
        // An upper-case extension: on Windows DATA.SAV and DATA.sav are one file.
        let upper = dir.join("DATA.SAV");
        std::fs::remove_file(&lower).unwrap();
        std::fs::write(&upper, &sav.bytes).unwrap();
        let o = convert_path(&upper, target("sav").unwrap(), None, true);
        if cfg!(windows) {
            assert!(o.error.as_deref().is_some_and(|e| e.contains("already a sav file")), "{:?}", o.error);
        }
        assert_eq!(std::fs::read(&upper).unwrap(), sav.bytes);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
