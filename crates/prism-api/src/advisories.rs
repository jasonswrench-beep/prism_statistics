//! Numerical-defect advisories (T5-03): a list, published with each release and signed with the update key, of defects
//! found in PrismStatistics's numbers, each naming the methods and method versions it affects. Help › Numerical
//! Advisories downloads it (or opens a copy saved from the releases page); the window checks the signature before the
//! list reaches the engine (app/src-tauri, updates.rs). Every result whose method and method version an advisory names
//! is marked under its heading and in the export, with what to do.
//!
//! The file, `advisories.json`:
//! `{ "format": "PrismStatistics advisories", "format_version": 1, "published": "2027-02-01",
//!    "advisories": [{ "id": "PS-2027-01", "title", "method": "reg.glm", "method_versions": [1], "programs": "0.3.0 to 0.3.2",
//!    "severity": "wrong" | "imprecise" | "misleading", "summary", "remedy", "fixed_in": "0.3.3" }] }`
//!
//! The engine itself never connects to anything for this: `download` is called by the window, which checks the
//! signature, and the list is kept only for this session.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{parse, Session};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Advisory {
    pub id: String,
    pub title: String,
    /// The method ID the defect is in (a result's `method_id`).
    pub method: String,
    /// The method versions it affects; a fixed method has a new version.
    pub method_versions: Vec<u32>,
    #[serde(default)]
    pub programs: String,
    #[serde(default)]
    pub severity: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub remedy: String,
    #[serde(default)]
    pub fixed_in: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct List {
    pub format: String,
    pub format_version: u32,
    #[serde(default)]
    pub published: String,
    pub advisories: Vec<Advisory>,
}

/// The loaded list: where it came from and whether its signature was checked.
#[derive(Debug, Clone, Default)]
pub(crate) struct Loaded {
    pub list: Option<List>,
    pub verified: bool,
    pub source: String,
}

pub(crate) fn read(text: &str) -> Result<List, String> {
    let l: List = serde_json::from_str(text).map_err(|e| format!("The advisories file can't be read: {e}"))?;
    if l.format != "PrismStatistics advisories" || l.format_version != 1 {
        return Err("That isn't a PrismStatistics advisories file (or it is a newer format: update PrismStatistics first).".into());
    }
    if l.advisories.len() > 1000 || l.advisories.iter().any(|a| a.id.len() > 40 || a.title.len() > 300 || a.summary.len() > 4000 || a.remedy.len() > 2000) {
        return Err("The advisories file is larger than any PrismStatistics publishes, so it wasn't read.".into());
    }
    Ok(l)
}

/// The advisories that name a result's method and method version.
pub(crate) fn for_result<'a>(l: &'a Loaded, b: &prism_engine::result::ResultBundle) -> Vec<&'a Advisory> {
    l.list.iter().flat_map(|x| x.advisories.iter()).filter(|a| a.method == b.method_id && a.method_versions.contains(&b.method_version)).collect()
}

/// The note under an affected result.
pub(crate) fn note(a: &Advisory, verified: bool) -> String {
    format!(
        "Numerical advisory {}{}: {}. {}{}",
        a.id,
        if verified { "" } else { " (from an advisories file whose signature wasn't checked)" },
        a.title.trim_end_matches('.'),
        if a.summary.is_empty() { String::new() } else { format!("{} ", a.summary.trim()) },
        if a.remedy.is_empty() { format!("Fixed in PrismStatistics {}.", a.fixed_in) } else { a.remedy.trim().to_string() }
    )
}

/// Fetches a small file over https (the advisories and their signature), for the window to check. At most 1 MB.
pub fn download(url: &str) -> Result<Vec<u8>, String> {
    if !url.starts_with("https://") && !(cfg!(debug_assertions) && url.starts_with("http://127.0.0.1")) {
        return Err("Advisories are fetched only over https.".into());
    }
    let agent = ureq::Agent::config_builder().timeout_global(Some(std::time::Duration::from_secs(20))).user_agent(concat!("PrismStatistics/", env!("CARGO_PKG_VERSION"))).build().new_agent();
    use std::io::Read as _;
    let mut r = agent.get(url).call().map_err(|e| format!("Couldn't fetch the advisories: {e}"))?;
    let mut bytes = Vec::new();
    r.body_mut().as_reader().take((1 << 20) + 1).read_to_end(&mut bytes).map_err(|e| format!("Couldn't fetch the advisories: {e}"))?;
    if bytes.len() > 1 << 20 {
        return Err("The advisories file is larger than any PrismStatistics publishes, so it wasn't read.".into());
    }
    Ok(bytes)
}

impl Session {
    pub(crate) fn advisories_command(&mut self, command: &str, args: Value) -> Result<Value, String> {
        match command {
            "advisories_load" => {
                #[derive(Deserialize)]
                struct A {
                    text: String,
                    #[serde(default)]
                    verified: bool,
                    #[serde(default)]
                    source: String,
                }
                let a: A = parse(args)?;
                let list = read(&a.text)?;
                self.advisories = Loaded { list: Some(list), verified: a.verified, source: a.source };
                self.advisories_view()
            }
            "advisories_get" => self.advisories_view(),
            _ => Err(format!("Unknown command \"{command}\".")),
        }
    }

    fn advisories_view(&self) -> Result<Value, String> {
        let l = &self.advisories;
        let results: Vec<Value> = self
            .project
            .as_ref()
            .map(|p| p.results.iter().flat_map(|r| for_result(l, &r.bundle).into_iter().map(move |a| json!({ "id": r.id, "title": r.bundle.title, "advisory": a.id }))).collect())
            .unwrap_or_default();
        Ok(json!({
            "loaded": l.list.is_some(),
            "verified": l.verified,
            "source": l.source,
            "published": l.list.as_ref().map(|x| x.published.clone()),
            "advisories": l.list.as_ref().map(|x| x.advisories.clone()).unwrap_or_default(),
            "affected": results,
            "running": env!("CARGO_PKG_VERSION"),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_advisory_marks_the_results_it_names() {
        let mut s = Session::new();
        s.handle("open_text", json!({ "name": "d.csv", "text": "y,x\n1,2\n2,3\n4,4\n3,6\n6,7\n" })).unwrap();
        let first = s.handle("descriptives", json!({ "variables": ["y"] })).unwrap();
        let version = first[0]["bundle"]["method_version"].as_u64().unwrap();
        s.handle("correlation", json!({ "variables": ["y", "x"] })).unwrap();
        let file = json!({ "format": "PrismStatistics advisories", "format_version": 1, "published": "2027-02-01", "advisories": [
            { "id": "PS-2027-01", "title": "Descriptives: the SE of the median", "method": first[0]["bundle"]["method_id"], "method_versions": [version], "summary": "It was too small.", "remedy": "Run the result again in 0.3.3 or later.", "fixed_in": "0.3.3" },
            { "id": "PS-2027-02", "title": "Something fixed long ago", "method": first[0]["bundle"]["method_id"], "method_versions": [version + 7] }
        ] });
        let v = s.handle("advisories_load", json!({ "text": file.to_string(), "verified": true })).unwrap();
        assert_eq!(v["affected"].as_array().unwrap().len(), 1, "{v}");
        let out = s.handle("results", json!({})).unwrap();
        let notes = out[0]["notes"].to_string();
        assert!(notes.contains("PS-2027-01") && notes.contains("Run the result again"), "{notes}");
        assert!(!out[1]["notes"].to_string().contains("PS-2027"));
        assert!(s.handle("advisories_load", json!({ "text": "{\"format\": \"other\", \"format_version\": 1, \"advisories\": []}" })).unwrap_err().contains("isn't a PrismStatistics advisories file"));
        assert!(download("http://example.com/a.json").unwrap_err().contains("https"));
    }
}
