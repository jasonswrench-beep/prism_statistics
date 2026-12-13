//! Guidance across analyses (GUIDE-03 to GUIDE-05): an analysis plan recorded before the results, testing families
//! adjusted together, and sensitivity analyses that run a check's suggested remedy beside the original.
//!
//! Like the process record's entries, these are operations of their own in the project's record (PSTAT-1 section 6),
//! never data changes: scripts, the R export and Undo leave them out.
//!
//! * **Plan** (`plan`): analyses written as script lines, with when they were recorded. Each result made after a plan is
//!   *planned* (its command and settings are a line of the plan), *amended* (a line of an amended plan, or the same
//!   analysis with other settings) or *exploratory* (not in the plan); one made before any plan is *before the plan*.
//! * **Testing family** (`family`): a name, an adjustment (Holm, Bonferroni, Hochberg, or Benjamini and Hochberg's false
//!   discovery rate, as R's p.adjust) and the tests in it, each a result and one of its p values. The last `family`
//!   operation with a name is that family; one with no tests removes it.
//! * **Sensitivity** (`sensitivity`): a result's check needed review, its remedy (a rank test for a shape, Welch for
//!   unequal spread, trimmed means, robust standard errors) ran as its own analysis, placed right after the original.

use prism_engine::project::{Project, StoredResult};
use prism_engine::adjust::{p_adjust, Adjustment};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{parse, Session};

/// The commands of this module, which change no data.
pub(crate) fn is_guide(command: &str) -> bool {
    matches!(command, "plan" | "family" | "sensitivity")
}

/// Settings that don't make an analysis another one (the cases' settings are recorded with it but the plan names the
/// analysis itself).
fn core(args: &Value) -> Value {
    let mut a = args.clone();
    if let Some(o) = a.as_object_mut() {
        o.remove("data");
    }
    a
}

/// Where a result stands against the plan, when there is one.
pub(crate) fn plan_status(p: &Project, r: &StoredResult) -> Option<&'static str> {
    let plans: Vec<&prism_engine::project::Operation> = p.operations.iter().filter(|o| o.command == "plan").collect();
    if plans.is_empty() {
        return None;
    }
    let op = p.operations.iter().find(|o| o.seq == r.operation)?;
    // A remedy run from Sensitivity… is that, whatever the plan says (PS-204).
    if p.operations.iter().any(|o| o.command == "sensitivity" && o.args["made"].as_array().is_some_and(|m| m.iter().any(|x| x.as_u64() == Some(u64::from(r.id))))) {
        return Some("sensitivity");
    }
    let before: Vec<&&prism_engine::project::Operation> = plans.iter().filter(|o| o.seq < op.seq).collect();
    if before.is_empty() {
        return Some("before_plan");
    }
    let lines = |plan: &prism_engine::project::Operation| crate::script::parse(plan.args["text"].as_str().unwrap_or("")).unwrap_or_default();
    let mine = core(&op.args);
    // Cases selected, split or weighted when the plan line names none: not the analysis as planned (PS-208).
    let cases_differ = |l: &Value| {
        let set = |a: &Value| a.get("data").filter(|d| d.as_object().is_some_and(|o| o.values().any(|v| !v.is_null()))).cloned();
        set(&op.args) != set(l)
    };
    // The first plan, and any amendments after it.
    let first = before[0];
    if let Some(l) = lines(first).iter().find(|l| l.command == op.command && core(&l.args) == mine) {
        return Some(if cases_differ(&l.args) { "changed" } else { "planned" });
    }
    if before[1..].iter().any(|plan| lines(plan).iter().any(|l| l.command == op.command && core(&l.args) == mine)) {
        return Some("amended");
    }
    // The same kind of analysis on the same variables, with other settings, is the planned one changed; on other
    // variables it is another analysis, so exploratory (PS-204).
    let vars = |a: &Value| {
        let mut out = std::collections::BTreeSet::new();
        strings(a, &mut out);
        out.retain(|s| p.dataset.find(s).is_some());
        out
    };
    let mine_vars = vars(&mine);
    let changed = before.iter().any(|plan| lines(plan).iter().any(|l| l.command == op.command && vars(&core(&l.args)) == mine_vars));
    if changed {
        return Some("changed");
    }
    // Not a plan line, but the student's Prediction, written before the result, names this analysis (PS-208): a
    // sensitivity or follow-up analysis promised in words rather than as a line of the plan.
    let predicted = p.operations.iter().filter(|o| o.seq < op.seq && o.command == "note" && o.args["kind"] == "prediction").any(|o| names_analysis(o.args["text"].as_str().unwrap_or(""), &r.bundle.title, &op.args));
    Some(if predicted { "predicted" } else { "exploratory" })
}

/// Whether a piece of writing names an analysis: a distinctive word of the result's title (such as "Kruskal" in
/// "Kruskal-Wallis Test: …") or of its method setting ("spearman", "welch"), ignoring words every analysis shares.
fn names_analysis(text: &str, title: &str, args: &Value) -> bool {
    const COMMON: &[&str] = &["test", "tests", "analysis", "analyses", "correlation", "correlations", "regression", "samples", "sample", "independent", "paired", "means", "mean", "one-way", "two-way", "variance", "model", "models", "factor", "factorial", "with", "between", "linear", "bivariate", "groups", "group", "measures", "repeated", "anova", "table", "tables", "descriptives", "statistics"];
    let norm = |t: &str| t.to_lowercase().replace(['‐', '‑', '–', '—'], "-");
    let text = norm(text);
    let words_in = |t: &str| norm(t).split(|c: char| !(c.is_alphanumeric() || c == '-')).flat_map(|w| w.split('-').map(str::to_string).collect::<Vec<_>>()).filter(|w| w.chars().count() >= 4 && !COMMON.contains(&w.as_str())).collect::<Vec<String>>();
    let head = title.split(':').next().unwrap_or(title);
    let mut words = words_in(head);
    for key in ["method", "methods", "coefficients", "test", "estimator", "type"] {
        match &args[key] {
            Value::String(m) => words.extend(words_in(m)),
            Value::Array(a) => a.iter().filter_map(Value::as_str).for_each(|m| words.extend(words_in(m))),
            _ => {}
        }
    }
    let said: Vec<String> = words_in(&text);
    words.iter().any(|w| said.contains(w))
}

/// Every string in a value (the variable names among them).
fn strings(v: &Value, out: &mut std::collections::BTreeSet<String>) {
    match v {
        Value::String(s) => {
            out.insert(s.clone());
        }
        Value::Array(a) => a.iter().for_each(|x| strings(x, out)),
        Value::Object(o) => o.values().for_each(|x| strings(x, out)),
        _ => {}
    }
}

/// The words for a plan status.
pub(crate) fn plan_words(s: &str) -> &'static str {
    match s {
        "planned" => "Planned analysis",
        "amended" => "Added in an amended plan",
        "changed" => "Changed from the plan: other settings or cases than planned",
        "exploratory" => "Exploratory: not in the plan",
        "predicted" => "Named in the Prediction but not in the plan",
        "sensitivity" => "Sensitivity analysis",
        _ => "Run before the plan was recorded",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    #[default]
    Holm,
    Bonferroni,
    Hochberg,
    Bh,
}

impl Method {
    fn words(self) -> &'static str {
        match self {
            Method::Holm => "Holm",
            Method::Bonferroni => "Bonferroni",
            Method::Hochberg => "Hochberg",
            Method::Bh => "Benjamini-Hochberg false discovery rate",
        }
    }
}

/// p values adjusted together, as R's p.adjust: Holm, Bonferroni and Benjamini-Hochberg from the shared core, and
/// Hochberg's step-up method here.
pub fn adjust(p: &[f64], method: Method) -> Vec<f64> {
    match method {
        Method::Holm => p_adjust(p, Adjustment::Holm),
        Method::Bonferroni => p_adjust(p, Adjustment::Bonferroni),
        Method::Bh => p_adjust(p, Adjustment::BenjaminiHochberg),
        Method::Hochberg => {
            let n = p.len();
            let mut order: Vec<usize> = (0..n).collect();
            order.sort_by(|&a, &b| p[b].total_cmp(&p[a]));
            let mut out = vec![0.0; n];
            let mut run = f64::INFINITY;
            for (i, &k) in order.iter().enumerate() {
                // From the largest p down: (i + 1) is n - rank + 1 for the ascending rank.
                run = run.min((i + 1) as f64 * p[k]);
                out[k] = run.min(1.0);
            }
            out
        }
    }
}

/// Checks of a model's assumptions: their p values test no hypothesis of the study, so a family doesn't offer them.
const CHECKS: [&str; 8] = ["levene", "shapiro", "bartlett", "brown_forsythe", "normality", "mauchly", "box_m", "fligner"];

/// A result's p values a family can take: each key ending in "p", with a label for it, the main test first. Checks
/// of assumptions are left out; post hoc pairs and contrasts are named by what they compare.
fn p_fields(r: &StoredResult) -> Vec<(String, String, f64)> {
    let text = |k: &str| match r.bundle.fields.get(k) {
        Some(prism_engine::result::Field::Text(t)) => Some(t.clone()),
        _ => None,
    };
    let mut out = Vec::new();
    for (k, v) in &r.bundle.fields {
        let prism_engine::result::Field::Number(p) = v else { continue };
        if !(k == "p" || k.ends_with(".p")) || !p.is_finite() {
            continue;
        }
        let prefix = k.strip_suffix(".p").unwrap_or("");
        if CHECKS.iter().any(|c| prefix == *c || prefix.starts_with(&format!("{c}."))) {
            continue;
        }
        let label = if prefix.is_empty() {
            r.bundle.title.clone()
        } else if let Some(t) = text(&format!("{prefix}.label")) {
            format!("{}: {t}", r.bundle.title)
        } else if let Some((a, b)) = prefix.strip_prefix("pair.").and_then(|s| s.split_once('.')).and_then(|(i, j)| Some((text(&format!("var.{i}.label"))?, text(&format!("var.{j}.label"))?))) {
            // A correlation matrix's pair, by its two variables.
            format!("{}: {a} & {b}", r.bundle.title)
        } else if let (Some(a), Some(b)) = (text(&format!("{prefix}.a")), text(&format!("{prefix}.b"))) {
            format!("{}: {a} vs {b} (post hoc, already adjusted within the result)", r.bundle.title)
        } else if prefix == "welch" {
            format!("{} (Welch)", r.bundle.title)
        } else {
            format!("{}: {prefix}", r.bundle.title)
        };
        out.push((k.clone(), label, *p));
    }
    out.sort_by(|a, b| (a.0 != "p", &a.0).cmp(&(b.0 != "p", &b.0)));
    out
}

/// One family as it stands: its tests with their p values and adjusted p values.
fn family_view(p: &Project, args: &Value) -> Value {
    let method: Method = serde_json::from_value(args["method"].clone()).unwrap_or_default();
    let mut members = Vec::new();
    for m in args["members"].as_array().into_iter().flatten() {
        let (id, field) = (m[0].as_u64().unwrap_or(0) as u32, m[1].as_str().unwrap_or("p"));
        let found = p.results.iter().find(|r| r.id == id).and_then(|r| p_fields(r).into_iter().find(|(k, _, _)| k == field).map(|(_, label, pv)| (label, pv)));
        members.push(match found {
            Some((label, pv)) => json!({ "result": id, "field": field, "label": label, "p": pv }),
            None => json!({ "result": id, "field": field, "label": "a result no longer in the output", "p": null }),
        });
    }
    let ps: Vec<f64> = members.iter().map(|m| m["p"].as_f64().unwrap_or(f64::NAN)).collect();
    let adj = adjust(&ps, method);
    for (m, a) in members.iter_mut().zip(adj) {
        m["adjusted"] = if a.is_finite() { json!(a) } else { Value::Null };
    }
    json!({ "name": args["name"], "method": method, "method_words": method.words(), "members": members })
}

/// Every family, the last version of each, without those removed.
pub(crate) fn families(p: &Project) -> Vec<Value> {
    let mut names: Vec<String> = Vec::new();
    for o in p.operations.iter().filter(|o| o.command == "family") {
        let n = o.args["name"].as_str().unwrap_or("").to_string();
        names.retain(|x| *x != n);
        names.push(n);
    }
    names
        .iter()
        .filter_map(|n| {
            let last = p.operations.iter().rev().find(|o| o.command == "family" && o.args["name"].as_str() == Some(n.as_str()))?;
            (last.args["members"].as_array().is_some_and(|m| !m.is_empty())).then(|| family_view(p, &last.args))
        })
        .collect()
}

/// The lines an export or the Output screen adds about a result: its place in the plan, its families, and whether it
/// is a sensitivity analysis.
pub(crate) fn notes_for(p: &Project, r: &StoredResult) -> Vec<String> {
    let mut out = Vec::new();
    // A sensitivity analysis says so in its own line below, with the result it checks.
    if let Some(s) = plan_status(p, r).filter(|s| *s != "sensitivity") {
        out.push(format!("{}.", plan_words(s)));
    }
    for f in families(p) {
        for m in f["members"].as_array().into_iter().flatten().filter(|m| m["result"].as_u64() == Some(u64::from(r.id))) {
            let size = f["members"].as_array().map_or(0, Vec::len);
            if size < 2 {
                continue;
            }
            if let (Some(pv), Some(a)) = (m["p"].as_f64(), m["adjusted"].as_f64()) {
                out.push(format!("In the testing family \"{}\" ({} tests, {}): {}, *p* {}, adjusted *p* {}.", f["name"].as_str().unwrap_or(""), f["members"].as_array().map_or(0, Vec::len), f["method_words"].as_str().unwrap_or(""), m["label"].as_str().unwrap_or(""), prism_engine::apa::p_clause(pv), prism_engine::apa::p_clause(a)));
            }
        }
    }
    if let Some(o) = p.operations.iter().find(|o| o.command == "sensitivity" && o.args["made"].as_array().is_some_and(|m| m.iter().any(|x| x.as_u64() == Some(u64::from(r.id))))) {
        out.push(format!("Sensitivity analysis for result {}: {}", o.args["original"], o.args["reason"].as_str().unwrap_or("")));
    }
    out
}

/// A remedy for a check that needs review: what to run instead, and why.
struct Remedy {
    key: &'static str,
    label: &'static str,
    reason: String,
    command: &'static str,
    args: Value,
}

fn remedies(p: &Project, r: &StoredResult) -> Vec<Remedy> {
    use prism_engine::result::DiagnosticState::{NotAssessed, ReviewNeeded};
    let Some(op) = p.operations.iter().find(|o| o.seq == r.operation) else { return Vec::new() };
    let a = &op.args;
    // An analysis that makes one result per variable: this result's variable.
    let k = p.results.iter().filter(|x| x.operation == r.operation).position(|x| x.id == r.id).unwrap_or(0);
    let nth = |key: &str| a[key].as_array().and_then(|v| v.get(k).or(v.first())).cloned().unwrap_or(Value::Null);
    // A check that needed review, by its title.
    let flagged = |id: &str| r.bundle.diagnostics.iter().find(|d| d.id == id && d.state == ReviewNeeded).map(|d| format!("the check \"{}\" needed review", d.title));
    // Shape is worth a sensitivity analysis also when it wasn't checked automatically.
    let shape = || r.bundle.diagnostics.iter().find(|d| d.id == "shape" && matches!(d.state, ReviewNeeded | NotAssessed)).map(|d| if d.state == ReviewNeeded { format!("the check \"{}\" needed review", d.title) } else { format!("\"{}\" wasn't checked automatically", d.title) });
    let mut out = Vec::new();
    let with_data = |mut v: Value| {
        if let Some(d) = a.get("data") {
            v["data"] = d.clone();
        }
        v
    };
    match op.command.as_str() {
        "ttest_independent" => {
            let base = json!({ "test_variables": [nth("test_variables")], "grouping_variable": a["grouping_variable"], "groups": a["groups"] });
            if let Some(t) = shape() {
                out.push(Remedy { key: "mann_whitney", label: "Mann-Whitney U test", reason: format!("{t}; a rank test doesn't assume normal shapes"), command: "mann_whitney", args: with_data(base.clone()) });
                let mut y = base.clone();
                y["trim"] = json!(0.2);
                out.push(Remedy { key: "yuen", label: "Yuen's test of 20% trimmed means", reason: format!("{t}; trimmed means resist long tails and outliers"), command: "yuen", args: with_data(y) });
            }
            if let Some(t) = flagged("variances").filter(|_| a["estimator"].as_str() == Some("student")) {
                let mut w = a.clone();
                w["estimator"] = json!("welch");
                w["test_variables"] = json!([nth("test_variables")]);
                out.push(Remedy { key: "welch", label: "Welch's t test", reason: format!("{t}; Welch's test doesn't assume equal spread"), command: "ttest_independent", args: w });
            }
        }
        "ttest_paired" => {
            if let Some(t) = shape() {
                out.push(Remedy { key: "wilcoxon", label: "Wilcoxon signed-rank test", reason: format!("{t}; a rank test doesn't assume normal differences"), command: "wilcoxon", args: with_data(json!({ "pairs": a["pairs"] })) });
            }
        }
        "anova_oneway" => {
            let base = json!({ "dependent": [nth("dependent")], "factor": a["factor"] });
            if let Some(t) = shape() {
                out.push(Remedy { key: "kruskal", label: "Kruskal-Wallis test", reason: format!("{t}; a rank test doesn't assume normal shapes"), command: "kruskal", args: with_data(base.clone()) });
                let mut tr = base.clone();
                tr["trim"] = json!(0.2);
                out.push(Remedy { key: "trimmed_anova", label: "ANOVA of 20% trimmed means", reason: format!("{t}; trimmed means resist long tails and outliers"), command: "trimmed_anova", args: with_data(tr) });
            }
            if let Some(t) = flagged("variances").filter(|_| a["estimator"].as_str() != Some("welch")) {
                let mut w = a.clone();
                w["estimator"] = json!("welch");
                w["dependent"] = json!([nth("dependent")]);
                out.push(Remedy { key: "welch", label: "Welch's ANOVA", reason: format!("{t}; Welch's test doesn't assume equal spread"), command: "anova_oneway", args: w });
            }
        }
        "regression" => {
            if let Some(t) = flagged("variance").filter(|_| a["robust"].is_null()) {
                let mut h = a.clone();
                h["robust"] = json!("hc3");
                out.push(Remedy { key: "hc3", label: "Regression with HC3 robust standard errors", reason: format!("{t}; HC3 standard errors don't assume equal error variance"), command: "regression", args: h });
            }
            // Long-tailed or skewed residuals: bootstrap the coefficients, for a model of numeric predictors alone (the
            // bootstrap's regression takes no factors, blocks or interactions).
            let plain = a["factors"].as_array().is_none_or(|v| v.is_empty()) && a["interactions"].as_array().is_none_or(|v| v.is_empty()) && a["blocks"].as_array().is_none_or(|v| v.is_empty());
            if let Some(t) = flagged("residuals").filter(|_| plain && a["covariates"].as_array().is_some_and(|v| !v.is_empty())) {
                out.push(Remedy { key: "bootstrap", label: "Bootstrap of the regression coefficients", reason: format!("{t}; bootstrap intervals don't assume normal residuals"), command: "bootstrap", args: with_data(json!({ "statistic": "regression", "dependent": a["dependent"], "variables": a["covariates"] })) });
            }
        }
        "mann_whitney" => {
            // The rank test compares whole distributions; trimmed means compare the groups' centres (PS-199).
            if let Some(t) = shape() {
                out.push(Remedy { key: "yuen", label: "Yuen's test of 20% trimmed means", reason: format!("{t}; when the groups' shapes or spreads differ, the rank test isn't a comparison of medians, and trimmed means compare the centres directly"), command: "yuen", args: with_data(json!({ "test_variables": [nth("test_variables")], "grouping_variable": a["grouping_variable"], "groups": a["groups"], "trim": 0.2 })) });
            }
        }
        "kruskal" => {
            if let Some(t) = shape() {
                out.push(Remedy { key: "trimmed_anova", label: "ANOVA of 20% trimmed means", reason: format!("{t}; when the groups' shapes or spreads differ, the rank test isn't a comparison of medians, and trimmed means compare the centres directly"), command: "trimmed_anova", args: with_data(json!({ "dependent": [nth("dependent")], "factor": a["factor"], "trim": 0.2 })) });
            }
        }
        "wilcoxon" => {
            if let Some(t) = shape() {
                out.push(Remedy { key: "yuen_paired", label: "Paired test of 20% trimmed means", reason: format!("{t}; the signed-rank test assumes symmetric differences, and the trimmed-means test doesn't"), command: "yuen_paired", args: with_data(json!({ "pairs": a["pairs"], "trim": 0.2 })) });
            }
        }
        _ => {}
    }
    // Influential cases in a regression: bootstrapping the cases shows how far the coefficients move when particular
    // cases are left out or repeated (PS-199).
    if op.command == "regression" {
        // Refit without the cases whose Cook's distance passed 1, which the result names by case number. Not with a
        // split file, where each part numbers its own cases.
        let split = a["data"]["split"].as_str().is_some_and(|v| !v.is_empty());
        let cases: Vec<usize> = (1..).map_while(|j| r.bundle.number(&format!("influential.{j}"))).map(|v| v as usize).collect();
        if let Some(t) = flagged("influence").filter(|_| !split && !cases.is_empty() && a["leave_out"].is_null()) {
            let mut w = a.clone();
            w["leave_out"] = json!(cases);
            let which = cases.iter().map(|c| c.to_string()).collect::<Vec<_>>().join(", ");
            out.push(Remedy { key: "leave_out", label: "Regression without the influential cases", reason: format!("{t}; refitting without case{} {which} shows how much the results rest on {}", if cases.len() == 1 { "" } else { "s" }, if cases.len() == 1 { "it" } else { "them" }), command: "regression", args: w });
        }
        // Huber M-estimation keeps every case but weights down the ones with large residuals (PS-199).
        if let Some(t) = flagged("influence").filter(|_| a["interactions"].as_array().is_none_or(|v| v.is_empty())) {
            let mut w = a.clone();
            if let Some(m) = w.as_object_mut() {
                for k in ["robust", "bayes", "prior_scale", "plots", "leave_out", "center", "interactions"] {
                    m.remove(k);
                }
            }
            out.push(Remedy { key: "robust_regression", label: "Robust (Huber M) regression", reason: format!("{t}; Huber M-estimation weights down cases with large residuals instead of dropping them"), command: "robust_regression", args: w });
        }
        let plain = a["factors"].as_array().is_none_or(|v| v.is_empty()) && a["interactions"].as_array().is_none_or(|v| v.is_empty()) && a["blocks"].as_array().is_none_or(|v| v.is_empty());
        if let Some(t) = flagged("influence").filter(|_| plain && a["covariates"].as_array().is_some_and(|v| !v.is_empty()) && !out.iter().any(|r| r.key == "bootstrap")) {
            out.push(Remedy { key: "bootstrap", label: "Bootstrap of the regression coefficients", reason: format!("{t}; resampling the cases shows how much the coefficients depend on a few of them (check the flagged cases for errors too)"), command: "bootstrap", args: with_data(json!({ "statistic": "regression", "dependent": a["dependent"], "variables": a["covariates"] })) });
        }
    }
    out
}

impl Session {
    pub(crate) fn guide_command(&mut self, command: &str, args: Value) -> Result<Value, String> {
        match command {
            "plan_set" => {
                #[derive(Deserialize)]
                struct A {
                    text: String,
                    #[serde(default)]
                    at: Option<String>,
                    /// Why the plan changed, for a plan after the first.
                    #[serde(default)]
                    reason: Option<String>,
                }
                let a: A = parse(args)?;
                let lines = crate::script::parse(&a.text).map_err(|(n, m)| format!("Line {n} of the plan: {m}"))?;
                if !lines.iter().any(|l| crate::ANALYSES.contains(&l.command.as_str())) {
                    return Err("A plan names at least one analysis. Paste them from their dialogs into the Script screen, then record the script as the plan.".into());
                }
                let p = self.project()?;
                let first = !p.operations.iter().any(|o| o.command == "plan");
                if !first && a.reason.as_deref().is_none_or(|r| r.trim().is_empty()) {
                    return Err("Say why the plan changes: an amended plan keeps the first one and records the reason.".into());
                }
                let results_before = p.results.len();
                self.record("plan", json!({ "text": a.text, "at": a.at, "amended": !first, "reason": a.reason, "results_before": results_before, "by": "student" }))?;
                self.plan_view()
            }
            "plan_get" => self.plan_view(),
            "family_save" => {
                #[derive(Deserialize)]
                struct A {
                    name: String,
                    #[serde(default)]
                    method: Method,
                    members: Vec<(u32, String)>,
                }
                let a: A = parse(args)?;
                let name = a.name.trim().to_string();
                if name.is_empty() {
                    return Err("Give the family a name.".into());
                }
                let p = self.project()?;
                for (id, field) in &a.members {
                    let r = p.results.iter().find(|r| r.id == *id).ok_or_else(|| format!("Result {id} is no longer in the output."))?;
                    if !p_fields(r).iter().any(|(k, _, _)| k == field) {
                        return Err(format!("Result {id} has no p value \"{field}\"."));
                    }
                }
                // A family may start with one test (each result is added from its own card); nothing is adjusted, and no
                // note is written, until it holds two.
                self.record("family", json!({ "name": name, "method": a.method, "members": a.members }))?;
                Ok(json!(families(self.project()?)))
            }
            "families" => Ok(json!(families(self.project()?))),
            "p_values" => {
                #[derive(Deserialize)]
                struct A {
                    id: u32,
                }
                let a: A = parse(args)?;
                let p = self.project()?;
                let r = p.results.iter().find(|r| r.id == a.id).ok_or("That result is no longer in the output.")?;
                Ok(json!(p_fields(r).into_iter().map(|(k, label, pv)| json!({ "field": k, "label": label, "p": pv })).collect::<Vec<_>>()))
            }
            "remedies" => {
                #[derive(Deserialize)]
                struct A {
                    id: u32,
                }
                let a: A = parse(args)?;
                let p = self.project()?;
                let r = p.results.iter().find(|r| r.id == a.id).ok_or("That result is no longer in the output.")?;
                Ok(json!(remedies(p, r).into_iter().map(|m| json!({ "key": m.key, "label": m.label, "reason": m.reason })).collect::<Vec<_>>()))
            }
            "sensitivity" => {
                #[derive(Deserialize)]
                struct A {
                    id: u32,
                    remedy: String,
                }
                let a: A = parse(args)?;
                let p = self.project()?;
                let r = p.results.iter().find(|r| r.id == a.id).ok_or("That result is no longer in the output.")?;
                let m = remedies(p, r).into_iter().find(|m| m.key == a.remedy).ok_or("That check no longer needs a remedy here.")?;
                let made = self.handle(m.command, m.args.clone())?;
                let ids: Vec<u32> = made.as_array().into_iter().flatten().filter_map(|o| o["id"].as_u64().map(|v| v as u32)).collect();
                // The sensitivity analysis sits right after the original.
                let p = self.project_mut()?;
                let moved: Vec<StoredResult> = p.results.iter().filter(|x| ids.contains(&x.id)).cloned().collect();
                p.results.retain(|x| !ids.contains(&x.id));
                let at = p.results.iter().position(|x| x.id == a.id).map_or(p.results.len(), |i| i + 1);
                p.results.splice(at..at, moved);
                self.record("sensitivity", json!({ "original": a.id, "made": ids, "remedy": m.key, "label": m.label, "reason": m.reason }))?;
                Ok(json!({ "ids": ids, "results": self.outputs() }))
            }
            _ => Err(format!("Unknown command \"{command}\".")),
        }
    }

    fn plan_view(&self) -> Result<Value, String> {
        let p = self.project()?;
        let plans: Vec<Value> = p.operations.iter().filter(|o| o.command == "plan").map(|o| json!({ "seq": o.seq, "text": o.args["text"], "at": o.args["at"], "amended": o.args["amended"], "reason": o.args["reason"], "results_before": o.args["results_before"] })).collect();
        let status: Vec<Value> = p.results.iter().filter_map(|r| plan_status(p, r).map(|s| json!({ "id": r.id, "title": r.bundle.title, "status": s, "words": plan_words(s) }))).collect();
        Ok(json!({ "plans": plans, "results": status }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adjustments_match_r() {
        let p = [0.01, 0.04, 0.03, 0.005, 0.2, 0.04];
        let r = |m: Method| adjust(&p, m).iter().map(|x| (x * 1e12).round() / 1e12).collect::<Vec<_>>();
        assert_eq!(r(Method::Holm), [0.05, 0.12, 0.12, 0.03, 0.2, 0.12]);
        assert_eq!(r(Method::Bonferroni), [0.06, 0.24, 0.18, 0.03, 1.0, 0.24]);
        assert_eq!(r(Method::Hochberg), [0.05, 0.08, 0.08, 0.03, 0.2, 0.08]);
        assert_eq!(r(Method::Bh), [0.03, 0.048, 0.048, 0.03, 0.2, 0.048]);
    }

    fn session() -> Session {
        let mut s = Session::new();
        s.handle("open_text", json!({ "name": "g.csv", "text": "g,y,z\n1,3,1\n1,4,2\n1,6,2\n1,5,4\n2,5,3\n2,7,5\n2,9,4\n2,30,6\n3,8,5\n3,6,6\n3,9,7\n3,7,6\n" })).unwrap();
        s.handle("update_variable", json!({ "name": "g", "measure": "nominal" })).unwrap();
        s
    }

    #[test]
    fn results_are_labeled_against_the_plan() {
        let mut s = session();
        let early = s.handle("descriptives", json!({ "variables": ["y"] })).unwrap()[0]["id"].as_u64().unwrap();
        let t = r#"ttest_independent {"test_variables": ["y"], "grouping_variable": "g", "groups": [1, 2]}"#;
        assert!(s.handle("plan_set", json!({ "text": "# nothing\n" })).unwrap_err().contains("at least one analysis"));
        s.handle("plan_set", json!({ "text": t })).unwrap();
        let planned = s.handle("ttest_independent", json!({ "test_variables": ["y"], "grouping_variable": "g", "groups": [1, 2] })).unwrap()[0]["id"].as_u64().unwrap();
        let other = s.handle("ttest_independent", json!({ "test_variables": ["z"], "grouping_variable": "g", "groups": [1, 2] })).unwrap()[0]["id"].as_u64().unwrap();
        let explore = s.handle("frequencies", json!({ "variables": ["g"] })).unwrap()[0]["id"].as_u64().unwrap();
        assert!(s.handle("plan_set", json!({ "text": "frequencies {\"variables\": [\"g\"]}" })).unwrap_err().contains("why"));
        s.handle("plan_set", json!({ "text": "correlation {\"variables\": [\"y\", \"z\"]}", "reason": "The reviewer asked for it." })).unwrap();
        let later = s.handle("correlation", json!({ "variables": ["y", "z"] })).unwrap()[0]["id"].as_u64().unwrap();
        // The planned t test with another setting is the plan changed; under a case selection, too (PS-204, PS-208).
        let welch = s.handle("ttest_independent", json!({ "test_variables": ["y"], "grouping_variable": "g", "groups": [1, 2], "level": 0.99 })).unwrap()[0]["id"].as_u64().unwrap();
        s.handle("set_data_settings", json!({ "filter": "z >= 2" })).unwrap();
        let subset = s.handle("ttest_independent", json!({ "test_variables": ["y"], "grouping_variable": "g", "groups": [1, 2] })).unwrap()[0]["id"].as_u64().unwrap();
        let v = s.handle("plan_get", json!({})).unwrap();
        let status = |id: u64| v["results"].as_array().unwrap().iter().find(|r| r["id"] == id).unwrap()["status"].as_str().unwrap().to_string();
        assert_eq!((status(early), status(planned), status(other), status(explore), status(later)), ("before_plan".into(), "planned".into(), "exploratory".into(), "exploratory".into(), "amended".into()));
        let v = s.handle("plan_get", json!({})).unwrap();
        let status = |id: u64| v["results"].as_array().unwrap().iter().find(|r| r["id"] == id).unwrap()["status"].as_str().unwrap().to_string();
        assert_eq!((status(welch), status(subset)), ("changed".into(), "changed".into()));
        assert_eq!(v["plans"].as_array().unwrap().len(), 2);
        // The plan isn't a data change: the history script leaves it out, and the export says it.
        assert!(!crate::script::from_history(&s).unwrap().contains("plan "));
        let html = s.handle("export", json!({ "format": "html" })).unwrap();
        use base64::Engine as _;
        let text = String::from_utf8(base64::engine::general_purpose::STANDARD.decode(html["base64"].as_str().unwrap()).unwrap()).unwrap();
        assert!(text.contains("Exploratory: not in the plan") && text.contains("Planned analysis"), "the export labels the results");
        // Each label sits under its own result's heading, not above it where it reads as the previous result's (PS-204).
        let planned_at = text.find("Planned analysis").unwrap();
        let heading_before = text[..planned_at].rfind("<h2>").unwrap();
        assert!(text[heading_before..planned_at].contains("Independent") || text[heading_before..planned_at].contains("t Test") || text[heading_before..planned_at].contains("t test"), "{}", &text[heading_before..planned_at]);
        assert!(!text[heading_before..planned_at].contains("<section>"), "the label follows the heading inside its section");
    }

    #[test]
    fn a_family_adjusts_tests_from_several_results() {
        let mut s = session();
        let a = s.handle("ttest_independent", json!({ "test_variables": ["y"], "grouping_variable": "g", "groups": [1, 2] })).unwrap()[0]["id"].as_u64().unwrap();
        let b = s.handle("ttest_independent", json!({ "test_variables": ["z"], "grouping_variable": "g", "groups": [1, 3] })).unwrap()[0]["id"].as_u64().unwrap();
        let fields = s.handle("p_values", json!({ "id": a })).unwrap();
        assert!(fields.as_array().unwrap().iter().any(|f| f["field"] == "p"), "{fields}");
        // A one-way ANOVA offers its F test first, its post hoc pairs by name, and not Levene's check.
        let an = s.handle("anova_oneway", json!({ "dependent": ["y"], "factor": "g", "post_hoc": "tukey" })).unwrap()[0]["id"].as_u64().unwrap();
        let af = s.handle("p_values", json!({ "id": an })).unwrap();
        let af = af.as_array().unwrap();
        assert_eq!(af[0]["field"], "p", "{af:?}");
        assert!(!af.iter().any(|f| f["field"].as_str().unwrap().starts_with("levene")), "{af:?}");
        assert!(af.iter().any(|f| f["field"] == "pair.1.p" && f["label"].as_str().unwrap().contains(" vs ")), "{af:?}");
        // A family may start with one test, added from one result; it writes no note until a second joins it.
        let one = s.handle("family_save", json!({ "name": "Primary", "members": [[a, "p"]] })).unwrap();
        assert_eq!(one[0]["members"].as_array().unwrap().len(), 1);
        let p = s.project().unwrap();
        let ra = p.results.iter().find(|r| u64::from(r.id) == a).unwrap();
        assert!(!notes_for(p, ra).iter().any(|n| n.contains("testing family")));
        let f = s.handle("family_save", json!({ "name": "Primary", "method": "holm", "members": [[a, "p"], [b, "p"]] })).unwrap();
        let m = &f[0]["members"];
        let (pa, pb) = (m[0]["p"].as_f64().unwrap(), m[1]["p"].as_f64().unwrap());
        let want = adjust(&[pa, pb], Method::Holm);
        assert_eq!((m[0]["adjusted"].as_f64().unwrap(), m[1]["adjusted"].as_f64().unwrap()), (want[0], want[1]));
        // Removing every test removes the family.
        s.handle("family_save", json!({ "name": "Primary", "members": [] })).unwrap();
        assert!(s.handle("families", json!({})).unwrap().as_array().unwrap().is_empty());
    }

    #[test]
    fn a_regression_refits_without_its_influential_cases() {
        // PS-199: case 11 (x = 20, y = 2) has a Cook's distance of 11.7 in R; the remedy refits without it and says
        // so, and a robust (Huber M) regression is offered beside it.
        let mut s = Session::new();
        s.handle("open_text", json!({ "name": "h.csv", "text": "x,y\n1,2\n2,3\n3,3\n4,5\n5,6\n6,6\n7,8\n8,8\n9,10\n10,11\n20,2\n" })).unwrap();
        let id = s.handle("regression", json!({ "dependent": "y", "covariates": ["x"] })).unwrap()[0]["id"].as_u64().unwrap();
        let rem = s.handle("remedies", json!({ "id": id })).unwrap();
        let keys: Vec<&str> = rem.as_array().unwrap().iter().filter_map(|r| r["key"].as_str()).collect();
        assert!(keys.contains(&"leave_out") && keys.contains(&"robust_regression"), "{rem}");
        let robust = s.handle("sensitivity", json!({ "id": id, "remedy": "robust_regression" })).unwrap()["ids"][0].as_u64().unwrap();
        assert!(s.project().unwrap().results.iter().any(|x| u64::from(x.id) == robust && x.bundle.method_id == "regression.robust"));
        let made = s.handle("sensitivity", json!({ "id": id, "remedy": "leave_out" })).unwrap()["ids"][0].as_u64().unwrap();
        let p = s.project().unwrap();
        let res = p.results.iter().find(|x| u64::from(x.id) == made).unwrap();
        assert!(res.bundle.method_note.contains("case 11 (influential in the first fit) was left out"), "{}", res.bundle.method_note);
        assert_eq!(res.bundle.number("n"), Some(10.0));
        // Not offered again for the refit.
        let again = s.handle("remedies", json!({ "id": made })).unwrap();
        assert!(!again.as_array().unwrap().iter().any(|r| r["key"] == "leave_out"), "{again}");
        let script = crate::rscript::script(s.project().unwrap());
        assert!(script.contains("x <- x[-c(11), ]") && script.contains("MASS::rlm("), "{script}");
    }

    #[test]
    fn a_remedy_runs_beside_the_original() {
        let mut s = session();
        // Group 2 holds an outlier (30), so the shape check needs review.
        let id = s.handle("ttest_independent", json!({ "test_variables": ["y"], "grouping_variable": "g", "groups": [1, 2] })).unwrap()[0]["id"].as_u64().unwrap();
        s.handle("frequencies", json!({ "variables": ["g"] })).unwrap();
        let rem = s.handle("remedies", json!({ "id": id })).unwrap();
        let keys: Vec<&str> = rem.as_array().unwrap().iter().filter_map(|r| r["key"].as_str()).collect();
        assert!(keys.contains(&"mann_whitney") && keys.contains(&"yuen"), "{keys:?}");
        let r = s.handle("sensitivity", json!({ "id": id, "remedy": "mann_whitney" })).unwrap();
        let order: Vec<u64> = r["results"].as_array().unwrap().iter().map(|o| o["id"].as_u64().unwrap()).collect();
        let made = r["ids"][0].as_u64().unwrap();
        assert_eq!(order[1], made, "right after the original: {order:?}");
        // The rank tests offer trimmed means in turn, and each remedy runs (PS-199).
        let keys_of = |s: &mut crate::Session, id: u64| -> Vec<String> { s.handle("remedies", json!({ "id": id })).unwrap().as_array().unwrap().iter().filter_map(|r| r["key"].as_str().map(str::to_string)).collect() };
        assert_eq!(keys_of(&mut s, made), ["yuen"]);
        s.handle("sensitivity", json!({ "id": made, "remedy": "yuen" })).unwrap();
        let kw = s.handle("kruskal", json!({ "dependent": ["y"], "factor": "g" })).unwrap()[0]["id"].as_u64().unwrap();
        assert_eq!(keys_of(&mut s, kw), ["trimmed_anova"]);
        s.handle("sensitivity", json!({ "id": kw, "remedy": "trimmed_anova" })).unwrap();
        let p = s.project().unwrap();
        let res = p.results.iter().find(|x| u64::from(x.id) == made).unwrap();
        assert!(notes_for(p, res).iter().any(|n| n.starts_with("Sensitivity analysis for result")));
        // With a plan, a remedy is labeled a sensitivity analysis, not exploratory, and says so once (PS-204).
        s.handle("plan_set", json!({ "text": r#"ttest_independent {"test_variables": ["y"], "grouping_variable": "g", "groups": [1, 2]}"# })).unwrap();
        let p = s.project().unwrap();
        let res = p.results.iter().find(|x| u64::from(x.id) == made).unwrap();
        assert_eq!(plan_status(p, res), Some("sensitivity"));
        assert!(!notes_for(p, res).iter().any(|n| n.contains("Exploratory") || n == "Sensitivity analysis."), "{:?}", notes_for(p, res));
        // A test the Prediction names but the plan does not is labeled so; one neither names stays exploratory (PS-208).
        s.handle("record_add", json!({ "kind": "prediction", "text": "If the scores are skewed I will check the result with a Kruskal–Wallis test." })).unwrap();
        let kw2 = s.handle("kruskal", json!({ "dependent": ["y"], "factor": "g" })).unwrap()[0]["id"].as_u64().unwrap();
        let p = s.project().unwrap();
        let res = p.results.iter().find(|x| u64::from(x.id) == kw2).unwrap();
        assert_eq!(plan_status(p, res), Some("predicted"), "{}", res.bundle.title);
        assert!(names_analysis("I will also report Spearman's rho.", "Correlations: y and g", &json!({ "coefficients": ["spearman"] })));
        assert!(!names_analysis("I expect a strong correlation in the regression.", "Correlations: y and g", &json!({ "coefficients": ["pearson"] })));
    }
}
