//! Numerical stress and edge cases for the analyses, as `convert_edges.rs` is for file conversion: about sixty analyses,
//! each with the settings its dialog sends, run on one dataset and on awkward versions of it — a constant outcome, one
//! case per group, two cases, a perfectly and a nearly collinear predictor, every outcome missing, and values on
//! extreme scales.
//!
//! On every version an analysis must either give a result or refuse with a plain message: never stop on an internal
//! error, and never print NaN or infinity where a number belongs. On the data shifted and rescaled, the statistics
//! that don't depend on location and scale (t, F, r, χ², their p values) must come out the same.

use prism_api::Session;
use serde_json::{json, Value};

/// A small reproducible generator (a linear congruential one), so the data are the same on every run and platform.
struct Rng(u64);

impl Rng {
    fn unit(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
    }
    fn normal(&mut self) -> f64 {
        let (u, v) = (self.unit().max(1e-12), self.unit());
        (-2.0 * u.ln()).sqrt() * (2.0 * std::f64::consts::PI * v).cos()
    }
    fn int(&mut self, lo: i64, hi: i64) -> i64 {
        lo + (self.unit() * (hi - lo + 1) as f64).floor() as i64
    }
}

const COLUMNS: [&str; 18] = ["id", "score", "hours", "pre", "post", "cond", "sex", "smoker", "region", "i1", "i2", "i3", "i4", "i5", "before", "after", "cnt", "time"];

/// The baseline: 60 cases with an outcome that depends on hours and condition, a pre/post pair, five related 1 to 5
/// items, binary and count variables, and a survival time with its status.
fn base() -> Vec<Vec<Option<f64>>> {
    let mut r = Rng(20_261_127);
    (0..60)
        .map(|i| {
            let cond = (i % 3 + 1) as f64;
            let sex = (i % 2 + 1) as f64;
            let hours = (5.0 + 2.0 * r.normal()).max(0.5);
            let pre = 50.0 + 8.0 * r.normal();
            let post = pre + 4.0 + 5.0 * r.normal();
            let score = 40.0 + 2.5 * hours + 3.0 * cond + 6.0 * r.normal();
            let trait_ = r.normal();
            let item = |r: &mut Rng| ((3.0 + trait_ + 0.8 * r.normal()).round().clamp(1.0, 5.0));
            let items: Vec<f64> = (0..5).map(|_| item(&mut r)).collect();
            let smoker = if r.unit() < 0.25 + 0.05 * hours.min(8.0) { 1.0 } else { 0.0 };
            let before = if r.unit() < 0.4 { 1.0 } else { 0.0 };
            let after = if r.unit() < 0.6 { 1.0 } else { 0.0 };
            let cnt = r.int(0, 6) as f64;
            let time = (10.0 + 20.0 * r.unit()).round();
            let mut row = vec![i as f64 + 1.0, score, hours, pre, post, cond, sex, smoker, (i % 3 + 1) as f64];
            row.extend(items);
            row.extend([before, after, cnt, time]);
            row.into_iter().map(Some).collect()
        })
        .collect()
}

fn col(name: &str) -> usize {
    COLUMNS.iter().position(|c| *c == name).unwrap()
}

/// The awkward versions of the data, by name.
fn variants() -> Vec<(&'static str, Vec<Vec<Option<f64>>>)> {
    let b = base();
    let with = |f: &dyn Fn(&mut Vec<Option<f64>>, usize)| -> Vec<Vec<Option<f64>>> {
        b.iter().cloned().enumerate().map(|(i, mut r)| {
            f(&mut r, i);
            r
        }).collect()
    };
    let scale = |k: f64, shift: f64| with(&|r, _| for c in ["score", "hours", "pre", "post"] { r[col(c)] = r[col(c)].map(|v| v * k + shift) });
    vec![
        ("base", b.clone()),
        ("constant outcome", with(&|r, _| r[col("score")] = Some(50.0))),
        ("constant items", with(&|r, _| for c in ["i1", "i2", "i3", "i4", "i5"] { r[col(c)] = Some(3.0) })),
        ("one case per group", b.iter().take(3).cloned().collect()),
        ("two cases", b.iter().take(2).cloned().collect()),
        ("perfectly collinear", with(&|r, _| r[col("post")] = r[col("pre")].map(|v| 2.0 * v + 1.0))),
        ("nearly collinear", with(&|r, i| r[col("hours")] = r[col("pre")].map(|v| v / 10.0 + 1e-9 * (i % 7) as f64))),
        ("outcome all missing", with(&|r, _| r[col("score")] = None)),
        ("shifted and rescaled", scale(1e7, 1e9)),
        ("tiny scale", scale(1e-9, 0.0)),
        ("huge values", scale(1e154, 0.0)),
    ]
}

fn csv(rows: &[Vec<Option<f64>>]) -> String {
    let mut out = COLUMNS.join(",") + "\n";
    for r in rows {
        out += &r.iter().map(|v| v.map_or(String::new(), |x| format!("{x:e}"))).collect::<Vec<_>>().join(",");
        out.push('\n');
    }
    out
}

/// The analyses, with the settings their dialogs send. Resamples are kept small, so the suite runs quickly.
fn analyses() -> Vec<(&'static str, Value)> {
    vec![
        ("descriptives", json!({ "variables": ["score", "hours"] })),
        ("frequencies", json!({ "variables": ["cond", "i1"] })),
        ("ttest_independent", json!({ "test_variables": ["score"], "grouping_variable": "sex", "groups": [1, 2] })),
        ("ttest_one_sample", json!({ "test_variables": ["score", "hours"], "test_value": 60, "alternative": "greater", "bayes": true, "level": 0.9 })),
        ("ttest_paired", json!({ "pairs": [["pre", "post"]], "alternative": "less", "bayes": true, "level": 0.95 })),
        ("anova_oneway", json!({ "dependent": ["score"], "factor": "cond", "estimator": "welch", "post_hoc": "games_howell", "contrasts": [[1, -0.5, -0.5], [0, 1, -1]], "polynomial": true, "contrast_adjust": "holm", "plots": true, "bayes": true, "level": 0.99 })),
        ("crosstabs", json!({ "row": "sex", "column": "smoker", "percentages": ["row", "total"], "chi_square": true, "continuity": false, "expected": true, "residuals": false, "fisher": true, "risk": true, "ordinal": false, "layer": "region", "bayes": true, "sampling": "rows" })),
        ("custom_tables", json!({ "rows": ["sex", "region"], "nest": true, "columns": ["smoker"], "counts": ["count", "column_percent"], "scale": ["score"], "stats": ["n", "mean", "sd", "median"], "totals": true })),
        ("correlation", json!({ "variables": ["pre", "post", "score"], "coefficients": ["pearson", "kendall", "spearman"], "missing": "pairwise", "alternative": "two_sided", "adjust": "holm", "bayes": true, "level": 0.95 })),
        ("partial_correlation", json!({ "variables": ["hours", "score"], "controls": ["pre"], "zero_order": true, "level": 0.95 })),
        ("regression", json!({ "dependent": "score", "covariates": ["hours"], "factors": [{ "name": "cond", "reference": "2" }], "level": 0.95, "blocks": [{ "covariates": ["pre"], "factors": [{ "name": "sex", "reference": null }] }], "interactions": [["hours", "cond"]], "center": true, "plots": true, "robust": "hc3", "bayes": false })),
        ("anova_factorial", json!({ "dependent": "score", "factors": ["cond", "sex"], "covariates": ["pre"], "interactions": true, "ss_type": "2", "emmeans": true, "post_hoc": "tukey", "simple_effects": true, "plots": false, "level": 0.95 })),
        ("logistic", json!({ "dependent": "smoker", "event": "1", "covariates": ["hours"], "factors": [{ "name": "cond", "reference": null }], "level": 0.95, "blocks": [{ "covariates": ["pre"], "factors": [] }], "interactions": [], "center": false, "roc": true })),
        ("ordinal_regression", json!({ "dependent": "cond", "covariates": ["hours"], "factors": [{ "name": "sex", "reference": "2" }], "level": 0.95 })),
        ("multinomial_regression", json!({ "dependent": "cond", "reference": "3", "covariates": ["hours"], "factors": [{ "name": "sex", "reference": null }], "level": 0.95 })),
        ("count_regression", json!({ "dependent": "cnt", "family": "poisson", "covariates": ["pre"], "factors": [], "exposure": "hours", "level": 0.95 })),
        ("mann_whitney", json!({ "test_variables": ["score"], "grouping_variable": "sex", "groups": [1, 2], "alternative": "less" })),
        ("wilcoxon", json!({ "pairs": [["pre", "post"], ["hours", "score"]], "alternative": "greater" })),
        ("kruskal", json!({ "dependent": ["score"], "factor": "cond", "post_hoc": "dunn", "dunn_adjust": "bonferroni" })),
        ("mcnemar", json!({ "pairs": [["before", "after"]] })),
        ("friedman", json!({ "variables": ["i1", "i2", "i3"] })),
        ("cochran", json!({ "variables": ["before", "after"] })),
        ("chisq_gof", json!({ "variable": "region", "expected": [1, 2, 2] })),
        ("binomial", json!({ "variables": ["sex"], "test_proportion": 0.5, "level": 0.95 })),
        ("runs", json!({ "variables": ["score"], "cut": "median", "value": null })),
        ("sign_test", json!({ "pairs": [["pre", "post"]] })),
        ("median_test", json!({ "dependent": ["score"], "factor": "cond" })),
        ("ks2", json!({ "test_variables": ["score"], "grouping_variable": "sex", "groups": [1, 2] })),
        ("yuen", json!({ "test_variables": ["score"], "grouping_variable": "sex", "groups": [1, 2], "trim": 0.1, "level": 0.95 })),
        ("yuen_paired", json!({ "pairs": [["pre", "post"]], "trim": 0.2, "level": 0.9 })),
        ("trimmed_anova", json!({ "dependent": ["score"], "factor": "cond", "trim": 0.2 })),
        ("reliability", json!({ "items": ["i1", "i2", "i3", "i4"], "reverse": ["i4"], "scale_min": 1, "scale_max": 5, "level": 0.95 })),
        ("canonical", json!({ "set1": ["pre", "post"], "set2": ["hours", "score"] })),
        ("explore", json!({ "dependent": ["score"], "factor": "cond", "percentiles": true, "normality": true, "plots": true, "level": 0.9 })),
        ("mediation", json!({ "x": "hours", "mediators": ["pre", "post"], "y": "score", "covariates": ["sex"], "resamples": 200, "seed": 7, "level": 0.95 })),
        ("moderation", json!({ "x": "hours", "w": "pre", "y": "score", "covariates": [], "center": true, "probe": "mean_sd", "johnson_neyman": true, "plot": false, "level": 0.9 })),
        ("factor", json!({ "variables": ["i1", "i2", "i3", "i4", "i5"], "extraction": "paf", "rotation": "promax", "factors": 2, "parallel": true, "scree": false, "hide_below": 0.3 })),
        ("manova", json!({ "dependent": ["pre", "post", "score"], "factor": "cond", "test": "wilks", "univariate": true })),
        ("rm_anova", json!({ "measures": ["pre", "post", "score"], "between": "sex", "factor_name": "phase", "correction": "huynh_feldt", "post_hoc": "holm", "plots": true, "level": 0.95 })),
        ("bootstrap", json!({ "statistic": "regression", "variables": ["hours", "pre"], "dependent": "score", "coefficient": "pearson", "resamples": 200, "seed": 42, "level": 0.95 })),
        ("curve", json!({ "dependent": ["score"], "independent": "hours", "models": ["linear", "quadratic", "power"], "plot": true, "level": 0.95 })),
        ("kappa", json!({ "rater1": "i1", "rater2": "i2", "weights": "linear", "level": 0.95 })),
        ("fleiss", json!({ "raters": ["i1", "i2", "i3"] })),
        ("kripp", json!({ "raters": ["i1", "i2", "i3"], "metric": "ordinal" })),
        ("icc", json!({ "raters": ["i1", "i2", "i3"], "model": "two_way", "kind": "consistency", "unit": "average", "level": 0.95 })),
        ("missing_patterns", json!({ "variables": ["pre", "post", "score"] })),
        ("kaplan_meier", json!({ "time": "time", "status": "smoker", "events": [1], "group": "sex", "plot": true, "level": 0.95 })),
        ("cox_regression", json!({ "time": "time", "status": "smoker", "events": [1], "covariates": ["hours"], "factors": [{ "name": "sex", "reference": null }], "level": 0.95 })),
        ("roc", json!({ "variables": ["score", "hours"], "state": "smoker", "positive": 1, "plot": false, "level": 0.9 })),
        ("permutation", json!({ "test": "two_groups", "variables": ["score"], "group": "sex", "groups": [1, 2], "resamples": 500, "exact_limit": 1000, "seed": 9 })),
        ("permutation", json!({ "test": "correlation", "variables": ["hours", "score"], "resamples": 500, "exact_limit": 1000, "seed": 1 })),
        ("chart", json!({ "kind": "histogram", "variables": ["score"], "normal": true })),
        ("chart", json!({ "kind": "density", "variables": ["score"] })),
        ("chart", json!({ "kind": "boxplot", "variables": ["score"], "group": "cond" })),
        ("chart", json!({ "kind": "bar", "variables": ["cond"], "bar_stat": "mean", "mean_of": "score", "error": "se" })),
        ("chart", json!({ "kind": "scatter", "x": "hours", "y": "score", "line": true })),
        ("chart", json!({ "kind": "qq", "variables": ["score"] })),
        ("chart", json!({ "kind": "heatmap", "variables": ["score", "hours", "pre", "post"] })),
        ("chart", json!({ "kind": "line", "x": "cond", "y": "score" })),
        ("chart", json!({ "kind": "strip", "variables": ["score"], "group": "cond" })),
    ]
}

/// Text that shows a number that couldn't be computed as if it were one. An unbounded end of an interval (a one-sided
/// test's) is rightly written ∞, and so is an odds or hazard ratio that is infinite (an empty cell, as R's Inf) or
/// overflows (a coefficient that large per unit); any other statistic equal to infinity is not.
fn bad_text(s: &str) -> bool {
    let l = s.to_lowercase();
    let words: Vec<&str> = l.split(|c: char| !c.is_alphanumeric()).collect();
    if words.contains(&"nan") || words.contains(&"inf") || words.contains(&"infinity") {
        return true;
    }
    for pat in ["= ∞", "= −∞", "= -∞", "(−∞)", "(∞)"] {
        for (at, _) in l.match_indices(pat) {
            let before: String = l[..at].chars().rev().take(24).collect::<String>().chars().rev().collect();
            if !["or ", "*or*", "hr ", "odds ratio", "hazard ratio"].iter().any(|w| before.contains(w)) {
                return true;
            }
        }
    }
    false
}

/// The words around the first bad one, for the report.
fn around(s: &str) -> String {
    let l = s.to_lowercase();
    let at = ["nan", "inf", "∞"].iter().filter_map(|w| l.find(w)).min().unwrap_or(0);
    let start = s.char_indices().map(|(i, _)| i).filter(|&i| i <= at.saturating_sub(100)).last().unwrap_or(0);
    s[start..].chars().take(600).collect()
}

/// Every piece of text a result shows: table cells, the paragraph, notes and footnotes.
fn texts(item: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let b = &item["bundle"];
    for t in b["tables"].as_array().into_iter().flatten() {
        for row in t["rows"].as_array().into_iter().flatten() {
            for c in row.as_array().into_iter().flatten() {
                if let Some(s) = c["text"].as_str() {
                    out.push(s.to_string());
                }
            }
        }
        for f in t["footnotes"].as_array().into_iter().flatten() {
            out.push(f.as_str().unwrap_or_default().to_string());
        }
    }
    for k in ["method_note"] {
        out.push(b[k].as_str().unwrap_or_default().to_string());
    }
    out.push(item["paragraph"].as_str().unwrap_or_default().to_string());
    out
}

/// The statistics that a shift and rescaling of every numeric variable leaves unchanged, by field name.
fn invariant(key: &str) -> bool {
    let last = key.rsplit('.').next().unwrap_or(key);
    let lower = key.to_ascii_lowercase();
    ["t", "p", "f", "r", "rho", "tau", "chisq", "chi2", "r2", "r_squared", "w", "z", "u", "h", "eta2", "partial_eta2"].contains(&last.to_ascii_lowercase().as_str())
        && !lower.starts_with("b0.")
        && !lower.contains("intercept")
        && !lower.contains("(constant)")
        && !lower.contains("const")
}

/// Each part of a result (its title, and its numeric fields), in order.
type Parts = Vec<(String, Vec<(String, f64)>)>;

fn fields(item: &Value) -> (String, Vec<(String, f64)>) {
    (item["bundle"]["title"].as_str().unwrap_or_default().to_string(), item["bundle"]["fields"].as_object().into_iter().flatten().filter_map(|(k, v)| v.as_f64().map(|x| (k.clone(), x))).collect())
}

#[test]
fn awkward_data_never_stops_an_analysis_or_prints_nan() {
    let mut problems = Vec::new();
    let mut base_fields: Vec<Vec<Parts>> = Vec::new();
    let only = std::env::var("PRISM_EDGE_ONLY").ok();
    for (vname, rows) in variants() {
        if only.as_deref().is_some_and(|o| o != vname && vname != "base") {
            continue;
        }
        let mut s = Session::new();
        s.handle("open_text", json!({ "name": "edges.csv", "text": csv(&rows) })).unwrap();
        for c in ["cond", "sex", "smoker", "region", "before", "after"] {
            s.handle("update_variable", json!({ "name": c, "measure": "nominal" })).unwrap();
        }
        let mut these: Vec<Parts> = Vec::new();
        for (k, (cmd, args)) in analyses().into_iter().enumerate() {
            let at = format!("{vname} / {cmd} #{k}");
            match s.handle(cmd, args) {
                Err(e) if e.contains("internal error") => problems.push(format!("{at}: stopped on an internal error")),
                Err(e) => {
                    if vname == "base" {
                        problems.push(format!("{at}: refused the baseline data: {e}"));
                    }
                    these.push(Vec::new());
                }
                Ok(out) => {
                    let items = out.as_array().cloned().unwrap_or_default();
                    let mut f: Parts = Vec::new();
                    for item in &items {
                        if vname == "base" && item["bundle"]["status"]["state"] != "ok" {
                            problems.push(format!("{at}: not computed on the baseline data: {}", item["bundle"]["status"]));
                        }
                        for t in texts(item) {
                            if bad_text(&t) {
                                problems.push(format!("{at}: shows \"{}\"", around(&t)));
                            }
                        }
                        f.push(fields(item));
                    }
                    these.push(f);
                }
            }
        }
        if vname == "base" {
            base_fields.push(these);
        } else if vname == "shifted and rescaled" {
            // Location- and scale-free statistics must not move.
            for (k, (cmd, _)) in analyses().iter().enumerate() {
                if matches!(*cmd, "ttest_one_sample" | "curve" | "count_regression" | "chart" | "runs" | "bootstrap" | "mediation" | "permutation") {
                    continue;
                }
                if these[k].len() != base_fields[0][k].len() {
                    problems.push(format!("{vname} / {cmd} #{k}: {} parts here and {} on the baseline data", these[k].len(), base_fields[0][k].len()));
                    continue;
                }
                for ((title, base), (_, here)) in base_fields[0][k].iter().zip(&these[k]) {
                    for (key, want) in base {
                        if !invariant(key) || !want.is_finite() {
                            continue;
                        }
                        let Some(got) = here.iter().find(|(kk, _)| kk == key).map(|x| x.1) else { continue };
                        if (got - want).abs() > 1e-6 * want.abs().max(1e-3) {
                            problems.push(format!("{vname} / {cmd} #{k} ({title}): {key} is {got} here and {want} on the baseline data"));
                        }
                    }
                }
            }
        }
    }
    if let Ok(path) = std::env::var("PRISM_EDGE_REPORT") {
        std::fs::write(path, problems.join("\n")).unwrap();
    }
    assert!(problems.is_empty(), "{} problems:\n{}", problems.len(), problems.join("\n"));
}
