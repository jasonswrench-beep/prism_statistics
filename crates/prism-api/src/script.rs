//! Scripts: the Paste button's destination and the batch runner's input.
//!
//! A script is plain text, one command per line: the command's name, a space, and its arguments as JSON, exactly as a
//! project records them. Lines starting with `#` are comments; blank lines are skipped. For example:
//!
//! ```text
//! # Exam study, spring term
//! open_file {"path": "C:\\Data\\exam.sav"}
//! update_variable {"name": "score", "missing_values": [-99]}
//! anova_oneway {"dependent": ["score"], "factor": "cond", "post_hoc": "tukey"}
//! ```
//!
//! Only commands that open data, change variables or cells, run an analysis, or export results may appear; anything
//! else (saving projects, settings, the AI connection) is refused with the line number, so a script can't change more
//! than it says.
//!
//! **Workflows** (REP-03): a script whose data come in as named inputs. `input {"role": "data", "schema": {...}}`
//! declares one, with the variables, types and categories the script expects; `open_file {"input": "data"}` opens the
//! file given for it. Before any line runs, each input's file is read and checked against its schema: a variable
//! missing, of another type, or with codes the schema doesn't list stops the run as a validation failure, with every
//! problem listed, so a repeat run on a new file never analyses data of another shape. `prism run` takes the files as
//! `--input data=new.csv` and ends with a distinct status: 0 done, 2 validation failure, 3 a command failed.

use serde_json::{json, Value};

use crate::{Session, ANALYSES};

/// The file extension of a script.
pub const EXTENSION: &str = "pscript";

/// Commands a script may use besides the analyses.
const OTHERS: [&str; 33] = ["input", "new_dataset", "add_variable", "rename_variable", "delete_variables", "delete_cases", "change_type", "replace_values", "sort_cases", "rank_cases", "standardize", "reverse_score", "date_parts", "date_difference", "health_fix", "paste_cells", "open_file", "open_shared_sheet", "open_google_sheet", "update_variable", "set_cell", "compute_variable", "recode", "scale_score", "set_data_settings", "clear_results", "export", "open_project", "append_cases", "merge_variables", "aggregate", "restructure_long", "restructure_wide"];

/// One command of a script, with its line number (from 1).
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub number: usize,
    pub command: String,
    pub args: Value,
}

/// The line of a script that runs `command` with `args`.
pub fn line(command: &str, args: &Value) -> String {
    format!("{command} {}", serde_json::to_string(args).unwrap_or_else(|_| "{}".into()))
}

/// Reads a script. Fails with the line number and the problem at the first line that isn't a command.
pub fn parse(text: &str) -> Result<Vec<Line>, (usize, String)> {
    let mut out = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let number = i + 1;
        let t = raw.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let (command, rest) = match t.find(|c: char| c.is_whitespace()) {
            Some(k) => (&t[..k], t[k..].trim()),
            None => (t, ""),
        };
        if !(ANALYSES.contains(&command) || OTHERS.contains(&command)) {
            return Err((number, format!("\"{command}\" isn't a command a script can run. Use an analysis (such as anova_oneway), open_file, update_variable, set_cell, clear_results or export.")));
        }
        let args: Value = if rest.is_empty() { json!({}) } else { serde_json::from_str(rest).map_err(|e| (number, format!("The arguments aren't valid JSON: {e}.")))? };
        if !args.is_object() {
            return Err((number, "The arguments must be a JSON object, in braces.".into()));
        }
        out.push(Line { number, command: command.to_string(), args });
    }
    Ok(out)
}

/// The files a script would write (exports and saved projects), in order, with whether each already exists, so the
/// window can show them and ask before a script replaces any.
pub fn outputs(text: &str) -> Vec<Value> {
    let Ok(lines) = parse(text) else { return Vec::new() };
    lines
        .iter()
        .filter_map(|l| {
            let path = l.args["path"].as_str()?;
            let ext = match l.command.as_str() {
                "export" => l.args["format"].as_str().map(|f| if f == "r" { "R" } else { f })?.to_string(),
                "save_project" => prism_engine::project::EXTENSION.to_string(),
                _ => return None,
            };
            let full = if prism_engine::import::extension(path).is_some_and(|e| e.eq_ignore_ascii_case(&ext)) { path.to_string() } else { format!("{path}.{ext}") };
            let refused = crate::local_path(&full).err();
            Some(json!({ "line": l.number, "command": l.command, "path": full, "exists": refused.is_none() && std::path::Path::new(&full).exists(), "refused": refused }))
        })
        .collect()
}

/// What a script run did: how many lines ran, the results it made, and the first error (with its line), if any. The
/// run stops at the first error so later lines never act on a state the script didn't expect. A script never replaces
/// an existing file (see `Session::may_write`).
pub fn run(session: &mut Session, text: &str) -> Value {
    run_with(session, text, &[])
}

/// As `run`, letting the script replace the existing files in `replace`, which the user agreed to.
pub fn run_with(session: &mut Session, text: &str, replace: &[String]) -> Value {
    let before = session.script_replace.replace(replace.to_vec());
    let r = run_lines(session, text);
    session.script_replace = before;
    r
}

fn run_lines(session: &mut Session, text: &str) -> Value {
    let lines = match parse(text) {
        Ok(l) => l,
        Err((line, message)) => return json!({ "ran": 0, "ids": [], "error": { "line": line, "message": message }, "status": "validation_failure" }),
    };
    // A workflow's inputs are checked before anything runs.
    let mut problems = Vec::new();
    for l in lines.iter().filter(|l| l.command == "input") {
        let role = l.args["role"].as_str().unwrap_or("data");
        match session.script_inputs.get(role).cloned() {
            None => problems.push(format!("line {}: give a file for the input \"{role}\"", l.number)),
            Some(file) => match file.read() {
                Err(e) => problems.push(format!("line {}: the file for \"{role}\" can't be read: {e}", l.number)),
                Ok(ds) => problems.extend(check_schema(&l.args["schema"], &ds).into_iter().map(|p| format!("{role}: {p}"))),
            },
        }
    }
    if !problems.is_empty() {
        let first = lines.iter().find(|l| l.command == "input").map_or(1, |l| l.number);
        return json!({ "ran": 0, "ids": [], "error": { "line": first, "message": format!("The input doesn't have the shape this workflow expects, so nothing ran: {}.", problems.join("; ")) }, "status": "validation_failure", "problems": problems });
    }
    let mut ids: Vec<u64> = Vec::new();
    for (k, l) in lines.iter().enumerate() {
        if l.command == "input" {
            continue;
        }
        // open_file {"input": "data"}: the file given for that input.
        let (command, args) = match (l.command.as_str(), l.args["input"].as_str()) {
            ("open_file", Some(role)) => match session.script_inputs.get(role).cloned() {
                Some(InputFile::Path(p)) => ("open_file".to_string(), json!({ "path": p, "options": l.args["options"] })),
                Some(InputFile::Bytes { file_name, base64 }) => ("open_bytes".to_string(), json!({ "file_name": file_name, "base64": base64, "options": l.args["options"] })),
                None => return json!({ "ran": k, "ids": ids, "error": { "line": l.number, "message": format!("Give a file for the input \"{role}\".") }, "status": "validation_failure" }),
            },
            _ => (l.command.clone(), l.args.clone()),
        };
        let args = if args["options"].is_null() { strip_null_options(args) } else { args };
        match session.handle(&command, args) {
            Ok(v) => {
                if ANALYSES.contains(&l.command.as_str()) {
                    ids.extend(v.as_array().into_iter().flatten().filter_map(|o| o["id"].as_u64()));
                }
            }
            Err(message) => return json!({ "ran": k, "ids": ids, "error": { "line": l.number, "message": message }, "status": "computation_failure" }),
        }
    }
    json!({ "ran": lines.len(), "ids": ids, "error": null })
}

/// The file given for a workflow's input: a path (the batch runner, the desktop window) or bytes (a browser).
#[derive(Debug, Clone)]
pub enum InputFile {
    Path(String),
    Bytes { file_name: String, base64: String },
}

impl InputFile {
    /// The data as the file holds them, to check against the schema.
    fn read(&self) -> Result<prism_engine::Dataset, String> {
        use base64::Engine as _;
        let (name, bytes) = match self {
            InputFile::Path(p) => (std::path::Path::new(p).file_name().and_then(|n| n.to_str()).unwrap_or("data").to_string(), std::fs::read(crate::local_path(p)?).map_err(|e| e.to_string())?),
            InputFile::Bytes { file_name, base64 } => (file_name.clone(), base64::engine::general_purpose::STANDARD.decode(base64.as_bytes()).map_err(|_| "the file could not be read".to_string())?),
        };
        prism_engine::import::read_bytes(&name, "input", &bytes, None).map(|(ds, _)| ds).map_err(|e| e.to_string())
    }
}

fn strip_null_options(mut args: Value) -> Value {
    if let Some(o) = args.as_object_mut() {
        o.remove("options");
    }
    args
}

/// A variable's type in a schema: numeric, text, or a date kind.
fn kind(ds: &prism_engine::Dataset, i: usize) -> String {
    match (ds.variables[i].date, &ds.columns[i]) {
        (Some(k), _) => format!("{k:?}").to_lowercase(),
        (None, prism_engine::Column::Numeric(_)) => "numeric".into(),
        (None, prism_engine::Column::Text(_)) => "text".into(),
    }
}

/// The values a categorical variable takes, as text (codes and their labels, or text values), when there are at
/// most 50; None for a scale variable or one with more.
fn categories(ds: &prism_engine::Dataset, i: usize) -> Option<Vec<String>> {
    let v = &ds.variables[i];
    if v.measure == prism_engine::Measure::Scale {
        return None;
    }
    let mut out: Vec<String> = v.value_labels.iter().map(|l| prism_engine::model::format_code(l.value)).collect();
    match &ds.columns[i] {
        prism_engine::Column::Numeric(x) => {
            for n in x.iter().flatten() {
                if v.missing_values.contains(n) {
                    continue;
                }
                let s = prism_engine::model::format_code(*n);
                if !out.contains(&s) {
                    out.push(s);
                }
            }
        }
        prism_engine::Column::Text(x) => {
            for s in x.iter().flatten() {
                if !out.contains(s) {
                    out.push(s.clone());
                }
            }
        }
    }
    (out.len() <= 50).then(|| {
        out.sort_by(|a, b| match (a.parse::<f64>(), b.parse::<f64>()) {
            (Ok(x), Ok(y)) => x.total_cmp(&y),
            _ => a.cmp(b),
        });
        out
    })
}

/// The schema of the variables at `which`: name, type, and categories for categorical ones, with a fingerprint of all
/// three, so two files of the same shape have the same one.
pub fn schema(ds: &prism_engine::Dataset, which: &[usize]) -> Value {
    let vars: Vec<Value> = which
        .iter()
        .map(|&i| {
            let mut v = json!({ "name": ds.variables[i].name, "type": kind(ds, i) });
            if let Some(c) = categories(ds, i) {
                v["categories"] = json!(c);
            }
            v
        })
        .collect();
    let text = serde_json::to_string(&vars).unwrap_or_default();
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    json!({ "variables": vars, "fingerprint": format!("{h:016x}") })
}

/// What doesn't match: each schema variable must be in the file, with the same type, and a categorical one may hold only
/// the categories listed (a code it doesn't list could be a new group, or a mistake, which a repeat run shouldn't analyse
/// without a look). Variables the schema doesn't name don't matter.
pub fn check_schema(schema: &Value, ds: &prism_engine::Dataset) -> Vec<String> {
    let mut out = Vec::new();
    for v in schema["variables"].as_array().into_iter().flatten() {
        let name = v["name"].as_str().unwrap_or("");
        let Some(i) = ds.find(name) else {
            out.push(format!("{name} is missing"));
            continue;
        };
        let want = v["type"].as_str().unwrap_or("");
        let have = kind(ds, i);
        if want != have {
            out.push(format!("{name} is {have} here, and the workflow expects {want}"));
            continue;
        }
        if let Some(allowed) = v["categories"].as_array() {
            let allowed: Vec<&str> = allowed.iter().filter_map(Value::as_str).collect();
            let mut new: Vec<String> = Vec::new();
            let seen = match &ds.columns[i] {
                prism_engine::Column::Numeric(x) => x.iter().flatten().filter(|n| !ds.variables[i].missing_values.contains(n)).map(|n| prism_engine::model::format_code(*n)).collect::<Vec<_>>(),
                prism_engine::Column::Text(x) => x.iter().flatten().cloned().collect(),
            };
            for s in seen {
                if !allowed.contains(&s.as_str()) && !new.contains(&s) {
                    new.push(s);
                }
            }
            if !new.is_empty() {
                new.truncate(10);
                out.push(format!("{name} holds {} the workflow doesn't list: {}", if new.len() == 1 { "a value" } else { "values" }, new.join(", ")));
            }
        }
    }
    out
}

/// The data as they were first opened (before any recorded change), when the record can rebuild them; otherwise the
/// data now, limited to the variables the file had (variables made later have later IDs).
fn as_opened(p: &prism_engine::project::Project) -> (prism_engine::Dataset, Vec<usize>) {
    let first = p.source.as_ref().map_or(p.dataset.variables.len(), |s| s.report.variables);
    let mut ds = p.dataset.clone();
    let mut later: Vec<&prism_engine::project::Operation> = p.operations.iter().filter(|o| o.before.is_some()).collect();
    later.sort_by_key(|o| std::cmp::Reverse(o.seq));
    let mut whole = true;
    for o in later {
        match o.before.as_ref().and_then(|b| prism_engine::versions::undo(&ds, b)) {
            Some(d) => ds = d,
            None => {
                whole = false;
                break;
            }
        }
    }
    if whole && ds.variables.len() == first {
        let all = (0..ds.variables.len()).collect();
        return (ds, all);
    }
    let ds = p.dataset.clone();
    let which = (0..ds.variables.len()).filter(|&i| ds.variables[i].id as usize <= first).collect();
    (ds, which)
}

/// The project's record as a workflow: an input with the schema of the data as first opened, and every step after,
/// ready to run on a new file of the same shape (Script › Save as workflow; `prism run --input data=new.csv`).
pub fn workflow_from_history(session: &Session) -> Result<String, String> {
    let p = session.project.as_ref().ok_or("Open a data file first.")?;
    if !p.operations.iter().any(|o| o.command == "import") {
        return Err("A workflow starts from a data file; these data weren't opened from one.".into());
    }
    let (mut ds, which) = as_opened(p);
    // Values and types as the file had them; measures, labels and missing codes as the workflow leaves them, since its
    // own steps set those (a variable it makes nominal is checked for categories).
    for v in ds.variables.iter_mut() {
        if let Ok(now) = p.dataset.variable(&v.name) {
            v.measure = now.measure;
            v.value_labels = now.value_labels.clone();
            v.missing_values = now.missing_values.clone();
        }
    }
    let s = schema(&ds, &which);
    let history = from_history(session)?;
    let mut out = vec![
        format!("# PrismStatistics workflow: the steps of this project, for data of the same shape ({} variables checked, fingerprint {}).", which.len(), s["fingerprint"].as_str().unwrap_or("")),
        "# Run it on another file with: prismstatistics-app.exe run workflow.pscript --input data=<file> (the program file in the PrismStatistics install folder), or from the Script screen.".to_string(),
        line("input", &json!({ "role": "data", "schema": s })),
    ];
    let import = p.operations.iter().find(|o| o.command == "import");
    let mut open = json!({ "input": "data" });
    if let Some(o) = import.map(|o| &o.args["options"]).filter(|o| o.is_object()) {
        open["options"] = o.clone();
    }
    out.push(line("open_file", &open));
    // The history's own lines, without its opening comments.
    out.extend(history.lines().filter(|l| !l.starts_with('#')).map(str::to_string));
    Ok(out.join("\n") + "\n")
}

/// The project's record as a script: what was done, in order, ready to save and run again on new data.
pub fn from_history(session: &Session) -> Result<String, String> {
    let p = session.project.as_ref().ok_or("Open a data file first.")?;
    let mut out = vec![format!("# PrismStatistics script ({} operations recorded)", p.operations.len())];
    for op in &p.operations {
        match op.command.as_str() {
            // The process record's entries are the people's words, not steps to repeat.
            "note" | "record_settings" | "disclosure" => {}
            c if crate::guide::is_guide(c) || crate::teach::is_teach(c) => {}
            "import" if op.args["pasted"].as_bool() == Some(true) => {
                out.push("# The data were pasted from the clipboard. Save them as a file (File › Export › Data), then give its path:".into());
                out.push(format!("# open_file {}", serde_json::to_string(&json!({ "path": "Pasted data.tsv" })).unwrap_or_default()));
            }
            "import" => {
                let name = op.args["file_name"].as_str().unwrap_or("the data file");
                out.push(format!("# The data came from {name}. To run this script on it, give its full path:"));
                out.push(format!("# open_file {}", serde_json::to_string(&json!({ "path": name })).unwrap_or_default()));
            }
            c if ANALYSES.contains(&c) || OTHERS.contains(&c) => {
                let mut args = op.args.clone();
                // A cell edit records the old value too; the script needs only the new one.
                if c == "set_cell" {
                    if let Some(o) = args.as_object_mut() {
                        o.remove("old");
                    }
                }
                if c == "replace_values" {
                    if let Some(o) = args.as_object_mut() {
                        o.remove("cells");
                    }
                }
                if c == "paste_cells" {
                    if let Some(o) = args.as_object_mut() {
                        o.remove("cells");
                        o.remove("new_cases");
                    }
                }
                // An append or merge read another file; a script names it by path.
                if c == "append_cases" || c == "merge_variables" {
                    if let Some(o) = args.as_object_mut() {
                        if let Some(name) = o.remove("file_name") {
                            out.push(format!("# The other file was {}; give its full path below.", name.as_str().unwrap_or("")));
                            o.insert("path".into(), name);
                        }
                    }
                }
                out.push(line(c, &args));
            }
            other => out.push(format!("# ({other} is not repeated by scripts)")),
        }
    }
    // The header counts the commands the script runs, as the Script screen's counter does.
    let commands = out.iter().skip(1).filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#')).count();
    out[0] = format!("# PrismStatistics script ({commands} command{} from the project's history)", if commands == 1 { "" } else { "s" });
    Ok(out.join("\n") + "\n")
}

/// How to call the batch runner.
pub const USAGE: &str = "run <script.pscript> [--data <file>] [--input <role>=<file>]... [--out <report.docx|.html|.pdf>] [--project <file.pstat>]";

/// Why the batch runner stopped, with the status it exits with (REP-03): 1 the command line or a file, 2 a workflow's
/// input didn't have the expected shape (nothing ran), 3 a command failed.
#[derive(Debug, Clone, PartialEq)]
pub struct BatchError {
    pub code: u8,
    pub message: String,
}

impl std::fmt::Display for BatchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl From<String> for BatchError {
    fn from(message: String) -> Self {
        BatchError { code: 1, message }
    }
}

impl From<&str> for BatchError {
    fn from(message: &str) -> Self {
        BatchError { code: 1, message: message.to_string() }
    }
}

/// The batch runner: `prism run` (the developer tool) and `prismstatistics-app.exe run` (the installed program). Paragraphs go to standard output, progress to standard
/// error; the first error comes back with its line number.
pub fn batch(args: &[String]) -> Result<(), BatchError> {
    let (script_path, flags) = args.split_first().ok_or_else(|| USAGE.to_string())?;
    let (mut data, mut out, mut project) = (None, None, None);
    let mut inputs: Vec<(String, String)> = Vec::new();
    let mut it = flags.iter();
    while let Some(f) = it.next() {
        let value = || -> Result<String, String> { Err(format!("{f} needs a value")) };
        match f.as_str() {
            "--data" => data = Some(it.next().cloned().map_or_else(value, Ok)?),
            "--out" => out = Some(it.next().cloned().map_or_else(value, Ok)?),
            "--project" => project = Some(it.next().cloned().map_or_else(value, Ok)?),
            "--input" => {
                let v = it.next().cloned().map_or_else(value, Ok)?;
                let (role, file) = v.split_once('=').ok_or_else(|| format!("--input needs role=file, such as --input data=new.csv; got {v}"))?;
                inputs.push((role.trim().to_string(), file.trim().to_string()));
            }
            other => return Err(format!("unknown option {other}\n{USAGE}").into()),
        }
    }
    let text = std::fs::read_to_string(crate::local_path(script_path)?).map_err(|e| format!("could not read {script_path}: {e}"))?;
    let mut s = Session::new();
    for (role, file) in &inputs {
        let full = std::fs::canonicalize(crate::local_path(file)?).map_err(|e| format!("could not find {file}: {e}"))?;
        s.script_inputs.insert(role.clone(), InputFile::Path(full.to_string_lossy().trim_start_matches(r"\\?\").to_string()));
    }
    if let Some(d) = &data {
        let full = std::fs::canonicalize(crate::local_path(d)?).map_err(|e| format!("could not find {d}: {e}"))?;
        s.handle("open_file", json!({ "path": full.to_string_lossy().trim_start_matches(r"\\?\") }))?;
        eprintln!("Opened {d}.");
    }
    let r = run(&mut s, &text);
    let made: Vec<u64> = r["ids"].as_array().into_iter().flatten().filter_map(|v| v.as_u64()).collect();
    for o in s.handle("results", json!({}))?.as_array().into_iter().flatten().filter(|o| made.contains(&o["id"].as_u64().unwrap_or(0))) {
        println!("## {}", o["bundle"]["title"].as_str().unwrap_or(""));
        match o["paragraph"].as_str() {
            Some(p) => println!("{}\n", prism_engine::export::plain_subscripts(p)),
            None => println!("(no paragraph: {})\n", o["bundle"]["status"]["reason"].as_str().unwrap_or("see the tables")),
        }
    }
    eprintln!("Ran {} command{}, {} result{}.", r["ran"], if r["ran"] == 1 { "" } else { "s" }, made.len(), if made.len() == 1 { "" } else { "s" });
    let failed = r["error"].as_object().map(|e| BatchError { code: if r["status"] == "validation_failure" { 2 } else { 3 }, message: format!("{script_path}, line {}: {}", e["line"], e["message"].as_str().unwrap_or("")) });
    // The report and project are still written after a failure part way, with what ran; but when that writing fails
    // too (a workflow of the wrong shape never opens its data), the script's own error is the one to report.
    let written = (|| -> Result<(), BatchError> {
        if let Some(o) = &out {
            let format = std::path::Path::new(o).extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).filter(|e| ["docx", "html", "pdf"].contains(&e.as_str())).ok_or("--out must end in .docx, .html or .pdf")?;
            let w = s.handle("export", json!({ "format": format, "path": o }))?;
            eprintln!("Wrote {}.", w["path"].as_str().unwrap_or(o));
        }
        if let Some(pp) = &project {
            let w = s.handle("save_project", json!({ "path": pp }))?;
            eprintln!("Saved {}.", w["path"].as_str().unwrap_or(pp));
        }
        Ok(())
    })();
    match (failed, written) {
        (Some(e), Err(w)) => {
            eprintln!("Nothing was written: {}", w.message);
            Err(e)
        }
        (Some(e), Ok(())) => Err(e),
        (None, w) => w,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_read_with_their_numbers() {
        let s = "# a comment\n\nfrequencies {\"variables\": [\"g\"]}\n  descriptives {\"variables\":[\"y\"]}\n";
        let l = parse(s).unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!((l[0].number, l[0].command.as_str()), (3, "frequencies"));
        assert_eq!(l[1].args["variables"][0], "y");
        assert_eq!(parse("save_project {}").unwrap_err().0, 1);
        assert!(parse("frequencies {oops}").unwrap_err().1.contains("JSON"));
        assert!(parse("frequencies [1]").unwrap_err().1.contains("object"));
        assert_eq!(line("frequencies", &json!({ "variables": ["g"] })), "frequencies {\"variables\":[\"g\"]}");
    }

    #[test]
    fn a_script_runs_until_its_first_error_and_history_runs_again() {
        let mut s = Session::new();
        s.handle("open_text", json!({ "name": "demo.csv", "text": "g,y\n1,3\n1,4\n1,6\n2,5\n2,7\n2,9\n" })).unwrap();
        let r = run(&mut s, "frequencies {\"variables\": [\"g\"]}\nupdate_variable {\"name\": \"y\", \"missing_values\": [9]}\ndescriptives {\"variables\": [\"y\"]}\nnope {}\n");
        assert_eq!(r["error"]["line"], 4);
        assert_eq!(r["ran"], 0, "a parse error stops the script before anything runs");
        let r = run(&mut s, "frequencies {\"variables\": [\"g\"]}\nupdate_variable {\"name\": \"y\", \"missing_values\": [9]}\ndescriptives {\"variables\": [\"y\"]}\ndescriptives {\"variables\": [\"zzz\"]}\n");
        assert_eq!(r["ran"], 3);
        assert_eq!(r["ids"].as_array().unwrap().len(), 2);
        assert_eq!(r["error"]["line"], 4);
        let text = from_history(&s).unwrap();
        assert!(text.contains("# open_file {\"path\":\"demo.csv\"}"), "{text}");
        assert!(text.contains("update_variable {"), "{text}");
        // The history (minus its comment lines) runs again on the same data.
        let mut again = Session::new();
        again.handle("open_text", json!({ "name": "demo.csv", "text": "g,y\n1,3\n1,4\n1,6\n2,5\n2,7\n2,9\n" })).unwrap();
        let r = run(&mut again, &text);
        assert!(r["error"].is_null(), "{r}");
        assert_eq!(r["ids"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn a_workflow_runs_again_on_a_file_of_the_same_shape_and_refuses_another() {
        let dir = std::env::temp_dir().join(format!("prism-workflow-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = Session::new();
        s.handle("open_text", json!({ "name": "wave1.csv", "text": "g,y,site\n1,3,N\n1,4,S\n2,6,N\n2,5,S\n1,7,N\n2,9,S\n" })).unwrap();
        s.handle("update_variable", json!({ "name": "g", "measure": "nominal", "value_labels": [{ "value": 1, "label": "A" }, { "value": 2, "label": "B" }] })).unwrap();
        s.handle("compute_variable", json!({ "target": "y2", "formula": "y * 2" })).unwrap();
        s.handle("descriptives", json!({ "variables": ["y2"] })).unwrap();
        let text = workflow_from_history(&s).unwrap();
        assert!(text.contains("input {\"role\":\"data\""), "{text}");
        assert!(text.contains("open_file {\"input\":\"data\"}"), "{text}");
        // The schema is the data as opened: y2 came later, so it isn't an input.
        let lines = parse(&text).unwrap();
        let schema = &lines.iter().find(|l| l.command == "input").unwrap().args["schema"];
        let names: Vec<&str> = schema["variables"].as_array().unwrap().iter().map(|v| v["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["g", "y", "site"]);
        assert_eq!(schema["variables"][0]["categories"], json!(["1", "2"]));
        assert!(schema["fingerprint"].as_str().is_some_and(|f| f.len() == 16));
        // A new file of the same shape: the steps run again.
        let good = dir.join("wave2.csv");
        std::fs::write(&good, "g,y,site,extra\n2,8,N,x\n1,2,S,y\n2,4,N,z\n").unwrap();
        let mut t = Session::new();
        t.script_inputs.insert("data".into(), InputFile::Path(good.to_string_lossy().into_owned()));
        let r = run(&mut t, &text);
        assert!(r["error"].is_null(), "{r}");
        assert_eq!(r["ids"].as_array().unwrap().len(), 1);
        assert_eq!(t.project.as_ref().unwrap().dataset.n_rows(), 3);
        // Another shape: nothing runs, and every problem is named.
        let bad = dir.join("wave3.csv");
        std::fs::write(&bad, "g,site\n3,N\n1,7\n").unwrap();
        let mut u = Session::new();
        u.script_inputs.insert("data".into(), InputFile::Path(bad.to_string_lossy().into_owned()));
        let r = run(&mut u, &text);
        assert_eq!((r["status"].as_str(), r["ran"].as_u64()), (Some("validation_failure"), Some(0)));
        let problems: Vec<&str> = r["problems"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
        assert!(problems.iter().any(|p| p.contains("y is missing")), "{problems:?}");
        assert!(problems.iter().any(|p| p.contains("g holds a value the workflow doesn't list: 3")), "{problems:?}");
        assert!(u.project.is_none(), "nothing was opened");
        // No file given: a validation failure too.
        let r = run(&mut Session::new(), &text);
        assert!(r["error"]["message"].as_str().unwrap().contains("give a file"), "{r}");
        // The batch runner's statuses.
        let script = dir.join("w.pscript");
        std::fs::write(&script, &text).unwrap();
        let sp = script.to_string_lossy().into_owned();
        assert!(batch(&[sp.clone(), "--input".into(), format!("data={}", good.display())]).is_ok());
        assert_eq!(batch(&[sp.clone(), "--input".into(), format!("data={}", bad.display())]).unwrap_err().code, 2);
        std::fs::write(dir.join("f.pscript"), "descriptives {\"variables\": [\"nothing\"]}\n").unwrap();
        assert_eq!(batch(&[dir.join("f.pscript").to_string_lossy().into_owned(), "--data".into(), good.to_string_lossy().into_owned()]).unwrap_err().code, 3);
        assert_eq!(batch(&[sp, "--input".into(), "nonsense".into()]).unwrap_err().code, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
