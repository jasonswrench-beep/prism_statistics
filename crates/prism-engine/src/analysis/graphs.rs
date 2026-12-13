//! Graphs › Chart Builder (`graph.*`): histograms, density curves, box plots, dot plots, bar charts, line charts of
//! means, scatterplots, correlation heatmaps and normal Q-Q plots, each drawn as an APA-style figure with the numbers
//! behind it in a table beside it, so the chart can be checked and read without sight. The numbers come from
//! `prismqda_stats::charts` (bins as R's `hist`, boxes as `boxplot.stats` with type 7 quartiles, points as `qqnorm` and
//! `qqline`), from [`density`] (as R's `density` with its defaults) and from Pearson correlations as R's `cor` with
//! pairwise-complete cases. Cases are left out per variable (or per pair) and counted.
//!
//! With `kind: "auto"` the chart is suggested from the variables chosen, and the method note says why ([`suggest`]).
//! Every chart records its roles, error bars, titles and the cases it left out in its settings.

use serde::{Deserialize, Serialize};

use super::common::{self, *};
use crate::apa;
use crate::chart::{self, BoxDraw, Chart};
use crate::error::{Error, Result};
use crate::model::Dataset;
use crate::result::{Cell, ResultBundle, Table};

/// 2: the scatterplot lists its points; bars of means can show standard errors or standard deviations.
/// 3: a histogram of whole numbers over a short range draws one bar for each value.
/// 4: error bars of a 0/1 variable's mean are Wilson score intervals.
pub const METHOD_VERSION: u32 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Suggested from the variables ([`suggest`]).
    Auto,
    Histogram,
    Density,
    Boxplot,
    Strip,
    Bar,
    Line,
    Scatter,
    Heatmap,
    Qq,
}

/// What the error bars of a bar or line chart of means show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ErrorBars {
    /// A t-based confidence interval of the mean, at `level`.
    #[default]
    Ci,
    /// One standard error either side of the mean.
    Se,
    /// One standard deviation either side.
    Sd,
    None,
}

fn ninety_five() -> f64 {
    0.95
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BarStat {
    #[default]
    Count,
    Percent,
    /// The mean of `mean_of` in each category, with a 95% confidence interval.
    Mean,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spec {
    pub kind: Kind,
    /// Histogram, Q-Q: one chart each. Box plot: one box each, or one chart each when grouped. Bar: the categories.
    #[serde(default)]
    pub variables: Vec<String>,
    /// Scatterplot axes.
    #[serde(default)]
    pub x: Option<String>,
    #[serde(default)]
    pub y: Option<String>,
    /// Box plot: one box per category of this variable.
    #[serde(default)]
    pub group: Option<String>,
    /// Histogram: draw the normal curve with the same mean and SD.
    #[serde(default)]
    pub normal: bool,
    /// Scatterplot: draw the least-squares line.
    #[serde(default)]
    pub line: bool,
    #[serde(default)]
    pub bar_stat: BarStat,
    /// Bar chart of means: the numeric variable.
    #[serde(default)]
    pub mean_of: Option<String>,
    /// Bar and line charts of means: what the error bars show, and the confidence level for intervals.
    #[serde(default)]
    pub error: ErrorBars,
    #[serde(default = "ninety_five")]
    pub level: f64,
    /// The figure's title and the axis titles, in place of the ones made from the variable labels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y_label: Option<String>,
    /// Category order, colors, font, size, legend and annotations (CHART-02).
    #[serde(default, skip_serializing_if = "crate::chart_look::Appearance::is_default")]
    pub appearance: crate::chart_look::Appearance,
    /// Box plots: a logarithmic vertical axis, so one extreme value doesn't flatten every box (PS-64).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub log_scale: bool,
    /// Scatterplots: a logarithmic horizontal axis (PS-79); `log_scale` then sets the vertical one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub log_x: bool,
}

/// A box plot's chart, on the log axis when asked; every drawn value must then be above zero.
fn box_svg(spec: &Spec, boxes: &[chart::BoxDraw], xlabel: &str, ylabel: &str, alt: &str, kind: Option<crate::dates::DateKind>) -> Result<String> {
    if !spec.log_scale {
        return Ok(chart::boxplot(boxes, xlabel, ylabel, alt, kind));
    }
    if kind.is_some() {
        return Err(Error::Invalid("Dates and times can't go on a logarithmic axis.".into()));
    }
    if boxes.iter().any(|b| b.lower_whisker <= 0.0 || b.outliers.iter().any(|o| *o <= 0.0)) {
        return Err(Error::Invalid("A logarithmic axis needs every value above zero; turn off the log scale or select the cases above zero.".into()));
    }
    Ok(chart::boxplot_log(boxes, xlabel, &format!("{ylabel} (log scale)"), alt))
}

/// Titles: the one asked for, when it isn't blank, or the one made from the labels.
fn own(asked: &Option<String>, made: &str) -> String {
    asked.as_deref().map(str::trim).filter(|t| !t.is_empty()).map_or_else(|| made.to_string(), str::to_string)
}

fn method_id(k: Kind) -> &'static str {
    match k {
        Kind::Auto => "graph.auto",
        Kind::Histogram => "graph.histogram",
        Kind::Density => "graph.density",
        Kind::Boxplot => "graph.boxplot",
        Kind::Strip => "graph.strip",
        Kind::Bar => "graph.bar",
        Kind::Line => "graph.line",
        Kind::Scatter => "graph.scatter",
        Kind::Heatmap => "graph.heatmap",
        Kind::Qq => "graph.qq",
    }
}

fn label(ds: &Dataset, name: &str) -> Result<String> {
    Ok(ds.variable(name)?.display_name().to_string())
}

/// The valid values of a numeric variable, with the reasons the others were left out.
fn values(ds: &Dataset, name: &str) -> Result<(Vec<f64>, Tally, usize)> {
    let cells = numeric(ds, name)?;
    let mut tally = Tally::default();
    let v: Vec<f64> = cells.iter().filter(|c| !tally.check(*c, name)).map(|c| c.value().expect("checked")).collect();
    Ok((v, tally, cells.len()))
}

fn result(spec: &Spec, title: String, cases: crate::result::CaseAccounting, note: String) -> ResultBundle {
    common::bundle(method_id(spec.kind), METHOD_VERSION, title, serde_json::to_value(spec).expect("a spec always serializes"), cases, format!("{note} Drawn by PrismStatistics."))
}

/// A chart with the appearance asked for (CHART-02) applied; `categories` are the names of the marks it colors.
fn chart(spec: &Spec, categories: &[String], id: &str, title: &str, alt: String, svg: String) -> Chart {
    // A title the user typed is part of what the chart says (PS-24).
    let alt = match spec.title.as_deref().map(str::trim) {
        Some(t) if !t.is_empty() => format!("{t}. {alt}"),
        _ => alt,
    };
    if spec.appearance.is_default() {
        return Chart { id: id.into(), title: title.into(), alt, svg };
    }
    let (svg, said) = crate::chart_look::apply(&svg, &spec.appearance, categories);
    let alt = if said.is_empty() { alt } else { format!("{alt} {said}") };
    Chart { id: id.into(), title: title.into(), alt, svg }
}

/// The categories in the order the appearance asks (its labels first, in its order; the rest as they were).
fn ordered(spec: &Spec, (slots, levels): (Vec<Slot<usize>>, Vec<Level>)) -> (Vec<Slot<usize>>, Vec<Level>) {
    let order = &spec.appearance.order;
    if order.is_empty() {
        return (slots, levels);
    }
    let mut idx: Vec<usize> = (0..levels.len()).collect();
    let rank = |i: usize| order.iter().position(|o| o.trim() == levels[i].label.trim() || levels[i].code.is_some_and(|c| o.trim().parse::<f64>() == Ok(c))).unwrap_or(usize::MAX);
    idx.sort_by_key(|&i| (rank(i), i));
    let mut new_of = vec![0usize; levels.len()];
    for (new, &old) in idx.iter().enumerate() {
        new_of[old] = new;
    }
    let levels2 = idx.iter().map(|&i| levels[i].clone()).collect();
    let slots2 = slots.into_iter().map(|s| match s { Slot::Valid(i) => Slot::Valid(new_of[i]), other => other }).collect();
    (slots2, levels2)
}

/// How a variable can be drawn: as numbers, as dates, or as categories (text, or numbers measured as nominal or
/// ordinal).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Number,
    Date,
    Category,
}

fn role(ds: &Dataset, name: &str) -> Result<Role> {
    let i = ds.find(name).ok_or_else(|| Error::UnknownVariable(name.to_string()))?;
    let v = &ds.variables[i];
    Ok(match (&ds.columns[i], v.date, v.measure) {
        (crate::model::Column::Text(_), _, _) => Role::Category,
        (_, Some(_), _) => Role::Date,
        (_, None, crate::model::Measure::Scale) => Role::Number,
        _ => Role::Category,
    })
}

/// The chart suggested for the variables chosen (and the optional group), with the reason in words:
///
/// - one category: a bar chart of counts; a category and a number: a box plot of the number by the category;
/// - one number: a histogram; with a group: a box plot by the group;
/// - two numbers: a scatterplot of the second against the first; three or more: a correlation heatmap;
/// - a date and a number: a line chart of the number's mean at each date.
pub fn suggest(ds: &Dataset, spec: &Spec) -> Result<(Spec, String)> {
    let mut s = spec.clone();
    let roles: Vec<(String, Role)> = spec.variables.iter().map(|v| Ok((v.clone(), role(ds, v)?))).collect::<Result<_>>()?;
    let named = |r: Role| roles.iter().filter(|(_, x)| *x == r).map(|(n, _)| n.clone()).collect::<Vec<_>>();
    let (nums, dates, cats) = (named(Role::Number), named(Role::Date), named(Role::Category));
    let shown = |n: &str| ds.variable(n).map(|v| v.display_name().to_string()).unwrap_or_else(|_| n.to_string());
    let why;
    match (nums.len(), dates.len(), cats.len(), &spec.group) {
        (0, 0, 1, None) => {
            s.kind = Kind::Bar;
            s.variables = cats.clone();
            why = format!("{} holds categories, so a bar chart shows how many cases fall in each.", shown(&cats[0]));
        }
        (1, 0, 1, None) => {
            s.kind = Kind::Boxplot;
            s.variables = nums.clone();
            s.group = Some(cats[0].clone());
            why = format!("{} is a number and {} holds categories, so a box plot compares the numbers across the categories.", shown(&nums[0]), shown(&cats[0]));
        }
        (1, 0, 0, None) => {
            s.kind = Kind::Histogram;
            why = format!("{} is a single numeric variable, so a histogram shows the shape of its distribution.", shown(&nums[0]));
        }
        (n, 0, 0, Some(g)) if n >= 1 => {
            s.kind = Kind::Boxplot;
            why = format!("A numeric variable with a grouping variable ({}), so a box plot compares the groups.", shown(g));
        }
        (2, 0, 0, None) => {
            s.kind = Kind::Scatter;
            s.x = Some(nums[0].clone());
            s.y = Some(nums[1].clone());
            why = format!("Two numeric variables, so a scatterplot shows how {} goes with {} (the first chosen across, the second up).", shown(&nums[1]), shown(&nums[0]));
        }
        (n, 0, 0, None) if n >= 3 => {
            s.kind = Kind::Heatmap;
            why = format!("{n} numeric variables, so a correlation heatmap shows every pair at once.");
        }
        (1, 1, 0, None) => {
            s.kind = Kind::Line;
            s.x = Some(dates[0].clone());
            s.y = Some(nums[0].clone());
            why = format!("{} is a date and {} a number, so a line chart follows the mean of {} over time.", shown(&dates[0]), shown(&nums[0]), shown(&nums[0]));
        }
        (0, 1, 0, None) => {
            s.kind = Kind::Histogram;
            why = format!("{} is a single date variable, so a histogram shows when the cases fall.", shown(&dates[0]));
        }
        _ => {
            return Err(Error::Invalid(
                "No chart is suggested for this mix of variables. Choose one variable (a histogram or bar chart), a number and a category (a box plot), two numbers (a scatterplot), three or more numbers (a correlation heatmap), or a date and a number (a line chart), or choose the kind of chart yourself.".into(),
            ))
        }
    }
    Ok((s, format!("Suggested from the variables: {why}")))
}

/// The variables in the order the builder takes them, for a kind that names its roles: the first two are the
/// horizontal and vertical axes of a scatterplot or line chart, and a bar chart's second is the variable averaged.
fn roles_from_variables(spec: &Spec) -> Spec {
    let mut s = spec.clone();
    let v = &spec.variables;
    match spec.kind {
        Kind::Scatter | Kind::Line if s.x.is_none() && s.y.is_none() && v.len() == 2 => {
            s.x = Some(v[0].clone());
            s.y = Some(v[1].clone());
        }
        Kind::Bar if s.mean_of.is_none() && v.len() == 2 => {
            s.variables = vec![v[0].clone()];
            s.mean_of = Some(v[1].clone());
            s.bar_stat = BarStat::Mean;
        }
        _ => {}
    }
    s
}

pub fn run(ds: &Dataset, spec: &Spec) -> Result<Vec<ResultBundle>> {
    let (resolved, why) = if spec.kind == Kind::Auto { let (s, w) = suggest(ds, spec)?; (s, Some(w)) } else { (roles_from_variables(spec), None) };
    crate::chart_look::check(&resolved.appearance).map_err(Error::Invalid)?;
    if !(resolved.level > 0.0 && resolved.level < 1.0) {
        return Err(Error::Invalid("The confidence level must be between 0 and 100 percent.".into()));
    }
    let spec = &resolved;
    let each = |f: fn(&Dataset, &Spec, &str) -> Result<ResultBundle>| -> Result<Vec<ResultBundle>> {
        if spec.variables.is_empty() {
            return Err(Error::Invalid("Choose at least one variable.".into()));
        }
        spec.variables.iter().map(|v| f(ds, spec, v)).collect()
    };
    let mut out = match spec.kind {
        Kind::Auto => unreachable!("resolved above"),
        Kind::Histogram => each(histogram)?,
        Kind::Density => each(density_chart)?,
        Kind::Qq => each(qq)?,
        Kind::Boxplot => boxplot(ds, spec)?,
        Kind::Strip => strip(ds, spec)?,
        Kind::Bar => vec![bar(ds, spec)?],
        Kind::Line => vec![line(ds, spec)?],
        Kind::Scatter => vec![scatter(ds, spec)?],
        Kind::Heatmap => vec![heatmap(ds, spec)?],
    };
    if let Some(w) = why {
        for b in &mut out {
            b.method_note = format!("{w} {}", b.method_note);
        }
    }
    Ok(out)
}

/// The error bars (lower, upper) of a mean, and their name for notes, table columns and alternative text.
fn error_bars(v: &[f64], spec: &Spec) -> (f64, Option<(f64, f64)>) {
    let d = prismqda_stats::describe::descriptives(v, spec.level);
    let mean = d.mean.unwrap_or(f64::NAN);
    let se = d.sd.map(|s| s / (v.len() as f64).sqrt());
    // A 0/1 variable's mean is a proportion: its interval is Wilson's score interval, which stays within 0 and 1 (a
    // t interval can pass them).
    let binary = !v.is_empty() && v.iter().all(|x| *x == 0.0 || *x == 1.0);
    let bars = match spec.error {
        ErrorBars::Ci if binary => {
            let n = v.len() as f64;
            let z = prismqda_stats::dist::norm_quantile(1.0 - (1.0 - spec.level) / 2.0);
            let (z2, p) = (z * z, mean);
            let centre = (p + z2 / (2.0 * n)) / (1.0 + z2 / n);
            let half = z / (1.0 + z2 / n) * (p * (1.0 - p) / n + z2 / (4.0 * n * n)).sqrt();
            Some(((centre - half).max(0.0), (centre + half).min(1.0)))
        }
        ErrorBars::Ci => d.ci_mean,
        ErrorBars::Se => se.map(|e| (mean - e, mean + e)),
        ErrorBars::Sd => d.sd.map(|s| (mean - s, mean + s)),
        ErrorBars::None => None,
    };
    (mean, bars)
}

fn error_words(spec: &Spec) -> (String, String) {
    let pct = apa::plain(100.0 * spec.level);
    match spec.error {
        ErrorBars::Ci => (format!("{pct}% confidence intervals of the mean (t-based; for a variable coded only 0 and 1, Wilson score intervals of the proportion, which stay within 0 and 1)"), format!("{pct}% CI")),
        ErrorBars::Se => ("one standard error either side of the mean".into(), "±1 SE".into()),
        ErrorBars::Sd => ("one standard deviation either side of the mean".into(), "±1 SD".into()),
        ErrorBars::None => (String::new(), String::new()),
    }
}

fn histogram(ds: &Dataset, spec: &Spec, name: &str) -> Result<ResultBundle> {
    let l = label(ds, name)?;
    let (v, tally, total) = values(ds, name)?;
    let var = ds.variable(name)?;
    // Whole numbers over a short range (a 0 to 10 rating, a count of children): one bar for each value, centred on it,
    // since bins of Sturges' rule would put two values in one bar and label the bars by edges between values.
    let whole = var.date.is_none() && !v.is_empty() && v.iter().all(|x| x.fract() == 0.0) && {
        let (lo, hi) = (v.iter().copied().fold(f64::INFINITY, f64::min), v.iter().copied().fold(f64::NEG_INFINITY, f64::max));
        hi - lo <= 30.0
    };
    let how = if whole { "One bar for each whole number from the lowest value to the highest, centred on it." } else { "Bins of equal width at round numbers (Sturges' rule), each holding the values above its lower edge up to its upper edge, as R's hist does." };
    let mut b = result(spec, format!("Histogram: {l}"), tally.accounting(total, v.len()), format!("{how}{}", if spec.normal { " The curve is the normal distribution with the same mean and SD, scaled to the counts." } else { "" }));
    let bins: Vec<prismqda_stats::charts::Bin> = if whole {
        let lo = v.iter().copied().fold(f64::INFINITY, f64::min) as i64;
        let hi = v.iter().copied().fold(f64::NEG_INFINITY, f64::max) as i64;
        (lo..=hi).map(|k| prismqda_stats::charts::Bin { lo: k as f64 - 0.5, hi: k as f64 + 0.5, count: v.iter().filter(|x| **x == k as f64).count() }).collect()
    } else {
        prismqda_stats::charts::histogram(&v)
    };
    if bins.is_empty() {
        fail(&mut b, format!("{l} has no valid values to draw."));
        return Ok(b);
    }
    let d = prismqda_stats::describe::descriptives(&v, 0.95);
    let normal = if spec.normal { d.mean.zip(d.sd).filter(|(_, s)| *s > 0.0).map(|(m, s)| (m, s, v.len())) } else { None };
    let raw: Vec<(f64, f64, usize)> = bins.iter().map(|x| (x.lo, x.hi, x.count)).collect();
    let show = |x: f64| var.date.map_or_else(|| apa::plain(x), |k| crate::dates::format(k, x));
    let edge = |x: f64| var.date.map_or_else(|| num(x, 2), |k| text(crate::dates::format(k, x)));
    let alt = format!("Histogram of {l} for {} cases, with bars from {} to {}{}. The tallest bar holds {} cases.", v.len(), show(raw[0].0), show(raw[raw.len() - 1].1), if normal.is_some() { " and a normal curve" } else { "" }, raw.iter().map(|r| r.2).max().unwrap_or(0));
    b.charts.push(chart(spec, &[], "histogram", &own(&spec.title, &format!("Distribution of {l}")), alt.clone(), chart::histogram_titled(&raw, normal, &own(&spec.x_label, &l), &own(&spec.y_label, "Frequency"), &alt, var.date)));
    let (columns, rows): (Vec<String>, Vec<Vec<Cell>>) = if whole {
        (vec!["Value".into(), "Count".into()], bins.iter().map(|x| vec![text(apa::plain(x.lo + 0.5)), count(x.count)]).collect())
    } else {
        (vec!["Lower edge".into(), "Upper edge".into(), "Count".into()], bins.iter().map(|x| vec![edge(x.lo), edge(x.hi), count(x.count)]).collect())
    };
    b.tables.push(Table { id: "bins".into(), title: "Bins".into(), columns, rows, footnotes: vec![format!("N = {}, M = {}, SD = {}{}.", v.len(), var.date.map_or_else(|| apa::num(d.mean.unwrap_or(f64::NAN), 2), |k| crate::dates::format(k, d.mean.unwrap_or(f64::NAN))), apa::num(d.sd.unwrap_or(f64::NAN), 2), var.date.map_or(String::new(), |k| format!(" {}", k.unit())))] });
    Ok(b)
}

fn qq(ds: &Dataset, spec: &Spec, name: &str) -> Result<ResultBundle> {
    let l = label(ds, name)?;
    let (v, tally, total) = values(ds, name)?;
    let mut b = result(spec, format!("Normal Q-Q Plot: {l}"), tally.accounting(total, v.len()), "Each value against where it would fall if the values were normal (R's qqnorm positions), with the line through the quartiles (qqline). Points close to the line suggest a roughly normal shape.".into());
    let Some((pts, line)) = prismqda_stats::charts::normal_qq(&v) else {
        fail(&mut b, format!("A Q-Q plot needs at least three values; {l} has {}.", v.len()));
        return Ok(b);
    };
    let points: Vec<(f64, f64)> = pts.iter().map(|p| (p.theoretical, p.sample)).collect();
    let alt = format!("Normal Q-Q plot of {l} for {} cases: observed values against normal quantiles, with the reference line through the quartiles.", v.len());
    b.charts.push(chart(spec, &[], "qq", &own(&spec.title, &format!("Normal Q-Q plot of {l}")), alt.clone(), chart::scatter(&points, Some((line.intercept, line.slope)), &own(&spec.x_label, "Normal quantile"), &own(&spec.y_label, &l), &alt)));
    b.tables.push(Table { id: "line".into(), title: "Reference line".into(), columns: vec!["N".into(), "Intercept".into(), "Slope".into()], rows: vec![vec![count(v.len()), num(line.intercept, 3), num(line.slope, 3)]], footnotes: vec!["The intercept and slope estimate the mean and SD when the values are normal.".into()] });
    Ok(b)
}

fn box_draw(label: String, v: &[f64]) -> Option<(BoxDraw, prismqda_stats::charts::BoxStats)> {
    let s = prismqda_stats::charts::box_stats(v)?;
    Some((BoxDraw { label, lower_whisker: s.lower_whisker, q1: s.q1, median: s.median, q3: s.q3, upper_whisker: s.upper_whisker, outliers: s.outliers.clone() }, s))
}

fn box_table(rows: &[(String, prismqda_stats::charts::BoxStats)], first: &str, kind: Option<crate::dates::DateKind>) -> Table {
    let at = |x: f64| kind.map_or_else(|| num(x, 2), |k| text(crate::dates::format(k, x)));
    let word = |x: f64| kind.map_or_else(|| apa::num(x, 2), |k| crate::dates::format(k, x));
    Table {
        id: "boxes".into(),
        title: "Box plot values".into(),
        columns: vec![first.into(), "N".into(), "Lower whisker".into(), "Q1".into(), "Median".into(), "Q3".into(), "Upper whisker".into(), "Outliers".into()],
        rows: rows.iter().map(|(l, s)| vec![text(l), count(s.n), at(s.lower_whisker), at(s.q1), at(s.median), at(s.q3), at(s.upper_whisker), text(if s.outliers.is_empty() { "none".to_string() } else { s.outliers.iter().map(|o| word(*o)).collect::<Vec<_>>().join(", ") })]).collect(),
        footnotes: vec!["Quartiles by R's default (type 7). Whiskers reach the most extreme values within 1.5 interquartile ranges of the box; values beyond are drawn as circles.".into()],
    }
}

fn boxplot(ds: &Dataset, spec: &Spec) -> Result<Vec<ResultBundle>> {
    if spec.variables.is_empty() {
        return Err(Error::Invalid("Choose at least one variable.".into()));
    }
    let note = "Boxes from the first to the third quartile with the median as a line.";
    let Some(g) = &spec.group else {
        // One chart with a box per variable, each with its own valid values.
        let mut boxes = Vec::new();
        let mut rows = Vec::new();
        let mut tally = Tally::default();
        let mut total = 0;
        let mut analyzed = 0;
        for name in &spec.variables {
            let l = label(ds, name)?;
            let (v, t, n) = values(ds, name)?;
            total = total.max(n);
            analyzed = analyzed.max(v.len());
            for e in t.accounting(0, 0).excluded {
                for _ in 0..e.count {
                    tally.add(e.reason.clone());
                }
            }
            if let Some((d, s)) = box_draw(l.clone(), &v) {
                boxes.push(d);
                rows.push((l, s));
            }
        }
        let labels: Vec<String> = spec.variables.iter().map(|n| label(ds, n)).collect::<Result<_>>()?;
        // One axis for every box, so a date axis only when every variable is the same kind of date.
        let first = ds.variable(&spec.variables[0])?.date;
        if spec.variables.iter().any(|n| ds.variable(n).map(|v| v.date != first).unwrap_or(false)) {
            return Err(Error::Invalid("These variables can't share one axis: they are different kinds of dates, or only some are dates.".into()));
        }
        let mut b = result(spec, format!("Box Plot: {}", labels.join(", ")), tally.accounting(total * spec.variables.len(), analyzed), format!("{note} Each variable uses its own valid values."));
        if boxes.is_empty() {
            fail(&mut b, "None of the variables has values to draw.");
            return Ok(vec![b]);
        }
        let alt = format!("Box plots of {}.", apa::series(&labels));
        b.charts.push(chart(spec, &labels, "boxplot", &own(&spec.title, &format!("Box plots of {}", apa::series(&labels))), alt.clone(), box_svg(spec, &boxes, &own(&spec.x_label, ""), &own(&spec.y_label, if labels.len() == 1 { &labels[0] } else { "Value" }), &alt, first)?));
        b.tables.push(box_table(&rows, "Variable", first));
        return Ok(vec![b]);
    };
    let gl = label(ds, g)?;
    let (gs, levels) = ordered(spec, categories(ds, g)?);
    spec.variables
        .iter()
        .map(|name| {
            let l = label(ds, name)?;
            let ys = numeric(ds, name)?;
            let mut tally = Tally::default();
            let mut groups: Vec<Vec<f64>> = vec![Vec::new(); levels.len()];
            for (gc, y) in gs.iter().zip(&ys) {
                if tally.check(gc, g) || tally.check(y, name) {
                    continue;
                }
                groups[gc.value().expect("checked")].push(y.value().expect("checked"));
            }
            let analyzed = groups.iter().map(Vec::len).sum();
            let mut b = result(spec, format!("Box Plot: {l} by {gl}"), tally.accounting(ys.len(), analyzed), format!("{note} One box for each category of {gl} with data."));
            let mut boxes = Vec::new();
            let mut rows = Vec::new();
            for (lv, v) in levels.iter().zip(&groups) {
                if let Some((d, s)) = box_draw(lv.label.clone(), v) {
                    boxes.push(d);
                    rows.push((lv.label.clone(), s));
                }
            }
            if boxes.is_empty() {
                fail(&mut b, format!("No category of {gl} has values of {l} to draw."));
                return Ok(b);
            }
            let kind = ds.variable(name)?.date;
            let alt = format!("Box plots of {l} for each category of {gl}: {}.", rows.iter().map(|(n, s)| format!("{n}, median {}", kind.map_or_else(|| apa::num(s.median, 2), |k| crate::dates::format(k, s.median)))).collect::<Vec<_>>().join("; "));
            b.charts.push(chart(spec, &boxes.iter().map(|x| x.label.clone()).collect::<Vec<_>>(), "boxplot", &own(&spec.title, &format!("{l} by {gl}")), alt.clone(), box_svg(spec, &boxes, &own(&spec.x_label, &gl), &own(&spec.y_label, &l), &alt, kind)?));
            b.tables.push(box_table(&rows, &gl, kind));
            Ok(b)
        })
        .collect()
}

fn bar(ds: &Dataset, spec: &Spec) -> Result<ResultBundle> {
    let name = spec.variables.first().ok_or(Error::Invalid("Choose the variable whose categories make the bars.".into()))?;
    let l = label(ds, name)?;
    let (cs, levels) = ordered(spec, categories(ds, name)?);
    if let Some(g) = spec.group.as_ref().filter(|g| !g.is_empty()) {
        return clustered_bar(ds, spec, name, &l, &cs, &levels, g);
    }
    if spec.bar_stat == BarStat::Mean {
        let m = spec.mean_of.as_ref().ok_or(Error::Invalid("Choose the numeric variable to average.".into()))?;
        let ml = label(ds, m)?;
        let ys = numeric(ds, m)?;
        let mut tally = Tally::default();
        let mut groups: Vec<Vec<f64>> = vec![Vec::new(); levels.len()];
        for (c, y) in cs.iter().zip(&ys) {
            if tally.check(c, name) || tally.check(y, m) {
                continue;
            }
            groups[c.value().expect("checked")].push(y.value().expect("checked"));
        }
        let analyzed = groups.iter().map(Vec::len).sum();
        let (long, short) = error_words(spec);
        let mut b = result(spec, format!("Bar Chart: mean {ml} by {l}"), tally.accounting(ys.len(), analyzed), if spec.error == ErrorBars::None { "Each bar is the mean.".into() } else { format!("Each bar is the mean; the error bars are {long}.") });
        let (cats, errs, rows) = mean_rows(&levels, &groups, spec);
        if cats.is_empty() {
            fail(&mut b, format!("No category of {l} has values of {ml}."));
            return Ok(b);
        }
        let alt = format!("Bar chart of the mean {ml} for each category of {l}{}: {}.", if spec.error == ErrorBars::None { String::new() } else { format!(", with error bars of {long}") }, cats.iter().map(|(n, v)| format!("{n} {}", apa::num(*v, 2))).collect::<Vec<_>>().join(", "));
        let bars = (spec.error != ErrorBars::None).then_some(errs.as_slice());
        b.charts.push(chart(spec, &cats.iter().map(|c| c.0.clone()).collect::<Vec<_>>(), "bar", &own(&spec.title, &format!("Mean {ml} by {l}")), alt.clone(), chart::bars(&cats, bars, &own(&spec.x_label, &l), &own(&spec.y_label, &format!("Mean {ml}")), &alt)));
        b.tables.push(means_table(&l, rows, spec, &short));
        return Ok(b);
    }
    let mut tally = Tally::default();
    let mut counts = vec![0usize; levels.len()];
    for c in &cs {
        if !tally.check(c, name) {
            counts[c.value().expect("checked")] += 1;
        }
    }
    let n: usize = counts.iter().sum();
    let mut b = result(spec, format!("Bar Chart: {l}"), tally.accounting(cs.len(), n), format!("Each bar is the {} of valid cases in the category.", if spec.bar_stat == BarStat::Percent { "percentage" } else { "number" }));
    if n == 0 {
        fail(&mut b, format!("{l} has no valid values to draw."));
        return Ok(b);
    }
    let pct = spec.bar_stat == BarStat::Percent;
    let cats: Vec<(String, f64)> = levels.iter().zip(&counts).map(|(lv, c)| (lv.label.clone(), if pct { 100.0 * *c as f64 / n as f64 } else { *c as f64 })).collect();
    let alt = format!("Bar chart of {l} ({} of {n} cases): {}.", if pct { "percentages" } else { "counts" }, cats.iter().map(|(name, v)| format!("{name} {}", if pct { format!("{}%", apa::num(*v, 1)) } else { apa::plain(*v) })).collect::<Vec<_>>().join(", "));
    b.charts.push(chart(spec, &cats.iter().map(|c| c.0.clone()).collect::<Vec<_>>(), "bar", &own(&spec.title, &l), alt.clone(), chart::bars(&cats, None, &own(&spec.x_label, &l), &own(&spec.y_label, if pct { "Percent" } else { "Frequency" }), &alt)));
    b.tables.push(Table { id: "counts".into(), title: if pct { "Counts and percentages".into() } else { "Counts".into() }, columns: vec![l, "Count".into(), "Percent".into()], rows: levels.iter().zip(&counts).map(|(lv, c)| vec![text(&lv.label), count(*c), num(100.0 * *c as f64 / n as f64, 1)]).collect(), footnotes: Vec::new() });
    Ok(b)
}

/// Clustered bars (PS-132): a cluster for each category of the axis variable, a bar in it for each category of the
/// cluster variable, showing counts, percentages within the axis category, or means of a third variable.
fn clustered_bar(ds: &Dataset, spec: &Spec, name: &str, l: &str, cs: &[Slot<usize>], levels: &[Level], g: &str) -> Result<ResultBundle> {
    if g == name {
        return Err(Error::Invalid("Choose a different variable for the clusters than for the category axis.".into()));
    }
    let gl = label(ds, g)?;
    let (gs, glevels) = categories(ds, g)?;
    let means = spec.bar_stat == BarStat::Mean;
    let m = if means { Some(spec.mean_of.as_ref().ok_or(Error::Invalid("Choose the numeric variable to average.".into()))?) } else { None };
    let ys = m.map(|m| numeric(ds, m)).transpose()?;
    let mut tally = Tally::default();
    let (a, k) = (levels.len(), glevels.len());
    let mut cells: Vec<Vec<Vec<f64>>> = vec![vec![Vec::new(); k]; a];
    for r in 0..cs.len() {
        if tally.check(&cs[r], name) || tally.check(&gs[r], g) {
            continue;
        }
        let y = match (&ys, m) {
            (Some(ys), Some(m)) => {
                if tally.check(&ys[r], m) {
                    continue;
                }
                ys[r].value().expect("checked")
            }
            _ => 1.0,
        };
        cells[cs[r].value().expect("checked")][gs[r].value().expect("checked")].push(y);
    }
    let analyzed: usize = cells.iter().flatten().map(Vec::len).sum();
    let pct = spec.bar_stat == BarStat::Percent;
    let ml = m.map(|m| label(ds, m)).transpose()?;
    let (what, note) = match (&ml, pct) {
        (Some(ml), _) => (format!("mean {ml}"), "Each bar is the mean of its cell; an empty cell has no bar.".to_string()),
        (None, true) => ("percentage".to_string(), format!("Each bar is the percentage of the cases in its category of {l}, so each cluster adds to 100%.")),
        (None, false) => ("count".to_string(), "Each bar is the number of valid cases in its cell.".to_string()),
    };
    let mut b = result(spec, format!("Bar Chart: {} by {l} and {gl}", ml.as_deref().map_or_else(|| l.to_string(), |m| format!("mean {m}"))), tally.accounting(cs.len(), analyzed), format!("{note} Clustered by {gl}."));
    if analyzed == 0 {
        fail(&mut b, format!("No case has values of {l} and {gl}{}.", ml.as_deref().map_or(String::new(), |m| format!(" and {m}"))));
        return Ok(b);
    }
    let value = |i: usize, j: usize| -> f64 {
        let c = &cells[i][j];
        if means {
            if c.is_empty() { f64::NAN } else { c.iter().sum::<f64>() / c.len() as f64 }
        } else if pct {
            let tot: usize = cells[i].iter().map(Vec::len).sum();
            if tot == 0 { f64::NAN } else { 100.0 * c.len() as f64 / tot as f64 }
        } else {
            c.len() as f64
        }
    };
    let cats: Vec<String> = levels.iter().map(|lv| lv.label.clone()).collect();
    let series: Vec<(String, Vec<f64>)> = glevels.iter().enumerate().map(|(j, lv)| (lv.label.clone(), (0..a).map(|i| value(i, j)).collect())).collect();
    let shown = |v: f64| if !v.is_finite() { "no cases".to_string() } else if means { apa::num(v, 2) } else if pct { format!("{}%", apa::num(v, 1)) } else { apa::plain(v) };
    let alt = format!(
        "Clustered bar chart of the {what} for each category of {l}, a bar for each category of {gl}: {}.",
        cats.iter().enumerate().map(|(i, c)| format!("{c}: {}", series.iter().map(|(sn, v)| format!("{sn} {}", shown(v[i]))).collect::<Vec<_>>().join(", "))).collect::<Vec<_>>().join("; ")
    );
    let ylabel = match &ml { Some(ml) => format!("Mean {ml}"), None if pct => "Percent".into(), None => "Frequency".into() };
    b.charts.push(chart(spec, &cats, "bar", &own(&spec.title, &format!("{} by {l} and {gl}", ml.as_deref().map_or_else(|| l.to_string(), |m| format!("Mean {m}")))), alt.clone(), chart::clustered_bars(&cats, &series, &own(&spec.x_label, l), &own(&spec.y_label, &ylabel), &gl, &alt)));
    let mut columns = vec![l.to_string(), gl.clone(), "N".into()];
    columns.push(match (&ml, pct) { (Some(_), _) => "Mean".into(), (None, true) => format!("Percent of {l}"), (None, false) => "Count".into() });
    let rows = (0..a).flat_map(|i| (0..k).map(move |j| (i, j))).map(|(i, j)| {
        let v = value(i, j);
        vec![text(&cats[i]), text(&series[j].0), count(cells[i][j].len()), if means { num(v, 3) } else if pct { num(v, 1) } else { count(cells[i][j].len()) }]
    }).collect();
    b.tables.push(Table { id: "cells".into(), title: "Bars".into(), columns, rows, footnotes: Vec::new() });
    Ok(b)
}

fn scatter(ds: &Dataset, spec: &Spec) -> Result<ResultBundle> {
    let (Some(xn), Some(yn)) = (&spec.x, &spec.y) else { return Err(Error::Invalid("Choose a variable for each axis.".into())) };
    let (xl, yl) = (label(ds, xn)?, label(ds, yn)?);
    let (x, y, tally, total) = super::ttest_paired::matched(ds, xn, yn)?;
    let mut b = result(spec, format!("Scatterplot: {yl} by {xl}"), tally.accounting(total, x.len()), format!("One point per case with both values.{}{}", if spec.line { " The line is the least-squares fit of the vertical variable on the horizontal one." } else { "" }, if x.len() > POINTS_LISTED { format!(" Points that fall on the same pixel are drawn once, so the picture stays a size a page can show; every one of the {} cases is counted{}.", x.len(), if spec.line { " and used for the line" } else { "" }) } else { String::new() }));
    if x.is_empty() {
        fail(&mut b, "No case has both values.");
        return Ok(b);
    }
    let points: Vec<(f64, f64)> = x.iter().copied().zip(y.iter().copied()).collect();
    let line = if spec.line { prismqda_stats::charts::least_squares_line(&x, &y) } else { None };
    let alt = format!("Scatterplot of {yl} (vertical) against {xl} (horizontal) for {} cases{}.", x.len(), line.map(|l| format!(", with a fitted line of slope {}", apa::num(l.slope, 2))).unwrap_or_default());
    let (xk, yk) = (ds.variable(xn)?.date, ds.variable(yn)?.date);
    if spec.log_x || spec.log_scale {
        if (spec.log_x && xk.is_some()) || (spec.log_scale && yk.is_some()) {
            return Err(Error::Invalid("Dates and times can't go on a logarithmic axis.".into()));
        }
        if (spec.log_x && x.iter().any(|v| *v <= 0.0)) || (spec.log_scale && y.iter().any(|v| *v <= 0.0)) {
            return Err(Error::Invalid("A logarithmic axis needs every value above zero; turn off the log scale or select the cases above zero.".into()));
        }
        let (lx, ly) = (own(&spec.x_label, &xl), own(&spec.y_label, &yl));
        let lx = if spec.log_x { format!("{lx} (log scale)") } else { lx };
        let ly = if spec.log_scale { format!("{ly} (log scale)") } else { ly };
        b.charts.push(chart(spec, &[], "scatter", &own(&spec.title, &format!("{yl} by {xl}")), alt.clone(), chart::scatter_log(&points, spec.log_x, spec.log_scale, &lx, &ly, &alt)));
        if line.is_some() {
            b.method_note.push_str(" On a logarithmic axis the fitted line isn't drawn (a straight line becomes a curve there); the table gives it in the original units.");
        }
    } else {
    b.charts.push(chart(spec, &[], "scatter", &own(&spec.title, &format!("{yl} by {xl}")), alt.clone(), chart::scatter_dated(&points, line.map(|l| (l.intercept, l.slope)), &own(&spec.x_label, &xl), &own(&spec.y_label, &yl), &alt, (xk, yk))));
    }
    if let Some(l) = line {
        let r = prismqda_stats::correlation::pearson(&x, &y, 0.95).map_or(f64::NAN, |c| c.r);
        b.tables.push(Table { id: "line".into(), title: "Fitted line".into(), columns: vec!["N".into(), "Intercept".into(), "Slope".into(), "r".into()], rows: vec![vec![count(x.len()), num(l.intercept, 3), num(l.slope, 3), num(r, 3)]], footnotes: Vec::new() });
    } else {
        b.tables.push(Table { id: "n".into(), title: "Cases".into(), columns: vec!["N".into()], rows: vec![vec![count(x.len())]], footnotes: Vec::new() });
    }
    // The points themselves, so the picture can be read without sight; a very large plot lists the first ones.
    let at = |v: f64, k: Option<crate::dates::DateKind>| k.map_or_else(|| num(v, 3), |k| text(crate::dates::format(k, v)));
    let shown = points.len().min(POINTS_LISTED);
    b.tables.push(Table {
        id: "points".into(),
        title: "Points".into(),
        columns: vec![xl.clone(), yl.clone()],
        rows: points.iter().take(shown).map(|(px, py)| vec![at(*px, xk), at(*py, yk)]).collect(),
        footnotes: if shown < points.len() { vec![format!("The first {shown} of {} points, in data order; Data View holds them all.", points.len())] } else { Vec::new() },
    });
    Ok(b)
}

/// The most points a scatterplot lists in its table.
const POINTS_LISTED: usize = 1000;

type MeanRows = (Vec<(String, f64)>, Vec<(f64, f64)>, Vec<Vec<crate::result::Cell>>);

/// Each category's mean with its error bars, and the table rows.
fn mean_rows(levels: &[Level], groups: &[Vec<f64>], spec: &Spec) -> MeanRows {
    let (mut cats, mut errs, mut rows) = (Vec::new(), Vec::new(), Vec::new());
    for (lv, v) in levels.iter().zip(groups) {
        if v.is_empty() {
            continue;
        }
        let (mean, bars) = error_bars(v, spec);
        let (lo, hi) = bars.unwrap_or((f64::NAN, f64::NAN));
        let sd = prismqda_stats::describe::descriptives(v, spec.level).sd;
        cats.push((lv.label.clone(), mean));
        errs.push((lo, hi));
        let mut row = vec![text(&lv.label), count(v.len()), num(mean, 2), opt(sd, 2)];
        if spec.error != ErrorBars::None {
            row.extend([num(lo, 2), num(hi, 2)]);
        }
        rows.push(row);
    }
    (cats, errs, rows)
}

fn means_table(first: &str, rows: Vec<Vec<crate::result::Cell>>, spec: &Spec, short: &str) -> Table {
    let mut columns = vec![first.to_string(), "N".into(), "Mean".into(), "SD".into()];
    if spec.error != ErrorBars::None {
        columns.extend([format!("{short} lower"), format!("{short} upper")]);
    }
    Table { id: "means".into(), title: "Means".into(), columns, rows, footnotes: Vec::new() }
}

/// A density estimate as R's `density` makes it with its defaults: a Gaussian kernel, Silverman's rule of thumb for
/// the bandwidth (`bw.nrd0`), and 512 points from three bandwidths below the smallest value to three above the
/// largest. As R, the values are first spread linearly onto a grid of 1,024 points (`BinDist`), the grid is convolved
/// with the kernel (done here directly rather than by FFT, which gives the same numbers), and the curve is read off by
/// linear interpolation. Returns the points and the bandwidth; None with fewer than two values or no spread at all.
pub fn density(v: &[f64]) -> Option<(Vec<(f64, f64)>, f64)> {
    let n_x = v.len();
    if n_x < 2 {
        return None;
    }
    let mut sorted = v.to_vec();
    sorted.sort_by(f64::total_cmp);
    let q = |p: f64| {
        let h = (n_x - 1) as f64 * p;
        let (lo, hi) = (h.floor() as usize, h.ceil() as usize);
        sorted[lo] + (h - lo as f64) * (sorted[hi] - sorted[lo])
    };
    let mean = v.iter().sum::<f64>() / n_x as f64;
    let sd = (v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n_x - 1) as f64).sqrt();
    // bw.nrd0: 0.9 min(sd, IQR / 1.34) n^-0.2, falling back to sd, then |x1|, then 1.
    let mut lo = sd.min((q(0.75) - q(0.25)) / 1.34);
    if lo == 0.0 {
        lo = sd;
    }
    if lo == 0.0 {
        lo = v[0].abs();
    }
    if lo == 0.0 {
        lo = 1.0;
    }
    let bw = 0.9 * lo * (n_x as f64).powf(-0.2);
    const N: usize = 512;
    let (from, to) = (sorted[0] - 3.0 * bw, sorted[n_x - 1] + 3.0 * bw);
    let (lo, up) = (from - 4.0 * bw, to + 4.0 * bw);
    // BinDist: linear binning onto 2N cells, the first N spanning [lo, up].
    let mut y = vec![0.0; 2 * N];
    let delta = (up - lo) / (N - 1) as f64;
    let w = 1.0 / n_x as f64;
    for x in v {
        let pos = (x - lo) / delta;
        let ix = pos.floor();
        let fx = pos - ix;
        let ix = ix as i64;
        if (0..=(N as i64 - 2)).contains(&ix) {
            y[ix as usize] += w * (1.0 - fx);
            y[ix as usize + 1] += w * fx;
        } else if ix == -1 {
            y[0] += w * fx;
        } else if ix == N as i64 - 1 {
            y[ix as usize] += w * (1.0 - fx);
        }
    }
    // The kernel at the grid's offsets: 0 .. N-1 steps, then the negative ones wrapping around.
    let step = (2 * N - 1) as f64 / (N - 1) as f64 * (up - lo) / (2 * N - 1) as f64;
    let mut k: Vec<f64> = (0..2 * N).map(|i| i as f64 * step).collect();
    for i in (N + 1)..(2 * N) {
        k[i] = -k[2 * N - i];
    }
    let norm = |d: f64| (-(d / bw).powi(2) / 2.0).exp() / (bw * (2.0 * std::f64::consts::PI).sqrt());
    let k: Vec<f64> = k.into_iter().map(norm).collect();
    // The circular correlation of the binned weights with the kernel, at the first N cells.
    let dens: Vec<f64> = (0..N).map(|m| (0..N).map(|j| y[j] * k[(j + 2 * N - m) % (2 * N)]).sum::<f64>().max(0.0)).collect();
    let xords = |i: usize| lo + (up - lo) * i as f64 / (N - 1) as f64;
    let points = (0..N)
        .map(|i| {
            let x = if i == N - 1 { to } else { from + (to - from) * i as f64 / (N - 1) as f64 };
            let pos = ((x - lo) / (up - lo) * (N - 1) as f64).clamp(0.0, (N - 1) as f64);
            let j = (pos.floor() as usize).min(N - 2);
            let t = (x - xords(j)) / (xords(j + 1) - xords(j));
            (x, dens[j] + t * (dens[j + 1] - dens[j]))
        })
        .collect();
    Some((points, bw))
}

fn density_chart(ds: &Dataset, spec: &Spec, name: &str) -> Result<ResultBundle> {
    let l = label(ds, name)?;
    let (v, tally, total) = values(ds, name)?;
    let mut b = result(spec, format!("Density: {l}"), tally.accounting(total, v.len()), "A kernel density estimate as R's density gives with its defaults: a Gaussian kernel with Silverman's rule-of-thumb bandwidth (bw.nrd0), drawn from three bandwidths below the smallest value to three above the largest. The marks along the axis are the values.".into());
    let Some((points, bw)) = density(&v) else {
        fail(&mut b, format!("A density curve needs at least two values; {l} has {}.", v.len()));
        return Ok(b);
    };
    let kind = ds.variable(name)?.date;
    let peak = points.iter().copied().fold((f64::NAN, f64::NEG_INFINITY), |a, p| if p.1 > a.1 { p } else { a });
    let show = |x: f64| kind.map_or_else(|| apa::num(x, 2), |k| crate::dates::format(k, x));
    let alt = format!("Density curve of {l} for {} cases, highest near {}.", v.len(), show(peak.0));
    b.charts.push(chart(spec, &[], "density", &own(&spec.title, &format!("Density of {l}")), alt.clone(), chart::density(&points, &v, &own(&spec.x_label, &l), &own(&spec.y_label, "Density"), &alt, kind)));
    set(&mut b, "bandwidth", bw);
    set(&mut b, "n", v.len() as f64);
    // The curve at 33 evenly spaced points of the 512 drawn (every 16th, with the last).
    let at = |x: f64| kind.map_or_else(|| num(x, 3), |k| text(crate::dates::format(k, x)));
    let rows: Vec<Vec<crate::result::Cell>> = (0..512).step_by(16).chain([511]).map(|i| vec![at(points[i].0), num(points[i].1, 5)]).collect();
    b.tables.push(Table { id: "density".into(), title: "Density curve".into(), columns: vec![l.clone(), "Density".into()], rows, footnotes: vec![format!("N = {}, bandwidth = {}. The curve at 33 of the 512 points drawn.", v.len(), apa::num(bw, 4))] });
    Ok(b)
}

/// Values grouped by the categories of `group` (or one group of all of them), with the cases left out counted.
fn grouped(ds: &Dataset, spec: &Spec, name: &str, group: Option<&str>) -> Result<(Vec<(String, Vec<f64>)>, Tally, usize)> {
    let ys = numeric(ds, name)?;
    let mut tally = Tally::default();
    let Some(g) = group else {
        let v: Vec<f64> = ys.iter().filter(|c| !tally.check(*c, name)).map(|c| c.value().expect("checked")).collect();
        return Ok((vec![(String::new(), v)], tally, ys.len()));
    };
    let (gs, levels) = ordered(spec, categories(ds, g)?);
    let mut groups: Vec<Vec<f64>> = vec![Vec::new(); levels.len()];
    for (gc, y) in gs.iter().zip(&ys) {
        if tally.check(gc, g) || tally.check(y, name) {
            continue;
        }
        groups[gc.value().expect("checked")].push(y.value().expect("checked"));
    }
    Ok((levels.into_iter().zip(groups).filter(|(_, v)| !v.is_empty()).map(|(l, v)| (l.label, v)).collect(), tally, ys.len()))
}

fn strip(ds: &Dataset, spec: &Spec) -> Result<Vec<ResultBundle>> {
    if spec.variables.is_empty() {
        return Err(Error::Invalid("Choose at least one variable.".into()));
    }
    let gl = spec.group.as_deref().map(|g| label(ds, g)).transpose()?;
    spec.variables
        .iter()
        .map(|name| {
            let l = label(ds, name)?;
            let (groups, tally, total) = grouped(ds, spec, name, spec.group.as_deref())?;
            let analyzed = groups.iter().map(|g| g.1.len()).sum();
            let title = gl.as_ref().map_or_else(|| format!("Dot Plot: {l}"), |g| format!("Dot Plot: {l} by {g}"));
            let mut b = result(spec, title, tally.accounting(total, analyzed), "One point for each case; values at the same height are set side by side, as R's stripchart does with method \"stack\", so every case can be seen.".into());
            if analyzed == 0 {
                fail(&mut b, format!("{l} has no values to draw."));
                return Ok(b);
            }
            let kind = ds.variable(name)?.date;
            let word = |x: f64| kind.map_or_else(|| apa::num(x, 2), |k| crate::dates::format(k, x));
            let summary = |v: &[f64]| {
                let mut s = v.to_vec();
                s.sort_by(f64::total_cmp);
                let med = if s.len() % 2 == 1 { s[s.len() / 2] } else { (s[s.len() / 2 - 1] + s[s.len() / 2]) / 2.0 };
                (s[0], med, s[s.len() - 1])
            };
            let alt = match &gl {
                Some(g) => format!("Dot plot of {l} for each category of {g}: {}.", groups.iter().map(|(n, v)| format!("{n}, {} cases, median {}", v.len(), word(summary(v).1))).collect::<Vec<_>>().join("; ")),
                None => format!("Dot plot of {l} for {analyzed} cases, from {} to {}.", word(summary(&groups[0].1).0), word(summary(&groups[0].1).2)),
            };
            b.charts.push(chart(spec, &groups.iter().map(|g| g.0.clone()).collect::<Vec<_>>(), "strip", &own(&spec.title, &gl.as_ref().map_or_else(|| l.clone(), |g| format!("{l} by {g}"))), alt.clone(), chart::strip(&groups, &own(&spec.x_label, gl.as_deref().unwrap_or("")), &own(&spec.y_label, &l), &alt, kind)));
            let at = |x: f64| kind.map_or_else(|| num(x, 2), |k| text(crate::dates::format(k, x)));
            let listed = analyzed <= 200;
            let mut columns = vec![gl.clone().unwrap_or_else(|| "Variable".into()), "N".into(), "Minimum".into(), "Median".into(), "Maximum".into()];
            if listed {
                columns.push("Values".into());
            }
            let rows = groups
                .iter()
                .map(|(n, v)| {
                    let (mn, md, mx) = summary(v);
                    let mut row = vec![text(if n.is_empty() { l.as_str() } else { n }), count(v.len()), at(mn), at(md), at(mx)];
                    if listed {
                        let mut s = v.clone();
                        s.sort_by(f64::total_cmp);
                        row.push(text(s.iter().map(|x| word(*x)).collect::<Vec<_>>().join(", ")));
                    }
                    row
                })
                .collect();
            b.tables.push(Table { id: "points".into(), title: "Values drawn".into(), columns, rows, footnotes: if listed { Vec::new() } else { vec!["With more than 200 cases the values aren't listed; Data View holds them.".into()] } });
            Ok(b)
        })
        .collect()
}

fn line(ds: &Dataset, spec: &Spec) -> Result<ResultBundle> {
    let (Some(xn), Some(yn)) = (&spec.x, &spec.y) else { return Err(Error::Invalid("Choose the variable across (its values in order) and the numeric variable whose mean is drawn.".into())) };
    let (xl, yl) = (label(ds, xn)?, label(ds, yn)?);
    let (xs, levels) = categories(ds, xn)?;
    if levels.len() > 200 {
        return Err(Error::Invalid(format!("{xl} has {} different values, too many to draw a point at each; a scatterplot shows every case instead.", levels.len())));
    }
    let ys = numeric(ds, yn)?;
    let mut tally = Tally::default();
    let mut groups: Vec<Vec<f64>> = vec![Vec::new(); levels.len()];
    for (c, y) in xs.iter().zip(&ys) {
        if tally.check(c, xn) || tally.check(y, yn) {
            continue;
        }
        groups[c.value().expect("checked")].push(y.value().expect("checked"));
    }
    let analyzed = groups.iter().map(Vec::len).sum();
    let (long, short) = error_words(spec);
    let mut b = result(spec, format!("Line Chart: mean {yl} by {xl}"), tally.accounting(ys.len(), analyzed), format!("Each point is the mean of {yl} at one value of {xl}, in order of {xl}, joined by a line; the points are evenly spaced, whatever the gaps between the values.{}", if spec.error == ErrorBars::None { String::new() } else { format!(" The error bars are {long}.") }));
    let (cats, errs, rows) = mean_rows(&levels, &groups, spec);
    if cats.is_empty() {
        fail(&mut b, format!("No value of {xl} has values of {yl}."));
        return Ok(b);
    }
    let alt = format!("Line chart of the mean {yl} at each of {} values of {xl}{}, from {} at {} to {} at {}.", cats.len(), if spec.error == ErrorBars::None { String::new() } else { format!(", with error bars of {long}") }, apa::num(cats[0].1, 2), cats[0].0, apa::num(cats[cats.len() - 1].1, 2), cats[cats.len() - 1].0);
    let bars = (spec.error != ErrorBars::None).then_some(errs.as_slice());
    // The axis stays within the values observed; an error bar that passes them is cut at the axis and said so.
    let observed = groups.iter().flatten().fold((f64::INFINITY, f64::NEG_INFINITY), |m, v| (m.0.min(*v), m.1.max(*v)));
    let cut = bars.is_some_and(|e| e.iter().any(|(a, b)| *a < observed.0 || *b > observed.1));
    let alt = if cut { format!("{alt} Error bars that pass the lowest or highest observed value ({} and {}) are cut at the axis.", apa::plain(observed.0), apa::plain(observed.1)) } else { alt };
    if cut {
        b.method_note += &format!(" Error bars that pass the lowest or highest observed value of {yl} are cut at the axis; the table gives them whole.");
    }
    b.charts.push(chart(spec, &[], "line", &own(&spec.title, &format!("Mean {yl} by {xl}")), alt.clone(), chart::means_line(&cats, bars, Some(observed), &own(&spec.x_label, &xl), &own(&spec.y_label, &format!("Mean {yl}")), &alt)));
    b.tables.push(means_table(&xl, rows, spec, &short));
    Ok(b)
}

fn heatmap(ds: &Dataset, spec: &Spec) -> Result<ResultBundle> {
    if spec.variables.len() < 2 {
        return Err(Error::Invalid("Choose at least two numeric variables.".into()));
    }
    let labels: Vec<String> = spec.variables.iter().map(|v| label(ds, v)).collect::<Result<_>>()?;
    let cols: Vec<Vec<crate::analysis::common::Slot<f64>>> = spec.variables.iter().map(|v| numeric(ds, v)).collect::<Result<_>>()?;
    let k = cols.len();
    let total = cols[0].len();
    let mut r = vec![vec![f64::NAN; k]; k];
    let mut n = vec![vec![0usize; k]; k];
    for i in 0..k {
        for j in 0..k {
            let (a, c): (Vec<f64>, Vec<f64>) = cols[i].iter().zip(&cols[j]).filter_map(|(x, y)| Some((x.value()?, y.value()?))).unzip();
            n[i][j] = a.len();
            r[i][j] = if i == j && a.len() > 1 { 1.0 } else { prismqda_stats::correlation::pearson(&a, &c, 0.95).map_or(f64::NAN, |c| c.r) };
        }
    }
    let used = (0..total).filter(|&row| cols.iter().filter(|c| c[row].value().is_some()).count() >= 2).count();
    let mut b = result(spec, format!("Correlation Heatmap: {}", apa::series(&labels)), crate::result::CaseAccounting { by_variable: false, total, analyzed: used, excluded: Vec::new() }, "Pearson correlations, each from the cases with both values (pairwise), as R's cor with use = \"pairwise.complete.obs\". The cell's shade grows with the size of r, whatever its sign, and r is written in every cell.".into());
    let mut tbl = Vec::new();
    for i in 0..k {
        let mut row = vec![text(&labels[i])];
        row.extend((0..k).map(|j| if r[i][j].is_finite() { num(r[i][j], 2) } else { text("") }));
        tbl.push(row);
    }
    for i in 0..k {
        for j in 0..k {
            set(&mut b, format!("r.{}.{}", spec.variables[i], spec.variables[j]), r[i][j]);
        }
    }
    let strongest = (0..k).flat_map(|i| (i + 1..k).map(move |j| (i, j))).filter(|&(i, j)| r[i][j].is_finite()).max_by(|&(a, b), &(c, d)| r[a][b].abs().total_cmp(&r[c][d].abs()));
    let alt = format!("Correlation heatmap of {} variables ({}){}.", k, apa::series(&labels), strongest.map(|(i, j)| format!("; the strongest correlation is between {} and {}, r = {}", labels[i], labels[j], apa::no_leading_zero(r[i][j], 2))).unwrap_or_default());
    b.charts.push(chart(spec, &[], "heatmap", &own(&spec.title, "Correlations"), alt.clone(), chart::heatmap(&labels, &r, &alt)));
    let mut columns = vec![String::new()];
    columns.extend(labels.iter().cloned());
    let fewest = (0..k).flat_map(|i| (0..k).map(move |j| (i, j))).filter(|(i, j)| i != j).map(|(i, j)| n[i][j]).min().unwrap_or(0);
    let most = (0..k).flat_map(|i| (0..k).map(move |j| (i, j))).filter(|(i, j)| i != j).map(|(i, j)| n[i][j]).max().unwrap_or(0);
    b.tables.push(Table { id: "r".into(), title: "Correlations".into(), columns, rows: tbl, footnotes: vec![if fewest == most { format!("Each correlation is from {fewest} cases.") } else { format!("Each correlation is from the cases with both values: {fewest} to {most}.") }] });
    Ok(b)
}

/// The settings a chart is drawn with once its kind is decided (Suggest resolved, roles from the variables).
pub fn resolve(ds: &Dataset, spec: &Spec) -> Result<Spec> {
    Ok(if spec.kind == Kind::Auto { suggest(ds, spec)?.0 } else { roles_from_variables(spec) })
}

/// Linked selection (CHART-04): the chart's pictures with the selected cases (rows of the data) emphasized, and a
/// sentence for each one's alternative text. Scatterplots show the selected points in an accent color, larger, over the
/// rest; histograms and bar charts of counts show the selected cases' share of each bar. Other kinds come back as they
/// are, with a sentence saying so.
pub fn highlight(ds: &Dataset, spec: &Spec, selected: &[bool]) -> Result<Vec<(String, String)>> {
    let r = resolve(ds, spec)?;
    let bundles = run(ds, spec)?;
    let accent = "#D55E00";
    let mut out = Vec::new();
    let scale = |svg: &str, axis: char| -> Option<[f64; 4]> {
        let tag = format!("<!--scale:{axis} ");
        let at = svg.find(&tag)? + tag.len();
        let end = at + svg[at..].find("-->")?;
        let v: Vec<f64> = svg[at..end].split(' ').filter_map(|s| s.parse().ok()).collect();
        (v.len() == 4).then(|| [v[0], v[1], v[2], v[3]])
    };
    let map = |s: [f64; 4], v: f64| if s[1] == s[0] { (s[2] + s[3]) / 2.0 } else { s[2] + (v - s[0]) / (s[1] - s[0]) * (s[3] - s[2]) };
    let count = selected.iter().filter(|s| **s).count();
    for (bi, b) in bundles.iter().enumerate() {
        for c in &b.charts {
            let svg = c.svg.clone();
            let marks = match (r.kind, c.id.as_str()) {
                (Kind::Scatter, "scatter") => {
                    let (xn, yn) = (r.x.as_deref().unwrap_or(""), r.y.as_deref().unwrap_or(""));
                    let (xs, ys) = (numeric(ds, xn)?, numeric(ds, yn)?);
                    let (Some(sx), Some(sy)) = (scale(&svg, 'x'), scale(&svg, 'y')) else { out.push((svg, String::new())); continue };
                    let mut m = String::new();
                    let mut k = 0;
                    for i in (0..selected.len()).filter(|&i| selected[i]) {
                        if let (Some(x), Some(y)) = (xs[i].value(), ys[i].value()) {
                            m += &format!("<circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"4.5\" fill=\"{accent}\" stroke=\"#000\" stroke-width=\"0.75\"/>", map(sx, x), map(sy, y));
                            k += 1;
                        }
                    }
                    Some((m, format!("{k} selected cases are drawn larger, in orange.")))
                }
                (Kind::Histogram, "histogram") => {
                    let name = &r.variables[bi.min(r.variables.len() - 1)];
                    let vals = numeric(ds, name)?;
                    let all: Vec<f64> = vals.iter().filter_map(|v| v.value()).collect();
                    let bins = prismqda_stats::charts::histogram(&all);
                    let (Some(sx), Some(sy)) = (scale(&svg, 'x'), scale(&svg, 'y')) else { out.push((svg, String::new())); continue };
                    let mut m = String::new();
                    let mut counts = Vec::new();
                    for (j, bin) in bins.iter().enumerate() {
                        // As the bins count them: above the lower edge up to the upper edge (the first includes it).
                        let n = (0..selected.len()).filter(|&i| selected[i]).filter_map(|i| vals[i].value()).filter(|v| (*v > bin.lo || (j == 0 && *v >= bin.lo)) && *v <= bin.hi).count();
                        counts.push(n);
                        if n > 0 {
                            let (x0, x1, y0, y1) = (map(sx, bin.lo), map(sx, bin.hi), map(sy, n as f64), map(sy, 0.0));
                            m += &format!("<rect x=\"{:.2}\" y=\"{y0:.2}\" width=\"{:.2}\" height=\"{:.2}\" fill=\"{accent}\" fill-opacity=\"0.85\" stroke=\"#000\" stroke-width=\"0.75\"/>", x0 + 1.0, (x1 - x0 - 2.0).max(0.5), (y1 - y0).max(0.0));
                        }
                    }
                    Some((m, format!("The {} selected cases' share of each bar is shaded orange: {}.", counts.iter().sum::<usize>(), counts.iter().map(|c| c.to_string()).collect::<Vec<_>>().join(", "))))
                }
                (Kind::Bar, "bar") if r.bar_stat != BarStat::Mean && r.bar_stat != BarStat::Percent => {
                    let name = &r.variables[0];
                    let (cs, levels) = ordered(&r, categories(ds, name)?);
                    let Some(sy) = scale(&svg, 'y') else { out.push((svg, String::new())); continue };
                    let k = levels.len().max(1);
                    let slot = (crate::chart::WIDTH - crate::chart::RIGHT - crate::chart::LEFT) / k as f64;
                    let half = (slot * 0.32).min(46.0) * 0.6;
                    let mut m = String::new();
                    let mut counts = Vec::new();
                    for (li, _) in levels.iter().enumerate() {
                        let n = (0..selected.len()).filter(|&i| selected[i] && cs[i].value() == Some(li)).count();
                        counts.push(n);
                        if n > 0 {
                            let c = crate::chart::LEFT + slot * (li as f64 + 0.5);
                            let (y0, y1) = (map(sy, n as f64), map(sy, 0.0));
                            m += &format!("<rect x=\"{:.2}\" y=\"{y0:.2}\" width=\"{:.2}\" height=\"{:.2}\" fill=\"{accent}\" stroke=\"#000\" stroke-width=\"0.75\"/>", c - half, 2.0 * half, (y1 - y0).max(0.0));
                        }
                    }
                    Some((m, format!("The selected cases in each category are a narrower orange bar: {}.", levels.iter().zip(&counts).map(|(l, c)| format!("{} {c}", l.label)).collect::<Vec<_>>().join(", "))))
                }
                _ => None,
            };
            match marks {
                Some((m, said)) => out.push((svg.replacen("</svg>", &format!("<g class=\"selection\">{m}</g></svg>"), 1), said)),
                None => out.push((svg, format!("This chart doesn't show the {count} selected cases."))),
            }
        }
    }
    Ok(out)
}
