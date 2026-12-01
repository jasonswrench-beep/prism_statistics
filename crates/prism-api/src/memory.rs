//! A memory check before a costly analysis (PERF-02): a rough estimate of what the analysis will need, set beside the
//! memory free now, so the window can warn before a job that may not fit, and say so when free memory can't be read.
//!
//! The estimate is deliberately simple and errs high: the columns the analysis reads, copied a few times (a subset, the
//! model matrix, residuals), and more for methods that keep much more (a forest's trees, multiple imputations, a
//! structural equation model's weight matrix). It is a guide, not a promise; docs/performance.md has measured figures.

use prism_engine::Dataset;
use serde_json::{json, Value};

/// The variables an analysis's settings name, as the dataset has them.
fn used(ds: &Dataset, args: &Value) -> usize {
    fn walk(v: &Value, ds: &Dataset, seen: &mut Vec<usize>) {
        match v {
            Value::String(s) => {
                if let Some(i) = ds.find(s) {
                    if !seen.contains(&i) {
                        seen.push(i);
                    }
                }
            }
            Value::Array(a) => a.iter().for_each(|x| walk(x, ds, seen)),
            Value::Object(o) => o.values().for_each(|x| walk(x, ds, seen)),
            _ => {}
        }
    }
    let mut seen = Vec::new();
    walk(args, ds, &mut seen);
    seen.len().max(1)
}

/// About how many bytes the analysis will use beyond the data already open.
pub(crate) fn estimate(ds: &Dataset, command: &str, args: &Value) -> u64 {
    let n = ds.n_rows() as u64;
    let p = used(ds, args) as u64;
    let num = |k: &str, d: u64| args[k].as_u64().unwrap_or(d);
    let columns = n * p * 8;
    // A subset or split copies the columns used; the model matrix and residuals copy them again.
    let base = columns * 4;
    let extra = match command {
        "forest" | "boost" => num("trees", 500).min(5000) * n * 24,
        "mi_regression" => num("imputations", 20).min(500) * columns,
        "sem" | "cfa" | "sem_invariance" | "pls" => {
            let moments = p * (p + 1) / 2;
            moments * moments * 8 + columns * 2
        }
        "mixed_model" | "glmm" | "gee" | "panel" | "pgmm" => columns * 6,
        "bootstrap" | "permutation" => num("resamples", 1000).min(100_000) * 8 * 4,
        "lca" | "lpa" => num("max_classes", 6).min(20) * columns,
        _ => 0,
    };
    base + extra
}

/// The physical memory free now, when the system says.
pub(crate) fn available() -> Option<u64> {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct MemoryStatusEx {
            length: u32,
            memory_load: u32,
            total_phys: u64,
            avail_phys: u64,
            total_page_file: u64,
            avail_page_file: u64,
            total_virtual: u64,
            avail_virtual: u64,
            avail_extended_virtual: u64,
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GlobalMemoryStatusEx(buffer: *mut MemoryStatusEx) -> i32;
        }
        let mut m = MemoryStatusEx { length: std::mem::size_of::<MemoryStatusEx>() as u32, memory_load: 0, total_phys: 0, avail_phys: 0, total_page_file: 0, avail_page_file: 0, total_virtual: 0, avail_virtual: 0, avail_extended_virtual: 0 };
        // SAFETY: the buffer is a correctly laid-out MEMORYSTATUSEX with its length set, as the function requires; it
        // only writes into that buffer.
        let ok = unsafe { GlobalMemoryStatusEx(&mut m) };
        (ok != 0).then_some(m.avail_phys)
    }
    #[cfg(target_os = "linux")]
    {
        let text = std::fs::read_to_string("/proc/meminfo").ok()?;
        let line = text.lines().find(|l| l.starts_with("MemAvailable:"))?;
        line.split_whitespace().nth(1)?.parse::<u64>().ok().map(|kb| kb * 1024)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        None
    }
}

fn shown(b: u64) -> String {
    let mb = b as f64 / 1024.0 / 1024.0;
    if mb >= 1024.0 { format!("{:.1} GB", mb / 1024.0) } else { format!("{:.0} MB", mb.max(1.0)) }
}

/// The check: the estimate, the memory free, and whether to warn (the estimate is over half of what is free, or free
/// memory can't be read and the estimate is large).
pub(crate) fn check(ds: &Dataset, command: &str, args: &Value) -> Value {
    const LARGE: u64 = 512 * 1024 * 1024;
    let need = estimate(ds, command, args);
    let free = available();
    let (warn, message) = match free {
        Some(f) if need > f / 2 => (true, format!("This analysis may need about {} of memory, and about {} is free now. It may be slow, or stop before it finishes. Close other programs, use fewer cases or variables, or run it anyway.", shown(need), shown(f))),
        Some(_) => (false, String::new()),
        None if need > LARGE => (true, format!("This analysis may need about {} of memory, and PrismStatistics can't tell how much is free on this computer. Run it anyway, or use fewer cases or variables.", shown(need))),
        None => (false, String::new()),
    };
    json!({ "bytes": need, "available": free, "warn": warn, "message": message, "estimate": shown(need) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use prism_engine::Column;

    fn data(n: usize, p: usize) -> Dataset {
        let mut ds = Dataset::new("m");
        for j in 0..p {
            ds.add_variable(&format!("x{j}"), Column::Numeric(vec![Some(1.0); n])).unwrap();
        }
        ds
    }

    #[test]
    fn the_estimate_grows_with_the_data_and_the_method() {
        let ds = data(1000, 10);
        let small = estimate(&ds, "descriptives", &json!({ "variables": ["x1"] }));
        let wide = estimate(&ds, "descriptives", &json!({ "variables": ["x1", "x2", "x3", "x4"] }));
        assert_eq!(wide, small * 4);
        assert!(estimate(&ds, "forest", &json!({ "outcome": "x1", "predictors": ["x2"], "trees": 500 })) > 100 * small);
        assert!(estimate(&ds, "mi_regression", &json!({ "dependent": "x1", "imputations": 50 })) > estimate(&ds, "regression", &json!({ "dependent": "x1" })));
        // Names that aren't variables count for nothing.
        assert_eq!(estimate(&ds, "descriptives", &json!({ "variables": ["x1"], "statistics": ["mean", "sd"] })), small);
    }

    #[test]
    fn a_small_analysis_never_warns_and_free_memory_is_read_here() {
        let ds = data(100, 3);
        let c = check(&ds, "regression", &json!({ "dependent": "x0", "covariates": ["x1", "x2"] }));
        assert_eq!(c["warn"], false, "{c}");
        if cfg!(any(windows, target_os = "linux")) {
            assert!(c["available"].as_u64().is_some_and(|b| b > 0), "free memory is read on this system");
        }
    }
}
