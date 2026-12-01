//! Help › Create Support Bundle (ARCH-08): what someone helping with a problem needs, with no data in it. The user picks
//! the parts, sees exactly what will be written, and saves it themselves; nothing is ever sent anywhere.
//!
//! - **system**: PrismStatistics's version, the operating system and processor, and memory.
//! - **project**: its size and shape (cases, variables by type and measure), the commands in its record (counted, without
//!   their settings), and each result's method, method version and whether it was computed. No names, labels, values or
//!   settings.
//! - **errors**: the last messages this window showed for failed commands, with folders masked. They can name a variable
//!   or quote a value, so they are a part of their own, off unless chosen.
//! - **settings**: the window's own preferences (text size and the like), which the window passes in.

use std::collections::BTreeMap;

use serde_json::{json, Value};

use crate::Session;

/// How many failed commands a window remembers for a support bundle.
pub(crate) const KEEP: usize = 20;

/// A message with the user's own folders masked: C:\Users\name\..., /home/name/... and /Users/name/... become
/// C:\Users\•••\..., so the account name doesn't go along.
pub(crate) fn mask(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let rest: String = chars[i..chars.len().min(i + 7)].iter().collect::<String>().to_ascii_lowercase();
        let hit = ["users\\", "users/", "home/"].iter().find(|p| rest.starts_with(**p)).map(|p| p.len());
        let after_sep = i == 0 || matches!(chars[i - 1], '\\' | '/');
        match hit {
            Some(n) if after_sep => {
                out.extend(&chars[i..i + n]);
                out.push_str("•••");
                i += n;
                while i < chars.len() && !matches!(chars[i], '\\' | '/' | '"' | '\'' | ' ' | '\n') {
                    i += 1;
                }
            }
            _ => {
                out.push(chars[i]);
                i += 1;
            }
        }
    }
    out
}

impl Session {
    /// Notes a failed command for the support bundle (only in memory, for this window).
    pub(crate) fn note_error(&mut self, command: &str, message: &str) {
        if matches!(command, "support_bundle" | "job_status" | "autosave") {
            return;
        }
        self.errors.push((command.to_string(), mask(message)));
        let n = self.errors.len();
        if n > KEEP {
            self.errors.drain(..n - KEEP);
        }
    }

    /// The bundle with the parts chosen, as text to show and save.
    pub(crate) fn support_bundle(&self, parts: &[String], settings: &Value) -> Value {
        let mut b = json!({ "made_by": format!("PrismStatistics {}", env!("CARGO_PKG_VERSION")), "contains": parts, "note": "No data, names, labels or file paths are in this bundle unless the errors part was chosen, whose messages can name a variable or quote a value. Nothing was sent anywhere." });
        let has = |k: &str| parts.iter().any(|p| p == k);
        if has("system") {
            b["system"] = json!({
                "version": env!("CARGO_PKG_VERSION"),
                "os": std::env::consts::OS,
                "arch": std::env::consts::ARCH,
                "processors": std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1),
                "memory_free_bytes": crate::memory::available(),
            });
        }
        if has("project") {
            b["project"] = match &self.project {
                None => json!(null),
                Some(p) => {
                    let ds = &p.dataset;
                    let mut types: BTreeMap<String, usize> = BTreeMap::new();
                    for (v, c) in ds.variables.iter().zip(ds.columns.iter()) {
                        let kind = match (v.date, c) {
                            (Some(k), _) => k.words().to_string(),
                            (None, prism_engine::Column::Numeric(_)) => format!("numeric, {:?}", v.measure).to_lowercase(),
                            (None, prism_engine::Column::Text(_)) => format!("text, {:?}", v.measure).to_lowercase(),
                        };
                        *types.entry(kind).or_default() += 1;
                    }
                    let mut commands: BTreeMap<String, usize> = BTreeMap::new();
                    for op in &p.operations {
                        *commands.entry(op.command.clone()).or_default() += 1;
                    }
                    let results: Vec<Value> = p.results.iter().map(|r| json!({ "method": r.bundle.method_id, "method_version": r.bundle.method_version, "computed": matches!(r.bundle.status, prism_engine::result::Status::Ok), "cases": r.bundle.cases.total })).collect();
                    json!({
                        "cases": ds.n_rows(),
                        "variables": ds.variables.len(),
                        "variable_kinds": types,
                        "commands": commands,
                        "results": results,
                        "saved_by": p.app_version,
                        "profile": p.profile,
                        "data_settings_in_use": !p.data_settings.is_empty(),
                        "unsaved_changes": self.dirty,
                    })
                }
            };
        }
        if has("errors") {
            b["errors"] = json!(self.errors.iter().map(|(c, m)| json!({ "command": c, "message": m })).collect::<Vec<_>>());
        }
        if has("settings") {
            b["settings"] = settings.clone();
        }
        let text = serde_json::to_string_pretty(&b).unwrap_or_default();
        json!({ "text": text, "file_name": format!("PrismStatistics support bundle {}.json", crate::today()) })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::mask;
    use crate::Session;

    #[test]
    fn folders_are_masked() {
        assert_eq!(mask(r"Could not read C:\Users\pat\Documents\x.sav: denied"), r"Could not read C:\Users\•••\Documents\x.sav: denied");
        assert_eq!(mask("/home/pat/data.csv and /Users/pat/a"), "/home/•••/data.csv and /Users/•••/a");
        assert_eq!(mask("no folders here"), "no folders here");
    }

    #[test]
    fn a_bundle_holds_no_data_and_only_the_parts_chosen() {
        let mut s = Session::new();
        s.handle("open_text", json!({ "name": "secret.csv", "text": "salary,name\n91234,Alexandra\n" })).unwrap();
        s.handle("descriptives", json!({ "variables": ["salary"] })).unwrap();
        let _ = s.handle("open_file", json!({ "path": r"C:\Users\patricia\nothere.csv" }));
        let all = s.handle("support_bundle", json!({ "parts": ["system", "project", "settings"], "settings": { "textSize": 115 } })).unwrap();
        let text = all["text"].as_str().unwrap();
        for secret in ["91234", "Alexandra", "salary", "secret.csv", "patricia"] {
            assert!(!text.contains(secret), "{secret} isn't in the bundle: {text}");
        }
        assert!(text.contains("\"cases\": 1") && text.contains("desc.descriptives") && text.contains("\"textSize\": 115"), "{text}");
        assert!(!text.contains("\"errors\""));
        // Errors only when chosen, with the folder masked.
        let e = s.handle("support_bundle", json!({ "parts": ["errors"] })).unwrap();
        let t = e["text"].as_str().unwrap();
        assert!(t.contains("open_file") && !t.contains("patricia") && !t.contains("\"system\""), "{t}");
    }
}
