//! Analyze › Tables › Custom Tables (`tables.custom`): one table per row variable (or one with the row variables nested,
//! each within the one before, to any depth up to six), and one such table for each category of the layer variables
//! (each combination of them, when there are several), with the categories of one or more column variables across, a total row and column, and in each cell the statistics
//! chosen: counts and row, column or table percentages; or, for numeric variables, their N, mean, SD, median, minimum,
//! maximum and sum. Checked against R's `table`, `prop.table` and `tapply` (make_custom_tables_reference.R).
//!
//! Cases are left out block by block: a block (a row variable, or nested pair, against one column variable) uses the
//! cases with valid values on its own variables, and, for a numeric variable, on that variable too. The total column
//! uses every case valid on the row variables, or, with a single column variable, the cases valid on it too, so the
//! total is the sum of the columns and row percentages agree with it (PS-38). Each table's footnote gives its cases.
//! Without column variables, numeric summaries run across the table, one column per statistic.

use serde::{Deserialize, Serialize};

use super::common::{self, *};
use crate::error::{Error, Result};
use crate::model::Dataset;
use crate::result::{Cell, ResultBundle, Table};

pub const CUSTOM_TABLES: &str = "tables.custom";
pub const METHOD_VERSION: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CountStat {
    Count,
    RowPercent,
    ColumnPercent,
    TablePercent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScaleStat {
    N,
    Mean,
    Sd,
    Median,
    Min,
    Max,
    Sum,
}

fn default_counts() -> Vec<CountStat> {
    vec![CountStat::Count]
}

fn default_scale_stats() -> Vec<ScaleStat> {
    vec![ScaleStat::N, ScaleStat::Mean, ScaleStat::Sd]
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spec {
    /// Row variables: each its own table, or, with `nest`, each within the one before.
    #[serde(default)]
    pub rows: Vec<String>,
    #[serde(default)]
    pub nest: bool,
    /// Layer variables: the tables again for each category (combination of categories) of these.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<String>,
    /// Column variables, side by side; none for one column of all cases.
    #[serde(default)]
    pub columns: Vec<String>,
    /// The statistics in each cell of a table of counts.
    #[serde(default = "default_counts")]
    pub counts: Vec<CountStat>,
    /// Numeric variables summarized in the cells instead of counts, each with `stats`.
    #[serde(default)]
    pub scale: Vec<String>,
    #[serde(default = "default_scale_stats")]
    pub stats: Vec<ScaleStat>,
    /// A total row and a total column.
    #[serde(default = "yes")]
    pub totals: bool,
}

fn count_name(s: CountStat) -> &'static str {
    match s {
        CountStat::Count => "Count",
        CountStat::RowPercent => "Row %",
        CountStat::ColumnPercent => "Column %",
        CountStat::TablePercent => "Table %",
    }
}

fn count_key(s: CountStat) -> &'static str {
    match s {
        CountStat::Count => "count",
        CountStat::RowPercent => "row_pct",
        CountStat::ColumnPercent => "col_pct",
        CountStat::TablePercent => "table_pct",
    }
}

fn scale_name(s: ScaleStat) -> &'static str {
    match s {
        ScaleStat::N => "N",
        ScaleStat::Mean => "Mean",
        ScaleStat::Sd => "SD",
        ScaleStat::Median => "Median",
        ScaleStat::Min => "Minimum",
        ScaleStat::Max => "Maximum",
        ScaleStat::Sum => "Sum",
    }
}

fn scale_key(s: ScaleStat) -> &'static str {
    match s {
        ScaleStat::N => "n",
        ScaleStat::Mean => "mean",
        ScaleStat::Sd => "sd",
        ScaleStat::Median => "median",
        ScaleStat::Min => "min",
        ScaleStat::Max => "max",
        ScaleStat::Sum => "sum",
    }
}

/// A statistic of some values: NaN where it isn't defined (an SD of one value, the mean of none).
fn scale_value(s: ScaleStat, v: &[f64]) -> f64 {
    let n = v.len() as f64;
    if v.is_empty() {
        return if s == ScaleStat::N { 0.0 } else if s == ScaleStat::Sum { 0.0 } else { f64::NAN };
    }
    let mean = v.iter().sum::<f64>() / n;
    match s {
        ScaleStat::N => n,
        ScaleStat::Mean => mean,
        ScaleStat::Sd if v.len() < 2 => f64::NAN,
        ScaleStat::Sd => (v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1.0)).sqrt(),
        ScaleStat::Median => {
            let mut s = v.to_vec();
            s.sort_by(f64::total_cmp);
            let m = s.len() / 2;
            if s.len() % 2 == 1 { s[m] } else { (s[m - 1] + s[m]) / 2.0 }
        }
        ScaleStat::Min => v.iter().copied().fold(f64::INFINITY, f64::min),
        ScaleStat::Max => v.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        ScaleStat::Sum => v.iter().sum(),
    }
}

/// A row variable (or nested pair): each case's row, the rows' labels, and their keys for fields.
struct RowBlock {
    title: Vec<String>,
    labels: Vec<Vec<String>>,
    keys: Vec<String>,
    of_case: Vec<Option<usize>>,
}

fn row_block(ds: &Dataset, names: &[String], tally: &mut Tally, mask: &[bool]) -> Result<RowBlock> {
    let mut parts = Vec::new();
    for n in names {
        parts.push((n.clone(), ds.variable(n)?.display_name().to_string(), categories(ds, n)?));
    }
    let n_cases = ds.n_rows();
    // Every combination that occurs, in the order of the outer variable's categories, then the inner one's.
    let mut combos: Vec<Vec<usize>> = Vec::new();
    let mut of_case_combo: Vec<Option<Vec<usize>>> = Vec::with_capacity(n_cases);
    for i in 0..n_cases {
        // A case in another layer isn't in this table at all.
        if !mask[i] {
            of_case_combo.push(None);
            continue;
        }
        let mut c = Vec::new();
        let mut missing = false;
        for (name, _, (slots, _)) in &parts {
            if tally.check(&slots[i], name) {
                missing = true;
                break;
            }
            c.push(slots[i].value().expect("checked"));
        }
        if missing {
            of_case_combo.push(None);
        } else {
            if !combos.contains(&c) {
                combos.push(c.clone());
            }
            of_case_combo.push(Some(c));
        }
    }
    combos.sort();
    let labels = combos.iter().map(|c| c.iter().zip(&parts).map(|(&k, (_, _, (_, levels)))| levels[k].label.clone()).collect()).collect();
    let keys = combos.iter().map(|c| c.iter().zip(&parts).map(|(&k, (name, _, (_, levels)))| format!("{name}={}", levels[k].key())).collect::<Vec<_>>().join("/")).collect();
    let of_case = of_case_combo.into_iter().map(|c| c.map(|c| combos.iter().position(|x| *x == c).expect("listed"))).collect();
    Ok(RowBlock { title: parts.iter().map(|p| p.1.clone()).collect(), labels, keys, of_case })
}

/// A column variable: its label, its categories' labels and keys, and each case's category.
struct ColBlock {
    title: String,
    labels: Vec<String>,
    keys: Vec<String>,
    of_case: Vec<Option<usize>>,
}

fn col_block(ds: &Dataset, name: &str) -> Result<ColBlock> {
    let (slots, levels) = categories(ds, name)?;
    Ok(ColBlock {
        title: ds.variable(name)?.display_name().to_string(),
        labels: levels.iter().map(|l| l.label.clone()).collect(),
        keys: levels.iter().map(|l| format!("{name}={}", l.key())).collect(),
        of_case: slots.iter().map(Slot::value).collect(),
    })
}

pub fn run(ds: &Dataset, spec: &Spec) -> Result<ResultBundle> {
    if spec.rows.is_empty() && spec.scale.is_empty() {
        return Err(Error::Invalid("Choose at least one row variable, or a numeric variable to summarize.".into()));
    }
    if spec.nest && !(2..=6).contains(&spec.rows.len()) {
        return Err(Error::Invalid("Nesting needs two to six row variables: each is shown within each category of the one before.".into()));
    }
    if spec.layers.len() > 3 {
        return Err(Error::Invalid("Use at most three layer variables.".into()));
    }
    if spec.layers.iter().any(|l| spec.rows.contains(l) || spec.columns.contains(l) || spec.scale.contains(l)) {
        return Err(Error::Invalid("A layer variable can't also be a row, column or numeric variable of the table.".into()));
    }
    if spec.scale.is_empty() && spec.counts.is_empty() || !spec.scale.is_empty() && spec.stats.is_empty() {
        return Err(Error::Invalid("Choose at least one statistic for the cells.".into()));
    }
    if spec.rows.iter().chain(&spec.columns).any(|r| spec.scale.contains(r)) {
        return Err(Error::Invalid("A variable can't be both a category and a numeric variable summarized in the cells.".into()));
    }
    let scales: Vec<(String, String, Vec<Slot<f64>>)> = spec.scale.iter().map(|s| Ok((s.clone(), ds.variable(s)?.display_name().to_string(), numeric(ds, s)?))).collect::<Result<_>>()?;
    let cols: Vec<ColBlock> = spec.columns.iter().map(|c| col_block(ds, c)).collect::<Result<_>>()?;
    let row_sets: Vec<Vec<String>> = if spec.rows.is_empty() { vec![Vec::new()] } else if spec.nest { vec![spec.rows.clone()] } else { spec.rows.iter().map(|r| vec![r.clone()]).collect() };
    let all: Vec<String> = spec.rows.iter().chain(&spec.columns).chain(&spec.scale).chain(&spec.layers).cloned().collect();
    let names: Vec<String> = all.iter().map(|n| ds.variable(n).map(|v| v.display_name().to_string())).collect::<Result<_>>()?;
    let n_cases = ds.n_rows();
    let mut overall = Tally::default();
    // A case counts as analyzed when some table uses it.
    let mut used = vec![false; n_cases];
    let mut tables = Vec::new();
    let mut fields: Vec<(String, f64)> = Vec::new();
    // The layers: each combination of the layer variables' categories that occurs, with its cases; or one of every case.
    let layers: Vec<(String, String, Vec<bool>)> = if spec.layers.is_empty() {
        vec![(String::new(), String::new(), vec![true; n_cases])]
    } else {
        let mut lt = Tally::default();
        let lb = row_block(ds, &spec.layers, &mut lt, &vec![true; n_cases])?;
        (0..lb.labels.len())
            .map(|k| {
                let words = lb.title.iter().zip(&lb.labels[k]).map(|(t, l)| format!("{t} = {l}")).collect::<Vec<_>>().join(", ");
                (words, lb.keys[k].clone(), (0..n_cases).map(|i| lb.of_case[i] == Some(k)).collect())
            })
            .collect()
    };
    for (layer_words, layer_key, mask) in &layers {
    for set in &row_sets {
        let mut tally = Tally::default();
        let rb = if set.is_empty() {
            RowBlock { title: Vec::new(), labels: vec![Vec::new()], keys: vec!["all".into()], of_case: mask.iter().map(|m| m.then_some(0)).collect() }
        } else {
            row_block(ds, set, &mut tally, mask)?
        };
        if rb.labels.is_empty() {
            continue;
        }
        // Field keys within a layer start with the layer's key, as an outer row would.
        let in_layer = |k: &str| if layer_key.is_empty() { k.to_string() } else { format!("{layer_key}/{k}") };
        // The data columns: each column variable's categories, then the total (or one column of all cases).
        let mut col_heads: Vec<String> = Vec::new();
        let mut col_keys: Vec<String> = Vec::new();
        let mut col_of: Vec<Box<dyn Fn(usize) -> bool + '_>> = Vec::new();
        let mut col_block_of: Vec<Option<usize>> = Vec::new();
        for (bi, cb) in cols.iter().enumerate() {
            for (k, (l, key)) in cb.labels.iter().zip(&cb.keys).enumerate() {
                col_heads.push(if cols.len() == 1 { l.clone() } else { format!("{}: {l}", cb.title) });
                col_keys.push(key.clone());
                col_of.push(Box::new(move |i: usize| cb.of_case[i] == Some(k)));
                col_block_of.push(Some(bi));
            }
        }
        if spec.totals || cols.is_empty() {
            col_heads.push(if cols.is_empty() { "All cases".into() } else { "Total".into() });
            col_keys.push("total".into());
            col_of.push(Box::new(|_| true));
            col_block_of.push(None);
        }
        // Whether a case is valid for a column's block: its row and that block's column variable.
        // The total column of a single column variable uses its cases too, so it is the sum of the columns.
        let valid_in = |i: usize, block: Option<usize>| {
            rb.of_case[i].is_some()
                && match block {
                    Some(b) => cols[b].of_case[i].is_some(),
                    None => cols.len() != 1 || cols[0].of_case[i].is_some(),
                }
        };
        let nr = rb.labels.len();
        let mut lead: Vec<String> = rb.title.clone();
        if lead.is_empty() {
            lead.push(String::new());
        }
        let mut rows: Vec<Vec<Cell>> = Vec::new();
        let label_cells = |r: Option<usize>, stat: &str| -> Vec<Cell> {
            let mut c: Vec<Cell> = match r {
                Some(r) if !rb.labels[r].is_empty() => rb.labels[r].iter().map(text).collect(),
                Some(_) => vec![text("All cases")],
                None => {
                    let mut t = vec![text("Total")];
                    t.extend((1..lead.len()).map(|_| text("")));
                    t
                }
            };
            c.push(text(stat));
            c
        };
        if scales.is_empty() {
            // counts[r][c]; r == nr is the total row.
            let mut counts = vec![vec![0.0f64; col_of.len()]; nr + 1];
            for i in 0..n_cases {
                for (c, f) in col_of.iter().enumerate() {
                    if valid_in(i, col_block_of[c]) && f(i) {
                        let r = rb.of_case[i].expect("valid");
                        counts[r][c] += 1.0;
                        counts[nr][c] += 1.0;
                        used[i] = true;
                    }
                }
            }
            // A row's total within one column variable's block, and a block's grand total.
            let block_row = |r: usize, b: Option<usize>| (0..col_of.len()).filter(|&c| col_block_of[c] == b).map(|c| counts[r][c]).sum::<f64>();
            for r in 0..=nr {
                for (k, &stat) in spec.counts.iter().enumerate() {
                    let mut row = label_cells((r < nr).then_some(r), count_name(stat));
                    // The category's labels on its first line only, as a printed table has them (PS-38).
                    if k > 0 {
                        row[..lead.len()].iter_mut().for_each(|c| *c = text(""));
                    }
                    for c in 0..col_of.len() {
                        let b = col_block_of[c];
                        let v = match stat {
                            CountStat::Count => counts[r][c],
                            CountStat::RowPercent => 100.0 * counts[r][c] / if b.is_some() { block_row(r, b) } else { counts[r][c] },
                            CountStat::ColumnPercent => 100.0 * counts[r][c] / counts[nr][c],
                            CountStat::TablePercent => 100.0 * counts[r][c] / if b.is_some() { block_row(nr, b) } else { counts[nr][c] },
                        };
                        fields.push((format!("{}.{}.{}", count_key(stat), in_layer(if r < nr { rb.keys[r].as_str() } else { "total" }), col_keys[c]), v));
                        row.push(if stat == CountStat::Count { count(v as usize) } else if v.is_finite() { num(v, 1) } else { text("") });
                    }
                    if r < nr || spec.totals {
                        rows.push(row);
                    }
                }
            }
        } else if cols.is_empty() {
            // No column variables: one line per category, a column per variable and statistic.
            for r in 0..=nr {
                if r == nr && !spec.totals {
                    continue;
                }
                let mut row = label_cells((r < nr).then_some(r), "");
                row.pop();
                for (sname, _, sv) in &scales {
                    let vals: Vec<f64> = (0..n_cases).filter(|&i| valid_in(i, None) && (r == nr || rb.of_case[i] == Some(r))).filter_map(|i| sv[i].value()).collect();
                    for i in (0..n_cases).filter(|&i| valid_in(i, None) && (r == nr || rb.of_case[i] == Some(r)) && sv[i].value().is_some()) {
                        used[i] = true;
                    }
                    for &stat in &spec.stats {
                        let v = scale_value(stat, &vals);
                        fields.push((format!("{sname}.{}.{}.{}", scale_key(stat), in_layer(if r < nr { rb.keys[r].as_str() } else { "total" }), col_keys[0]), v));
                        row.push(if stat == ScaleStat::N { count(v as usize) } else if v.is_finite() { num(v, 2) } else { text("") });
                    }
                }
                rows.push(row);
            }
        } else {
            for r in 0..=nr {
                if r == nr && !spec.totals {
                    continue;
                }
                let mut first_line = true;
                for (sname, slabel, sv) in &scales {
                    let mut vals: Vec<Vec<f64>> = vec![Vec::new(); col_of.len()];
                    for i in 0..n_cases {
                        let Some(x) = sv[i].value() else { continue };
                        for (c, f) in col_of.iter().enumerate() {
                            if valid_in(i, col_block_of[c]) && f(i) && (r == nr || rb.of_case[i] == Some(r)) {
                                vals[c].push(x);
                                used[i] = true;
                            }
                        }
                    }
                    for &stat in &spec.stats {
                        let mut row = label_cells((r < nr).then_some(r), &format!("{slabel}: {}", scale_name(stat)));
                        if !first_line {
                            row[..lead.len()].iter_mut().for_each(|c| *c = text(""));
                        }
                        first_line = false;
                        for c in 0..col_of.len() {
                            let v = scale_value(stat, &vals[c]);
                            fields.push((format!("{sname}.{}.{}.{}", scale_key(stat), in_layer(if r < nr { rb.keys[r].as_str() } else { "total" }), col_keys[c]), v));
                            row.push(if stat == ScaleStat::N { count(v as usize) } else if v.is_finite() { num(v, 2) } else { text("") });
                        }
                        rows.push(row);
                    }
                }
            }
        }
        let mut columns = lead.clone();
        if cols.is_empty() && !scales.is_empty() {
            let one = scales.len() == 1;
            for (_, slabel, _) in &scales {
                for &stat in &spec.stats {
                    columns.push(if one { scale_name(stat).to_string() } else { format!("{slabel}: {}", scale_name(stat)) });
                }
            }
        } else {
            columns.push(String::new());
            columns.extend(col_heads);
        }
        let n_valid = (0..n_cases).filter(|&i| rb.of_case[i].is_some()).count();
        let mut foot = vec![format!("{n_valid} cases have valid values on the row variable{}.", if set.len() == 1 { "" } else { "s" })];
        if cols.len() == 1 {
            foot.push(format!("The columns and the total use the cases valid on {} too.", cols[0].title));
        } else if !cols.is_empty() {
            foot.push("Each column variable's categories use the cases valid on it too; the total column uses every case valid on the rows.".into());
        }
        if cols.is_empty() && scales.len() == 1 {
            foot.push(format!("The statistics are of {}.", scales[0].1));
        }
        if !scales.is_empty() {
            foot.push("Each numeric variable uses the cases with a valid value on it. SD is the sample standard deviation (n − 1).".into());
        }
        if spec.counts.iter().any(|s| *s != CountStat::Count) && scales.is_empty() {
            foot.push("Row and table percentages are within each column variable's own block.".into());
        }
        let title = if set.is_empty() { "All cases".to_string() } else { rb.title.iter().rev().cloned().collect::<Vec<_>>().join(" within ") };
        let title = if layer_words.is_empty() { title } else { format!("{title}: {layer_words}") };
        if !layer_words.is_empty() {
            foot.insert(0, format!("The cases with {layer_words}."));
        }
        tables.push(Table { id: format!("table{}", tables.len() + 1), title, columns, rows, footnotes: foot });
    }
    }
    // A case no table used is counted once, by the first variable it is missing on.
    let mut missing: Vec<(String, Vec<Slot<()>>)> = Vec::new();
    for n in &all {
        let slots: Vec<Slot<()>> = if spec.scale.contains(n) { numeric(ds, n)?.iter().map(unit).collect() } else { categories(ds, n)?.0.iter().map(unit).collect() };
        missing.push((n.clone(), slots));
    }
    for i in (0..n_cases).filter(|&i| !used[i]) {
        for (n, s) in &missing {
            if overall.check(&s[i], n) {
                break;
            }
        }
    }
    let analyzed = used.iter().filter(|u| **u).count();
    let what = if scales.is_empty() { "Counts".to_string() } else { format!("Summaries of {}", apa_series(&scales.iter().map(|s| s.1.clone()).collect::<Vec<_>>())) };
    let by: Vec<String> = spec.rows.iter().chain(&spec.columns).chain(&spec.layers).map(|n| ds.variable(n).map(|v| v.display_name().to_string())).collect::<Result<_>>()?;
    let mut b = common::bundle(
        CUSTOM_TABLES,
        METHOD_VERSION,
        format!("Custom Tables: {what}{}", if by.is_empty() { String::new() } else { format!(" by {}", apa_series(&by)) }),
        serde_json::to_value(spec).expect("a spec always serializes"),
        overall.accounting(n_cases, analyzed),
        format!(
            "Custom tables of {}. Cases with a missing value (empty or a user-missing code) are left out of each table only where that variable is used. Percentages are of the valid cases in the row, column or table; medians as R's median. Computed by PrismStatistics.",
            apa_series(&names)
        ),
    );
    for (k, v) in fields {
        set(&mut b, k, v);
    }
    b.tables = tables;
    Ok(b)
}

/// Whether a slot holds a value, without the value.
fn unit<T>(s: &Slot<T>) -> Slot<()> {
    match s {
        Slot::Valid(_) => Slot::Valid(()),
        Slot::Empty => Slot::Empty,
        Slot::UserMissing => Slot::UserMissing,
    }
}

fn apa_series(items: &[String]) -> String {
    crate::apa::series(items)
}
