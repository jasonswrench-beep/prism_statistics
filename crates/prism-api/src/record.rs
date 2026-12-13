//! The process record (TEACH-02 to TEACH-04, GUIDE-01): what a student wrote about their work, kept in order with what
//! PrismStatistics did, and an instructor's review of a submitted project.
//!
//! Each entry is an operation in the project's record (PSTAT-1 section 6, PrismStatistics's own) with the command `note`:
//! `{ "kind", "text", "by", "at", "result"? , "revised"? }`. `by` is `student`, `instructor` or `program`, so what a
//! person wrote is never confused with what the program did. The program writes one kind itself: `guidance`, the
//! answers given in Help me choose and the version of its rules. Notes are not data changes: scripts, the R export and
//! Run again leave them out, and Undo doesn't remove them (they are edited or deleted in the record).
//!
//! The setting "hide generated paragraphs until the student has written an interpretation" is the operation
//! `record_settings` (the last one counts). An instructor can set it with a passphrase (interpretation practice,
//! TEACH-02): then only that passphrase changes it. The passphrase is kept as a salted fingerprint, never as written; it
//! keeps a student from switching practice off in the program, but it isn't a security control (the file can be edited).
//!
//! The record captures the work done in the project. It does not show how a student reasoned, and it does not prove who
//! did the work.

use serde::Deserialize;
use serde_json::{json, Value};

use crate::{parse, Session};

pub(crate) const KINDS: [&str; 8] = ["question", "prediction", "reason", "diagnostics", "interpretation", "reflection", "comment", "guidance"];

/// A passphrase's salted fingerprint (FNV-1a, 64 bits, run twice over salt and text): enough to tell a typed passphrase
/// from another, not to keep a determined person out.
pub(crate) fn lock_print(salt: u64, pass: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ salt;
    for _ in 0..2 {
        for b in salt.to_le_bytes().iter().chain(pass.trim().as_bytes()) {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    h
}

/// Commands that write a note or a setting: in the record but not data changes.
pub(crate) fn is_note(command: &str) -> bool {
    matches!(command, "note" | "record_settings" | "disclosure") || crate::guide::is_guide(command) || crate::teach::is_teach(command)
}

#[derive(Deserialize)]
struct Add {
    kind: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    by: Option<String>,
    #[serde(default)]
    at: Option<String>,
    #[serde(default)]
    result: Option<u32>,
    /// Help me choose: each question and the answer given, the rules' version, and the analysis it ended at.
    #[serde(default)]
    answers: Option<Value>,
    #[serde(default)]
    rules: Option<String>,
    #[serde(default)]
    ending: Option<String>,
}

impl Session {
    pub(crate) fn record_command(&mut self, command: &str, args: Value) -> Result<Value, String> {
        match command {
            "record_get" => self.record_view(),
            "record_add" => {
                let a: Add = parse(args)?;
                if !KINDS.contains(&a.kind.as_str()) {
                    return Err(format!("A record entry is one of: {}.", KINDS.join(", ")));
                }
                let by = a.by.clone().unwrap_or_else(|| if a.kind == "comment" { "instructor".into() } else { "student".into() });
                if !matches!(by.as_str(), "student" | "instructor" | "program") {
                    return Err("An entry is written by the student, the instructor or the program.".into());
                }
                // Only the program writes guidance, and only guidance is the program's.
                if (a.kind == "guidance") != (by == "program") {
                    return Err("Help me choose writes its own entries.".into());
                }
                if a.kind != "guidance" && a.text.trim().is_empty() {
                    return Err("Write something first.".into());
                }
                if let Some(id) = a.result {
                    if !self.project()?.results.iter().any(|r| r.id == id) {
                        return Err("That result is no longer in the output.".into());
                    }
                }
                let mut entry = json!({ "kind": a.kind, "text": a.text.trim(), "by": by });
                if let Some(at) = a.at {
                    entry["at"] = json!(at);
                }
                if let Some(id) = a.result {
                    entry["result"] = json!(id);
                }
                if a.kind == "guidance" {
                    entry["answers"] = a.answers.unwrap_or(Value::Array(Vec::new()));
                    entry["rules"] = json!(a.rules.unwrap_or_default());
                    entry["ending"] = json!(a.ending.unwrap_or_default());
                }
                let seq = self.record("note", entry)?;
                Ok(json!({ "seq": seq, "record": self.record_view()? }))
            }
            "record_edit" | "record_delete" => {
                #[derive(Deserialize)]
                struct A {
                    seq: u32,
                    #[serde(default)]
                    text: String,
                    #[serde(default)]
                    at: Option<String>,
                    #[serde(default)]
                    by: Option<String>,
                }
                let a: A = parse(args)?;
                let p = self.project_mut()?;
                let at = p.operations.iter().position(|o| o.seq == a.seq && o.command == "note").ok_or("That entry is no longer in the record.")?;
                let op = &mut p.operations[at];
                // A person changes only their own entries: the program's are fixed, and an instructor's comment isn't
                // the student's to edit.
                let owner = op.args["by"].as_str().unwrap_or("student").to_string();
                let who = a.by.unwrap_or_else(|| "student".into());
                if owner == "program" || owner != who {
                    return Err(if owner == "program" { "PrismStatistics's own entries can't be changed.".into() } else { format!("Only the {owner} can change this entry.") });
                }
                if command == "record_delete" {
                    p.operations.remove(at);
                } else {
                    if a.text.trim().is_empty() {
                        return Err("Write something first, or delete the entry.".into());
                    }
                    op.args["text"] = json!(a.text.trim());
                    op.args["revised"] = json!(a.at.unwrap_or_else(|| "yes".into()));
                }
                self.changed();
                self.record_view()
            }
            "record_settings" => {
                #[derive(Deserialize)]
                struct A {
                    hide_generated: bool,
                    /// The instructor's passphrase, to set practice so a student can't switch it off.
                    #[serde(default)]
                    lock: Option<String>,
                    /// The passphrase, to change practice that an instructor set.
                    #[serde(default)]
                    unlock: Option<String>,
                }
                let a: A = parse(args)?;
                let p = self.project()?;
                let current = p.operations.iter().rev().find(|o| o.command == "record_settings").map(|o| o.args.clone());
                if let Some(lock) = current.as_ref().map(|c| &c["locked"]).filter(|l| l.is_object()) {
                    let (salt, print) = (lock["salt"].as_u64().unwrap_or(0), lock["print"].as_u64().unwrap_or(0));
                    match a.unlock.as_deref() {
                        Some(pass) if lock_print(salt, pass) % (1u64 << 53) == print => {}
                        Some(_) => return Err("That isn't the passphrase the instructor set.".into()),
                        None => return Err("Your instructor set interpretation practice for this project, so it stays on. They can change it with their passphrase.".into()),
                    }
                }
                let mut entry = json!({ "hide_generated": a.hide_generated });
                if let Some(pass) = a.lock.as_deref().map(str::trim).filter(|p| !p.is_empty()) {
                    if !a.hide_generated {
                        return Err("Practice set by an instructor hides the template paragraphs; tick that first.".into());
                    }
                    if pass.chars().count() < 4 {
                        return Err("Choose a passphrase of at least 4 characters.".into());
                    }
                    let salt = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(7) % (1u64 << 53);
                    entry["locked"] = json!({ "salt": salt, "print": lock_print(salt, pass) % (1u64 << 53), "by": "instructor" });
                }
                self.record("record_settings", entry)?;
                self.record_view()
            }
            "reproduce" => self.reproduce(),
            _ => Err(format!("Unknown command \"{command}\".")),
        }
    }

    /// The record in order: the program's steps (with the results each made) and the people's entries.
    pub(crate) fn record_view(&self) -> Result<Value, String> {
        let p = self.project()?;
        let mut hide = false;
        let mut locked = false;
        let mut entries = Vec::new();
        for op in &p.operations {
            match op.command.as_str() {
                "record_settings" => {
                    hide = op.args["hide_generated"].as_bool().unwrap_or(false);
                    locked = op.args["locked"].is_object();
                }
                "assignment" => {
                    let text = match op.args["title"].as_str() {
                        Some(t) => format!("The instructor set the assignment “{t}”"),
                        None => "The instructor removed the assignment".to_string(),
                    };
                    entries.push(json!({ "seq": op.seq, "kind": "step", "by": "instructor", "text": text, "command": "assignment", "results": [] }));
                }
                "answer" => {
                    let verdict = if op.args["correct"].as_bool() == Some(true) { "within the tolerance" } else { "not within the tolerance" };
                    entries.push(json!({ "seq": op.seq, "kind": "step", "by": "student", "text": format!("Question {}: answered {} ({verdict})", op.args["question"].as_str().unwrap_or("?"), op.args["value"]), "command": "answer", "results": [] }));
                }
                "note" => {
                    let mut e = op.args.clone();
                    e["seq"] = json!(op.seq);
                    if let Some(id) = op.args["result"].as_u64() {
                        e["result_title"] = json!(p.results.iter().find(|r| u64::from(r.id) == id).map(|r| r.bundle.title.clone()));
                    }
                    entries.push(e);
                }
                c => {
                    let results: Vec<Value> = p.results.iter().filter(|r| r.operation == op.seq).map(|r| json!({ "id": r.id, "title": r.bundle.title })).collect();
                    let what = match c {
                        "import" if op.args["pasted"].as_bool() == Some(true) => "Pasted data from the clipboard".to_string(),
                        "import" => format!("Opened {}", op.args["file_name"].as_str().unwrap_or("the data")),
                        "new_dataset" => "Started a new dataset".to_string(),
                        "impute_missing" => format!("Imputed missing values in {} ({} datasets, seed {})", op.args["from"].as_str().unwrap_or("the data"), op.args["imputations"], op.args["seed"]),
                        "open_example" => "Opened example data".to_string(),
                        "r_run" => match op.args["title"].as_str().filter(|t| !t.trim().is_empty()) {
                            Some(t) => format!("Ran R code: {t}"),
                            None => "Ran R code".to_string(),
                        },
                        "practice_data" => match op.args["student"].as_str() {
                            Some(who) => format!("Made practice data for {who} (seed {})", op.args["random"]["seed"]),
                            None => format!("Made practice data (seed {})", op.args["random"]["seed"]),
                        },
                        _ => match crate::undo::label(c) {
                            Some(l) => l.to_string(),
                            None if !results.is_empty() => results[0]["title"].as_str().unwrap_or(c).to_string(),
                            // An analysis whose result was cleared or run again (Run again records it anew).
                            None => continue,
                        },
                    };
                    let mut e = json!({ "seq": op.seq, "kind": "step", "by": "program", "text": what, "command": c, "results": results });
                    // An R run keeps its code in the record, so a reader can see what was run without opening Settings….
                    if c == "r_run" {
                        e["code"] = op.args["code"].clone();
                    }
                    entries.push(e);
                }
            }
        }
        // Which results the student has interpreted, so generated paragraphs can stay hidden until then.
        let interpreted: Vec<u64> = entries.iter().filter(|e| e["kind"] == "interpretation" && e["by"] == "student").filter_map(|e| e["result"].as_u64()).collect();
        Ok(json!({ "entries": entries, "hide_generated": hide, "locked": locked, "interpreted": interpreted, "review": self.review }))
    }

    /// Runs every result's analysis again on the data it was made from, and compares the new numbers with the stored
    /// ones. A result made before the data were changed is run on that version of the data, rebuilt from the record
    /// (versions.rs); one stored before PrismStatistics kept data versions, or whose version can't be rebuilt, is
    /// listed as not compared.
    fn reproduce(&self) -> Result<Value, String> {
        use prism_engine::versions::{data_for, Unavailable};
        let p = self.project()?;
        let stale: Vec<u32> = self.outputs().into_iter().filter(|o| o.stale).map(|o| o.id).collect();
        let mut rows = Vec::new();
        for r in &p.results {
            let title = r.bundle.title.clone();
            let changed = stale.contains(&r.id);
            let data = match data_for(p, r) {
                Ok(d) => d,
                // A result from before versions were kept, while the data are as it read them.
                Err(Unavailable::NotKept) if !changed => p.dataset.clone(),
                Err(why) => {
                    let detail = match why {
                        Unavailable::NotKept => "The data changed after this result was made, and it was stored before PrismStatistics kept versions of the data, so it can't be checked.",
                        Unavailable::Undone => "It was made from a change to the data that was later undone, so those data are no longer in the project.",
                        Unavailable::Incomplete => "The data changed after this result was made, and the project no longer holds the version it was made from, so it can't be checked.",
                    };
                    rows.push(json!({ "id": r.id, "title": title, "outcome": "not_compared", "detail": detail }));
                    continue;
                }
            };
            let Some(op) = p.operations.iter().find(|o| o.seq == r.operation) else { continue };
            // R code from a project is never run by a check: only by the user's own Run again.
            if op.command == "r_run" {
                rows.push(json!({ "id": r.id, "title": title, "outcome": "not_compared", "detail": "It was computed outside PrismStatistics, by R; Check the numbers doesn't run R code. Run it again yourself to repeat it." }));
                continue;
            }
            let made = match crate::run_job(&data, &op.command, &op.args) {
                Ok(m) => m,
                Err(e) => {
                    rows.push(json!({ "id": r.id, "title": title, "outcome": "failed", "detail": format!("It could not be run again: {e}") }));
                    continue;
                }
            };
            // Which data it was checked against, when they aren't the data as they are now.
            let against = if changed { crate::made_from(p, r).map(|v| format!(" Checked against the data it was made from ({v}), since they changed afterwards.")).unwrap_or_default() } else { String::new() };
            let fresh = made.iter().map(|(b, _)| b).find(|b| b.title == r.bundle.title).or_else(|| made.first().map(|(b, _)| b));
            let (outcome, detail) = match fresh {
                None => ("differs", "Running it again gave no result.".to_string()),
                Some(b) if b.method_version != r.bundle.method_version => ("differs", format!("The method has changed since the result was made (method version {} then, {} in this version).", r.bundle.method_version, b.method_version)),
                Some(b) => match first_difference(&serde_json::to_value(&r.bundle.tables).unwrap_or_default(), &serde_json::to_value(&b.tables).unwrap_or_default(), "") {
                    None => ("same", "The same numbers.".to_string()),
                    Some(at) => ("differs", format!("A number differs ({at}).")),
                },
            };
            rows.push(json!({ "id": r.id, "title": title, "outcome": outcome, "detail": format!("{detail}{against}"), "data": crate::made_from(p, r) }));
        }
        Ok(json!({ "made_with": p.app_version, "checked_with": env!("CARGO_PKG_VERSION"), "results": rows }))
    }
}

/// Where two JSON values first differ, numbers compared to about nine significant digits (a stored result went through
/// JSON once). None when they agree.
fn first_difference(a: &Value, b: &Value, at: &str) -> Option<String> {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            let close = x == y || (x - y).abs() <= 1e-9 * x.abs().max(y.abs()).max(1.0);
            (!close).then(|| format!("{at}: {x} then, {y} now"))
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                return Some(format!("{at}: {} entries then, {} now", x.len(), y.len()));
            }
            x.iter().zip(y).enumerate().find_map(|(i, (p, q))| first_difference(p, q, &format!("{at}[{i}]")))
        }
        (Value::Object(x), Value::Object(y)) => x.iter().find_map(|(k, v)| first_difference(v, y.get(k).unwrap_or(&Value::Null), &if at.is_empty() { k.clone() } else { format!("{at}.{k}") })),
        _ => (a != b).then(|| format!("{at}: \"{}\" then, \"{}\" now", a.as_str().unwrap_or(&a.to_string()), b.as_str().unwrap_or(&b.to_string()))),
    }
}

#[cfg(test)]
mod tests {
    use crate::Session;
    use serde_json::json;

    fn session() -> Session {
        let mut s = Session::new();
        s.handle("open_text", json!({ "name": "study.csv", "text": "g,y\n1,3\n1,4\n1,6\n2,5\n2,7\n2,9\n" })).unwrap();
        s
    }

    #[test]
    fn an_r_run_shows_its_code_in_the_record() {
        let mut s = session();
        let p = s.project.as_mut().unwrap();
        let seq = p.operations.iter().map(|o| o.seq).max().unwrap_or(0) + 1;
        p.operations.push(prism_engine::project::Operation { before: None, seq, command: "r_run".into(), args: json!({ "code": "summary(d$y)", "title": "Summary" }) });
        let v = s.handle("record_get", json!({})).unwrap();
        let step = v["entries"].as_array().unwrap().iter().find(|e| e["command"] == "r_run").expect("the R run is listed");
        assert_eq!(step["code"], "summary(d$y)");
    }

    #[test]
    fn the_record_keeps_the_students_words_in_order_with_the_programs_steps() {
        let mut s = session();
        s.handle("record_add", json!({ "kind": "question", "text": "Do the groups differ?", "at": "2026-11-26T10:00" })).unwrap();
        s.handle("record_add", json!({ "kind": "guidance", "by": "program", "answers": [{ "ask": "How many groups?", "answer": "Two" }], "rules": "1", "ending": "Independent-samples t test" })).unwrap();
        let out = s.handle("ttest_independent", json!({ "test_variables": ["y"], "grouping_variable": "g", "groups": [1.0, 2.0] })).unwrap();
        let id = out[0]["id"].as_u64().unwrap();
        s.handle("record_add", json!({ "kind": "reason", "text": "Two independent groups.", "result": id })).unwrap();
        s.handle("record_add", json!({ "kind": "interpretation", "text": "Group 2 scored higher.", "result": id })).unwrap();
        let v = s.handle("record_get", json!({})).unwrap();
        let kinds: Vec<&str> = v["entries"].as_array().unwrap().iter().map(|e| e["kind"].as_str().unwrap()).collect();
        assert_eq!(kinds, ["step", "question", "guidance", "step", "reason", "interpretation"]);
        assert_eq!(v["interpreted"], json!([id]));
        // Only the program writes guidance, and the program's entries can't be changed.
        assert!(s.handle("record_add", json!({ "kind": "guidance", "text": "x" })).is_err());
        let guidance = v["entries"][2]["seq"].clone();
        assert!(s.handle("record_edit", json!({ "seq": guidance, "text": "changed" })).is_err());
        // An instructor's comment is the instructor's.
        let c = s.handle("record_add", json!({ "kind": "comment", "text": "Check the variances.", "result": id })).unwrap();
        assert!(s.handle("record_edit", json!({ "seq": c["seq"], "text": "mine now" })).unwrap_err().contains("instructor"));
        assert!(s.handle("record_edit", json!({ "seq": c["seq"], "text": "Check the spread.", "by": "instructor" })).is_ok());
        // Run again keeps the entries with the result's new run; scripts leave the entries out.
        s.handle("set_cell", json!({ "row": 0, "name": "y", "value": "4" })).unwrap();
        s.handle("rerun", json!({ "id": id })).unwrap();
        let v = s.handle("record_get", json!({})).unwrap();
        let new_id = s.project.as_ref().unwrap().results[0].id;
        assert!(v["entries"].as_array().unwrap().iter().filter(|e| e["kind"] == "interpretation").all(|e| e["result"] == json!(new_id)));
        let script = crate::script::from_history(&s).unwrap();
        assert!(!script.contains("note") && !script.contains("Group 2 scored"), "{script}");
        assert!(!crate::rscript::script(s.project.as_ref().unwrap()).contains("note"));
    }

    #[test]
    fn a_record_exports_with_its_results_in_place() {
        let mut s = session();
        s.handle("record_add", json!({ "kind": "question", "text": "Do the groups differ?" })).unwrap();
        s.handle("ttest_independent", json!({ "test_variables": ["y"], "grouping_variable": "g", "groups": [1.0, 2.0] })).unwrap();
        s.handle("record_add", json!({ "kind": "reflection", "text": "Small groups." })).unwrap();
        let out = s.handle("export", json!({ "format": "html", "record": true })).unwrap();
        let html = String::from_utf8(base64::Engine::decode(&base64::engine::general_purpose::STANDARD, out["base64"].as_str().unwrap()).unwrap()).unwrap();
        let (q, t, r) = (html.find("Do the groups differ?").unwrap(), html.find("PrismStatistics ran").unwrap(), html.find("Small groups.").unwrap());
        assert!(q < t && t < r, "in order");
        assert!(html.contains("Student, research question"));
    }

    #[test]
    fn a_review_copy_never_replaces_the_submitted_file_and_checks_the_numbers() {
        let mut s = session();
        s.handle("ttest_independent", json!({ "test_variables": ["y"], "grouping_variable": "g", "groups": [1.0, 2.0] })).unwrap();
        s.handle("record_add", json!({ "kind": "interpretation", "text": "Group 2 scored higher." })).unwrap();
        let dir = std::env::temp_dir().join(format!("prism-review-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let submitted = dir.join("submitted.pstat");
        s.handle("save_project", json!({ "path": submitted.to_string_lossy() })).unwrap();
        let before = std::fs::read(&submitted).unwrap();

        let mut t = Session::new();
        let r = t.handle("open_for_review", json!({ "path": submitted.to_string_lossy() })).unwrap();
        assert_eq!(r["state"]["review"], "submitted.pstat");
        assert!(r["state"]["path"].is_null());
        t.handle("record_add", json!({ "kind": "comment", "text": "Good." })).unwrap();
        assert!(t.handle("save_project", json!({ "path": submitted.to_string_lossy() })).unwrap_err().contains("another name"));
        t.handle("save_project", json!({ "path": dir.join("reviewed.pstat").to_string_lossy() })).unwrap();
        assert_eq!(std::fs::read(&submitted).unwrap(), before, "the submitted file is unchanged");
        let check = t.handle("reproduce", json!({})).unwrap();
        assert_eq!(check["results"][0]["outcome"], "same", "{check}");
        // Opening other work ends the review.
        t.handle("open_text", json!({ "name": "x.csv", "text": "a\n1\n" })).unwrap();
        assert!(t.handle("project_state", json!({})).unwrap()["review"].is_null());
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Results made before the data were changed are checked against the data they were made from, rebuilt from the
    /// record, also after saving and opening the project again; one made from an undone change says so.
    #[test]
    fn results_are_checked_against_the_data_they_were_made_from() {
        let mut s = session();
        let t = json!({ "test_variables": ["y"], "grouping_variable": "g", "groups": [1.0, 2.0] });
        let first = s.handle("ttest_independent", t.clone()).unwrap()[0]["id"].as_u64().unwrap();
        s.handle("set_cell", json!({ "row": 0, "name": "y", "value": "30" })).unwrap();
        let second = s.handle("ttest_independent", t.clone()).unwrap()[0]["id"].as_u64().unwrap();
        // A script's commands each keep their version, so a result it makes between two of them names its data.
        let r = s.handle("run_script", json!({ "text": "compute_variable {\"target\": \"y2\", \"formula\": \"y * 2\"}\nttest_independent {\"test_variables\": [\"y2\"], \"grouping_variable\": \"g\", \"groups\": [1, 2]}\nsort_cases {\"keys\": [{\"name\": \"y\", \"descending\": true}]}" })).unwrap();
        assert!(r["error"].is_null(), "{r}");
        s.handle("set_cell", json!({ "row": 1, "name": "y", "value": "" })).unwrap();
        let out = serde_json::to_value(s.outputs()).unwrap();
        let items = out.as_array().unwrap();
        assert_eq!(items.len(), 3);
        // The third doesn't change with the sort or the last edit, which leave y2's groups as they were.
        assert_eq!(items.iter().map(|i| i["stale"].as_bool().unwrap()).collect::<Vec<_>>(), [true, true, false]);
        let made: Vec<&str> = items.iter().map(|i| i["made_from"].as_str().unwrap()).collect();
        assert_eq!(made, ["data version 0, before any recorded change", "data version 1, after Edit cell", "data version 2, after Compute Variable"]);
        let check = |s: &mut Session| {
            let c = s.handle("reproduce", json!({})).unwrap();
            for (k, row) in c["results"].as_array().unwrap().iter().enumerate() {
                assert_eq!(row["outcome"], "same", "{c}");
                assert_eq!(row["detail"].as_str().unwrap().contains("Checked against the data it was made from"), k < 2, "{c}");
            }
            c
        };
        check(&mut s);
        // Saved and opened again: the patches the results need are kept.
        let dir = std::env::temp_dir().join(format!("prism-versions-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("versions.pstat");
        s.handle("save_project", json!({ "path": path.to_string_lossy() })).unwrap();
        let mut again = Session::new();
        again.handle("open_project", json!({ "path": path.to_string_lossy() })).unwrap();
        check(&mut again);
        // Clearing the output leaves no result needing a version, so a saved file keeps none of the patches.
        again.handle("clear_results", json!({})).unwrap();
        again.handle("save_project", json!({ "path": path.to_string_lossy() })).unwrap();
        let p = prism_engine::project::from_bytes(&std::fs::read(&path).unwrap()).unwrap();
        assert!(p.operations.iter().all(|o| o.before.is_none()));
        std::fs::remove_dir_all(&dir).ok();
        // A result made after a change that was then undone can't be checked, and says why.
        let mut u = session();
        u.handle("set_cell", json!({ "row": 0, "name": "y", "value": "30" })).unwrap();
        u.handle("ttest_independent", t).unwrap();
        u.handle("undo", json!({})).unwrap();
        let c = u.handle("reproduce", json!({})).unwrap();
        assert_eq!(c["results"][0]["outcome"], "not_compared", "{c}");
        assert!(c["results"][0]["detail"].as_str().unwrap().contains("later undone"), "{c}");
        let _ = (first, second);
    }

    #[test]
    fn a_changed_number_is_found() {
        let a = json!([{ "rows": [[{ "kind": "number", "value": 1.0 }]] }]);
        let b = json!([{ "rows": [[{ "kind": "number", "value": 1.0 + 1e-12 }]] }]);
        let c = json!([{ "rows": [[{ "kind": "number", "value": 1.01 }]] }]);
        assert!(super::first_difference(&a, &b, "").is_none());
        assert!(super::first_difference(&a, &c, "").unwrap().contains("1.01 now"));
    }
}
