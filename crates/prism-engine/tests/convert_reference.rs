//! File › Convert Files and File › Export: the .dta and .xlsx files PrismStatistics writes, read by R (haven and readxl,
//! reference/make_convert_reference.R) and compared with R's reading of the original .sav files: each variable's values,
//! value labels and label. The files R read are kept in reference/converted; this test checks that the writer still
//! writes exactly those files, so a change to the writer has R read its new files before the test passes again.
//!
//! After changing a writer: `PRISM_REWRITE=1 cargo test -p prism-engine --test convert_reference`, then run
//! `Rscript make_convert_reference.R` in tests/reference, then this test.

use std::path::PathBuf;

use prism_engine::convert::{self, target};
use prism_engine::import::read_file;
use serde_json::Value;

/// A workbook is a zip of XML parts. Its parts are compared, not the zip's bytes: the deflate library may compress the
/// same parts differently on another processor (an Apple silicon Mac against Windows on x86), and R reads the parts.
fn same(key: &str, kept: &[u8], written: &[u8]) -> bool {
    if key != "xlsx" {
        return kept == written;
    }
    fn parts(bytes: &[u8]) -> Option<Vec<(String, Vec<u8>)>> {
        use std::io::Read;
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).ok()?;
        let mut out = Vec::new();
        for i in 0..zip.len() {
            let mut f = zip.by_index(i).ok()?;
            let mut data = Vec::new();
            f.read_to_end(&mut data).ok()?;
            out.push((f.name().ok()?.to_string(), data));
        }
        Some(out)
    }
    match (parts(kept), parts(written)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests").join("reference")
}

#[test]
fn the_written_files_are_the_ones_r_read() {
    let rewrite = std::env::var_os("PRISM_REWRITE").is_some();
    for file in ["statfile", "dates"] {
        let (ds, _) = read_file(&dir().join(format!("{file}.sav"))).unwrap();
        for key in ["dta", "xlsx"] {
            let written = convert::write(&ds, None, target(key).unwrap()).unwrap();
            let path = dir().join("converted").join(format!("{file}.{key}"));
            if rewrite {
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(&path, &written.bytes).unwrap();
            }
            let kept = std::fs::read(&path).unwrap_or_default();
            assert!(same(key, &kept, &written.bytes), "{} is not what the writer writes now. Write it again (PRISM_REWRITE=1) and have R read it (make_convert_reference.R).", path.display());
        }
    }
}

#[test]
fn r_reads_what_the_original_holds() {
    let rows: Value = serde_json::from_str(&std::fs::read_to_string(dir().join("convert_reference.json")).unwrap()).unwrap();
    let rows = rows.as_array().unwrap();
    assert_eq!(rows.len(), 9, "six variables of statfile.sav and three of dates.sav");
    for r in rows {
        for check in ["dta_values", "dta_value_labels", "dta_label", "xlsx_values"] {
            assert_eq!(r[check], true, "{} {}: {check}", r["file"], r["variable"]);
        }
    }
}
