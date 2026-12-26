//! The command layer the interface talks to.
//!
//! The desktop window (Tauri) and the local test server (`prism serve`) both pass commands here, so the interface
//! behaves the same in both. A command is a name plus JSON arguments, and the answer is JSON or an error message
//! written for the user.
//!
//! Everything that changes the project is recorded as an operation (the command and its exact arguments), so a saved
//! project says how each result was made. When the data changes after a result was run (for example a new missing-value
//! code), the result is marked out of date until it is run again (GUIDE-07, QA07).

mod advisories;
pub use advisories::download as download_advisories;
mod ai;
mod compare;
mod examples;
mod extensions;
pub use ai::write_value as ai_write;
mod shared_sheet;
mod guide;
pub mod mcp;
mod memory;
mod linked;
mod package;
mod raters;
mod rbridge;
mod support;
mod teach;
mod recheck;
mod record;
pub mod recovery;
mod rexpr;
pub mod rscript;
pub mod script;
mod undo;

use std::path::{Path, PathBuf};

use base64::Engine as _;
use prism_engine::analysis::{agreement, anova_factorial, anova_oneway, discriminant, bootstrap, canonical, factor, glm_more, manova, missing, mixed, permutation, pls, process, sem, survey, lca, lpa, forest, boost, irt, meta, gee, panel, dpanel, predict, tree, spc, doe, survival, timeseries, rm_anova, trimmed, classic_np, correlation, crosstabs, curve, descriptives, explore, frequencies, graphs, logistic, partial_correlation, power, rank_tests, regression, related, reliability, item_analysis, kirkpatrick, ttest_independent, ttest_one_sample, ttest_paired};
use prism_engine::model::{NumericCell, ValueLabel};
use prism_engine::project::{self, Operation, Project, Report, ReportBlock, Source, StoredResult};
use prism_engine::result::Field;
use prism_engine::{apa, import, templates, Column, Dataset, Measure, ResultBundle};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// The commands that run an analysis; each is recorded and can be run again.
const ANALYSES: [&str; 91] = [
    "ttest_independent",
    "frequencies",
    "descriptives",
    "ttest_one_sample",
    "ttest_paired",
    "anova_oneway",
    "crosstabs",
    "custom_tables",
    "joint_display",
    "correlation",
    "mann_whitney",
    "wilcoxon",
    "kruskal",
    "regression",
    "mcnemar",
    "friedman",
    "partial_correlation",
    "anova_factorial",
    "logistic",
    "reliability",
    "item_analysis",
    "kirkpatrick",
    "canonical",
    "power",
    "chart",
    "chisq_gof",
    "binomial",
    "runs",
    "sign_test",
    "median_test",
    "ks2",
    "cochran",
    "kappa",
    "fleiss",
    "kripp",
    "icc",
    "explore",
    "curve",
    "bootstrap",
    "rm_anova",
    "manova",
    "discriminant",
    "factor",
    "mediation",
    "moderation",
    "ordinal_regression",
    "multinomial_regression",
    "count_regression",
    "glm",
    "yuen",
    "yuen_paired",
    "robust_regression",
    "trimmed_anova",
    "mixed_model",
    "glmm",
    "missing_patterns",
    "mi_regression",
    "mi_analysis",
    "simulation",
    "permutation",
    "kaplan_meier",
    "cox_regression",
    "competing_risks",
    "firth_logistic",
    "iv_regression",
    "propensity",
    "roc",
    "ts_acf",
    "ts_smooth",
    "arima",
    "survey_estimates",
    "survey_regression",
    "sem",
    "sem_invariance",
    "pls",
    "lca",
    "lpa",
    "forest",
    "boost",
    "irt",
    "meta",
    "gee",
    "panel",
    "pgmm",
    "penalized",
    "tree",
    "spc",
    "doe_design",
    "doe_effects",
    "rsm",
    "doe_mixture",
];

#[derive(Default)]
pub struct Session {
    pub project: Option<Project>,
    pub path: Option<PathBuf>,
    pub dirty: bool,
    /// An online spreadsheet's download waiting for a tab to be chosen: (link, file name, bytes).
    shared_sheet: Option<(String, String, Vec<u8>)>,
    /// Where unsaved work is copied for crash recovery (the desktop app sets it; see recovery.rs).
    pub recovery: Option<recovery::Recovery>,
    /// Counts changes, so the autosave writes only when there is something new.
    edits: u64,
    autosaved: Option<u64>,
    autosaved_at: u64,
    /// Edit › Undo and Redo (undo.rs).
    undo: Vec<undo::Step>,
    redo: Vec<undo::Step>,
    /// Commands running inside another (a script's lines), which don't get undo steps of their own.
    nesting: u32,
    /// While a script runs: the existing files the user agreed to let it replace (see `may_write`).
    pub(crate) script_replace: Option<Vec<String>>,
    /// Whether each result is out of date, kept until the data it reads change (recheck.rs).
    recheck: std::sync::Mutex<recheck::Recheck>,
    /// The project was opened for review (File › Open for Review): the submitted file, which saving never replaces.
    /// None for ordinary work.
    pub(crate) review: Option<PathBuf>,
    /// The export in progress is labeled an incomplete diagnostic report (OUT-05).
    incomplete_export: bool,
    /// The project was saved in a newer format than this version writes, so it is open read-only (ARCH-04): saving
    /// would lose what this version can't read. Holds the version that saved it.
    pub(crate) read_only: Option<String>,
    /// The last failed commands and their messages, folders masked, for a support bundle (support.rs). In memory only.
    pub(crate) errors: Vec<(String, String)>,
    /// The files given for a workflow's inputs, by role (script.rs).
    pub script_inputs: std::collections::BTreeMap<String, script::InputFile>,
    /// Numerical-defect advisories loaded this session (advisories.rs).
    pub(crate) advisories: advisories::Loaded,
    /// Cases brushed in a scatterplot, shown in the other charts (linked.rs). A view, not saved.
    pub(crate) selection: Option<linked::Selection>,
    /// Extensions installed this session when there is no data folder to keep them in (extensions.rs).
    pub(crate) installed_extensions: Vec<String>,
}

/// The data a result was made from, in words: "data version 2, after Recode". Versions count the recorded changes to
/// the data; version 0 is the data before any of them.
pub(crate) fn made_from(p: &Project, r: &StoredResult) -> Option<String> {
    let v = r.data.as_ref()?;
    if v.after == 0 {
        return Some("data version 0, before any recorded change".into());
    }
    let n = p.operations.iter().filter(|o| o.before.is_some() && o.seq <= v.after).count();
    Some(match p.operations.iter().find(|o| o.seq == v.after) {
        Some(o) => format!("data version {n}, after {}", undo::label(&o.command).unwrap_or(o.command.as_str())),
        None => "a version of the data whose change was later undone".into(),
    })
}

/// A result as the Output tab shows it.
#[derive(Debug, Clone, Serialize)]
pub struct OutputItem {
    pub id: u32,
    pub operation: u32,
    pub bundle: ResultBundle,
    pub paragraph: Option<String>,
    /// The data changed after this result was run, so its numbers may no longer match. Run it again to update.
    pub stale: bool,
    /// The AI draft, when one was written.
    pub ai: Option<Value>,
    /// The data the result was made from, in words ("data version 2, after Recode"); None for a result stored before
    /// data versions were kept.
    pub made_from: Option<String>,
    /// The command and arguments that made the result, so its dialog can be opened again with the same settings.
    pub command: String,
    pub args: Value,
    /// Its place in the analysis plan, its testing families, and whether it is a sensitivity analysis (guide.rs).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

#[derive(Deserialize)]
struct PathArgs {
    path: String,
    #[serde(default)]
    sheet: Option<String>,
    /// How to read a text file, from the import preview.
    #[serde(default)]
    options: Option<import::TextOptions>,
}

#[derive(Deserialize)]
struct BytesArgs {
    file_name: String,
    base64: String,
    #[serde(default)]
    sheet: Option<String>,
    #[serde(default)]
    options: Option<import::TextOptions>,
}

/// A path given by the user, a script or an assistant, for a file on this computer. Network shares and device paths
/// (`\\server\share`, `\\?\`, `\\.\`) are refused: reaching one makes Windows contact another computer and offer the
/// user's sign-in. So are drive-relative paths (`C:file`), which depend on a hidden current folder.
/// Whether two paths name the same file (compared after resolving them where they exist, and ignoring case on Windows).
use prism_engine::convert::same_file;

pub(crate) fn local_path(p: &str) -> Result<PathBuf, String> {
    let t = p.trim();
    if t.is_empty() {
        return Err("Choose a file.".into());
    }
    let b = t.as_bytes();
    let slash = |c: u8| c == b'\\' || c == b'/';
    if b.len() >= 2 && slash(b[0]) && slash(b[1]) || t.starts_with("\\??") {
        return Err(format!("{t} is a network or device path. Copy the file to this computer and use that copy."));
    }
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && !(b.len() >= 3 && slash(b[2])) {
        return Err(format!("{t} has no folder after the drive letter. Give the full path, starting with the drive and a backslash, such as D:\\Data\\file."));
    }
    Ok(PathBuf::from(t))
}

impl Session {
    /// Writing `path` is allowed: always from the window and the command line, but a script may replace an existing
    /// file only when the user agreed to replace that file before the script ran.
    pub(crate) fn may_write(&self, path: &Path) -> Result<(), String> {
        if let Some(allowed) = &self.script_replace {
            if path.exists() && !allowed.iter().any(|a| Path::new(a) == path) {
                return Err(format!("{} already exists. A script replaces a file only when you agree to it before the script runs; give the line a new file name, or run the script from the Script screen and agree to replace it.", path.display()));
            }
        }
        Ok(())
    }
}

/// A seed for random draws when the user gave none: from the clock, recorded with the operation so the draws repeat.
fn new_seed() -> u64 {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
    // Kept below 2^53 so it survives JSON and a script unchanged.
    (t ^ (t >> 29)) % (1u64 << 53)
}

/// Whether version `a` (0.3.1) is older than `b`, comparing the numbers in order; None when either isn't a version.
fn older(a: &str, b: &str) -> Option<bool> {
    let nums = |v: &str| v.trim().split(['.', '-', '+']).take(3).map(|x| x.parse::<u64>().ok()).collect::<Option<Vec<u64>>>();
    Some(nums(a)? < nums(b)?)
}

/// What opening a project from another version means (ARCH-04): None when it was saved by this version and nothing in
/// it is unknown. Otherwise which version saved it, whether it is read-only (a newer format), the members this version
/// would leave out when saving, the results now out of date, and that saving keeps the file as it was as a backup.
fn migration_report(opened: &project::Opened, results: &[OutputItem]) -> Option<Value> {
    let now = env!("CARGO_PKG_VERSION");
    let by = opened.saved_by.trim();
    if (by.is_empty() || by == now) && opened.unknown.is_empty() && !opened.newer_format {
        return None;
    }
    let from_older = older(by, now) == Some(true);
    let from_newer = older(now, by) == Some(true);
    let stale: Vec<String> = results.iter().filter(|r| r.stale).map(|r| r.bundle.title.clone()).collect();
    let mut notes = Vec::new();
    if opened.newer_format {
        notes.push("It was saved in a newer project format than this version writes, so it is open read-only: you can look, run analyses and export, but not save over it. Update PrismStatistics to change it.".to_string());
    } else if from_older {
        notes.push("When you save it, this version writes it in its own way. The file as it was is kept beside it as a backup (name.backup.pstat), so nothing is lost.".to_string());
    } else if from_newer {
        notes.push("It was saved by a newer version. This version reads it, but if you save it here, anything only the newer version knows is left out; the file as it was is kept beside it as a backup (name.backup.pstat).".to_string());
    }
    if !opened.unknown.is_empty() && !opened.newer_format {
        notes.push(format!("This version doesn't know {} part{} of the file, which saving here would leave out: {}.", opened.unknown.len(), if opened.unknown.len() == 1 { "" } else { "s" }, opened.unknown.join(", ")));
    }
    if !stale.is_empty() {
        notes.push(format!("{} result{} out of date here, because the method or its defaults changed between versions (the changelog says how); every result is kept, and Run again updates it: {}.", stale.len(), if stale.len() == 1 { " is" } else { "s are" }, stale.join("; ")));
    }
    // A file another program wrote (an OpenAssess results file, say) that this version reads whole has nothing to report.
    if notes.is_empty() {
        return None;
    }
    Some(json!({ "saved_by": by, "now": now, "newer_format": opened.newer_format, "read_only": opened.newer_format, "unknown": opened.unknown, "out_of_date": stale, "notes": notes }))
}

/// Takes back the case a cell edit added past the end, when the value typed couldn't be used.
fn drop_last_case(ds: &mut Dataset) {
    for col in ds.columns.iter_mut() {
        match col {
            Column::Numeric(v) => {
                v.pop();
            }
            Column::Text(v) => {
                v.pop();
            }
        }
    }
}

/// The other file of an append or merge: from a path, or from the bytes the app read (file_name + base64).
fn other_file(args: &Value) -> Result<(String, prism_engine::Dataset), String> {
    #[derive(Deserialize)]
    struct A {
        #[serde(default)]
        path: Option<String>,
        #[serde(default)]
        file_name: Option<String>,
        #[serde(default)]
        base64: Option<String>,
        #[serde(default)]
        sheet: Option<String>,
    }
    let a: A = parse(args.clone())?;
    let (name, bytes) = match (&a.path, &a.base64) {
        (Some(p), _) => (Path::new(p).file_name().and_then(|n| n.to_str()).unwrap_or("data").to_string(), std::fs::read(local_path(p)?).map_err(|e| format!("Could not read the file: {e}"))?),
        (None, Some(b)) => (a.file_name.clone().unwrap_or_else(|| "data".into()), base64::engine::general_purpose::STANDARD.decode(b.as_bytes()).map_err(|_| "The file could not be read.".to_string())?),
        _ => return Err("Choose the other data file.".into()),
    };
    let stem = Path::new(&name).file_stem().and_then(|s| s.to_str()).unwrap_or("Other").to_string();
    let (ds, _) = import::read_bytes(&name, &stem, &bytes, a.sheet.as_deref()).map_err(|e| e.to_string())?;
    Ok((name, ds))
}

/// What the history keeps of an append or merge: the options and the other file's name, not its bytes.
fn recorded_file_args(args: &Value, name: &str) -> Value {
    let mut a = args.clone();
    if let Some(o) = a.as_object_mut() {
        o.remove("base64");
        o.remove("path");
        o.insert("file_name".into(), json!(name));
    }
    a
}

#[derive(Deserialize)]
struct OpenTextArgs {
    name: String,
    text: String,
}

#[derive(Deserialize)]
struct RowsArgs {
    start: usize,
    count: usize,
}

#[derive(Deserialize, Serialize)]
struct VariableArgs {
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    measure: Option<Measure>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    value_labels: Option<Vec<ValueLabel>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    missing_values: Option<Vec<f64>>,
    /// "outcome", "predictor", ... or "" for none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    units: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    notes: Option<String>,
}

/// Why a Run again on R code was refused outside the window.
pub const R_CODE_WINDOW_ONLY: &str = "This result runs R code. R code runs only from the window, after you read it: use Run again there.";

impl Session {
    pub fn new() -> Self {
        Self::default()
    }

    /// Runs one command. Unknown commands and bad arguments come back as errors, never panics: a failure inside the
    /// engine (for example on a damaged project) becomes an error message, and the session keeps working.
    pub fn handle(&mut self, command: &str, args: Value) -> Result<Value, String> {
        let out = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.handle_command(command, args))) {
            Ok(r) => r,
            Err(_) => {
                self.nesting = 0;
                self.script_replace = None;
                Err(format!("\"{command}\" stopped on an internal error, so it did nothing more. Your data and output are still open; please report what you were doing."))
            }
        };
        if let Err(e) = &out {
            self.note_error(command, e);
        }
        out
    }

    fn handle_command(&mut self, command: &str, args: Value) -> Result<Value, String> {
        match command {
            "undo" | "redo" => {
                let label = self.step_back(command == "undo")?;
                Ok(json!({ "did": label, "dataset": self.summary()?, "state": self.state() }))
            }
            _ => self.with_undo(command, |s| s.dispatch(command, args)),
        }
    }

    fn dispatch(&mut self, command: &str, args: Value) -> Result<Value, String> {
        match command {
            "dictionary_beside" => {
                // Whether Prism Codebook's dictionary sits beside a CSV file. The window then opens the file by its path,
                // as the dictionary describes it, instead of showing the text import preview.
                let a: PathArgs = parse(args)?;
                let found = prism_engine::codebook::dictionary_path(&local_path(&a.path)?);
                Ok(json!({ "dictionary": found.as_ref().and_then(|p| p.file_name()).and_then(|n| n.to_str()) }))
            }
            "open_file" => {
                let a: PathArgs = parse(args)?;
                let bytes = std::fs::read(local_path(&a.path)?).map_err(|e| format!("Could not read the file: {e}"))?;
                let file_name = Path::new(&a.path).file_name().and_then(|n| n.to_str()).unwrap_or("data").to_string();
                // Prism Codebook writes its dictionary beside a clean CSV file; with it, the variables come in as described.
                let dictionary = match prism_engine::codebook::dictionary_path(Path::new(&a.path)) {
                    Some(p) => Some((p.file_name().and_then(|n| n.to_str()).unwrap_or("the dictionary").to_string(), std::fs::read(&p).map_err(|e| format!("Could not read the dictionary beside the file: {e}"))?)),
                    None => None,
                };
                let mut opened = self.open_data_full(&file_name, &bytes, a.sheet.as_deref(), a.options.as_ref(), dictionary.as_ref().map(|(n, b)| (n.as_str(), b.as_slice())))?;
                // A .sas7bdat file keeps its value labels in a catalog beside it: the same name, or formats.sas7bcat.
                if import::extension(&file_name).as_deref() == Some("sas7bdat") {
                    let path = Path::new(&a.path);
                    let found = [path.with_extension("sas7bcat"), path.with_file_name("formats.sas7bcat")].into_iter().find(|c| c.is_file());
                    let notes = match found {
                        Some(cat) => {
                            let name = cat.file_name().and_then(|n| n.to_str()).unwrap_or("the catalog").to_string();
                            match std::fs::read(&cat).map_err(|e| e.to_string()).and_then(|b| self.attach_sas_catalog(&name, &b)) {
                                Ok(n) => n,
                                Err(e) => vec![format!("{name} couldn't be read, so no value labels were attached: {e}")],
                            }
                        }
                        None => vec!["Value labels for a .sas7bdat file live in a separate format catalog (.sas7bcat). None was found next to this file; to add them, choose File › Import › Value labels from a format catalog (.sas7bcat).".into()],
                    };
                    if let Some(list) = opened["report"]["notes"].as_array_mut() {
                        list.extend(notes.into_iter().map(Value::String));
                    }
                    opened["dataset"] = self.summary()?;
                }
                Ok(opened)
            }
            "load_sas_catalog" => {
                #[derive(Deserialize)]
                struct A {
                    #[serde(default)]
                    path: Option<String>,
                    #[serde(default)]
                    file_name: Option<String>,
                    #[serde(default)]
                    base64: Option<String>,
                }
                let a: A = parse(args)?;
                let (name, bytes) = match (&a.path, &a.base64) {
                    (Some(p), _) => (Path::new(p).file_name().and_then(|n| n.to_str()).unwrap_or("the catalog").to_string(), std::fs::read(local_path(p)?).map_err(|e| format!("Could not read the catalog: {e}"))?),
                    (None, Some(b)) => (a.file_name.clone().unwrap_or_else(|| "the catalog".into()), base64::engine::general_purpose::STANDARD.decode(b.as_bytes()).map_err(|_| "The catalog could not be read.".to_string())?),
                    _ => return Err("Choose a .sas7bcat file.".into()),
                };
                let notes = self.attach_sas_catalog(&name, &bytes)?;
                Ok(json!({ "notes": notes, "dataset": self.summary()? }))
            }
            "data_health" => Ok(serde_json::to_value(prism_engine::health::check(&self.project()?.dataset)).map_err(|e| e.to_string())?),
            "health_fix" => {
                #[derive(Deserialize)]
                struct A {
                    fix: prism_engine::health::Fix,
                    #[serde(default)]
                    apply: bool,
                }
                let a: A = parse(args)?;
                let ds = &mut self.project_mut()?.dataset;
                let preview = prism_engine::health::fix(ds, &a.fix, a.apply).map_err(|e| e.to_string())?;
                if !a.apply {
                    return Ok(json!({ "preview": preview }));
                }
                self.record("health_fix", json!({ "fix": a.fix, "apply": true }))?;
                Ok(json!({ "preview": preview, "dataset": self.summary()? }))
            }
            "paste_cells" => {
                #[derive(Deserialize)]
                struct A {
                    row: usize,
                    name: String,
                    text: String,
                    #[serde(default)]
                    apply: bool,
                }
                let a: A = parse(args)?;
                let ds = &mut self.project_mut()?.dataset;
                let plan = prism_engine::health::paste(ds, a.row, &a.name, &a.text, a.apply).map_err(|e| e.to_string())?;
                if !a.apply {
                    return Ok(json!({ "plan": plan }));
                }
                // The cells changed are kept too, so the R export can repeat them.
                let cells: Vec<Value> = plan.changes.iter().filter(|c| c.problem.is_none()).map(|c| json!([c.row, c.name, c.new])).collect();
                self.record("paste_cells", json!({ "row": a.row, "name": a.name, "text": a.text, "apply": true, "cells": cells, "new_cases": plan.new_cases }))?;
                Ok(json!({ "plan": plan, "dataset": self.summary()? }))
            }
            "inspect_file" => {
                // Reads another file (for append or merge) without opening it: its variables and size.
                let (name, other) = other_file(&args)?;
                let vars: Vec<Value> = other.variables.iter().zip(&other.columns).map(|(v, c)| json!({ "name": v.name, "label": v.label, "type": if matches!(c, Column::Numeric(_)) { "numeric" } else { "text" } })).collect();
                Ok(json!({ "file_name": name, "rows": other.n_rows(), "variables": vars }))
            }
            "append_cases" => {
                #[derive(Deserialize)]
                struct A {
                    #[serde(default)]
                    source: Option<String>,
                }
                let a: A = parse(args.clone())?;
                let (name, other) = other_file(&args)?;
                let ds = &mut self.project_mut()?.dataset;
                let r = prism_engine::reshape::append(ds, &other, a.source.as_deref().map(str::trim).filter(|s| !s.is_empty())).map_err(|e| e.to_string())?;
                self.record("append_cases", recorded_file_args(&args, &name))?;
                Ok(json!({ "report": r, "dataset": self.summary()? }))
            }
            "merge_preview" => {
                // Data › Merge Files › Add Variables, before merging: matched, unmatched and repeated IDs (INT-01–03).
                #[derive(Deserialize)]
                struct A {
                    keys: Vec<String>,
                }
                let a: A = parse(args.clone())?;
                let (_, other) = other_file(&args)?;
                let p = prism_engine::reshape::merge_preview(&self.project()?.dataset, &other, &a.keys).map_err(|e| e.to_string())?;
                serde_json::to_value(p).map_err(|e| e.to_string())
            }
            "merge_variables" => {
                #[derive(Deserialize)]
                struct A {
                    keys: Vec<String>,
                    #[serde(default)]
                    join: prism_engine::reshape::Join,
                }
                let a: A = parse(args.clone())?;
                let (name, other) = other_file(&args)?;
                let ds = &mut self.project_mut()?.dataset;
                let r = prism_engine::reshape::merge(ds, &other, &a.keys, a.join).map_err(|e| e.to_string())?;
                self.record("merge_variables", recorded_file_args(&args, &name))?;
                Ok(json!({ "report": r, "dataset": self.summary()? }))
            }
            "aggregate" => {
                let a: prism_engine::reshape::AggregateSpec = parse(args.clone())?;
                let ds = &mut self.project_mut()?.dataset;
                let r = prism_engine::reshape::aggregate(ds, &a).map_err(|e| e.to_string())?;
                self.record("aggregate", args)?;
                Ok(json!({ "report": r, "dataset": self.summary()? }))
            }
            "restructure_long" => {
                let a: prism_engine::reshape::LongSpec = parse(args.clone())?;
                let ds = &mut self.project_mut()?.dataset;
                let r = prism_engine::reshape::to_long(ds, &a).map_err(|e| e.to_string())?;
                self.record("restructure_long", args)?;
                Ok(json!({ "report": r, "dataset": self.summary()? }))
            }
            "restructure_wide" => {
                let a: prism_engine::reshape::WideSpec = parse(args.clone())?;
                let ds = &mut self.project_mut()?.dataset;
                let r = prism_engine::reshape::to_wide(ds, &a).map_err(|e| e.to_string())?;
                self.record("restructure_wide", args)?;
                Ok(json!({ "report": r, "dataset": self.summary()? }))
            }
            "open_bytes" => {
                let a: BytesArgs = parse(args)?;
                let bytes = base64::engine::general_purpose::STANDARD.decode(a.base64.as_bytes()).map_err(|_| "The file could not be read.".to_string())?;
                self.open_data_with(&a.file_name, &bytes, a.sheet.as_deref(), a.options.as_ref())
            }
            "preview_text" => {
                // The import preview (SCR02): a text file's first lines and how they will be read, before it is opened.
                #[derive(Deserialize)]
                struct A {
                    file_name: String,
                    #[serde(default)]
                    base64: Option<String>,
                    #[serde(default)]
                    path: Option<String>,
                    #[serde(default)]
                    text: Option<String>,
                    #[serde(default)]
                    options: import::TextOptions,
                }
                let a: A = parse(args)?;
                let bytes = match (&a.text, &a.base64, &a.path) {
                    (Some(t), _, _) => t.as_bytes().to_vec(),
                    (None, Some(b), _) => base64::engine::general_purpose::STANDARD.decode(b.as_bytes()).map_err(|_| "The file could not be read.".to_string())?,
                    (None, None, Some(p)) => std::fs::read(local_path(p)?).map_err(|e| format!("Could not read the file: {e}"))?,
                    _ => return Err("Choose a file to preview.".into()),
                };
                if !import::is_text(&a.file_name) {
                    return Err("Only text files (.csv, .tsv, .txt) have reading options to preview.".into());
                }
                serde_json::to_value(import::preview_text(&a.file_name, &bytes, &a.options).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
            }
            "create_design" => {
                // Builds an experimental design, opens it as the data (replacing what is open) and records the design.
                let spec: doe::Spec = parse(args.clone())?;
                let d = doe::build(&spec).map_err(|e| e.to_string())?;
                let text = doe::csv(&spec, &d);
                let name = match spec.kind {
                    doe::Kind::Full => "Full factorial design.csv",
                    doe::Kind::Fractional => "Fractional factorial design.csv",
                    doe::Kind::Ccd => "Central composite design.csv",
                    doe::Kind::Bbd => "Box-Behnken design.csv",
                    doe::Kind::Pb => "Plackett-Burman design.csv",
                    doe::Kind::Lattice | doe::Kind::Centroid => "Mixture design.csv",
                    doe::Kind::Optimal => "Optimal design.csv",
                    doe::Kind::Vertices => "Mixture design.csv",
                };
                let mut reply = self.open_data(name, text.as_bytes(), None)?;
                let outputs = self.handle("doe_design", args)?;
                reply["outputs"] = outputs;
                reply["state"] = self.state();
                Ok(reply)
            }
            "open_text" => {
                let a: OpenTextArgs = parse(args)?;
                self.open_data(&a.name, a.text.as_bytes(), None)
            }
            "impute_missing" => {
                // Data › Impute Missing Values: the completed datasets kept, one under another as R's
                // mice::complete(action = "long", include = TRUE), opened as new data (DAT-12).
                #[derive(Deserialize)]
                struct A {
                    variables: Vec<String>,
                    #[serde(default)]
                    method: prism_engine::analysis::mi_pool::Method,
                    #[serde(default = "twenty")]
                    imputations: usize,
                    #[serde(default = "ten")]
                    iterations: usize,
                    #[serde(default)]
                    seed: Option<u64>,
                }
                fn twenty() -> usize {
                    20
                }
                fn ten() -> usize {
                    10
                }
                let a: A = parse(args)?;
                if a.variables.len() < 2 {
                    return Err("Choose at least two variables: each is imputed from the others.".into());
                }
                let seed = a.seed.unwrap_or_else(new_seed);
                let p = self.project()?;
                let from = p.dataset.name.clone();
                let done = prism_engine::analysis::mi_pool::completed(&p.dataset, &a.variables, a.imputations, a.iterations, a.method, seed).map_err(|e| e.to_string())?;
                let mut ds = prism_engine::analysis::mi_pool::stacked(&done, &format!("{from} (imputed)")).map_err(|e| e.to_string())?;
                // The variables keep their labels, measures and value labels.
                for v in ds.variables.iter_mut().skip(2) {
                    if let Ok(old) = p.dataset.variable(&v.name) {
                        v.label = old.label.clone();
                        v.measure = old.measure;
                        v.value_labels = old.value_labels.clone();
                    }
                }
                let n = done.rows.len();
                let mut project = Project::new(ds, None);
                project.operations.push(Operation { before: None, seq: 1, command: "impute_missing".into(), args: json!({ "from": from, "variables": a.variables, "method": a.method, "imputations": a.imputations, "iterations": a.iterations, "seed": seed, "random": prism_engine::random::recorded(seed) }) });
                self.project = Some(project);
                self.path = None;
                self.changed();
                Ok(json!({ "dataset": self.summary()?, "state": self.state(), "cases": n, "imputations": a.imputations, "seed": seed }))
            }
            "new_dataset" => {
                // File › New Dataset: no variables and no cases, for typing data in (FAM-01, DAT-04).
                #[derive(Deserialize)]
                struct A {
                    #[serde(default)]
                    name: Option<String>,
                }
                let a: A = parse(args)?;
                let name = a.name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).unwrap_or_else(|| "Untitled".into());
                let mut p = Project::new(Dataset::new(name.clone()), None);
                p.operations.push(Operation { before: None, seq: 1, command: "new_dataset".into(), args: json!({ "name": name }) });
                self.project = Some(p);
                self.path = None;
                self.changed();
                Ok(json!({ "dataset": self.summary()?, "state": self.state() }))
            }
            "paste_dataset" => {
                // File › New Dataset from Clipboard: text copied from a spreadsheet (tab-separated) or a text file. The
                // first line holds the names, as in a file.
                #[derive(Deserialize)]
                struct A {
                    text: String,
                    #[serde(default)]
                    options: Option<import::TextOptions>,
                }
                let a: A = parse(args)?;
                if a.text.trim().is_empty() {
                    return Err("There is nothing to paste. Copy the cells, names in the first row, then try again.".into());
                }
                let first = a.text.lines().next().unwrap_or_default();
                let name = if first.contains('\t') { "Pasted data.tsv" } else { "Pasted data.csv" };
                let mut reply = self.open_data_with(name, a.text.as_bytes(), None, a.options.as_ref())?;
                let p = self.project_mut()?;
                p.dataset.name = "Pasted data".into();
                if let Some(op) = p.operations.first_mut() {
                    op.args["pasted"] = json!(true);
                }
                let note = "Pasted from the clipboard; there is no file to open again. File › Export › Data keeps a copy.".to_string();
                if let Some(src) = p.source.as_mut() {
                    src.report.notes.push(note.clone());
                }
                if let Some(list) = reply["report"]["notes"].as_array_mut() {
                    list.push(json!(note));
                }
                reply["dataset"] = self.summary()?;
                reply["state"] = self.state();
                Ok(reply)
            }
            "add_variable" => {
                // A new, empty variable in Data View or Variable View (manual entry).
                #[derive(Deserialize)]
                struct A {
                    name: String,
                    #[serde(default)]
                    text: bool,
                    #[serde(default)]
                    label: Option<String>,
                    #[serde(default)]
                    measure: Option<Measure>,
                }
                let a: A = parse(args.clone())?;
                let name = a.name.trim().to_string();
                let ds = &mut self.project_mut()?.dataset;
                let n = ds.n_rows();
                let column = if a.text { Column::Text(vec![None; n]) } else { Column::Numeric(vec![None; n]) };
                ds.add_variable(&name, column).map_err(|e| match e {
                    prism_engine::Error::InvalidName(_) => format!("\"{name}\" can't be a variable name. Start with a letter, then use letters, digits and _ only (at most 64)."),
                    prism_engine::Error::DuplicateVariable(_) => format!("There is already a variable named {name}."),
                    other => other.to_string(),
                })?;
                let v = ds.variable_mut(&name).map_err(|e| e.to_string())?;
                if let Some(l) = &a.label {
                    v.label = l.trim().to_string();
                }
                v.measure = a.measure.unwrap_or(if a.text { Measure::Nominal } else { Measure::Scale });
                self.record("add_variable", json!({ "name": name, "text": a.text, "label": a.label, "measure": a.measure }))?;
                self.summary()
            }
            // `open_google_sheet` is the name scripts written before 2026-11-30 use.
            "open_shared_sheet" | "open_google_sheet" => {
                #[derive(Deserialize)]
                struct A {
                    url: String,
                    #[serde(default)]
                    sheet: Option<String>,
                }
                let a: A = parse(args)?;
                // The download is kept until a sheet is chosen, so a workbook with several tabs is fetched once.
                let (name, bytes) = match self.shared_sheet.take().filter(|(u, _, _)| *u == a.url) {
                    Some((_, n, b)) => (n, b),
                    None => shared_sheet::download(&a.url)?,
                };
                let reply = self.open_data(&name, &bytes, a.sheet.as_deref())?;
                if reply.get("choose_sheet").is_some() {
                    self.shared_sheet = Some((a.url, name, bytes));
                    return Ok(reply);
                }
                let p = self.project_mut()?;
                if let Some(op) = p.operations.first_mut() {
                    op.args["shared_sheet"] = json!(a.url.trim());
                }
                if let Some(src) = p.source.as_mut() {
                    src.report.notes.push("Downloaded from a shared spreadsheet link. Later changes to the sheet don't appear here; open the link again to get them.".into());
                }
                Ok(json!({ "report": p.source.as_ref().map(|s| &s.report), "dataset": self.summary()?, "state": self.state() }))
            }
            "project_state" => Ok(self.state()),
            "support_bundle" => {
                #[derive(Deserialize)]
                struct A {
                    #[serde(default)]
                    parts: Vec<String>,
                    #[serde(default)]
                    settings: Value,
                    /// Where to write it; without one the text comes back for the window to show or download.
                    #[serde(default)]
                    path: Option<String>,
                }
                let a: A = parse(args)?;
                let b = self.support_bundle(&a.parts, &a.settings);
                if let Some(path) = a.path {
                    let target = local_path(&path)?;
                    self.may_write(&target)?;
                    project::write_atomic(&target, b["text"].as_str().unwrap_or_default().as_bytes()).map_err(|e| format!("Could not save {path}: {e}"))?;
                    return Ok(json!({ "path": path }));
                }
                Ok(b)
            }
            "estimate_job" => {
                // Before a costly analysis (PERF-02): the memory it may need beside what is free.
                #[derive(Deserialize)]
                struct A {
                    command: String,
                    #[serde(default)]
                    args: Value,
                }
                let a: A = parse(args)?;
                Ok(memory::check(&self.project()?.dataset, &a.command, &a.args))
            }
            "storage" | "clear_storage" => self.storage_command(command, args),
            "autosave" | "clear_recovery" | "recovery_list" | "recover" | "discard_recovery" => self.recovery_command(command, args),
            c if recovery::job_command(c, &args).is_some() => recovery::job_command(c, &args).unwrap_or(Ok(Value::Null)),
            "save_project" => {
                #[derive(Deserialize)]
                struct A {
                    #[serde(default)]
                    path: Option<String>,
                }
                let a: A = parse(args)?;
                if self.project.is_none() {
                    return Err("There is nothing to save yet. Open a data file first.".into());
                }
                let mut path = match a.path {
                    Some(p) => local_path(&p)?,
                    None => self.path.clone().ok_or("Choose where to save the project.")?,
                };
                if import::extension(&path.to_string_lossy()).as_deref() != Some(project::EXTENSION) {
                    let mut s = path.into_os_string();
                    s.push(format!(".{}", project::EXTENSION));
                    path = PathBuf::from(s);
                }
                if self.path.as_ref() != Some(&path) {
                    self.may_write(&path)?;
                }
                if self.review.as_ref().is_some_and(|r| same_file(r, &path)) {
                    return Err("This is the submitted project, opened for review: save the review copy under another name, so the submitted file stays as it was.".into());
                }
                if let Some(by) = &self.read_only {
                    return Err(format!("This project was saved by {} in a newer project format, so it is open read-only: saving it here would lose what this version can't read. Export what you need, or update PrismStatistics to change it.", if by.is_empty() { "a newer version".to_string() } else { format!("PrismStatistics {by}") }));
                }
                project::save(&path, &self.to_save()?).map_err(|e| e.to_string())?;
                self.path = Some(path);
                self.dirty = false;
                self.clear_own_recovery();
                Ok(self.state())
            }
            "open_project" => {
                let a: PathArgs = parse(args)?;
                let (p, opened) = project::load_any(&local_path(&a.path)?).map_err(|e| e.to_string())?;
                // A newer project format is refused, as PSTAT-1 says (rule P2), naming the version that saved it.
                if opened.newer_format {
                    return Err(project::newer_message(Some(&opened.saved_by)));
                }
                self.project = Some(p);
                self.path = Some(PathBuf::from(a.path));
                self.dirty = false;
                self.read_only = opened.newer_format.then(|| opened.saved_by.clone());
                self.clear_own_recovery();
                let offer = self.project.as_ref().and_then(project::profile_suggestions);
                let results = self.outputs();
                let migration = migration_report(&opened, &results);
                let mut reply = json!({ "state": self.state(), "dataset": self.summary()?, "results": results });
                if let Some(m) = migration {
                    reply["migration"] = m;
                }
                if let Some((about, suggestions)) = offer {
                    reply["profile"] = json!({ "about": about, "suggestions": suggestions });
                }
                Ok(reply)
            }
            "dataset" => self.summary(),
            "rows" => {
                let a: RowsArgs = parse(args)?;
                self.rows(a.start, a.count)
            }
            "examples" => Ok(examples::list()),
            "open_example" => {
                #[derive(Deserialize)]
                struct A {
                    id: String,
                    #[serde(default)]
                    blank: bool,
                }
                let a: A = parse(args)?;
                self.open_example(&a.id, a.blank)
            }
            "find" => {
                #[derive(Deserialize)]
                struct A {
                    text: String,
                    #[serde(default)]
                    variable: Option<String>,
                    #[serde(default)]
                    whole: bool,
                    #[serde(default)]
                    labels: bool,
                }
                let a: A = parse(args)?;
                self.find(&a.text, a.variable.as_deref(), a.whole, a.labels)
            }
            "replace_values" => {
                // Edit › Replace (SCR03): a preview of every cell Replace All would change, then the change itself,
                // recorded with the cells so the R script repeats it.
                #[derive(Deserialize)]
                struct A {
                    text: String,
                    with: String,
                    #[serde(default)]
                    variable: Option<String>,
                    #[serde(default)]
                    whole: bool,
                    /// One cell only (Replace, as opposed to Replace All).
                    #[serde(default)]
                    only: Option<(usize, String)>,
                    #[serde(default)]
                    apply: bool,
                }
                let a: A = parse(args)?;
                let plan = self.replace_plan(&a.text, &a.with, a.variable.as_deref(), a.whole, a.only.as_ref())?;
                if !a.apply {
                    return Ok(plan);
                }
                let changes = plan["changes"].as_array().cloned().unwrap_or_default();
                if changes.is_empty() {
                    return Err(if plan["problems"].as_array().is_some_and(|p| !p.is_empty()) { "No cell can take the new value; see the list.".into() } else { "Nothing matches, so nothing was replaced.".into() });
                }
                let ds = &mut self.project_mut()?.dataset;
                let mut cells = Vec::new();
                for ch in &changes {
                    let (row, name) = (ch["row"].as_u64().unwrap_or(0) as usize, ch["name"].as_str().unwrap_or(""));
                    let i = ds.find(name).ok_or("A variable changed while replacing.")?;
                    let kind = ds.variables[i].date;
                    let new = ch["new"].as_str().filter(|s| !s.is_empty());
                    match &mut ds.columns[i] {
                        Column::Numeric(v) => v[row] = new.map(|t| kind.map_or_else(|| t.parse::<f64>().map_err(|e| e.to_string()), |k| prism_engine::dates::read(k, t, name))).transpose()?,
                        Column::Text(v) => v[row] = new.map(str::to_string),
                    }
                    cells.push(json!([row, name, new]));
                }
                let n = cells.len();
                self.record("replace_values", json!({ "text": a.text, "with": a.with, "variable": a.variable, "whole": a.whole, "only": a.only, "apply": true, "cells": cells }))?;
                Ok(json!({ "replaced": n, "dataset": self.summary()? }))
            }
            "update_variable" => {
                let a: VariableArgs = parse(args)?;
                let record = serde_json::to_value(&a).map_err(|e| e.to_string())?;
                let ds = &mut self.project_mut()?.dataset;
                let v = ds.variable_mut(&a.name).map_err(|e| e.to_string())?;
                if let Some(l) = a.label {
                    v.label = l;
                }
                if let Some(m) = a.measure {
                    v.measure = m;
                }
                if let Some(vl) = a.value_labels {
                    v.value_labels = vl;
                }
                if let Some(mv) = a.missing_values {
                    v.missing_values = mv;
                }
                if let Some(r) = a.role.as_deref() {
                    v.role = match r.trim() {
                        "" => None,
                        w => Some(prism_engine::model::Role::from_word(w).ok_or_else(|| format!("\"{w}\" isn't a role. Choose outcome, predictor, factor, id, weight, cluster, time or unused."))?),
                    };
                }
                if let Some(u) = a.units {
                    v.units = u.trim().to_string();
                }
                if let Some(n) = a.notes {
                    v.notes = n.trim().to_string();
                }
                self.record("update_variable", record)?;
                self.summary()
            }
            "rename_variable" | "delete_variables" | "delete_cases" | "change_type" => {
                // Variable View and Data View edits (PS-10). A variable that Select, Split or Weight Cases uses can't be
                // renamed or deleted until that setting changes, so the setting never points at nothing.
                #[derive(Deserialize)]
                struct A {
                    #[serde(default)]
                    name: String,
                    #[serde(default)]
                    to: String,
                    #[serde(default)]
                    names: Vec<String>,
                    #[serde(default)]
                    rows: Vec<usize>,
                    #[serde(default)]
                    value_type: Option<prism_engine::data_ops::ValueType>,
                }
                use prism_engine::data_ops as ops;
                let a: A = parse(args.clone())?;
                let settings = self.project()?.data_settings.clone();
                let in_use = |n: &str| -> Option<&'static str> {
                    if settings.filter.as_deref().is_some_and(|f| ops::formula_names(f, n)) {
                        Some("Select Cases")
                    } else if settings.split.as_deref().is_some_and(|x| x.eq_ignore_ascii_case(n)) {
                        Some("Split File")
                    } else if settings.weight.as_deref().is_some_and(|x| x.eq_ignore_ascii_case(n)) {
                        Some("Weight Cases")
                    } else {
                        None
                    }
                };
                let names: Vec<String> = match command {
                    "rename_variable" | "change_type" => vec![a.name.clone()],
                    "delete_variables" => a.names.clone(),
                    _ => Vec::new(),
                };
                for n in &names {
                    if let Some(w) = in_use(n) {
                        return Err(format!("{n} is used by {w}. Change that setting first (Data › {w})."));
                    }
                }
                let ds = &mut self.project_mut()?.dataset;
                let report = match command {
                    "rename_variable" => ops::rename_variable(ds, &a.name, &a.to).map(|_| json!(null)),
                    "delete_variables" => ops::delete_variables(ds, &a.names).map(|_| json!(null)),
                    "delete_cases" => ops::delete_cases(ds, &a.rows).map(|n| json!({ "deleted": n })),
                    _ => {
                        let to = a.value_type.ok_or("Choose numeric or text.")?;
                        ops::change_type(ds, &a.name, to).map(|r| serde_json::to_value(r).unwrap_or_default())
                    }
                }
                .map_err(|e| e.to_string())?;
                self.record(command, args)?;
                Ok(json!({ "report": report, "dataset": self.summary()? }))
            }
            "set_cell" => {
                // Data View editing (only with the browse-only switch off). Recorded like every other change, so results
                // that used the old value are marked out of date.
                #[derive(Deserialize)]
                struct A {
                    row: usize,
                    name: String,
                    #[serde(default)]
                    value: Option<String>,
                }
                let a: A = parse(args)?;
                let ds = &mut self.project_mut()?.dataset;
                let i = ds.find(&a.name).ok_or_else(|| format!("There is no variable named {}.", a.name))?;
                let n = ds.n_rows();
                // Typing in the row after the last case adds a case (manual entry).
                if a.row > n || (a.row == n && a.value.as_deref().is_none_or(|t| t.trim().is_empty())) {
                    return Err(format!("There is no case {} (the data have {n}).", a.row + 1));
                }
                let added = a.row == n;
                if added {
                    for col in ds.columns.iter_mut() {
                        match col {
                            Column::Numeric(v) => v.push(None),
                            Column::Text(v) => v.push(None),
                        }
                    }
                }
                let text = a.value.as_deref().map(str::trim).filter(|t| !t.is_empty());
                let kind = ds.variables[i].date;
                let old = match &mut ds.columns[i] {
                    Column::Numeric(v) if kind.is_some() => {
                        let kind = kind.expect("a date");
                        let new = match text.map(|t| prism_engine::dates::read(kind, t, &a.name)).transpose() {
                            Ok(x) => x,
                            Err(e) => {
                                if added {
                                    drop_last_case(ds);
                                }
                                return Err(e);
                            }
                        };
                        let old = v[a.row].map_or(Value::Null, |x| json!(prism_engine::dates::format(kind, x)));
                        v[a.row] = new;
                        old
                    }
                    Column::Numeric(v) => {
                        let new = match text {
                            None => None,
                            Some(t) => match t.parse::<f64>().ok().filter(|x| x.is_finite()) {
                                Some(x) => Some(x),
                                None => {
                                    if added {
                                        drop_last_case(ds);
                                    }
                                    return Err(format!("\"{t}\" is not a number, and {} is a numeric variable. Leave the cell empty for a missing value.", a.name));
                                }
                            },
                        };
                        let old = v[a.row].map_or(Value::Null, |x| json!(x));
                        v[a.row] = new;
                        old
                    }
                    Column::Text(v) => {
                        let old = v[a.row].clone().map_or(Value::Null, Value::String);
                        v[a.row] = text.map(str::to_string);
                        old
                    }
                };
                let mut rec = json!({ "row": a.row, "name": a.name, "value": text, "old": old });
                if added {
                    rec["new_case"] = json!(true);
                }
                self.record("set_cell", rec)?;
                self.rows(a.row, 1)
            }
            "sem_diagram" => {
                // The diagram of a model text, laid out around any positions given (the diagram editor).
                #[derive(Deserialize)]
                struct A {
                    model: String,
                    #[serde(default)]
                    layout: std::collections::BTreeMap<String, [f64; 2]>,
                }
                let a: A = parse(args)?;
                let mut d = prism_engine::analysis::sem::diagram::structure(&a.model).map_err(|e| e.to_string())?;
                prism_engine::analysis::sem::diagram::layout(&mut d, &a.layout);
                serde_json::to_value(d).map_err(|e| e.to_string())
            }
            "group_codes" => {
                #[derive(Deserialize)]
                struct A {
                    name: String,
                    /// The dialog's other variables: a case counts only when they have values too.
                    #[serde(default)]
                    with: Vec<String>,
                }
                let a: A = parse(args)?;
                self.group_codes(&a.name, &a.with)
            }
            // The ratings of an agreement analysis as Prism Reliability reads them; nothing is added to the output.
            "reliability_data" => {
                #[derive(Deserialize)]
                struct A {
                    command: String,
                    args: Value,
                }
                let a: A = parse(args)?;
                let p = self.project()?;
                teach::check_allowed(p, &a.command)?;
                raters::request(&p.dataset, &p.data_settings, &a.command, &a.args)
            }
            c if ANALYSES.contains(&c) => {
                if planning(c) && self.project.is_none() {
                    // Planning needs no data: results go into a project with an empty dataset until data are opened.
                    self.project = Some(Project::new(Dataset::new("Untitled"), None));
                }
                let mut args = args;
                let settings = self.project()?.data_settings.clone();
                teach::check_allowed(self.project()?, c)?;
                if !planning(c) && !settings.is_empty() && args.get("data").is_none() {
                    if let Some(o) = args.as_object_mut() {
                        o.insert("data".into(), serde_json::to_value(&settings).map_err(|e| e.to_string())?);
                    }
                }
                // A joint display names the PrismQDA project its themes came from, when this project is a case table
                // that carries its part; recorded with the settings, so a rerun names the same project.
                if c == "joint_display" && args.get("source").is_none_or(Value::is_null) {
                    if let (Some(part), Some(o)) = (self.project()?.part_json().filter(|_| self.project().is_ok_and(|p| p.profile.as_deref() == Some(project::PROFILE_CASE_TABLE))), args.as_object_mut()) {
                        let pr = &part["project"];
                        if let (Some(name), Some(id)) = (pr["name"].as_str(), pr["id"].as_str()) {
                            o.insert("source".into(), json!({ "name": name, "id": id, "exported": part["exported"], "codebook_version": part["codebook_version"], "sub_codes_counted": part["sub_codes_counted"] }));
                        }
                    }
                }
                let started = std::time::Instant::now();
                let made = run_job(&self.project()?.dataset, c, &args)?;
                let took = started.elapsed().as_secs_f64();
                let seq = self.record(c, args)?;
                let p = self.project_mut()?;
                let version = prism_engine::versions::current(p);
                let mut ids = Vec::new();
                for (bundle, paragraph) in made {
                    let id = p.results.iter().map(|r| r.id).max().unwrap_or(0) + 1;
                    p.results.push(StoredResult { id, operation: seq, bundle, paragraph, ai: None, checked: None, data: Some(version.clone()) });
                    ids.push(id);
                }
                self.just_made(&ids, took);
                Ok(json!(self.outputs().into_iter().filter(|o| ids.contains(&o.id)).collect::<Vec<_>>()))
            }
            "rerun" => {
                #[derive(Deserialize)]
                struct A {
                    id: u32,
                    /// The window sets this after showing the user the R code and their confirming it.
                    #[serde(default)]
                    r_code_confirmed: bool,
                }
                let a: A = parse(args)?;
                self.rerun(a.id, a.r_code_confirmed)?;
                Ok(json!(self.outputs()))
            }
            // A result's Settings… then Run: the new results take the old ones' place.
            "replace_results" => {
                #[derive(Deserialize)]
                struct A {
                    old: u32,
                    new: Vec<u32>,
                }
                let a: A = parse(args)?;
                self.replace_results(a.old, &a.new)?;
                Ok(json!(self.outputs()))
            }
            // The R code a result runs, so the window can show it before Run again; null for any other analysis.
            "rerun_r_code" => {
                #[derive(Deserialize)]
                struct A {
                    id: u32,
                }
                let a: A = parse(args)?;
                let p = self.project()?;
                let r = p.results.iter().find(|r| r.id == a.id).ok_or("That result is no longer in the output.")?;
                let op = p.operations.iter().find(|o| o.seq == r.operation).ok_or("The settings for this result are missing.")?;
                Ok(if op.command == "r_run" { json!({ "code": op.args["code"].as_str().unwrap_or(""), "title": op.args["title"].as_str().unwrap_or("") }) } else { Value::Null })
            }
            "duplicate_result" => {
                #[derive(Deserialize)]
                struct A {
                    id: u32,
                }
                let a: A = parse(args)?;
                self.duplicate_result(a.id)
            }
            "compare_results" => {
                #[derive(Deserialize)]
                struct A {
                    a: u32,
                    #[serde(default)]
                    b: Option<u32>,
                }
                let a: A = parse(args)?;
                self.compare_results(a.a, a.b)
            }
            "participants" => {
                #[derive(Deserialize)]
                struct A {
                    ids: Vec<u32>,
                }
                let a: A = parse(args)?;
                let p = self.project()?;
                let chosen: Vec<&StoredResult> = p.results.iter().filter(|r| a.ids.contains(&r.id)).collect();
                let freqs: Vec<&ResultBundle> = chosen.iter().filter(|r| r.bundle.method_id == frequencies::METHOD_ID).map(|r| &r.bundle).collect();
                let desc = chosen.iter().rev().find(|r| r.bundle.method_id == descriptives::METHOD_ID).map(|r| &r.bundle);
                let text = apa::participants_paragraph(&freqs, desc).ok_or("Choose at least one Frequencies or Descriptives result.")?;
                Ok(json!({ "paragraph": text }))
            }
            "export" => {
                #[derive(Deserialize)]
                struct A {
                    format: String,
                    #[serde(default)]
                    path: Option<String>,
                    #[serde(default)]
                    ids: Option<Vec<u32>>,
                    /// Use the Report Builder's layout.
                    #[serde(default)]
                    report: bool,
                    /// The process record, with its results in place.
                    #[serde(default)]
                    record: bool,
                    /// Export even with critical check failures, labeled an incomplete diagnostic report (OUT-05).
                    #[serde(default)]
                    incomplete: bool,
                }
                let a: A = parse(args)?;
                if a.record {
                    return self.export_record(&a.format, a.path.as_deref());
                }
                if a.format != "r" {
                    let check = self.export_check(a.report, a.ids.as_deref());
                    let critical = check["critical"].as_array().map(Vec::len).unwrap_or(0);
                    if critical > 0 && !a.incomplete {
                        let first: Vec<String> = check["critical"].as_array().into_iter().flatten().take(3).filter_map(|c| c["text"].as_str().map(str::to_string)).collect();
                        return Err(format!("{critical} check{} must be fixed before a final export: {}{} Fix {}, or export it labeled as an incomplete diagnostic report.", if critical == 1 { "" } else { "s" }, first.join(" "), if critical > 3 { " …" } else { "" }, if critical == 1 { "it" } else { "them" }));
                    }
                    if critical > 0 {
                        self.incomplete_export = true;
                    }
                }
                let out = self.export(&a.format, a.path.as_deref(), a.ids.as_deref(), a.report);
                self.incomplete_export = false;
                out
            }
            "record_get" | "record_add" | "record_edit" | "record_delete" | "record_settings" | "reproduce" => self.record_command(command, args),
            "reproduction_package" => self.reproduction_package(args),
            "advisories_load" | "advisories_get" => self.advisories_command(command, args),
            "brush" | "selection_get" | "selection_clear" => self.linked_command(command, args),
            "r_status" | "r_run" => self.r_command(command, args),
            "extensions_list" | "extension_install" | "extension_remove" | "extension_run" => self.extension_command(command, args),
            "disclosure_set" => {
                // Small-cell suppression and leaving out case-level content, for every export from now on (SEC-02). A
                // setting of the project's record, not a change to the data.
                let d: prism_engine::disclosure::Disclosure = parse(args)?;
                if d.min_count.is_some_and(|k| k > 100) {
                    return Err("Use a threshold from 2 to 100.".into());
                }
                self.record("disclosure", serde_json::to_value(&d).map_err(|e| e.to_string())?)?;
                Ok(json!({ "disclosure": self.disclosure(), "contents": self.export_contents(false, None)? }))
            }
            "export_contents" => {
                #[derive(Deserialize)]
                struct A {
                    #[serde(default)]
                    report: bool,
                    #[serde(default)]
                    ids: Option<Vec<u32>>,
                }
                let a: A = parse(args)?;
                Ok(json!({ "disclosure": self.disclosure(), "contents": self.export_contents(a.report, a.ids.as_deref())? }))
            }
            "plan_set" | "plan_get" | "family_save" | "families" | "p_values" | "remedies" | "sensitivity" => self.guide_command(command, args),
            "assignment_set" | "assignment_get" | "assignment_answer" | "practice_data" => self.teach_command(command, args),
            "open_for_review" => {
                // An instructor's copy of a submitted project: the same project, but saving asks for a new file, so the
                // submitted one is never changed.
                let a: PathArgs = parse(args)?;
                let path = local_path(&a.path)?;
                let p = project::load(&path).map_err(|e| e.to_string())?;
                self.project = Some(p);
                self.path = None;
                self.dirty = false;
                self.review = Some(path);
                Ok(json!({ "state": self.state(), "dataset": self.summary()?, "results": self.outputs(), "record": self.record_view()? }))
            }
            "export_data" => {
                // The dataset itself, as CSV (codes, or value labels) or .sav/.zsav, with its codebook where the format
                // holds one (development list item 8).
                #[derive(Deserialize)]
                struct A {
                    format: String,
                    #[serde(default)]
                    path: Option<String>,
                }
                let a: A = parse(args)?;
                let ds = &self.project()?.dataset;
                let to = match a.format.as_str() {
                    "pstat" => return Err("Save the project with File › Save.".into()),
                    f => prism_engine::convert::target(f).map_err(|e| e.to_string())?,
                };
                let written = prism_engine::convert::write(ds, None, to).map_err(|e| e.to_string())?;
                let (bytes, ext, notes) = (written.bytes, written.ext, written.notes);
                let stem: String = ds.name.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' { c } else { ' ' }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
                let file_name = format!("{}.{ext}", if stem.is_empty() { "data" } else { &stem });
                let (rows, vars) = (ds.n_rows(), ds.variables.len());
                match a.path {
                    Some(path) => {
                        let target = local_path(&path)?;
                        self.may_write(&target)?;
                        project::write_atomic(&target, &bytes).map_err(|e| format!("Could not save {path}: {e}"))?;
                        Ok(json!({ "path": path, "rows": rows, "variables": vars, "notes": notes }))
                    }
                    None => Ok(json!({ "file_name": file_name, "base64": base64::engine::general_purpose::STANDARD.encode(&bytes), "rows": rows, "variables": vars, "notes": notes })),
                }
            }
            "convert_targets" => Ok(json!(prism_engine::convert::TARGETS)),
            "convert_files" => {
                // File › Convert Files: files on disk converted without opening them; the open dataset is not touched.
                #[derive(Deserialize)]
                struct A {
                    paths: Vec<String>,
                    format: String,
                    #[serde(default)]
                    folder: Option<String>,
                    #[serde(default)]
                    replace: bool,
                }
                let a: A = parse(args)?;
                if a.paths.is_empty() {
                    return Err("Choose the files to convert.".into());
                }
                let to = prism_engine::convert::target(&a.format).map_err(|e| e.to_string())?;
                let folder = match &a.folder {
                    Some(f) if !f.trim().is_empty() => {
                        let p = local_path(f)?;
                        if !p.is_dir() {
                            return Err(format!("{f} is not a folder."));
                        }
                        Some(p)
                    }
                    _ => None,
                };
                let mut outcomes = Vec::new();
                for p in &a.paths {
                    let path = match local_path(p) {
                        Ok(path) => path,
                        Err(e) => {
                            outcomes.push(json!({ "input": p, "output": null, "rows": 0, "variables": 0, "notes": [], "error": e }));
                            continue;
                        }
                    };
                    let target_path = folder.clone().unwrap_or_else(|| path.parent().map(Path::to_path_buf).unwrap_or_default()).join(format!("{}.{}", path.file_stem().and_then(|s| s.to_str()).unwrap_or("data"), to.ext));
                    if let Err(e) = self.may_write(&target_path) {
                        outcomes.push(json!({ "input": p, "output": null, "rows": 0, "variables": 0, "notes": [], "error": e }));
                        continue;
                    }
                    outcomes.push(serde_json::to_value(prism_engine::convert::convert_path(&path, to, folder.as_deref(), a.replace)).map_err(|e| e.to_string())?);
                }
                Ok(json!({ "outcomes": outcomes }))
            }
            "export_item" => {
                // One figure as PNG or SVG, or one table as CSV (full-precision numbers), from a result's own menu.
                #[derive(Deserialize)]
                struct A {
                    id: u32,
                    /// A chart's or table's id within the result.
                    item: String,
                    format: String,
                    #[serde(default)]
                    path: Option<String>,
                }
                let a: A = parse(args)?;
                let p = self.project()?;
                let r = p.results.iter().find(|r| r.id == a.id).ok_or("That result is no longer in the output.")?;
                let stem: String = r.bundle.title.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { ' ' }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
                let (bytes, ext, what) = match a.format.as_str() {
                    "png" | "svg" => {
                        let c = r.bundle.charts.iter().find(|c| c.id == a.item).ok_or("That figure is no longer in the result.")?;
                        let bytes = if a.format == "svg" { c.svg.clone().into_bytes() } else { prism_pdf::chart_png(&c.svg, 3.0).ok_or("The figure could not be drawn as a PNG.")? };
                        (bytes, a.format.clone(), c.title.clone())
                    }
                    "csv" => {
                        let t = r.bundle.tables.iter().find(|t| t.id == a.item).ok_or("That table is no longer in the result.")?;
                        (table_csv(t).into_bytes(), "csv".to_string(), t.title.clone())
                    }
                    f => return Err(format!("Unknown format \"{f}\".")),
                };
                let file_name = format!("{stem} - {}.{ext}", what.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { ' ' }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" "));
                match a.path {
                    Some(path) => {
                        let target = local_path(&path)?;
                        self.may_write(&target)?;
                        project::write_atomic(&target, &bytes).map_err(|e| format!("Could not save {path}: {e}"))?;
                        Ok(json!({ "path": path }))
                    }
                    None => Ok(json!({ "file_name": file_name, "base64": base64::engine::general_purpose::STANDARD.encode(&bytes) })),
                }
            }
            "save_regression" => {
                // Saves a regression result's predicted values, residuals, standardized residuals, Cook's distances
                // and leverages as new variables, filled for the cases the model used.
                #[derive(Deserialize)]
                struct A {
                    id: u32,
                }
                let a: A = parse(args)?;
                let p = self.project()?;
                let r = p.results.iter().find(|r| r.id == a.id).ok_or("That result is no longer in the output.")?;
                let op = p.operations.iter().find(|o| o.seq == r.operation).ok_or("The settings for this result are missing.")?;
                // Ordinal, multinomial and count regressions save their predicted probabilities or counts (PS-99).
                if matches!(op.command.as_str(), "ordinal_regression" | "multinomial_regression" | "count_regression" | "irt") {
                    let command = op.command.clone();
                    let op_args = op.args.clone();
                    // An item response model saves each case's trait score and its SE (PS-112).
                    let cv = if command == "irt" {
                        let spec: prism_engine::analysis::irt::Spec = parse(op_args.clone())?;
                        prism_engine::analysis::irt::case_values(&p.dataset, &spec).map_err(|e| e.to_string())?
                    } else {
                        let spec: prism_engine::analysis::glm_more::Spec = parse(op_args.clone())?;
                        prism_engine::analysis::glm_more::case_values(&p.dataset, &spec, &command).map_err(|e| e.to_string())?
                    };
                    let n = p.dataset.n_rows();
                    let ds = &mut self.project_mut()?.dataset;
                    let mut k = 1;
                    while cv.values.iter().any(|(stem, _)| ds.find(&format!("{stem}{k}")).is_some()) {
                        k += 1;
                    }
                    let mut made = Vec::new();
                    for (j, (stem, label)) in cv.values.iter().enumerate() {
                        let mut col = vec![None; n];
                        for (row, v) in &cv.rows {
                            col[*row] = Some(v[j]);
                        }
                        let name = format!("{stem}{k}");
                        ds.add_variable(&name, Column::Numeric(col)).map_err(|e| e.to_string())?;
                        ds.variable_mut(&name).map_err(|e| e.to_string())?.label = format!("{label} from result {}", a.id);
                        made.push(name);
                    }
                    self.record("save_regression", json!({ "id": a.id, "regression": op_args, "command": command, "names": made }))?;
                    return Ok(json!({ "names": made, "dataset": self.summary()? }));
                }
                if op.command != "regression" {
                    return Err("Only a regression result has values to save.".into());
                }
                let op_args = op.args.clone();
                let spec: regression::Spec = parse(op_args.clone())?;
                let vals = regression::case_values(&p.dataset, &spec).map_err(|e| e.to_string())?;
                let n = p.dataset.n_rows();
                let ds = &mut self.project_mut()?.dataset;
                let mut k = 1;
                while ["PRE", "RES", "ZRE", "COO", "LEV"].iter().any(|s| ds.find(&format!("{s}_{k}")).is_some()) {
                    k += 1;
                }
                let labels = ["Predicted value", "Residual", "Standardized residual", "Cook's distance", "Leverage"];
                let mut made = Vec::new();
                for (j, stem) in ["PRE", "RES", "ZRE", "COO", "LEV"].iter().enumerate() {
                    let mut col = vec![None; n];
                    for (row, v) in &vals {
                        col[*row] = Some(v[j]);
                    }
                    let name = format!("{stem}_{k}");
                    ds.add_variable(&name, Column::Numeric(col)).map_err(|e| e.to_string())?;
                    ds.variable_mut(&name).map_err(|e| e.to_string())?.label = format!("{} from result {}", labels[j], a.id);
                    made.push(name);
                }
                self.record("save_regression", json!({ "id": a.id, "regression": op_args, "names": made }))?;
                Ok(json!({ "names": made, "dataset": self.summary()? }))
            }
            "data_settings" => Ok(serde_json::to_value(&self.project()?.data_settings).map_err(|e| e.to_string())?),
            "selected_cases" => {
                // How many cases a condition keeps: the Select Cases dialog shows it before Apply, the status bar after.
                let condition = match args.get("filter").and_then(|f| f.as_str()) {
                    Some(f) => f.to_string(),
                    None => self.project()?.data_settings.filter.clone().unwrap_or_default(),
                };
                let ds = &self.project()?.dataset;
                let (kept, total) = prism_engine::subset::selected_count(ds, &condition).map_err(|e| e.to_string())?;
                if args.get("rows").and_then(|r| r.as_bool()) == Some(true) {
                    let excluded = prism_engine::subset::excluded_rows(ds, &condition).map_err(|e| e.to_string())?;
                    return Ok(json!({ "selected": kept, "total": total, "excluded": excluded }));
                }
                Ok(json!({ "selected": kept, "total": total }))
            }
            "set_data_settings" => {
                // Select cases, Split file and Weight cases, for the analyses run from now on. Earlier results keep the
                // settings they ran with, so this change doesn't make them out of date.
                let mut a: prism_engine::subset::DataSettings = parse(args)?;
                let blank = |s: Option<String>| s.map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
                a.filter = blank(a.filter);
                a.split = blank(a.split);
                a.weight = blank(a.weight);
                a.check(&self.project()?.dataset).map_err(|e| e.to_string())?;
                self.project_mut()?.data_settings = a.clone();
                self.record("set_data_settings", serde_json::to_value(&a).map_err(|e| e.to_string())?)?;
                Ok(serde_json::to_value(&a).map_err(|e| e.to_string())?)
            }
            "compute_variable" | "compute_preview" => {
                #[derive(Deserialize)]
                struct A {
                    target: String,
                    formula: String,
                    #[serde(default)]
                    label: Option<String>,
                    #[serde(default)]
                    replace: bool,
                    /// The seed of random draws (random.rs); chosen here, and recorded, when the formula draws and none
                    /// is given.
                    #[serde(default)]
                    seed: Option<u64>,
                }
                let a: A = parse(args.clone())?;
                let random = prism_engine::random::uses(&a.formula);
                let seed = match (random, a.seed) {
                    (true, None) => Some(new_seed()),
                    (_, s) => s,
                };
                if command == "compute_preview" {
                    return self.compute_preview(&a.target, &a.formula, a.replace, seed);
                }
                let ds = &mut self.project_mut()?.dataset;
                let r = prism_engine::data_ops::compute(ds, &a.target, &a.formula, a.label.as_deref(), a.replace, seed).map_err(|e| e.to_string())?;
                let mut args = args;
                if let (true, Some(s)) = (random, seed) {
                    args["seed"] = json!(s);
                    args["random"] = prism_engine::random::recorded(s);
                }
                self.record("compute_variable", args)?;
                Ok(json!({ "report": r, "dataset": self.summary()?, "seed": seed }))
            }
            "recode" => {
                #[derive(Deserialize)]
                struct A {
                    variables: Vec<String>,
                    rules: Vec<prism_engine::data_ops::Rule>,
                    #[serde(default)]
                    into: Option<Vec<String>>,
                    #[serde(default)]
                    label: Option<String>,
                    /// Labels for the new values, set on every recoded variable (replacing any label of the same value).
                    #[serde(default)]
                    value_labels: Vec<prism_engine::model::ValueLabel>,
                }
                let a: A = parse(args.clone())?;
                let ds = &mut self.project_mut()?.dataset;
                let into = a.into.as_deref().filter(|v| !v.is_empty());
                let r = prism_engine::data_ops::recode(ds, &a.variables, &a.rules, into, a.label.as_deref()).map_err(|e| e.to_string())?;
                for target in into.unwrap_or(&a.variables) {
                    let v = ds.variable_mut(target).map_err(|e| e.to_string())?;
                    for l in a.value_labels.iter().filter(|l| l.value.is_finite() && !l.label.trim().is_empty()) {
                        v.value_labels.retain(|x| x.value != l.value);
                        v.value_labels.push(prism_engine::model::ValueLabel { value: l.value, label: l.label.trim().to_string() });
                    }
                    v.value_labels.sort_by(|x, y| x.value.total_cmp(&y.value));
                }
                self.record("recode", args)?;
                Ok(json!({ "report": r, "dataset": self.summary()? }))
            }
            "sort_cases" => {
                #[derive(Deserialize)]
                struct A {
                    keys: Vec<prism_engine::transform::SortKey>,
                }
                let a: A = parse(args.clone())?;
                let ds = &mut self.project_mut()?.dataset;
                let n = prism_engine::transform::sort_cases(ds, &a.keys).map_err(|e| e.to_string())?;
                self.record("sort_cases", args)?;
                Ok(json!({ "cases": n, "dataset": self.summary()? }))
            }
            "rank_cases" | "standardize" | "reverse_score" | "date_parts" | "date_difference" => {
                use prism_engine::transform as tx;
                let ds = &mut self.project_mut()?.dataset;
                let r = match command {
                    "rank_cases" => tx::rank_cases(ds, &parse(args.clone())?),
                    "standardize" => tx::standardize(ds, &parse(args.clone())?),
                    "reverse_score" => tx::reverse_score(ds, &parse(args.clone())?),
                    "date_parts" => tx::date_parts(ds, &parse(args.clone())?),
                    _ => tx::date_difference(ds, &parse(args.clone())?),
                }
                .map_err(|e| e.to_string())?;
                self.record(command, args)?;
                Ok(json!({ "report": r, "dataset": self.summary()? }))
            }
            "scale_score" => {
                let a: prism_engine::data_ops::ScaleSpec = parse(args.clone())?;
                let ds = &mut self.project_mut()?.dataset;
                let r = prism_engine::data_ops::scale_score(ds, &a).map_err(|e| e.to_string())?;
                self.record("scale_score", args)?;
                Ok(json!({ "report": r, "dataset": self.summary()? }))
            }
            "script_outputs" => {
                #[derive(Deserialize)]
                struct A {
                    text: String,
                }
                let a: A = parse(args)?;
                Ok(json!(script::outputs(&a.text)))
            }
            "run_script" => {
                #[derive(Deserialize)]
                struct A {
                    text: String,
                    /// Existing files the user agreed the script may replace.
                    #[serde(default)]
                    replace: Vec<String>,
                    /// A workflow's input files by role: a path, or a file's name and bytes.
                    #[serde(default)]
                    inputs: std::collections::BTreeMap<String, Value>,
                }
                let a: A = parse(args)?;
                let kept = std::mem::take(&mut self.script_inputs);
                for (role, f) in &a.inputs {
                    let file = match (f["path"].as_str(), f["base64"].as_str()) {
                        (Some(p), _) => script::InputFile::Path(p.to_string()),
                        (None, Some(b)) => script::InputFile::Bytes { file_name: f["file_name"].as_str().unwrap_or("data").to_string(), base64: b.to_string() },
                        _ => return Err(format!("Give a file for the input \"{role}\".")),
                    };
                    self.script_inputs.insert(role.clone(), file);
                }
                let mut r = script::run_with(self, &a.text, &a.replace);
                self.script_inputs = kept;
                r["results"] = json!(self.outputs());
                r["state"] = self.state();
                Ok(r)
            }
            "history_script" => Ok(json!({ "text": script::from_history(self)? })),
            "workflow_script" => Ok(json!({ "text": script::workflow_from_history(self)? })),
            "script_inputs" => {
                // The inputs a workflow declares, so the window can ask for a file for each.
                #[derive(Deserialize)]
                struct A {
                    text: String,
                }
                let a: A = parse(args)?;
                let lines = script::parse(&a.text).map_err(|(n, m)| format!("Line {n}: {m}"))?;
                Ok(json!(lines.iter().filter(|l| l.command == "input").map(|l| json!({ "role": l.args["role"].as_str().unwrap_or("data"), "line": l.number, "variables": l.args["schema"]["variables"].as_array().map_or(0, Vec::len) })).collect::<Vec<_>>()))
            }
            "report_get" => self.report_view(),
            "report_set" => {
                let mut rep: Report = parse(args)?;
                let p = self.project_mut()?;
                if p.report.as_ref().is_some_and(|r| r.frozen.is_some()) {
                    return Err("The report is frozen, so it stays as it was. Unfreeze it to change it.".into());
                }
                // What the interface doesn't send stays as it was; a result newly put in the report counts as reviewed
                // as it is now, while one run again (its new id put in by Run again) waits for review.
                let old = p.report.clone().unwrap_or_default();
                let before: Vec<u32> = old.blocks.iter().filter_map(|b| if let ReportBlock::Result { id, .. } = b { Some(*id) } else { None }).collect();
                rep.frozen = None;
                rep.acknowledged = old.acknowledged.clone();
                rep.reviewed = old.reviewed.clone();
                for b in &rep.blocks {
                    if let ReportBlock::Result { id, .. } = b {
                        if !before.contains(id) && !rep.reviewed.iter().any(|(r, _)| r == id) {
                            if let Some(r) = p.results.iter().find(|r| r.id == *id) {
                                rep.reviewed.push((*id, project::fingerprint(r)));
                            }
                        }
                    }
                }
                if p.report.is_none() {
                    // The first saved layout counts every result in it as reviewed.
                    for b in &rep.blocks {
                        if let ReportBlock::Result { id, .. } = b {
                            if let Some(r) = p.results.iter().find(|r| r.id == *id) {
                                if !rep.reviewed.iter().any(|(x, _)| x == id) {
                                    rep.reviewed.push((*id, project::fingerprint(r)));
                                }
                            }
                        }
                    }
                }
                p.report = Some(rep);
                self.changed();
                self.report_view()
            }
            "report_review" => {
                // A changed result reviewed: its numbers as they are now become the ones the report was checked against.
                #[derive(Deserialize)]
                struct A {
                    #[serde(default)]
                    id: Option<u32>,
                }
                let a: A = parse(args)?;
                let layout = self.report_layout();
                let p = self.project_mut()?;
                let mut rep = p.report.clone().unwrap_or(layout);
                let ids: Vec<u32> = rep.blocks.iter().filter_map(|b| if let ReportBlock::Result { id, .. } = b { Some(*id) } else { None }).filter(|id| a.id.is_none_or(|x| x == *id)).collect();
                for id in ids {
                    if let Some(r) = p.results.iter().find(|r| r.id == id) {
                        let f = project::fingerprint(r);
                        rep.reviewed.retain(|(x, _)| *x != id);
                        rep.reviewed.push((id, f));
                    }
                }
                p.report = Some(rep);
                self.changed();
                self.report_view()
            }
            "report_freeze" | "report_unfreeze" => {
                let layout = self.report_layout();
                let p = self.project_mut()?;
                let mut rep = p.report.clone().unwrap_or(layout);
                if command == "report_freeze" {
                    if rep.frozen.is_some() {
                        return Err("The report is frozen already.".into());
                    }
                    let ids: Vec<u32> = rep.blocks.iter().filter_map(|b| if let ReportBlock::Result { id, .. } = b { Some(*id) } else { None }).collect();
                    if ids.is_empty() {
                        return Err("The report has no results to freeze yet.".into());
                    }
                    let results: Vec<StoredResult> = p.results.iter().filter(|r| ids.contains(&r.id)).cloned().collect();
                    rep.frozen = Some(project::Frozen { at: today(), app_version: env!("CARGO_PKG_VERSION").into(), results });
                } else {
                    // Live again: the results now in the output take the frozen copies' places where they still exist.
                    let Some(f) = rep.frozen.take() else { return Err("The report isn't frozen.".into()) };
                    rep.blocks.retain(|b| !matches!(b, ReportBlock::Result { id, .. } if !p.results.iter().any(|r| r.id == *id)));
                    rep.reviewed = f.results.iter().map(|r| (r.id, project::fingerprint(r))).collect();
                }
                p.report = Some(rep);
                self.changed();
                self.report_view()
            }
            "export_check" => {
                #[derive(Deserialize)]
                struct A {
                    #[serde(default)]
                    report: bool,
                    #[serde(default)]
                    ids: Option<Vec<u32>>,
                }
                let a: A = parse(args)?;
                Ok(self.export_check(a.report, a.ids.as_deref()))
            }
            "export_acknowledge" => {
                #[derive(Deserialize)]
                struct A {
                    key: String,
                    note: String,
                }
                let a: A = parse(args)?;
                let layout = self.report_layout();
                let p = self.project_mut()?;
                let mut rep = p.report.clone().unwrap_or(layout);
                rep.acknowledged.retain(|(k, _)| *k != a.key);
                if !a.note.trim().is_empty() {
                    rep.acknowledged.push((a.key, a.note.trim().to_string()));
                }
                p.report = Some(rep);
                self.changed();
                Ok(json!({ "ok": true }))
            }
            "read_script" => {
                let a: PathArgs = parse(args)?;
                let text = std::fs::read_to_string(local_path(&a.path)?).map_err(|e| format!("Could not read the script: {e}"))?;
                Ok(json!({ "text": text, "path": a.path }))
            }
            "write_script" => {
                #[derive(Deserialize)]
                struct A {
                    path: String,
                    text: String,
                }
                let a: A = parse(args)?;
                let path = if Path::new(&a.path).extension().is_none() { format!("{}.{}", a.path, script::EXTENSION) } else { a.path };
                std::fs::write(local_path(&path)?, a.text).map_err(|e| format!("Could not save the script: {e}"))?;
                Ok(json!({ "path": path }))
            }
            c if c.starts_with("ai_") => self.ai_command(c, args),
            c if c.starts_with("mcp_") => mcp::command(c, args),
            "results" => Ok(json!(self.outputs())),
            "clear_results" => {
                self.project_mut()?.results.clear();
                self.changed();
                Ok(json!([]))
            }
            other => Err(format!("Unknown command \"{other}\".")),
        }
    }

    fn open_data(&mut self, file_name: &str, bytes: &[u8], sheet: Option<&str>) -> Result<Value, String> {
        self.open_data_with(file_name, bytes, sheet, None)
    }

    /// Opens data, a text file read as `options` say (the import preview); the options are kept with the import.
    fn open_data_with(&mut self, file_name: &str, bytes: &[u8], sheet: Option<&str>, options: Option<&import::TextOptions>) -> Result<Value, String> {
        self.open_data_full(file_name, bytes, sheet, options, None)
    }

    /// [`Self::open_data_with`], with Prism Codebook's dictionary when one is beside the file (its name and bytes).
    fn open_data_full(&mut self, file_name: &str, bytes: &[u8], sheet: Option<&str>, options: Option<&import::TextOptions>, dictionary: Option<(&str, &[u8])>) -> Result<Value, String> {
        let options = options.filter(|o| !o.is_default());
        let is_workbook = matches!(import::extension(file_name).as_deref(), Some("xlsx") | Some("xlsm"));
        // A Prism Codebook workbook opens at its Data sheet; the others describe it.
        if is_workbook && sheet.is_none() && !prism_engine::xlsx::is_codebook(bytes) {
            let sheets = prism_engine::xlsx::sheet_names(bytes).map_err(|e| e.to_string())?;
            let visible: Vec<&String> = sheets.iter().filter(|(_, v)| *v).map(|(n, _)| n).collect();
            if visible.len() > 1 {
                return Ok(json!({ "choose_sheet": visible }));
            }
        }
        let stem = Path::new(file_name).file_stem().and_then(|s| s.to_str()).unwrap_or("Dataset").to_string();
        let (ds, report) = import::read_bytes_dictionary(file_name, &stem, bytes, sheet, options, dictionary).map_err(|e| e.to_string())?;
        let mut p = Project::new(ds, Some(Source { file_name: file_name.to_string(), report: report.clone() }));
        let mut args = json!({ "file_name": file_name, "sheet": report.sheet });
        if let Some((name, _)) = dictionary {
            args["dictionary"] = json!(name);
        }
        if let Some(o) = options {
            args["options"] = serde_json::to_value(o).map_err(|e| e.to_string())?;
        }
        p.operations.push(Operation { before: None, seq: 1, command: "import".into(), args });
        // Power analyses run before any data was open move into the new project.
        if let Some(old) = self.project.take().filter(|o| o.dataset.variables.is_empty()) {
            for op in old.operations.into_iter().filter(|o| o.command == "power" || o.command == "simulation") {
                let seq = p.operations.len() as u32 + 1;
                for r in old.results.iter().filter(|r| r.operation == op.seq) {
                    let mut r = r.clone();
                    r.operation = seq;
                    r.id = p.results.len() as u32 + 1;
                    p.results.push(r);
                }
                p.operations.push(Operation { before: None, seq, command: op.command, args: op.args });
            }
        }
        self.project = Some(p);
        self.path = None;
        self.changed();
        Ok(json!({ "report": report, "dataset": self.summary()?, "state": self.state() }))
    }

    pub(crate) fn project(&self) -> Result<&Project, String> {
        self.project.as_ref().ok_or_else(|| "Open a data file first.".to_string())
    }

    pub(crate) fn project_mut(&mut self) -> Result<&mut Project, String> {
        self.project.as_mut().ok_or_else(|| "Open a data file first.".to_string())
    }

    /// Marks the project as changed since it was last saved.
    pub(crate) fn changed(&mut self) {
        self.dirty = true;
        self.edits += 1;
    }

    /// Adds an operation to the record and returns its number.
    pub(crate) fn record(&mut self, command: &str, args: Value) -> Result<u32, String> {
        let p = self.project_mut()?;
        let seq = p.operations.iter().map(|o| o.seq).max().unwrap_or(0) + 1;
        p.operations.push(Operation { before: None, seq, command: command.to_string(), args });
        self.changed();
        Ok(seq)
    }

    fn state(&self) -> Value {
        let name = self.path.as_ref().and_then(|p| p.file_stem()).and_then(|s| s.to_str()).map(str::to_string);
        json!({
            "path": self.path.as_ref().map(|p| p.to_string_lossy().to_string()),
            "name": name.or_else(|| self.project.as_ref().map(|p| p.dataset.name.clone())),
            "dirty": self.dirty,
            "has_data": self.project.as_ref().is_some_and(|p| !p.dataset.variables.is_empty()),
            "read_only": self.read_only,
            "extension": project::EXTENSION,
            "undo": self.undo_names().0,
            "redo": self.undo_names().1,
            "review": self.review.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()),
            "allowed": self.project.as_ref().and_then(teach::allowed),
            "assignment": self.project.as_ref().and_then(teach::current).map(|o| o.args["title"].clone()),
        })
    }

    /// The results with their out-of-date flags, worked out by running each operation again on the current data.
    pub(crate) fn outputs(&self) -> Vec<OutputItem> {
        let Some(p) = &self.project else { return Vec::new() };
        let mut hashes = recheck::Hashes::new(&p.dataset);
        let mut known = self.recheck.lock().unwrap_or_else(|e| e.into_inner());
        // The key of each operation that made a result, and the operations whose results need checking by running them.
        let mut keys: Vec<(u32, u64)> = Vec::new();
        let mut todo: Vec<&Operation> = Vec::new();
        for r in &p.results {
            let Some(op) = p.operations.iter().find(|o| o.seq == r.operation) else { continue };
            let key = match keys.iter().find(|(s, _)| *s == op.seq) {
                Some((_, k)) => *k,
                None => {
                    let k = hashes.key(op);
                    keys.push((op.seq, k));
                    k
                }
            };
            // A slow analysis is out of date as soon as what it reads changes (recheck.rs); the others are run to see.
            if known.get(r, key).is_none() && !known.slow(op.seq) && !todo.iter().any(|o| o.seq == op.seq) {
                todo.push(op);
            }
        }
        // Run those again, several at once.
        let runs: Vec<Option<(Option<Vec<ResultBundle>>, f64)>> = parallel(&todo, |o| {
            let started = std::time::Instant::now();
            let made = run_analysis(&p.dataset, &o.command, &o.args).ok().map(|v| v.into_iter().map(|(b, _)| b).collect());
            Some((made, started.elapsed().as_secs_f64()))
        });
        let again: Vec<(u32, Option<Vec<ResultBundle>>)> = runs
            .into_iter()
            .zip(&todo)
            .map(|(run, o)| {
                let (made, took) = run.unwrap_or((None, 0.0));
                known.took(o.seq, took);
                (o.seq, made)
            })
            .collect();
        let mut seen: Vec<(u32, usize)> = Vec::new();
        p.results
            .iter()
            .map(|r| {
                let index = match seen.iter_mut().find(|(op, _)| *op == r.operation) {
                    Some((_, n)) => {
                        *n += 1;
                        *n - 1
                    }
                    None => {
                        seen.push((r.operation, 1));
                        0
                    }
                };
                let key = keys.iter().find(|(s, _)| *s == r.operation).map(|(_, k)| *k);
                let stale = match key.and_then(|k| known.get(r, k)) {
                    Some(s) => s,
                    None => {
                        let fresh = again.iter().find(|(op, _)| *op == r.operation).and_then(|(_, b)| b.as_ref()).and_then(|b| b.get(index));
                        let stale = fresh.is_none_or(|b| !same_numbers(b, &r.bundle));
                        if let Some(k) = key {
                            known.put(r, k, stale);
                        }
                        stale
                    }
                };
                let op = p.operations.iter().find(|o| o.seq == r.operation);
                OutputItem { id: r.id, operation: r.operation, bundle: r.bundle.clone(), paragraph: r.paragraph.clone(), stale, ai: r.ai.clone(), made_from: made_from(p, r), command: op.map(|o| o.command.clone()).unwrap_or_default(), args: op.map(|o| o.args.clone()).unwrap_or(Value::Null), notes: self.result_notes(p, r) }
            })
            .collect()
    }

    /// A stored result as the output shows it, with the out-of-date flag given (a frozen report's copies are never out
    /// of date: they are kept as they were on purpose).
    pub(crate) fn output_item(&self, r: &StoredResult, stale: bool) -> OutputItem {
        let p = self.project.as_ref();
        let op = p.and_then(|p| p.operations.iter().find(|o| o.seq == r.operation));
        OutputItem { id: r.id, operation: r.operation, bundle: r.bundle.clone(), paragraph: r.paragraph.clone(), stale, ai: r.ai.clone(), made_from: p.and_then(|p| made_from(p, r)), command: op.map(|o| o.command.clone()).unwrap_or_default(), args: op.map(|o| o.args.clone()).unwrap_or(Value::Null), notes: p.map(|p| self.result_notes(p, r)).unwrap_or_default() }
    }

    /// Forgets the kept out-of-date answers (other data or another project was opened).
    pub(crate) fn forget_checks(&mut self) {
        self.recheck.get_mut().unwrap_or_else(|e| e.into_inner()).clear();
    }

    /// Notes that these results were just made from the current data, so they are up to date without running them again.
    fn just_made(&self, ids: &[u32], seconds: f64) {
        let Some(p) = &self.project else { return };
        let mut hashes = recheck::Hashes::new(&p.dataset);
        let mut known = self.recheck.lock().unwrap_or_else(|e| e.into_inner());
        for r in p.results.iter().filter(|r| ids.contains(&r.id)) {
            if let Some(op) = p.operations.iter().find(|o| o.seq == r.operation) {
                known.put(r, hashes.key(op), false);
                known.took(op.seq, seconds);
            }
        }
    }

    /// The project as it is saved: each result with its key and whether it is out of date now, so opening it again
    /// needn't run the analyses to know (recheck.rs).
    fn to_save(&self) -> Result<Project, String> {
        let flags: Vec<(u32, bool)> = self.outputs().into_iter().map(|o| (o.id, o.stale)).collect();
        let mut p = self.project()?.clone();
        let mut hashes = recheck::Hashes::new(&p.dataset);
        let keys: Vec<(u32, u64)> = p.operations.iter().map(|o| (o.seq, hashes.key(o))).collect();
        for r in &mut p.results {
            let key = keys.iter().find(|(s, _)| *s == r.operation).map(|(_, k)| *k);
            let stale = flags.iter().find(|(id, _)| *id == r.id).map(|(_, s)| *s);
            r.checked = key.zip(stale);
        }
        Ok(p)
    }

    /// Runs a result's operation again on the current data and replaces that operation's results.
    fn rerun(&mut self, id: u32, r_code_confirmed: bool) -> Result<(), String> {
        let p = self.project()?;
        let r = p.results.iter().find(|r| r.id == id).ok_or("That result is no longer in the output.")?;
        let op = p.operations.iter().find(|o| o.seq == r.operation).ok_or("The settings for this result are missing.")?.clone();
        let started = std::time::Instant::now();
        // R code runs only here, on the user's own Run again in the window after reading the code (rbridge.rs); checks,
        // scripts and the assistant never run it. The code may have come in a project someone sent.
        if op.command == "r_run" && !r_code_confirmed {
            return Err(R_CODE_WINDOW_ONLY.into());
        }
        let made = if op.command == "r_run" {
            vec![(rbridge::run_r(&p.dataset, op.args["code"].as_str().unwrap_or(""), op.args["title"].as_str().unwrap_or(""), 120)?, None)]
        } else {
            run_job(&p.dataset, &op.command, &op.args)?
        };
        let took = started.elapsed().as_secs_f64();
        let seq = self.record(&op.command, op.args.clone())?;
        let p = self.project_mut()?;
        let version = prism_engine::versions::current(p);
        let at = p.results.iter().position(|r| r.operation == op.seq).unwrap_or(p.results.len());
        let old_ids: Vec<u32> = p.results.iter().filter(|r| r.operation == op.seq).map(|r| r.id).collect();
        p.results.retain(|r| r.operation != op.seq);
        let mut next = p.results.iter().map(|r| r.id).max().unwrap_or(0).max(id);
        let fresh: Vec<StoredResult> = made
            .into_iter()
            .map(|(bundle, paragraph)| {
                next += 1;
                StoredResult { id: next, operation: seq, bundle, paragraph, ai: None, checked: None, data: Some(version.clone()) }
            })
            .collect();
        let new_ids: Vec<u32> = fresh.iter().map(|r| r.id).collect();
        let at = at.min(p.results.len());
        p.results.splice(at..at, fresh);
        repoint(p, &old_ids, &new_ids);
        self.just_made(&new_ids, took);
        Ok(())
    }

    /// A result's Settings… then Run: the new results take the old ones' place in the output, the record, families and
    /// the report, and the old ones go. (Output › Duplicate first keeps a copy of the old.)
    fn replace_results(&mut self, old: u32, new: &[u32]) -> Result<(), String> {
        let p = self.project_mut()?;
        let op = p.results.iter().find(|r| r.id == old).ok_or("That result is no longer in the output.")?.operation;
        if new.is_empty() || new.iter().any(|n| !p.results.iter().any(|r| r.id == *n) || *n == old) {
            return Err("The new result is no longer in the output.".into());
        }
        let old_ids: Vec<u32> = p.results.iter().filter(|r| r.operation == op).map(|r| r.id).collect();
        if new.iter().any(|n| old_ids.contains(n)) {
            return Err("A result can't replace itself.".into());
        }
        let moved: Vec<StoredResult> = new.iter().filter_map(|n| p.results.iter().find(|r| r.id == *n).cloned()).collect();
        p.results.retain(|r| !new.contains(&r.id));
        let at = p.results.iter().position(|r| r.operation == op).unwrap_or(p.results.len());
        p.results.retain(|r| r.operation != op);
        let at = at.min(p.results.len());
        p.results.splice(at..at, moved);
        repoint(p, &old_ids, new);
        Ok(())
    }


    /// Attaches the value labels of a format catalog to the open .sas7bdat data, recording it so the project shows
    /// where the labels came from. Returns the notes for the user.
    fn attach_sas_catalog(&mut self, name: &str, bytes: &[u8]) -> Result<Vec<String>, String> {
        let sets = prism_engine::statfile::read_sas_catalog(bytes).map_err(|e| e.to_string())?;
        let p = self.project_mut()?;
        let formats = p.source.as_ref().map(|s| s.report.sas_formats.clone()).unwrap_or_default();
        if formats.is_empty() {
            return Err("The open data didn't come from a .sas7bdat file with format names, so there is nothing to attach the catalog's labels to.".into());
        }
        let outcome = prism_engine::statfile::apply_sas_labels(&mut p.dataset, &formats, &sets);
        let labels: Vec<Value> = p.dataset.variables.iter().filter(|v| outcome.labeled.contains(&v.display_name().to_string())).map(|v| json!({ "name": v.name, "value_labels": v.value_labels })).collect();
        self.record("sas_catalog", json!({ "file_name": name, "labels": labels }))?;
        Ok(prism_engine::statfile::catalog_notes(&outcome, name))
    }

    /// The Report Builder's layout: the saved one (without results that no longer exist), or every result in order.
    fn report_layout(&self) -> Report {
        let Some(p) = &self.project else { return Report::default() };
        match &p.report {
            Some(r) => {
                // A frozen report keeps its own copies of its results; a live one shows the results still in the output.
                let have = |id: u32| match &r.frozen {
                    Some(f) => f.results.iter().any(|x| x.id == id),
                    None => p.results.iter().any(|x| x.id == id),
                };
                Report { title: r.title.clone(), blocks: r.blocks.iter().filter(|b| !matches!(b, ReportBlock::Result { id, .. } if !have(*id))).cloned().collect(), frozen: r.frozen.clone(), reviewed: r.reviewed.clone(), acknowledged: r.acknowledged.clone() }
            }
            None => {
                let name = self.path.as_ref().and_then(|p| p.file_stem()).and_then(|s| s.to_str()).unwrap_or(&p.dataset.name).to_string();
                Report { title: format!("{name}: Results"), blocks: p.results.iter().map(|r| ReportBlock::Result { id: r.id, charts: true, tables: true, checks: true, paragraph: true, method: true }).collect(), ..Default::default() }
            }
        }
    }

    /// The Report screen's view: the layout, whether it is frozen (when, by which version), and each block's review
    /// state in a live report: a result whose numbers changed since they were reviewed, or that is out of date, and the
    /// writer's text after it (to the next heading or result), which may say something that's no longer so.
    fn report_view(&self) -> Result<Value, String> {
        let layout = self.report_layout();
        let p = self.project()?;
        let outputs = self.outputs();
        let mut states = Vec::new();
        let mut flag: Option<&'static str> = None;
        for b in &layout.blocks {
            let s = match b {
                _ if layout.frozen.is_some() => "frozen",
                ReportBlock::Heading { .. } => {
                    flag = None;
                    "ok"
                }
                ReportBlock::Result { id, .. } => {
                    let r = p.results.iter().find(|r| r.id == *id);
                    let stale = outputs.iter().any(|o| o.id == *id && o.stale);
                    let reviewed = layout.reviewed.iter().find(|(x, _)| x == id).map(|(_, f)| *f);
                    let s = match (r, reviewed) {
                        _ if stale => "stale",
                        (Some(r), Some(f)) if project::fingerprint(r) != f => "changed",
                        (Some(_), None) if p.report.is_some() => "changed",
                        _ => "ok",
                    };
                    flag = (s != "ok").then_some(s);
                    s
                }
                ReportBlock::Text { .. } => match flag {
                    Some(_) => "check_text",
                    None => "ok",
                },
            };
            states.push(s);
        }
        let mut v = json!(layout);
        if let Some(f) = &layout.frozen {
            // The interface needs the frozen results' titles and status, not their whole contents.
            v["frozen"] = json!({ "at": f.at, "app_version": f.app_version, "results": f.results.iter().map(|r| json!({ "id": r.id, "title": r.bundle.title })).collect::<Vec<_>>() });
        }
        v["review"] = json!(states);
        Ok(v)
    }

    /// The checks before an export (OUT-05). Critical: results out of date, and results that couldn't be computed;
    /// these stop a final export unless it is labeled an incomplete diagnostic report. Warnings, which need judgment
    /// and can be acknowledged with a note: figures or tables without a caption, figures without alt text, and cases
    /// left out of a result.
    /// The notes under a result: the plan, families and sensitivity (guide.rs), and any numerical advisory naming it.
    fn result_notes(&self, p: &Project, r: &StoredResult) -> Vec<String> {
        let mut n = guide::notes_for(p, r);
        // A joint display's meta-inferences are the author's: the interpretations written against it on the Record
        // screen sit beside it (the last version of each, as the record keeps them).
        if r.bundle.method_id == prism_engine::analysis::joint_display::JOINT_DISPLAY {
            for o in p.operations.iter().filter(|o| o.command == "note" && o.args["kind"] == "interpretation" && o.args["result"].as_u64() == Some(u64::from(r.id))) {
                if let Some(text) = o.args["text"].as_str().map(str::trim).filter(|t| !t.is_empty()) {
                    n.push(format!("Author's interpretation: {text}"));
                }
            }
        }
        n.extend(advisories::for_result(&self.advisories, &r.bundle).into_iter().map(|a| advisories::note(a, self.advisories.verified)));
        n
    }

    /// The disclosure settings in force: the last `disclosure` operation.
    pub(crate) fn disclosure(&self) -> prism_engine::disclosure::Disclosure {
        self.project.as_ref().and_then(|p| p.operations.iter().rev().find(|o| o.command == "disclosure")).and_then(|o| serde_json::from_value(o.args.clone()).ok()).unwrap_or_default()
    }

    /// What an export would contain (SEC-02, CHART-03): each result's tables and charts, its small counts, and what
    /// shows individual cases, before and after the disclosure settings.
    fn export_contents(&self, report: bool, ids: Option<&[u32]>) -> Result<Vec<Value>, String> {
        let d = self.disclosure();
        let k = d.min_count.unwrap_or(5).max(2);
        let all = self.outputs();
        let wanted: Vec<u32> = if report { self.report_layout().blocks.iter().filter_map(|b| if let ReportBlock::Result { id, .. } = b { Some(*id) } else { None }).collect() } else { all.iter().map(|o| o.id).collect() };
        Ok(all
            .iter()
            .filter(|o| wanted.contains(&o.id) && ids.is_none_or(|i| i.contains(&o.id)))
            .map(|o| {
                let c = prism_engine::disclosure::contents(&o.bundle, o.paragraph.is_some(), k);
                let (_, done) = prism_engine::disclosure::apply(&o.bundle, &d);
                json!({ "id": o.id, "title": o.bundle.title, "contents": c, "applied": done, "notes": o.notes.len() })
            })
            .collect())
    }

    pub(crate) fn export_check(&self, report: bool, ids: Option<&[u32]>) -> Value {
        let Ok(p) = self.project() else { return json!({ "critical": [], "warnings": [] }) };
        let layout = if report { self.report_layout() } else { Report::default() };
        let frozen = if report { layout.frozen.as_ref() } else { None };
        let outputs: Vec<OutputItem> = match frozen {
            Some(f) => f.results.iter().map(|r| self.output_item(r, false)).collect(),
            None => self.outputs(),
        };
        let chosen: Vec<&OutputItem> = if report {
            layout.blocks.iter().filter_map(|b| if let ReportBlock::Result { id, .. } = b { outputs.iter().find(|o| o.id == *id) } else { None }).collect()
        } else {
            outputs.iter().filter(|o| ids.is_none_or(|ids| ids.contains(&o.id))).collect()
        };
        let acknowledged = p.report.as_ref().map(|r| r.acknowledged.clone()).unwrap_or_default();
        let (mut critical, mut warnings) = (Vec::new(), Vec::new());
        for o in chosen {
            let t = &o.bundle.title;
            if o.stale {
                critical.push(json!({ "id": o.id, "key": format!("stale:{}", o.id), "text": format!("{t} is out of date: the data or the method changed after it was run. Run it again.") }));
            }
            if let prism_engine::result::Status::Failed { reason } = &o.bundle.status {
                critical.push(json!({ "id": o.id, "key": format!("failed:{}", o.id), "text": format!("{t} could not be computed ({reason}). Leave it out or change its settings.") }));
            }
            let mut warn = |key: String, text: String| {
                let note = acknowledged.iter().find(|(k, _)| *k == key).map(|(_, n)| n.clone());
                warnings.push(json!({ "id": o.id, "key": key, "text": text, "acknowledged": note }));
            };
            for c in &o.bundle.charts {
                if c.title.trim().is_empty() {
                    warn(format!("caption:{}:{}", o.id, c.id), format!("A figure in {t} has no caption."));
                }
                if c.alt.trim().is_empty() {
                    warn(format!("alt:{}:{}", o.id, c.id), format!("A figure in {t} has no alt text, so a screen reader can't describe it."));
                }
            }
            for tb in &o.bundle.tables {
                if tb.title.trim().is_empty() {
                    warn(format!("caption:{}:{}", o.id, tb.id), format!("A table in {t} has no caption."));
                }
            }
            let left: usize = o.bundle.cases.excluded.iter().map(|e| e.count).sum();
            if left > 0 && o.bundle.method_id != "power" && o.bundle.method_id != prism_engine::analysis::teaching::SIMULATION {
                let why: Vec<String> = o.bundle.cases.excluded.iter().map(|e| format!("{} ({})", e.reason, e.count)).collect();
                warn(format!("excluded:{}", o.id), format!("{t} left out {left} of {} cases: {}. Say so in the report, or note why it needn't.", o.bundle.cases.total, why.join(", ")));
            }
        }
        json!({ "critical": critical, "warnings": warnings })
    }

    /// Writes the results (all, or the chosen ones) as a .docx or HTML document. With a path the file is written there;
    /// without one (the browser test server) the bytes come back for the interface to download.
    pub(crate) fn export(&self, format: &str, path: Option<&str>, ids: Option<&[u32]>, report: bool) -> Result<Value, String> {
        self.export_layout(format, path, ids, report, None)
    }

    /// File › Export › Process record: the record in order, each entry marked as the program's, the student's or the
    /// instructor's, with each result in place where it was made.
    pub(crate) fn export_record(&self, format: &str, path: Option<&str>) -> Result<Value, String> {
        let view = self.record_view()?;
        let p = self.project()?;
        let name = self.path.as_ref().and_then(|p| p.file_stem()).and_then(|s| s.to_str()).unwrap_or(&p.dataset.name).to_string();
        let mut blocks = vec![ReportBlock::Text { text: "This record lists the work done in this project, in order: what PrismStatistics did, and what the student and the instructor wrote, each marked as theirs. It records the work, not how anyone reasoned, and it does not show who did the work.".into() }];
        let words = |kind: &str| match kind {
            "question" => "Research question",
            "prediction" => "Prediction",
            "reason" => "Why this analysis",
            "diagnostics" => "Review of the checks",
            "interpretation" => "Interpretation",
            "reflection" => "Reflection",
            "comment" => "Comment",
            _ => "Note",
        };
        for e in view["entries"].as_array().into_iter().flatten() {
            let by = e["by"].as_str().unwrap_or("student");
            let text = e["text"].as_str().unwrap_or("");
            let about = e["result_title"].as_str().map(|t| format!(" (about {t})")).unwrap_or_default();
            match e["kind"].as_str().unwrap_or("") {
                "step" => {
                    let results = e["results"].as_array().cloned().unwrap_or_default();
                    if results.is_empty() {
                        blocks.push(ReportBlock::Text { text: format!("PrismStatistics: {text}.") });
                    }
                    for r in results {
                        if let Some(id) = r["id"].as_u64() {
                            blocks.push(ReportBlock::Heading { text: format!("PrismStatistics ran: {}", r["title"].as_str().unwrap_or(text)) });
                            blocks.push(ReportBlock::Result { id: id as u32, charts: true, tables: true, checks: true, paragraph: true, method: true });
                        }
                    }
                }
                "guidance" => {
                    let answers: Vec<String> = e["answers"].as_array().into_iter().flatten().map(|a| format!("{} {}", a["ask"].as_str().unwrap_or(""), a["answer"].as_str().unwrap_or("").trim_end_matches('.'))).collect();
                    blocks.push(ReportBlock::Text { text: format!("Help me choose (rules {}): {}. It suggested {}.", e["rules"].as_str().unwrap_or(""), answers.join("; "), e["ending"].as_str().unwrap_or("an analysis")) });
                }
                kind => {
                    let who = if by == "instructor" { "Instructor" } else { "Student" };
                    let revised = if e["revised"].is_null() { "" } else { " (revised)" };
                    blocks.push(ReportBlock::Text { text: format!("{who}, {}{about}{revised}: {text}", words(kind).to_lowercase()) });
                }
            }
        }
        let layout = Report { title: format!("{name}: Process record"), blocks, ..Default::default() };
        self.export_layout(format, path, None, false, Some(layout))
    }

    fn export_layout(&self, format: &str, path: Option<&str>, ids: Option<&[u32]>, report: bool, record: Option<Report>) -> Result<Value, String> {
        if let Some(p) = path {
            local_path(p)?;
        }
        use prism_engine::export;
        let p = self.project()?;
        if format == "r" {
            // The R script repeats the whole record, whichever results are chosen.
            let text = rscript::script(p);
            let name = self.path.as_ref().and_then(|p| p.file_stem()).and_then(|s| s.to_str()).unwrap_or(&p.dataset.name).to_string();
            let count = p.results.len();
            return match path {
                Some(path) => {
                    let path = local_path(path)?;
                    let path = if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("r")) { path } else { PathBuf::from(format!("{}.R", path.display())) };
                    self.may_write(&path)?;
                    std::fs::write(&path, text).map_err(|e| format!("The file could not be written: {e}"))?;
                    Ok(json!({ "path": path.to_string_lossy(), "count": count }))
                }
                None => Ok(json!({ "file_name": format!("{name} analysis.R"), "base64": base64::engine::general_purpose::STANDARD.encode(text.as_bytes()), "count": count })),
            };
        }
        let frozen = if report { p.report.as_ref().and_then(|r| r.frozen.as_ref()) } else { None };
        // A frozen report exports the results as they were when it was frozen.
        let all = match frozen {
            Some(f) => f.results.iter().map(|r| self.output_item(r, false)).collect(),
            None => self.outputs(),
        };
        let name = self.path.as_ref().and_then(|p| p.file_stem()).and_then(|s| s.to_str()).unwrap_or(&p.dataset.name).to_string();
        // What goes in, in order: every result (or the chosen ones), or the Report Builder's layout.
        let is_record = record.is_some();
        let layout = if let Some(r) = record { r } else if report { self.report_layout() } else { Report { title: format!("{name}: Output"), blocks: all.iter().filter(|o| ids.is_none_or(|ids| ids.contains(&o.id))).map(|o| ReportBlock::Result { id: o.id, charts: true, tables: true, checks: true, paragraph: true, method: true }).collect(), ..Default::default() } };
        let mut chosen: Vec<(&OutputItem, export::Parts, Vec<export::Block>)> = Vec::new();
        let mut pending: Vec<export::Block> = Vec::new();
        for b in &layout.blocks {
            match b {
                ReportBlock::Heading { text } => pending.push(export::Block { heading: true, text: text.clone() }),
                ReportBlock::Text { text } => pending.push(export::Block { heading: false, text: text.clone() }),
                ReportBlock::Result { id, charts, tables, checks, paragraph, method } => {
                    if let Some(o) = all.iter().find(|o| o.id == *id) {
                        // The writer's blocks go above the result; what the plan, the families and a sensitivity analysis
                        // say about it goes under its heading (o.notes, PS-204).
                        let before = std::mem::take(&mut pending);
                        chosen.push((o, export::Parts { charts: *charts, tables: *tables, checks: *checks, paragraph: *paragraph, method: *method }, before));
                    }
                }
            }
        }
        if chosen.is_empty() {
            return Err(if is_record { "The record has no results in it yet. Run an analysis first.".into() } else if report { "The report has no results in it yet. Add some on the Report screen.".into() } else { "There are no results to export yet. Run an analysis first.".into() });
        }
        // A reviewed or edited AI draft takes the place of the template paragraph; an unreviewed one never leaves the app.
        let reviewed: Vec<Option<(String, String)>> = chosen.iter().map(|(o, _, _)| ai::reviewed_text(o.ai.as_ref())).collect();
        // Disclosure control: each result as it may leave the program (SEC-02).
        let disclosure = self.disclosure();
        let released: Vec<(prism_engine::result::ResultBundle, prism_engine::disclosure::Applied)> = chosen.iter().map(|(o, _, _)| prism_engine::disclosure::apply(&o.bundle, &disclosure)).collect();
        let mut items: Vec<export::Item> = chosen
            .iter()
            .zip(&reviewed)
            .zip(&released)
            .map(|(((o, parts, before), r), (bundle, done))| {
                let (paragraph, ai_model) = match r {
                    Some((text, model)) => (Some(text.as_str()), Some(model.as_str())),
                    None => (o.paragraph.as_deref(), None),
                };
                // A paragraph may quote a suppressed count.
                let (paragraph, ai_model) = if done.paragraph_left_out { (None, None) } else { (paragraph, ai_model) };
                export::Item { bundle, paragraph, stale: o.stale, ai_model, images: if parts.charts { pngs(bundle, format) } else { Vec::new() }, parts: *parts, before: before.clone(), notes: o.notes.clone() }
            })
            .collect();
        let source = p.source.as_ref().map(|s| match &s.report.sheet {
            Some(sheet) => format!("{} (sheet {sheet})", s.file_name),
            None => s.file_name.clone(),
        });
        // What the document says about itself first: a frozen report's date, an incomplete one's label.
        let mut lead = Vec::new();
        if self.incomplete_export {
            lead.push(export::Block { heading: true, text: "Incomplete diagnostic report".into() });
            let check = self.export_check(report, ids);
            let list: Vec<String> = check["critical"].as_array().into_iter().flatten().filter_map(|c| c["text"].as_str().map(str::to_string)).collect();
            lead.push(export::Block { heading: false, text: format!("This export did not pass PrismStatistics’s checks and is not a final report: {}", list.join(" ")) });
        }
        if let Some(f) = frozen {
            lead.push(export::Block { heading: false, text: format!("This report was frozen on {} (PrismStatistics {}): its results are as they were then, whatever was changed or run again afterwards.", f.at, f.app_version) });
        }
        if !disclosure.is_off() {
            let suppressed: usize = released.iter().map(|r| r.1.suppressed).sum();
            let left: usize = released.iter().map(|r| r.1.tables_left_out + r.1.charts_left_out).sum();
            let mut said = Vec::new();
            if let Some(k) = disclosure.min_count.filter(|k| *k >= 2) {
                said.push(format!("counts from 1 to {} are shown as \"< {k}\" ({suppressed} in this document), and results with suppressed counts leave out their paragraph", k - 1));
            }
            if disclosure.leave_out_cases {
                said.push(format!("tables and charts showing individual cases are left out ({left} in this document)"));
            }
            lead.push(export::Block { heading: false, text: format!("Disclosure control: {}.", said.join("; ")) });
        }
        if !lead.is_empty() {
            if let Some(first) = items.first_mut() {
                lead.append(&mut first.before);
                first.before = lead;
            }
        }
        let header = export::Header { title: layout.title.clone(), source, date: today(), after: pending };
        let (bytes, ext) = match format {
            "docx" => (export::docx(&header, &items).map_err(|e| e.to_string())?, "docx"),
            "html" => (export::html(&header, &items).into_bytes(), "html"),
            "pdf" => (prism_pdf::pdf(&header, &items)?, "pdf"),
            // OUT-04: Markdown and LaTeX come zipped with their figures; the slides are one HTML file.
            "md" => (prism_engine::export_text::markdown(&header, &items).map_err(|e| e.to_string())?, "zip"),
            "tex" => (prism_engine::export_text::latex(&header, &items).map_err(|e| e.to_string())?, "zip"),
            "slides" => (prism_engine::export_text::slides(&header, &items).into_bytes(), "html"),
            other => return Err(format!("\"{other}\" is not an export format. Choose docx, html, pdf, md, tex, slides or r.")),
        };
        match path {
            Some(path) => {
                let mut path = local_path(path)?;
                if import::extension(&path.to_string_lossy()).as_deref() != Some(ext) {
                    let mut s = path.into_os_string();
                    s.push(format!(".{ext}"));
                    path = PathBuf::from(s);
                }
                self.may_write(&path)?;
                std::fs::write(&path, &bytes).map_err(|e| format!("The file could not be written: {e}"))?;
                Ok(json!({ "path": path.to_string_lossy(), "count": items.len() }))
            }
            None => {
                let what = match format {
                    "md" => "output (Markdown)",
                    "tex" => "output (LaTeX)",
                    "slides" => "slides",
                    _ => "output",
                };
                Ok(json!({ "file_name": format!("{name} {what}.{ext}"), "base64": base64::engine::general_purpose::STANDARD.encode(&bytes), "count": items.len() }))
            }
        }
    }

    fn summary(&self) -> Result<Value, String> {
        let ds = &self.project()?.dataset;
        let vars: Vec<Value> = ds
            .variables
            .iter()
            .zip(&ds.columns)
            .map(|(v, c)| {
                let (kind, empty) = match c {
                    Column::Numeric(x) => ("numeric", x.iter().filter(|v| v.is_none()).count()),
                    Column::Text(x) => ("text", x.iter().filter(|v| v.is_none()).count()),
                };
                json!({
                    "id": v.id, "name": v.name, "label": v.label, "measure": v.measure, "type": kind, "date": v.date,
                    "value_labels": v.value_labels, "missing_values": v.missing_values, "missing_ranges": v.missing_ranges, "empty": empty,
                    "role": v.role, "units": v.units, "notes": v.notes,
                })
            })
            .collect();
        Ok(json!({ "name": ds.name, "rows": ds.n_rows(), "variables": vars }))
    }

    /// A window of rows for Data View. Each cell is a number, text, or null, plus a flag for user-missing codes.
    fn rows(&self, start: usize, count: usize) -> Result<Value, String> {
        let ds = &self.project()?.dataset;
        let end = (start + count.min(2000)).min(ds.n_rows());
        let rows: Vec<Value> = (start.min(end)..end)
            .map(|r| {
                let cells: Vec<Value> = ds
                    .variables
                    .iter()
                    .zip(&ds.columns)
                    .map(|(v, c)| match c {
                        Column::Numeric(x) => match x[r] {
                            None => Value::Null,
                            Some(n) if v.is_user_missing(n) && v.date.is_some() => json!({ "missing": n, "text": v.number_text(n) }),
                            Some(n) if v.is_user_missing(n) => json!({ "missing": n }),
                            // A date goes as its text: that is what Data View shows and what is typed back.
                            Some(n) if v.date.is_some() => json!(v.number_text(n)),
                            Some(n) => json!(n),
                        },
                        Column::Text(x) => x[r].as_ref().map_or(Value::Null, |s| json!(s)),
                    })
                    .collect();
                json!(cells)
            })
            .collect();
        Ok(json!({ "start": start, "rows": rows }))
    }

    /// Edit › Find: the cells whose shown text matches, case by case and left to right, ignoring case. Numbers match as
    /// Data View shows them (3, 2.5), user-missing codes included; with `labels`, a value label matches too. `whole`
    /// needs the whole cell to match, otherwise any part does. At most FIND_LIMIT matches are listed.
    fn find(&self, text: &str, variable: Option<&str>, whole: bool, labels: bool) -> Result<Value, String> {
        const FIND_LIMIT: usize = 1000;
        let ds = &self.project()?.dataset;
        let needle = text.trim().to_lowercase();
        if needle.is_empty() {
            return Err("Type what to find.".into());
        }
        let cols: Vec<usize> = match variable {
            Some(n) => vec![ds.find(n).ok_or_else(|| format!("There is no variable named {n}."))?],
            None => (0..ds.variables.len()).collect(),
        };
        let hit = |s: &str| {
            let s = s.to_lowercase();
            if whole { s == needle } else { s.contains(&needle) }
        };
        let mut matches = Vec::new();
        let mut total = 0usize;
        for r in 0..ds.n_rows() {
            for &c in &cols {
                let v = &ds.variables[c];
                let found = match &ds.columns[c] {
                    Column::Numeric(x) => x[r].is_some_and(|n| hit(&v.date.map_or_else(|| format!("{n}"), |k| prism_engine::dates::format(k, n))) || (labels && v.value_labels.iter().any(|l| l.value == n && hit(&l.label)))),
                    Column::Text(x) => x[r].as_deref().is_some_and(hit),
                };
                if found {
                    total += 1;
                    if matches.len() < FIND_LIMIT {
                        matches.push(json!({ "row": r, "name": v.name }));
                    }
                }
            }
        }
        Ok(json!({ "matches": matches, "total": total }))
    }

    /// What Replace would change: each cell found, as `find` finds it, with its new text. In a text variable the part that
    /// matches is replaced (every place it appears, ignoring case); in a numeric or date variable only a whole value is,
    /// so replacing 9 leaves 99 alone, and the new value must be a number (or a date). An empty replacement makes the
    /// cell missing.
    fn replace_plan(&self, text: &str, with: &str, variable: Option<&str>, whole: bool, only: Option<&(usize, String)>) -> Result<Value, String> {
        const LIST: usize = 500;
        let ds = &self.project()?.dataset;
        let needle = text.trim();
        if needle.is_empty() {
            return Err("Type what to find.".into());
        }
        let lower = needle.to_lowercase();
        let with = with.trim();
        let cols: Vec<usize> = match only.map(|(_, n)| n.as_str()).or(variable) {
            Some(n) => vec![ds.find(n).ok_or_else(|| format!("There is no variable named {n}."))?],
            None => (0..ds.variables.len()).collect(),
        };
        let rows: Vec<usize> = match only {
            Some((r, _)) if *r < ds.n_rows() => vec![*r],
            Some((r, _)) => return Err(format!("There is no case {}.", r + 1)),
            None => (0..ds.n_rows()).collect(),
        };
        let (mut changes, mut problems) = (Vec::new(), Vec::new());
        let mut total = 0usize;
        for &r in &rows {
            for &c in &cols {
                let v = &ds.variables[c];
                match &ds.columns[c] {
                    Column::Numeric(x) => {
                        let Some(n) = x[r] else { continue };
                        let shown = v.date.map_or_else(|| format!("{n}"), |k| prism_engine::dates::format(k, n));
                        if shown.to_lowercase() != lower {
                            continue;
                        }
                        let ok = with.is_empty() || v.date.map_or_else(|| with.parse::<f64>().is_ok_and(f64::is_finite), |k| prism_engine::dates::read(k, with, &v.name).is_ok());
                        if !ok {
                            if problems.len() < LIST {
                                problems.push(json!({ "row": r, "name": v.name, "old": shown, "why": format!("{} is {}; \"{with}\" isn't one", v.name, if v.date.is_some() { "a date variable" } else { "numeric" }) }));
                            }
                            continue;
                        }
                        total += 1;
                        changes.push(json!({ "row": r, "name": v.name, "old": shown, "new": with }));
                    }
                    Column::Text(x) => {
                        let Some(s) = x[r].as_deref() else { continue };
                        let new = if whole {
                            if s.to_lowercase() != lower {
                                continue;
                            }
                            with.to_string()
                        } else {
                            let ls = s.to_lowercase();
                            // Case-insensitive, every place it appears; positions from the lower-case copy are safe only
                            // when lower-casing kept the length, so otherwise the whole cell must match.
                            if ls.len() != s.len() {
                                if ls != lower {
                                    continue;
                                }
                                with.to_string()
                            } else {
                                if !ls.contains(&lower) {
                                    continue;
                                }
                                let mut out = String::new();
                                let mut at = 0;
                                while let Some(i) = ls[at..].find(&lower) {
                                    out.push_str(&s[at..at + i]);
                                    out.push_str(with);
                                    at += i + lower.len();
                                }
                                out.push_str(&s[at..]);
                                out
                            }
                        };
                        total += 1;
                        changes.push(json!({ "row": r, "name": v.name, "old": s, "new": new }));
                    }
                }
            }
        }
        Ok(json!({ "changes": changes, "total": total, "problems": problems }))
    }

    /// Compute's preview (SCR04): what the formula gives for the first cases, beside the target's values now when it
    /// replaces a variable, and how many cases get a value, stay missing or change. Nothing in the data changes, and a
    /// formula that can't be worked out says why before anything is committed.
    fn compute_preview(&self, target: &str, formula: &str, replace: bool, seed: Option<u64>) -> Result<Value, String> {
        const SHOWN: usize = 20;
        let ds = &self.project()?.dataset;
        let column = prism_engine::data_ops::compute_column(ds, target.trim(), formula, replace, seed).map_err(|e| e.to_string())?;
        let old = ds.find(target.trim()).map(|i| (&ds.variables[i], &ds.columns[i]));
        let cell = |c: &Column, v: Option<&prism_engine::model::Variable>, r: usize| -> Value {
            match c {
                Column::Numeric(x) => x[r].map_or(Value::Null, |n| json!(v.map_or_else(|| prism_engine::model::format_code(n), |v| v.number_text(n)))),
                Column::Text(x) => x[r].clone().map_or(Value::Null, Value::String),
            }
        };
        let n = ds.n_rows();
        let (mut valid, mut changed) = (0, 0);
        let mut rows = Vec::new();
        for r in 0..n {
            let new = cell(&column, None, r);
            let was = old.map(|(v, c)| cell(c, Some(v), r));
            if !new.is_null() {
                valid += 1;
            }
            if was.as_ref().is_some_and(|w| *w != new) {
                changed += 1;
            }
            if rows.len() < SHOWN {
                rows.push(json!({ "row": r, "old": was, "new": new }));
            }
        }
        Ok(json!({ "rows": rows, "cases": n, "valid": valid, "missing": n - valid, "changed": old.map(|_| changed), "exists": old.is_some(), "text": matches!(column, Column::Text(_)), "seed": seed }))
    }

    /// Tools › Settings › Storage (PERF-03): what PrismStatistics keeps on disk besides the user's own files, and
    /// clearing what can go. Recovery copies left by windows that closed or crashed, and temporary files a save left
    /// behind, can be cleared; a project's backup (name.backup.pstat) is the file as it was before the last save, and is
    /// listed but never cleared here. Kept checks of which results are out of date are in memory only.
    fn storage_command(&mut self, command: &str, args: Value) -> Result<Value, String> {
        #[derive(Deserialize)]
        struct A {
            #[serde(default)]
            what: Option<String>,
        }
        let a: A = parse(args)?;
        let size = |p: &Path| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        let mine = self.recovery.as_ref().map(|r| (r.dir.clone(), r.instance.clone(), r.stale_after));
        // Copies left by other windows that are no longer running: a running window renews its copy's files.
        let copies: Vec<PathBuf> = match &mine {
            Some((dir, me, stale)) => std::fs::read_dir(dir)
                .into_iter()
                .flatten()
                .flatten()
                .filter(|e| e.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok()).is_some_and(|age| age.as_secs() > *stale))
                .map(|e| e.path())
                .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("recovery-") && !n.starts_with(&format!("recovery-{me}."))))
                .collect(),
            None => Vec::new(),
        };
        let leftovers = self.path.as_deref().map(project::leftovers).unwrap_or_default();
        if command == "clear_storage" {
            let n = match a.what.as_deref() {
                Some("recovery") => copies.iter().filter(|p| std::fs::remove_file(p).is_ok()).count(),
                Some("leftovers") => leftovers.iter().filter(|p| std::fs::remove_file(p).is_ok()).count(),
                Some("checks") => {
                    self.forget_checks();
                    0
                }
                _ => return Err("Choose what to clear: recovery copies, leftover temporary files, or the kept checks.".into()),
            };
            let mut v = self.storage_command("storage", json!({}))?;
            v["cleared"] = json!(n);
            return Ok(v);
        }
        let backup = self.path.as_deref().map(project::backup_path).filter(|p| p.is_file());
        Ok(json!({
            "recovery": { "folder": mine.as_ref().map(|(d, _, _)| d.display().to_string()), "files": copies.len(), "bytes": copies.iter().map(|p| size(p)).sum::<u64>() },
            "leftovers": { "files": leftovers.len(), "bytes": leftovers.iter().map(|p| size(p)).sum::<u64>() },
            "backup": backup.as_deref().map(|b| json!({ "file": b.file_name().map(|n| n.to_string_lossy().to_string()), "bytes": size(b) })),
        }))
    }

    /// The distinct valid codes of a numeric variable with their labels and counts, for the group picker.
    /// A grouping variable's codes with how many cases each has, as a dialog's group pickers show them: only the cases
    /// Select Cases keeps, and only those with values in the dialog's other variables (`with`), so the n is the one the
    /// analysis will use when it has one outcome.
    fn group_codes(&self, name: &str, with: &[String]) -> Result<Value, String> {
        let p = self.project()?;
        let filter = prism_engine::subset::DataSettings { filter: p.data_settings.filter.clone(), ..Default::default() };
        let selected;
        let ds = if filter.is_empty() {
            &p.dataset
        } else {
            selected = prism_engine::subset::parts(&p.dataset, &filter).map_err(|e| e.to_string())?.remove(0).data;
            &selected
        };
        let var = ds.variable(name).map_err(|e| e.to_string())?;
        let cells = ds.numeric_cells(name).map_err(|e| e.to_string())?;
        let others: Vec<Vec<bool>> = with
            .iter()
            .filter(|w| *w != name)
            .filter_map(|w| {
                let i = ds.find(w)?;
                let v = &ds.variables[i];
                Some(match &ds.columns[i] {
                    prism_engine::model::Column::Numeric(c) => c.iter().map(|x| x.is_some_and(|y| !v.is_user_missing(y))).collect(),
                    prism_engine::model::Column::Text(c) => c.iter().map(|x| x.as_ref().is_some_and(|t| !t.trim().is_empty())).collect(),
                })
            })
            .collect();
        let mut codes: Vec<(f64, usize)> = Vec::new();
        for (r, c) in cells.into_iter().enumerate() {
            if others.iter().any(|o| !o[r]) {
                continue;
            }
            if let NumericCell::Value(v) = c {
                match codes.iter_mut().find(|(k, _)| *k == v) {
                    Some((_, n)) => *n += 1,
                    None => codes.push((v, 1)),
                }
            }
        }
        codes.sort_by(|a, b| a.0.total_cmp(&b.0));
        if codes.len() > 50 {
            return Err(format!("{} has {} different values, which is too many to be a grouping variable.", var.display_name(), codes.len()));
        }
        // A date's code is a count of days or seconds, so it is shown as the date.
        let label = |v: f64| if var.date.is_some() { Some(var.value_text(v)) } else { var.value_label(v).map(str::to_string) };
        Ok(json!(codes.iter().map(|(v, n)| json!({ "code": v, "label": label(*v), "count": n, "date": var.date.is_some() })).collect::<Vec<_>>()))
    }
}

/// A result table as CSV: a header row, then each row; numbers at full precision so they can be worked with further.
fn table_csv(t: &prism_engine::result::Table) -> String {
    use prism_engine::result::Cell;
    // Text that a spreadsheet would read as a formula (=, +, -, @, tab, CR first) is kept as text with an apostrophe.
    let field = |s: &str| {
        let s = if s.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{s}") } else { s.to_string() };
        if s.contains([',', '"', '\n', '\r']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s }
    };
    let mut out = vec![t.columns.iter().map(|c| field(c)).collect::<Vec<_>>().join(",")];
    for row in &t.rows {
        out.push(
            row.iter()
                .map(|c| match c {
                    Cell::Text { text } => field(text),
                    Cell::Number { value, .. } | Cell::Bare { value, .. } | Cell::P { value } if value.is_finite() => format!("{value}"),
                    Cell::Count { value } => value.to_string(),
                    _ => String::new(),
                })
                .collect::<Vec<_>>()
                .join(","),
        );
    }
    out.join("\r\n") + "\r\n"
}

/// PNGs of a result's charts, drawn only for .docx (HTML embeds the SVG, the PDF its outlines).
fn pngs(b: &ResultBundle, format: &str) -> Vec<Vec<u8>> {
    if format != "docx" && format != "tex" {
        return Vec::new();
    }
    b.charts.iter().map(|c| prism_pdf::chart_png(&c.svg, 2.0).unwrap_or_default()).collect()
}

/// Runs an analysis the user asked for, as a job the window can follow and cancel. A cancelled run, or one that failed
/// inside the engine, comes back as an error and leaves the project as it was.
pub(crate) fn run_job(ds: &Dataset, command: &str, args: &Value) -> Result<Vec<(ResultBundle, Option<String>)>, String> {
    let job = prism_engine::job::begin(command);
    let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_analysis(ds, command, args)));
    if job.cancelled() {
        return Err("The analysis was cancelled; nothing was added to the output.".into());
    }
    made.unwrap_or_else(|_| Err("The analysis stopped on an internal error, so it gave no result. The data and the output are unchanged; please report the analysis and its settings.".into()))
}

/// Runs `f` on each item, several at a time (one thread per processor), and returns the answers in order. An item
/// whose `f` panics gets None.
fn parallel<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> Option<R> + Sync) -> Vec<Option<R>> {
    let f = |t: &T| std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(t))).ok().flatten();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(items.len().max(1));
    if threads <= 1 {
        return items.iter().map(f).collect();
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut out: Vec<(usize, Option<R>)> = std::thread::scope(|s| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(|| {
                    let mut mine = Vec::new();
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(item) = items.get(i) else { break };
                        mine.push((i, f(item)));
                    }
                    mine
                })
            })
            .collect();
        workers.into_iter().flat_map(|w| w.join().unwrap_or_default()).collect()
    });
    // Every item has its answer (a panic is caught inside `f`), but go by position all the same.
    out.sort_by_key(|(i, _)| *i);
    let mut answers: Vec<Option<R>> = (0..items.len()).map(|_| None).collect();
    for (i, r) in out {
        answers[i] = r;
    }
    answers
}

/// Runs one analysis command on a dataset and returns its results, without a session: for tests that run an analysis
/// many times (the calibration suite), where opening a project for each run would be most of the time.
#[doc(hidden)]
pub fn run_command(ds: &Dataset, command: &str, args: &Value) -> Result<Vec<ResultBundle>, String> {
    run_analysis(ds, command, args).map(|v| v.into_iter().map(|(b, _)| b).collect())
}

/// Runs one analysis command on a dataset. The same function serves a first run, a rerun and the out-of-date check.
fn run_analysis(ds: &Dataset, command: &str, args: &Value) -> Result<Vec<(ResultBundle, Option<String>)>, String> {
    let settings: prism_engine::subset::DataSettings = args.get("data").map(|d| parse(d.clone())).transpose()?.unwrap_or_default();
    if settings.is_empty() || planning(command) {
        return run_on(ds, command, args);
    }
    let mut out = Vec::new();
    for part in prism_engine::subset::parts(ds, &settings).map_err(|e| e.to_string())? {
        for (mut b, paragraph) in run_on(&part.data, command, args)? {
            if let Some(g) = &part.group {
                b.title = format!("{} ({g})", b.title);
                b.fields.insert("split.group".into(), Field::Text(g.clone()));
            }
            if !part.note.is_empty() {
                b.method_note = format!("{} {}", b.method_note, part.note);
            }
            // The case line counts the whole file, with the cases Select Cases left out as a reason of their own.
            if let Some((cond, n, out)) = &part.selection {
                if *out > 0 && b.cases.total + out == *n {
                    b.cases.total = *n;
                    b.cases.excluded.insert(0, prism_engine::result::Exclusion { reason: format!("not selected by {cond}"), count: *out });
                }
            }
            let paragraph = paragraph.map(|p| match &part.group {
                Some(g) => format!("For the cases with {g}: {p}"),
                None => p,
            });
            out.push((b, paragraph));
        }
    }
    Ok(out)
}

/// Analyses that need no data: planning and simulations.
fn planning(command: &str) -> bool {
    matches!(command, "power" | "doe_design" | "simulation")
}

fn run_on(ds: &Dataset, command: &str, args: &Value) -> Result<Vec<(ResultBundle, Option<String>)>, String> {
    fn spec<T: for<'de> Deserialize<'de>>(args: &Value) -> Result<T, String> {
        parse(args.clone())
    }
    let e = |e: prism_engine::Error| e.to_string();
    let bundles: Vec<ResultBundle> = match command {
        "ttest_independent" => ttest_independent::run(ds, &spec(args)?).map_err(e)?,
        "frequencies" => frequencies::run(ds, &spec(args)?).map_err(e)?,
        "descriptives" => vec![descriptives::run(ds, &spec(args)?).map_err(e)?],
        "ttest_one_sample" => ttest_one_sample::run(ds, &spec(args)?).map_err(e)?,
        "ttest_paired" => ttest_paired::run(ds, &spec(args)?).map_err(e)?,
        "anova_oneway" => anova_oneway::run(ds, &spec(args)?).map_err(e)?,
        "crosstabs" => vec![crosstabs::run(ds, &spec(args)?).map_err(e)?],
        "custom_tables" => vec![prism_engine::analysis::custom_tables::run(ds, &spec(args)?).map_err(e)?],
        "joint_display" => vec![prism_engine::analysis::joint_display::run(ds, &spec(args)?).map_err(e)?],
        "correlation" => correlation::run(ds, &spec(args)?).map_err(e)?,
        "mann_whitney" => rank_tests::mann_whitney(ds, &spec(args)?).map_err(e)?,
        "wilcoxon" => rank_tests::wilcoxon(ds, &spec(args)?).map_err(e)?,
        "kruskal" => rank_tests::kruskal(ds, &spec(args)?).map_err(e)?,
        "regression" => vec![regression::run(ds, &spec(args)?).map_err(e)?],
        "robust_regression" => vec![prism_engine::analysis::robust_regression::run(ds, &spec(args)?).map_err(e)?],
        "mcnemar" => related::mcnemar(ds, &spec(args)?).map_err(e)?,
        "friedman" => vec![related::friedman(ds, &spec(args)?).map_err(e)?],
        "partial_correlation" => vec![partial_correlation::run(ds, &spec(args)?).map_err(e)?],
        "anova_factorial" => vec![anova_factorial::run(ds, &spec(args)?).map_err(e)?],
        "logistic" => vec![logistic::run(ds, &spec(args)?).map_err(e)?],
        "reliability" => vec![reliability::run(ds, &spec(args)?).map_err(e)?],
        "item_analysis" => vec![item_analysis::run(ds, &spec(args)?).map_err(e)?],
        "kirkpatrick" => vec![kirkpatrick::run(ds, &spec(args)?).map_err(e)?],
        "canonical" => vec![canonical::run(ds, &spec(args)?).map_err(e)?],
        // Power analysis plans a study, so it doesn't read the data.
        "power" => vec![power::run(&spec(args)?).map_err(e)?],
        "simulation" => vec![prism_engine::analysis::teaching::simulation(&spec(args)?).map_err(e)?],
        "chart" => graphs::run(ds, &spec(args)?).map_err(e)?,
        "chisq_gof" => vec![classic_np::goodness_of_fit(ds, &spec(args)?).map_err(e)?],
        "binomial" => classic_np::binomial(ds, &spec(args)?).map_err(e)?,
        "runs" => classic_np::runs(ds, &spec(args)?).map_err(e)?,
        "sign_test" => classic_np::sign(ds, &spec(args)?).map_err(e)?,
        "median_test" => classic_np::median_test(ds, &spec(args)?).map_err(e)?,
        "ks2" => classic_np::ks2(ds, &spec(args)?).map_err(e)?,
        "cochran" => vec![related::cochran(ds, &spec(args)?).map_err(e)?],
        "kappa" => vec![agreement::kappa(ds, &spec(args)?).map_err(e)?],
        "fleiss" => vec![agreement::fleiss(ds, &spec(args)?).map_err(e)?],
        "kripp" => vec![agreement::kripp(ds, &spec(args)?).map_err(e)?],
        "icc" => vec![agreement::icc(ds, &spec(args)?).map_err(e)?],
        "explore" => explore::run(ds, &spec(args)?).map_err(e)?,
        "curve" => curve::run(ds, &spec(args)?).map_err(e)?,
        "bootstrap" => vec![bootstrap::run(ds, &spec(args)?).map_err(e)?],
        "rm_anova" => vec![rm_anova::run(ds, &spec(args)?).map_err(e)?],
        "manova" => vec![manova::run(ds, &spec(args)?).map_err(e)?],
        "discriminant" => vec![discriminant::run(ds, &spec(args)?).map_err(e)?],
        "factor" => vec![factor::run(ds, &spec(args)?).map_err(e)?],
        "mediation" => vec![process::mediation(ds, &spec(args)?).map_err(e)?],
        "moderation" => vec![process::moderation(ds, &spec(args)?).map_err(e)?],
        "ordinal_regression" => vec![glm_more::ordinal(ds, &spec(args)?).map_err(e)?],
        "multinomial_regression" => vec![glm_more::multinomial(ds, &spec(args)?).map_err(e)?],
        "count_regression" => vec![glm_more::count(ds, &spec(args)?).map_err(e)?],
        "glm" => vec![prism_engine::analysis::glm::run(ds, &spec(args)?).map_err(e)?],
        "yuen" => trimmed::yuen(ds, &spec(args)?).map_err(e)?,
        "yuen_paired" => trimmed::yuen_paired(ds, &spec(args)?).map_err(e)?,
        "trimmed_anova" => trimmed::t1way(ds, &spec(args)?).map_err(e)?,
        "mixed_model" => vec![mixed::run(ds, &spec(args)?).map_err(e)?],
        "glmm" => vec![prism_engine::analysis::glmm::run(ds, &spec(args)?).map_err(e)?],
        "missing_patterns" => vec![missing::patterns(ds, &spec(args)?).map_err(e)?],
        "mi_regression" => vec![missing::mi_regression(ds, &spec(args)?).map_err(e)?],
        "mi_analysis" => vec![prism_engine::analysis::mi_pool::run(ds, &spec(args)?).map_err(e)?],
        "permutation" => vec![permutation::run(ds, &spec(args)?).map_err(e)?],
        "kaplan_meier" => vec![survival::km(ds, &spec(args)?).map_err(e)?],
        "cox_regression" => vec![survival::cox(ds, &spec(args)?).map_err(e)?],
        "propensity" => vec![prism_engine::analysis::propensity::run(ds, &spec(args)?).map_err(e)?],
        "iv_regression" => vec![prism_engine::analysis::iv::run(ds, &spec(args)?).map_err(e)?],
        "firth_logistic" => vec![prism_engine::analysis::firth::run(ds, &spec(args)?).map_err(e)?],
        "competing_risks" => vec![prism_engine::analysis::competing::run(ds, &spec(args)?).map_err(e)?],
        "roc" => vec![survival::roc(ds, &spec(args)?).map_err(e)?],
        "ts_acf" => vec![timeseries::run_acf(ds, &spec(args)?).map_err(e)?],
        "ts_smooth" => vec![timeseries::run_smooth(ds, &spec(args)?).map_err(e)?],
        "arima" => vec![timeseries::run_arima(ds, &spec(args)?).map_err(e)?],
        "survey_estimates" => vec![survey::estimates(ds, &spec(args)?).map_err(e)?],
        "survey_regression" => vec![survey::regression(ds, &spec(args)?).map_err(e)?],
        "sem" => vec![sem::run(ds, &spec(args)?).map_err(e)?],
        "sem_invariance" => vec![sem::invariance::run(ds, &spec(args)?).map_err(e)?],
        "pls" => vec![pls::run(ds, &spec(args)?).map_err(e)?],
        "lca" => vec![lca::run(ds, &spec(args)?).map_err(e)?],
        "lpa" => vec![lpa::run(ds, &spec(args)?).map_err(e)?],
        "forest" => vec![forest::run(ds, &spec(args)?).map_err(e)?],
        "boost" => vec![boost::run(ds, &spec(args)?).map_err(e)?],
        "meta" => vec![meta::run(ds, &spec(args)?).map_err(e)?],
        "gee" => vec![gee::run(ds, &spec(args)?).map_err(e)?],
        "panel" => vec![panel::run(ds, &spec(args)?).map_err(e)?],
        "pgmm" => vec![dpanel::run(ds, &spec(args)?).map_err(e)?],
        "penalized" => vec![predict::run(ds, &spec(args)?).map_err(e)?],
        "tree" => vec![tree::run(ds, &spec(args)?).map_err(e)?],
        "spc" => vec![spc::run(ds, &spec(args)?).map_err(e)?],
        "doe_design" => vec![doe::run(ds, &spec(args)?).map_err(e)?],
        "doe_effects" => vec![doe::effects(ds, &spec(args)?).map_err(e)?],
        "rsm" => vec![doe::response_surface(ds, &spec(args)?).map_err(e)?],
        "doe_mixture" => vec![doe::mixture(ds, &spec(args)?).map_err(e)?],
        "irt" => vec![irt::run(ds, &spec(args)?).map_err(e)?],
        other => return Err(format!("\"{other}\" is not an analysis.")),
    };
    // An analysis that doesn't show dates as dates says what it counted.
    let dates = if matches!(command, "frequencies" | "descriptives") { Vec::new() } else { prism_engine::dates::kinds(ds, recheck::named(ds, args).unwrap_or_default().into_iter()) };
    let note: String = dates.iter().map(|(name, k)| format!(" {name} is a {}; where its values enter a calculation they are {}.", k.words(), k.counted())).collect();
    Ok(bundles
        .into_iter()
        .map(|mut b| {
            b.method_note.push_str(&note);
            let p = templates::paragraph(&b);
            (b, p)
        })
        .collect())
}

/// True when two results report the same numbers (labels may differ: relabeling never makes a result out of date).
/// After a result is run again or replaced: the record's notes, the testing families and a live report point at
/// the new results, in order, instead of the old.
fn repoint(p: &mut Project, old_ids: &[u32], new_ids: &[u32]) {
    // The record's entries about a result follow it to its new run.
    for op in p.operations.iter_mut().filter(|o| o.command == "note") {
        if let Some(k) = op.args["result"].as_u64().and_then(|r| old_ids.iter().position(|o| u64::from(*o) == r)) {
            if let Some(n) = new_ids.get(k) {
                op.args["result"] = json!(n);
            }
        }
    }
    // So do the tests of a testing family.
    for op in p.operations.iter_mut().filter(|o| o.command == "family") {
        if let Some(members) = op.args["members"].as_array_mut() {
            for m in members.iter_mut() {
                if let Some(k) = m[0].as_u64().and_then(|r| old_ids.iter().position(|o| u64::from(*o) == r)) {
                    if let Some(n) = new_ids.get(k) {
                        m[0] = json!(n);
                    }
                }
            }
        }
    }
    // The report keeps pointing at the same results, now run again; a frozen one keeps its own copies.
    if let Some(rep) = p.report.as_mut().filter(|r| r.frozen.is_none()) {
        rep.blocks.retain_mut(|b| match b {
            ReportBlock::Result { id, .. } => match old_ids.iter().position(|o| o == id).and_then(|k| new_ids.get(k)) {
                Some(n) => {
                    *id = *n;
                    true
                }
                None => !old_ids.contains(id),
            },
            _ => true,
        });
    }
}

fn same_numbers(a: &ResultBundle, b: &ResultBundle) -> bool {
    if a.status != b.status || a.cases != b.cases {
        return false;
    }
    let same = |va: f64, vb: f64| va == vb || (va.is_nan() && vb.is_nan()) || (va - vb).abs() <= 1e-12 * va.abs().max(1.0);
    // A result with no number fields (a chart, a table of counts) is compared by its tables instead, cell by cell,
    // table by table; otherwise editing the data behind a bar chart would never mark it out of date.
    if !b.fields.values().any(|f| matches!(f, Field::Number(_))) {
        use prism_engine::result::Cell;
        let alike = |x: &Cell, y: &Cell| match (x, y) {
            (Cell::Number { value: u, .. } | Cell::Bare { value: u, .. } | Cell::P { value: u }, Cell::Number { value: v, .. } | Cell::Bare { value: v, .. } | Cell::P { value: v }) => same(*u, *v),
            (Cell::Count { value: u }, Cell::Count { value: v }) => u == v,
            (Cell::Text { text: u }, Cell::Text { text: v }) => u == v,
            (Cell::Empty, Cell::Empty) => true,
            _ => false,
        };
        return b.tables.iter().all(|tb| {
            a.tables.iter().find(|ta| ta.id == tb.id).is_some_and(|ta| {
                ta.rows.len() == tb.rows.len() && ta.rows.iter().zip(&tb.rows).all(|(ra, rb)| ra.len() == rb.len() && ra.iter().zip(rb).all(|(x, y)| alike(x, y)))
            })
        });
    }
    // Every number the stored result (`b`) holds must come out the same. A statistic a later version adds (one the
    // stored result never had) doesn't make it out of date: its numbers are still right.
    b.fields.iter().all(|(k, vb)| match (vb, a.fields.get(k)) {
        (Field::Number(vb), Some(Field::Number(va))) => same(*va, *vb),
        (Field::Number(_), _) => false,
        _ => true,
    })
}

/// Today's date where the user is, as "November 11, 2026", for the document header and a frozen report.
fn today() -> String {
    chrono::Local::now().format("%B %-d, %Y").to_string()
}

fn parse<T: for<'de> Deserialize<'de>>(args: Value) -> Result<T, String> {
    serde_json::from_value(args).map_err(|e| format!("Bad arguments: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> Session {
        let mut s = Session::new();
        let text = "g,y\n1,3\n1,4\n1,6\n2,5\n2,7\n2,9\n9,1\n";
        s.handle("open_text", json!({ "name": "demo.csv", "text": text })).unwrap();
        s.handle("update_variable", json!({ "name": "g", "value_labels": [{ "value": 1.0, "label": "A" }, { "value": 2.0, "label": "B" }], "missing_values": [9.0] })).unwrap();
        s
    }

    #[test]
    fn data_settings_travel_with_each_analysis() {
        let mut s = session();
        s.handle("open_text", json!({ "name": "w.csv", "text": "g,y,w
1,3,1
1,4,2
1,6,1
2,5,1
2,7,3
2,9,1
1,2,0
" })).unwrap();
        let before = s.handle("descriptives", json!({ "variables": ["y"] })).unwrap();
        assert_eq!(before[0]["bundle"]["cases"]["analyzed"], 7);
        s.handle("set_data_settings", json!({ "filter": "y > 2", "weight": "w", "split": "g" })).unwrap();
        let split = s.handle("descriptives", json!({ "variables": ["y"] })).unwrap();
        assert_eq!(split.as_array().unwrap().len(), 2);
        assert!(split[0]["bundle"]["title"].as_str().unwrap().ends_with("(g = 1)"));
        // g = 1 keeps y 3, 4 (twice), 6: four weighted cases; y = 2 is filtered out and has weight 0 anyway.
        assert_eq!(split[0]["bundle"]["cases"]["analyzed"], 4);
        assert!(split[0]["paragraph"].as_str().unwrap_or("For the cases with g = 1").starts_with("For the cases with g = 1"));
        // The earlier result keeps its own settings, so it isn't out of date; the new ones aren't either.
        let all = s.handle("results", json!({})).unwrap();
        assert!(all.as_array().unwrap().iter().all(|r| r["stale"] == false), "{all}");
        let script = rscript::script(s.project().unwrap());
        assert!(script.contains("x <- x[with(x, `y` > 2.0) %in% TRUE, ]"), "{script}");
        assert!(script.contains("for (grp in sort(unique(na.omit(x[[\"g\"]]))))"), "{script}");
        // Turning everything off.
        s.handle("set_data_settings", json!({})).unwrap();
        assert_eq!(s.handle("data_settings", json!({})).unwrap(), json!({}));
        assert!(s.handle("set_data_settings", json!({ "weight": "nosuch" })).is_err());
        // Select Cases counts what a condition keeps, before and after it is applied.
        let total = s.handle("selected_cases", json!({})).unwrap()["total"].as_u64().unwrap();
        assert_eq!(s.handle("selected_cases", json!({})).unwrap()["selected"].as_u64().unwrap(), total);
        let some = s.handle("selected_cases", json!({ "filter": "y > 4" })).unwrap();
        assert!(some["selected"].as_u64().unwrap() < total, "{some}");
        assert!(s.handle("selected_cases", json!({ "filter": "nosuch > 1" })).is_err());
        // Data View asks which rows are left out: they and the kept ones make up every row.
        let rows = s.handle("selected_cases", json!({ "filter": "y > 4", "rows": true })).unwrap();
        assert_eq!(rows["excluded"].as_array().unwrap().len() as u64 + some["selected"].as_u64().unwrap(), total);
    }

    #[test]
    fn compute_recode_and_scale_are_recorded() {
        let mut s = session();
        let c = s.handle("compute_variable", json!({ "target": "y2", "formula": "y * 2", "label": "Doubled" })).unwrap();
        assert_eq!(c["report"]["valid"], 7);
        // g's code 9 is user-missing, so the formula sees NA there.
        let c = s.handle("compute_variable", json!({ "target": "g10", "formula": "g * 10" })).unwrap();
        assert_eq!(c["report"]["missing"], 1);
        let rc = s.handle("recode", json!({ "variables": ["y"], "rules": [{ "from": { "kind": "range", "hi": 4 }, "to": { "kind": "value", "value": 0 } }, { "from": { "kind": "else" }, "to": { "kind": "value", "value": 1 } }], "into": ["high"], "value_labels": [{ "value": 1, "label": "High" }, { "value": 0, "label": " " }] })).unwrap();
        let high = s.project.as_ref().unwrap().dataset.variable("high").unwrap();
        assert_eq!(high.value_labels, vec![prism_engine::model::ValueLabel { value: 1.0, label: "High".into() }], "a blank label is not set");
        assert_eq!(rc["report"]["names"][0], "high");
        let sc = s.handle("scale_score", json!({ "target": "both", "items": ["y", "y2"], "reverse": ["y"], "scale_min": 0, "scale_max": 10 })).unwrap();
        assert_eq!(sc["report"]["valid"], 7);
        assert!(s.handle("compute_variable", json!({ "target": "y2", "formula": "1" })).unwrap_err().contains("already a variable"));
        // In place: unmatched values stay.
        s.handle("recode", json!({ "variables": ["y"], "rules": [{ "from": { "kind": "value", "value": 3 }, "to": { "kind": "value", "value": 30 } }] })).unwrap();
        let script = rscript::script(s.project().unwrap());
        assert!(script.contains("d[[\"y2\"]] <- with(prep(d)"), "{script}");
        assert!(script.contains("rowSums(!is.na(it)) >= 2"), "{script}");
        assert!(script.contains("hit <- !done & (!miss & old <= 4)"), "{script}");
        // Scripts may use them.
        let ran = script::run(&mut s, "compute_variable {\"target\": \"y3\", \"formula\": \"y + 1\"}");
        assert!(ran["error"].is_null(), "{ran}");
    }

    #[test]
    fn network_paths_are_refused_and_scripts_never_replace_files_unasked() {
        let mut s = session();
        for unc in [r"\\host\share\x.csv", r"\\?\C:\x.csv", r"\\.\C:\x.csv", "//host/share/x.csv", r"\??\C:\x.csv"] {
            for (command, args) in [
                ("open_file", json!({ "path": unc })),
                ("append_cases", json!({ "path": unc })),
                ("merge_variables", json!({ "path": unc, "keys": ["g"] })),
                ("inspect_file", json!({ "path": unc })),
                ("open_project", json!({ "path": unc })),
                ("export", json!({ "format": "html", "path": unc })),
                ("save_project", json!({ "path": unc })),
            ] {
                let e = s.handle(command, args).unwrap_err();
                assert!(e.contains("network or device path"), "{command} {unc}: {e}");
            }
        }
        assert!(s.handle("open_file", json!({ "path": "C:data.csv" })).unwrap_err().contains("no folder after the drive letter"));

        // A script lists what it would write; it replaces an existing file only when the user agreed to that file.
        let dir = std::env::temp_dir().join(format!("prism-script-out-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("report.html");
        std::fs::write(&out, "mine").unwrap();
        let text = format!("descriptives {{\"variables\": [\"y\"]}}\nexport {}", json!({ "format": "html", "path": dir.join("report").to_string_lossy() }));
        let listed = s.handle("script_outputs", json!({ "text": text })).unwrap();
        assert_eq!(listed[0]["path"], out.to_string_lossy().as_ref());
        assert_eq!((listed[0]["line"].as_u64(), listed[0]["exists"].as_bool()), (Some(2), Some(true)));
        let r = s.handle("run_script", json!({ "text": text })).unwrap();
        assert!(r["error"]["message"].as_str().unwrap().contains("already exists"), "{r}");
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "mine", "not replaced");
        let r = s.handle("run_script", json!({ "text": text, "replace": [out.to_string_lossy()] })).unwrap();
        assert!(r["error"].is_null(), "{r}");
        assert!(std::fs::read_to_string(&out).unwrap().contains("<!doctype html>"));
        // From the window itself, an export replaces a file as asked.
        s.handle("export", json!({ "format": "html", "path": out.to_string_lossy() })).unwrap();
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_project_whose_data_dont_add_up_is_refused() {
        let s = session();
        let dir = std::env::temp_dir().join(format!("prism-uneven-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (k, damage) in [
            |p: &mut prism_engine::project::Project| p.dataset.columns[0] = prism_engine::Column::Numeric(vec![Some(1.0)]),
            |p: &mut prism_engine::project::Project| p.dataset.variables[1].name = "g".into(),
            |p: &mut prism_engine::project::Project| p.dataset.variables[1].name = "x\"); system('calc')".into(),
            |p: &mut prism_engine::project::Project| p.dataset.columns.pop().map(|_| ()).unwrap_or(()),
        ]
        .into_iter()
        .enumerate()
        {
            let mut p = s.project.clone().unwrap();
            damage(&mut p);
            let path = dir.join(format!("bad{k}.pstat"));
            std::fs::write(&path, prism_engine::project::to_bytes(&p).unwrap()).unwrap();
            let e = Session::new().handle("open_project", json!({ "path": path.to_string_lossy() })).unwrap_err();
            assert!(e.contains("damaged"), "{k}: {e}");
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn chart_pictures_from_a_project_file_are_not_trusted() {
        use base64::Engine as _;
        let dir = std::env::temp_dir().join(format!("prism-evil-chart-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let secret = dir.join("secret.png");
        std::fs::write(&secret, b"not really a png").unwrap();
        let mut s = session();
        s.handle("chart", json!({ "kind": "histogram", "variables": ["y"] })).unwrap();
        s.handle("chart", json!({ "kind": "boxplot", "variables": ["y"] })).unwrap();
        {
            let p = s.project.as_mut().unwrap();
            p.results[0].bundle.charts[0].svg = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100"><script>alert(1)</script><foreignObject><div xmlns="http://www.w3.org/1999/xhtml">x</div></foreignObject><image href="{}" width="10" height="10"/><image href="\\host\x.png"/><rect width="10" height="10"/></svg>"##,
                secret.display()
            );
            p.results[1].bundle.charts[0].svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100000" height="100000"><rect width="10" height="10"/></svg>"#.into();
        }
        let path = dir.join("evil.pstat");
        std::fs::write(&path, prism_engine::project::to_bytes(s.project.as_ref().unwrap()).unwrap()).unwrap();
        let mut t = Session::new();
        t.handle("open_project", json!({ "path": path.to_string_lossy() })).unwrap();
        let results = t.handle("results", json!({})).unwrap();
        let svg = results[0]["bundle"]["charts"][0]["svg"].as_str().unwrap().to_string();
        assert!(svg.contains("<rect") && !svg.contains("script") && !svg.contains("foreignObject") && !svg.contains("image"), "{svg}");
        assert_eq!(results[1]["bundle"]["charts"].as_array().map_or(0, Vec::len), 0, "a chart declaring a huge size is left out");
        for format in ["html", "docx", "pdf"] {
            let out = t.handle("export", json!({ "format": format })).unwrap();
            let bytes = base64::engine::general_purpose::STANDARD.decode(out["base64"].as_str().unwrap()).unwrap();
            let text = if format == "docx" {
                let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
                (0..z.len()).map(|i| { let mut e = z.by_index(i).unwrap(); let mut s = Vec::new(); std::io::Read::read_to_end(&mut e, &mut s).unwrap(); String::from_utf8_lossy(&s).into_owned() }).collect::<String>()
            } else {
                String::from_utf8_lossy(&bytes).into_owned()
            };
            for bad in ["<script", "foreignObject", "secret.png", "not really a png", "\\\\host"] {
                assert!(!text.contains(bad), "{format} export holds {bad}");
            }
            if format == "html" {
                assert!(text.contains("Content-Security-Policy"), "html export has a CSP");
            }
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    /// The exported report, as .docx and as a web page, against the core's accessibility rules (A11Y-1, tag
    /// a11y-v0.1.0): no rule fails and nothing is left to review. (PDFs are not read by those rules yet; the PDF/UA check is the owner's.)
    #[test]
    fn exported_reports_pass_the_shared_accessibility_rules() {
        use base64::Engine as _;
        let mut s = session();
        s.handle("descriptives", json!({ "variables": ["y"] })).unwrap();
        s.handle("ttest_independent", json!({ "test_variables": ["y"], "grouping_variable": "g", "groups": [1.0, 2.0] })).unwrap();
        s.handle("chart", json!({ "kind": "histogram", "variables": ["y"] })).unwrap();
        for format in ["html", "docx"] {
            let out = s.handle("export", json!({ "format": format })).unwrap();
            let bytes = base64::engine::general_purpose::STANDARD.decode(out["base64"].as_str().unwrap()).unwrap();
            if let Ok(dir) = std::env::var("PRISM_A11Y_OUT") {
                std::fs::write(std::path::Path::new(&dir).join(format!("report.{format}")), &bytes).unwrap();
            }
            let report = openstage_a11y::check_bytes(&format!("report.{format}"), &bytes, &Default::default()).unwrap();
            let failed: Vec<String> = report.findings.iter().filter(|f| matches!(f.status, openstage_a11y::Status::Fail | openstage_a11y::Status::NeedsReview)).map(|f| format!("{} {:?}: {}", f.rule, f.at, f.message)).collect();
            assert!(failed.is_empty(), "{format} export fails or needs review under A11Y-1:
{}", failed.join("
"));
        }
    }

    #[test]
    fn one_figure_or_table_is_saved_on_its_own() {
        use base64::Engine as _;
        let mut s = session();
        let t = s.handle("ttest_independent", json!({ "test_variables": ["y"], "grouping_variable": "g", "groups": [1.0, 2.0] })).unwrap();
        let id = t[0]["id"].as_u64().unwrap();
        let table = t[0]["bundle"]["tables"][1]["id"].as_str().unwrap().to_string();
        let csv = s.handle("export_item", json!({ "id": id, "item": table, "format": "csv" })).unwrap();
        let text = String::from_utf8(base64::engine::general_purpose::STANDARD.decode(csv["base64"].as_str().unwrap()).unwrap()).unwrap();
        assert!(text.starts_with("Test,t,df,p (two-sided)"), "{text}");
        let t = prism_engine::result::Table {
            id: "x".into(),
            title: "x".into(),
            columns: vec!["=HYPERLINK(\"x\")".into(), "a".into()],
            rows: vec![vec![prism_engine::result::Cell::Text { text: "+cmd|' /C calc'!A0".into() }, prism_engine::result::Cell::Number { value: -2.5, decimals: 2 }], vec![prism_engine::result::Cell::Text { text: "@SUM(1)".into() }, prism_engine::result::Cell::Text { text: "-x".into() }]],
            footnotes: vec![],
        };
        assert_eq!(table_csv(&t), "\"'=HYPERLINK(\"\"x\"\")\",a\r\n'+cmd|' /C calc'!A0,-2.5\r\n'@SUM(1),'-x\r\n", "formulas stay text; numbers stay numbers");
        assert!(text.lines().nth(1).unwrap().split(',').nth(1).unwrap().len() > 6, "numbers at full precision: {text}");
        assert!(csv["file_name"].as_str().unwrap().ends_with(".csv"));
        let h = s.handle("chart", json!({ "kind": "histogram", "variables": ["y"] })).unwrap();
        let (hid, chart) = (h[0]["id"].as_u64().unwrap(), h[0]["bundle"]["charts"][0]["id"].as_str().unwrap().to_string());
        let svg = s.handle("export_item", json!({ "id": hid, "item": chart, "format": "svg" })).unwrap();
        assert!(String::from_utf8(base64::engine::general_purpose::STANDARD.decode(svg["base64"].as_str().unwrap()).unwrap()).unwrap().contains("<svg"));
        let dir = std::env::temp_dir().join(format!("prism-item-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("hist.png");
        s.handle("export_item", json!({ "id": hid, "item": chart, "format": "png", "path": path.to_string_lossy() })).unwrap();
        assert_eq!(&std::fs::read(&path).unwrap()[1..4], b"PNG");
        std::fs::remove_dir_all(&dir).ok();
        assert!(s.handle("export_item", json!({ "id": 999, "item": chart, "format": "png" })).is_err());
    }

    #[test]
    fn find_cells_by_value_and_label() {
        let mut s = session();
        let f = s.handle("find", json!({ "text": "1", "whole": true })).unwrap();
        // g is 1 in three cases; y is 1 once (the case whose g is the missing code 9).
        assert_eq!(f["total"], 4);
        assert_eq!(f["matches"][0], json!({ "row": 0, "name": "g" }));
        let f = s.handle("find", json!({ "text": "9", "variable": "g" })).unwrap();
        assert_eq!(f["matches"], json!([{ "row": 6, "name": "g" }]), "user-missing codes are found");
        assert_eq!(s.handle("find", json!({ "text": "b" })).unwrap()["total"], 0, "labels only when asked");
        assert_eq!(s.handle("find", json!({ "text": "b", "labels": true, "whole": true })).unwrap()["total"], 3);
        assert!(s.handle("find", json!({ "text": " " })).is_err());
        assert!(s.handle("find", json!({ "text": "1", "variable": "nosuch" })).is_err());
    }

    #[test]
    fn dialog_counts_are_the_cases_the_analysis_uses() {
        // A category's n in a dialog (reference category, event, two groups) counts only cases with values in the
        // dialog's other variables and kept by Select Cases, not the whole file (PS-78, PS-101, PS-182).
        let mut s = Session::new();
        s.handle("open_text", json!({ "name": "c.csv", "text": "g,y,x\n1,3,\n1,4,1\n1,6,2\n2,5,3\n2,7,\n2,9,4\n2,8,5\n" })).unwrap();
        let n = |s: &mut Session, with: Value| -> Vec<u64> { s.handle("group_codes", json!({ "name": "g", "with": with })).unwrap().as_array().unwrap().iter().map(|c| c["count"].as_u64().unwrap()).collect() };
        assert_eq!(n(&mut s, json!([])), [3, 4]);
        assert_eq!(n(&mut s, json!(["y", "x"])), [2, 3]);
        s.handle("set_data_settings", json!({ "filter": "y > 4" })).unwrap();
        assert_eq!(n(&mut s, json!(["y", "x"])), [1, 3]);
    }

    #[test]
    fn open_label_and_run() {
        let mut s = session();
        let codes = s.handle("group_codes", json!({ "name": "g" })).unwrap();
        assert_eq!(codes.as_array().unwrap().len(), 2);
        let out = s.handle("ttest_independent", json!({ "test_variables": ["y"], "grouping_variable": "g", "groups": [1.0, 2.0] })).unwrap();
        assert_eq!(out[0]["bundle"]["cases"]["analyzed"], 6);
        assert!(out[0]["paragraph"].as_str().unwrap().contains("A and B groups"));
        let rows = s.handle("rows", json!({ "start": 6, "count": 10 })).unwrap();
        assert_eq!(rows["rows"][0][0]["missing"], 9.0);
        assert!(s.handle("nope", json!({})).is_err());
        let f = s.handle("frequencies", json!({ "variables": ["g"] })).unwrap();
        let d = s.handle("descriptives", json!({ "variables": ["y"] })).unwrap();
        let ids = json!([f[0]["id"], d[0]["id"]]);
        let p = s.handle("participants", json!({ "ids": ids })).unwrap();
        assert!(p["paragraph"].as_str().unwrap().starts_with("The sample included 7 participants. For g, 42.9% A (*n* = 3)"), "{p}");
    }

    #[test]
    fn dates_are_shown_typed_found_and_drawn_as_dates() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../prism-engine/tests/reference/dates.sav");
        let mut s = Session::default();
        let b64 = base64::engine::general_purpose::STANDARD.encode(std::fs::read(file).unwrap());
        let r = s.handle("open_bytes", json!({ "file_name": "dates.sav", "base64": b64 })).unwrap();
        assert_eq!((&r["dataset"]["variables"][0]["date"], &r["dataset"]["variables"][0]["type"]), (&json!("date"), &json!("numeric")));
        // Data View: the text, and typing it back.
        let rows = s.handle("rows", json!({ "start": 0, "count": 5 })).unwrap();
        assert_eq!(rows["rows"][0], json!(["2026-01-05", "2026-01-05T14:30:05", "14:30:05"]));
        assert_eq!(rows["rows"][4], json!([null, null, null]));
        let row = s.handle("set_cell", json!({ "row": 0, "name": "t", "value": "2026-01-05 15:00" })).unwrap();
        assert_eq!(row["rows"][0][1], "2026-01-05T15:00:00");
        assert!(s.handle("set_cell", json!({ "row": 0, "name": "d", "value": "20458" })).unwrap_err().contains("Type it as 2026-01-05"));
        assert_eq!(s.handle("find", json!({ "text": "2026-01" })).unwrap()["total"], 3);
        let op = s.project.as_ref().unwrap().operations.last().unwrap().clone();
        assert_eq!((op.command.as_str(), &op.args["old"]), ("set_cell", &json!("2026-01-05T14:30:05")));
        s.handle("undo", json!({})).unwrap();
        // Group codes and category tables.
        let codes = s.handle("group_codes", json!({ "name": "d" })).unwrap();
        assert_eq!((&codes[0]["label"], &codes[0]["date"]), (&json!("1583-01-01"), &json!(true)));
        let f = s.handle("frequencies", json!({ "variables": ["d"] })).unwrap();
        assert!(f.to_string().contains("2024-02-29") && !f[0]["bundle"]["tables"].to_string().contains("19782"), "{f}");
        // Charts have dates on their axes, and the pictures pass the cleaning a project's are put through.
        for args in [json!({ "kind": "histogram", "variables": ["d"], "normal": true }), json!({ "kind": "boxplot", "variables": ["t"] }), json!({ "kind": "scatter", "x": "d", "y": "t", "line": true }), json!({ "kind": "boxplot", "variables": ["h"] })] {
            let out = s.handle("chart", args.clone()).unwrap();
            let b = &out[0]["bundle"];
            assert_eq!(b["status"]["state"], "ok", "{args}: {out}");
            let svg = b["charts"][0]["svg"].as_str().unwrap();
            if args["variables"][0] != "h" {
                assert!(svg.contains(">2000<"), "{args}: {svg}");
            } else {
                assert!(svg.contains(":00<"), "{svg}");
            }
            let clean = prism_engine::svg_clean::clean(svg).expect("the engine's own parts");
            assert_eq!(clean.matches("<text").count(), svg.matches("<text").count(), "{args}");
            assert!(b["method_note"].as_str().unwrap().contains("where its values enter a calculation"), "{args}");
        }
        assert!(s.handle("chart", json!({ "kind": "boxplot", "variables": ["d", "t"] })).unwrap_err().contains("different kinds of dates"));
        // An analysis of numbers says what it counted.
        let r = s.handle("correlation", json!({ "variables": ["d", "h"] })).unwrap();
        let note = r[0]["bundle"]["method_note"].as_str().unwrap();
        assert!(note.contains("d is a date; where its values enter a calculation they are the number of days since 1970-01-01.") && note.contains("h is a time;"), "{note}");
        // Saved, opened again, and up to date.
        let path = std::env::temp_dir().join(format!("prism-dates-{}.pstat", std::process::id()));
        s.handle("save_project", json!({ "path": path.to_string_lossy() })).unwrap();
        let mut again = Session::default();
        again.handle("open_project", json!({ "path": path.to_string_lossy() })).unwrap();
        assert_eq!(again.project.as_ref().unwrap().dataset, s.project.as_ref().unwrap().dataset);
        assert!(again.handle("results", json!({})).unwrap().as_array().unwrap().iter().all(|r| r["stale"] == false));
        let _ = std::fs::remove_file(&path);
        // The R script reads the same numbers from the same file.
        s.handle("compute_variable", json!({ "target": "late", "formula": "d >= \"2024-02-29\"" })).unwrap();
        s.handle("date_parts", json!({ "variable": "t", "source": "text_ymd", "parts": ["year", "hour", "date"] })).unwrap();
        let script = rscript::script(s.project.as_ref().unwrap());
        assert!(script.contains("`d` >= 19782") && script.contains("\"datetime\")") && script.contains("floor(dd)"), "{script}");
        if let Ok(out) = std::env::var("PRISM_WRITE_DATES") {
            std::fs::write(std::path::Path::new(&out).join("dates.R"), format!("{script}\nprint(d[[\"late\"]]); print(d[[\"t_year\"]]); print(d[[\"t_hour\"]]); print(d[[\"t_date\"]])\n")).unwrap();
        }
    }

    /// One run of every analysis, on variables g and g2 (codes 1 and 2) and y.
    fn every_call() -> Vec<(&'static str, Value)> {
        vec![
            ("ttest_one_sample", json!({ "test_variables": ["y"], "test_value": 5 })),
            ("ttest_paired", json!({ "pairs": [["g", "y"]] })),
            ("anova_oneway", json!({ "dependent": ["y"], "factor": "g", "post_hoc": "tukey" })),
            ("crosstabs", json!({ "row": "g", "column": "g2" })),
            ("correlation", json!({ "variables": ["g", "y"] })),
            ("mann_whitney", json!({ "test_variables": ["y"], "grouping_variable": "g", "groups": [1.0, 2.0] })),
            ("wilcoxon", json!({ "pairs": [["g", "y"]] })),
            ("kruskal", json!({ "dependent": ["y"], "factor": "g", "post_hoc": "dunn" })),
            ("regression", json!({ "dependent": "y", "factors": [{ "name": "g" }] })),
            ("crosstabs", json!({ "row": "g", "column": "g2", "fisher": true })),
            ("mcnemar", json!({ "pairs": [["g", "g2"]] })),
            ("friedman", json!({ "variables": ["g", "g2", "y"] })),
            ("partial_correlation", json!({ "variables": ["g", "y"], "controls": ["g2"] })),
            ("anova_factorial", json!({ "dependent": "y", "factors": ["g", "g2"] })),
            ("logistic", json!({ "dependent": "g", "covariates": ["y"] })),
            ("firth_logistic", json!({ "dependent": "g", "covariates": ["y"] })),
            ("propensity", json!({ "treatment": "g2", "covariates": ["y"], "outcome": "y" })),
            ("iv_regression", json!({ "dependent": "y", "endogenous": ["g"], "instruments": ["g2"] })),
            ("reliability", json!({ "items": ["g", "g2", "y"], "reverse": ["g2"] })),
            ("item_analysis", json!({ "items": ["g", "g2", "y"], "scored": true })),
            ("kirkpatrick", json!({ "reaction": ["g", "g2"], "learning": [{ "pre": "g", "post": "y" }] })),
            ("canonical", json!({ "set1": ["g", "g2"], "set2": ["y"] })),
            ("chisq_gof", json!({ "variable": "g2" })),
            ("binomial", json!({ "variables": ["g2"] })),
            ("runs", json!({ "variables": ["y"] })),
            ("sign_test", json!({ "pairs": [["g", "y"]] })),
            ("median_test", json!({ "dependent": ["y"], "factor": "g2" })),
            ("ks2", json!({ "test_variables": ["y"], "grouping_variable": "g", "groups": [1.0, 2.0] })),
            ("cochran", json!({ "variables": ["g", "g2"] })),
            ("kappa", json!({ "rater1": "g", "rater2": "g2" })),
            ("fleiss", json!({ "raters": ["g", "g2"] })),
            ("kripp", json!({ "raters": ["g", "g2", "y"], "metric": "interval" })),
            ("icc", json!({ "raters": ["g", "g2", "y"] })),
            ("explore", json!({ "dependent": ["y"], "factor": "g" })),
            ("kaplan_meier", json!({ "time": "y", "status": "g", "events": [2], "group": "g2" })),
            ("sem", json!({ "model": "y ~ g + g2" })),
            ("survey_estimates", json!({ "variables": ["y"], "weight": "g" })),
            ("ts_acf", json!({ "variable": "y" })),
            ("arima", json!({ "variable": "y", "p": 1 })),
            ("roc", json!({ "variables": ["y"], "state": "g", "positive": 2 })),
            ("permutation", json!({ "test": "anova", "variables": ["y"], "group": "g", "resamples": 500 })),
            ("missing_patterns", json!({ "variables": ["g", "y"] })),
            ("yuen", json!({ "test_variables": ["y"], "grouping_variable": "g", "groups": [1.0, 2.0] })),
            ("robust_regression", json!({ "dependent": "y", "covariates": ["g2"] })),
            ("trimmed_anova", json!({ "dependent": ["y"], "factor": "g" })),
            ("count_regression", json!({ "dependent": "g", "covariates": ["y"] })),
            ("glm", json!({ "dependent": "y", "covariates": ["g2"], "family": "gamma", "link": "log" })),
            ("gee", json!({ "dependent": "y", "covariates": ["g2"], "cluster": "g" })),
            ("competing_risks", json!({ "time": "y", "status": "g", "events": [1], "competing": [2], "covariates": ["g2"] })),
            ("glmm", json!({ "dependent": "y", "covariates": ["g2"], "group": "g", "family": "poisson" })),
            ("penalized", json!({ "dependent": "y", "covariates": ["g", "g2"], "folds": 3 })),
            ("tree", json!({ "dependent": "y", "predictors": ["g", "g2"], "minsplit": 4, "folds": 3 })),
            ("spc", json!({ "chart": "imr", "measures": ["y"] })),
            ("mediation", json!({ "x": "g", "mediators": ["g2"], "y": "y", "resamples": 200 })),
            ("moderation", json!({ "x": "g", "w": "g2", "y": "y" })),
            ("factor", json!({ "variables": ["y", "g", "g2"], "extraction": "pca", "factors": 1 })),
            ("manova", json!({ "dependent": ["y", "g2"], "factor": "g" })),
            ("discriminant", json!({ "group": "g", "variables": ["y", "g2"] })),
            ("rm_anova", json!({ "measures": ["g", "g2", "y"], "post_hoc": "holm" })),
            ("bootstrap", json!({ "statistic": "median", "variables": ["y"], "resamples": 200 })),
            ("curve", json!({ "dependent": ["y"], "independent": "g", "models": ["linear", "quadratic"] })),
            ("crosstabs", json!({ "row": "g", "column": "g2", "risk": true, "ordinal": true })),
            ("chart", json!({ "kind": "histogram", "variables": ["y"] })),
            ("chart", json!({ "kind": "boxplot", "variables": ["y"], "group": "g" })),
            ("chart", json!({ "kind": "bar", "variables": ["g"] })),
            ("chart", json!({ "kind": "scatter", "x": "g2", "y": "y" })),
            ("chart", json!({ "kind": "qq", "variables": ["y"] })),
            ("regression", json!({ "dependent": "y", "covariates": ["g2"], "factors": [], "plots": true })),
        ]
    }

    #[test]
    fn a_paragraph_says_what_was_excluded_at_most_once() {
        let mut s = session();
        // Cases empty in each variable, so every way of leaving cases out is used.
        s.handle("open_text", json!({ "name": "gaps.csv", "text": "g,g2,y\n1,1,3\n1,2,4\n1,1,6\n2,2,5\n2,1,7\n2,2,9\n2,2,8\n,1,5\n1,,6\n2,1,\n1,2,\n" })).unwrap();
        let (mut said, mut checked) = (0, 0);
        let mut calls = every_call();
        calls.push(("ttest_independent", json!({ "test_variables": ["y"], "grouping_variable": "g", "groups": [1.0, 2.0] })));
        for (command, args) in calls {
            let Ok(out) = s.handle(command, args) else { continue };
            for item in out.as_array().unwrap() {
                let Some(p) = item["paragraph"].as_str() else { continue };
                checked += 1;
                let n = p.matches("excluded from this analysis").count();
                let left_out = item["bundle"]["cases"]["total"].as_u64() > item["bundle"]["cases"]["analyzed"].as_u64();
                assert_eq!(n, usize::from(left_out), "{command}: {p}");
                assert!(p.matches("excluded").count() <= 1, "{command}: {p}");
                said += n;
            }
        }
        assert!(checked > 40 && said > 20, "{checked} paragraphs, {said} with excluded cases");
    }

    #[test]
    fn every_preview_analysis_runs_and_reruns() {
        let mut s = session();
        let calls = every_call();
        s.handle("open_text", json!({ "name": "demo.csv", "text": "g,g2,y
1,1,3
1,2,4
1,1,6
2,2,5
2,1,7
2,2,9
2,2,8
" })).unwrap();
        for (command, args) in calls {
            let out = s.handle(command, args).unwrap_or_else(|e| panic!("{command}: {e}"));
            assert_eq!(out[0]["bundle"]["status"]["state"], "ok", "{command}: {out}");
            assert!(command == "chart" || out[0]["paragraph"].is_string(), "{command} has no paragraph");
        }
        let all = s.handle("results", json!({})).unwrap();
        assert!(all.as_array().unwrap().iter().all(|r| r["stale"] == false));
        // Every picture the engine draws comes through the cleaning of pictures read from a project, element for element.
        let mut pictures = 0;
        for r in all.as_array().unwrap() {
            for c in r["bundle"]["charts"].as_array().into_iter().flatten() {
                let svg = c["svg"].as_str().unwrap();
                let clean = prism_engine::svg_clean::clean(svg).unwrap_or_else(|| panic!("{} was refused", r["bundle"]["title"]));
                for tag in ["<rect", "<line", "<text", "<path", "<polyline", "<polygon", "<circle", "<ellipse", "<g", "<marker", "data-param", "marker-end"] {
                    assert_eq!(svg.matches(tag).count(), clean.matches(tag).count(), "{tag} in {}", r["bundle"]["title"]);
                }
                pictures += 1;
            }
        }
        assert!(pictures >= 8, "{pictures} pictures");
        let again = s.handle("rerun", json!({ "id": all[2]["id"] })).unwrap();
        assert_eq!(again.as_array().unwrap().len(), all.as_array().unwrap().len());
    }

    #[test]
    fn a_design_opens_as_data_with_its_summary() {
        let mut s = Session::default();
        let reply = s
            .handle("create_design", json!({ "kind": "fractional", "runs": 8, "factors": [{ "name": "temp", "low": 150.0, "high": 180.0 }, { "name": "time" }, { "name": "conc" }, { "name": "speed" }, { "name": "rate" }], "randomize": true, "seed": 3, "response": "yield" }))
            .unwrap();
        assert_eq!(reply["dataset"]["rows"], 8);
        let names: Vec<&str> = reply["dataset"]["variables"].as_array().unwrap().iter().map(|v| v["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["run", "std_order", "temp", "time", "conc", "speed", "rate", "yield"]);
        assert_eq!(reply["outputs"][0]["bundle"]["fields"]["resolution"], 3.0);
        assert!(reply["outputs"][0]["bundle"]["fields"]["alias.main"].as_str().unwrap().starts_with("temp="));
        // The temperature column holds the actual settings.
        let rows = s.handle("rows", json!({ "start": 0, "count": 8 })).unwrap();
        assert!(rows.to_string().contains("150") && rows.to_string().contains("180"), "{rows}");
    }

    #[test]
    fn power_runs_without_data_and_moves_into_the_opened_data() {
        let mut s = Session::default();
        let out = s.handle("power", json!({ "test": "independent", "effect_size": 0.5 })).unwrap();
        assert_eq!(out[0]["bundle"]["fields"]["n"], 64.0);
        assert_eq!(s.state()["has_data"], false);
        s.handle("open_text", json!({ "name": "demo.csv", "text": "g,y
1,3
2,4
1,5
" })).unwrap();
        assert_eq!(s.state()["has_data"], true);
        let all = s.handle("results", json!({})).unwrap();
        assert_eq!(all.as_array().unwrap().len(), 1);
        assert_eq!(all[0]["stale"], false);
        let again = s.handle("rerun", json!({ "id": all[0]["id"] })).unwrap();
        assert_eq!(again[0]["bundle"]["method_id"], "power");
    }

    #[test]
    fn editing_a_cell_is_recorded_and_makes_results_out_of_date() {
        let mut s = session();
        s.handle("descriptives", json!({ "variables": ["y"] })).unwrap();
        let got = s.handle("set_cell", json!({ "row": 0, "name": "y", "value": "100" })).unwrap();
        assert_eq!(got["rows"][0][s.handle("dataset", json!({})).unwrap()["variables"].as_array().unwrap().iter().position(|v| v["name"] == "y").unwrap()], 100.0);
        assert_eq!(s.handle("results", json!({})).unwrap()[0]["stale"], true);
        assert!(s.handle("set_cell", json!({ "row": 0, "name": "y", "value": "abc" })).unwrap_err().contains("not a number"));
        assert!(s.handle("set_cell", json!({ "row": 999, "name": "y", "value": "1" })).unwrap_err().contains("no case 1000"));
        s.handle("set_cell", json!({ "row": 0, "name": "y", "value": "" })).unwrap();
        let ops = &s.project.as_ref().unwrap().operations;
        assert_eq!(ops.iter().filter(|o| o.command == "set_cell").count(), 2);
    }

    #[test]
    fn every_chart_draws_and_exports() {
        let mut s = session();
        let calls = [
            json!({ "kind": "histogram", "variables": ["y"], "normal": true }),
            json!({ "kind": "boxplot", "variables": ["y"], "group": "g" }),
            json!({ "kind": "boxplot", "variables": ["y", "g"] }),
            json!({ "kind": "bar", "variables": ["g"] }),
            json!({ "kind": "bar", "variables": ["g"], "bar_stat": "mean", "mean_of": "y" }),
            json!({ "kind": "scatter", "x": "g", "y": "y", "line": true }),
            json!({ "kind": "qq", "variables": ["y"] }),
        ];
        for args in calls {
            let out = s.handle("chart", args.clone()).unwrap_or_else(|e| panic!("{args}: {e}"));
            let b = &out[0]["bundle"];
            assert_eq!(b["status"]["state"], "ok", "{args}: {b}");
            let svg = b["charts"][0]["svg"].as_str().unwrap();
            assert!(svg.starts_with("<svg") && svg.contains("role=\"img\""), "{args}");
            assert!(!b["charts"][0]["alt"].as_str().unwrap().is_empty());
        }
        let h = s.handle("export", json!({ "format": "html" })).unwrap();
        let html = String::from_utf8(base64::engine::general_purpose::STANDARD.decode(h["base64"].as_str().unwrap()).unwrap()).unwrap();
        assert!(html.contains("<b>Figure 7</b>") && html.contains("<svg"), "html figures");
        let d = s.handle("export", json!({ "format": "docx" })).unwrap();
        let bytes = base64::engine::general_purpose::STANDARD.decode(d["base64"].as_str().unwrap()).unwrap();
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        assert!(zip.by_name("word/media/figure7.png").is_ok(), "the .docx has the seventh chart as a PNG");
        let mut doc = String::new();
        std::io::Read::read_to_string(&mut zip.by_name("word/document.xml").unwrap(), &mut doc).unwrap();
        assert!(doc.contains("descr=\"Histogram of y"), "the .docx pictures carry the alt text");
        let p = s.handle("export", json!({ "format": "pdf" })).unwrap();
        assert!(p["base64"].as_str().unwrap().len() > 1000);
    }

    #[test]
    fn the_report_builder_layout_shapes_the_export() {
        let mut s = session();
        let t = s.handle("ttest_independent", json!({ "test_variables": ["y"], "grouping_variable": "g", "groups": [1.0, 2.0] })).unwrap();
        let d = s.handle("descriptives", json!({ "variables": ["y"] })).unwrap();
        let (tid, did) = (t[0]["id"].as_u64().unwrap(), d[0]["id"].as_u64().unwrap());
        // With nothing arranged, the report is every result in order.
        let r = s.handle("report_get", json!({})).unwrap();
        assert_eq!(r["blocks"].as_array().unwrap().len(), 2);
        s.handle("report_set", json!({ "title": "Exam study", "blocks": [
            { "kind": "heading", "text": "Sample" },
            { "kind": "result", "id": did, "checks": false, "method": false },
            { "kind": "text", "text": "Then the *main* test." },
            { "kind": "result", "id": tid, "tables": false },
            { "kind": "text", "text": "Closing words." },
        ] })).unwrap();
        let h = s.handle("export", json!({ "format": "html", "report": true })).unwrap();
        let html = String::from_utf8(base64::engine::general_purpose::STANDARD.decode(h["base64"].as_str().unwrap()).unwrap()).unwrap();
        assert!(html.contains("<title>Exam study</title>"));
        let (sample, desc, main, closing) = (html.find(">Sample<").unwrap(), html.find("Descriptives").unwrap(), html.find("<i>main</i>").unwrap(), html.find("Closing words.").unwrap());
        assert!(sample < desc && desc < main && main < closing, "blocks in order");
        assert_eq!(html.matches("<b>Method.</b>").count(), 1, "the descriptives method note is left out");
        assert_eq!(html.matches("<table").count(), 1, "the t test's tables are left out");
        // Running the t test again keeps it in the report.
        s.handle("rerun", json!({ "id": tid })).unwrap();
        let r = s.handle("report_get", json!({})).unwrap();
        assert_eq!(r["blocks"].as_array().unwrap().iter().filter(|b| b["kind"] == "result").count(), 2);
        assert!(s.handle("export", json!({ "format": "pdf", "report": true })).is_ok());
        assert!(s.handle("export", json!({ "format": "docx", "report": true })).is_ok());
    }

    #[test]
    fn a_codebook_csv_opens_by_its_path_with_its_dictionary() {
        let dir = std::env::temp_dir().join(format!("prism-dictionary-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let csv = dir.join("clean.csv");
        std::fs::write(&csv, "id,q1\n0007,2\n0010,99\n").unwrap();
        let path = csv.to_str().unwrap();
        let mut s = Session::new();
        // The window asks first, and shows the text import preview when there is no dictionary.
        assert!(s.handle("dictionary_beside", json!({ "path": path })).unwrap()["dictionary"].is_null());
        std::fs::write(
            dir.join("clean.dictionary.json"),
            r#"{"format":"prism-codebook-dictionary","formatVersion":1,"variables":[
                {"name":"id","label":"","type":"text","level":"nominal","role":"identifier","valueLabels":[],"missing":{"codes":[]}},
                {"name":"q1","label":"I like it","type":"numeric","level":"ordinal","role":"normal","valueLabels":[],"missing":{"codes":[{"value":99.0,"meaning":"Refused"}]}}]}"#,
        )
        .unwrap();
        assert_eq!(s.handle("dictionary_beside", json!({ "path": path })).unwrap()["dictionary"], "clean.dictionary.json");
        s.handle("open_file", json!({ "path": path })).unwrap();
        let ds = &s.project.as_ref().unwrap().dataset;
        assert_eq!(ds.columns[0], Column::Text(vec![Some("0007".into()), Some("0010".into())]));
        assert_eq!((ds.variables[1].label.as_str(), ds.variables[1].missing_values.clone()), ("I like it", vec![99.0]));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_sas_file_says_where_its_value_labels_are() {
        let mut s = Session::new();
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../prism-engine/tests/reference/statfile.sas7bdat");
        let opened = s.handle("open_file", json!({ "path": path })).unwrap();
        let notes: Vec<&str> = opened["report"]["notes"].as_array().unwrap().iter().filter_map(|n| n.as_str()).collect();
        assert!(notes.iter().any(|n| n.contains("Value labels from a format catalog (.sas7bcat)")), "{notes:?}");
        let err = s.handle("load_sas_catalog", json!({ "file_name": "x.sas7bcat", "base64": "bm90IGEgY2F0YWxvZw==" })).unwrap_err();
        assert!(err.contains(".sas7bcat"), "{err}");
    }

    #[test]
    fn regression_values_are_saved_as_variables() {
        let mut s = session();
        let out = s.handle("regression", json!({ "dependent": "y", "factors": [{ "name": "g" }], "plots": true })).unwrap();
        let id = out[0]["id"].clone();
        assert_eq!(out[0]["bundle"]["charts"].as_array().unwrap().len(), 3);
        let r = s.handle("save_regression", json!({ "id": id })).unwrap();
        assert_eq!(r["names"], json!(["PRE_1", "RES_1", "ZRE_1", "COO_1", "LEV_1"]));
        let again = s.handle("save_regression", json!({ "id": id })).unwrap();
        assert_eq!(again["names"][0], "PRE_2");
        // The user-missing case (g = 9) was not in the model, so its saved values are empty.
        let rows = s.handle("rows", json!({ "start": 6, "count": 1 })).unwrap();
        let names: Vec<String> = s.handle("dataset", json!({})).unwrap()["variables"].as_array().unwrap().iter().map(|v| v["name"].as_str().unwrap().to_string()).collect();
        assert!(rows["rows"][0][names.iter().position(|n| n == "PRE_1").unwrap()].is_null());
        // They are kept with the project.
        let path = std::env::temp_dir().join(format!("prism-saved-values-{}.pstat", std::process::id()));
        s.handle("save_project", json!({ "path": path.to_string_lossy() })).unwrap();
        let mut again = Session::new();
        again.handle("open_project", json!({ "path": path.to_string_lossy() })).unwrap();
        let reopened: Vec<String> = again.handle("dataset", json!({})).unwrap()["variables"].as_array().unwrap().iter().map(|v| v["name"].as_str().unwrap().to_string()).collect();
        let _ = std::fs::remove_file(&path);
        assert!(reopened.contains(&"PRE_1".to_string()) && reopened.contains(&"LEV_2".to_string()), "{reopened:?}");
    }

    #[test]
    fn count_and_category_models_save_their_predictions() {
        // PS-99: a count model saves its predicted counts and residuals; an ordinal model each category's predicted
        // probability and the most likely category.
        let mut s = Session::new();
        let text = "y,x,c\n0,1,1\n1,2,2\n0,3,1\n2,4,2\n3,5,3\n1,6,1\n4,7,3\n0,2,2\n2,5,2\n5,8,3\n1,3,3\n2,6,2\n";
        s.handle("open_text", json!({ "name": "c.csv", "text": text })).unwrap();
        let id = s.handle("count_regression", json!({ "dependent": "y", "covariates": ["x"] })).unwrap()[0]["id"].clone();
        let r = s.handle("save_regression", json!({ "id": id })).unwrap();
        assert_eq!(r["names"], json!(["PRE_1", "RES_1"]));
        let id = s.handle("ordinal_regression", json!({ "dependent": "c", "covariates": ["x"] })).unwrap()[0]["id"].clone();
        let r = s.handle("save_regression", json!({ "id": id })).unwrap();
        assert_eq!(r["names"], json!(["PRP1_1", "PRP2_1", "PRP3_1", "PCAT_1"]));
        let names: Vec<String> = s.handle("dataset", json!({})).unwrap()["variables"].as_array().unwrap().iter().map(|v| v["name"].as_str().unwrap().to_string()).collect();
        let rows = s.handle("rows", json!({ "start": 0, "count": 10 })).unwrap();
        for row in rows["rows"].as_array().unwrap() {
            let sum: f64 = ["PRP1_1", "PRP2_1", "PRP3_1"].iter().map(|n| row[names.iter().position(|m| m == n).unwrap()].as_f64().unwrap()).sum();
            assert!((sum - 1.0).abs() < 1e-9, "{sum}");
        }
    }

    #[test]
    fn item_response_models_save_trait_scores() {
        // PS-112: each case's EAP trait score and its standard error.
        let mut s = Session::new();
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../prism-engine/tests/reference/lsat7.csv");
        s.handle("open_file", json!({ "path": path })).unwrap();
        let id = s.handle("irt", json!({ "items": ["i1", "i2", "i3", "i4", "i5"] })).unwrap()[0]["id"].clone();
        let r = s.handle("save_regression", json!({ "id": id })).unwrap();
        assert_eq!(r["names"], json!(["THETA_1", "THSE_1"]));
        let names: Vec<String> = s.handle("dataset", json!({})).unwrap()["variables"].as_array().unwrap().iter().map(|v| v["name"].as_str().unwrap().to_string()).collect();
        let rows = s.handle("rows", json!({ "start": 0, "count": 1 })).unwrap();
        // The first case answered every item wrong: mirt's EAP is −1.8698 (SE 0.6927).
        let theta = rows["rows"][0][names.iter().position(|n| n == "THETA_1").unwrap()].as_f64().unwrap();
        assert!((theta + 1.869783).abs() < 1e-4, "{theta}");
    }

    #[test]
    fn exports_word_and_html() {
        let mut s = session();
        assert!(s.handle("export", json!({ "format": "html" })).unwrap_err().contains("no results"));
        s.handle("ttest_independent", json!({ "test_variables": ["y"], "grouping_variable": "g", "groups": [1.0, 2.0] })).unwrap();
        s.handle("descriptives", json!({ "variables": ["y"] })).unwrap();
        let h = s.handle("export", json!({ "format": "html" })).unwrap();
        let html = String::from_utf8(base64::engine::general_purpose::STANDARD.decode(h["base64"].as_str().unwrap()).unwrap()).unwrap();
        assert!(html.contains("<b>Table 1</b>") && html.contains("<i>t</i>("), "{html}");
        assert_eq!(h["file_name"], "demo output.html");
        let p = s.handle("export", json!({ "format": "pdf" })).unwrap();
        let pdf = base64::engine::general_purpose::STANDARD.decode(p["base64"].as_str().unwrap()).unwrap();
        assert!(pdf.starts_with(b"%PDF-") && p["file_name"] == "demo output.pdf");
        let dir = std::env::temp_dir().join(format!("prism-export-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let w = s.handle("export", json!({ "format": "docx", "path": dir.join("report").to_string_lossy(), "ids": [1] })).unwrap();
        assert_eq!(w["count"], 1);
        let bytes = std::fs::read(w["path"].as_str().unwrap()).unwrap();
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let mut doc = String::new();
        std::io::Read::read_to_string(&mut zip.by_name("word/document.xml").unwrap(), &mut doc).unwrap();
        assert!(doc.contains("Independent-Samples T Test") && !doc.contains("Descriptives"));
        assert!(today().contains(", 20"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_openassess_results_file_offers_item_analysis_and_keeps_its_profile() {
        let src = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../prism-engine/tests/reference/c3-item-analysis/cases/small-ties/small-ties.pstat");
        let dir = std::env::temp_dir().join(format!("prism-profile-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("small-ties.pstat");
        std::fs::copy(&src, &path).unwrap();
        let mut s = Session::new();
        let r = s.handle("open_project", json!({ "path": path.to_string_lossy() })).unwrap();
        let offer = &r["profile"];
        assert!(offer["about"].as_str().unwrap().contains("6 questions"), "{offer}");
        let first = &offer["suggestions"][0];
        assert_eq!(first["dialog"], "item_analysis");
        // The offered settings run as they stand.
        let out = s.handle("item_analysis", first["args"].clone()).unwrap();
        assert!(out.to_string().contains("Corrected item-total r"), "{out}");
        s.handle("save_project", json!({ "path": path.to_string_lossy() })).unwrap();
        let again = s.handle("open_project", json!({ "path": path.to_string_lossy() })).unwrap();
        assert!(again["profile"].is_object(), "the profile is kept when the project is saved again");
        // A project of PrismStatistics's own offers nothing.
        let mut t = Session::new();
        t.handle("open_text", json!({ "name": "a.csv", "text": "q01,q02\n1,0\n0,1\n1,1\n" })).unwrap();
        let own = dir.join("own.pstat");
        t.handle("save_project", json!({ "path": own.to_string_lossy() })).unwrap();
        assert!(t.handle("open_project", json!({ "path": own.to_string_lossy() })).unwrap().get("profile").is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_case_table_project_merges_onto_survey_data_by_case() {
        // A case table as a qualitative program would send it: one row per case, its id, and each code's presence and
        // count. Saved as a project, then added to survey data by the case id.
        let dir = std::env::temp_dir().join(format!("prism-casetable-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let table = dir.join("cases.pstat");
        let mut q = Session::new();
        q.handle("open_text", json!({ "name": "cases.csv", "text": "case_id,code_barriers_present,code_barriers_count\n2,1,3\n1,0,0\n3,1,1\n" })).unwrap();
        q.handle("save_project", json!({ "path": table.to_string_lossy() })).unwrap();
        let mut s = Session::new();
        s.handle("open_text", json!({ "name": "survey.csv", "text": "case_id,satisfaction\n1,4\n2,2\n3,5\n4,3\n" })).unwrap();
        // Before the join: which IDs match, and which don't (INT-01–03).
        let pv = s.handle("merge_preview", json!({ "path": table.to_string_lossy(), "keys": ["case_id"] })).unwrap();
        assert_eq!((pv["matched"].as_u64(), pv["unmatched_here"]["count"].as_u64(), pv["unmatched_other"]["count"].as_u64()), (Some(3), Some(1), Some(0)));
        assert_eq!(pv["unmatched_here"]["ids"], json!(["4"]));
        assert_eq!((pv["rows_left"].as_u64(), pv["rows_inner"].as_u64(), pv["rows_all"].as_u64()), (Some(4), Some(3), Some(4)));
        assert_eq!(s.project.as_ref().unwrap().operations.len(), 1, "a preview changes nothing");
        let r = s.handle("merge_variables", json!({ "path": table.to_string_lossy(), "keys": ["case_id"] })).unwrap();
        assert!(r.to_string().contains("code_barriers_count"), "{r}");
        let rows = s.handle("rows", json!({ "start": 0, "count": 4 })).unwrap().to_string();
        assert!(rows.contains("3"), "{rows}");
        let ds = &s.project.as_ref().unwrap().dataset;
        assert_eq!(ds.variables.iter().map(|v| v.name.as_str()).collect::<Vec<_>>(), ["case_id", "satisfaction", "code_barriers_present", "code_barriers_count"]);
        assert_eq!(ds.columns[3], prism_engine::model::Column::Numeric(vec![Some(0.0), Some(3.0), Some(1.0), None]), "matched by case, not by row");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_dataset_exports_as_csv_and_sav_and_reads_back() {
        let mut s = Session::new();
        s.handle("open_text", json!({ "name": "d.csv", "text": "g,score,note\n1,3.25,\"a, b\"\n2,,x\n9,4,\n" })).unwrap();
        s.handle("update_variable", json!({ "name": "g", "label": "Group", "measure": "nominal", "value_labels": [{ "value": 1, "label": "Control" }, { "value": 2, "label": "Treatment" }], "missing_values": [9] })).unwrap();
        let dir = std::env::temp_dir().join(format!("prism-export-data-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let csv = dir.join("d.csv");
        s.handle("export_data", json!({ "format": "csv", "path": csv.to_string_lossy() })).unwrap();
        assert_eq!(std::fs::read_to_string(&csv).unwrap(), "g,score,note\r\n1,3.25,\"a, b\"\r\n2,,x\r\n9,4,\r\n");
        let labelled = s.handle("export_data", json!({ "format": "csv_labels" })).unwrap();
        let text = String::from_utf8(base64::engine::general_purpose::STANDARD.decode(labelled["base64"].as_str().unwrap()).unwrap()).unwrap();
        assert!(text.contains("Control,3.25") && text.contains("Treatment,,x"), "{text}");
        for (fmt, ext) in [("sav", "sav"), ("zsav", "zsav")] {
            let path = dir.join(format!("d.{ext}"));
            s.handle("export_data", json!({ "format": fmt, "path": path.to_string_lossy() })).unwrap();
            let (back, _) = prism_engine::import::read_file(&path).unwrap();
            let orig = &s.project.as_ref().unwrap().dataset;
            assert_eq!(back.columns[0], orig.columns[0], "{fmt}: codes kept");
            assert_eq!(back.columns[1], orig.columns[1], "{fmt}: values kept exactly");
            let g = back.variable("g").unwrap();
            assert_eq!((g.label.as_str(), g.value_labels.len(), g.missing_values.clone()), ("Group", 2, vec![9.0]), "{fmt}: codebook kept");
            assert_eq!(back.columns[2], prism_engine::model::Column::Text(vec![Some("a, b".into()), Some("x".into()), None]), "{fmt}: text kept");
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_statistic_added_later_doesnt_make_a_stored_result_out_of_date() {
        let mut s = session();
        s.handle("open_text", json!({ "name": "d.csv", "text": "y
1
2
4
" })).unwrap();
        let out = s.handle("descriptives", json!({ "variables": ["y"] })).unwrap();
        let fresh: ResultBundle = serde_json::from_value(out[0]["bundle"].clone()).unwrap();
        let mut stored = fresh.clone();
        let key = stored.fields.keys().next().unwrap().clone();
        stored.fields.remove(&key);
        assert!(same_numbers(&fresh, &stored), "a number the stored result never had");
        let mut changed = fresh.clone();
        if let Some(Field::Number(n)) = changed.fields.values_mut().find(|v| matches!(v, Field::Number(_))) {
            *n += 1.0;
        }
        assert!(!same_numbers(&fresh, &changed), "a stored number that differs");
        let mut lost = fresh.clone();
        let fresh_less = { let mut f = fresh.clone(); f.fields.retain(|_, v| !matches!(v, Field::Number(_))); f };
        lost.fields.retain(|_, _| true);
        assert!(!same_numbers(&fresh_less, &lost), "a stored number the analysis no longer gives");
    }

    #[test]
    fn files_convert_to_projects_and_back_without_touching_the_open_data() {
        let mut s = Session::new();
        s.handle("open_text", json!({ "name": "open.csv", "text": "a\n1\n" })).unwrap();
        let dir = std::env::temp_dir().join(format!("prism-convert-{}", std::process::id()));
        let out = dir.join("out");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(dir.join("one.csv"), "g,score\n1,3.5\n2,4\n").unwrap();
        std::fs::write(dir.join("two.tsv"), "x\ty\n1\t2\n").unwrap();
        std::fs::write(dir.join("bad.sav"), "not a data file").unwrap();
        let paths: Vec<String> = ["one.csv", "two.tsv", "bad.sav"].iter().map(|f| dir.join(f).to_string_lossy().into_owned()).collect();
        let r = s.handle("convert_files", json!({ "paths": paths, "format": "pstat", "folder": out.to_string_lossy() })).unwrap();
        let o = r["outcomes"].as_array().unwrap();
        assert_eq!(o.len(), 3);
        assert!(o[0]["output"].as_str().unwrap().ends_with("one.pstat") && o[0]["rows"] == 2, "{o:?}");
        assert!(o[1]["error"].is_null() && o[2]["output"].is_null() && o[2]["error"].as_str().is_some(), "{o:?}");
        // Again: the projects exist, so they are left alone unless replacing is asked for.
        let again = s.handle("convert_files", json!({ "paths": [&paths[0]], "format": "pstat", "folder": out.to_string_lossy() })).unwrap();
        assert!(again["outcomes"][0]["error"].as_str().unwrap().contains("already exists"));
        let replaced = s.handle("convert_files", json!({ "paths": [&paths[0]], "format": "pstat", "folder": out.to_string_lossy(), "replace": true })).unwrap();
        assert!(replaced["outcomes"][0]["error"].is_null());
        // And the project back to a data file.
        let project = out.join("one.pstat").to_string_lossy().into_owned();
        let back = s.handle("convert_files", json!({ "paths": [project], "format": "dta" })).unwrap();
        assert!(back["outcomes"][0]["output"].as_str().unwrap().ends_with("one.dta"), "{back}");
        let (ds, _) = prism_engine::import::read_file(&out.join("one.dta")).unwrap();
        assert_eq!(ds.columns[1], prism_engine::model::Column::Numeric(vec![Some(3.5), Some(4.0)]));
        assert_eq!(s.project.as_ref().unwrap().dataset.variables[0].name, "a", "the open data is untouched");
        assert!(s.handle("convert_files", json!({ "paths": [&paths[0]], "format": "sas7bdat" })).unwrap_err().contains("can be read but not written"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn profile_2_and_case_table_files_offer_their_analyses_and_keep_their_parts() {
        let dir = std::env::temp_dir().join(format!("prism-profiles-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let reference = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../prism-engine/tests/reference");
        // OpenAssess results with the letters and the key: the first offer scores the letters with the file's key.
        let path = dir.join("letters-60.pstat");
        std::fs::copy(reference.join("c3-item-analysis/cases/letters-60/letters-60.pstat"), &path).unwrap();
        let mut s = Session::new();
        let r = s.handle("open_project", json!({ "path": path.to_string_lossy() })).unwrap();
        // Written by another program and read whole, so there is no "another version" notice to show.
        assert!(r.get("migration").is_none(), "{}", r["migration"]);
        let offer = &r["profile"];
        assert!(offer["about"].as_str().unwrap().contains("the letters marked and the key"), "{offer}");
        let first = &offer["suggestions"][0];
        assert_eq!(first["args"]["scored"], false);
        assert_eq!(first["args"]["items"][0], "r01");
        assert_eq!(first["args"]["key"][7]["correct"], json!(["B", "E"]), "q08 accepts B or E");
        let out = s.handle("item_analysis", first["args"].clone()).unwrap();
        assert!(out.to_string().contains("Options by score group"), "{out}");
        // Saving keeps assessment.json (rule Z4), so the offer is still there after reopening.
        s.handle("save_project", json!({ "path": path.to_string_lossy() })).unwrap();
        let again = Session::new().handle("open_project", json!({ "path": path.to_string_lossy() })).unwrap();
        assert_eq!(again["profile"]["suggestions"][0]["args"]["scored"], false);
        // A PrismQDA case table: how often each code appears, and where to match it with survey data.
        let table = dir.join("case-table.pstat");
        std::fs::copy(reference.join("pstat-examples/case-table.pstat"), &table).unwrap();
        let mut qda = Session::new();
        let r = qda.handle("open_project", json!({ "path": table.to_string_lossy() })).unwrap();
        let offer = &r["profile"];
        assert!(offer["about"].as_str().unwrap().contains("case_id"), "{offer}");
        assert_eq!(offer["suggestions"][0]["dialog"], "frequencies");
        assert_eq!(offer["suggestions"][0]["args"]["variables"], json!(["code_12_present", "code_13_present", "code_20_present"]));
        // The joint display names the PrismQDA project from the case table's part, and records it with the settings.
        let joint = offer["suggestions"].as_array().unwrap().iter().find(|o| o["dialog"] == "joint_display").unwrap().clone();
        let out = qda.handle("joint_display", joint["args"].clone()).unwrap();
        assert!(out[0]["bundle"]["method_note"].as_str().unwrap().contains("\"Caregiver interviews\" (id 9f2c4e7a0b1d4c3e8a6f5b2d1c0e9a8b"), "{out}");
        assert_eq!(out[0]["args"]["source"]["codebook_version"], 3);
        assert!(!out.to_string().contains("P01"), "no case names unless asked for");
        // A paragraph says how many cases hold each theme.
        assert!(out[0]["paragraph"].as_str().unwrap_or("").contains("of the") && out[0]["paragraph"].as_str().unwrap().contains("cases with documents"), "{}", out[0]["paragraph"]);
        // The author's interpretation, written on the Record screen against the display, sits beside it.
        let id = out[0]["id"].as_u64().unwrap();
        qda.handle("record_add", json!({ "kind": "interpretation", "text": "Caregivers who mention cost score lower.", "result": id })).unwrap();
        let item = qda.outputs().into_iter().find(|o| u64::from(o.id) == id).unwrap();
        assert!(item.notes.iter().any(|n| n == "Author's interpretation: Caregivers who mention cost score lower."), "{:?}", item.notes);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn students_ids_and_names_open_but_stay_out_of_the_results() {
        // PSTAT-1 revision 1.2: profile 2 may carry student_id and student_name after the r variables. A file with
        // both still gets its offers, its analyses never mention a student, and the ids can match two administrations.
        let reference = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../prism-engine/tests/reference");
        let mut p = prism_engine::project::from_bytes(&std::fs::read(reference.join("c3-item-analysis/cases/letters-60/letters-60.pstat")).unwrap()).unwrap();
        let n = p.dataset.n_rows();
        let ids: Vec<Option<String>> = (0..n).map(|i| Some(format!("S{:04}", 1000 + i))).collect();
        let names: Vec<Option<String>> = (0..n).map(|i| Some(format!("Student Name{i}"))).collect();
        p.dataset.add_variable("student_id", prism_engine::model::Column::Text(ids)).unwrap();
        p.dataset.add_variable("student_name", prism_engine::model::Column::Text(names)).unwrap();
        let dir = std::env::temp_dir().join(format!("prism-ids-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("with-ids.pstat");
        std::fs::write(&path, prism_engine::project::to_bytes(&p).unwrap()).unwrap();
        let mut s = Session::new();
        let r = s.handle("open_project", json!({ "path": path.to_string_lossy() })).unwrap();
        let offers = r["profile"]["suggestions"].as_array().unwrap().clone();
        assert!(offers.len() >= 4, "{offers:?}");
        for o in &offers {
            assert!(!o["args"].to_string().contains("student"), "no offer reads the students: {o}");
            let out = s.handle(o["dialog"].as_str().unwrap(), o["args"].clone()).unwrap();
            let text = out.to_string();
            assert!(!text.contains("Student Name") && !text.contains("S1000"), "{} shows no student", o["label"]);
        }
        // Two administrations matched on student_id: Add Variables brings the second file's points beside the first.
        let second = dir.join("second.pstat");
        std::fs::copy(&path, &second).unwrap();
        s.handle("merge_variables", json!({ "path": second.to_string_lossy(), "keys": ["student_id"] })).unwrap();
        let ds = &s.project.as_ref().unwrap().dataset;
        assert!(ds.find("total_2").is_some(), "the second file's total arrives as total_2");
        let k = s.handle("kirkpatrick", json!({ "learning": [{ "pre": "total", "post": "total_2" }], "learning_max": 11 })).unwrap();
        assert!(k.to_string().contains("learning.1.n"), "{k}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn save_reopen_and_mark_out_of_date() {
        let dir = std::env::temp_dir().join(format!("prism-api-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = session();
        s.handle("descriptives", json!({ "variables": ["y"] })).unwrap();
        assert_eq!(s.handle("project_state", json!({})).unwrap()["dirty"], true);
        let saved = s.handle("save_project", json!({ "path": dir.join("demo").to_string_lossy() })).unwrap();
        assert!(saved["path"].as_str().unwrap().ends_with("demo.pstat"));
        assert_eq!(saved["dirty"], false);

        let mut t = Session::new();
        let opened = t.handle("open_project", json!({ "path": saved["path"] })).unwrap();
        assert_eq!(opened["dataset"]["rows"], 7);
        assert_eq!(opened["results"][0]["stale"], false);
        let ops = &t.project.as_ref().unwrap().operations;
        assert_eq!(ops.iter().map(|o| o.command.as_str()).collect::<Vec<_>>(), ["import", "update_variable", "descriptives"]);

        // Relabeling doesn't change any numbers; a new missing code does.
        t.handle("update_variable", json!({ "name": "y", "label": "Outcome" })).unwrap();
        assert_eq!(t.handle("results", json!({})).unwrap()[0]["stale"], false);
        t.handle("update_variable", json!({ "name": "y", "missing_values": [9.0] })).unwrap();
        let r = t.handle("results", json!({})).unwrap();
        assert_eq!(r[0]["stale"], true);
        let again = t.handle("rerun", json!({ "id": r[0]["id"] })).unwrap();
        assert_eq!(again.as_array().unwrap().len(), 1);
        assert_eq!(again[0]["stale"], false);
        assert_eq!(again[0]["bundle"]["fields"]["y.n"], 6.0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn workbooks_with_several_sheets_ask_which_one() {
        let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
        let wb = include_bytes!("../../prism-engine/tests/reference/two_sheets.xlsx");
        let mut s = Session::new();
        let first = s.handle("open_bytes", json!({ "file_name": "study.xlsx", "base64": b64(wb) })).unwrap();
        assert_eq!(first["choose_sheet"], json!(["Survey", "Codebook"]));
        assert!(s.project.is_none(), "nothing opens until a sheet is chosen");
        let r = s.handle("open_bytes", json!({ "file_name": "study.xlsx", "base64": b64(wb), "sheet": "Survey" })).unwrap();
        assert_eq!(r["dataset"]["rows"], 4);
        assert_eq!(r["report"]["other_sheets"], json!(["Codebook"]));
        let rows = s.handle("rows", json!({ "start": 0, "count": 4 })).unwrap();
        assert_eq!(rows["rows"][0], json!([1.0, 1.0, 4.5, "2026-01-05"]));
        assert_eq!(rows["rows"][2][2], Value::Null);
        assert!(s.handle("open_bytes", json!({ "file_name": "x.xlsx", "base64": b64(b"not a workbook") })).is_err());
        let csv = s.handle("open_bytes", json!({ "file_name": "x.csv", "base64": b64(b"a,b
1,2
") })).unwrap();
        assert_eq!(csv["dataset"]["rows"], 1);
    }

    #[test]
    fn out_of_date_checks_are_kept_until_what_an_analysis_reads_changes() {
        let mut s = session();
        s.handle("compute_variable", json!({ "target": "z", "formula": "y * 2" })).unwrap();
        let made = s.handle("descriptives", json!({ "variables": ["y"] })).unwrap();
        let id = made[0]["id"].clone();
        let stale = |s: &mut Session| s.handle("results", json!({})).unwrap()[0]["stale"].as_bool().unwrap();
        // Another variable's values: still up to date.
        s.handle("set_cell", json!({ "row": 0, "name": "z", "value": "50" })).unwrap();
        assert!(!stale(&mut s));
        // Its own values: out of date; the old value back: up to date again.
        s.handle("set_cell", json!({ "row": 0, "name": "y", "value": "100" })).unwrap();
        assert!(stale(&mut s));
        s.handle("set_cell", json!({ "row": 0, "name": "y", "value": "3" })).unwrap();
        assert!(!stale(&mut s));

        // Settings… then Run on a duplicate: the new result takes the copy's place; the original stays.
        let mut d = session();
        let a = d.handle("descriptives", json!({ "variables": ["y"] })).unwrap()[0]["id"].as_u64().unwrap() as u32;
        let copy = d.handle("duplicate_result", json!({ "id": a })).unwrap()["ids"][0].as_u64().unwrap() as u32;
        let b = d.handle("descriptives", json!({ "variables": ["y"], "statistics": ["mean"] })).unwrap()[0]["id"].as_u64().unwrap() as u32;
        let all = d.handle("replace_results", json!({ "old": copy, "new": [b] })).unwrap();
        let ids: Vec<u64> = all.as_array().unwrap().iter().map(|r| r["id"].as_u64().unwrap()).collect();
        assert_eq!(ids, [u64::from(a), u64::from(b)]);
        assert!(d.handle("replace_results", json!({ "old": a, "new": [a] })).is_err());

        // A chart has no number fields: its table's numbers are compared instead.
        let mut c = session();
        c.handle("chart", json!({ "kind": "bar", "variables": ["y"] })).unwrap();
        let first = c.handle("results", json!({})).unwrap()[0].clone();
        assert!(first["bundle"]["fields"].as_object().is_none_or(|f| f.values().all(|v| !v.is_number())), "{first}");
        assert_eq!(first["stale"], false);
        c.handle("set_cell", json!({ "row": 0, "name": "y", "value": "100" })).unwrap();
        assert_eq!(c.handle("results", json!({})).unwrap()[0]["stale"], true);

        // A slow analysis is marked out of date without being run again, and Undo puts it back.
        let seq = s.project.as_ref().unwrap().results[0].operation;
        s.recheck.lock().unwrap().took(seq, 2.0 * recheck::SLOW);
        s.handle("set_cell", json!({ "row": 1, "name": "y", "value": "4" })).unwrap();
        assert!(!stale(&mut s), "the same value is no change");
        s.handle("set_cell", json!({ "row": 1, "name": "y", "value": "40" })).unwrap();
        assert!(stale(&mut s));
        s.handle("undo", json!({})).unwrap();
        assert!(!stale(&mut s));

        // Saved with its check: opened again, it is up to date without running, and still checked against changes.
        let dir = std::env::temp_dir().join(format!("prism-api-recheck-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let saved = s.handle("save_project", json!({ "path": dir.join("kept").to_string_lossy() })).unwrap();
        let p = project::load(Path::new(saved["path"].as_str().unwrap())).unwrap();
        assert!(p.results[0].checked.is_some(), "the result keeps its check");
        let mut t = Session::new();
        let opened = t.handle("open_project", json!({ "path": saved["path"] })).unwrap();
        assert_eq!(opened["results"][0]["stale"], false);
        assert_eq!(opened["results"][0]["id"], id);
        t.handle("set_cell", json!({ "row": 2, "name": "y", "value": "60" })).unwrap();
        assert!(stale(&mut t));
        // Saved while out of date: opened again, still out of date.
        let saved = t.handle("save_project", json!({ "path": dir.join("kept").to_string_lossy() })).unwrap();
        let mut u = Session::new();
        assert_eq!(u.handle("open_project", json!({ "path": saved["path"] })).unwrap()["results"][0]["stale"], true);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn data_typed_into_a_new_dataset_are_recorded_and_undone() {
        let mut s = Session::new();
        let r = s.handle("new_dataset", json!({})).unwrap();
        assert_eq!((r["dataset"]["rows"].as_u64(), r["state"]["name"].as_str(), r["state"]["has_data"].as_bool()), (Some(0), Some("Untitled"), Some(false)));
        s.handle("add_variable", json!({ "name": "score" })).unwrap();
        s.handle("add_variable", json!({ "name": "group", "text": true, "label": "Group" })).unwrap();
        assert!(s.handle("add_variable", json!({ "name": "score" })).unwrap_err().contains("already a variable"));
        assert!(s.handle("add_variable", json!({ "name": "2nd" })).unwrap_err().contains("Start with a letter"));
        // Typing in the row after the last case adds a case; an empty value there, or a row beyond it, doesn't.
        s.handle("set_cell", json!({ "row": 0, "name": "score", "value": "12" })).unwrap();
        s.handle("set_cell", json!({ "row": 0, "name": "group", "value": "a" })).unwrap();
        s.handle("set_cell", json!({ "row": 1, "name": "group", "value": "b" })).unwrap();
        assert!(s.handle("set_cell", json!({ "row": 2, "name": "score", "value": "" })).is_err());
        assert!(s.handle("set_cell", json!({ "row": 5, "name": "score", "value": "1" })).is_err());
        // A value that can't be used adds no case.
        assert!(s.handle("set_cell", json!({ "row": 2, "name": "score", "value": "x" })).unwrap_err().contains("not a number"));
        let ds = &s.project().unwrap().dataset;
        assert_eq!(ds.n_rows(), 2);
        assert_eq!(ds.columns[0], Column::Numeric(vec![Some(12.0), None]));
        assert_eq!(ds.variables[1].measure, Measure::Nominal);
        assert_eq!(ds.variables[1].label, "Group");
        // The R script enters the same data again.
        let script = rscript::script(s.project().unwrap());
        assert!(script.contains("d <- data.frame()") && script.contains("d[[\"score\"]] <- rep(NA_real_, nrow(d))") && script.contains("d[[\"group\"]] <- rep(NA_character_, nrow(d))") && script.contains("d[2, \"group\"] <- \"b\""), "{script}");
        // So does a script made from the history.
        let hist = script::from_history(&s).unwrap();
        assert!(hist.contains("new_dataset") && hist.contains("add_variable"), "{hist}");
        // Undo takes back the last case, then a variable.
        s.handle("undo", json!({})).unwrap();
        assert_eq!(s.project().unwrap().dataset.n_rows(), 1);
        for _ in 0..3 {
            s.handle("undo", json!({})).unwrap();
        }
        assert_eq!(s.project().unwrap().dataset.variables.len(), 1);
        assert_eq!(s.project().unwrap().dataset.n_rows(), 0);
        let view = s.handle("record_get", json!({})).unwrap();
        assert_eq!(view["entries"][0]["text"], "Started a new dataset");
    }

    #[test]
    fn pasted_cells_open_as_a_dataset() {
        let mut s = Session::new();
        let r = s.handle("paste_dataset", json!({ "text": "id	score	name
1	3.5	Ana
2		Bo
" })).unwrap();
        assert_eq!((r["dataset"]["rows"].as_u64(), r["dataset"]["variables"].as_array().map(Vec::len)), (Some(2), Some(3)));
        assert_eq!(r["dataset"]["name"], "Pasted data");
        assert!(r["report"]["notes"].as_array().unwrap().iter().any(|n| n.as_str().unwrap().contains("Pasted from the clipboard")));
        assert!(s.handle("paste_dataset", json!({ "text": "  " })).unwrap_err().contains("nothing to paste"));
        // Comma-separated text with a decimal comma chosen in the preview.
        s.handle("paste_dataset", json!({ "text": "a;b
1,5;2
", "options": { "delimiter": ";", "decimal": "," } })).unwrap();
        assert_eq!(s.project().unwrap().dataset.columns[0], Column::Numeric(vec![Some(1.5)]));
        let script = rscript::script(s.project().unwrap());
        assert!(script.contains("Pasted data.tsv"), "{script}");
        assert_eq!(s.handle("record_get", json!({})).unwrap()["entries"][0]["text"], "Pasted data from the clipboard");
    }

    #[test]
    fn a_text_file_is_previewed_then_opened_with_the_settings_chosen() {
        let mut s = Session::new();
        let text = "Exported 2026-11-28
name|amount|when
A|1.234,50|05/01/2026
B|7,25|31/12/2025
";
        let b64 = base64::engine::general_purpose::STANDARD.encode(text);
        let p = s.handle("preview_text", json!({ "file_name": "x.txt", "base64": b64 })).unwrap();
        assert_eq!(p["lines"][0], "Exported 2026-11-28");
        let options = json!({ "skip": 1, "delimiter": "|", "decimal": ",", "thousands": ".", "dates": "dmy" });
        let p = s.handle("preview_text", json!({ "file_name": "x.txt", "base64": b64, "options": options })).unwrap();
        assert_eq!(p["columns"].as_array().unwrap().iter().map(|c| c["kind"].as_str().unwrap()).collect::<Vec<_>>(), ["text", "number", "date"]);
        assert_eq!(p["rows"][0][1], "1234.5");
        assert!(s.handle("preview_text", json!({ "file_name": "x.sav", "base64": b64 })).unwrap_err().contains("Only text files"));
        let r = s.handle("open_bytes", json!({ "file_name": "x.txt", "base64": b64, "options": options })).unwrap();
        assert_eq!(r["dataset"]["rows"], 2);
        let p = s.project().unwrap();
        assert_eq!(p.operations[0].args["options"]["thousands"], ".");
        assert_eq!(p.dataset.columns[1], Column::Numeric(vec![Some(1234.5), Some(7.25)]));
        // The R script reads the file with the same settings.
        let script = rscript::script(p);
        assert!(script.contains(r#"d <- read.table("x.txt", sep = "|", dec = ",", skip = 1, header = TRUE, check.names"#), "{script}");
        assert!(script.contains("marks between thousands"), "{script}");
    }

    #[test]
    fn replace_previews_then_changes_the_cells_found() {
        let mut s = Session::new();
        s.handle("open_text", json!({ "name": "r.csv", "text": "city,score
New York,9
new york city,99
Boston,9
" })).unwrap();
        // Text: every place the text appears, ignoring case; numbers: whole values only.
        let plan = s.handle("replace_values", json!({ "text": "new york", "with": "NYC" })).unwrap();
        assert_eq!(plan["total"], 2);
        assert_eq!(plan["changes"][1]["new"], "NYC city");
        let plan = s.handle("replace_values", json!({ "text": "9", "with": "10", "variable": "score" })).unwrap();
        assert_eq!(plan["total"], 2, "{plan}");
        let bad = s.handle("replace_values", json!({ "text": "9", "with": "nine", "variable": "score" })).unwrap();
        assert_eq!((bad["total"].as_u64(), bad["problems"].as_array().map(Vec::len)), (Some(0), Some(2)));
        assert!(s.handle("replace_values", json!({ "text": "9", "with": "nine", "variable": "score", "apply": true })).unwrap_err().contains("No cell can take"));
        // One cell only, then all.
        s.handle("replace_values", json!({ "text": "9", "with": "", "only": [2, "score"], "apply": true })).unwrap();
        assert_eq!(s.project().unwrap().dataset.columns[1], Column::Numeric(vec![Some(9.0), Some(99.0), None]));
        let r = s.handle("replace_values", json!({ "text": "new york", "with": "NYC", "apply": true })).unwrap();
        assert_eq!(r["replaced"], 2);
        assert_eq!(s.project().unwrap().dataset.columns[0], Column::Text(vec![Some("NYC".into()), Some("NYC city".into()), Some("Boston".into())]));
        let script = rscript::script(s.project().unwrap());
        assert!(script.contains("d[2, \"city\"] <- \"NYC city\"") && script.contains("d[3, \"score\"] <- NA"), "{script}");
        s.handle("undo", json!({})).unwrap();
        assert_eq!(s.project().unwrap().dataset.columns[0], Column::Text(vec![Some("New York".into()), Some("new york city".into()), Some("Boston".into())]));
    }

    #[test]
    fn roles_units_and_notes_are_kept_in_the_project_and_a_sav_file() {
        let mut s = Session::new();
        s.handle("open_text", json!({ "name": "h.csv", "text": "id,height,group
1,170,1
2,182,2
" })).unwrap();
        s.handle("update_variable", json!({ "name": "id", "role": "id" })).unwrap();
        let d = s.handle("update_variable", json!({ "name": "height", "role": "outcome", "units": "cm", "notes": "Measured barefoot." })).unwrap();
        assert_eq!((d["variables"][1]["role"].as_str(), d["variables"][1]["units"].as_str(), d["variables"][1]["notes"].as_str()), (Some("outcome"), Some("cm"), Some("Measured barefoot.")));
        assert!(s.handle("update_variable", json!({ "name": "group", "role": "boss" })).unwrap_err().contains("isn't a role"));
        // Cleared with an empty role.
        s.handle("update_variable", json!({ "name": "id", "role": "" })).unwrap();
        assert_eq!(s.project().unwrap().dataset.variables[0].role, None);
        s.handle("update_variable", json!({ "name": "id", "role": "id" })).unwrap();
        // A project keeps them, and gets them back from its record when a program dropped the members it didn't know.
        let bytes = project::to_bytes(s.project().unwrap()).unwrap();
        let back = project::from_bytes(&bytes).unwrap();
        assert_eq!(back.dataset.variables[1].units, "cm");
        let mut stripped = s.project().unwrap().clone();
        for v in stripped.dataset.variables.iter_mut() {
            (v.role, v.units, v.notes) = (None, String::new(), String::new());
        }
        let back = project::from_bytes(&project::to_bytes(&stripped).unwrap()).unwrap();
        let v = &back.dataset.variables;
        assert_eq!((v[0].role, v[1].role, v[1].units.as_str(), v[1].notes.as_str()), (Some(prism_engine::model::Role::Id), Some(prism_engine::model::Role::Outcome), "cm", "Measured barefoot."));
        // A .sav file carries them as the format's role and as attributes, and reads them back.
        let to = prism_engine::convert::target("sav").unwrap();
        let sav = prism_engine::convert::write(&s.project().unwrap().dataset, None, to).unwrap();
        let (ds, _) = import::read_bytes("h.sav", "h", &sav.bytes, None).unwrap();
        assert_eq!((ds.variables[0].role, ds.variables[1].role, ds.variables[1].units.as_str(), ds.variables[1].notes.as_str(), ds.variables[2].role), (Some(prism_engine::model::Role::Id), Some(prism_engine::model::Role::Outcome), "cm", "Measured barefoot.", None));
        // Undo puts back the variable as it was.
        s.handle("undo", json!({})).unwrap();
        s.handle("undo", json!({})).unwrap();
        s.handle("undo", json!({})).unwrap();
        assert_eq!(s.project().unwrap().dataset.variables[1].units, "");
    }

    #[test]
    fn compute_previews_then_records_its_random_draws_with_the_seed() {
        let mut s = Session::new();
        s.handle("open_text", json!({ "name": "c.csv", "text": "pre,post\n10,12\n20,18\n,30\n" })).unwrap();
        let p = s.handle("compute_preview", json!({ "target": "gain", "formula": "post - pre" })).unwrap();
        assert_eq!((p["valid"].as_u64(), p["missing"].as_u64(), p["exists"].as_bool()), (Some(2), Some(1), Some(false)));
        assert_eq!(p["rows"][1]["new"], "-2");
        assert!(s.handle("compute_preview", json!({ "target": "g", "formula": "post +" })).unwrap_err().contains("can't be read"));
        assert_eq!(s.project().unwrap().dataset.variables.len(), 2, "a preview changes nothing");
        // Replacing: the preview shows the old values and counts the changes.
        let p = s.handle("compute_preview", json!({ "target": "post", "formula": "post * 2", "replace": true })).unwrap();
        assert_eq!((p["changed"].as_u64(), p["rows"][0]["old"].as_str(), p["rows"][0]["new"].as_str()), (Some(3), Some("12"), Some("24")));
        // Random draws: the preview and the change give the same numbers for a seed, and the seed is recorded.
        let p = s.handle("compute_preview", json!({ "target": "noise", "formula": "rnorm(0, 1)", "seed": 7 })).unwrap();
        let r = s.handle("compute_variable", json!({ "target": "noise", "formula": "rnorm(0, 1)", "seed": 7 })).unwrap();
        assert_eq!(r["seed"], 7);
        let made = match &s.project().unwrap().dataset.columns[2] {
            Column::Numeric(v) => v.clone(),
            _ => panic!(),
        };
        assert_eq!(p["rows"][0]["new"].as_str().unwrap(), prism_engine::model::format_code(made[0].unwrap()));
        let op = s.project().unwrap().operations.last().unwrap().clone();
        assert_eq!((op.args["random"]["generator"].as_str(), op.args["random"]["version"].as_u64(), op.args["random"]["seed"].as_u64()), (Some("SplitMix64"), Some(1), Some(7)));
        // Without a seed one is chosen, recorded, and repeats the draws when the change is made again (a script).
        let r = s.handle("compute_variable", json!({ "target": "u", "formula": "runif()" })).unwrap();
        let seed = r["seed"].as_u64().unwrap();
        assert_eq!(s.project().unwrap().operations.last().unwrap().args["seed"].as_u64(), Some(seed));
        let first = s.project().unwrap().dataset.columns[3].clone();
        s.handle("compute_variable", json!({ "target": "u", "formula": "runif()", "seed": seed, "replace": true })).unwrap();
        assert_eq!(s.project().unwrap().dataset.columns[3], first);
        let script = rscript::script(s.project().unwrap());
        assert!(script.contains("drew random numbers (SplitMix64, PrismStatistics random draws version 1, seed 7)"), "{script}");
    }

    #[test]
    fn a_frozen_report_keeps_its_results_and_a_live_one_flags_changes() {
        let mut s = Session::new();
        s.handle("open_text", json!({ "name": "r.csv", "text": "g,y\n1,3\n1,4\n1,6\n2,5\n2,7\n2,9\n" })).unwrap();
        s.handle("update_variable", json!({ "name": "g", "measure": "nominal" })).unwrap();
        let id = s.handle("descriptives", json!({ "variables": ["y"] })).unwrap()[0]["id"].as_u64().unwrap() as u32;
        let layout = s.handle("report_get", json!({})).unwrap();
        s.handle("report_set", json!({ "title": layout["title"], "blocks": [layout["blocks"][0], { "kind": "text", "text": "The mean was 5.67." }] })).unwrap();
        assert_eq!(s.handle("report_get", json!({})).unwrap()["review"], json!(["ok", "ok"]));
        // The data change: the result is out of date, and the text after it needs checking.
        s.handle("set_cell", json!({ "row": 0, "name": "y", "value": "30" })).unwrap();
        assert_eq!(s.handle("report_get", json!({})).unwrap()["review"], json!(["stale", "check_text"]));
        // An export stops on it, unless labeled incomplete.
        let checks = s.handle("export_check", json!({ "report": true })).unwrap();
        assert_eq!(checks["critical"].as_array().unwrap().len(), 1);
        assert!(s.handle("export", json!({ "format": "html", "report": true })).unwrap_err().contains("incomplete diagnostic report"));
        let html = s.handle("export", json!({ "format": "html", "report": true, "incomplete": true })).unwrap();
        let text = String::from_utf8(base64::engine::general_purpose::STANDARD.decode(html["base64"].as_str().unwrap()).unwrap()).unwrap();
        assert!(text.contains("Incomplete diagnostic report"), "the document says so");
        // Run again: the report follows the new result, which waits for review; reviewed, all is well.
        s.handle("rerun", json!({ "id": id })).unwrap();
        assert_eq!(s.handle("report_get", json!({})).unwrap()["review"], json!(["changed", "check_text"]));
        let v = s.handle("report_review", json!({})).unwrap();
        assert_eq!(v["review"], json!(["ok", "ok"]));
        let now = v["blocks"][0]["id"].as_u64().unwrap() as u32;
        // Frozen: the report keeps this result even after it is cleared from the output, and can't be edited.
        s.handle("report_freeze", json!({})).unwrap();
        s.handle("set_cell", json!({ "row": 1, "name": "y", "value": "40" })).unwrap();
        s.handle("rerun", json!({ "id": now })).unwrap();
        s.handle("clear_results", json!({})).unwrap();
        let v = s.handle("report_get", json!({})).unwrap();
        assert_eq!((v["blocks"][0]["id"].as_u64(), v["review"][0].as_str()), (Some(u64::from(now)), Some("frozen")));
        assert!(s.handle("report_set", json!({ "title": "x", "blocks": [] })).unwrap_err().contains("frozen"));
        let html = s.handle("export", json!({ "format": "html", "report": true })).unwrap();
        let text = String::from_utf8(base64::engine::general_purpose::STANDARD.decode(html["base64"].as_str().unwrap()).unwrap()).unwrap();
        assert!(text.contains("This report was frozen on") && text.contains("Descriptive"), "the frozen result is exported");
        // The project keeps the frozen report; unfrozen, results no longer in the output leave it.
        let back = project::from_bytes(&project::to_bytes(s.project().unwrap()).unwrap()).unwrap();
        assert!(back.report.as_ref().unwrap().frozen.is_some());
        let v = s.handle("report_unfreeze", json!({})).unwrap();
        assert!(v["frozen"].is_null() && v["blocks"].as_array().unwrap().iter().all(|b| b["kind"] != "result"));
    }

    #[test]
    fn markdown_latex_and_slides_export_the_results() {
        use base64::Engine as _;
        let mut s = Session::new();
        s.handle("open_text", json!({ "name": "d.csv", "text": "g,y\n1,3\n1,4\n1,6\n2,5\n2,7\n2,9\n" })).unwrap();
        s.handle("descriptives", json!({ "variables": ["y"] })).unwrap();
        s.handle("chart", json!({ "kind": "histogram", "variables": ["y"] })).unwrap();
        let get = |s: &mut Session, f: &str| {
            let r = s.handle("export", json!({ "format": f })).unwrap();
            (r["file_name"].as_str().unwrap().to_string(), base64::engine::general_purpose::STANDARD.decode(r["base64"].as_str().unwrap()).unwrap())
        };
        let names = |bytes: &[u8]| {
            let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes.to_vec())).unwrap();
            (0..z.len()).map(|i| z.by_index(i).unwrap().name().unwrap().to_string()).collect::<Vec<_>>()
        };
        let (n, md) = get(&mut s, "md");
        assert!(n.ends_with("(Markdown).zip"), "{n}");
        let files = names(&md);
        assert!(files.contains(&"output.md".to_string()) && files.contains(&"figures/figure-1.svg".to_string()), "{files:?}");
        let (_, tex) = get(&mut s, "tex");
        let files = names(&tex);
        assert!(files.contains(&"output.tex".to_string()) && files.contains(&"figures/figure-1.png".to_string()), "{files:?}");
        let (n, slides) = get(&mut s, "slides");
        assert!(n.ends_with("slides.html"));
        assert!(String::from_utf8(slides).unwrap().contains("class=\"slide\""));
    }

    #[test]
    fn disclosure_control_suppresses_small_counts_in_every_export() {
        use base64::Engine as _;
        let mut s = Session::new();
        s.handle("open_text", json!({ "name": "d.csv", "text": "g,y
1,3
1,4
1,6
1,2
1,8
1,1
2,5
2,7
3,9
" })).unwrap();
        s.handle("update_variable", json!({ "name": "g", "measure": "nominal" })).unwrap();
        s.handle("frequencies", json!({ "variables": ["g"] })).unwrap();
        s.handle("chart", json!({ "kind": "scatter", "x": "g", "y": "y" })).unwrap();
        let text = |s: &mut Session| String::from_utf8(base64::engine::general_purpose::STANDARD.decode(s.handle("export", json!({ "format": "html" })).unwrap()["base64"].as_str().unwrap()).unwrap()).unwrap();
        let before = text(&mut s);
        assert!(!before.contains("&lt; 5") && !before.contains("Disclosure control"));
        // What the export holds: two small counts (2 and 1), and a scatterplot of the cases.
        let c = s.handle("export_contents", json!({})).unwrap();
        assert_eq!(c["contents"][0]["contents"]["small_counts"], 2, "{c}");
        assert_eq!(c["contents"][1]["contents"]["case_charts"].as_array().unwrap().len(), 1);
        let set = s.handle("disclosure_set", json!({ "min_count": 5, "leave_out_cases": true })).unwrap();
        assert_eq!(set["contents"][0]["applied"]["suppressed"], 2);
        let after = text(&mut s);
        assert!(after.contains("&lt; 5") && after.contains("Disclosure control"), "the document says what was done");
        assert!(!after.contains("<svg"), "the scatterplot is left out");
        // A setting, not a data change: the script leaves it out, and it stays with the project.
        assert!(!crate::script::from_history(&s).unwrap().contains("disclosure"));
        assert!(s.handle("disclosure_set", json!({ "min_count": 500 })).is_err());
    }

    #[test]
    fn export_checks_warn_about_cases_left_out_and_keep_notes() {
        let mut s = Session::new();
        s.handle("open_text", json!({ "name": "x.csv", "text": "y,z\n1,1\n2,1\n,1\n4,1\n" })).unwrap();
        s.handle("descriptives", json!({ "variables": ["y"] })).unwrap();
        let c = s.handle("export_check", json!({})).unwrap();
        assert!(c["critical"].as_array().unwrap().is_empty());
        let w = c["warnings"].as_array().unwrap().iter().find(|w| w["key"].as_str().unwrap().starts_with("excluded:")).cloned().expect("a case left out is a warning");
        s.handle("export_acknowledge", json!({ "key": w["key"], "note": "Reported in the method section." })).unwrap();
        let c = s.handle("export_check", json!({})).unwrap();
        assert!(c["warnings"].as_array().unwrap().iter().any(|x| x["acknowledged"] == "Reported in the method section."));
        assert!(s.handle("export", json!({ "format": "html" })).is_ok(), "warnings don't stop an export");
    }

    #[test]
    fn practice_an_instructor_sets_stays_on_until_their_passphrase() {
        let mut s = Session::new();
        s.handle("open_text", json!({ "name": "p.csv", "text": "y\n1\n2\n3\n" })).unwrap();
        // A student may switch the plain setting either way.
        s.handle("record_settings", json!({ "hide_generated": true })).unwrap();
        s.handle("record_settings", json!({ "hide_generated": false })).unwrap();
        assert!(s.handle("record_settings", json!({ "hide_generated": false, "lock": "owl-42" })).unwrap_err().contains("tick that first"));
        assert!(s.handle("record_settings", json!({ "hide_generated": true, "lock": "ab" })).unwrap_err().contains("at least 4"));
        let v = s.handle("record_settings", json!({ "hide_generated": true, "lock": "owl-42" })).unwrap();
        assert_eq!((v["hide_generated"].as_bool(), v["locked"].as_bool()), (Some(true), Some(true)));
        // The passphrase isn't kept as written.
        let saved = String::from_utf8_lossy(&project::to_bytes(s.project().unwrap()).unwrap()).to_string();
        assert!(!saved.contains("owl-42"));
        let back = project::from_bytes(&project::to_bytes(s.project().unwrap()).unwrap()).unwrap();
        assert!(!serde_json::to_string(&back.operations).unwrap().contains("owl-42"));
        // Now only the passphrase changes it.
        assert!(s.handle("record_settings", json!({ "hide_generated": false })).unwrap_err().contains("instructor set"));
        assert!(s.handle("record_settings", json!({ "hide_generated": false, "unlock": "owl" })).unwrap_err().contains("isn't the passphrase"));
        let v = s.handle("record_settings", json!({ "hide_generated": false, "unlock": "owl-42" })).unwrap();
        assert_eq!((v["hide_generated"].as_bool(), v["locked"].as_bool()), (Some(false), Some(false)));
        // A prediction is the student's own entry.
        let r = s.handle("record_add", json!({ "kind": "prediction", "text": "I expect the scores to rise." })).unwrap();
        assert!(r["record"]["entries"].as_array().unwrap().iter().any(|e| e["kind"] == "prediction" && e["by"] == "student"));
    }

    /// A project file as another version might write it: project.json edited, then zipped again.
    fn rewritten(p: &Project, edit: impl Fn(&mut Value)) -> Vec<u8> {
        use std::io::{Read, Write};
        let bytes = project::to_bytes(p).unwrap();
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let mut text = String::new();
        zip.by_name("project.json").unwrap().read_to_string(&mut text).unwrap();
        let mut v: Value = serde_json::from_str(&text).unwrap();
        edit(&mut v);
        let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        out.start_file("project.json", zip::write::SimpleFileOptions::default()).unwrap();
        out.write_all(serde_json::to_string(&v).unwrap().as_bytes()).unwrap();
        out.finish().unwrap().into_inner()
    }

    #[test]
    fn a_project_from_a_newer_format_is_refused_and_one_from_an_older_version_opens() {
        let dir = std::env::temp_dir().join(format!("prism-newer-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = Session::new();
        s.handle("open_text", json!({ "name": "n.csv", "text": "g,y\n1,3\n2,5\n1,4\n" })).unwrap();
        s.handle("descriptives", json!({ "variables": ["y"] })).unwrap();
        let p = s.project().unwrap().clone();
        let newer = dir.join("newer.pstat");
        std::fs::write(&newer, rewritten(&p, |v| {
            v["version"] = json!(2);
            v["app_version"] = json!("9.1.0");
            v["colour_scheme"] = json!("dark");
            v["dataset"]["variables"][0]["provenance"] = json!("survey wave 2");
        }))
        .unwrap();
        // Both the reader and the program refuse it (PSTAT-1, rule P2) with a plain message naming the version that
        // saved it; the data already open stay open, and the file is left as it was.
        assert!(project::from_bytes(&std::fs::read(&newer).unwrap()).unwrap_err().to_string().contains("newer project format"));
        let mut t = Session::new();
        t.handle("open_text", json!({ "name": "x.csv", "text": "a\n1\n" })).unwrap();
        let e = t.handle("open_project", json!({ "path": newer })).unwrap_err();
        assert_eq!(e, "This project was saved by PrismStatistics 9.1.0 in a newer project format than this copy of PrismStatistics reads. Update PrismStatistics to open it.");
        assert_eq!(t.project().unwrap().dataset.variables[0].name, "a", "the data already open stay open");
        assert_eq!(t.state()["read_only"], Value::Null);
        assert!(project::from_bytes(&std::fs::read(&newer).unwrap()).is_err());
        // An older version's project opens as usual, with a note about the backup; this version's, with none.
        let older = dir.join("older.pstat");
        std::fs::write(&older, rewritten(&p, |v| v["app_version"] = json!("0.1.0"))).unwrap();
        let r = t.handle("open_project", json!({ "path": older })).unwrap();
        assert_eq!(r["state"]["read_only"], Value::Null);
        assert!(r["migration"]["notes"].as_array().unwrap().iter().any(|n| n.as_str().unwrap().contains("backup")), "{}", r["migration"]);
        let same = dir.join("same.pstat");
        std::fs::write(&same, project::to_bytes(&p).unwrap()).unwrap();
        assert!(t.handle("open_project", json!({ "path": same })).unwrap().get("migration").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn temporary_files_a_stopped_save_left_are_cleared_but_not_a_save_in_progress() {
        let dir = std::env::temp_dir().join(format!("prism-leftover-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = Session::new();
        s.handle("open_text", json!({ "name": "l.csv", "text": "a\n1\n" })).unwrap();
        let path = dir.join("study.pstat");
        s.handle("save_project", json!({ "path": path })).unwrap();
        let old = dir.join("study.pstat.4242-0.saving");
        let new = dir.join("study.pstat.4243-1.saving");
        let other = dir.join("other.pstat.4242-0.saving");
        for f in [&old, &new, &other] {
            std::fs::write(f, b"half").unwrap();
        }
        let two_hours_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(7200);
        for f in [&old, &other] {
            std::fs::File::options().write(true).open(f).unwrap().set_modified(two_hours_ago).unwrap();
        }
        let st = s.handle("storage", json!({})).unwrap();
        assert_eq!(st["leftovers"]["files"], 1, "{st}");
        assert!(st["backup"].is_null(), "no backup before a second save");
        s.handle("open_project", json!({ "path": path })).unwrap();
        assert!(!old.exists(), "opening clears the old one");
        assert!(new.exists() && other.exists(), "a recent one, and another project's, stay");
        s.handle("save_project", json!({})).unwrap();
        assert!(s.handle("storage", json!({})).unwrap()["backup"]["file"] == "study.backup.pstat");
        assert!(s.handle("clear_storage", json!({ "what": "everything" })).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn imputed_datasets_are_kept_and_pooled_analyses_run_and_export_to_r() {
        let mut s = Session::new();
        s.handle("open_text", json!({ "name": "m.csv", "text": "y,g,x\n3,1,1\n4,1,2\n,1,2\n6,2,3\n5,,3\n7,2,4\n,2,4\n9,3,5\n8,3,\n6,3,4\n4,1,2\n7,2,3\n" })).unwrap();
        let r = s.handle("mi_analysis", json!({ "analysis": "anova", "outcome": "y", "group": "g", "imputations": 5, "seed": 3 })).unwrap();
        let fields = &r[0]["bundle"]["fields"];
        assert!(fields["d1.f"].as_f64().is_some_and(|f| f > 0.0), "{fields}");
        assert!(r[0]["paragraph"].as_str().unwrap().contains("D1") || r[0]["paragraph"].as_str().unwrap().contains("pooled test"), "{}", r[0]["paragraph"]);
        let script = rscript::script(s.project().unwrap());
        assert!(script.contains("mice::D1(with(imp, lm(") && script.contains("method = \"pmm\""), "{script}");
        // Kept as data: imp 0 and 5 imputations of the 12 cases.
        let k = s.handle("impute_missing", json!({ "variables": ["y", "g", "x"], "imputations": 5, "seed": 3 })).unwrap();
        assert_eq!((k["dataset"]["rows"].as_u64(), k["seed"].as_u64()), (Some(72), Some(3)));
        let ds = &s.project().unwrap().dataset;
        assert_eq!(ds.variables.iter().map(|v| v.name.as_str()).collect::<Vec<_>>(), ["imp", "id", "y", "g", "x"]);
        assert_eq!(s.handle("record_get", json!({})).unwrap()["entries"][0]["text"].as_str().unwrap().contains("Imputed missing values"), true);
        assert!(rscript::script(s.project().unwrap()).contains("mice::as.mids"));
        assert!(s.handle("impute_missing", json!({ "variables": ["y"] })).unwrap_err().contains("at least two"));
    }
    /// A frozen report's chart pictures are cleaned when a project is opened, as the results' are (security recheck
    /// P-L3): its exports write them out as they are.
    #[test]
    fn a_frozen_reports_pictures_are_cleaned_on_open() {
        let mut s = Session::new();
        s.handle("open_text", json!({ "name": "d.csv", "text": "x\n1\n2\n3\n4\n" })).unwrap();
        s.handle("chart", json!({ "kind": "histogram", "variables": ["x"] })).unwrap();
        s.handle("report_freeze", json!({})).unwrap();
        let p = s.project.as_mut().unwrap();
        let frozen = &mut p.report.as_mut().unwrap().frozen.as_mut().unwrap().results;
        let svg = &mut frozen[0].bundle.charts[0].svg;
        *svg = svg.replacen("<svg", "<svg><script>alert(1)</script><meta http-equiv=\"refresh\" content=\"0\"/>", 1);
        let bytes = project::to_bytes(p).unwrap();
        let (opened, _) = project::from_bytes_any(&bytes).unwrap();
        for r in &opened.report.unwrap().frozen.unwrap().results {
            for c in &r.bundle.charts {
                assert!(!c.svg.contains("<script") && !c.svg.contains("<meta"), "{}", c.svg);
            }
        }
    }
}
