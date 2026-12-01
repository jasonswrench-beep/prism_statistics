//! Instructor assignments and practice data (TEACH-05, T6-11).
//!
//! An assignment is an operation of its own in the project's record (`assignment`, the last one counts), never a data
//! change: `{ title, instructions, allowed, questions, practice?, locked?, by: "instructor" }`.
//!
//! * `allowed`: the analysis commands the assignment allows; empty allows every one. Others are refused while the
//!   assignment is in the project, and their menu items are dimmed.
//! * `questions`: `{ id, prompt, answer?, from?, tolerance, relative }`. The answer is a number, or `from`, an analysis
//!   (`command`, `args`) and one of its result fields, worked out on the data in the project when a student answers, so
//!   each student's own practice data has its own key. An answer counts when it is within `tolerance` of the key
//!   (a share of the key when `relative`).
//! * `practice`: the template, settings and seed of the practice data; Get Practice Data opens it, seeded by the
//!   assignment's seed and the student's name or ID, and carries the assignment along.
//! * `locked`: with a passphrase, only that passphrase changes the assignment or shows the key (kept as a salted
//!   fingerprint, as for interpretation practice). It keeps answers out of sight in the program; it isn't a security
//!   control, since the file can be read.
//!
//! Each answer a student checks is an `answer` operation: `{ question, value, correct }`, shown in the process record.

use prism_engine::analysis::teaching;
use prism_engine::model::Dataset;
use prism_engine::project::{Operation, Project};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{parse, Session};

pub(crate) fn is_teach(command: &str) -> bool {
    matches!(command, "assignment" | "answer")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct From {
    pub command: String,
    #[serde(default)]
    pub args: Value,
    pub field: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Question {
    pub id: String,
    pub prompt: String,
    #[serde(default)]
    pub answer: Option<f64>,
    #[serde(default)]
    pub from: Option<From>,
    #[serde(default)]
    pub tolerance: f64,
    #[serde(default)]
    pub relative: bool,
}

/// The assignment in force: the last `assignment` operation, unless it cleared it.
pub(crate) fn current(p: &Project) -> Option<&Operation> {
    p.operations.iter().rev().find(|o| o.command == "assignment").filter(|o| !o.args["cleared"].as_bool().unwrap_or(false))
}

/// The analyses the assignment allows, when it limits them.
pub(crate) fn allowed(p: &Project) -> Option<Vec<String>> {
    let a = current(p)?;
    let list: Vec<String> = a.args["allowed"].as_array()?.iter().filter_map(|v| v.as_str().map(str::to_string)).collect();
    (!list.is_empty()).then_some(list)
}

/// Refuses an analysis the assignment doesn't allow.
pub(crate) fn check_allowed(p: &Project, command: &str) -> Result<(), String> {
    match allowed(p) {
        Some(list) if !list.iter().any(|c| c == command) => Err(format!("This assignment ({}) doesn't use that procedure. It allows: {}.", current(p).and_then(|o| o.args["title"].as_str()).unwrap_or("untitled"), list.iter().map(|c| crate::mcp::title_of(c)).collect::<Vec<_>>().join(", "))),
        _ => Ok(()),
    }
}

fn key(ds: &Dataset, q: &Question) -> Result<f64, String> {
    if let Some(v) = q.answer {
        return Ok(v);
    }
    let f = q.from.as_ref().ok_or_else(|| format!("Question {} has no answer key.", q.id))?;
    let made = crate::run_command(ds, &f.command, &f.args).map_err(|e| format!("The answer key for question {} can't be worked out on these data: {e}", q.id))?;
    made.iter().find_map(|b| b.number(&f.field)).ok_or_else(|| format!("The answer key for question {} names a value ({}) its analysis doesn't give.", q.id, f.field))
}

fn within(given: f64, want: f64, q: &Question) -> bool {
    let tol = if q.relative { q.tolerance * want.abs() } else { q.tolerance };
    (given - want).abs() <= tol.max(1e-9 * want.abs().max(1.0))
}

fn salt() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(7) % (1u64 << 53)
}

fn unlocked(op: Option<&Operation>, pass: Option<&str>) -> bool {
    let Some(lock) = op.map(|o| &o.args["locked"]).filter(|l| l.is_object()) else { return true };
    let (s, print) = (lock["salt"].as_u64().unwrap_or(0), lock["print"].as_u64().unwrap_or(0));
    pass.is_some_and(|p| crate::record::lock_print(s, p) % (1u64 << 53) == print)
}

impl Session {
    pub(crate) fn teach_command(&mut self, command: &str, args: Value) -> Result<Value, String> {
        match command {
            "assignment_set" => {
                #[derive(Deserialize)]
                struct A {
                    title: String,
                    #[serde(default)]
                    instructions: String,
                    #[serde(default)]
                    allowed: Vec<String>,
                    #[serde(default)]
                    questions: Vec<Question>,
                    #[serde(default)]
                    practice: Option<Value>,
                    #[serde(default)]
                    lock: Option<String>,
                    #[serde(default)]
                    unlock: Option<String>,
                    #[serde(default)]
                    clear: bool,
                }
                let a: A = parse(args)?;
                let p = self.project()?;
                if !unlocked(current(p), a.unlock.as_deref()) {
                    return Err("The instructor locked this assignment; only their passphrase changes it.".into());
                }
                if a.clear {
                    self.record("assignment", json!({ "cleared": true, "by": "instructor" }))?;
                    return self.assignment_view(None);
                }
                if a.title.trim().is_empty() {
                    return Err("Give the assignment a title.".into());
                }
                for c in &a.allowed {
                    if !crate::ANALYSES.contains(&c.as_str()) {
                        return Err(format!("\"{c}\" isn't an analysis."));
                    }
                }
                let mut ids = std::collections::HashSet::new();
                for q in &a.questions {
                    if q.id.trim().is_empty() || !ids.insert(q.id.trim()) {
                        return Err("Each question needs its own number or name.".into());
                    }
                    if q.answer.is_none() && q.from.is_none() {
                        return Err(format!("Question {} needs an answer: a number, or a value from an analysis.", q.id));
                    }
                    if q.tolerance < 0.0 || !q.tolerance.is_finite() {
                        return Err(format!("Question {}: the tolerance can't be below 0.", q.id));
                    }
                    if let Some(f) = &q.from {
                        if !crate::ANALYSES.contains(&f.command.as_str()) {
                            return Err(format!("Question {}: \"{}\" isn't an analysis.", q.id, f.command));
                        }
                    }
                }
                if let Some(pr) = &a.practice {
                    let mut s = pr.clone();
                    s["seed"] = json!(1);
                    serde_json::from_value::<teaching::PracticeSpec>(s).map_err(|e| format!("The practice data settings: {e}"))?;
                }
                // A new passphrase locks it; keeping the old lock needs none.
                let locked = match a.lock.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    Some(pass) => {
                        let s = salt();
                        json!({ "salt": s, "print": crate::record::lock_print(s, pass) % (1u64 << 53) })
                    }
                    None => current(p).map(|o| o.args["locked"].clone()).unwrap_or(Value::Null),
                };
                self.record("assignment", json!({ "title": a.title.trim(), "instructions": a.instructions, "allowed": a.allowed, "questions": a.questions, "practice": a.practice, "locked": locked, "by": "instructor", "program": env!("CARGO_PKG_VERSION") }))?;
                self.assignment_view(a.lock.as_deref().or(a.unlock.as_deref()))
            }
            "assignment_get" => {
                #[derive(Deserialize)]
                struct A {
                    #[serde(default)]
                    unlock: Option<String>,
                }
                let a: A = parse(args)?;
                self.assignment_view(a.unlock.as_deref())
            }
            "assignment_answer" => {
                #[derive(Deserialize)]
                struct A {
                    question: String,
                    value: f64,
                }
                let a: A = parse(args)?;
                let p = self.project()?;
                let op = current(p).ok_or("There is no assignment in this project.")?;
                let qs: Vec<Question> = serde_json::from_value(op.args["questions"].clone()).unwrap_or_default();
                let q = qs.into_iter().find(|q| q.id == a.question).ok_or("The assignment has no such question.")?;
                if !a.value.is_finite() {
                    return Err("Type a number.".into());
                }
                let want = key(&p.dataset, &q)?;
                let correct = within(a.value, want, &q);
                self.record("answer", json!({ "question": q.id, "value": a.value, "correct": correct, "by": "student" }))?;
                Ok(json!({ "correct": correct, "assignment": self.assignment_view(None)? }))
            }
            "practice_data" => {
                #[derive(Deserialize)]
                struct A {
                    #[serde(default)]
                    spec: Option<Value>,
                    #[serde(default)]
                    student: Option<String>,
                    #[serde(default)]
                    seed: Option<u64>,
                }
                let a: A = parse(args)?;
                // From the assignment in the project, when it has practice data; otherwise from the settings given.
                let carried = self.project.as_ref().and_then(|p| current(p).filter(|o| o.args["practice"].is_object()).cloned());
                let mut spec = match (&a.spec, &carried) {
                    (Some(s), _) => s.clone(),
                    (None, Some(op)) => op.args["practice"].clone(),
                    (None, None) => return Err("Choose a template for the practice data.".into()),
                };
                let base = a.seed.or_else(|| spec["seed"].as_u64()).unwrap_or_else(crate::new_seed);
                let student = a.student.as_deref().map(str::trim).filter(|s| !s.is_empty());
                let seed = student.map_or(base, |s| teaching::student_seed(base, s));
                spec["seed"] = json!(seed);
                let ps: teaching::PracticeSpec = serde_json::from_value(spec.clone()).map_err(|e| format!("The practice data settings: {e}"))?;
                let ds = teaching::practice(&ps).map_err(|e| e.to_string())?;
                let n = ds.n_rows();
                let mut project = Project::new(ds, None);
                project.operations.push(Operation { before: None, seq: 1, command: "practice_data".into(), args: json!({ "spec": spec, "student": student, "base_seed": base, "random": prism_engine::random::recorded(seed) }) });
                if let Some(mut op) = carried {
                    op.seq = 2;
                    project.operations.push(op);
                }
                self.project = Some(project);
                self.path = None;
                self.changed();
                Ok(json!({ "dataset": self.summary()?, "state": self.state(), "cases": n, "seed": seed }))
            }
            _ => Err(format!("Unknown command \"{command}\".")),
        }
    }

    /// The assignment as a student sees it (the key only when unlocked or not locked), with their answers so far.
    fn assignment_view(&self, unlock: Option<&str>) -> Result<Value, String> {
        let p = self.project()?;
        let Some(op) = current(p) else { return Ok(json!({ "assignment": null })) };
        let open = unlocked(Some(op), unlock);
        let mut questions = op.args["questions"].clone();
        let answers: Vec<&Operation> = p.operations.iter().filter(|o| o.command == "answer" && o.seq > op.seq).collect();
        for q in questions.as_array_mut().into_iter().flatten() {
            let id = q["id"].clone();
            let last = answers.iter().rev().find(|o| o.args["question"] == id);
            q["given"] = last.map(|o| o.args["value"].clone()).unwrap_or(Value::Null);
            q["correct"] = last.map(|o| o.args["correct"].clone()).unwrap_or(Value::Null);
            q["tries"] = json!(answers.iter().filter(|o| o.args["question"] == id).count());
            if !open {
                if let Some(o) = q.as_object_mut() {
                    o.remove("answer");
                    o.remove("from");
                }
            }
        }
        Ok(json!({ "assignment": {
            "title": op.args["title"], "instructions": op.args["instructions"], "allowed": op.args["allowed"],
            "questions": questions, "practice": if open { op.args["practice"].clone() } else { json!(op.args["practice"].is_object()) },
            "locked": op.args["locked"].is_object(), "key_shown": open,
            // The version the instructor set it with (TEACH-06): another version can give other numbers.
            "set_with": op.args["program"], "running": env!("CARGO_PKG_VERSION"),
        } }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_assignment_limits_procedures_and_checks_answers_on_each_students_data() {
        let mut s = Session::new();
        s.handle("practice_data", json!({ "spec": { "template": "two_groups", "n": 20, "effect": 0.5 }, "seed": 11 })).unwrap();
        let q = json!([
            { "id": "1", "prompt": "The mean score in group A", "from": { "command": "descriptives", "args": { "variables": ["score"], "data": { "filter": "group == 1" } }, "field": "score.mean" }, "tolerance": 0.05 },
            { "id": "2", "prompt": "How many cases?", "answer": 40, "tolerance": 0 }
        ]);
        s.handle("assignment_set", json!({ "title": "Week 3", "instructions": "Compare the groups.", "allowed": ["descriptives", "ttest_independent"], "questions": q, "practice": { "template": "two_groups", "n": 20, "effect": 0.5, "seed": 99 }, "lock": "owl" })).unwrap();
        // Locked: the key is hidden, and only the passphrase changes it.
        let v = s.handle("assignment_get", json!({})).unwrap();
        assert!(v["assignment"]["questions"][0].get("from").is_none() && v["assignment"]["locked"] == true);
        assert!(s.handle("assignment_set", json!({ "title": "Mine" })).unwrap_err().contains("locked"));
        assert!(s.handle("assignment_get", json!({ "unlock": "owl" })).unwrap()["assignment"]["questions"][0].get("from").is_some());
        // Practice data per student, the assignment carried along.
        s.handle("practice_data", json!({ "student": "Ana Ruiz" })).unwrap();
        let ana = s.project.as_ref().unwrap().dataset.columns.clone();
        assert!(s.handle("correlation", json!({ "variables": ["score", "id"] })).unwrap_err().contains("doesn't use that procedure"));
        s.handle("descriptives", json!({ "variables": ["score"] })).unwrap();
        let want = crate::run_command(&s.project.as_ref().unwrap().dataset, "descriptives", &json!({ "variables": ["score"], "data": { "filter": "group == 1" } })).unwrap()[0].number("score.mean").unwrap();
        assert_eq!(s.handle("assignment_answer", json!({ "question": "1", "value": want + 0.04 })).unwrap()["correct"], true);
        assert_eq!(s.handle("assignment_answer", json!({ "question": "2", "value": 41 })).unwrap()["correct"], false);
        let v = s.handle("assignment_get", json!({})).unwrap();
        assert_eq!((v["assignment"]["questions"][1]["tries"].as_u64(), v["assignment"]["questions"][1]["correct"].as_bool()), (Some(1), Some(false)));
        // Another student gets other data, so another key.
        s.handle("practice_data", json!({ "student": "Ben Okafor" })).unwrap();
        assert_ne!(s.project.as_ref().unwrap().dataset.columns, ana);
        // The record shows the answers; the script leaves them out.
        s.handle("assignment_answer", json!({ "question": "2", "value": 40 })).unwrap();
        let r = s.handle("record_get", json!({})).unwrap().to_string();
        assert!(r.contains("Question 2") && r.contains("Week 3"), "{r}");
        assert!(!crate::script::from_history(&s).unwrap().contains("assignment"));
    }

    #[test]
    fn a_simulation_needs_no_data() {
        let mut s = Session::new();
        let out = s.handle("simulation", json!({ "kind": "coverage", "n": 10, "reps": 200, "seed": 4 })).unwrap();
        assert_eq!(out[0]["bundle"]["method_id"], "teaching.simulation");
        assert!(crate::rscript::script(s.project.as_ref().unwrap()).contains("t.test"));
    }
}
