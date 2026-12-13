//! Analyze › Mixed Methods › Joint Display (`mixed.joint_display`): PrismQDA's themes set beside a quantitative result,
//! case by case (decision D10; PSTAT-1 profile 7.3, "PrismQDA case table").
//!
//! A case table holds, for each case, whether each code was applied in its documents (`code_<id>_present`) and to how
//! many excerpts (`code_<id>_count`). For each theme chosen the display gives the cases with it, its excerpts, and,
//! with an outcome, the outcome's mean in the cases with and without it and the difference with Welch's confidence
//! interval (as R's t.test) — the quantitative estimate. With a group, the share of each group's cases with each
//! theme. The evidence is the cases themselves, by case ID (and name, only when asked for): the excerpts stay in the
//! PrismQDA project, which the file never copies, so the display names that project and says the links need it. The
//! author's interpretation is written on the Record screen, against this result.

use serde::{Deserialize, Serialize};

use super::common::{self, *};
use crate::error::{Error, Result};
use crate::model::{Column, Dataset};
use crate::result::{ResultBundle, Table};

pub const JOINT_DISPLAY: &str = "mixed.joint_display";
pub const METHOD_VERSION: u32 = 1;

fn ninety_five() -> f64 {
    0.95
}

/// The PrismQDA project the case table came from, as its part (`case-table.json`) gives it. PrismStatistics fills this
/// in when the project carries the part, so it is recorded with the result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceProject {
    pub name: String,
    pub id: String,
    #[serde(default)]
    pub exported: Option<String>,
    #[serde(default)]
    pub codebook_version: Option<u64>,
    #[serde(default)]
    pub sub_codes_counted: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spec {
    /// The themes, as their `code_<id>_present` variables; none for every code in the data.
    #[serde(default)]
    pub themes: Vec<String>,
    /// A numeric variable compared between the cases with and without each theme.
    #[serde(default)]
    pub outcome: Option<String>,
    /// A variable whose categories each get the share of their cases with each theme.
    #[serde(default)]
    pub group: Option<String>,
    /// List case names beside the case IDs in the evidence (names can identify people, so off unless asked for).
    #[serde(default)]
    pub names: bool,
    #[serde(default = "ninety_five")]
    pub level: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<SourceProject>,
}

/// The code id in a `code_<id>_present` name.
fn code_id(name: &str) -> Option<&str> {
    name.strip_prefix("code_")?.strip_suffix("_present").filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
}

/// The most case IDs an evidence cell lists.
const EVIDENCE_LISTED: usize = 30;

pub fn run(ds: &Dataset, spec: &Spec) -> Result<ResultBundle> {
    if !(spec.level > 0.0 && spec.level < 1.0) {
        return Err(Error::Invalid("The confidence level must be between 0 and 100 percent.".into()));
    }
    let themes: Vec<String> = if spec.themes.is_empty() { ds.variables.iter().map(|v| v.name.clone()).filter(|n| code_id(n).is_some()).collect() } else { spec.themes.clone() };
    if themes.is_empty() {
        return Err(Error::Invalid("This data has no PrismQDA codes (variables named code_<id>_present). Open a PrismQDA case table, or add one to survey data with Data › Merge Files › Add Variables, matching on case_id.".into()));
    }
    for t in &themes {
        ds.variable(t)?;
        if code_id(t).is_none() {
            return Err(Error::Invalid(format!("{t} isn't one of PrismQDA's code variables (code_<id>_present).")));
        }
    }
    let n = ds.n_rows();
    // Case IDs: PrismQDA's case_id when the data have it, otherwise the case's row.
    let ids: Vec<String> = match ds.find("case_id").map(|i| &ds.columns[i]) {
        Some(Column::Numeric(v)) => v.iter().enumerate().map(|(r, x)| x.map_or_else(|| format!("row {}", r + 1), crate::model::format_code)).collect(),
        _ => (1..=n).map(|r| format!("row {r}")).collect(),
    };
    let names: Option<Vec<Option<String>>> = if spec.names {
        match ds.find("case_name").map(|i| &ds.columns[i]) {
            Some(Column::Text(v)) => Some(v.clone()),
            _ => return Err(Error::Invalid("There are no case names to list: the case table was made without them (case_name).".into())),
        }
    } else {
        None
    };
    let outcome = spec.outcome.as_deref().map(|o| Ok::<_, Error>((ds.variable(o)?.display_name().to_string(), numeric(ds, o)?))).transpose()?;
    let group = spec.group.as_deref().map(|g| Ok::<_, Error>((ds.variable(g)?.display_name().to_string(), categories(ds, g)?))).transpose()?;
    let pct = |a: usize, b: usize| if b == 0 { f64::NAN } else { 100.0 * a as f64 / b as f64 };
    // How many documents each case holds (PSTAT-1 revision 1.4, `documents`): empty after a merge for a case that isn't in
    // the PrismQDA project at all, 0 for one that is but has no document yet. A case table from before 1.4 doesn't have it.
    let documents = match ds.find("documents") {
        Some(_) => Some(numeric(ds, "documents")?),
        None => None,
    };
    // Cases whose documents carry none of the data's codes: kept (a case may simply have none of the themes), but counted,
    // since a transcript not yet coded looks the same.
    let all_codes: Vec<Vec<Slot<f64>>> = ds.variables.iter().filter(|v| code_id(&v.name).is_some()).map(|v| numeric(ds, &v.name)).collect::<Result<_>>()?;
    let none_coded = (0..n)
        .filter(|&i| {
            let vals: Vec<f64> = all_codes.iter().filter_map(|c| c[i].value()).collect();
            !vals.is_empty() && vals.iter().all(|&v| v == 0.0)
        })
        .count();
    let mut rows = Vec::new();
    let mut fields: Vec<(String, f64)> = Vec::new();
    let mut by_group: Vec<Vec<(usize, usize)>> = Vec::new();
    let mut with_docs_any = vec![false; n];
    let mut evidence_lines = Vec::new();
    let mut labels = Vec::new();
    for t in &themes {
        let label = ds.variable(t)?.display_name().to_string();
        let present = numeric(ds, t)?;
        let count_name = t.replace("_present", "_count");
        let counts = ds.find(&count_name).map(|_| numeric(ds, &count_name)).transpose()?;
        // Cases holding documents have 0 or 1; the others are empty and left out.
        let docs: Vec<usize> = (0..n).filter(|&i| present[i].value().is_some()).collect();
        for &i in &docs {
            with_docs_any[i] = true;
        }
        let with: Vec<usize> = docs.iter().copied().filter(|&i| present[i].value() == Some(1.0)).collect();
        let excerpts: f64 = counts.as_ref().map_or(f64::NAN, |c| with.iter().filter_map(|&i| c[i].value()).sum());
        let key = format!("theme.{t}");
        fields.push((format!("{key}.n"), with.len() as f64));
        fields.push((format!("{key}.cases"), docs.len() as f64));
        fields.push((format!("{key}.pct"), pct(with.len(), docs.len())));
        fields.push((format!("{key}.excerpts"), excerpts));
        let mut row = vec![text(&label), count(with.len()), num(pct(with.len(), docs.len()), 1), if excerpts.is_finite() { count(excerpts as usize) } else { text("") }];
        if let Some((_, ys)) = &outcome {
            let a: Vec<f64> = with.iter().filter_map(|&i| ys[i].value()).collect();
            let b: Vec<f64> = docs.iter().filter(|&&i| present[i].value() == Some(0.0)).filter_map(|&i| ys[i].value()).collect();
            let mean = |v: &[f64]| if v.is_empty() { f64::NAN } else { v.iter().sum::<f64>() / v.len() as f64 };
            let tt = prismqda_stats::ttest::independent(&a, &b, true, spec.level);
            let (d, lo, hi, p) = tt.as_ref().map_or((mean(&a) - mean(&b), f64::NAN, f64::NAN, f64::NAN), |t| (t.estimate, t.ci.0, t.ci.1, t.p));
            let (tv, df) = tt.as_ref().map_or((f64::NAN, f64::NAN), |t| (t.t, t.df));
            for (f, v) in [("mean_with", mean(&a)), ("mean_without", mean(&b)), ("n_with", a.len() as f64), ("n_without", b.len() as f64), ("diff", d), ("ci_lower", lo), ("ci_upper", hi), ("t", tv), ("df", df), ("p", p)] {
                fields.push((format!("{key}.{f}"), v));
            }
            let show = |v: f64, dec: u8| if v.is_finite() { num(v, dec) } else { text("") };
            row.extend([show(mean(&a), 2), show(mean(&b), 2), show(d, 2), show(lo, 2), show(hi, 2), show(tv, 2), show(df, 2), if p.is_finite() { common::p(p) } else { text("") }]);
        }
        // The evidence: the cases with the theme, by ID (and name when asked for).
        let listed: Vec<String> = with
            .iter()
            .take(EVIDENCE_LISTED)
            .map(|&i| match names.as_ref().and_then(|v| v[i].as_ref()) {
                Some(nm) => format!("{} ({nm})", ids[i]),
                None => ids[i].clone(),
            })
            .collect();
        let more = with.len().saturating_sub(EVIDENCE_LISTED);
        let evidence = if with.is_empty() { "none".to_string() } else { format!("{}{}", listed.join(", "), if more > 0 { format!(" and {more} more") } else { String::new() }) };
        evidence_lines.push(format!("{label}: {evidence}"));
        row.push(text(evidence));
        rows.push(row);
        if let Some((_, (gs, levels))) = &group {
            let mut counts_g = vec![(0usize, 0usize); levels.len()];
            for &i in &docs {
                if let Some(k) = gs[i].value() {
                    counts_g[k].1 += 1;
                    if present[i].value() == Some(1.0) {
                        counts_g[k].0 += 1;
                    }
                }
            }
            by_group.push(counts_g);
        }
        labels.push(label);
    }
    let analyzed = with_docs_any.iter().filter(|x| **x).count();
    let mut tally = Tally::default();
    for i in (0..n).filter(|&i| !with_docs_any[i]) {
        // The code variables are empty for a case with no document. A case table from PSTAT-1 revision 1.4 on says how many
        // documents each case holds, which tells a case outside the project from one not yet transcribed (PS-180, R13).
        tally.add(match documents.as_ref().map(|d| d[i].value()) {
            Some(None) => "not a case in the PrismQDA project (no row of its case table; for example, not interviewed)",
            Some(Some(d)) if d == 0.0 => "a case in the PrismQDA project with no document yet (for example, not yet transcribed)",
            Some(Some(_)) => "no value for the codes",
            None => "no document in the qualitative project yet (not interviewed, or not yet transcribed; this case table, made before PSTAT-1 revision 1.4, doesn't say which)",
        });
    }
    let from = match &spec.source {
        Some(s) => format!(
            "the PrismQDA project \"{}\" (id {}{}{})",
            s.name,
            s.id,
            s.exported.as_ref().map(|e| format!(", case table made {e}")).unwrap_or_default(),
            s.codebook_version.map(|v| format!(", codebook version {v}")).unwrap_or_default()
        ),
        None => "a PrismQDA project this file doesn't name (the case table's part isn't in this project, as after Add Variables)".into(),
    };
    let mut b = common::bundle(
        JOINT_DISPLAY,
        METHOD_VERSION,
        format!("Joint Display: {}{}", if themes.len() == 1 { labels[0].clone() } else { format!("{} themes", themes.len()) }, outcome.as_ref().map(|(l, _)| format!(" and {l}")).unwrap_or_default()),
        serde_json::to_value(spec).expect("a spec always serializes"),
        tally.accounting(n, analyzed),
        format!(
            "Themes from {from}, case by case: a case has a theme when at least one excerpt in its documents is coded with it{}. Percentages are of the cases holding documents.{} The evidence is each theme's cases by case ID{}; the excerpts themselves stay in the PrismQDA project, which a case table never copies, so reading them needs that project. Computed by PrismStatistics.",
            match spec.source.as_ref().and_then(|s| s.sub_codes_counted) {
                Some(true) => ", or with one of its sub-codes",
                Some(false) => " (sub-codes count separately)",
                None => "",
            },
            outcome.as_ref().map(|(l, _)| format!(" {l} is compared between the cases with and without each theme by Welch's t test, with its {}% confidence interval for the difference (with minus without).", crate::apa::plain(100.0 * spec.level))).unwrap_or_default(),
            if names.is_some() { " and name" } else { "" }
        ),
    );
    let mut columns = vec!["Theme".to_string(), "Cases with it".into(), "% of cases".into(), "Excerpts".into()];
    if let Some((l, _)) = &outcome {
        let lv = crate::apa::plain(100.0 * spec.level);
        columns.extend([format!("Mean {l}, with"), "Mean, without".into(), "Difference".into(), format!("{lv}% CI lower"), format!("{lv}% CI upper"), "t".into(), "df (Welch)".into(), "p".into()]);
    }
    columns.push(if names.is_some() { "Evidence: cases (names)".into() } else { "Evidence: cases".into() });
    b.tables.push(Table {
        id: "joint".into(),
        title: "Joint display".into(),
        columns,
        rows,
        footnotes: {
            let mut f = vec![format!("Evidence links are case IDs in {from}; open that project in PrismQDA to read the excerpts. A report stays readable without it: each row gives the theme, how many cases have it, and the numbers.")];
            if none_coded > 0 {
                f.push(format!(
                    "{none_coded} {} documents but none of these codes; {} counted as without every theme. A transcript not yet coded looks the same, so check those cases in PrismQDA.",
                    if none_coded == 1 { "case holds" } else { "cases hold" },
                    if none_coded == 1 { "it is" } else { "they are" }
                ));
            }
            f
        },
    });
    if let Some((gl, (_, levels))) = &group {
        let mut columns = vec![gl.clone(), "Cases".into()];
        columns.extend(labels.iter().map(|l| format!("{l} (%)")));
        let mut grows = Vec::new();
        for (k, lv) in levels.iter().enumerate() {
            let cases = by_group.first().map_or(0, |g| g[k].1);
            let mut row = vec![text(&lv.label), count(cases)];
            for (ti, g) in by_group.iter().enumerate() {
                let v = pct(g[k].0, g[k].1);
                fields.push((format!("group.{}.{}", lv.key(), themes[ti]), v));
                row.push(if v.is_finite() { num(v, 1) } else { text("") });
            }
            grows.push(row);
        }
        b.tables.push(Table { id: "by_group".into(), title: format!("Themes by {gl}"), columns, rows: grows, footnotes: vec!["The percentage of each category's cases (those holding documents) with the theme.".into()] });
    }
    for (k, v) in fields {
        set(&mut b, k, v);
    }
    set_text(&mut b, "evidence", evidence_lines.join("; "));
    // In order, for the paragraph.
    set(&mut b, "k", themes.len() as f64);
    for (i, (t, l)) in themes.iter().zip(&labels).enumerate() {
        set_text(&mut b, format!("theme.{}.name", i + 1), t.clone());
        set_text(&mut b, format!("theme.{}.label", i + 1), l.clone());
    }
    if let Some((l, _)) = &outcome {
        set_text(&mut b, "outcome.label", l.clone());
    }
    set(&mut b, "level", spec.level);
    set(&mut b, "none_coded", none_coded as f64);
    Ok(b)
}
