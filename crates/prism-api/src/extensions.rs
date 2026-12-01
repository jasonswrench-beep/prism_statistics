//! Extensions and the reviewed catalog (T7-09).
//!
//! An extension is one JSON file (`.prismext`): a name, a version, a dialog (roles for variables, options) and an R code
//! template that the R bridge runs (rbridge.rs), so an extension can do nothing an R script couldn't, runs only when the
//! user runs it, and its results carry the same "computed outside PrismStatistics" label.
//!
//! * **Templates.** `{{key}}` in the code is replaced by the role's variable name as an R string ("score"), a list of
//!   them as c("a", "b"), or the option's value: a number, TRUE/FALSE, or a string (a choice must be one of its
//!   choices). Names are checked against the data and every value is written as an R literal, so a dialog entry can't
//!   become code.
//! * **The reviewed catalog.** `CATALOG` lists the extensions the maintainer has read and tested, each with the SHA-256
//!   of its file (line endings as \n). An installed file whose checksum is in the catalog is *reviewed*; any other is
//!   *not reviewed*, and says so in its dialog and its results. The catalog's own extensions are built in.
//! * **Installed** extensions are kept in the program's data folder (`extensions`), one file each, so they stay for the
//!   next session; without that folder (the test server) they last for this session.
//! * **Recorded** as an `r_run` step with the code made from the template and which extension and version made it, so
//!   Run again, the record and the R export work as for any R code.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::{parse, Session};

/// The reviewed extensions: (file, SHA-256 of the file with \n line endings).
pub const CATALOG: &[(&str, &str)] = &[
    (include_str!("../extensions/shapiro_wilk.prismext"), "aaa378592b79d9f7f61b4df608a86084ffb2eeac9d4c40e00934441516a898f0"),
    (include_str!("../extensions/bartlett.prismext"), "17f767ca5336d256cc058e45fe098c4f7be32f98f2991136383078ed201d98fd"),
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Role {
    pub key: String,
    pub label: String,
    /// "one" or "many".
    pub kind: String,
    /// "numeric" or "any".
    #[serde(default = "any")]
    pub accepts: String,
    #[serde(default)]
    pub optional: bool,
}

fn any() -> String {
    "any".into()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Opt {
    pub key: String,
    pub label: String,
    /// "number", "text", "toggle" or "choice".
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub default: Value,
    #[serde(default)]
    pub choices: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Extension {
    pub format: String,
    pub format_version: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub description: String,
    /// R packages the code needs.
    #[serde(default)]
    pub packages: Vec<String>,
    #[serde(default)]
    pub roles: Vec<Role>,
    #[serde(default)]
    pub options: Vec<Opt>,
    pub code: String,
}

fn sha(text: &str) -> String {
    Sha256::digest(text.replace("\r\n", "\n").as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

fn reviewed(text: &str) -> bool {
    let h = sha(text);
    CATALOG.iter().any(|(_, c)| *c == h)
}

/// Reads and checks an extension file.
pub fn read(text: &str) -> Result<Extension, String> {
    let e: Extension = serde_json::from_str(text).map_err(|e| format!("That isn't a PrismStatistics extension: {e}"))?;
    if e.format != "PrismStatistics extension" || e.format_version != 1 {
        return Err("That isn't a PrismStatistics extension (or it is a newer kind: update PrismStatistics first).".into());
    }
    let ok_key = |k: &str| !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !e.id.chars().all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c)) || e.id.is_empty() || e.id.len() > 100 {
        return Err("The extension's id may use letters, digits, dots, dashes and underscores.".into());
    }
    let mut keys = std::collections::HashSet::new();
    for k in e.roles.iter().map(|r| r.key.as_str()).chain(e.options.iter().map(|o| o.key.as_str())) {
        if !ok_key(k) || !keys.insert(k) {
            return Err(format!("The extension's setting \"{k}\" needs a name of its own, of letters, digits and underscores."));
        }
    }
    if e.roles.iter().any(|r| r.kind != "one" && r.kind != "many") || e.options.iter().any(|o| !["number", "text", "toggle", "choice"].contains(&o.kind.as_str())) {
        return Err("An extension's roles are \"one\" or \"many\", and its options \"number\", \"text\", \"toggle\" or \"choice\".".into());
    }
    if e.code.len() > 100_000 || text.len() > 200_000 {
        return Err("The extension is larger than any PrismStatistics accepts.".into());
    }
    Ok(e)
}

/// An R string literal.
fn r_str(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n").replace('\r', ""))
}

/// The code with each `{{key}}` replaced by an R literal of the value given.
pub fn fill(e: &Extension, ds: &prism_engine::Dataset, roles: &Value, options: &Value) -> Result<String, String> {
    let mut code = e.code.clone();
    for r in &e.roles {
        let names: Vec<String> = match &roles[&r.key] {
            Value::String(s) => vec![s.clone()],
            Value::Array(a) => a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect(),
            _ => Vec::new(),
        };
        if names.is_empty() && !r.optional {
            return Err(format!("Choose {}.", r.label.to_lowercase()));
        }
        if r.kind == "one" && names.len() > 1 {
            return Err(format!("{} takes one variable.", r.label));
        }
        for n in &names {
            let v = ds.variable(n).map_err(|e| e.to_string())?;
            if r.accepts == "numeric" && matches!(ds.columns[ds.find(n).expect("found")], prism_engine::model::Column::Text(_)) {
                return Err(format!("{} holds text; {} takes numbers.", v.name, r.label));
            }
        }
        // The names exactly as R's read.csv keeps them (check.names = FALSE).
        let lit = if r.kind == "one" { names.first().map_or("NULL".to_string(), |n| r_str(&ds.variable(n).expect("checked").name)) } else { format!("c({})", names.iter().map(|n| r_str(&ds.variable(n).expect("checked").name)).collect::<Vec<_>>().join(", ")) };
        code = code.replace(&format!("{{{{{}}}}}", r.key), &lit);
    }
    for o in &e.options {
        let v = if options[&o.key].is_null() { o.default.clone() } else { options[&o.key].clone() };
        let lit = match o.kind.as_str() {
            "number" => {
                let x = v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())).ok_or_else(|| format!("{} needs a number.", o.label))?;
                if !x.is_finite() {
                    return Err(format!("{} needs a number.", o.label));
                }
                format!("{x}")
            }
            "toggle" => if v.as_bool().unwrap_or(false) { "TRUE".into() } else { "FALSE".into() },
            "choice" => {
                let s = v.as_str().unwrap_or("");
                if !o.choices.iter().any(|c| c == s) {
                    return Err(format!("{} must be one of {}.", o.label, o.choices.join(", ")));
                }
                r_str(s)
            }
            _ => r_str(v.as_str().unwrap_or("")),
        };
        code = code.replace(&format!("{{{{{}}}}}", o.key), &lit);
    }
    Ok(code)
}

impl Session {
    fn extensions_dir(&self) -> Option<PathBuf> {
        self.recovery.as_ref().and_then(|r| r.dir.parent().map(|p| p.join("extensions")))
    }

    /// Every extension: the catalog's, then the installed ones (an installed file of the same id replaces a catalog one).
    fn all_extensions(&self) -> Vec<(Extension, bool, String)> {
        let mut out: Vec<(Extension, bool, String)> = CATALOG.iter().filter_map(|(t, _)| read(t).ok().map(|e| (e, true, t.to_string()))).collect();
        let mut texts: Vec<String> = self.installed_extensions.clone();
        if let Some(dir) = self.extensions_dir() {
            if let Ok(rd) = std::fs::read_dir(dir) {
                for e in rd.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "prismext")) {
                    if let Ok(t) = std::fs::read_to_string(e.path()) {
                        texts.push(t);
                    }
                }
            }
        }
        for t in texts {
            if let Ok(e) = read(&t) {
                let r = reviewed(&t);
                out.retain(|x| x.0.id != e.id);
                out.push((e, r, t));
            }
        }
        out
    }

    pub(crate) fn extension_command(&mut self, command: &str, args: Value) -> Result<Value, String> {
        match command {
            "extensions_list" => Ok(json!(self.all_extensions().into_iter().map(|(e, r, t)| json!({ "extension": e, "reviewed": r, "sha256": sha(&t) })).collect::<Vec<_>>())),
            "extension_install" => {
                #[derive(Deserialize)]
                struct A {
                    text: String,
                }
                let a: A = parse(args)?;
                let e = read(&a.text)?;
                let r = reviewed(&a.text);
                match self.extensions_dir() {
                    Some(dir) => {
                        std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't make the extensions folder: {e}"))?;
                        let file = dir.join(format!("{}.prismext", e.id));
                        prism_engine::project::write_atomic(&file, a.text.as_bytes()).map_err(|e| e.to_string())?;
                    }
                    None => {
                        self.installed_extensions.retain(|t| read(t).map(|x| x.id != e.id).unwrap_or(true));
                        self.installed_extensions.push(a.text.clone());
                    }
                }
                Ok(json!({ "extension": e, "reviewed": r, "sha256": sha(&a.text) }))
            }
            "extension_remove" => {
                #[derive(Deserialize)]
                struct A {
                    id: String,
                }
                let a: A = parse(args)?;
                if let Some(dir) = self.extensions_dir() {
                    let _ = std::fs::remove_file(dir.join(format!("{}.prismext", a.id)));
                }
                self.installed_extensions.retain(|t| read(t).map(|x| x.id != a.id).unwrap_or(true));
                Ok(json!({}))
            }
            "extension_run" => {
                #[derive(Deserialize)]
                struct A {
                    id: String,
                    #[serde(default)]
                    roles: Value,
                    #[serde(default)]
                    options: Value,
                }
                let a: A = parse(args)?;
                let (e, r, t) = self.all_extensions().into_iter().find(|x| x.0.id == a.id).ok_or("That extension isn't installed.")?;
                let code = fill(&e, &self.project()?.dataset, &a.roles, &a.options)?;
                let needs = if e.packages.is_empty() { String::new() } else { format!("# Needs the R packages {}.\n", e.packages.join(", ")) };
                let title = format!("{} ({}{})", e.name, e.version, if r { "" } else { ", not reviewed" });
                let out = self.r_command("r_run", json!({ "code": format!("# Extension {} {} ({}; SHA-256 {})\n{needs}{code}", e.id, e.version, if r { "reviewed" } else { "not reviewed" }, sha(&t)), "title": title }))?;
                Ok(out)
            }
            _ => Err(format!("Unknown command \"{command}\".")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalog_checksums_hold_and_templates_write_literals() {
        for (t, h) in CATALOG {
            assert_eq!(sha(t), *h, "a catalog file changed without its checksum");
            read(t).unwrap();
        }
        let mut s = Session::new();
        s.handle("open_text", json!({ "name": "d.csv", "text": "score,grp\n1,1\n2,1\n3,2\n5,2\n4,1\n6,2\n" })).unwrap();
        let list = s.handle("extensions_list", json!({})).unwrap();
        assert!(list.as_array().unwrap().iter().all(|e| e["reviewed"] == true));
        let e = read(CATALOG[1].0).unwrap();
        let code = fill(&e, &s.project.as_ref().unwrap().dataset, &json!({ "dependent": "score", "group": "grp" }), &json!({})).unwrap();
        assert!(code.contains("d[[\"score\"]]") && code.contains("digits = 4"), "{code}");
        // A value can't become code, and names must be in the data.
        let mut odd = e.clone();
        odd.options = vec![Opt { key: "digits".into(), label: "Digits".into(), kind: "text".into(), default: json!(""), choices: vec![] }];
        let c = fill(&odd, &s.project.as_ref().unwrap().dataset, &json!({ "dependent": "score", "group": "grp" }), &json!({ "digits": "4); system(\"x\"); (" })).unwrap();
        assert!(c.contains("\"4); system(\\\"x\\\"); (\""), "{c}");
        assert!(fill(&e, &s.project.as_ref().unwrap().dataset, &json!({ "dependent": "nope", "group": "grp" }), &json!({})).is_err());
        // An edited file isn't reviewed.
        let changed = CATALOG[0].0.replace("1.0.0", "1.0.1");
        let installed = s.handle("extension_install", json!({ "text": changed })).unwrap();
        assert_eq!(installed["reviewed"], false);
        if crate::rbridge::find_rscript().is_some() {
            let out = s.handle("extension_run", json!({ "id": "org.prismstatistics.shapiro-wilk", "roles": { "variables": ["score"] } })).unwrap();
            let b = &out[0]["bundle"];
            assert!(b["title"].as_str().unwrap().contains("not reviewed"), "{}", b["title"]);
            assert!(b.to_string().contains("Shapiro-Wilk tests"));
        }
        assert!(read("{\"format\": \"PrismStatistics extension\", \"format_version\": 1, \"id\": \"a b\", \"name\": \"x\", \"version\": \"1\", \"code\": \"\"}").is_err());
    }
}
