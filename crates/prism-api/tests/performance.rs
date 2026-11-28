//! Performance against the product specification's proposed targets (PERF-01).
//!
//! Not part of the ordinary test run: it builds large files and takes minutes. Run it in release mode, as the
//! installed program is built:
//!
//! ```text
//! cargo test --release -p prism-api --test performance -- --ignored --nocapture
//! ```
//!
//! `PRISM_PERF_CORES` (default 4) limits the run to that many physical cores (both threads of each, on Windows), as
//! the baseline laptop has four; 0 leaves every core. `PRISM_PERF_REPORT` writes the report (Markdown) to a file.
//! `PRISM_PERF_ROWS_LARGE` changes the five million rows of the grouped-summary fixture.
//!
//! Each scenario is timed through the same command layer the window uses (`Session::handle`), and the time to turn
//! the answer into the JSON the window receives is reported separately, as the specification asks ("compute time and
//! UI delivery measured separately"). Memory is the process's working set (current and peak), on Windows. What this
//! can't measure: cold start of the installed program, scrolling in the window's grid (only the engine's page fetch
//! is timed), and a machine with less memory (the peak is reported against 8 and 16 GB instead).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use prism_api::recovery::job_command;
use prism_api::Session;
use serde_json::{json, Value};

/// SplitMix64, so the fixtures are the same on every run.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn unit(&mut self) -> f64 {
        ((self.next() >> 11) as f64 + 0.5) / ((1u64 << 53) as f64)
    }
    fn normal(&mut self) -> f64 {
        let (u, v) = (self.unit(), self.unit());
        (-2.0 * u.ln()).sqrt() * (2.0 * std::f64::consts::PI * v).cos()
    }
}

#[cfg(windows)]
mod sys {
    #[repr(C)]
    #[derive(Default)]
    struct Counters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set: usize,
        working_set: usize,
        quota_peak_paged_pool: usize,
        quota_paged_pool: usize,
        quota_peak_non_paged_pool: usize,
        quota_non_paged_pool: usize,
        pagefile: usize,
        peak_pagefile: usize,
    }
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(process: isize, counters: *mut Counters, cb: u32) -> i32;
        fn SetProcessAffinityMask(process: isize, mask: usize) -> i32;
    }
    /// (current, peak) working set in bytes.
    pub fn memory() -> Option<(u64, u64)> {
        let mut c = Counters { cb: std::mem::size_of::<Counters>() as u32, ..Default::default() };
        // SAFETY: the counters are a plain struct of the size passed, for the current process's pseudo handle.
        let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) };
        (ok != 0).then_some((c.working_set as u64, c.peak_working_set as u64))
    }
    /// Keeps the process on the first `cores` physical cores (two logical processors each); false if refused.
    pub fn limit_cores(cores: usize) -> bool {
        let logical = (cores * 2).min(usize::BITS as usize - 1);
        // SAFETY: a mask for the current process's pseudo handle.
        unsafe { SetProcessAffinityMask(GetCurrentProcess(), (1usize << logical) - 1) != 0 }
    }
}

#[cfg(not(windows))]
mod sys {
    pub fn memory() -> Option<(u64, u64)> {
        None
    }
    pub fn limit_cores(_cores: usize) -> bool {
        false
    }
}

struct Report {
    rows: Vec<String>,
    misses: Vec<String>,
}

fn gb(bytes: u64) -> String {
    format!("{:.2} GB", bytes as f64 / 1e9)
}

fn kb(bytes: usize) -> String {
    format!("{:.1} KB", bytes as f64 / 1e3)
}

fn mb(bytes: usize) -> String {
    format!("{:.1} MB", bytes as f64 / 1e6)
}

impl Report {
    /// A timed scenario: seconds, an optional target in seconds, and a note.
    fn time(&mut self, scenario: &str, seconds: f64, target: Option<f64>, note: &str) {
        let memory = sys::memory().map_or("".into(), |(now, _)| gb(now));
        let verdict = match target {
            Some(t) if seconds <= t => format!("under {t} s: met"),
            Some(t) => {
                self.misses.push(format!("{scenario}: {seconds:.2} s (target {t} s)"));
                format!("under {t} s: **missed**")
            }
            None => "".into(),
        };
        let line = format!("| {scenario} | {} | {verdict} | {memory} | {note} |", secs(seconds));
        eprintln!("{line}");
        self.rows.push(line);
    }
    fn heading(&mut self, text: &str) {
        let line = format!("| **{text}** | | | | |");
        eprintln!("{line}");
        self.rows.push(line);
    }
}

fn secs(s: f64) -> String {
    if s < 0.01 { format!("{:.1} ms", s * 1000.0) } else { format!("{s:.2} s") }
}

/// Times `f`, returning its answer and the seconds it took.
fn timed<T>(f: impl FnOnce() -> T) -> (T, f64) {
    let t = Instant::now();
    let v = f();
    (v, t.elapsed().as_secs_f64())
}

/// Runs a command and times the answer and its JSON separately.
fn command(s: &mut Session, cmd: &str, args: Value) -> (f64, f64, usize) {
    let (answer, compute) = timed(|| s.handle(cmd, args.clone()));
    let answer = answer.unwrap_or_else(|e| panic!("{cmd}: {e}"));
    let (bytes, deliver) = timed(|| serde_json::to_vec(&answer).unwrap());
    (compute, deliver, bytes.len())
}

/// A CSV of `rows` cases: `numeric` columns of measurements (a few with integer codes), then `categories` columns of
/// category names and `texts` columns of free text.
fn csv(rows: usize, numeric: usize, categories: usize, texts: usize, seed: u64) -> String {
    let mut r = Rng(seed);
    let mut names: Vec<String> = (1..=numeric).map(|i| format!("x{i}")).collect();
    names.extend((1..=categories).map(|i| format!("c{i}")));
    names.extend((1..=texts).map(|i| format!("t{i}")));
    let mut out = names.join(",") + "\n";
    const CATS: [&str; 6] = ["North", "South", "East", "West", "Central", "Abroad"];
    const WORDS: [&str; 12] = ["the", "lab", "was", "quiet", "after", "lunch", "and", "nobody", "came", "back", "until", "three"];
    for _ in 0..rows {
        let mut cells: Vec<String> = Vec::with_capacity(names.len());
        for j in 0..numeric {
            // The first is a group code 1..10, the second a 1..5 rating, the rest measurements.
            cells.push(match j {
                0 => format!("{}", 1 + (r.unit() * 10.0) as u32),
                1 => format!("{}", 1 + (r.unit() * 5.0) as u32),
                _ => format!("{:.3}", 50.0 + 10.0 * r.normal() + j as f64),
            });
        }
        for _ in 0..categories {
            cells.push(CATS[(r.unit() * CATS.len() as f64) as usize].to_string());
        }
        for _ in 0..texts {
            let n = 3 + (r.unit() * 6.0) as usize;
            cells.push((0..n).map(|_| WORDS[(r.unit() * WORDS.len() as f64) as usize]).collect::<Vec<_>>().join(" "));
        }
        out += &cells.join(",");
        out.push('\n');
    }
    out
}

fn write(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

/// Opens a file through the command layer: source access (reading the bytes), parse and schema (the engine's
/// import), and the whole command with its JSON for the window.
fn open(rep: &mut Report, s: &mut Session, path: &Path, what: &str, target: Option<f64>) {
    let size = std::fs::metadata(path).unwrap().len() as usize;
    let (bytes, read) = timed(|| std::fs::read(path).unwrap());
    let name = path.file_name().unwrap().to_string_lossy().into_owned();
    let (_, parse) = timed(|| prism_engine::import::read_bytes(&name, "data", &bytes, None).unwrap());
    drop(bytes);
    let (answer, mut compute) = timed(|| s.handle("open_file", json!({ "path": path.to_string_lossy() })).unwrap());
    let mut answer = answer;
    // A workbook with several sheets asks which one first; the user picks the first.
    if let Some(sheet) = answer["choose_sheet"].get(0).and_then(Value::as_str).map(str::to_string) {
        let (again, t) = timed(|| s.handle("open_file", json!({ "path": path.to_string_lossy(), "sheet": sheet })).unwrap());
        answer = again;
        compute += t;
    }
    let (bytes, deliver) = timed(|| serde_json::to_vec(&answer).unwrap());
    rep.time(&format!("Open {what}"), compute - read, target, &format!("file {}; reading it {}, parse and schema {}, the whole command {} less the reading; its answer to the window {} ({})", mb(size), secs(read), secs(parse), secs(compute), secs(deliver), kb(bytes.len())));
}

#[test]
#[ignore = "builds large files and takes minutes; run with --release -- --ignored"]
fn performance_against_the_proposed_targets() {
    let cores: usize = std::env::var("PRISM_PERF_CORES").ok().and_then(|v| v.parse().ok()).unwrap_or(4);
    let limited = cores > 0 && sys::limit_cores(cores);
    let large_rows: usize = std::env::var("PRISM_PERF_ROWS_LARGE").ok().and_then(|v| v.parse().ok()).unwrap_or(5_000_000);
    let dir = std::env::temp_dir().join(format!("prism-performance-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut rep = Report { rows: Vec::new(), misses: Vec::new() };
    let started = Instant::now();

    // 100,000 by 20 numeric.
    rep.heading("100,000 cases by 20 numeric variables");
    let numeric = write(&dir, "numeric.csv", csv(100_000, 20, 0, 0, 1).as_bytes());
    let mut s = Session::new();
    open(&mut rep, &mut s, &numeric, "a 100,000 × 20 numeric CSV", Some(5.0));
    let all: Vec<String> = (1..=20).map(|i| format!("x{i}")).collect();
    let desc = json!({ "variables": all });
    let (cold, _, _) = command(&mut s, "descriptives", desc.clone());
    let (warm, deliver, json) = command(&mut s, "descriptives", desc.clone());
    rep.time("Descriptives of all 20, warm", warm, Some(1.0), &format!("cold {}; answer to the window {} ({})", secs(cold), secs(deliver), kb(json)));
    let medium_checks: Vec<(&str, &str, Value)> = vec![
        ("Frequencies of a 10-category variable", "frequencies", json!({ "variables": ["x1"] })),
        ("Correlation matrix of 20 variables", "correlation", json!({ "variables": all })),
        ("Regression on five predictors", "regression", json!({ "dependent": "x3", "covariates": ["x4", "x5", "x6", "x7", "x8"] })),
        ("One-way ANOVA across 10 groups", "anova_oneway", json!({ "dependent": ["x3"], "factor": "x1", "post_hoc": "tukey" })),
        ("Crosstabs, 10 by 5", "crosstabs", json!({ "row": "x1", "column": "x2", "chi_square": true })),
        ("Independent-samples t test", "ttest_independent", json!({ "test_variables": ["x3"], "grouping_variable": "x2", "groups": [1, 2] })),
    ];
    for (label, cmd, args) in &medium_checks {
        let (t, deliver, _) = command(&mut s, cmd, args.clone());
        rep.time(label, t, None, &format!("answer to the window {}", secs(deliver)));
    }
    let (_, page, _) = {
        let (t, d, b) = command(&mut s, "rows", json!({ "start": 99_000, "count": 100 }));
        (t, t + d, b)
    };
    rep.time("A page of 100 rows for the grid, near the end", page, None, "the engine's part of scrolling, with its JSON");
    let (t, _, _) = command(&mut s, "set_cell", json!({ "row": 5, "name": "x3", "value": "1" }));
    let (u, _, _) = command(&mut s, "undo", json!({}));
    rep.time("Edit a cell, then undo it", t + u, Some(1.0), &format!("edit {}, undo {} (with the 8 results above to check)", secs(t), secs(u)));
    let project = dir.join("numeric.pstat");
    let (t, _, _) = command(&mut s, "save_project", json!({ "path": project.to_string_lossy() }));
    rep.time("Save the project", t, None, &format!("file {}", mb(std::fs::metadata(&project).unwrap().len() as usize)));
    let mut other = Session::new();
    let (t, deliver, _) = command(&mut other, "open_project", json!({ "path": project.to_string_lossy() }));
    rep.time("Open the saved project", t, Some(5.0), &format!("answer to the window {}", secs(deliver)));
    drop(other);
    let mut rec = Session::with_recovery(dir.join("recovery"));
    rec.handle("open_project", json!({ "path": project.to_string_lossy() })).unwrap();
    rec.handle("descriptives", json!({ "variables": ["x3"] })).unwrap();
    let (t, _, _) = command(&mut rec, "autosave", json!({}));
    rep.time("Recovery copy (autosave)", t, Some(1.0), "the window is busy while it is written, every half minute with unsaved work");
    drop(rec);

    // Cancellation: a long forest on the 100,000 cases, cancelled after a second.
    let canceller = std::thread::spawn(|| {
        let until = Instant::now() + Duration::from_secs(60);
        loop {
            let running = job_command("job_status", &Value::Null).unwrap().unwrap();
            if let Some(j) = running.as_array().unwrap().iter().find(|j| j["label"] == "forest") {
                std::thread::sleep(Duration::from_secs(1));
                let at = Instant::now();
                job_command("cancel_job", &json!({ "id": j["id"] })).unwrap().unwrap();
                return Some(at);
            }
            if Instant::now() > until {
                return None;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    });
    let r = s.handle("forest", json!({ "dependent": "x3", "predictors": ["x4", "x5", "x6", "x7", "x8"], "n_trees": 10000 }));
    let back = Instant::now();
    let at = canceller.join().unwrap().expect("the forest started");
    assert!(r.unwrap_err().contains("cancelled"));
    rep.time("Cancel a long analysis (a 10,000-tree forest)", (back - at).as_secs_f64(), Some(1.0), "from Cancel to the window being free again");
    drop(s);

    // Mixed text, and a workbook.
    rep.heading("100,000 cases by 20 mixed variables");
    let mixed = write(&dir, "mixed.csv", csv(100_000, 10, 5, 5, 2).as_bytes());
    let mut s = Session::new();
    open(&mut rep, &mut s, &mixed, "a 100,000 × 20 CSV: 10 numeric, 5 category, 5 text", Some(5.0));
    let (ds, _) = prism_engine::import::read_file(&numeric).unwrap();
    let (xlsx, _) = prism_engine::dataset_export::to_xlsx(&ds).unwrap();
    let book = write(&dir, "numeric.xlsx", &xlsx);
    drop((ds, xlsx));
    open(&mut rep, &mut s, &book, "the 100,000 × 20 numeric data as a workbook (.xlsx)", Some(5.0));
    let (ds, _) = prism_engine::import::read_file(&numeric).unwrap();
    let sav = write(&dir, "numeric.sav", &prism_engine::dataset_export::to_sav(&ds, false).unwrap());
    drop(ds);
    open(&mut rep, &mut s, &sav, "the 100,000 × 20 numeric data as a .sav file", Some(5.0));
    drop(s);

    // Core option updates on a medium fixture.
    rep.heading("Core option updates, 5,000 cases by 20 variables");
    let medium = write(&dir, "medium.csv", csv(5_000, 20, 0, 0, 3).as_bytes());
    let mut s = Session::new();
    s.handle("open_file", json!({ "path": medium.to_string_lossy() })).unwrap();
    let mut updates = medium_checks.clone();
    updates.extend([
        ("Logistic regression on four predictors", "logistic", json!({ "dependent": "x2", "event": "1", "covariates": ["x4", "x5", "x6", "x7"] })),
        ("Cronbach's alpha of 10 items", "reliability", json!({ "items": ["x4", "x5", "x6", "x7", "x8", "x9", "x10", "x11", "x12", "x13"] })),
        ("Factor analysis of 10 variables", "factor", json!({ "variables": ["x4", "x5", "x6", "x7", "x8", "x9", "x10", "x11", "x12", "x13"], "factors": 2, "rotation": "promax" })),
        ("Mann-Whitney test", "mann_whitney", json!({ "test_variables": ["x3"], "grouping_variable": "x2", "groups": [1, 2] })),
        ("Chart: histogram", "chart", json!({ "kind": "histogram", "variables": ["x3"], "normal": true })),
        ("Chart: scatterplot with line", "chart", json!({ "kind": "scatter", "x": "x4", "y": "x3", "line": true })),
    ]);
    for (label, cmd, args) in &updates {
        command(&mut s, cmd, args.clone());
        let (t, deliver, _) = command(&mut s, cmd, args.clone());
        rep.time(label, t, Some(1.0), &format!("warm; answer to the window {}", secs(deliver)));
    }
    drop(s);
    std::fs::remove_file(&numeric).ok();
    std::fs::remove_file(&mixed).ok();

    // Five million rows.
    rep.heading(&format!("{} cases by 10 numeric variables", thousands(large_rows)));
    let big = {
        let path = dir.join("large.csv");
        let mut f = std::io::BufWriter::new(std::fs::File::create(&path).unwrap());
        let chunk = 500_000;
        for k in 0..large_rows.div_ceil(chunk) {
            let n = chunk.min(large_rows - k * chunk);
            let text = csv(n, 10, 0, 0, 100 + k as u64);
            let text = if k == 0 { &text[..] } else { &text[text.find('\n').unwrap() + 1..] };
            std::io::Write::write_all(&mut f, text.as_bytes()).unwrap();
        }
        path
    };
    let mut s = Session::new();
    open(&mut rep, &mut s, &big, &format!("a {} × 10 numeric CSV", thousands(large_rows)), None);
    let scale: Vec<String> = (3..=10).map(|i| format!("x{i}")).collect();
    let (t, deliver, _) = command(&mut s, "custom_tables", json!({ "rows": ["x1"], "scale": scale, "stats": ["n", "mean", "sd"] }));
    rep.time("Grouped summary: N, mean and SD of 8 variables in 10 groups", t, Some(30.0), &format!("Custom Tables; answer to the window {}", secs(deliver)));
    let (t, _, _) = command(&mut s, "descriptives", json!({ "variables": scale }));
    rep.time("Descriptives of 8 variables", t, None, "");
    let (t, _, _) = command(&mut s, "rows", json!({ "start": large_rows - 200, "count": 100 }));
    rep.time("A page of 100 rows for the grid, near the end", t, None, "");
    drop(s);
    std::fs::remove_file(&big).ok();

    let peak = sys::memory().map(|(_, p)| p);
    let mut out = vec![
        "# Performance (PERF-01)".to_string(),
        String::new(),
        format!("Measured {}: release build, {}.", chrono_free_date(), if limited { format!("limited to {cores} physical cores (both threads of each)") } else { "every core".into() }),
        format!("Logical processors seen by the program: {}. Total time {:.0} s.", std::thread::available_parallelism().map_or(0, |n| n.get()), started.elapsed().as_secs_f64()),
        match peak {
            Some(p) => format!("Peak working set {} ({} of an 8 GB machine, {} of a 16 GB one, before the system's own share).", gb(p), pct(p, 8), pct(p, 16)),
            None => "Memory not measured on this system.".into(),
        },
        String::new(),
        "| Scenario | Time | Target | Working set after | Notes |".into(),
        "|---|---|---|---|---|".into(),
    ];
    out.extend(rep.rows.iter().cloned());
    out.push(String::new());
    out.push(if rep.misses.is_empty() { "Every proposed target was met.".into() } else { format!("Missed: {}.", rep.misses.join("; ")) });
    let report = out.join("\n");
    eprintln!("\n{report}");
    if let Ok(path) = std::env::var("PRISM_PERF_REPORT") {
        std::fs::write(path, &report).unwrap();
    }
    std::fs::remove_dir_all(&dir).ok();
}

/// 5000000 as 5,000,000.
fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn pct(bytes: u64, gbs: u64) -> String {
    format!("{:.0}%", 100.0 * bytes as f64 / (gbs as f64 * 1024.0 * 1024.0 * 1024.0))
}

/// Today's date (UTC) from the system clock, as YYYY-MM-DD.
fn chrono_free_date() -> String {
    let days = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() / 86_400) as i64;
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}
