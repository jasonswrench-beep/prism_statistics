//! Concurrency: what happens when things overlap.
//!
//! * Two windows save the same project file at once, many times, while a third keeps opening it: every save and every
//!   open succeeds, the file is always one window's whole project, and the backup and no temporary file is left over.
//! * A save waits for an analysis that is running in the same window, and then saves its result; a cancelled analysis
//!   saves nothing. Progress and Cancel answer while the analysis holds the window.
//! * Two windows run analyses at once: each has its own job, and cancelling one leaves the other to finish.
//! * Several windows write their recovery copies at once while another lists them: every copy reads back whole.
//! * An AI-written paragraph that arrives after its result changed (the project was replaced, or the analysis rerun on
//!   other data) is refused rather than attached to the wrong numbers.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Barrier, Mutex};
use std::time::{Duration, Instant};

use prism_api::recovery::{job_command, Recovery};
use prism_api::Session;
use serde_json::{json, Value};

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("prism-concurrency-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A session with a dataset whose first variable is named `name`, and `results` descriptives in its output.
fn session(name: &str, rows: usize, results: usize) -> Session {
    let mut s = Session::new();
    let text: String = (0..rows).map(|i| format!("{},{}\n", i % 9, (i * 37 % 101) as f64 / 10.0)).collect();
    s.handle("open_text", json!({ "name": format!("{name}.csv"), "text": format!("{name},y\n{text}") })).unwrap();
    for _ in 0..results {
        s.handle("descriptives", json!({ "variables": [name, "y"] })).unwrap();
    }
    s
}

/// The first variable of a saved project, and its number of results.
fn saved(path: &Path) -> Result<(String, usize), String> {
    let p = prism_engine::project::load(path).map_err(|e| e.to_string())?;
    Ok((p.dataset.variables[0].name.clone(), p.results.len()))
}

fn leftovers(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir).unwrap().filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.contains(".saving")).collect()
}

#[test]
fn two_windows_save_one_file_at_once() {
    let dir = folder("saves");
    let path = dir.join("shared.pstat");
    let p = path.to_string_lossy().into_owned();
    // A first save, so the reader always has a file to open.
    session("a", 300, 2).handle("save_project", json!({ "path": p })).unwrap();
    let rounds = 40;
    let start = Arc::new(Barrier::new(3));
    let errors = Arc::new(Mutex::new(Vec::<String>::new()));
    let writers: Vec<_> = [("a", 2usize), ("b", 3usize)]
        .into_iter()
        .map(|(name, results)| {
            let (start, errors, p) = (start.clone(), errors.clone(), p.clone());
            std::thread::spawn(move || {
                let mut s = session(name, 300, results);
                start.wait();
                for k in 0..rounds {
                    if let Err(e) = s.handle("save_project", json!({ "path": p })) {
                        errors.lock().unwrap().push(format!("window {name}, save {k}: {e}"));
                    }
                }
            })
        })
        .collect();
    let reader = {
        let (start, errors, p) = (start.clone(), errors.clone(), p.clone());
        std::thread::spawn(move || {
            let mut s = Session::new();
            start.wait();
            let mut opened = 0;
            for k in 0..rounds * 3 {
                match s.handle("open_project", json!({ "path": p })) {
                    Ok(_) => opened += 1,
                    Err(e) => errors.lock().unwrap().push(format!("open {k}: {e}")),
                }
            }
            opened
        })
    };
    for w in writers {
        w.join().unwrap();
    }
    let opened = reader.join().unwrap();
    let errors = errors.lock().unwrap().clone();
    assert!(errors.is_empty(), "{} of {} saves and {} opens failed:\n{}", errors.len(), 2 * rounds, rounds * 3, errors.join("\n"));
    assert_eq!(opened, rounds * 3);
    let last = saved(&path).expect("the file is a whole project");
    assert!(last == ("a".into(), 2) || last == ("b".into(), 3), "the file is one window's project, not a mixture: {last:?}");
    let backup = saved(&prism_engine::project::backup_path(&path)).expect("the backup is a whole project");
    assert!(backup == ("a".into(), 2) || backup == ("b".into(), 3), "{backup:?}");
    assert!(leftovers(&dir).is_empty(), "temporary files left: {:?}", leftovers(&dir));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The running jobs are one list for the whole process, and the tests of this file run at once: the tests that start
/// and cancel jobs take turns, so each sees only its own.
static JOBS: Mutex<()> = Mutex::new(());

/// Waits (up to a minute) until a job with this label is running, and returns its id.
fn wait_for_job(label: &str) -> u64 {
    let until = Instant::now() + Duration::from_secs(60);
    while Instant::now() < until {
        let running = job_command("job_status", &Value::Null).unwrap().unwrap();
        if let Some(j) = running.as_array().unwrap().iter().find(|j| j["label"] == label) {
            return j["id"].as_u64().unwrap();
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    panic!("the {label} job never started");
}

#[test]
fn a_save_waits_for_the_running_analysis_and_keeps_its_result() {
    let _turn = JOBS.lock().unwrap_or_else(|e| e.into_inner());
    let dir = folder("job-save");
    let path = dir.join("study.pstat");
    let window = Arc::new(Mutex::new(session("x", 400, 1)));
    // The analysis holds the window, as a command does in the app.
    let analysis = {
        let window = window.clone();
        std::thread::spawn(move || window.lock().unwrap().handle("bootstrap", json!({ "statistic": "mean", "variables": ["y"], "resamples": 100000, "seed": 1 })))
    };
    let id = wait_for_job("bootstrap");
    // Progress answers without the window.
    let status = job_command("job_status", &Value::Null).unwrap().unwrap();
    assert!(status.as_array().unwrap().iter().any(|j| j["id"] == id));
    let save = {
        let (window, p) = (window.clone(), path.to_string_lossy().into_owned());
        std::thread::spawn(move || window.lock().unwrap().handle("save_project", json!({ "path": p })))
    };
    // While the analysis is still running, the file isn't written (checked in this order, so it holds however fast
    // either thread is: a file seen first means the analysis had already finished).
    std::thread::sleep(Duration::from_millis(20));
    let written = path.exists();
    let running = job_command("job_status", &Value::Null).unwrap().unwrap().as_array().unwrap().iter().any(|j| j["id"] == id);
    assert!(!(written && running), "the save waits for the analysis");
    analysis.join().unwrap().expect("the analysis finishes");
    save.join().unwrap().expect("the save goes through after it");
    assert_eq!(saved(&path).unwrap(), ("x".into(), 2), "the saved file has the analysis's result");
    assert!(!window.lock().unwrap().dirty);

    // A cancelled analysis adds nothing, and the save after it saves the project as it was.
    let analysis = {
        let window = window.clone();
        std::thread::spawn(move || window.lock().unwrap().handle("forest", json!({ "dependent": "y", "predictors": ["x"], "n_trees": 10000 })))
    };
    let id = wait_for_job("forest");
    let save = {
        let (window, p) = (window.clone(), path.to_string_lossy().into_owned());
        std::thread::spawn(move || window.lock().unwrap().handle("save_project", json!({ "path": p })))
    };
    assert_eq!(job_command("cancel_job", &json!({ "id": id })).unwrap().unwrap()["cancelled"], 1);
    assert!(analysis.join().unwrap().unwrap_err().contains("cancelled"));
    save.join().unwrap().expect("the save goes through");
    assert_eq!(saved(&path).unwrap(), ("x".into(), 2), "nothing from the cancelled analysis");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn two_windows_run_analyses_at_once_and_cancel_their_own() {
    let _turn = JOBS.lock().unwrap_or_else(|e| e.into_inner());
    let start = Arc::new(Barrier::new(2));
    let run = |command: &'static str, args: Value| {
        let start = start.clone();
        std::thread::spawn(move || {
            let mut s = session("x", 400, 0);
            start.wait();
            s.handle(command, args).map(|_| s.handle("results", json!({})).unwrap().as_array().unwrap().len())
        })
    };
    // One window grows a large forest; the other bootstraps.
    let long = run("forest", json!({ "dependent": "y", "predictors": ["x"], "n_trees": 10000 }));
    let short = run("bootstrap", json!({ "statistic": "mean", "variables": ["y"], "resamples": 20000, "seed": 2 }));
    let long_id = wait_for_job("forest");
    wait_for_job("bootstrap");
    // Two jobs at once, each with its own id.
    assert_ne!(long_id, wait_for_job("bootstrap"));
    // The bootstrap finishes while the forest is still growing; then only the forest is cancelled.
    assert_eq!(short.join().unwrap().expect("the other window's analysis finishes"), 1);
    assert!(!long.is_finished(), "the forest is still running");
    assert_eq!(job_command("cancel_job", &json!({ "id": long_id })).unwrap().unwrap()["cancelled"], 1);
    assert!(long.join().unwrap().unwrap_err().contains("cancelled"));
    let left = job_command("job_status", &Value::Null).unwrap().unwrap();
    assert!(left.as_array().unwrap().iter().all(|j| j["label"] != "forest" && j["label"] != "bootstrap"), "no job is left running: {left}");
}

#[test]
fn windows_write_recovery_copies_at_once() {
    let dir = folder("recovery");
    let windows = 4;
    let start = Arc::new(Barrier::new(windows + 1));
    let writers: Vec<_> = (0..windows)
        .map(|w| {
            let (start, dir) = (start.clone(), dir.clone());
            std::thread::spawn(move || {
                let mut s = session(&format!("w{w}"), 200, 1);
                s.recovery = Some(Recovery { dir, instance: format!("{w}"), stale_after: 0 });
                start.wait();
                for k in 0..30 {
                    s.handle("descriptives", json!({ "variables": ["y"] })).unwrap();
                    s.handle("autosave", json!({})).unwrap_or_else(|e| panic!("window {w}, autosave {k}: {e}"));
                }
                s
            })
        })
        .collect();
    let lister = {
        let (start, dir) = (start.clone(), dir.clone());
        std::thread::spawn(move || {
            let mut s = Session::new();
            s.recovery = Some(Recovery { dir, instance: "lister".into(), stale_after: 0 });
            start.wait();
            for _ in 0..200 {
                s.handle("recovery_list", json!({})).unwrap();
            }
        })
    };
    let sessions: Vec<Session> = writers.into_iter().map(|w| w.join().unwrap()).collect();
    lister.join().unwrap();
    for w in 0..windows {
        let copy = saved(&dir.join(format!("recovery-{w}.{}", prism_engine::project::EXTENSION))).unwrap_or_else(|e| panic!("window {w}'s copy: {e}"));
        assert_eq!(copy, (format!("w{w}"), 31), "window {w}'s copy is its own, with all its work");
    }
    // A window that is no longer running (every heartbeat counts as stale here) is offered to another.
    let mut other = Session::new();
    other.recovery = Some(Recovery { dir: dir.clone(), instance: "other".into(), stale_after: 0 });
    assert_eq!(other.handle("recovery_list", json!({})).unwrap().as_array().unwrap().len(), windows);
    drop(sessions);
    assert!(leftovers(&dir).is_empty(), "temporary files left: {:?}", leftovers(&dir));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_paragraph_written_for_a_result_that_changed_is_refused() {
    let mut s = session("x", 50, 1);
    let id = s.handle("results", json!({})).unwrap()[0]["id"].as_u64().unwrap();
    let bundle: prism_engine::ResultBundle = serde_json::from_value(s.handle("results", json!({})).unwrap()[0]["bundle"].clone()).unwrap();
    let input = prism_ai::prepare(&bundle).unwrap();
    let draft = json!({ "id": id, "input": input, "raw": "The mean was {mean}.", "seconds": 1.0 });
    // While the paragraph was being written, another project was opened: its first result has the same number.
    let mut replaced = session("z", 80, 1);
    assert_eq!(replaced.handle("results", json!({})).unwrap()[0]["id"].as_u64().unwrap(), id);
    let refused = replaced.handle("ai_store", draft.clone());
    assert!(refused.as_ref().is_err_and(|e| e.contains("changed")), "a draft for another project's result: {refused:?}");
    assert!(replaced.handle("results", json!({})).unwrap()[0]["ai"].is_null());
    // The same result, unchanged: the draft is kept.
    s.handle("ai_store", draft.clone()).expect("the draft is kept");
    assert!(!s.handle("results", json!({})).unwrap()[0]["ai"].is_null());
    // The data changed while a second draft was being written: the result is out of date, and the draft isn't kept.
    s.handle("set_cell", json!({ "row": 0, "name": "y", "value": "99" })).unwrap();
    let refused = s.handle("ai_store", draft);
    assert!(refused.as_ref().is_err_and(|e| e.contains("changed")), "a draft for numbers that are out of date: {refused:?}");
}
