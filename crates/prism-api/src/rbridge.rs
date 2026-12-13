//! The external R bridge (T7-08): R code the user writes, run by the R installed on this computer on a copy of the data,
//! its printed output and tables brought back as a result that says plainly it was computed outside PrismStatistics.
//!
//! * **Isolation.** Each run gets a new temporary folder holding the data as CSV (`data.csv`, codes as values) and the
//!   code; R starts there with `--vanilla` (no profile, no saved workspace), and the folder is removed afterwards. R gets
//!   no access to the project file. A run that takes longer than the time limit is stopped.
//! * **What comes back.** Everything R prints (up to 2,000 lines), and each table the code hands to `prism_table(x,
//!   "title")` (a data frame or matrix, written as CSV and read back). Plots aren't brought back.
//! * **Labeling.** The result's title starts "R (computed outside PrismStatistics)", its method note names the R version
//!   and says PrismStatistics didn't check the numbers, and a check says the same. Exports carry all three.
//! * **Never run by itself.** Opening a project, showing the output, checking whether results are out of date, and
//!   Check the numbers never run R code; only the user's own Run (and Run again) do. A result whose data changed is shown
//!   as out of date.

use std::io::Read as _;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use prism_engine::result::{CaseAccounting, Cell, Diagnostic, DiagnosticState, ResultBundle, Table};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{parse, Session};

pub const METHOD_ID: &str = "external.r";
const MAX_LINES: usize = 2000;
const PRELUDE: &str = r#"# PrismStatistics: the data, and the function that brings a table back.
d <- read.csv("data.csv", check.names = FALSE, na.strings = "")
.prism_n <- 0L
prism_table <- function(x, title = "") {
  .prism_n <<- .prism_n + 1L
  x <- as.data.frame(x)
  # Row names only when they name something (not R's own 1, 2, 3).
  if (.row_names_info(x) > 0) x <- cbind(` ` = rownames(x), x)
  write.csv(x, sprintf("prism_table_%03d.csv", .prism_n), row.names = FALSE, na = "")
  writeLines(as.character(title), sprintf("prism_table_%03d.txt", .prism_n))
  invisible(x)
}
cat("<<PRISM-R-VERSION>>", R.version.string, "\n")
"#;

/// Rscript: the one in PRISM_RSCRIPT, then the newest under the usual install folder (Windows), then the usual places on a
/// Mac (a program started from the Finder gets a PATH without them), then on the PATH.
pub fn find_rscript() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("PRISM_RSCRIPT") {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Some(p);
        }
    }
    if cfg!(windows) {
        for base in [std::env::var("ProgramFiles").unwrap_or_else(|_| "C:\\Program Files".into()), std::env::var("LOCALAPPDATA").map(|l| format!("{l}\\Programs")).unwrap_or_default()] {
            let root = PathBuf::from(base).join("R");
            if let Ok(rd) = std::fs::read_dir(&root) {
                let mut versions: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.join("bin").join("Rscript.exe").is_file()).collect();
                // The highest numbered release, compared as numbers (R-4.10.0 above R-4.9.3), and never R-devel while one exists.
                let num = |p: &PathBuf| -> Option<Vec<u32>> { p.file_name()?.to_str()?.strip_prefix("R-")?.split('.').map(|x| x.parse().ok()).collect() };
                versions.sort_by_key(|p| num(p));
                if let Some(v) = versions.iter().rev().find(|p| num(p).is_some()).or(versions.last()) {
                    return Some(v.join("bin").join("Rscript.exe"));
                }
            }
        }
    }
    if cfg!(target_os = "macos") {
        // CRAN's installer, then Homebrew on Apple silicon and on Intel.
        for p in ["/Library/Frameworks/R.framework/Resources/bin/Rscript", "/opt/homebrew/bin/Rscript", "/usr/local/bin/Rscript"] {
            let p = PathBuf::from(p);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    let exe = if cfg!(windows) { "Rscript.exe" } else { "Rscript" };
    std::env::var_os("PATH").and_then(|paths| std::env::split_paths(&paths).map(|d| d.join(exe)).find(|p| p.is_file()))
}

fn read_csv_table(path: &std::path::Path, title: String, id: usize) -> Option<Table> {
    let bytes = std::fs::read(path).ok()?;
    let (ds, report) = prism_engine::import::read_bytes("table.csv", "table", &bytes, None).ok()?;
    // The headers as R wrote them ("Pr(>|z|)", "lower 95%"), not the variable names opening the file made of them (PS-170).
    let columns: Vec<String> = ds.variables.iter().map(|v| report.renamed.iter().find(|(_, used)| *used == v.name).map_or_else(|| v.name.clone(), |(header, _)| header.clone())).collect();
    let rows: Vec<Vec<Cell>> = (0..ds.n_rows().min(5000))
        .map(|r| {
            ds.columns
                .iter()
                .map(|c| match c {
                    // Whole numbers as they are; very small ones (p values, say) in scientific notation rather than 0.0000.
                    prism_engine::model::Column::Numeric(v) => v[r].map_or(Cell::Empty, |x| if x.fract() == 0.0 && x.abs() < 1e15 { Cell::Text { text: format!("{}", x as i64) } } else if x.abs() < 1e-4 { Cell::Text { text: format!("{x:.3e}") } } else { Cell::Number { value: x, decimals: shown_decimals(x) } }),
                    prism_engine::model::Column::Text(v) => v[r].clone().map_or(Cell::Empty, |t| Cell::Text { text: t }),
                })
                .collect()
        })
        .collect();
    Some(Table { id: format!("table{id}"), title: if title.trim().is_empty() { format!("Table {id} from R") } else { title.trim().to_string() }, columns, rows, footnotes: vec!["Computed outside PrismStatistics, by R.".into()] })
}

/// Runs the code on the data and builds the result.
pub fn run_r(ds: &prism_engine::Dataset, code: &str, title: &str, timeout: u64) -> Result<ResultBundle, String> {
    let rscript = find_rscript().ok_or("R wasn't found on this computer. Install R, or give the path to Rscript in the environment variable PRISM_RSCRIPT, and run again.")?;
    // A folder of its own: the clock alone can give two runs started together the same name (Windows counts in 100 ns).
    static RUNS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let run = RUNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("prism-r-{}-{}-{run}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)));
    std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't make a folder for R to work in: {e}"))?;
    let cleanup = scopeguard(dir.clone());
    // User-missing codes go to R as NA, as the R script export treats them.
    let mut copy = ds.clone();
    for i in 0..copy.variables.len() {
        let name = copy.variables[i].name.clone();
        if let (Ok(cells), prism_engine::model::Column::Numeric(col)) = (ds.numeric_cells(&name), &mut copy.columns[i]) {
            for (v, c) in col.iter_mut().zip(cells) {
                if matches!(c, prism_engine::model::NumericCell::UserMissing(_)) {
                    *v = None;
                }
            }
        }
    }
    let csv = prism_engine::convert::write(&copy, None, prism_engine::convert::target("csv").map_err(|e| e.to_string())?).map_err(|e| e.to_string())?.bytes;
    std::fs::write(dir.join("data.csv"), csv).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("code.R"), format!("{PRELUDE}\n# The code as written:\n{code}\n")).map_err(|e| e.to_string())?;
    let mut child = Command::new(&rscript)
        .args(["--vanilla", "code.R"])
        .current_dir(&dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("R couldn't be started: {e}"))?;
    let started = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
            break s;
        }
        if started.elapsed() > Duration::from_secs(timeout) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("R was stopped after {timeout} seconds; nothing was added to the output."));
        }
        if prism_engine::job::cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            return Err("The R code was cancelled; nothing was added to the output.".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let mut out = String::new();
    let mut err = String::new();
    if let Some(mut o) = child.stdout.take() {
        let _ = o.read_to_string(&mut out);
    }
    if let Some(mut e) = child.stderr.take() {
        let _ = e.read_to_string(&mut err);
    }
    let version = out.lines().find_map(|l| l.strip_prefix("<<PRISM-R-VERSION>> ")).unwrap_or("R").trim().to_string();
    let lines: Vec<&str> = out.lines().filter(|l| !l.starts_with("<<PRISM-R-VERSION>>")).collect();
    let mut tables = Vec::new();
    let mut k = 1;
    while dir.join(format!("prism_table_{k:03}.csv")).is_file() && k <= 50 {
        let t = std::fs::read_to_string(dir.join(format!("prism_table_{k:03}.txt"))).unwrap_or_default();
        if let Some(tb) = read_csv_table(&dir.join(format!("prism_table_{k:03}.csv")), t, k) {
            tables.push(tb);
        }
        k += 1;
    }
    drop(cleanup);
    let n = ds.n_rows();
    let mut b = prism_engine::analysis::common::bundle(
        METHOD_ID,
        1,
        format!("R (computed outside PrismStatistics): {}", if title.trim().is_empty() { "your code" } else { title.trim() }),
        json!({ "code": code, "title": title }),
        CaseAccounting { by_variable: false, total: n, analyzed: n, excluded: Vec::new() },
        format!("Computed outside PrismStatistics, by {version}, from the user's own R code on a copy of the data (every case, codes as values, user-missing codes as NA; Select, Split and Weight Cases don't apply). PrismStatistics didn't compute or check these numbers."),
    );
    b.diagnostics.push(Diagnostic { id: "external".into(), title: "Computed outside PrismStatistics".into(), state: DiagnosticState::NotAssessed, message: format!("These numbers come from R ({version}) running your code, not from PrismStatistics's own checked methods, so its checks and its paragraph don't apply. Check the code and its output yourself.") });
    if !status.success() {
        let tail: Vec<&str> = err.lines().rev().take(15).collect::<Vec<_>>().into_iter().rev().collect();
        prism_engine::analysis::common::fail(&mut b, format!("R stopped with an error: {}", tail.join(" ").trim()));
    }
    let shown: Vec<Vec<Cell>> = lines.iter().take(MAX_LINES).map(|l| vec![Cell::Text { text: l.to_string() }]).collect();
    if !shown.is_empty() {
        b.tables.push(Table { id: "console".into(), title: "R output".into(), columns: vec!["Printed by R".into()], rows: shown, footnotes: if lines.len() > MAX_LINES { vec![format!("The first {MAX_LINES} of {} lines.", lines.len())] } else { Vec::new() } });
    }
    // R prints "Warning message(s):" and the warnings themselves on the lines after it: keep them all (up to 20 lines),
    // from the first line that mentions a warning.
    let warnings: Vec<&str> = err.lines().skip_while(|l| !l.to_lowercase().contains("warning")).map(str::trim).filter(|l| !l.is_empty()).take(20).collect();
    if status.success() && !warnings.is_empty() {
        b.diagnostics.push(Diagnostic { id: "rwarnings".into(), title: "Warnings from R".into(), state: DiagnosticState::ReviewNeeded, message: warnings.join(" ") });
    }
    b.tables.extend(tables);
    Ok(b)
}

/// The decimals a value R wrote has, up to 4: 0.25 shows as 0.25, not 0.2500, and a value R already rounded keeps its
/// digits (PS-100, PS-170).
fn shown_decimals(x: f64) -> u8 {
    let s = format!("{x}");
    s.split_once('.').map_or(0, |(_, f)| f.len().min(4)) as u8
}

/// Removes the working folder when dropped.
struct Guard(PathBuf);
impl Drop for Guard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn scopeguard(p: PathBuf) -> Guard {
    Guard(p)
}

impl Session {
    pub(crate) fn r_command(&mut self, command: &str, args: Value) -> Result<Value, String> {
        match command {
            "r_status" => Ok(json!({ "found": find_rscript().is_some(), "path": find_rscript().map(|p| crate::support::mask(&p.to_string_lossy())) })),
            "r_run" => {
                #[derive(Deserialize)]
                struct A {
                    code: String,
                    #[serde(default)]
                    title: String,
                    #[serde(default = "two_minutes")]
                    timeout: u64,
                }
                fn two_minutes() -> u64 {
                    120
                }
                let a: A = parse(args.clone())?;
                if a.code.trim().is_empty() {
                    return Err("Write some R code to run.".into());
                }
                let ds = self.project()?.dataset.clone();
                let bundle = run_r(&ds, &a.code, &a.title, a.timeout.clamp(5, 3600))?;
                let seq = self.record("r_run", json!({ "code": a.code, "title": a.title }))?;
                let p = self.project_mut()?;
                let version = prism_engine::versions::current(p);
                let id = p.results.iter().map(|r| r.id).max().unwrap_or(0) + 1;
                // Shown as up to date until the data it read change (it is never run again just to check).
                let op = p.operations.iter().find(|o| o.seq == seq).cloned().expect("recorded");
                let key = crate::recheck::Hashes::new(&p.dataset).key(&op);
                p.results.push(prism_engine::project::StoredResult { id, operation: seq, bundle, paragraph: None, ai: None, checked: Some((key, false)), data: Some(version) });
                Ok(json!(self.outputs().into_iter().filter(|o| o.id == id).collect::<Vec<_>>()))
            }
            _ => Err(format!("Unknown command \"{command}\".")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn r_code_runs_outside_and_comes_back_labeled() {
        if find_rscript().is_none() {
            eprintln!("R isn't installed here; the R bridge test is skipped.");
            return;
        }
        let mut s = Session::new();
        s.handle("open_text", json!({ "name": "d.csv", "text": "x,y
1,2
2,4
3,5
4,8
-9,99
" })).unwrap();
        s.handle("update_variable", json!({ "name": "x", "missing_values": [-9.0] })).unwrap();
        let out = s.handle("r_run", json!({ "code": "m <- lm(y ~ x, data = d)
print(coef(m))
prism_table(summary(m)$coefficients, \"Coefficients\")", "title": "A line" })).unwrap();
        let b = &out[0]["bundle"];
        assert!(b["title"].as_str().unwrap().starts_with("R (computed outside PrismStatistics)"));
        assert!(b["method_note"].as_str().unwrap().contains("didn't compute or check"));
        let text = b.to_string();
        assert!(text.contains("Coefficients") && text.contains("1.9"), "{text}: the case with x's missing code is left out as NA");
        // Not out of date when shown, and Check the numbers doesn't run it.
        assert_eq!(out[0]["stale"], false);
        let check = s.handle("reproduce", json!({})).unwrap().to_string();
        assert!(check.contains("doesn't run R code"), "{check}");
        // A failing script is a failed result with R's message, not a crash.
        let bad = s.handle("r_run", json!({ "code": "stop('no such thing')" })).unwrap();
        assert!(bad[0]["bundle"]["status"].to_string().contains("no such thing"));
        // Every warning line shows, a table without row names gets no row-name column, and a tiny p isn't 0.0000.
        let w = s.handle("r_run", json!({ "code": "f <- function() { warning('first thing'); warning('second thing') }\nf()\nx <- data.frame(a = c(1.5, 2.5), p = c(1e-10, 0.5))\nrownames(x) <- NULL\nprism_table(x, 'T')" })).unwrap();
        let wb = w[0]["bundle"].to_string();
        assert!(wb.contains("first thing") && wb.contains("second thing"), "{wb}");
        let tb = w[0]["bundle"]["tables"].as_array().unwrap().iter().find(|t| t["title"] == "T").unwrap().clone();
        assert_eq!(tb["columns"], json!(["a", "p"]), "{tb}");
        assert!(tb.to_string().contains("1.000e-10"), "{tb}");
        // R's headers come back as written, and 0.5 isn't padded to 0.5000 (PS-100, PS-170).
        let coef = out[0]["bundle"]["tables"].as_array().unwrap().iter().find(|t| t["title"] == "Coefficients").unwrap().clone();
        assert!(coef["columns"].as_array().unwrap().iter().any(|c| c == "Pr(>|t|)") && coef["columns"].as_array().unwrap().iter().any(|c| c == "Std. Error"), "{coef}");
        assert!(tb["rows"][1][1]["decimals"] == 1, "{tb}");
        // The R export carries the code as written.
        assert!(crate::rscript::script(s.project.as_ref().unwrap()).contains("prism_table(summary(m)$coefficients"));
    }
}
