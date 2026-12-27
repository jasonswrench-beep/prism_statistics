//! The project file (`.pstat`): format 1 as specified in PSTAT-1, revision 1.3 (openstage-core `specs/pstat`).
//!
//! A project is one file holding the dataset (values, variables, labels and missing codes), where the data came from,
//! the operation record (every analysis and variable change, in order, with its settings), and the results with the
//! settings that made them. It is a zip archive with one `project.json` inside, so it stays small and can grow to hold
//! more parts later without changing the format's name.
//!
//! Saving is transactional: the new file is written next to the old one under a temporary name and then moved over
//! it, so a crash or a full disk can never leave a half-written project behind. A file from a newer version of
//! PrismStatistics is refused with a plain message rather than opened and damaged.

use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{Error, Result};
use crate::import::ImportReport;
use crate::model::Dataset;
use crate::result::ResultBundle;

pub const EXTENSION: &str = "pstat";
pub const FORMAT: &str = "PrismStatistics project";
pub const VERSION: u32 = 1;
/// The layout OpenAssess writes for a class's scored answer sheets (PSTAT-1 section 7.1).
pub const PROFILE_ITEM_RESULTS: &str = "OpenAssess item results 1";
/// The same with the letters marked and the part `assessment.json` (key and question details; section 7.2).
pub const PROFILE_ITEM_RESULTS_2: &str = "OpenAssess item results 2";
/// PrismQDA's cases with their attributes and codes, and the part `case-table.json` (section 7.3).
pub const PROFILE_CASE_TABLE: &str = "PrismQDA case table 1";

/// The part (an entry beside project.json) each profile carries.
pub fn part_for(profile: &str) -> Option<&'static str> {
    match profile {
        PROFILE_ITEM_RESULTS_2 => Some("assessment.json"),
        PROFILE_CASE_TABLE => Some("case-table.json"),
        _ => None,
    }
}
const ENTRY: &str = "project.json";

/// Where the data came from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Source {
    pub file_name: String,
    pub report: ImportReport,
}

/// One step in the operation record: a command and its arguments, exactly as they were run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Operation {
    pub seq: u32,
    pub command: String,
    pub args: Value,
    /// For a change to the data: what turns the data after it back into the data before (versions.rs), so the data a
    /// result was made from can be rebuilt after later changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<crate::versions::DataPatch>,
}

/// A result kept in the project, linked to the operation that made it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredResult {
    pub id: u32,
    pub operation: u32,
    pub bundle: ResultBundle,
    pub paragraph: Option<String>,
    /// An AI draft for this result (prism-ai's Draft), with its checks, model and review status.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai: Option<Value>,
    /// When the project was saved: a fingerprint of the data and settings the result reads (prism-api's recheck), and
    /// whether it was out of date then. An opened project needn't run every analysis again to show which results are
    /// out of date. Only a hint: a fingerprint that doesn't match the data means the result is checked again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked: Option<(u64, bool)>,
    /// The data the result was made from (versions.rs). None for a result stored before versions were kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<crate::versions::DataVersion>,
}

/// One block of the Report Builder's layout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReportBlock {
    Heading { text: String },
    /// The writer's own text; *asterisks* mark italics, as in the template paragraphs.
    Text { text: String },
    /// A result, with the parts to show.
    Result {
        id: u32,
        #[serde(default = "yes")]
        charts: bool,
        #[serde(default = "yes")]
        tables: bool,
        #[serde(default = "yes")]
        checks: bool,
        #[serde(default = "yes")]
        paragraph: bool,
        #[serde(default = "yes")]
        method: bool,
    },
}

fn yes() -> bool {
    true
}

/// The Report Builder's layout: a title and the blocks in order.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub title: String,
    pub blocks: Vec<ReportBlock>,
    /// A frozen report (OUT-03): the results as they were when it was frozen, which it keeps whatever happens to them
    /// later. None for a live report.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frozen: Option<Frozen>,
    /// A live report: each result's numbers as last reviewed (result id, fingerprint), so a result that changes is
    /// flagged with the writer's text about it until it is reviewed again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reviewed: Vec<(u32, u64)>,
    /// Export checks the writer acknowledged, with their notes (check key, note).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub acknowledged: Vec<(String, String)>,
}

/// What a frozen report keeps: when, by which version, and its results exactly as they were.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Frozen {
    pub at: String,
    pub app_version: String,
    pub results: Vec<StoredResult>,
}

/// A result's numbers as a fingerprint that stays the same across versions of the program: FNV-1a over its tables,
/// cases, status and paragraph, so a result run again with other numbers (or made from other data) gets another.
pub fn fingerprint(r: &StoredResult) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let text = serde_json::to_vec(&(&r.bundle.tables, &r.bundle.cases, &r.bundle.status, &r.paragraph)).unwrap_or_default();
    for b in text {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub format: String,
    pub version: u32,
    /// The PrismStatistics version that saved the file.
    pub app_version: String,
    pub dataset: Dataset,
    pub source: Option<Source>,
    pub operations: Vec<Operation>,
    pub results: Vec<StoredResult>,
    /// The Report Builder's layout, once the user has arranged one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report: Option<Report>,
    /// Select cases, Split file and Weight cases as they are now; each analysis records the settings it ran with.
    #[serde(default, skip_serializing_if = "crate::subset::DataSettings::is_empty")]
    pub data_settings: crate::subset::DataSettings,
    /// The profile the file says it follows (PSTAT-1 section 7), kept when the project is saved again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// The profile's part as it was read (entry name and bytes), written back unchanged beside project.json when the
    /// project is saved (rule Z4). Not part of project.json.
    #[serde(skip)]
    pub part: Option<(String, Vec<u8>)>,
}

impl Project {
    /// The profile's part, parsed, when the file carries one.
    pub fn part_json(&self) -> Option<Value> {
        self.part.as_ref().and_then(|(_, b)| serde_json::from_slice(b).ok())
    }
}

impl Project {
    pub fn new(dataset: Dataset, source: Option<Source>) -> Self {
        Project { format: FORMAT.into(), version: VERSION, app_version: env!("CARGO_PKG_VERSION").into(), dataset, source, operations: Vec::new(), results: Vec::new(), report: None, data_settings: Default::default(), profile: None, part: None }
    }
}

/// An analysis worth offering when a file is opened, with its dialog's starting arguments.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Suggestion {
    pub dialog: String,
    pub label: String,
    pub args: Value,
}

/// What to offer for a file that follows a known profile, and a sentence saying what the file is.
///
/// - OpenAssess's results (profiles 1 and 2, PSTAT-1 sections 7.1 and 7.2): item analysis and reliability on the
///   points (`q01`, …) and descriptives of `total`; with profile 2, also item analysis of the letters marked (`r01`, …)
///   scored with the file's own key, which gives the answers chosen by score group; and, when `assessment.json` gives
///   the questions' details, item analysis with subscores by each detail that splits them (objective, chapter, ...).
/// - PrismQDA's case table (section 7.3): how often each code was applied (frequencies of the `_present` variables,
///   descriptives of the `_count` ones), and a pointer to Add Variables to match it with survey data, saying that `case_id` is PrismQDA's own case
///   number.
pub fn profile_suggestions(p: &Project) -> Option<(String, Vec<Suggestion>)> {
    let by = |fallback: &str| p.app_version.split_whitespace().next().filter(|w| !w.starts_with(|c: char| c.is_ascii_digit())).unwrap_or(fallback).to_string();
    let names = |keep: &dyn Fn(&str) -> bool| -> Vec<String> { p.dataset.variables.iter().map(|v| v.name.clone()).filter(|n| keep(n)).collect() };
    match p.profile.as_deref() {
        Some(PROFILE_ITEM_RESULTS) | Some(PROFILE_ITEM_RESULTS_2) => {
            let numbered = |prefix: char| move |n: &str| n.len() >= 3 && n.starts_with(prefix) && n[1..].chars().all(|c| c.is_ascii_digit());
            let questions = names(&numbered('q'));
            if questions.len() < 2 {
                return None;
            }
            let mut out = Vec::new();
            let mut about = format!("This file is {}'s scored results: {} questions, with the points each sheet earned", by("OpenAssess"), questions.len());
            if let Some(part) = p.part_json() {
                let (keyed, points_only) = crate::analysis::item_analysis::key_from_assessment(&p.dataset, &part);
                if keyed.len() >= 2 {
                    let items: Vec<&String> = keyed.iter().map(|(v, _)| v).collect();
                    let key: Vec<&crate::analysis::item_analysis::KeyEntry> = keyed.iter().map(|(_, k)| k).collect();
                    out.push(Suggestion {
                        dialog: "item_analysis".into(),
                        label: "Item analysis of the answers marked, with the file's key".into(),
                        args: serde_json::json!({ "items": items, "key": key, "scored": false, "group_fraction": 0.27 }),
                    });
                    about += ", the letters marked and the key";
                    if !points_only.is_empty() {
                        let list = points_only.iter().map(u64::to_string).collect::<Vec<_>>().join(", ");
                        about += &if points_only.len() == 1 { format!(" (question {list} is analysed from its points only: it is scored by a person, or its key differs by version or gives partial credit)") } else { format!(" (questions {list} are analysed from their points only: they are scored by a person, or their keys differ by version or give partial credit)") };
                    }
                }
            }
            out.push(Suggestion { dialog: "item_analysis".into(), label: "Item analysis of the points".into(), args: serde_json::json!({ "items": questions, "key": [], "scored": true, "group_fraction": 0.27 }) });
            // The questions' details (objective, chapter, Bloom level, ...), when the file has them and they split the
            // questions into at least two groups: subscores by each.
            if let Some(part) = p.part_json() {
                for (detail, name) in crate::analysis::item_analysis::DETAILS {
                    let values = crate::analysis::item_analysis::details_from_assessment(&p.dataset, &part, detail);
                    let groups: Vec<String> = questions.iter().map(|q| values.get(q).cloned().unwrap_or_default()).collect();
                    let mut distinct: Vec<&String> = groups.iter().filter(|g| !g.is_empty()).collect();
                    distinct.sort();
                    distinct.dedup();
                    if distinct.len() >= 2 {
                        out.push(Suggestion {
                            dialog: "item_analysis".into(),
                            label: format!("Item analysis of the points, with subscores by {}", name.to_lowercase()),
                            args: serde_json::json!({ "items": questions, "key": [], "scored": true, "group_fraction": 0.27, "groups": groups, "group_name": name }),
                        });
                    }
                }
            }
            out.push(Suggestion { dialog: "reliability".into(), label: "Reliability of the questions".into(), args: serde_json::json!({ "items": questions }) });
            if p.dataset.find("total").is_some() {
                out.push(Suggestion { dialog: "descriptives".into(), label: "Descriptives of the total".into(), args: serde_json::json!({ "variables": ["total"] }) });
            }
            Some((about + ".", out))
        }
        Some(PROFILE_CASE_TABLE) => {
            let code = |suffix: &'static str| move |n: &str| n.starts_with("code_") && n.ends_with(suffix);
            let present = names(&code("_present"));
            let counts = names(&code("_count"));
            let mut out = Vec::new();
            if !present.is_empty() {
                out.push(Suggestion { dialog: "frequencies".into(), label: "How many cases each code appears in".into(), args: serde_json::json!({ "variables": present }) });
            }
            if !counts.is_empty() {
                out.push(Suggestion { dialog: "descriptives".into(), label: "Excerpts per case for each code".into(), args: serde_json::json!({ "variables": counts }) });
            }
            if !present.is_empty() {
                out.push(Suggestion { dialog: "joint_display".into(), label: "Themes case by case, with the cases as evidence (joint display)".into(), args: serde_json::json!({ "themes": present, "names": false, "level": 0.95 }) });
            }
            let about = format!(
                "This file is {}'s case table: {} cases, with {} code{} applied in each. To set it beside survey data, open the survey file and use Data › Merge Files › Add Variables with this file, matching on the variable that says which person or case each row is. Its case_id is {}'s own case number, so match on case_id only when the survey file holds those same numbers.",
                by("PrismQDA"),
                p.dataset.n_rows(),
                present.len(),
                if present.len() == 1 { "" } else { "s" },
                by("PrismQDA")
            );
            Some((about, out))
        }
        _ => None,
    }
}

/// Writes the project to bytes (a zip archive holding `project.json`).
pub fn to_bytes(project: &Project) -> Result<Vec<u8>> {
    // Only the data versions some result still needs are written (versions.rs).
    let mut kept = project.clone();
    crate::versions::prune(&mut kept);
    let json = serde_json::to_vec(&kept).map_err(|e| Error::Invalid(format!("The project could not be written: {e}")))?;
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    zip.start_file(ENTRY, options).map_err(zip_error)?;
    zip.write_all(&json)?;
    // The profile's part, byte for byte, while the project still names that profile.
    if let (Some((name, bytes)), Some(profile)) = (&project.part, &project.profile) {
        if part_for(profile) == Some(name.as_str()) {
            zip.start_file(name.as_str(), options).map_err(zip_error)?;
            zip.write_all(bytes)?;
        }
    }
    Ok(zip.finish().map_err(zip_error)?.into_inner())
}

/// Role, units and notes are optional members of a variable that PSTAT-1 doesn't name yet (CORE-REQUESTS R8), so a
/// program that drops members it doesn't know could lose them. Each change is also in the operation record
/// (`update_variable`, `add_variable`), so a variable missing all three takes back the last ones recorded for it.
fn restore_variable_notes(project: &mut Project) {
    for v in project.dataset.variables.iter_mut() {
        if v.role.is_some() || !v.units.is_empty() || !v.notes.is_empty() {
            continue;
        }
        for op in project.operations.iter().filter(|o| matches!(o.command.as_str(), "update_variable" | "add_variable") && o.args["name"].as_str() == Some(v.name.as_str())) {
            if let Some(r) = op.args.get("role") {
                v.role = r.as_str().and_then(crate::model::Role::from_word);
            }
            if let Some(u) = op.args.get("units").and_then(Value::as_str) {
                v.units = u.to_string();
            }
            if let Some(n) = op.args.get("notes").and_then(Value::as_str) {
                v.notes = n.to_string();
            }
        }
    }
}

/// Reads a project from bytes, refusing anything that isn't a project this version can open (a newer format too).
pub fn from_bytes(bytes: &[u8]) -> Result<Project> {
    let (p, opened) = from_bytes_any(bytes)?;
    if opened.newer_format {
        return Err(Error::Invalid(newer_message(Some(&opened.saved_by))));
    }
    Ok(p)
}

/// What opening a project found about where it came from (ARCH-04): the version that saved it, whether its format is
/// newer than this version's (then it can only be read), and the members this version doesn't know, which saving here
/// would leave out.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Opened {
    pub saved_by: String,
    pub newer_format: bool,
    pub unknown: Vec<String>,
}

/// The members of `raw` that `known` (the same object as this version reads and writes it) doesn't have, as paths:
/// "dataset.variables[].colour". Only the structure is compared, never the data.
fn unknown_members(raw: &Value, known: &Value) -> Vec<String> {
    let mut out = Vec::new();
    // A member holding nothing (null, false, 0, "", [] or {}) loses nothing when it goes, and older writers include
    // some this version leaves out when empty, so those aren't counted.
    let empty = |v: &Value| match v {
        Value::Null => true,
        Value::Bool(b) => !b,
        Value::Number(n) => n.as_f64() == Some(0.0),
        Value::String(s) => s.is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.is_empty(),
    };
    let keys = |v: &Value| v.as_object().map(|o| o.iter().filter(|(_, x)| !empty(x)).map(|(k, _)| k.clone()).collect::<Vec<_>>()).unwrap_or_default();
    let all = |v: &Value| v.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()).unwrap_or_default();
    let mut diff = |path: &str, r: &Value, k: &Value| {
        let have = all(k);
        for key in keys(r) {
            let p = if path.is_empty() { key.clone() } else { format!("{path}.{key}") };
            if !have.contains(&key) && !out.contains(&p) {
                out.push(p);
            }
        }
    };
    diff("", raw, known);
    for part in ["dataset", "source", "report", "data_settings"] {
        diff(part, &raw[part], &known[part]);
    }
    if let Some(s) = raw["source"].get("report") {
        diff("source.report", s, &known["source"]["report"]);
    }
    // Arrays of objects: each element's members against the element this version wrote back.
    let each = |path: &str, r: &Value, k: &Value, out: &mut Vec<String>| {
        for (x, y) in r.as_array().into_iter().flatten().zip(k.as_array().into_iter().flatten()).take(5000) {
            for key in keys(x) {
                let p = format!("{path}[].{key}");
                if !all(y).contains(&key) && !out.contains(&p) {
                    out.push(p);
                }
            }
        }
    };
    each("dataset.variables", &raw["dataset"]["variables"], &known["dataset"]["variables"], &mut out);
    each("operations", &raw["operations"], &known["operations"], &mut out);
    each("results", &raw["results"], &known["results"], &mut out);
    let bundles = |v: &Value| Value::Array(v.as_array().into_iter().flatten().map(|r| r["bundle"].clone()).collect());
    each("results[].bundle", &bundles(&raw["results"]), &bundles(&known["results"]), &mut out);
    out
}

/// Reads a project, a newer format too when it can be read: [`Opened`] says so, and the caller opens it read-only.
pub fn from_bytes_any(bytes: &[u8]) -> Result<(Project, Opened)> {
    let not_project = || Error::Invalid("This file isn't a PrismStatistics project, or it is damaged.".into());
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| not_project())?;
    let entry = zip.by_name(ENTRY).map_err(|_| not_project())?;
    let json = crate::limits::read_capped(entry, "This project")?;
    let head: Value = serde_json::from_slice(&json).map_err(|_| not_project())?;
    if head.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err(not_project());
    }
    let version = head.get("version").and_then(Value::as_u64).unwrap_or(0);
    let newer_format = version > VERSION as u64;
    let saved_by = head.get("app_version").and_then(Value::as_str).unwrap_or_default().to_string();
    // A newer format is read as far as this version understands it; anything it can't read refuses it as before.
    let raw_head = (head.as_object().map_or(0, |o| o.len()) > 0).then(|| {
        let mut h = head.clone();
        // The data themselves aren't needed to compare members, and can be large.
        if let Some(d) = h.get_mut("dataset").and_then(Value::as_object_mut) {
            d.remove("columns");
        }
        h
    });
    let mut project: Project = match serde_json::from_value(head) {
        Ok(p) => p,
        Err(_) if newer_format => return Err(Error::Invalid(newer_message(Some(&saved_by)))),
        Err(e) => return Err(Error::Invalid(format!("The project is damaged and could not be read: {e}"))),
    };
    // A profile's part is kept as it is, to be written back when the project is saved. One that can't be read is
    // left out (the data are still the file's).
    if let Some(name) = project.profile.as_deref().and_then(part_for) {
        if let Ok(entry) = zip.by_name(name) {
            if let Ok(bytes) = crate::limits::read_capped(entry, "This project's part") {
                project.part = Some((name.to_string(), bytes));
            }
        }
    }
    restore_variable_notes(&mut project);
    let unknown = match &raw_head {
        Some(raw) => {
            // The project as this version writes it, without its data (only the members are compared).
            let data = std::mem::replace(&mut project.dataset, crate::model::Dataset::new(""));
            let mut known = serde_json::to_value(&project).unwrap_or(Value::Null);
            known["dataset"] = serde_json::json!({ "name": data.name, "variables": data.variables, "next_id": data.next_id() });
            project.dataset = data;
            unknown_members(raw, &known)
        }
        None => Vec::new(),
    };
    let opened = Opened { saved_by, newer_format, unknown };
    // A hand-edited project could hold a dataset that doesn't add up; check it before anything uses it.
    project.dataset.check().map_err(|e| Error::Invalid(format!("The project is damaged and could not be read: {e}")))?;
    // Stored chart pictures are rebuilt from the parts the engine's own charts use; one that can't be is left out.
    // So are a frozen report's copies, which its exports write out as they are.
    let frozen = project.report.as_mut().and_then(|r| r.frozen.as_mut()).map(|f| f.results.iter_mut()).into_iter().flatten();
    for r in project.results.iter_mut().chain(frozen) {
        r.bundle.charts.retain_mut(|c| match crate::svg_clean::clean(&c.svg) {
            Some(svg) => {
                c.svg = svg;
                true
            }
            None => false,
        });
    }
    Ok((project, opened))
}

/// The refusal for a file in a newer format. PrismStatistics writes its bare version ("0.2.0"); another program writes
/// its name first ("OpenAssess 0.1.0"), so the name is added only when the version starts with a digit.
pub fn newer_message(app_version: Option<&str>) -> String {
    let by = match app_version.map(str::trim).filter(|v| !v.is_empty()) {
        Some(v) if v.starts_with(|c: char| c.is_ascii_digit()) => format!("PrismStatistics {v}"),
        Some(v) => v.to_string(),
        None => "a newer program".to_string(),
    };
    format!("This project was saved by {by} in a newer project format than this copy of PrismStatistics reads. Update PrismStatistics to open it.")
}

/// Saves transactionally: write a temporary file beside the target, flush it to disk, check it, then move it into place.
/// The version it replaces is kept beside it as `<name>.backup.pstat` (see [`backup_path`]), so a save made by mistake
/// can be undone by opening the backup. A crash at any moment leaves either the old file or the new one, never half of one.
pub fn save(path: &Path, project: &Project) -> Result<()> {
    clear_leftovers(path);
    let bytes = to_bytes(project)?;
    // Check what will be written before replacing anything.
    from_bytes(&bytes)?;
    if let Ok(old) = std::fs::read(path) {
        // Only a readable project is worth keeping: never let a damaged file replace a good backup.
        if from_bytes(&old).is_ok() {
            write_atomic(&backup_path(path), &old)?;
        }
    }
    write_atomic(path, &bytes)
}

/// Where [`save`] keeps the version a save replaced: study.pstat becomes study.backup.pstat.
pub fn backup_path(path: &Path) -> PathBuf {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    path.with_file_name(format!("{stem}.backup.{EXTENSION}"))
}

/// Writes bytes to a temporary file beside `path` (a name of its own, see [`temp_path`]), flushes them to disk, reads them
/// back, then renames the file into place, so a reader sees the old file or the new one and never part of either.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = temp_path(path);
    let written = (|| -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        if std::fs::read(&tmp)? != bytes {
            return Err(std::io::Error::other("the file read back differs from what was written"));
        }
        // A virus scanner or file indexer can hold the target open for a moment; try again before giving up.
        let mut wait = 50;
        loop {
            match std::fs::rename(&tmp, path) {
                Ok(()) => return Ok(()),
                Err(e) if wait <= 800 && matches!(e.kind(), std::io::ErrorKind::PermissionDenied) => {
                    std::thread::sleep(std::time::Duration::from_millis(wait));
                    wait *= 2;
                }
                Err(e) => return Err(e),
            }
        }
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    Ok(written?)
}

pub fn load(path: &Path) -> Result<Project> {
    clear_leftovers(path);
    from_bytes(&std::fs::read(path)?)
}

/// [`load`], a newer format too (read-only; see [`from_bytes_any`]).
pub fn load_any(path: &Path) -> Result<(Project, Opened)> {
    clear_leftovers(path);
    from_bytes_any(&std::fs::read(path)?)
}

/// The temporary files a save left beside `path` when it was stopped part-way (a crash, a power cut): those of this
/// project's name ending `.saving`, older than an hour, so a save running now in another window is never touched.
pub fn leftovers(path: &Path) -> Vec<PathBuf> {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str())) else { return Vec::new() };
    let hour = std::time::Duration::from_secs(3600);
    let Ok(entries) = std::fs::read_dir(if dir.as_os_str().is_empty() { Path::new(".") } else { dir }) else { return Vec::new() };
    entries
        .filter_map(|e| e.ok())
        .filter(|e| {
            let n = e.file_name();
            let n = n.to_string_lossy();
            // `<name>.<pid>-<n>.saving`, and the older `<name>.saving`.
            let rest = n.strip_prefix(name).and_then(|r| r.strip_suffix(".saving"));
            let shaped = rest.is_some_and(|r| r.is_empty() || (r.starts_with('.') && r[1..].split('-').count() == 2 && r[1..].chars().all(|c| c.is_ascii_digit() || c == '-')));
            shaped && e.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok()).is_some_and(|age| age > hour)
        })
        .map(|e| e.path())
        .collect()
}

/// Removes [`leftovers`]; returns how many went.
pub fn clear_leftovers(path: &Path) -> usize {
    leftovers(path).into_iter().filter(|p| std::fs::remove_file(p).is_ok()).count()
}

/// A temporary name beside `path` that no other save uses: two windows (or a window's save and its recovery copy)
/// writing the same file at once each write their own, so neither renames the other's half-written bytes into place.
fn temp_path(path: &Path) -> PathBuf {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(format!(".{}-{n}.saving", std::process::id()));
    path.with_file_name(name)
}

fn zip_error(e: zip::result::ZipError) -> Error {
    Error::Invalid(format!("The project file could not be written: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Column, ValueLabel};

    fn sample() -> Project {
        let mut ds = Dataset::new("study");
        ds.add_variable("g", Column::Numeric(vec![Some(1.0), Some(2.0), None])).unwrap();
        ds.add_variable("note", Column::Text(vec![Some("a".into()), None, Some("ü".into())])).unwrap();
        let g = ds.variable_mut("g").unwrap();
        g.value_labels = vec![ValueLabel { value: 1.0, label: "One".into() }];
        g.missing_values = vec![9.0];
        let mut p = Project::new(ds, Some(Source { file_name: "study.csv".into(), report: ImportReport::default() }));
        p.operations.push(Operation { before: None, seq: 1, command: "frequencies".into(), args: serde_json::json!({ "variables": ["g"] }) });
        p
    }

    #[test]
    fn round_trips_through_a_file() {
        let dir = std::env::temp_dir().join(format!("prism-project-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("study.pstat");
        let p = sample();
        save(&path, &p).unwrap();
        assert_eq!(load(&path).unwrap(), p);
        // Saving again replaces the file and leaves no temporary file behind.
        save(&path, &p).unwrap();
        assert!(std::fs::read_dir(&dir).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().ends_with(".saving")));
        // The second save kept the first as the backup.
        assert_eq!(backup_path(&path), dir.join("study.backup.pstat"));
        assert_eq!(load(&backup_path(&path)).unwrap(), p);
        let mut changed = p.clone();
        changed.operations.clear();
        save(&path, &changed).unwrap();
        assert_eq!(load(&backup_path(&path)).unwrap(), p, "the backup is the version just replaced");
        assert_eq!(load(&path).unwrap(), changed);
        // A damaged file is never kept as the backup.
        std::fs::write(&path, b"damaged").unwrap();
        save(&path, &changed).unwrap();
        assert_eq!(load(&backup_path(&path)).unwrap(), p);
        // A dataset added to after reopening keeps giving new IDs.
        let mut back = load(&path).unwrap().dataset;
        let id = back.add_variable("z", Column::Numeric(vec![None, None, None])).unwrap();
        assert_eq!(id, 3);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn refuses_other_files_and_newer_versions() {
        assert!(from_bytes(b"not a zip").unwrap_err().to_string().contains("isn't a PrismStatistics project"));
        let mut p = serde_json::to_value(sample()).unwrap();
        p["version"] = serde_json::json!(VERSION + 1);
        p["app_version"] = serde_json::json!("9.0.0");
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file(ENTRY, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(p.to_string().as_bytes()).unwrap();
        let bytes = zip.finish().unwrap().into_inner();
        assert!(from_bytes(&bytes).unwrap_err().to_string().contains("PrismStatistics 9.0.0"));
    }
}
