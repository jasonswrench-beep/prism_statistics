//! File › Export › Reproduction Package (REP-05): one zip archive with what another person needs to repeat the work
//! and to check they have the same thing.
//!
//! * `project.pstat`: the project (data, record and results), when the data go in the package.
//! * `data/<name>.csv`: the data as they are now, codes as values (with the data), for programs other than this one.
//! * `script.txt`: the record as a PrismStatistics script; `analysis.R`: the same as an R script.
//! * `record.html` and `results.html`: the process record and the results, as documents.
//! * `manifest.json`: the program and its version, when the package was made, the dataset's size and the SHA-256 of its
//!   CSV, where the data came from, every operation, every result's method and method version, and every seed drawn
//!   with the generator that drew it; with the SHA-256 and size of every other file, and what the package leaves out.
//! * `CHECKSUMS.txt`: the same checksums in the format `sha256sum -c` reads; `README.txt`: how to use it.
//!
//! Without the data (`include_data: false`) the project and the CSV stay out, and the manifest keeps the data's
//! checksum and source as a reference: whoever holds the data can export them as CSV and compare.

use std::io::{Cursor, Write};

use base64::Engine as _;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::{parse, Session};

/// The testing families as comments for script.txt and as p.adjust calls for analysis.R; empty without families.
fn family_appendix(families: &[Value]) -> (String, String) {
    let (mut s, mut r) = (String::new(), String::new());
    for f in families {
        let name = f["name"].as_str().unwrap_or("");
        let members: Vec<&Value> = f["members"].as_array().map(|m| m.iter().filter(|m| m["p"].is_number()).collect()).unwrap_or_default();
        if members.len() < 2 {
            continue;
        }
        let method = f["method"].as_str().unwrap_or("holm");
        let r_method = match method {
            "bh" => "BH",
            m => m,
        };
        s.push_str(&format!("\n# Testing family \"{name}\": these p values are adjusted together ({}).\n", f["method_words"].as_str().unwrap_or(method)));
        r.push_str(&format!("\n# Testing family \"{name}\": the p values below come from the results above.\np_family <- c(\n"));
        for (i, m) in members.iter().enumerate() {
            let label = m["label"].as_str().unwrap_or("").replace(['\n', '\r'], " ");
            let (pv, adj) = (m["p"].as_f64().unwrap_or(f64::NAN), m["adjusted"].as_f64().unwrap_or(f64::NAN));
            s.push_str(&format!("#   {label}: p = {pv:.6}, adjusted p = {adj:.6}\n"));
            r.push_str(&format!("  {:?} = {pv:.17}{}\n", label, if i + 1 < members.len() { "," } else { "" }));
        }
        r.push_str(&format!(")\np.adjust(p_family, method = \"{r_method}\")\n"));
    }
    (s, r)
}

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// Local now as ISO 8601 (seconds), with its offset from UTC.
fn now() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%:z").to_string()
}

/// A name safe in a zip entry and on every file system.
fn stem(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { ' ' }).collect::<String>().split_whitespace().collect::<Vec<_>>().join("_");
    if s.is_empty() { "data".into() } else { s.chars().take(60).collect() }
}

impl Session {
    pub(crate) fn reproduction_package(&mut self, args: Value) -> Result<Value, String> {
        #[derive(Deserialize)]
        struct A {
            #[serde(default)]
            path: Option<String>,
            #[serde(default = "yes")]
            include_data: bool,
        }
        fn yes() -> bool {
            true
        }
        let a: A = parse(args)?;
        let p = self.project()?.clone();
        let mut files: Vec<(String, Vec<u8>)> = Vec::new();
        let csv = prism_engine::convert::write(&p.dataset, None, prism_engine::convert::target("csv").map_err(|e| e.to_string())?).map_err(|e| e.to_string())?.bytes;
        let data_sha = hex(&csv);
        let data_name = format!("data/{}.csv", stem(&p.dataset.name));
        if a.include_data {
            files.push(("project.pstat".into(), prism_engine::project::to_bytes(&p).map_err(|e| e.to_string())?));
            files.push((data_name.clone(), csv.clone()));
        }
        // The testing families adjust p values across results; the scripts rerun the unadjusted ones, so each carries
        // the adjustment as well (R's p.adjust gives the same adjusted values).
        let (fam_script, fam_r) = family_appendix(&crate::guide::families(&p));
        files.push(("script.txt".into(), (crate::script::from_history(self)? + &fam_script).into_bytes()));
        files.push(("analysis.R".into(), (crate::rscript::script(&p) + &fam_r).into_bytes()));
        let doc = |v: Result<Value, String>| v.ok().and_then(|v| v["base64"].as_str().and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok()));
        if let Some(b) = doc(self.export_record("html", None)) {
            files.push(("record.html".into(), b));
        }
        let mut results_note = None;
        if !p.results.is_empty() {
            match self.export_check(false, None)["critical"].as_array().map(Vec::len).unwrap_or(0) {
                0 => {
                    if let Some(b) = doc(self.export("html", None, None, false)) {
                        files.push(("results.html".into(), b));
                    }
                }
                n => results_note = Some(format!("results.html is left out: {n} check{} must be fixed before a final export (File › Export).", if n == 1 { "" } else { "s" })),
            }
        }
        // What made each result, and every seed drawn.
        let results: Vec<Value> = p.results.iter().map(|r| json!({ "id": r.id, "title": r.bundle.title, "method": r.bundle.method_id, "method_version": r.bundle.method_version, "operation": r.operation })).collect();
        let seeds: Vec<Value> = p.operations.iter().filter_map(|o| {
            let r = o.args.get("random").filter(|v| v.is_object()).cloned().or_else(|| o.args.get("seed").and_then(Value::as_u64).map(|s| json!({ "seed": s })));
            r.map(|r| json!({ "operation": o.seq, "command": o.command, "random": r }))
        }).collect();
        let operations: Vec<Value> = p.operations.iter().map(|o| json!({ "seq": o.seq, "command": o.command, "args": o.args })).collect();
        let listed: Vec<Value> = files.iter().map(|(n, b)| json!({ "path": n, "sha256": hex(b), "bytes": b.len() })).collect();
        let manifest = json!({
            "format": "PrismStatistics reproduction package",
            "format_version": 1,
            "program": { "name": "PrismStatistics", "version": env!("CARGO_PKG_VERSION"), "project_format": prism_engine::project::EXTENSION },
            "created": now(),
            "dataset": { "name": p.dataset.name, "rows": p.dataset.n_rows(), "variables": p.dataset.variables.len(), "csv_sha256": data_sha, "included": a.include_data },
            "source": p.source.as_ref().map(|s| json!({ "file_name": s.file_name })),
            "random_generator": { "name": prism_engine::random::GENERATOR, "method": prism_engine::random::METHOD, "version": prism_engine::random::VERSION },
            "seeds": seeds,
            "results": results,
            "operations": operations,
            "files": listed,
            "notes": results_note.iter().cloned().collect::<Vec<_>>(),
        });
        // What the package leaves out, and why (REP-05).
        let mut left_out: Vec<String> = Vec::new();
        if !a.include_data {
            left_out.push("project.pstat and the data: the package was made without them. They are referenced by the SHA-256 of their CSV export and their source file's name.".into());
        }
        left_out.extend(results_note.iter().cloned());
        left_out.push("The undo history, recovery copies and settings of this computer: they aren't part of the work.".into());
        if p.results.iter().any(|r| r.ai.is_some()) {
            left_out.push("AI drafts nobody reviewed: they never leave PrismStatistics (reviewed ones are in the documents, marked).".into());
        }
        let disclosure = self.disclosure();
        if !disclosure.is_off() {
            left_out.push(format!("In record.html and results.html, what the disclosure settings hold back ({}); project.pstat and the data hold everything.", serde_json::to_string(&disclosure).unwrap_or_default()));
        }
        let mut manifest = manifest;
        manifest["left_out"] = json!(left_out);
        let manifest_bytes = serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
        let readme = format!(
            "PrismStatistics reproduction package\n\nMade {} by PrismStatistics {}.\n\n{}\nscript.txt   the steps as a PrismStatistics script (Script screen, or prism run)\nanalysis.R   the same steps for R\nrecord.html  the process record\n{}manifest.json  versions, seeds, the operations and every file's SHA-256\nCHECKSUMS.txt  the same checksums: `sha256sum -c CHECKSUMS.txt` checks them\n\nTo repeat the work, open project.pstat in PrismStatistics {} or later and choose Check the numbers on the Record screen, which runs each result again on the data it was made from. Every seed the work drew is in the manifest, with the generator.\n{}",
            manifest["created"].as_str().unwrap_or(""),
            env!("CARGO_PKG_VERSION"),
            if a.include_data { format!("project.pstat  the project: data, record and results\n{data_name}  the data as CSV\n") } else { format!("The data are not in this package. Their CSV export has SHA-256 {data_sha}: export your copy from PrismStatistics as CSV and compare.\n") },
            if files.iter().any(|f| f.0 == "results.html") { "results.html the results\n" } else { "" },
            env!("CARGO_PKG_VERSION"),
            results_note.as_deref().map(|n| format!("\n{n}\n")).unwrap_or_default()
        );
        let mut checks: Vec<String> = files.iter().map(|(n, b)| format!("{}  {n}", hex(b))).collect();
        checks.push(format!("{}  manifest.json", hex(&manifest_bytes)));
        checks.push(format!("{}  README.txt", hex(readme.as_bytes())));
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let err = |e: zip::result::ZipError| format!("The package could not be written: {e}");
        for (n, b) in files.iter().map(|(n, b)| (n.as_str(), b.as_slice())).chain([("manifest.json", manifest_bytes.as_slice()), ("README.txt", readme.as_bytes())]) {
            zip.start_file(n, opt).map_err(err)?;
            zip.write_all(b).map_err(|e| e.to_string())?;
        }
        zip.start_file("CHECKSUMS.txt", opt).map_err(err)?;
        zip.write_all((checks.join("\n") + "\n").as_bytes()).map_err(|e| e.to_string())?;
        let bytes = zip.finish().map_err(err)?.into_inner();
        let file_name = format!("{}-reproduction.zip", stem(&p.dataset.name));
        let count = files.len() + 3;
        match a.path {
            Some(path) => {
                let target = crate::local_path(&path)?;
                self.may_write(&target)?;
                prism_engine::project::write_atomic(&target, &bytes).map_err(|e| format!("Could not save {path}: {e}"))?;
                Ok(json!({ "path": path, "files": count, "sha256": hex(&bytes), "note": results_note }))
            }
            None => Ok(json!({ "file_name": file_name, "base64": base64::engine::general_purpose::STANDARD.encode(&bytes), "files": count, "sha256": hex(&bytes), "note": results_note })),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn a_package_holds_the_work_with_checksums_that_hold() {
        let mut s = Session::new();
        s.handle("open_text", json!({ "name": "study.csv", "text": "g,y\n1,3\n1,4\n1,6\n2,5\n2,7\n2,9\n" })).unwrap();
        s.handle("descriptives", json!({ "variables": ["y"] })).unwrap();
        s.handle("simulation", json!({ "kind": "sampling", "n": 5, "reps": 50, "seed": 11 })).unwrap();
        let out = s.handle("reproduction_package", json!({})).unwrap();
        let bytes = base64::engine::general_purpose::STANDARD.decode(out["base64"].as_str().unwrap()).unwrap();
        let mut z = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut read = |n: &str| {
            let mut v = Vec::new();
            z.by_name(n).unwrap_or_else(|_| panic!("{n} is in the package")).read_to_end(&mut v).unwrap();
            v
        };
        let manifest: Value = serde_json::from_slice(&read("manifest.json")).unwrap();
        assert_eq!(manifest["program"]["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(manifest["results"].as_array().unwrap().len(), 2);
        assert!(manifest["seeds"].to_string().contains("11"), "{}", manifest["seeds"]);
        for f in manifest["files"].as_array().unwrap() {
            let n = f["path"].as_str().unwrap();
            assert_eq!(hex(&read(n)), f["sha256"].as_str().unwrap(), "{n}");
        }
        let sums = String::from_utf8(read("CHECKSUMS.txt")).unwrap();
        for line in sums.lines() {
            let (h, n) = line.split_once("  ").unwrap();
            assert_eq!(hex(&read(n)), h, "{n}");
        }
        assert!(sums.contains("project.pstat") && sums.contains("data/study.csv") && sums.contains("analysis.R"));
        // The project inside opens, with its results.
        let p = prism_engine::project::from_bytes(&read("project.pstat")).unwrap();
        assert_eq!(p.results.len(), 2);
        // Without the data: a reference, not the data.
        let out = s.handle("reproduction_package", json!({ "include_data": false })).unwrap();
        let bytes = base64::engine::general_purpose::STANDARD.decode(out["base64"].as_str().unwrap()).unwrap();
        let mut z = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        assert!(z.by_name("project.pstat").is_err() && z.by_name("data/study.csv").is_err());
        let mut m = String::new();
        z.by_name("manifest.json").unwrap().read_to_string(&mut m).unwrap();
        let m: Value = serde_json::from_str(&m).unwrap();
        assert_eq!(m["dataset"]["included"], false);
        assert!(m["left_out"].to_string().contains("without them"), "{}", m["left_out"]);
        assert_eq!(m["dataset"]["csv_sha256"].as_str().unwrap().len(), 64);
    }

    #[test]
    fn the_scripts_carry_the_testing_family() {
        let mut s = Session::new();
        s.handle("open_text", json!({ "name": "study.csv", "text": "g,y,z\n1,3,1\n1,4,2\n1,6,2\n2,5,3\n2,7,5\n2,9,4\n" })).unwrap();
        let a = s.handle("ttest_independent", json!({ "test_variables": ["y"], "grouping_variable": "g", "groups": [1, 2] })).unwrap()[0]["id"].clone();
        let b = s.handle("ttest_independent", json!({ "test_variables": ["z"], "grouping_variable": "g", "groups": [1, 2] })).unwrap()[0]["id"].clone();
        s.handle("family_save", json!({ "name": "Primary", "method": "bh", "members": [[a, "p"], [b, "p"]] })).unwrap();
        let out = s.handle("reproduction_package", json!({})).unwrap();
        let bytes = base64::engine::general_purpose::STANDARD.decode(out["base64"].as_str().unwrap()).unwrap();
        let mut z = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut text = |n: &str| {
            let mut v = String::new();
            z.by_name(n).unwrap().read_to_string(&mut v).unwrap();
            v
        };
        let (script, r) = (text("script.txt"), text("analysis.R"));
        assert!(script.contains("# Testing family \"Primary\"") && script.contains("adjusted p ="), "{script}");
        assert!(r.contains("p.adjust(p_family, method = \"BH\")"), "{r}");
        assert_eq!(hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
