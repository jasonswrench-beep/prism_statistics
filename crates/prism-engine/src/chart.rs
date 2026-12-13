//! Charts as SVG, drawn the way APA figures are: white ground, black axes and text, no grid lines or chartjunk, axis
//! titles from the variable labels, tick values at round numbers, and greys rather than colors so a chart prints. The
//! same SVG is shown in the window, embedded in HTML, and (with its text turned into outlines) placed in .docx and PDF exports.
//!
//! Text is set in Arial at 13 px (Helvetica and other sans serifs as fallbacks), per APA's advice for figures. Every
//! value written into the SVG is escaped.

use std::fmt::Write as _;

use crate::dates::{self, DateKind};

pub const WIDTH: f64 = 640.0;
pub const HEIGHT: f64 = 420.0;
pub const LEFT: f64 = 78.0;
pub const RIGHT: f64 = 24.0;
const TOP: f64 = 20.0;
const BOTTOM: f64 = 64.0;
const FONT: &str = "Arial, Helvetica, 'Liberation Sans', sans-serif";
const FILL: &str = "#BDBDBD";
const DARK: &str = "#4D4D4D";

/// A chart in a result: its SVG, a title (the figure title in exports) and alternative text for screen readers.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Chart {
    pub id: String,
    pub title: String,
    pub alt: String,
    pub svg: String,
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Round tick values covering [lo, hi]: steps of 1, 2 or 5 times a power of ten, about `n` of them.
/// Ticks for an axis of counts, from 0: whole numbers only (1, 2 or 5 times a power of ten), never 2.5 or 7.5.
pub fn count_ticks(hi: f64, n: usize) -> Vec<f64> {
    let hi = if hi.is_finite() && hi > 0.0 { hi } else { 1.0 };
    let raw = hi / n.max(2) as f64;
    let mag = 10f64.powf(raw.log10().floor()).max(1.0);
    let step = [1.0, 2.0, 5.0, 10.0].iter().map(|m| m * mag).find(|s| *s >= raw).unwrap_or(10.0 * mag);
    let top = (hi / step).ceil().max(1.0) as usize;
    (0..=top).map(|k| k as f64 * step).collect()
}

pub fn ticks(lo: f64, hi: f64, n: usize) -> Vec<f64> {
    // Every chart indexes the first and last tick, so values that aren't finite (an interval to infinity, an overflow)
    // still give an axis.
    if !(lo.is_finite() && hi.is_finite() && (hi - lo).is_finite()) {
        return vec![0.0, 1.0];
    }
    let (lo, hi) = if hi > lo { (lo, hi) } else { (lo - 1.0, hi + 1.0) };
    let raw = (hi - lo) / n.max(2) as f64;
    let mag = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0].iter().map(|m| m * mag).find(|s| *s >= raw).unwrap_or(10.0 * mag);
    let start = (lo / step).floor() * step;
    let mut out = Vec::new();
    let mut k = 0.0;
    loop {
        let v = start + k * step;
        // Snap away floating-point noise (0.30000000000000004).
        let v = (v / step).round() * step;
        out.push(if v.abs() < step * 1e-9 { 0.0 } else { v });
        if v >= hi - step * 1e-9 {
            break;
        }
        k += 1.0;
        if k > 1000.0 {
            break;
        }
    }
    out
}

/// A tick label: as few decimals as the step needs, with a true minus sign.
/// A data value for a title: up to 4 decimals, no trailing zeros, separators and a true minus sign.
fn value_text(v: f64) -> String {
    let s = format!("{v:.4}");
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
    thousands(&s).replace('-', "\u{2212}")
}

fn tick_text(v: f64, step: f64) -> String {
    // As many decimals as the step has (0.25 -> 2, 0.2 -> 1, 5 -> 0).
    let st = format!("{:.6}", step.abs());
    let decimals = st.trim_end_matches('0').split('.').nth(1).map_or(0, str::len);
    let s = format!("{v:.decimals$}");
    if s.trim_start_matches('-').chars().all(|c| c == '0' || c == '.') {
        return s.trim_start_matches('-').to_string();
    }
    thousands(&s).replace('-', "\u{2212}")
}

/// Commas between thousands in a number of five digits or more (12,500; 8,000,000), so large values can be read; four
/// digits stay as they are (a year such as 2024).
pub(crate) fn thousands(s: &str) -> String {
    let (sign, rest) = s.strip_prefix('-').map_or(("", s), |r| ("-", r));
    let (int, frac) = rest.split_once('.').map_or((rest, None), |(a, b)| (a, Some(b)));
    if int.len() < 5 || !int.chars().all(|c| c.is_ascii_digit()) {
        return s.to_string();
    }
    let mut out = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    format!("{sign}{out}{}", frac.map(|f| format!(".{f}")).unwrap_or_default())
}

/// About how wide a label is at the charts' 13-pixel font: digits are a little over half the size, commas and points less.
fn text_width(t: &str) -> f64 {
    t.chars().map(|c| if matches!(c, ',' | '.' | ':' | ' ') { 3.6 } else { 7.3 }).sum()
}

/// The kind of date on the x axis and on the y axis.
pub type Kinds = (Option<DateKind>, Option<DateKind>);

/// Tick values for an axis: round dates or times on a date axis, round numbers otherwise.
fn ticks_of(kind: Option<DateKind>, lo: f64, hi: f64, n: usize) -> Vec<f64> {
    match kind.map(|k| dates::ticks(k, lo, hi, n)) {
        Some(t) if t.len() >= 2 => t,
        _ => ticks(lo, hi, n),
    }
}

/// A tick's label, and the part of a date's label written below it on the y axis.
fn label(v: f64, step: f64, kind: Option<DateKind>) -> (String, Option<String>) {
    match kind {
        Some(k) => dates::tick_label(k, v, step),
        None => (tick_text(v, step), None),
    }
}

/// A linear scale from data values to pixels.
#[derive(Clone, Copy)]
struct Scale {
    d0: f64,
    d1: f64,
    p0: f64,
    p1: f64,
}

impl Scale {
    fn at(&self, v: f64) -> f64 {
        if self.d1 == self.d0 {
            return (self.p0 + self.p1) / 2.0;
        }
        self.p0 + (v - self.d0) / (self.d1 - self.d0) * (self.p1 - self.p0)
    }
}

/// The frame every chart shares: the SVG element, axes, ticks and axis titles. Returns the SVG so far and the scales.
struct Frame {
    out: String,
    x: Scale,
    y: Scale,
}

fn open(alt: &str) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {WIDTH} {HEIGHT}\" width=\"{WIDTH}\" height=\"{HEIGHT}\" role=\"img\" aria-label=\"{a}\" font-family=\"{FONT}\" font-size=\"13\"><title>{a}</title><rect width=\"{WIDTH}\" height=\"{HEIGHT}\" fill=\"#FFFFFF\"/>",
        a = esc(alt)
    )
}

/// A frame with numeric axes. `xt`/`yt` are the tick values; the axes span the first to the last tick.
fn frame(alt: &str, xt: &[f64], yt: &[f64], xlabel: &str, ylabel: &str) -> Frame {
    frame_dated(alt, xt, yt, xlabel, ylabel, (None, None))
}

/// [`frame`], with the kind of date each axis shows (x, y).
fn frame_dated(alt: &str, xt: &[f64], yt: &[f64], xlabel: &str, ylabel: &str, kinds: Kinds) -> Frame {
    let (x0, x1) = (*xt.first().unwrap_or(&0.0), *xt.last().unwrap_or(&1.0));
    let (y0, y1) = (*yt.first().unwrap_or(&0.0), *yt.last().unwrap_or(&1.0));
    let x = Scale { d0: x0, d1: x1, p0: LEFT, p1: WIDTH - RIGHT };
    let y = Scale { d0: y0, d1: y1, p0: HEIGHT - BOTTOM, p1: TOP };
    let mut out = open(alt);
    axes(&mut out, Some((xt, x)), (yt, y), xlabel, ylabel, kinds);
    Frame { out, x, y }
}

/// Draws the axes, ticks and titles. A None x axis is drawn by the caller (categories).
fn axes(out: &mut String, x: Option<(&[f64], Scale)>, y: (&[f64], Scale), xlabel: &str, ylabel: &str, kinds: Kinds) {
    let (yt, ys) = y;
    let base = HEIGHT - BOTTOM;
    let ystep = if yt.len() > 1 { yt[1] - yt[0] } else { 1.0 };
    // The scales, for annotations added later (chart_look).
    let _ = write!(out, "<!--scale:y {} {} {} {}-->", ys.d0, ys.d1, ys.p0, ys.p1);
    if let Some((_, xs)) = x {
        let _ = write!(out, "<!--scale:x {} {} {} {}-->", xs.d0, xs.d1, xs.p0, xs.p1);
    }
    let _ = write!(out, "<g stroke=\"#000\" stroke-width=\"1\" fill=\"none\"><line x1=\"{LEFT}\" y1=\"{TOP}\" x2=\"{LEFT}\" y2=\"{base}\"/><line x1=\"{LEFT}\" y1=\"{base}\" x2=\"{}\" y2=\"{base}\"/>", WIDTH - RIGHT);
    for v in yt {
        let p = ys.at(*v);
        let _ = write!(out, "<line x1=\"{}\" y1=\"{p:.2}\" x2=\"{LEFT}\" y2=\"{p:.2}\"/>", LEFT - 5.0);
    }
    if let Some((xt, xs)) = x {
        for v in xt {
            let p = xs.at(*v);
            let _ = write!(out, "<line x1=\"{p:.2}\" y1=\"{base}\" x2=\"{p:.2}\" y2=\"{}\"/>", base + 5.0);
        }
    }
    out.push_str("</g><g fill=\"#000\">");
    // Long labels on the y axis (8,000,000) would run into the axis title: they get a smaller font, to no less than 9.
    let widest = yt.iter().map(|v| { let (t, b) = label(*v, ystep, kinds.1); text_width(&t).max(b.as_deref().map_or(0.0, text_width)) }).fold(0.0, f64::max);
    let room = LEFT - 9.0 - 26.0;
    let yfont = if widest > room { format!(" font-size=\"{:.1}\"", (13.0 * room / widest).max(9.0)) } else { String::new() };
    for v in yt {
        let (text, below) = label(*v, ystep, kinds.1);
        // Two lines are centred on the tick; the lowest sits above it, clear of the x axis's labels.
        let at = ys.at(*v) - if below.is_none() { 0.0 } else if ys.at(*v) > base - 7.0 { 14.0 } else { 7.0 };
        let _ = write!(out, "<text x=\"{}\" y=\"{at:.2}\" text-anchor=\"end\" dominant-baseline=\"middle\" dy=\"0.35em\"{yfont}>{text}</text>", LEFT - 9.0);
        if let Some(b) = below {
            let _ = write!(out, "<text x=\"{}\" y=\"{:.2}\" text-anchor=\"end\" dominant-baseline=\"middle\" dy=\"0.35em\"{yfont}>{b}</text>", LEFT - 9.0, at + 14.0);
        }
    }
    if let Some((xt, xs)) = x {
        let xstep = if xt.len() > 1 { xt[1] - xt[0] } else { 1.0 };
        for v in xt {
            let (text, below) = label(*v, xstep, kinds.0);
            let text = below.map_or_else(|| text.clone(), |b| if kinds.0 == Some(DateKind::DateTime) && text.contains(':') { format!("{b} {text}") } else { format!("{text}-{b}") });
            // A label centred on a tick near either edge would be cut off: it is set against the edge instead.
            let (p, w) = (xs.at(*v), text_width(&text));
            let (x, anchor) = if p + w / 2.0 > WIDTH - 2.0 { (WIDTH - 2.0, "end") } else if p - w / 2.0 < 2.0 { (2.0, "start") } else { (p, "middle") };
            let _ = write!(out, "<text x=\"{x:.2}\" y=\"{}\" text-anchor=\"{anchor}\">{text}</text>", base + 21.0);
        }
    }
    let _ = write!(out, "<text x=\"{:.2}\" y=\"{}\" text-anchor=\"middle\">{}</text>", (LEFT + WIDTH - RIGHT) / 2.0, HEIGHT - 16.0, esc(xlabel));
    let _ = write!(out, "<text transform=\"translate(20 {:.2}) rotate(-90)\" text-anchor=\"middle\">{}</text>", (TOP + base) / 2.0, esc(ylabel));
    out.push_str("</g>");
}

fn close(mut out: String) -> String {
    out.push_str("</svg>");
    out
}

fn bounds(values: impl Iterator<Item = f64>) -> Option<(f64, f64)> {
    values.filter(|v| v.is_finite()).fold(None, |acc, v| Some(acc.map_or((v, v), |(lo, hi): (f64, f64)| (lo.min(v), hi.max(v)))))
}

/// A histogram: bars from bin edges and counts, with an optional normal curve (mean, SD, n) scaled to the counts.
pub fn histogram(bins: &[(f64, f64, usize)], normal: Option<(f64, f64, usize)>, xlabel: &str, alt: &str, kind: Option<DateKind>) -> String {
    histogram_titled(bins, normal, xlabel, "Frequency", alt, kind)
}

/// [`histogram`] with its own title for the vertical axis.
pub fn histogram_titled(bins: &[(f64, f64, usize)], normal: Option<(f64, f64, usize)>, xlabel: &str, ylabel: &str, alt: &str, kind: Option<DateKind>) -> String {
    let (lo, hi) = (bins.first().map_or(0.0, |b| b.0), bins.last().map_or(1.0, |b| b.1));
    let width = bins.first().map_or(1.0, |b| b.1 - b.0);
    let curve = |x: f64| normal.map_or(0.0, |(m, s, n)| n as f64 * width * (-(x - m).powi(2) / (2.0 * s * s)).exp() / (s * (2.0 * std::f64::consts::PI).sqrt()));
    let top = bins.iter().map(|b| b.2 as f64).fold(0.0, f64::max).max(if normal.is_some() { (0..=60).map(|i| curve(lo + (hi - lo) * i as f64 / 60.0)).fold(0.0, f64::max) } else { 0.0 });
    let xt = ticks_of(kind, lo, hi, if kind.is_some() { 5 } else { 7 });
    // The bars are counts (the curve is scaled to them), so the ticks are whole numbers whatever the axis title says.
    let yt = count_ticks(top.max(1.0), 5);
    let mut fr = frame_dated(alt, &xt, &yt, xlabel, ylabel, (kind, None));
    fr.out.push_str(&format!("<g fill=\"{FILL}\" stroke=\"#000\" stroke-width=\"0.75\">"));
    for (a, b, c) in bins {
        let (x0, x1, y0, y1) = (fr.x.at(*a), fr.x.at(*b), fr.y.at(*c as f64), fr.y.at(0.0));
        let _ = write!(fr.out, "<rect x=\"{x0:.2}\" y=\"{y0:.2}\" width=\"{:.2}\" height=\"{:.2}\"/>", x1 - x0, y1 - y0);
    }
    fr.out.push_str("</g>");
    if normal.is_some() {
        let pts: Vec<String> = (0..=120).map(|i| { let x = xt[0] + (xt[xt.len() - 1] - xt[0]) * i as f64 / 120.0; format!("{:.2},{:.2}", fr.x.at(x), fr.y.at(curve(x))) }).collect();
        let _ = write!(fr.out, "<polyline fill=\"none\" stroke=\"#000\" stroke-width=\"1.5\" points=\"{}\"/>", pts.join(" "));
    }
    close(fr.out)
}

/// One box of a box plot.
pub struct BoxDraw {
    pub label: String,
    pub lower_whisker: f64,
    pub q1: f64,
    pub median: f64,
    pub q3: f64,
    pub upper_whisker: f64,
    pub outliers: Vec<f64>,
}

/// Box plots side by side, one per group: box from Q1 to Q3, median line, whiskers to the most extreme values within
/// 1.5 IQR, circles for values beyond.
pub fn boxplot(boxes: &[BoxDraw], xlabel: &str, ylabel: &str, alt: &str, kind: Option<DateKind>) -> String {
    boxplot_scaled(boxes, xlabel, ylabel, alt, kind, false)
}

/// Box plots on a logarithmic vertical axis, so one extreme value doesn't flatten every box (PS-64). The boxes are the
/// usual ones of the original values; only the axis is stretched. Every value must be above zero.
pub fn boxplot_log(boxes: &[BoxDraw], xlabel: &str, ylabel: &str, alt: &str) -> String {
    boxplot_scaled(boxes, xlabel, ylabel, alt, None, true)
}

fn boxplot_scaled(boxes: &[BoxDraw], xlabel: &str, ylabel: &str, alt: &str, kind: Option<DateKind>, log: bool) -> String {
    // On the log axis every position is drawn at ln(value); the ticks are 1, 2 and 5 times powers of ten.
    let tr = |v: f64| if log { v.ln() } else { v };
    let (lo, hi) = bounds(boxes.iter().flat_map(|b| [b.lower_whisker, b.upper_whisker].into_iter().chain(b.outliers.iter().copied())).map(tr)).unwrap_or((0.0, 1.0));
    let yt = if log { log_ticks(lo, hi) } else { ticks_of(kind, lo, hi, 6) };
    let ys = Scale { d0: yt[0], d1: yt[yt.len() - 1], p0: HEIGHT - BOTTOM, p1: TOP };
    let mut out = open(alt);
    if log {
        // The frame from axes(), with the ticks and their labels (in the original units) drawn here.
        axes(&mut out, None, (&[], ys), xlabel, ylabel, (None, None));
        out.push_str("<g stroke=\"#000\" stroke-width=\"1\">");
        for v in &yt {
            let _ = write!(out, "<line x1=\"{}\" y1=\"{:.2}\" x2=\"{LEFT}\" y2=\"{:.2}\"/>", LEFT - 5.0, ys.at(*v), ys.at(*v));
        }
        out.push_str("</g><g fill=\"#000\">");
        for v in &yt {
            let _ = write!(out, "<text x=\"{}\" y=\"{:.2}\" text-anchor=\"end\" dy=\"0.35em\">{}</text>", LEFT - 9.0, ys.at(*v), value_text(v.exp()));
        }
        out.push_str("</g>");
    } else {
        axes(&mut out, None, (&yt, ys), xlabel, ylabel, (None, kind));
    }
    let at = |v: f64| ys.at(tr(v));
    let slot = (WIDTH - RIGHT - LEFT) / boxes.len().max(1) as f64;
    let half = (slot * 0.3).min(40.0);
    out.push_str("<g stroke=\"#000\" stroke-width=\"1\">");
    for (i, b) in boxes.iter().enumerate() {
        let c = LEFT + slot * (i as f64 + 0.5);
        let (yq1, yq3, ymd, ylo, yhi) = (at(b.q1), at(b.q3), at(b.median), at(b.lower_whisker), at(b.upper_whisker));
        let _ = write!(out, "<line x1=\"{c:.2}\" y1=\"{ylo:.2}\" x2=\"{c:.2}\" y2=\"{yq1:.2}\"/><line x1=\"{c:.2}\" y1=\"{yq3:.2}\" x2=\"{c:.2}\" y2=\"{yhi:.2}\"/>");
        let _ = write!(out, "<line x1=\"{:.2}\" y1=\"{ylo:.2}\" x2=\"{:.2}\" y2=\"{ylo:.2}\"/><line x1=\"{:.2}\" y1=\"{yhi:.2}\" x2=\"{:.2}\" y2=\"{yhi:.2}\"/>", c - half / 2.0, c + half / 2.0, c - half / 2.0, c + half / 2.0);
        let _ = write!(out, "<rect x=\"{:.2}\" y=\"{yq3:.2}\" width=\"{:.2}\" height=\"{:.2}\" fill=\"{FILL}\" data-k=\"{i}\"/>", c - half, 2.0 * half, (yq1 - yq3).max(0.5));
        let _ = write!(out, "<line x1=\"{:.2}\" y1=\"{ymd:.2}\" x2=\"{:.2}\" y2=\"{ymd:.2}\" stroke-width=\"2.5\"/>", c - half, c + half);
        // Outliers that land on the same spot are drawn once, with a title naming the value(s) and, when several cases
        // share the spot, "×n" beside it, so tied outliers aren't hidden (PS-52).
        let mut spots: Vec<(f64, Vec<f64>)> = Vec::new();
        for o in &b.outliers {
            let cy = at(*o);
            match spots.iter_mut().find(|(y, _)| (y - cy).abs() < 1.0) {
                Some((_, vals)) => vals.push(*o),
                None => spots.push((cy, vec![*o])),
            }
        }
        for (cy, vals) in &spots {
            let mut distinct: Vec<f64> = vals.clone();
            distinct.sort_by(f64::total_cmp);
            distinct.dedup();
            let what = distinct.iter().map(|v| value_text(*v)).collect::<Vec<_>>().join(", ");
            let title = if vals.len() > 1 { format!("{what} ({} cases)", vals.len()) } else { what };
            let _ = write!(out, "<circle cx=\"{c:.2}\" cy=\"{cy:.2}\" r=\"3.5\" fill=\"#FFFFFF\"><title>{}</title></circle>", esc(&title));
            if vals.len() > 1 {
                let _ = write!(out, "<text x=\"{:.2}\" y=\"{:.2}\" font-size=\"10\" stroke=\"none\" fill=\"#000\">×{}</text>", c + 6.0, cy + 3.5, vals.len());
            }
        }
        let _ = write!(out, "<line x1=\"{c:.2}\" y1=\"{}\" x2=\"{c:.2}\" y2=\"{}\"/>", HEIGHT - BOTTOM, HEIGHT - BOTTOM + 5.0);
    }
    out.push_str("</g><g fill=\"#000\">");
    for (i, b) in boxes.iter().enumerate() {
        let _ = write!(out, "<text x=\"{:.2}\" y=\"{}\" text-anchor=\"middle\">{}</text>", LEFT + slot * (i as f64 + 0.5), HEIGHT - BOTTOM + 21.0, esc(&b.label));
    }
    out.push_str("</g>");
    close(out)
}

/// Vertical bars for categories, with optional error bars (lower, upper) such as a 95% confidence interval.
pub fn bars(cats: &[(String, f64)], errors: Option<&[(f64, f64)]>, xlabel: &str, ylabel: &str, alt: &str) -> String {
    let top = cats.iter().map(|c| c.1).chain(errors.into_iter().flatten().map(|e| e.1)).filter(|v| v.is_finite()).fold(0.0, f64::max);
    let bottom = cats.iter().map(|c| c.1).chain(errors.into_iter().flatten().map(|e| e.0)).filter(|v| v.is_finite()).fold(0.0, f64::min);
    let yt = ticks(bottom, top.max(bottom + 1e-9), 5);
    let ys = Scale { d0: yt[0], d1: yt[yt.len() - 1], p0: HEIGHT - BOTTOM, p1: TOP };
    let mut out = open(alt);
    axes(&mut out, None, (&yt, ys), xlabel, ylabel, (None, None));
    let slot = (WIDTH - RIGHT - LEFT) / cats.len().max(1) as f64;
    let half = (slot * 0.32).min(46.0);
    out.push_str(&format!("<g fill=\"{FILL}\" stroke=\"#000\" stroke-width=\"0.75\">"));
    for (i, (_, v)) in cats.iter().enumerate() {
        let c = LEFT + slot * (i as f64 + 0.5);
        let (y0, y1) = (ys.at(v.max(0.0)), ys.at(v.min(0.0)));
        let _ = write!(out, "<rect x=\"{:.2}\" y=\"{y0:.2}\" width=\"{:.2}\" height=\"{:.2}\" data-k=\"{i}\"/>", c - half, 2.0 * half, (y1 - y0).max(0.0));
    }
    out.push_str("</g><g stroke=\"#000\" stroke-width=\"1.25\">");
    if let Some(errs) = errors {
        for (i, (lo, hi)) in errs.iter().enumerate() {
            if !(lo.is_finite() && hi.is_finite()) {
                continue;
            }
            let c = LEFT + slot * (i as f64 + 0.5);
            let (a, b) = (ys.at(*lo), ys.at(*hi));
            let _ = write!(out, "<line x1=\"{c:.2}\" y1=\"{a:.2}\" x2=\"{c:.2}\" y2=\"{b:.2}\"/><line x1=\"{:.2}\" y1=\"{a:.2}\" x2=\"{:.2}\" y2=\"{a:.2}\"/><line x1=\"{:.2}\" y1=\"{b:.2}\" x2=\"{:.2}\" y2=\"{b:.2}\"/>", c - 7.0, c + 7.0, c - 7.0, c + 7.0);
        }
    }
    for i in 0..cats.len() {
        let c = LEFT + slot * (i as f64 + 0.5);
        let _ = write!(out, "<line x1=\"{c:.2}\" y1=\"{}\" x2=\"{c:.2}\" y2=\"{}\" stroke-width=\"1\"/>", HEIGHT - BOTTOM, HEIGHT - BOTTOM + 5.0);
    }
    out.push_str("</g><g fill=\"#000\">");
    // Names too wide for their slot (long predictor names, many bars) are slanted, cut to MAX_LABEL characters, and the
    // chart grows downward to make room, so neighbouring names never overlap.
    const MAX_LABEL: usize = 28;
    let width = |t: &str| t.chars().count() as f64 * 7.2;
    let slant = cats.iter().any(|(l, _)| width(l) > slot - 6.0);
    let mut longest: f64 = 0.0;
    for (i, (label, _)) in cats.iter().enumerate() {
        let c = LEFT + slot * (i as f64 + 0.5);
        if slant {
            let shown: String = if label.chars().count() > MAX_LABEL { label.chars().take(MAX_LABEL - 1).collect::<String>() + "…" } else { label.clone() };
            longest = longest.max(width(&shown));
            let _ = write!(out, "<text transform=\"translate({:.2} {:.2}) rotate(-40)\" text-anchor=\"end\">{}</text>", c + 4.0, HEIGHT - BOTTOM + 16.0, esc(&shown));
        } else {
            let _ = write!(out, "<text x=\"{c:.2}\" y=\"{}\" text-anchor=\"middle\">{}</text>", HEIGHT - BOTTOM + 21.0, esc(label));
        }
    }
    out.push_str("</g>");
    if slant {
        // The slanted names reach 0.64 of their length below the axis; the axis title moves below them.
        let extra = (16.0 + 0.643 * longest + 10.0 - (BOTTOM - 30.0)).max(0.0).ceil();
        if extra > 0.0 {
            let h = HEIGHT + extra;
            out = out.replacen(&format!("viewBox=\"0 0 {WIDTH} {HEIGHT}\" width=\"{WIDTH}\" height=\"{HEIGHT}\""), &format!("viewBox=\"0 0 {WIDTH} {h}\" width=\"{WIDTH}\" height=\"{h}\""), 1);
            out = out.replacen(&format!("<rect width=\"{WIDTH}\" height=\"{HEIGHT}\" fill=\"#FFFFFF\"/>"), &format!("<rect width=\"{WIDTH}\" height=\"{h}\" fill=\"#FFFFFF\"/>"), 1);
            let title = |y: f64| format!("<text x=\"{:.2}\" y=\"{y}\" text-anchor=\"middle\">{}</text>", (LEFT + WIDTH - RIGHT) / 2.0, esc(xlabel));
            out = out.replacen(&title(HEIGHT - 16.0), &title(h - 16.0), 1);
        }
    }
    close(out)
}

/// A scatterplot with an optional straight line (intercept, slope) drawn across the x range.
/// Marks already drawn, by the 1-pixel spot they fall on. With many cases most marks land on top of others, and a
/// mark (a circle 6 to 7 pixels across) less than a pixel from one already drawn looks the same: drawing it once keeps
/// a chart of a million cases to a size a page can show, without changing how it looks.
#[derive(Default)]
struct Drawn(std::collections::HashSet<(i64, i64)>);

impl Drawn {
    /// True the first time a spot is seen.
    fn first(&mut self, x: f64, y: f64) -> bool {
        self.0.insert((x.round() as i64, y.round() as i64))
    }
}

/// A line's points in pixels, leaving out each point less than half a pixel from the last one kept (the line looks
/// the same), but always keeping the last.
fn line_points(points: impl IntoIterator<Item = (f64, f64)>) -> String {
    let pts: Vec<(f64, f64)> = points.into_iter().collect();
    let mut out = String::new();
    let mut last: Option<(f64, f64)> = None;
    for (i, &(x, y)) in pts.iter().enumerate() {
        let near = last.is_some_and(|(a, b)| (x - a).abs() < 0.5 && (y - b).abs() < 0.5);
        if !near || i + 1 == pts.len() {
            if !out.is_empty() {
                out.push(' ');
            }
            let _ = write!(out, "{x:.2},{y:.2}");
            last = Some((x, y));
        }
    }
    out
}

pub fn scatter(points: &[(f64, f64)], line: Option<(f64, f64)>, xlabel: &str, ylabel: &str, alt: &str) -> String {
    scatter_dated(points, line, xlabel, ylabel, alt, (None, None))
}

/// [`scatter`], with the kind of date each axis shows.
pub fn scatter_dated(points: &[(f64, f64)], line: Option<(f64, f64)>, xlabel: &str, ylabel: &str, alt: &str, kinds: Kinds) -> String {
    let (x0, x1) = bounds(points.iter().map(|p| p.0)).unwrap_or((0.0, 1.0));
    let (y0, y1) = bounds(points.iter().map(|p| p.1)).unwrap_or((0.0, 1.0));
    let xt = ticks_of(kinds.0, x0, x1, if kinds.0.is_some() { 5 } else { 7 });
    let yt = ticks_of(kinds.1, y0, y1, 6);
    let mut fr = frame_dated(alt, &xt, &yt, xlabel, ylabel, kinds);
    fr.out.push_str("<g fill=\"none\" stroke=\"#000\" stroke-width=\"1\">");
    let mut drawn = Drawn::default();
    for (x, y) in points {
        let (cx, cy) = (fr.x.at(*x), fr.y.at(*y));
        if drawn.first(cx, cy) {
            let _ = write!(fr.out, "<circle cx=\"{cx:.2}\" cy=\"{cy:.2}\" r=\"3.5\"/>");
        }
    }
    fr.out.push_str("</g>");
    if let Some((a, b)) = line {
        let (lx0, lx1) = (xt[0], xt[xt.len() - 1]);
        // Clip the line to the plotting area.
        let (ya, yb) = (a + b * lx0, a + b * lx1);
        let (ylo, yhi) = (yt[0], yt[yt.len() - 1]);
        let clip = |x: f64, y: f64, other: f64| -> (f64, f64) {
            if y < ylo && b != 0.0 { ((ylo - a) / b, ylo) } else if y > yhi && b != 0.0 { ((yhi - a) / b, yhi) } else { let _ = other; (x, y) }
        };
        let (p0, p1) = (clip(lx0, ya, lx1), clip(lx1, yb, lx0));
        let _ = write!(fr.out, "<line x1=\"{:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\" stroke=\"{DARK}\" stroke-width=\"1.75\"/>", fr.x.at(p0.0), fr.y.at(p0.1), fr.x.at(p1.0), fr.y.at(p1.1));
    }
    close(fr.out)
}

/// A scatterplot with either axis, or both, on a logarithmic scale (PS-79): positions at ln(value), ticks at 1, 2 and
/// 5 times powers of ten labelled in the original units. Every value on a log axis must be above zero (the caller
/// checks). No fitted line is drawn: a straight line in the original units is a curve here.
pub fn scatter_log(points: &[(f64, f64)], log_x: bool, log_y: bool, xlabel: &str, ylabel: &str, alt: &str) -> String {
    let tx = |v: f64| if log_x { v.ln() } else { v };
    let ty = |v: f64| if log_y { v.ln() } else { v };
    let (x0, x1) = bounds(points.iter().map(|p| tx(p.0))).unwrap_or((0.0, 1.0));
    let (y0, y1) = bounds(points.iter().map(|p| ty(p.1))).unwrap_or((0.0, 1.0));
    let xt = if log_x { log_ticks(x0, x1) } else { ticks_of(None, x0, x1, 7) };
    let yt = if log_y { log_ticks(y0, y1) } else { ticks_of(None, y0, y1, 6) };
    let xs = Scale { d0: xt[0], d1: xt[xt.len() - 1], p0: LEFT, p1: WIDTH - RIGHT };
    let ys = Scale { d0: yt[0], d1: yt[yt.len() - 1], p0: HEIGHT - BOTTOM, p1: TOP };
    let base = HEIGHT - BOTTOM;
    let mut out = open(alt);
    // The frame from axes(); a log axis's ticks and labels (in the original units) are drawn here.
    axes(&mut out, Some((if log_x { &[] } else { &xt }, xs)), (if log_y { &[] } else { &yt }, ys), xlabel, ylabel, (None, None));
    out.push_str("<g stroke=\"#000\" stroke-width=\"1\">");
    if log_y {
        for v in &yt {
            let _ = write!(out, "<line x1=\"{}\" y1=\"{:.2}\" x2=\"{LEFT}\" y2=\"{:.2}\"/>", LEFT - 5.0, ys.at(*v), ys.at(*v));
        }
    }
    if log_x {
        for v in &xt {
            let _ = write!(out, "<line x1=\"{:.2}\" y1=\"{base}\" x2=\"{:.2}\" y2=\"{}\"/>", xs.at(*v), xs.at(*v), base + 5.0);
        }
    }
    out.push_str("</g><g fill=\"#000\">");
    if log_y {
        for v in &yt {
            let _ = write!(out, "<text x=\"{}\" y=\"{:.2}\" text-anchor=\"end\" dy=\"0.35em\">{}</text>", LEFT - 9.0, ys.at(*v), value_text(v.exp()));
        }
    }
    if log_x {
        for v in &xt {
            let _ = write!(out, "<text x=\"{:.2}\" y=\"{}\" text-anchor=\"middle\">{}</text>", xs.at(*v), base + 21.0, value_text(v.exp()));
        }
    }
    out.push_str("</g><g fill=\"none\" stroke=\"#000\" stroke-width=\"1\">");
    let mut drawn = Drawn::default();
    for (x, y) in points {
        let (cx, cy) = (xs.at(tx(*x)), ys.at(ty(*y)));
        if drawn.first(cx, cy) {
            let _ = write!(out, "<circle cx=\"{cx:.2}\" cy=\"{cy:.2}\" r=\"3.5\"/>");
        }
    }
    out.push_str("</g>");
    close(out)
}

/// A scatterplot with fitted curves over it: each curve is a list of (x, y) points along the x range, drawn with its own
/// dash pattern and named in a legend at the top left. A curve leaving the plotting area is broken there, not stretched.
pub fn scatter_curves(points: &[(f64, f64)], curves: &[(String, Vec<(f64, f64)>)], xlabel: &str, ylabel: &str, alt: &str) -> String {
    curves_chart(points, true, curves, xlabel, ylabel, alt, &[], CurveNames::Legend)
}

/// Curves on axes that span `corners` (which are not drawn): survival, incidence and ROC curves run from 0 to 1 whatever
/// their data reach. Drawing the corners left a stray circle at the top right (PS-168).
pub fn curves_in(corners: &[(f64, f64)], curves: &[(String, Vec<(f64, f64)>)], xlabel: &str, ylabel: &str, alt: &str) -> String {
    curves_chart(corners, false, curves, xlabel, ylabel, alt, &[], CurveNames::Legend)
}

/// Where a chart of curves names them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CurveNames {
    /// A legend box in the corner the curves cross least.
    Legend,
    /// Each curve at its left end; the ten furthest from zero there (coefficient paths, PS-120).
    LeftEnd,
    /// Each curve where it passes the middle of the y axis (or of its own range), with a dot there (item curves, PS-115).
    Middle,
}

/// Curves with dotted vertical marks at given x values, each labeled at the top (λ min and λ 1SE on a cross-validation
/// curve), named as `names` says: many curves are easier to tell apart named on the chart than by a legend of dashes.
pub fn curves_marked(curves: &[(String, Vec<(f64, f64)>)], xlabel: &str, ylabel: &str, alt: &str, vlines: &[(f64, String)], names: CurveNames) -> String {
    curves_chart(&[], false, curves, xlabel, ylabel, alt, vlines, names)
}

#[allow(clippy::too_many_arguments)]
fn curves_chart(points: &[(f64, f64)], draw_points: bool, curves: &[(String, Vec<(f64, f64)>)], xlabel: &str, ylabel: &str, alt: &str, vlines: &[(f64, String)], names: CurveNames) -> String {
    const DASH: [&str; 8] = ["", "6 4", "2 3", "8 3 2 3", "12 4", "1 5", "8 2 2 2 2 2", "4 2"];
    // A curve with no name continues the one before it (the lower ± 1 SE line): same line style, no legend entry.
    let mut style = Vec::with_capacity(curves.len());
    for (k, (name, _)) in curves.iter().enumerate() {
        let next = if name.is_empty() && k > 0 { style[k - 1] } else { style.last().map_or(0, |s| s + 1) };
        style.push(next);
    }
    let named: Vec<usize> = (0..curves.len()).filter(|&k| !curves[k].0.is_empty()).collect();
    // With no points, the curves set the axes.
    let all: Vec<(f64, f64)> = if points.is_empty() { curves.iter().flat_map(|c| c.1.iter().copied()).filter(|p| p.1.is_finite()).collect() } else { points.to_vec() };
    let (x0, x1) = bounds(all.iter().map(|p| p.0)).unwrap_or((0.0, 1.0));
    let (y0, y1) = bounds(all.iter().map(|p| p.1)).unwrap_or((0.0, 1.0));
    let xt = ticks(x0, x1, 7);
    let yt = ticks(y0, y1, 6);
    let (ylo, yhi) = (yt[0], yt[yt.len() - 1]);
    let mut fr = frame(alt, &xt, &yt, xlabel, ylabel);
    fr.out.push_str("<g fill=\"none\" stroke=\"#7A7A7A\" stroke-width=\"1\">");
    let mut drawn = Drawn::default();
    for (x, y) in points.iter().filter(|_| draw_points) {
        let (cx, cy) = (fr.x.at(*x), fr.y.at(*y));
        if drawn.first(cx, cy) {
            let _ = write!(fr.out, "<circle cx=\"{cx:.2}\" cy=\"{cy:.2}\" r=\"3\"/>");
        }
    }
    fr.out.push_str("</g>");
    for (k, (_, pts)) in curves.iter().enumerate() {
        let dash = DASH[style[k] % DASH.len()];
        let dash = if dash.is_empty() { String::new() } else { format!(" stroke-dasharray=\"{dash}\"") };
        let mut run: Vec<String> = Vec::new();
        let flush = |run: &mut Vec<String>, out: &mut String| {
            if run.len() > 1 {
                let _ = write!(out, "<polyline fill=\"none\" stroke=\"#000\" stroke-width=\"1.75\"{dash} points=\"{}\"/>", run.join(" "));
            }
            run.clear();
        };
        for (x, y) in pts {
            if y.is_finite() && *y >= ylo && *y <= yhi && *x >= xt[0] && *x <= xt[xt.len() - 1] {
                run.push(format!("{:.2},{:.2}", fr.x.at(*x), fr.y.at(*y)));
            } else {
                flush(&mut run, &mut fr.out);
            }
        }
        flush(&mut run, &mut fr.out);
    }
    let (px0, px1) = (fr.x.at(xt[0]), fr.x.at(xt[xt.len() - 1]));
    let (pytop, pybot) = (fr.y.at(yhi), fr.y.at(ylo));
    let halo = "paint-order=\"stroke\" stroke=\"#FFFFFF\" stroke-width=\"3\" stroke-linejoin=\"round\"";
    let mut vmarks: Vec<(f64, f64)> = Vec::new();
    let mut last_label: Option<f64> = None;
    for (x, label) in vlines {
        if !x.is_finite() || *x < xt[0] || *x > xt[xt.len() - 1] {
            continue;
        }
        let at = fr.x.at(*x);
        let _ = write!(fr.out, "<line x1=\"{at:.2}\" y1=\"{pytop:.2}\" x2=\"{at:.2}\" y2=\"{pybot:.2}\" stroke=\"#000\" stroke-width=\"1\" stroke-dasharray=\"2 3\"/>");
        // Two marks close together get their labels on two lines.
        let ly = if last_label.is_some_and(|l| (l - at).abs() < 60.0) { pytop + 26.0 } else { pytop + 12.0 };
        last_label = Some(at);
        let _ = write!(fr.out, "<text x=\"{:.2}\" y=\"{ly:.2}\" fill=\"#000\" font-size=\"11\" {halo}>{}</text>", at + 3.0, esc(label));
        for k in 0..=10 {
            vmarks.push((at, pytop + (pybot - pytop) * k as f64 / 10.0));
        }
    }
    if names == CurveNames::Middle && !named.is_empty() {
        // Where each curve crosses the middle of its range, in pixels; a label that would overlap one already placed
        // moves up or down a line at a time, with a leader back to its dot.
        let mut placed: Vec<(f64, f64, f64)> = Vec::new();
        let mut spots: Vec<(f64, f64, &str)> = Vec::new();
        for &k in &named {
            let pts: Vec<(f64, f64)> = curves[k].1.iter().copied().filter(|p| p.1.is_finite() && p.1 >= ylo && p.1 <= yhi && p.0 >= xt[0] && p.0 <= xt[xt.len() - 1]).collect();
            let (lo, hi) = pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |m, p| (m.0.min(p.1), m.1.max(p.1)));
            // The middle of the y axis (P = .5 for right-or-wrong items: the item's location), or of the curve's own
            // range when it never gets there.
            let axis_mid = (ylo + yhi) / 2.0;
            let mid = if lo <= axis_mid && axis_mid <= hi { axis_mid } else { (lo + hi) / 2.0 };
            let cross = pts.windows(2).find(|w| (w[0].1 - mid) * (w[1].1 - mid) <= 0.0 && w[0].1 != w[1].1).map(|w| (w[0].0 + (mid - w[0].1) / (w[1].1 - w[0].1) * (w[1].0 - w[0].0), mid));
            if let Some((x, y)) = cross.or_else(|| pts.get(pts.len() / 2).copied()) {
                spots.push((fr.x.at(x), fr.y.at(y), curves[k].0.as_str()));
            }
        }
        spots.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (x, y, name) in spots {
            let w = 6.5 * name.chars().count() as f64 + 4.0;
            let lx = if x + 6.0 + w > px1 { x - 6.0 - w } else { x + 6.0 };
            let free = |ty: f64| ty - 11.0 >= pytop && ty + 2.0 <= pybot && placed.iter().all(|(ax, ay, aw)| lx + w <= *ax || *ax + aw <= lx || (ty - ay).abs() >= 13.0);
            let ty = [0.0, -13.0, 13.0, -26.0, 26.0, -39.0, 39.0, -52.0, 52.0, -65.0, 65.0].iter().map(|d| y - 4.0 + d).find(|t| free(*t)).unwrap_or(y - 4.0);
            placed.push((lx, ty, w));
            let _ = write!(fr.out, "<circle cx=\"{x:.2}\" cy=\"{y:.2}\" r=\"2.5\" fill=\"#000\"/>");
            if (ty - (y - 4.0)).abs() > 0.5 {
                let _ = write!(fr.out, "<line x1=\"{x:.2}\" y1=\"{y:.2}\" x2=\"{:.2}\" y2=\"{:.2}\" stroke=\"#7A7A7A\" stroke-width=\"0.75\"/>", if lx > x { lx } else { lx + w }, ty - 4.0);
            }
            let _ = write!(fr.out, "<text x=\"{lx:.2}\" y=\"{ty:.2}\" fill=\"#000\" font-size=\"11\" {halo}>{}</text>", esc(name));
        }
    } else if names == CurveNames::LeftEnd && !named.is_empty() {
        // Each curve's left end, in pixels; the ten furthest from zero are named there, spread at least 12 px apart.
        let zero = fr.y.at(0.0_f64.clamp(ylo, yhi));
        let mut ends: Vec<(f64, &str)> = named
            .iter()
            .filter_map(|&k| curves[k].1.iter().find(|p| p.1.is_finite() && p.1 >= ylo && p.1 <= yhi).map(|p| (fr.y.at(p.1), curves[k].0.as_str())))
            .collect();
        ends.sort_by(|a, b| (b.0 - zero).abs().total_cmp(&(a.0 - zero).abs()));
        ends.truncate(10);
        ends.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut ys: Vec<f64> = ends.iter().map(|e| e.0 + 4.0).collect();
        for i in 1..ys.len() {
            ys[i] = ys[i].max(ys[i - 1] + 12.0);
        }
        if let Some(&last) = ys.last() {
            if last > pybot - 2.0 {
                let n = ys.len();
                ys[n - 1] = pybot - 2.0;
                for i in (0..n - 1).rev() {
                    ys[i] = ys[i].min(ys[i + 1] - 12.0);
                }
            }
        }
        for (e, y) in ends.iter().zip(&ys) {
            let _ = write!(fr.out, "<text x=\"{:.2}\" y=\"{y:.2}\" fill=\"#000\" font-size=\"11\" {halo}>{}</text>", px0 + 4.0, esc(e.1));
        }
    } else if !named.is_empty() {
        let width = 44.0 + 7.5 * named.iter().map(|&k| curves[k].0.chars().count()).max().unwrap_or(0) as f64;
        let height = 10.0 + 20.0 * named.len() as f64;
        // The corner the curves (and points) cross least, so the legend covers as little data as it can: top left first,
        // then top right, bottom left, bottom right (PS-168, PS-97, PS-108).
        let (py1, py0) = (pybot, pytop);
        let mut marks: Vec<(f64, f64)> = vmarks.clone();
        for (_, pts) in curves {
            let px: Vec<(f64, f64)> = pts.iter().filter(|p| p.1.is_finite() && p.1 >= ylo && p.1 <= yhi).map(|(x, y)| (fr.x.at(*x), fr.y.at(*y))).collect();
            for w in px.windows(2) {
                for k in 0..8 {
                    let t = k as f64 / 8.0;
                    marks.push((w[0].0 + t * (w[1].0 - w[0].0), w[0].1 + t * (w[1].1 - w[0].1)));
                }
            }
            marks.extend(px.last().copied());
        }
        if draw_points {
            marks.extend(points.iter().map(|(x, y)| (fr.x.at(*x), fr.y.at(*y))));
        }
        let corners = [(px0 + 12.0, py0 + 8.0), ((px1 - 12.0 - width).max(px0), py0 + 8.0), (px0 + 12.0, (py1 - 8.0 - height).max(py0)), ((px1 - 12.0 - width).max(px0), (py1 - 8.0 - height).max(py0))];
        let crossed = |(cx, cy): (f64, f64)| marks.iter().filter(|(x, y)| *x >= cx - 4.0 && *x <= cx + width + 4.0 && *y >= cy - 4.0 && *y <= cy + height + 4.0).count();
        let (lx, ly) = corners.iter().copied().min_by_key(|c| crossed(*c)).unwrap_or(corners[0]);
        let _ = write!(fr.out, "<rect x=\"{lx:.1}\" y=\"{ly:.1}\" width=\"{width:.1}\" height=\"{height:.1}\" fill=\"#FFFFFF\" stroke=\"#000\" stroke-width=\"0.75\"/>");
        for (row, &k) in named.iter().enumerate() {
            let name = &curves[k].0;
            let yy = ly + 15.0 + 20.0 * row as f64;
            let dash = DASH[style[k] % DASH.len()];
            let _ = write!(fr.out, "<line x1=\"{}\" y1=\"{yy}\" x2=\"{}\" y2=\"{yy}\" stroke=\"#000\" stroke-width=\"1.75\"{}/>", lx + 8.0, lx + 34.0, if dash.is_empty() { String::new() } else { format!(" stroke-dasharray=\"{dash}\"") });
            let _ = write!(fr.out, "<text x=\"{}\" y=\"{}\" fill=\"#000\">{}</text>", lx + 40.0, yy + 4.0, esc(name));
        }
    }
    close(fr.out)
}

/// Names written beside points of a chart already drawn, placed by the scales the chart records (half-normal plots
/// name their active effects, PS-178). A name that would crowd the one before moves down a line.
pub fn label_points(svg: &str, labels: &[((f64, f64), String)]) -> String {
    let scale = |axis: char| -> Option<[f64; 4]> {
        let tag = format!("<!--scale:{axis} ");
        let i = svg.find(&tag)? + tag.len();
        let rest = &svg[i..svg[i..].find("-->")? + i];
        let v: Vec<f64> = rest.split_whitespace().filter_map(|t| t.parse().ok()).collect();
        (v.len() == 4).then(|| [v[0], v[1], v[2], v[3]])
    };
    let (Some(xs), Some(ys)) = (scale('x'), scale('y')) else { return svg.to_string() };
    let at = |s: [f64; 4], v: f64| s[2] + (v - s[0]) / (s[1] - s[0]) * (s[3] - s[2]);
    let mut spots: Vec<(f64, f64, &str)> = labels.iter().map(|((x, y), n)| (at(xs, *x), at(ys, *y), n.as_str())).collect();
    spots.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut out = String::from("<g fill=\"#000\" font-size=\"11\" paint-order=\"stroke\" stroke=\"#FFFFFF\" stroke-width=\"3\" stroke-linejoin=\"round\">");
    let mut last = f64::NEG_INFINITY;
    for (x, y, name) in spots {
        let ty = (y + 4.0).max(last + 12.0);
        last = ty;
        let right = x + 8.0 + 6.5 * name.chars().count() as f64 > xs[3];
        let _ = write!(out, "<text x=\"{:.2}\" y=\"{ty:.2}\" text-anchor=\"{}\">{}</text>", if right { x - 7.0 } else { x + 7.0 }, if right { "end" } else { "start" }, esc(name));
    }
    out.push_str("</g>");
    svg.replacen("</svg>", &format!("{out}</svg>"), 1)
}

/// Contour lines of a surface on a grid (`z[row][col]` at `ys[row]`, `xs[col]`), by marching squares, each level
/// labeled once; `mark` puts a cross at a point (a stationary point) when it lies on the plot.
pub fn contour(xs: &[f64], ys: &[f64], z: &[Vec<f64>], levels: &[f64], mark: Option<(f64, f64)>, xlabel: &str, ylabel: &str, alt: &str) -> String {
    let xt = ticks(xs[0], xs[xs.len() - 1], 6);
    let yt = ticks(ys[0], ys[ys.len() - 1], 6);
    let mut fr = frame(alt, &xt, &yt, xlabel, ylabel);
    let halo = "paint-order=\"stroke\" stroke=\"#FFFFFF\" stroke-width=\"3\" stroke-linejoin=\"round\"";
    let mut labels = String::new();
    for &lv in levels {
        let mut segs: Vec<((f64, f64), (f64, f64))> = Vec::new();
        for r in 0..ys.len() - 1 {
            for c in 0..xs.len() - 1 {
                // Corners in order around the cell, and the crossings on its four edges.
                let corner = [(xs[c], ys[r], z[r][c]), (xs[c + 1], ys[r], z[r][c + 1]), (xs[c + 1], ys[r + 1], z[r + 1][c + 1]), (xs[c], ys[r + 1], z[r + 1][c])];
                let mut cross = Vec::new();
                for e in 0..4 {
                    let (a, b) = (corner[e], corner[(e + 1) % 4]);
                    if (a.2 - lv) * (b.2 - lv) < 0.0 {
                        let t = (lv - a.2) / (b.2 - a.2);
                        cross.push((a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1)));
                    }
                }
                if cross.len() >= 2 {
                    segs.push((cross[0], cross[1]));
                }
                if cross.len() == 4 {
                    segs.push((cross[2], cross[3]));
                }
            }
        }
        if segs.is_empty() {
            continue;
        }
        fr.out.push_str("<g stroke=\"#000\" stroke-width=\"1.25\">");
        for (a, b) in &segs {
            let _ = write!(fr.out, "<line x1=\"{:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\"/>", fr.x.at(a.0), fr.y.at(a.1), fr.x.at(b.0), fr.y.at(b.1));
        }
        fr.out.push_str("</g>");
        let (a, b) = segs[segs.len() / 2];
        let _ = write!(labels, "<text x=\"{:.2}\" y=\"{:.2}\" font-size=\"10\" text-anchor=\"middle\" fill=\"#000\" {halo}>{}</text>", fr.x.at((a.0 + b.0) / 2.0), fr.y.at((a.1 + b.1) / 2.0) + 3.0, crate::apa::plain(lv));
    }
    fr.out.push_str(&labels);
    if let Some((mx, my)) = mark {
        if mx >= xt[0] && mx <= xt[xt.len() - 1] && my >= yt[0] && my <= yt[yt.len() - 1] {
            let (px, py) = (fr.x.at(mx), fr.y.at(my));
            let _ = write!(fr.out, "<path d=\"M{:.2} {:.2}L{:.2} {:.2}M{:.2} {:.2}L{:.2} {:.2}\" stroke=\"#000\" stroke-width=\"2\"/>", px - 6.0, py - 6.0, px + 6.0, py + 6.0, px - 6.0, py + 6.0, px + 6.0, py - 6.0);
        }
    }
    close(fr.out)
}

/// A line through points, with an optional diagonal from (0, 0) to (1, 1) (an ROC curve).
pub fn line_xy(points: &[(f64, f64)], diagonal: bool, xlabel: &str, ylabel: &str, alt: &str) -> String {
    let (x0, x1) = bounds(points.iter().map(|p| p.0)).unwrap_or((0.0, 1.0));
    let (y0, y1) = bounds(points.iter().map(|p| p.1)).unwrap_or((0.0, 1.0));
    let xt = ticks(x0.min(0.0), x1.max(if diagonal { 1.0 } else { x1 }), 5);
    let yt = ticks(y0.min(0.0), y1.max(if diagonal { 1.0 } else { y1 }), 5);
    let mut fr = frame(alt, &xt, &yt, xlabel, ylabel);
    if diagonal {
        let _ = write!(fr.out, "<line x1=\"{:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\" stroke=\"{DARK}\" stroke-width=\"1\" stroke-dasharray=\"5 4\"/>", fr.x.at(0.0), fr.y.at(0.0), fr.x.at(1.0), fr.y.at(1.0));
    }
    let pts = line_points(points.iter().map(|(x, y)| (fr.x.at(*x), fr.y.at(*y))));
    let _ = write!(fr.out, "<polyline fill=\"none\" stroke=\"#000\" stroke-width=\"1.75\" points=\"{pts}\"/>");
    close(fr.out)
}

/// A profile plot: categories across, one line (with its own dash pattern and marker) per series, and a legend.
pub fn profile(cats: &[String], series: &[(String, Vec<f64>)], xlabel: &str, ylabel: &str, legend_title: &str, alt: &str) -> String {
    profile_bars(cats, series, None, xlabel, ylabel, legend_title, alt)
}

/// Text split into lines that fit `width` pixels, at spaces, at most `max` lines; the last is cut short with an
/// ellipsis when the rest won't fit.
fn wrap_text(t: &str, width: f64, max: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for w in t.split_whitespace() {
        let next = if cur.is_empty() { w.to_string() } else { format!("{cur} {w}") };
        if text_width(&next) <= width || cur.is_empty() {
            cur = next;
        } else {
            lines.push(std::mem::take(&mut cur));
            cur = w.to_string();
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    if lines.len() > max {
        let rest = lines[max - 1..].join(" ");
        lines.truncate(max - 1);
        lines.push(rest);
    }
    for l in &mut lines {
        if text_width(l) > width {
            let mut c: Vec<char> = l.chars().collect();
            while c.len() > 1 && text_width(&c.iter().collect::<String>()) + 7.3 > width {
                c.pop();
            }
            *l = format!("{}…", c.iter().collect::<String>().trim_end());
        }
    }
    lines
}

/// A profile plot with error bars (lower, upper) around each point, such as a confidence interval of each mean
/// (PS-73). The y axis takes in the bars, lines and markers differ for up to 12 series, and long category labels and
/// legend titles wrap.
pub fn profile_bars(cats: &[String], series: &[(String, Vec<f64>)], bars: Option<&[Vec<(f64, f64)>]>, xlabel: &str, ylabel: &str, legend_title: &str, alt: &str) -> String {
    let (lo, hi) = bounds(series.iter().flat_map(|s| s.1.iter().copied()).chain(bars.into_iter().flatten().flatten().flat_map(|b| [b.0, b.1]))).unwrap_or((0.0, 1.0));
    let yt = ticks(lo, hi, 6);
    let ys = Scale { d0: yt[0], d1: yt[yt.len() - 1], p0: HEIGHT - BOTTOM, p1: TOP };
    let mut out = open(alt);
    axes(&mut out, None, (&yt, ys), xlabel, ylabel, (None, None));
    // Room for the legend as wide as its longest line, so "Random data (95th percentile)" and a long legend title are
    // never cut off at the right edge (PS-128, PS-74).
    // A long legend title wraps (below), so it widens the legend only so far; the series names set the rest.
    let longest = series.iter().map(|s| 32.0 + 7.2 * s.0.chars().count() as f64).fold((7.8 * legend_title.chars().count() as f64).min(160.0), f64::max);
    let legend_w = (longest + 24.0).clamp(130.0, 300.0);
    let right = WIDTH - RIGHT - legend_w;
    let slot = (right - LEFT) / cats.len().max(1) as f64;
    let xc = |i: usize| LEFT + slot * (i as f64 + 0.5);
    // Four dash patterns and three markers: each of the first 12 series gets its own pair, shown in the legend too.
    const DASH: [&str; 4] = ["", "6 4", "2 3", "8 3 2 3"];
    let marker = |out: &mut String, k: usize, cx: f64, cy: f64| {
        let _ = match k % 3 {
            0 => write!(out, "<circle cx=\"{cx:.2}\" cy=\"{cy:.2}\" r=\"4\" fill=\"#000\"/>"),
            1 => write!(out, "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"8\" height=\"8\" fill=\"#FFFFFF\" stroke=\"#000\"/>", cx - 4.0, cy - 4.0),
            _ => write!(out, "<path d=\"M{cx:.2} {:.2} L{:.2} {:.2} L{:.2} {:.2} Z\" fill=\"{FILL}\" stroke=\"#000\"/>", cy - 5.0, cx + 5.0, cy + 4.0, cx - 5.0, cy + 4.0),
        };
    };
    // Series side by side by a few pixels when there are bars, so the bars don't sit on top of each other.
    let nudge = |k: usize| if bars.is_some() && series.len() > 1 { (k as f64 - (series.len() - 1) as f64 / 2.0) * (slot * 0.5 / series.len() as f64).min(6.0) } else { 0.0 };
    if let Some(bars) = bars {
        out.push_str("<g stroke=\"#000\" stroke-width=\"1\">");
        for (k, bs) in bars.iter().enumerate() {
            for (i, (l, h)) in bs.iter().enumerate().filter(|(_, b)| b.0.is_finite() && b.1.is_finite()) {
                let cx = xc(i) + nudge(k);
                let (y0, y1) = (ys.at(*l), ys.at(*h));
                let _ = write!(out, "<line x1=\"{cx:.2}\" y1=\"{y0:.2}\" x2=\"{cx:.2}\" y2=\"{y1:.2}\"/><line x1=\"{:.2}\" y1=\"{y0:.2}\" x2=\"{:.2}\" y2=\"{y0:.2}\"/><line x1=\"{:.2}\" y1=\"{y1:.2}\" x2=\"{:.2}\" y2=\"{y1:.2}\"/>", cx - 4.0, cx + 4.0, cx - 4.0, cx + 4.0);
            }
        }
        out.push_str("</g>");
    }
    for (k, (_, vals)) in series.iter().enumerate() {
        let pts: Vec<String> = vals.iter().enumerate().filter(|(_, v)| v.is_finite()).map(|(i, v)| format!("{:.2},{:.2}", xc(i) + nudge(k), ys.at(*v))).collect();
        let dash = DASH[k % DASH.len()];
        let _ = write!(out, "<polyline fill=\"none\" stroke=\"#000\" stroke-width=\"1.75\"{} points=\"{}\"/>", if dash.is_empty() { String::new() } else { format!(" stroke-dasharray=\"{dash}\"") }, pts.join(" "));
        for (i, v) in vals.iter().enumerate().filter(|(_, v)| v.is_finite()) {
            marker(&mut out, k, xc(i) + nudge(k), ys.at(*v));
        }
    }
    out.push_str("<g stroke=\"#000\" stroke-width=\"1\">");
    for i in 0..cats.len() {
        let _ = write!(out, "<line x1=\"{:.2}\" y1=\"{}\" x2=\"{:.2}\" y2=\"{}\"/>", xc(i), HEIGHT - BOTTOM, xc(i), HEIGHT - BOTTOM + 5.0);
    }
    out.push_str("</g><g fill=\"#000\">");
    // Category labels wrap onto a second line, and are cut short after that, so neighbours never overlap.
    for (i, c) in cats.iter().enumerate() {
        for (li, line) in wrap_text(c, slot - 6.0, 2).iter().enumerate() {
            let _ = write!(out, "<text x=\"{:.2}\" y=\"{}\" text-anchor=\"middle\">{}</text>", xc(i), HEIGHT - BOTTOM + 21.0 + 14.0 * li as f64, esc(line));
        }
    }
    let lx = right + 18.0;
    // A legend title too long for the legend wraps (bold text is a little wider).
    let title_lines = if legend_title.is_empty() { Vec::new() } else { wrap_text(legend_title, (WIDTH - lx - 6.0) / 1.08, 3) };
    for (li, line) in title_lines.iter().enumerate() {
        let _ = write!(out, "<text x=\"{lx}\" y=\"{}\" font-weight=\"bold\">{}</text>", TOP + 12.0 + 15.0 * li as f64, esc(line));
    }
    let below = 15.0 * title_lines.len().saturating_sub(1) as f64;
    for (k, (name, _)) in series.iter().enumerate() {
        let yy = TOP + 34.0 + below + 22.0 * k as f64;
        let dash = DASH[k % DASH.len()];
        let _ = write!(out, "<line x1=\"{lx}\" y1=\"{yy}\" x2=\"{}\" y2=\"{yy}\" stroke=\"#000\" stroke-width=\"1.75\"{}/>", lx + 26.0, if dash.is_empty() { String::new() } else { format!(" stroke-dasharray=\"{dash}\"") });
        marker(&mut out, k, lx + 13.0, yy);
        let _ = write!(out, "<text x=\"{}\" y=\"{}\">{}</text>", lx + 32.0, yy + 4.0, esc(name));
    }
    out.push_str("</g>");
    close(out)
}

/// One row of a forest plot: a study (a square sized by its weight) or a summary (a diamond).
pub struct ForestRow {
    pub label: String,
    pub est: f64,
    pub lo: f64,
    pub hi: f64,
    /// The study's share of the weight (0 to 1); None draws a summary diamond.
    pub weight: Option<f64>,
    /// The values printed at the right, such as "0.42 [0.10, 0.74]".
    pub right: String,
}

/// A forest plot: one row per study with its estimate and interval, summaries as diamonds, a vertical line at the
/// null value. With `exp_ticks` the axis is on the log scale and its ticks are labeled with the exponentiated values
/// (odds and risk ratios).
pub fn forest(rows: &[ForestRow], null: f64, xlabel: &str, right_title: &str, exp_ticks: bool, alt: &str) -> String {
    const ROW: f64 = 22.0;
    const LABELS: f64 = 190.0;
    const VALUES: f64 = 170.0;
    let width = WIDTH;
    let top = TOP + 24.0;
    let base = top + ROW * rows.len() as f64 + 8.0;
    let height = base + 56.0;
    let (lo, hi) = bounds(rows.iter().flat_map(|r| [r.lo, r.hi]).chain([null])).unwrap_or((-1.0, 1.0));
    let xt = if exp_ticks { log_ticks(lo, hi) } else { ticks(lo, hi, 5) };
    let x = Scale { d0: xt[0], d1: xt[xt.len() - 1], p0: LABELS, p1: width - VALUES - 12.0 };
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {height:.0}\" width=\"{width}\" height=\"{height:.0}\" role=\"img\" aria-label=\"{a}\" font-family=\"{FONT}\" font-size=\"13\"><title>{a}</title><rect width=\"{width}\" height=\"{height:.0}\" fill=\"#FFFFFF\"/>",
        a = esc(alt)
    );
    let _ = write!(out, "<g fill=\"#000\"><text x=\"8\" y=\"{TOP:.1}\" dy=\"0.8em\" font-weight=\"bold\">Study</text><text x=\"{:.1}\" y=\"{TOP:.1}\" dy=\"0.8em\" text-anchor=\"end\" font-weight=\"bold\">{}</text></g>", width - 8.0, esc(right_title));
    // The null line and the axis.
    let _ = write!(out, "<g stroke=\"#000\" stroke-width=\"1\"><line x1=\"{:.2}\" y1=\"{top:.1}\" x2=\"{:.2}\" y2=\"{base:.1}\" stroke-dasharray=\"4 3\"/><line x1=\"{:.2}\" y1=\"{base:.1}\" x2=\"{:.2}\" y2=\"{base:.1}\"/>", x.at(null), x.at(null), x.p0, x.p1);
    for v in &xt {
        let _ = write!(out, "<line x1=\"{p:.2}\" y1=\"{base:.1}\" x2=\"{p:.2}\" y2=\"{:.1}\"/>", base + 5.0, p = x.at(*v));
    }
    out.push_str("</g><g fill=\"#000\">");
    let step = if xt.len() > 1 { xt[1] - xt[0] } else { 1.0 };
    for v in &xt {
        let label = if exp_ticks { exp_text(v.exp()) } else { tick_text(*v, step) };
        let _ = write!(out, "<text x=\"{:.2}\" y=\"{:.1}\" text-anchor=\"middle\">{label}</text>", x.at(*v), base + 21.0);
    }
    let _ = write!(out, "<text x=\"{:.2}\" y=\"{:.1}\" text-anchor=\"middle\">{}</text></g>", (x.p0 + x.p1) / 2.0, height - 12.0, esc(xlabel));
    let biggest = rows.iter().filter_map(|r| r.weight).fold(0.0f64, f64::max).max(1e-12);
    for (i, r) in rows.iter().enumerate() {
        let y = top + ROW * (i as f64 + 0.5);
        let bold = if r.weight.is_none() { " font-weight=\"bold\"" } else { "" };
        let _ = write!(out, "<text x=\"8\" y=\"{y:.1}\" dy=\"0.35em\" fill=\"#000\"{bold}>{}</text>", esc(&r.label));
        let _ = write!(out, "<text x=\"{:.1}\" y=\"{y:.1}\" dy=\"0.35em\" text-anchor=\"end\" fill=\"#000\"{bold}>{}</text>", width - 8.0, esc(&r.right));
        let clip = |v: f64| x.at(v.clamp(x.d0, x.d1));
        match r.weight {
            Some(w) => {
                let _ = write!(out, "<line x1=\"{:.2}\" y1=\"{y:.1}\" x2=\"{:.2}\" y2=\"{y:.1}\" stroke=\"#000\" stroke-width=\"1\"/>", clip(r.lo), clip(r.hi));
                let side = 4.0 + 8.0 * (w / biggest).sqrt();
                if r.est >= x.d0 && r.est <= x.d1 {
                    let _ = write!(out, "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"{side:.2}\" height=\"{side:.2}\" fill=\"{DARK}\"/>", x.at(r.est) - side / 2.0, y - side / 2.0);
                }
            }
            None => {
                let _ = write!(out, "<polygon points=\"{:.2},{y:.1} {:.2},{:.1} {:.2},{y:.1} {:.2},{:.1}\" fill=\"{DARK}\" stroke=\"#000\" stroke-width=\"0.75\"/>", clip(r.lo), clip(r.est), y - 7.0, clip(r.hi), clip(r.est), y + 7.0);
            }
        }
    }
    close(out)
}

/// Round values on the ratio scale (0.1, 0.2, 0.5, 1, 2, 5, 10, …) covering [exp(lo), exp(hi)], as their logs.
fn log_ticks(lo: f64, hi: f64) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    for e in -9..=12 {
        for m in [1.0, 2.0, 5.0] {
            let v = m * 10f64.powi(e);
            out.push(v.ln());
        }
    }
    let first = out.iter().rposition(|v| *v <= lo + 1e-12).unwrap_or(0);
    let last = out.iter().position(|v| *v >= hi - 1e-12).unwrap_or(out.len() - 1);
    let mut t = out[first..=last].to_vec();
    // Thin long runs so the labels don't collide.
    while t.len() > 7 {
        t = t.iter().step_by(2).copied().collect();
    }
    if t.len() < 2 {
        t = vec![lo, hi];
    }
    t
}

fn exp_text(v: f64) -> String {
    if v >= 1.0 {
        format!("{}", (v * 10.0).round() / 10.0)
    } else {
        let s = format!("{v:.2}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

/// A funnel plot: each study's effect against its standard error (0 at the top), the summary as a vertical line and
/// the pseudo 95% limits around it; filled-in studies (trim and fill) are hollow.
pub fn funnel(points: &[(f64, f64)], filled: &[(f64, f64)], center: f64, xlabel: &str, alt: &str) -> String {
    let max_se = bounds(points.iter().chain(filled).map(|p| p.1)).map_or(1.0, |b| b.1);
    let yt = ticks(0.0, max_se, 5);
    let ymax = yt[yt.len() - 1];
    let z = 1.959_963_984_540_054;
    let (x0, x1) = bounds(points.iter().chain(filled).map(|p| p.0).chain([center - z * ymax, center + z * ymax])).unwrap_or((-1.0, 1.0));
    let xt = ticks(x0, x1, 6);
    let x = Scale { d0: xt[0], d1: xt[xt.len() - 1], p0: LEFT, p1: WIDTH - RIGHT };
    let y = Scale { d0: 0.0, d1: ymax, p0: TOP, p1: HEIGHT - BOTTOM };
    let mut out = open(alt);
    axes(&mut out, Some((&xt, x)), (&yt, y), xlabel, "Standard error", (None, None));
    let _ = write!(
        out,
        "<g fill=\"none\" stroke=\"#000\" stroke-width=\"1\"><polyline stroke-dasharray=\"4 3\" points=\"{:.2},{:.2} {:.2},{:.2} {:.2},{:.2}\"/><line x1=\"{c:.2}\" y1=\"{:.2}\" x2=\"{c:.2}\" y2=\"{:.2}\"/></g>",
        x.at(center - z * ymax),
        y.at(ymax),
        x.at(center),
        y.at(0.0),
        x.at(center + z * ymax),
        y.at(ymax),
        y.at(0.0),
        y.at(ymax),
        c = x.at(center)
    );
    out.push_str("<g stroke=\"#000\" stroke-width=\"1\">");
    for (v, s) in points {
        let _ = write!(out, "<circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"4\" fill=\"{DARK}\"/>", x.at(*v), y.at(*s));
    }
    for (v, s) in filled {
        let _ = write!(out, "<circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"4\" fill=\"#FFFFFF\"/>", x.at(*v), y.at(*s));
    }
    out.push_str("</g>");
    close(out)
}

/// A node of a decision-tree diagram, numbered as rpart numbers them (children of k are 2k and 2k + 1).
pub struct TreeNode {
    pub id: u64,
    /// The rule for the left branch (internal nodes).
    pub label: String,
    /// The rule for the right branch.
    pub right_label: String,
    /// The node's prediction, as text.
    pub value: String,
    pub n: usize,
    pub leaf: bool,
}

/// A decision tree: nodes as boxes (prediction and n), branches labeled with their rules, leaves along the bottom.
pub fn tree_diagram(nodes: &[TreeNode], alt: &str) -> String {
    const LEVEL: f64 = 96.0;
    // Room for the longest rule on each side of a split, so a left and a right label never run into each other (PS-187).
    let longest = nodes.iter().flat_map(|n| [n.label.chars().count(), n.right_label.chars().count()]).max().unwrap_or(0) as f64;
    let slot = (2.0 * (6.2 * longest + 8.0)).clamp(134.0, 300.0);
    let depth = |id: u64| 63 - id.leading_zeros() as usize;
    let find = |id: u64| nodes.iter().position(|n| n.id == id);
    // Leaves in drawing order (left to right), then each internal node above the middle of its children.
    let mut x: Vec<f64> = vec![0.0; nodes.len()];
    let mut next = 0.0;
    fn place(i: usize, nodes: &[TreeNode], find: &dyn Fn(u64) -> Option<usize>, x: &mut [f64], next: &mut f64) {
        if nodes[i].leaf {
            x[i] = *next;
            *next += 1.0;
            return;
        }
        let (l, r) = (find(2 * nodes[i].id), find(2 * nodes[i].id + 1));
        if let (Some(l), Some(r)) = (l, r) {
            place(l, nodes, find, x, next);
            place(r, nodes, find, x, next);
            x[i] = (x[l] + x[r]) / 2.0;
        } else {
            x[i] = *next;
            *next += 1.0;
        }
    }
    if let Some(root) = find(1) {
        place(root, nodes, &find, &mut x, &mut next);
    }
    let leaves = next.max(1.0);
    let max_depth = nodes.iter().map(|n| depth(n.id)).max().unwrap_or(0) as f64;
    let width = (leaves * slot + 40.0).max(WIDTH);
    let height = TOP + 30.0 + max_depth * LEVEL + 60.0;
    let left_pad = (width - leaves * slot) / 2.0;
    let px = |i: usize| left_pad + (x[i] + 0.5) * slot;
    let py = |id: u64| TOP + 20.0 + depth(id) as f64 * LEVEL;
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width:.0} {height:.0}\" width=\"{width:.0}\" height=\"{height:.0}\" role=\"img\" aria-label=\"{a}\" font-family=\"{FONT}\" font-size=\"11\"><title>{a}</title><rect width=\"{width:.0}\" height=\"{height:.0}\" fill=\"#FFFFFF\"/>",
        a = esc(alt)
    );
    // Branches first, so boxes sit on top.
    out.push_str("<g stroke=\"#000\" stroke-width=\"1\" fill=\"none\">");
    for (i, nd) in nodes.iter().enumerate() {
        if nd.leaf {
            continue;
        }
        for (child, _) in [(2 * nd.id, &nd.label), (2 * nd.id + 1, &nd.right_label)] {
            if let Some(c) = find(child) {
                let _ = write!(out, "<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\"/>", px(i), py(nd.id) + 18.0, px(c), py(child) - 18.0);
            }
        }
    }
    out.push_str("</g><g fill=\"#000\">");
    for (i, nd) in nodes.iter().enumerate() {
        if nd.leaf {
            continue;
        }
        for (child, label, anchor, nudge) in [(2 * nd.id, &nd.label, "end", -4.0), (2 * nd.id + 1, &nd.right_label, "start", 4.0)] {
            if let Some(c) = find(child) {
                // Each label beside its own branch, on its outer side: the left one ends at the branch, the right one
                // starts there.
                let (mx, my) = ((px(i) + px(c)) / 2.0 + nudge, (py(nd.id) + 18.0 + py(child) - 18.0) / 2.0);
                let _ = write!(out, "<text x=\"{mx:.1}\" y=\"{my:.1}\" text-anchor=\"{anchor}\" dy=\"0.35em\" paint-order=\"stroke\" stroke=\"#FFFFFF\" stroke-width=\"3\">{}</text>", esc(label));
            }
        }
    }
    out.push_str("</g>");
    for (i, nd) in nodes.iter().enumerate() {
        let (cx, cy) = (px(i), py(nd.id));
        let w = (slot - 10.0).min(6.4 * nd.value.chars().count().max(8) as f64 + 18.0);
        let fill = if nd.leaf { "#E6E6E6" } else { "#FFFFFF" };
        let _ = write!(
            out,
            "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{w:.1}\" height=\"36\" rx=\"4\" fill=\"{fill}\" stroke=\"#000\" stroke-width=\"1\"/><text x=\"{cx:.1}\" y=\"{:.1}\" text-anchor=\"middle\" fill=\"#000\" font-weight=\"bold\">{}</text><text x=\"{cx:.1}\" y=\"{:.1}\" text-anchor=\"middle\" fill=\"#000\">n = {}</text>",
            cx - w / 2.0,
            cy - 18.0,
            cy - 3.0,
            esc(&nd.value),
            cy + 12.0,
            nd.n
        );
    }
    close(out)
}

/// A control chart: the statistic by sample joined by a line, the center line, and the control limits (dashed, stepped
/// when they vary with the sample size); flagged points are drawn as filled squares.
#[allow(clippy::too_many_arguments)]
pub fn control_chart(points: &[(f64, f64)], center: &[f64], lcl: &[f64], ucl: &[f64], flags: &[bool], xlabel: &str, ylabel: &str, alt: &str) -> String {
    let all = points.iter().map(|p| p.1).chain(lcl.iter().copied()).chain(ucl.iter().copied());
    let (y0, y1) = bounds(all).unwrap_or((0.0, 1.0));
    let pad = (y1 - y0).max(1e-12) * 0.05;
    // Nothing on the chart is below zero (a p chart, a range, a count whose lower limit is cut at 0): the axis stops at 0.
    let low = if y0 >= 0.0 { (y0 - pad).max(0.0) } else { y0 - pad };
    let yt = ticks(low, y1 + pad, 6);
    // The x positions are the samples' numbers (1, 2, … or the days or batches that name them).
    let n = points.len().max(1) as f64;
    let (x0, x1) = match (points.first(), points.last()) {
        (Some(a), Some(b)) if b.0 > a.0 => (a.0, b.0),
        _ => (1.0, n),
    };
    let half = if n > 1.0 { (x1 - x0) / (n - 1.0) / 2.0 } else { 0.5 };
    let xt = ticks(x0, x1, 8);
    let mut fr = frame(alt, &xt, &yt, xlabel, ylabel);
    let step = |vals: &[f64]| -> String {
        let mut s = String::new();
        for (i, v) in vals.iter().enumerate() {
            let x = points.get(i).map_or(i as f64 + 1.0, |p| p.0);
            let _ = write!(s, "{:.2},{:.2} {:.2},{:.2} ", fr.x.at(x - half), fr.y.at(*v), fr.x.at(x + half), fr.y.at(*v));
        }
        s
    };
    let _ = write!(fr.out, "<g fill=\"none\" stroke=\"#000\"><polyline stroke-width=\"1\" points=\"{}\"/><polyline stroke-width=\"1\" stroke-dasharray=\"6 4\" points=\"{}\"/><polyline stroke-width=\"1\" stroke-dasharray=\"6 4\" points=\"{}\"/></g>", step(center), step(lcl), step(ucl));
    let line: Vec<String> = points.iter().map(|(x, y)| format!("{:.2},{:.2}", fr.x.at(*x), fr.y.at(*y))).collect();
    let _ = write!(fr.out, "<polyline fill=\"none\" stroke=\"{DARK}\" stroke-width=\"1.25\" points=\"{}\"/>", line.join(" "));
    fr.out.push_str("<g stroke=\"#000\" stroke-width=\"1\">");
    for (i, (x, y)) in points.iter().enumerate() {
        if flags.get(i).copied().unwrap_or(false) {
            let _ = write!(fr.out, "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"8\" height=\"8\" fill=\"#000\"/>", fr.x.at(*x) - 4.0, fr.y.at(*y) - 4.0);
        } else {
            let _ = write!(fr.out, "<circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"3\" fill=\"#FFFFFF\"/>", fr.x.at(*x), fr.y.at(*y));
        }
    }
    fr.out.push_str("</g>");
    // Labels at the right end of the lines.
    if let (Some(c), Some(l), Some(u)) = (center.last(), lcl.last(), ucl.last()) {
        let xr = WIDTH - RIGHT - 2.0;
        let _ = write!(fr.out, "<g fill=\"#000\" font-size=\"11\" text-anchor=\"end\"><text x=\"{xr:.1}\" y=\"{:.1}\">UCL</text><text x=\"{xr:.1}\" y=\"{:.1}\">CL</text><text x=\"{xr:.1}\" y=\"{:.1}\">LCL</text></g>", fr.y.at(*u) - 4.0, fr.y.at(*c) - 4.0, fr.y.at(*l) - 4.0);
    }
    close(fr.out)
}

/// A CUSUM chart: the upper and lower cumulative sums by sample, the zero line and the decision interval ±h, with
/// signals as filled squares.
#[allow(clippy::too_many_arguments)]
pub fn cusum_chart(upper: &[f64], lower: &[f64], h: f64, up_flags: &[bool], lo_flags: &[bool], xlabel: &str, ylabel: &str, alt: &str) -> String {
    let all = upper.iter().chain(lower).copied().chain([h, -h]);
    let (y0, y1) = bounds(all).unwrap_or((-1.0, 1.0));
    let pad = (y1 - y0).max(1e-12) * 0.05;
    let yt = ticks(y0 - pad, y1 + pad, 6);
    let n = upper.len().max(1) as f64;
    let xt = ticks(1.0, n, 8);
    let mut fr = frame(alt, &xt, &yt, xlabel, ylabel);
    let (xa, xb) = (fr.x.at(0.5), fr.x.at(n + 0.5));
    let _ = write!(
        fr.out,
        "<g fill=\"none\" stroke=\"#000\" stroke-width=\"1\"><line x1=\"{xa:.2}\" x2=\"{xb:.2}\" y1=\"{0:.2}\" y2=\"{0:.2}\"/><line stroke-dasharray=\"6 4\" x1=\"{xa:.2}\" x2=\"{xb:.2}\" y1=\"{1:.2}\" y2=\"{1:.2}\"/><line stroke-dasharray=\"6 4\" x1=\"{xa:.2}\" x2=\"{xb:.2}\" y1=\"{2:.2}\" y2=\"{2:.2}\"/></g>",
        fr.y.at(0.0),
        fr.y.at(h),
        fr.y.at(-h)
    );
    for (vals, flags, dash) in [(upper, up_flags, ""), (lower, lo_flags, " stroke-dasharray=\"3 2\"")] {
        let line: Vec<String> = vals.iter().enumerate().map(|(i, y)| format!("{:.2},{:.2}", fr.x.at(i as f64 + 1.0), fr.y.at(*y))).collect();
        let _ = write!(fr.out, "<polyline fill=\"none\" stroke=\"{DARK}\" stroke-width=\"1.25\"{dash} points=\"{}\"/>", line.join(" "));
        fr.out.push_str("<g stroke=\"#000\" stroke-width=\"1\">");
        for (i, y) in vals.iter().enumerate() {
            let (x, y) = (fr.x.at(i as f64 + 1.0), fr.y.at(*y));
            if flags.get(i).copied().unwrap_or(false) {
                let _ = write!(fr.out, "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"8\" height=\"8\" fill=\"#000\"/>", x - 4.0, y - 4.0);
            } else {
                let _ = write!(fr.out, "<circle cx=\"{x:.2}\" cy=\"{y:.2}\" r=\"3\" fill=\"#FFFFFF\"/>");
            }
        }
        fr.out.push_str("</g>");
    }
    let xr = WIDTH - RIGHT - 2.0;
    let _ = write!(fr.out, "<g fill=\"#000\" font-size=\"11\" text-anchor=\"end\"><text x=\"{xr:.1}\" y=\"{:.1}\">UDB</text><text x=\"{xr:.1}\" y=\"{:.1}\">LDB</text></g>", fr.y.at(h) - 4.0, fr.y.at(-h) + 13.0);
    close(fr.out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_log_box_plot_spreads_the_boxes_and_labels_ticks_in_the_original_units() {
        // One extreme value (250,000) beside boxes near 1,000: on the log axis the boxes keep their height (PS-64).
        let bx = |label: &str, q1: f64, md: f64, q3: f64, out: Vec<f64>| BoxDraw { label: label.into(), lower_whisker: q1 * 0.8, q1, median: md, q3, upper_whisker: q3 * 1.2, outliers: out };
        let boxes = [bx("a", 800.0, 1000.0, 1300.0, vec![250_000.0]), bx("b", 900.0, 1100.0, 1500.0, Vec::new())];
        let svg = boxplot_log(&boxes, "", "Pay (log scale)", "alt");
        // Ticks at 1, 2 and 5 times powers of ten, with thousands separators.
        assert!(svg.contains(">10,000<"), "{svg}");
        let height = |s: &str| -> f64 {
            let i = s.find("data-k=\"0\"").unwrap();
            let rect = &s[s[..i].rfind("<rect").unwrap()..i];
            rect.split("height=\"").nth(1).unwrap().split('"').next().unwrap().parse().unwrap()
        };
        assert!(height(&svg) > 4.0 * height(&boxplot(&boxes, "", "Pay", "alt", None)), "the box is taller on the log axis");
    }

    #[test]
    fn a_profile_plot_shows_intervals_tells_five_lines_apart_and_wraps_long_labels() {
        let cats: Vec<String> = ["Working practice after the first sprint", "Working practice after the second sprint", "Third", "Fourth"].iter().map(|s| s.to_string()).collect();
        let series: Vec<(String, Vec<f64>)> = (0..5).map(|k| (format!("Team {k}"), vec![5.0 + k as f64 * 0.3, 6.0, 6.5, 7.0])).collect();
        let bars: Vec<Vec<(f64, f64)>> = series.iter().map(|s| s.1.iter().map(|m| (m - 1.0, m + 1.0)).collect()).collect();
        let svg = profile_bars(&cats, &series, Some(&bars), "Sprint", "Mean", "Working practice (MAI subscale, team level)", "alt");
        // The legend shows each series' marker as well as its line: Team 0 and Team 4 share a dash but not a marker.
        let between = &svg[svg.find(">Team 3<").unwrap()..svg.find(">Team 4<").unwrap()];
        assert!(between.contains("<rect") && !between.contains("<circle"), "{between}");
        // The bars widen the y axis to take them in (4 − 1 = 4 at the least).
        assert!(svg.contains(">4<") || svg.contains(">3<"), "{svg}");
        // No category line is wider than its slot, and the legend title wraps instead of running off the edge.
        assert!(svg.contains(">Working practice after<") || svg.contains("…"), "{svg}");
        assert!(svg.matches("font-weight=\"bold\"").count() >= 2, "{svg}");
        // The legend leaves the plot most of the width: four categories at least 85 px apart.
        let x_of = |label: &str| -> f64 { let i = svg.find(&format!("text-anchor=\"middle\">{label}<")).unwrap(); let t = &svg[svg[..i].rfind("<text x=\"").unwrap() + 9..]; t[..t.find('"').unwrap()].parse().unwrap() };
        assert!(x_of("Fourth") - x_of("Third") >= 85.0, "{}", x_of("Fourth") - x_of("Third"));
        assert!(!svg.contains(">Working practice (MAI subscale, team level)<"));
    }

    #[test]
    fn clustered_bars_put_a_bar_per_series_in_each_cluster() {
        let cats: Vec<String> = vec!["Control".into(), "Treatment".into()];
        let series: Vec<(String, Vec<f64>)> = vec![("No".into(), vec![30.0, 10.0]), ("Yes".into(), vec![20.0, f64::NAN]), ("Unsure".into(), vec![5.0, 15.0])];
        let svg = clustered_bars(&cats, &series, "Condition", "Frequency", "Uses AI", "alt");
        assert_eq!(svg.matches("data-s=").count(), 5, "the missing cell is left empty");
        assert!(svg.contains(">Uses AI<") && svg.contains(">Unsure<") && svg.contains(">Treatment<"));
        // Shades from light to dark.
        assert!(svg.contains("#E1E1E1") && svg.contains("#323232"), "{svg}");
    }

    #[test]
    fn a_mediation_diagram_labels_every_path() {
        let c = |b: f64, p: f64| PathCoef { b, p };
        let svg = mediation_diagram("Workload", &[("Stress".into(), c(0.4213, 0.001), c(0.3, 0.2)), ("Sleep".into(), c(-0.25, 0.01), c(0.5, 0.0001))], "Burnout", &c(0.1, 0.4), &c(0.35, 0.002), "alt");
        for t in ["a1 = 0.42*", "b1 = 0.3<", "a2 = \u{2212}0.25*", "b2 = 0.5*", "c\u{2032} = 0.1 (c = 0.35*)", ">Stress<", ">Sleep<", ">Workload<", ">Burnout<"] {
            assert!(svg.contains(t), "{t}: {svg}");
        }
        assert_eq!(svg.matches("marker-end").count(), 5);
        let one = mediation_diagram("X", &[("M".into(), c(1.0, 0.0), c(1.0, 0.0))], "Y", &c(0.0, 1.0), &c(1.0, 0.0), "alt");
        assert!(one.contains("a = 1*") && one.contains("b = 1*"), "{one}");
    }

    #[test]
    fn tree_split_labels_sit_on_their_own_sides() {
        // A split with long rules: the left label ends left of the right label's start (PS-187).
        let node = |id: u64, leaf: bool, l: &str, r: &str| TreeNode { id, label: l.into(), right_label: r.into(), value: "Yes".into(), n: 10, leaf };
        let svg = tree_diagram(&[node(1, false, "monthly compensation < 232", "monthly compensation >= 232"), node(2, true, "", ""), node(3, true, "", "")], "alt");
        let at = |label: &str| -> f64 {
            let i = svg.find(&format!(">{label}<")).unwrap();
            let open = svg[..i].rfind("<text x=\"").unwrap();
            svg[open + 9..].split('"').next().unwrap().parse().unwrap()
        };
        let (left_end, right_start) = (at("monthly compensation &lt; 232"), at("monthly compensation &gt;= 232"));
        assert!(left_end < right_start, "{left_end} vs {right_start}");
        assert!(svg.contains("text-anchor=\"end\"") && svg.contains("text-anchor=\"start\""));
    }

    #[test]
    fn marked_curves_share_a_style_and_name_many_paths_directly() {
        // A cross-validation curve: the unnamed lower SE line has the upper one's dash and no legend row of its own,
        // and λ min and λ 1SE are dotted marks with labels.
        let xs: Vec<f64> = (0..=20).map(|i| -4.0 + i as f64 * 0.2).collect();
        let mid: Vec<(f64, f64)> = xs.iter().map(|x| (*x, 1.0 + (x + 2.0).powi(2) / 4.0)).collect();
        let up: Vec<(f64, f64)> = mid.iter().map(|(x, y)| (*x, y + 0.2)).collect();
        let lo: Vec<(f64, f64)> = mid.iter().map(|(x, y)| (*x, y - 0.2)).collect();
        let svg = curves_marked(&[("Deviance".into(), mid), ("± 1 SE".into(), up), ("".into(), lo)], "log λ", "CV deviance", "alt", &[(-2.0, "λ min".into()), (-1.4, "λ 1SE".into())], CurveNames::Legend);
        assert_eq!(svg.matches("stroke-dasharray=\"6 4\"").count(), 3, "upper and lower SE lines and the legend sample share one dash");
        assert!(svg.contains(">λ min</text>") && svg.contains(">λ 1SE</text>"), "{svg}");
        assert_eq!(svg.matches("stroke-dasharray=\"2 3\"").count(), 2, "two dotted marks");
        assert_eq!(svg.matches("fill=\"#FFFFFF\" stroke=\"#000\" stroke-width=\"0.75\"").count(), 1, "one legend box");
        // Coefficient paths of twelve predictors: ten named at their left ends, no legend box.
        let paths: Vec<(String, Vec<(f64, f64)>)> = (0..12).map(|j| (format!("x{j}"), xs.iter().map(|x| (*x, (j as f64 - 5.5) * (-(x + 4.0)).exp())).collect())).collect();
        let svg = curves_marked(&paths, "log λ", "Standardized coefficient", "alt", &[], CurveNames::LeftEnd);
        assert_eq!(svg.matches("fill=\"#FFFFFF\" stroke=\"#000\" stroke-width=\"0.75\"").count(), 0, "no legend box");
        let named = (0..12).filter(|j| svg.contains(&format!(">x{j}</text>"))).count();
        assert_eq!(named, 10, "the ten paths furthest from zero are named");
        assert!(!svg.contains(">x5</text>") && !svg.contains(">x6</text>"), "the two nearest zero are not");
        // Twelve item curves: each named once beside a dot where it crosses its middle, and no legend box.
        let thetas: Vec<f64> = (0..=80).map(|i| -4.0 + i as f64 * 0.1).collect();
        let items: Vec<(String, Vec<(f64, f64)>)> = (0..12).map(|j| (format!("item{j}"), thetas.iter().map(|t| (*t, 1.0 / (1.0 + (-(t - (j as f64 - 6.0) * 0.3)).exp()))).collect())).collect();
        let svg = curves_marked(&items, "Trait", "P(correct)", "alt", &[], CurveNames::Middle);
        assert_eq!(svg.matches("<circle").count(), 12);
        assert!((0..12).all(|j| svg.matches(&format!(">item{j}</text>")).count() == 1), "{svg}");
        assert_eq!(svg.matches("fill=\"#FFFFFF\" stroke=\"#000\" stroke-width=\"0.75\"").count(), 0);
    }

    #[test]
    fn survival_curves_draw_no_corner_dot_and_keep_the_legend_off_them() {
        // A survival curve falls from the top left: the legend goes elsewhere, and the axis corners aren't drawn.
        let curve: Vec<(f64, f64)> = (0..=20).map(|t| (t as f64, (-(t as f64) / 8.0).exp())).collect();
        let svg = curves_in(&[(0.0, 0.0), (20.0, 1.0)], &[("Overall".into(), curve)], "Months", "Survival", "alt");
        assert_eq!(svg.matches("<circle").count(), 0, "{svg}");
        let lx: f64 = svg.split("<rect x=\"").last().unwrap().split('"').next().unwrap().parse().unwrap();
        let ly: f64 = svg.split("<rect x=\"").last().unwrap().split("y=\"").nth(1).unwrap().split('"').next().unwrap().parse().unwrap();
        assert!(lx > LEFT + 12.5 || ly > TOP + 8.5, "the legend stayed at the top left: {lx}, {ly}");
    }

    #[test]
    fn tied_outliers_are_counted_and_titled() {
        let b = BoxDraw { label: "A".into(), lower_whisker: 1.0, q1: 2.0, median: 3.0, q3: 4.0, upper_whisker: 5.0, outliers: vec![12.0, 12.0, 12.0, 20.5] };
        let svg = boxplot(&[b], "", "y", "alt", None);
        assert_eq!(svg.matches("<circle").count(), 2, "{svg}");
        assert!(svg.contains("<title>12 (3 cases)</title>") && svg.contains("×3") && svg.contains("<title>20.5</title>"), "{svg}");
    }

    #[test]
    fn large_numbers_have_separators_and_stay_inside() {
        assert_eq!(thousands("8000000"), "8,000,000");
        assert_eq!(thousands("-12500.5"), "-12,500.5");
        assert_eq!(thousands("2024"), "2024");
        assert_eq!(tick_text(1_200_000.0, 200_000.0), "1,200,000");
        let bins: Vec<(f64, f64, usize)> = (0..6).map(|i| (i as f64 * 200_000.0, (i + 1) as f64 * 200_000.0, 3 + i)).collect();
        let svg = histogram(&bins, None, "comp", "alt", None);
        assert!(svg.contains("text-anchor=\"end\">1,200,000</text>"), "the last label is set against the right edge: {svg}");
        assert!(!svg.contains(">2.5<") && !svg.contains(">7.5<"), "whole-number counts");
    }

    #[test]
    fn ticks_are_round_and_cover_the_range() {
        assert_eq!(ticks(0.0, 10.0, 5), vec![0.0, 2.0, 4.0, 6.0, 8.0, 10.0]);
        assert_eq!(ticks(3.2, 74.7, 7), vec![0.0, 20.0, 40.0, 60.0, 80.0]);
        let t = ticks(0.12, 0.93, 5);
        assert!(t[0] <= 0.12 && *t.last().unwrap() >= 0.93, "{t:?}");
        assert_eq!(tick_text(-2.0, 1.0), "\u{2212}2");
        assert_eq!(tick_text(0.25, 0.25), "0.25");
        assert_eq!(tick_text(0.2, 0.2), "0.2");
    }

    #[test]
    fn labels_are_escaped() {
        let s = scatter(&[(1.0, 2.0), (2.0, 3.0)], Some((1.0, 1.0)), "a<b", "\"y\" & z", "A & B");
        assert!(s.contains("a&lt;b") && s.contains("&quot;y&quot; &amp; z") && s.contains("aria-label=\"A &amp; B\""));
        assert!(s.starts_with("<svg") && s.ends_with("</svg>"));
    }
}

#[cfg(test)]
mod slanted_label_tests {
    #[test]
    fn a_mark_is_drawn_once_per_spot_however_many_cases_share_it() {
        // 100,000 cases on 200 distinct values of x and y.
        let pts: Vec<(f64, f64)> = (0..100_000).map(|i| ((i % 200) as f64, ((i * 7) % 200) as f64)).collect();
        let svg = super::scatter(&pts, None, "x", "y", "test");
        let marks = svg.matches("<circle").count();
        assert!(marks <= 200 * 200 && marks > 100, "{marks} marks");
        assert!(svg.len() < 2_000_000, "{} bytes", svg.len());
        // A few cases: every one is drawn.
        let few = [(1.0, 1.0), (2.0, 5.0), (3.0, 2.0)];
        assert_eq!(super::scatter(&few, None, "x", "y", "t").matches("<circle").count(), 3);
        // A line through many points keeps its ends.
        let line: Vec<(f64, f64)> = (0..=10_000).map(|i| (i as f64 / 10_000.0, (i as f64 / 10_000.0).sqrt())).collect();
        let svg = super::line_xy(&line, true, "x", "y", "roc");
        assert!(svg.len() < 60_000, "{} bytes", svg.len());
    }

    use super::*;

    #[test]
    fn long_bar_names_are_slanted_and_the_chart_grows() {
        let short: Vec<(String, f64)> = vec![("a".into(), 1.0), ("b".into(), 2.0)];
        let s = bars(&short, None, "Predictor", "Importance", "alt");
        assert!(!s.contains("rotate(-40)") && s.contains(&format!("height=\"{HEIGHT}\"")), "{s}");
        let long: Vec<(String, f64)> = (0..8).map(|i| (format!("weekly_hours_of_supervised_study_{i}"), i as f64 + 1.0)).collect();
        let s = bars(&long, None, "Predictor", "Importance", "alt");
        assert_eq!(s.matches("rotate(-40)").count(), 8, "{s}");
        assert!(s.contains("…") && !s.contains(&format!("height=\"{HEIGHT}\"")), "{s}");
        assert!(s.contains(">Predictor</text>") && !s.contains(&format!("y=\"{}\" text-anchor=\"middle\">Predictor", HEIGHT - 16.0)), "the axis title moved down: {s}");
    }
}

/// A density curve (x, density) from zero up, with a rug of the values along the axis when there are few enough to
/// tell apart.
pub fn density(points: &[(f64, f64)], rug: &[f64], xlabel: &str, ylabel: &str, alt: &str, kind: Option<DateKind>) -> String {
    let (x0, x1) = bounds(points.iter().map(|p| p.0)).unwrap_or((0.0, 1.0));
    let top = points.iter().map(|p| p.1).fold(0.0, f64::max);
    let xt = ticks_of(kind, x0, x1, if kind.is_some() { 5 } else { 7 });
    let yt = ticks(0.0, if top > 0.0 { top } else { 1.0 }, 5);
    let mut fr = frame_dated(alt, &xt, &yt, xlabel, ylabel, (kind, None));
    let pts = line_points(points.iter().map(|(x, y)| (fr.x.at(*x), fr.y.at(*y))));
    let _ = write!(fr.out, "<polyline fill=\"none\" stroke=\"#000\" stroke-width=\"1.75\" points=\"{pts}\"/>");
    if !rug.is_empty() && rug.len() <= 2000 {
        let base = HEIGHT - BOTTOM;
        fr.out.push_str("<g stroke=\"#000\" stroke-width=\"0.75\">");
        let mut drawn = Drawn::default();
        for v in rug {
            let p = fr.x.at(*v);
            if drawn.first(p, 0.0) {
                let _ = write!(fr.out, "<line x1=\"{p:.2}\" y1=\"{base}\" x2=\"{p:.2}\" y2=\"{:.2}\"/>", base - 7.0);
            }
        }
        fr.out.push_str("</g>");
    }
    close(fr.out)
}

/// A dot plot: each value as a point above its category, values that fall on the same spot set side by side (as R's
/// stripchart with method "stack" does), so every case is seen.
pub fn strip(groups: &[(String, Vec<f64>)], xlabel: &str, ylabel: &str, alt: &str, kind: Option<DateKind>) -> String {
    let (lo, hi) = bounds(groups.iter().flat_map(|g| g.1.iter().copied())).unwrap_or((0.0, 1.0));
    let yt = ticks_of(kind, lo, hi, 6);
    let ys = Scale { d0: yt[0], d1: yt[yt.len() - 1], p0: HEIGHT - BOTTOM, p1: TOP };
    let mut out = open(alt);
    axes(&mut out, None, (&yt, ys), xlabel, ylabel, (None, kind));
    let slot = (WIDTH - RIGHT - LEFT) / groups.len().max(1) as f64;
    let half = slot * 0.42;
    out.push_str("<g fill=\"#FFFFFF\" stroke=\"#000\" stroke-width=\"1\">");
    for (i, (_, v)) in groups.iter().enumerate() {
        let c = LEFT + slot * (i as f64 + 0.5);
        let _ = write!(out, "<g data-k=\"{i}\">");
        // Points within 2 pixels of height share a row and are set 6 pixels apart, alternating either side.
        let mut rows: std::collections::HashMap<i64, usize> = std::collections::HashMap::new();
        let mut drawn = Drawn::default();
        for y in v {
            let py = ys.at(*y);
            let k = rows.entry((py / 2.0).round() as i64).or_insert(0);
            let off = if *k == 0 { 0.0 } else { 6.0 * (k.div_ceil(2) as f64) * if *k % 2 == 1 { 1.0 } else { -1.0 } };
            *k += 1;
            let px = c + off.clamp(-half, half);
            if drawn.first(px, py) {
                let _ = write!(out, "<circle cx=\"{px:.2}\" cy=\"{py:.2}\" r=\"3\"/>");
            }
        }
        out.push_str("</g>");
    }
    out.push_str("</g><g stroke=\"#000\" stroke-width=\"1\">");
    for i in 0..groups.len() {
        let c = LEFT + slot * (i as f64 + 0.5);
        let _ = write!(out, "<line x1=\"{c:.2}\" y1=\"{}\" x2=\"{c:.2}\" y2=\"{}\"/>", HEIGHT - BOTTOM, HEIGHT - BOTTOM + 5.0);
    }
    out.push_str("</g><g fill=\"#000\">");
    for (i, (name, _)) in groups.iter().enumerate() {
        let _ = write!(out, "<text x=\"{:.2}\" y=\"{}\" text-anchor=\"middle\">{}</text>", LEFT + slot * (i as f64 + 0.5), HEIGHT - BOTTOM + 21.0, esc(name));
    }
    out.push_str("</g>");
    close(out)
}

/// Clustered bars (PS-132): a cluster for each category across, a bar in each cluster for each series, shaded from
/// light to dark grey and named in a legend at the right. A missing value leaves its place empty.
pub fn clustered_bars(cats: &[String], series: &[(String, Vec<f64>)], xlabel: &str, ylabel: &str, legend_title: &str, alt: &str) -> String {
    let vals = || series.iter().flat_map(|s| s.1.iter().copied()).filter(|v| v.is_finite());
    let (top, bottom) = (vals().fold(0.0, f64::max), vals().fold(0.0, f64::min));
    let yt = ticks(bottom, top.max(bottom + 1e-9), 5);
    let ys = Scale { d0: yt[0], d1: yt[yt.len() - 1], p0: HEIGHT - BOTTOM, p1: TOP };
    let mut out = open(alt);
    axes(&mut out, None, (&yt, ys), xlabel, ylabel, (None, None));
    let longest = series.iter().map(|s| 26.0 + text_width(&s.0)).fold((text_width(legend_title) * 1.08).min(160.0), f64::max);
    let legend_w = (longest + 24.0).clamp(110.0, 260.0);
    let right = WIDTH - RIGHT - legend_w;
    let slot = (right - LEFT) / cats.len().max(1) as f64;
    let k = series.len().max(1);
    let bw = (slot * 0.8 / k as f64).min(40.0);
    // Shades from light to dark, so neighbouring bars differ in print.
    let shade = |j: usize| {
        let t = if k == 1 { 0.5 } else { j as f64 / (k - 1) as f64 };
        let g = (225.0 - 175.0 * t).round() as u8;
        format!("#{g:02X}{g:02X}{g:02X}")
    };
    out.push_str("<g stroke=\"#000\" stroke-width=\"0.75\">");
    for (j, (_, v)) in series.iter().enumerate() {
        for (i, y) in v.iter().enumerate().filter(|(_, y)| y.is_finite()) {
            let x0 = LEFT + slot * (i as f64 + 0.5) - bw * k as f64 / 2.0 + bw * j as f64;
            let (y0, y1) = (ys.at(y.max(0.0)), ys.at(y.min(0.0)));
            let _ = write!(out, "<rect x=\"{x0:.2}\" y=\"{y0:.2}\" width=\"{bw:.2}\" height=\"{:.2}\" fill=\"{}\" data-s=\"{j}\" data-k=\"{i}\"/>", (y1 - y0).max(0.0), shade(j));
        }
    }
    for i in 0..cats.len() {
        let c = LEFT + slot * (i as f64 + 0.5);
        let _ = write!(out, "<line x1=\"{c:.2}\" y1=\"{}\" x2=\"{c:.2}\" y2=\"{}\"/>", HEIGHT - BOTTOM, HEIGHT - BOTTOM + 5.0);
    }
    out.push_str("</g><g fill=\"#000\">");
    for (i, c) in cats.iter().enumerate() {
        for (li, line) in wrap_text(c, slot - 6.0, 2).iter().enumerate() {
            let _ = write!(out, "<text x=\"{:.2}\" y=\"{}\" text-anchor=\"middle\">{}</text>", LEFT + slot * (i as f64 + 0.5), HEIGHT - BOTTOM + 21.0 + 14.0 * li as f64, esc(line));
        }
    }
    let lx = right + 18.0;
    let title_lines = if legend_title.is_empty() { Vec::new() } else { wrap_text(legend_title, (WIDTH - lx - 6.0) / 1.08, 3) };
    for (li, line) in title_lines.iter().enumerate() {
        let _ = write!(out, "<text x=\"{lx}\" y=\"{}\" font-weight=\"bold\">{}</text>", TOP + 12.0 + 15.0 * li as f64, esc(line));
    }
    let below = 15.0 * title_lines.len().saturating_sub(1) as f64;
    for (j, (name, _)) in series.iter().enumerate() {
        let yy = TOP + 34.0 + below + 22.0 * j as f64;
        let _ = write!(out, "<rect x=\"{lx}\" y=\"{:.2}\" width=\"16\" height=\"12\" fill=\"{}\" stroke=\"#000\" stroke-width=\"0.75\"/>", yy - 6.0, shade(j));
        for (li, line) in wrap_text(name, WIDTH - lx - 30.0, 1).iter().enumerate() {
            let _ = write!(out, "<text x=\"{}\" y=\"{}\">{}</text>", lx + 24.0, yy + 4.0 + 14.0 * li as f64, esc(line));
        }
    }
    out.push_str("</g>");
    close(out)
}

/// Short vertical ticks at data points of a chart already drawn with numeric axes, such as the censored times on a
/// survival curve (PS-167). The axes' scales are read from the chart itself.
pub fn add_ticks(svg: &str, points: &[(f64, f64)]) -> String {
    let scale = |axis: &str| -> Option<Scale> {
        let tag = format!("<!--scale:{axis} ");
        let i = svg.find(&tag)? + tag.len();
        let v: Vec<f64> = svg[i..svg[i..].find("-->")? + i].split_whitespace().filter_map(|x| x.parse().ok()).collect();
        (v.len() == 4).then(|| Scale { d0: v[0], d1: v[1], p0: v[2], p1: v[3] })
    };
    let (Some(xs), Some(ys)) = (scale("x"), scale("y")) else { return svg.to_string() };
    if points.is_empty() {
        return svg.to_string();
    }
    let mut g = String::from("<g stroke=\"#000\" stroke-width=\"1.25\">");
    for (x, y) in points {
        let (px, py) = (xs.at(*x), ys.at(*y));
        let _ = write!(g, "<line x1=\"{px:.2}\" y1=\"{:.2}\" x2=\"{px:.2}\" y2=\"{:.2}\"/>", py - 4.0, py + 4.0);
    }
    g.push_str("</g>");
    match svg.rfind("</svg>") {
        Some(end) => format!("{}{g}{}", &svg[..end], &svg[end..]),
        None => svg.to_string(),
    }
}

/// Shaded bands on a chart already drawn with numeric axes, such as a survival curve's pointwise confidence interval
/// (PS-167): each band is an outline of (x, y) points, filled light gray and see-through so curves still show.
pub fn add_bands(svg: &str, bands: &[Vec<(f64, f64)>]) -> String {
    let scale = |axis: &str| -> Option<Scale> {
        let tag = format!("<!--scale:{axis} ");
        let i = svg.find(&tag)? + tag.len();
        let v: Vec<f64> = svg[i..svg[i..].find("-->")? + i].split_whitespace().filter_map(|x| x.parse().ok()).collect();
        (v.len() == 4).then(|| Scale { d0: v[0], d1: v[1], p0: v[2], p1: v[3] })
    };
    let (Some(xs), Some(ys)) = (scale("x"), scale("y")) else { return svg.to_string() };
    let mut g = String::from("<g fill=\"#808080\" fill-opacity=\"0.2\" stroke=\"none\">");
    for band in bands.iter().filter(|b| b.len() >= 3) {
        let pts: Vec<String> = band.iter().filter(|p| p.0.is_finite() && p.1.is_finite()).map(|(x, y)| format!("{:.2},{:.2}", xs.at(*x), ys.at(*y))).collect();
        let _ = write!(g, "<polygon points=\"{}\"/>", pts.join(" "));
    }
    g.push_str("</g>");
    // Behind the curves: just after the axes' scale notes, which come before anything is drawn in the plot.
    match svg.find("<!--scale:x ").or_else(|| svg.find("<!--scale:y ")).and_then(|i| svg[i..].find("-->").map(|j| i + j + 3)) {
        Some(at) => format!("{}{g}{}", &svg[..at], &svg[at..]),
        None => svg.replacen("</svg>", &format!("{g}</svg>"), 1),
    }
}

/// One path of a mediation diagram: its coefficient and p value.
pub struct PathCoef {
    pub b: f64,
    pub p: f64,
}

/// A mediation path diagram (PS-107): X at the lower left, Y at the lower right, each mediator above between them,
/// arrows a (X to M) and b (M to Y) labeled with their unstandardized coefficients, and the X-to-Y arrow labeled with
/// the direct effect c′ and, in parentheses, the total effect c. An asterisk marks p < .05.
pub fn mediation_diagram(x: &str, mediators: &[(String, PathCoef, PathCoef)], y: &str, direct: &PathCoef, total: &PathCoef, alt: &str) -> String {
    let star = |c: &PathCoef| format!("{}{}", value_text((c.b * 100.0).round() / 100.0), if c.p < 0.05 { "*" } else { "" });
    let k = mediators.len().max(1);
    let row = 64.0;
    let height = 120.0 + row * k as f64 + 70.0;
    let bw = |t: &str| (text_width(t) + 24.0).clamp(90.0, 220.0);
    let bh = 34.0;
    let base = height - 70.0 - bh;
    let (xw, yw) = (bw(x), bw(y));
    let (xx, yx) = (30.0, WIDTH - 30.0 - yw);
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {WIDTH} {height}\" width=\"{WIDTH}\" height=\"{height}\" role=\"img\" aria-label=\"{a}\" font-family=\"{FONT}\" font-size=\"13\"><title>{a}</title><rect width=\"{WIDTH}\" height=\"{height}\" fill=\"#FFFFFF\"/>",
        a = esc(alt)
    );
    out.push_str("<defs><marker id=\"med-arrow\" viewBox=\"0 0 10 10\" refX=\"10\" refY=\"5\" markerWidth=\"8\" markerHeight=\"8\" orient=\"auto-start-reverse\"><path d=\"M0,0 L10,5 L0,10 z\" fill=\"#000\"/></marker></defs>");
    let mut boxes = String::new();
    let mut lines = String::new();
    let mut labels = String::new();
    let mut put_box = |x0: f64, y0: f64, w: f64, t: &str| {
        let _ = write!(boxes, "<rect x=\"{x0:.2}\" y=\"{y0:.2}\" width=\"{w:.2}\" height=\"{bh}\" fill=\"#FFFFFF\" stroke=\"#000\"/><text x=\"{:.2}\" y=\"{:.2}\" text-anchor=\"middle\" dy=\"0.35em\">{}</text>", x0 + w / 2.0, y0 + bh / 2.0, esc(t));
    };
    put_box(xx, base, xw, x);
    put_box(yx, base, yw, y);
    let label_at = |labels: &mut String, mx: f64, my: f64, t: &str, anchor: &str| {
        let _ = write!(labels, "<text x=\"{mx:.2}\" y=\"{my:.2}\" text-anchor=\"{anchor}\" dy=\"0.35em\" stroke=\"#FFFFFF\" stroke-width=\"4\" paint-order=\"stroke\">{}</text>", esc(t));
    };
    let (xr, yl) = (xx + xw, yx);
    for (i, (name, a, b)) in mediators.iter().enumerate() {
        let w = bw(name);
        let (mx0, my0) = (WIDTH / 2.0 - w / 2.0, 30.0 + row * i as f64);
        put_box(mx0, my0, w, name);
        let (sx, sy, ex, ey) = (xx + xw / 2.0, base, mx0, my0 + bh / 2.0);
        let _ = write!(lines, "<line x1=\"{sx:.2}\" y1=\"{sy:.2}\" x2=\"{ex:.2}\" y2=\"{ey:.2}\" marker-end=\"url(#med-arrow)\"/>");
        let sub = if mediators.len() > 1 { format!("{}", i + 1) } else { String::new() };
        label_at(&mut labels, (sx + ex) / 2.0 - 6.0, (sy + ey) / 2.0, &format!("a{sub} = {}", star(a)), "end");
        let (sx2, sy2, ex2, ey2) = (mx0 + w, my0 + bh / 2.0, yx + yw / 2.0, base);
        let _ = write!(lines, "<line x1=\"{sx2:.2}\" y1=\"{sy2:.2}\" x2=\"{ex2:.2}\" y2=\"{ey2:.2}\" marker-end=\"url(#med-arrow)\"/>");
        label_at(&mut labels, (sx2 + ex2) / 2.0 + 6.0, (sy2 + ey2) / 2.0, &format!("b{sub} = {}", star(b)), "start");
    }
    let cy = base + bh / 2.0;
    let _ = write!(lines, "<line x1=\"{xr:.2}\" y1=\"{cy:.2}\" x2=\"{yl:.2}\" y2=\"{cy:.2}\" marker-end=\"url(#med-arrow)\"/>");
    label_at(&mut labels, (xr + yl) / 2.0, cy + 22.0, &format!("c\u{2032} = {} (c = {})", star(direct), star(total)), "middle");
    let _ = write!(out, "<g stroke=\"#000\" stroke-width=\"1.25\">{lines}</g>{boxes}<g fill=\"#000\">{labels}");
    let _ = write!(out, "<text x=\"30\" y=\"{:.2}\" font-size=\"11\">Unstandardized coefficients. * p &lt; .05. c\u{2032} is the direct effect; c, the total effect.</text></g>", height - 16.0);
    out.push_str("</svg>");
    out
}

/// A line through the mean at each category, in order, with a marker at each and optional error bars (lower, upper).
/// `observed` is the lowest and highest value the means come from: error bars that pass it are cut at the axis, so a
/// 0–10 rating isn't drawn on an axis running to 12 (PS-24).
pub fn means_line(cats: &[(String, f64)], errors: Option<&[(f64, f64)]>, observed: Option<(f64, f64)>, xlabel: &str, ylabel: &str, alt: &str) -> String {
    let (lo, hi) = bounds(cats.iter().map(|c| c.1).chain(errors.into_iter().flatten().flat_map(|e| [e.0, e.1]))).unwrap_or((0.0, 1.0));
    let (lo, hi) = observed.map_or((lo, hi), |(a, b)| (lo.max(a), hi.min(b)));
    let errors: Option<Vec<(f64, f64)>> = errors.map(|e| e.iter().map(|(a, b)| (a.max(lo), b.min(hi))).collect());
    let errors = errors.as_deref();
    let yt = ticks(lo, hi, 6);
    let ys = Scale { d0: yt[0], d1: yt[yt.len() - 1], p0: HEIGHT - BOTTOM, p1: TOP };
    let mut out = open(alt);
    axes(&mut out, None, (&yt, ys), xlabel, ylabel, (None, None));
    let slot = (WIDTH - RIGHT - LEFT) / cats.len().max(1) as f64;
    let xc = |i: usize| LEFT + slot * (i as f64 + 0.5);
    let pts: Vec<String> = cats.iter().enumerate().filter(|(_, c)| c.1.is_finite()).map(|(i, c)| format!("{:.2},{:.2}", xc(i), ys.at(c.1))).collect();
    let _ = write!(out, "<polyline fill=\"none\" stroke=\"#000\" stroke-width=\"1.75\" points=\"{}\"/>", pts.join(" "));
    out.push_str("<g stroke=\"#000\" stroke-width=\"1.25\">");
    if let Some(errs) = errors {
        for (i, (a, b)) in errs.iter().enumerate() {
            if a.is_finite() && b.is_finite() {
                let (pa, pb, c) = (ys.at(*a), ys.at(*b), xc(i));
                let _ = write!(out, "<line x1=\"{c:.2}\" y1=\"{pa:.2}\" x2=\"{c:.2}\" y2=\"{pb:.2}\"/><line x1=\"{:.2}\" y1=\"{pa:.2}\" x2=\"{:.2}\" y2=\"{pa:.2}\"/><line x1=\"{:.2}\" y1=\"{pb:.2}\" x2=\"{:.2}\" y2=\"{pb:.2}\"/>", c - 6.0, c + 6.0, c - 6.0, c + 6.0);
            }
        }
    }
    for i in 0..cats.len() {
        let _ = write!(out, "<line x1=\"{:.2}\" y1=\"{}\" x2=\"{:.2}\" y2=\"{}\" stroke-width=\"1\"/>", xc(i), HEIGHT - BOTTOM, xc(i), HEIGHT - BOTTOM + 5.0);
    }
    out.push_str("</g><g fill=\"#000\">");
    for (i, (_, v)) in cats.iter().enumerate().filter(|(_, c)| c.1.is_finite()) {
        let _ = write!(out, "<circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"4\"/>", xc(i), ys.at(*v));
    }
    // Every category's name when they fit, otherwise every second, third, ... one.
    let widest = cats.iter().map(|c| c.0.chars().count()).max().unwrap_or(1) as f64 * 7.2 + 8.0;
    let every = (widest / slot).ceil().max(1.0) as usize;
    for (i, (name, _)) in cats.iter().enumerate().filter(|(i, _)| i % every == 0) {
        let _ = write!(out, "<text x=\"{:.2}\" y=\"{}\" text-anchor=\"middle\">{}</text>", xc(i), HEIGHT - BOTTOM + 21.0, esc(name));
    }
    out.push_str("</g>");
    close(out)
}

/// A correlation heatmap: one cell per pair, shaded by the size of r (white at 0 to dark grey at 1), with r written in
/// each cell, so neither the shade nor the sign is shown by shading alone. A NaN leaves the cell blank.
pub fn heatmap(names: &[String], r: &[Vec<f64>], alt: &str) -> String {
    let k = names.len().max(1);
    let label_w = (names.iter().map(|n| n.chars().count()).max().unwrap_or(1) as f64 * 7.2).clamp(40.0, 180.0) + 12.0;
    let below = label_w.min(110.0);
    let cell = ((WIDTH - label_w - RIGHT) / k as f64).min((HEIGHT - TOP - below) / k as f64).max(12.0);
    let (w, h) = ((label_w + cell * k as f64 + RIGHT).max(WIDTH).ceil(), (TOP + cell * k as f64 + below + 10.0).ceil());
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" width=\"{w}\" height=\"{h}\" role=\"img\" aria-label=\"{a}\" font-family=\"{FONT}\" font-size=\"13\"><title>{a}</title><rect width=\"{w}\" height=\"{h}\" fill=\"#FFFFFF\"/>",
        a = esc(alt)
    );
    let x0 = label_w;
    let font = (cell * 0.32).clamp(8.0, 13.0);
    for i in 0..k {
        for j in 0..k {
            let v = r.get(i).and_then(|row| row.get(j)).copied().unwrap_or(f64::NAN);
            let (x, y) = (x0 + cell * j as f64, TOP + cell * i as f64);
            // Grey from white (r = 0) to #4D4D4D (|r| = 1); the text turns white on the darker cells.
            let shade = if v.is_finite() { (255.0 - v.abs().min(1.0) * (255.0 - 77.0)).round() as u8 } else { 255 };
            let _ = write!(out, "<rect x=\"{x:.2}\" y=\"{y:.2}\" width=\"{cell:.2}\" height=\"{cell:.2}\" fill=\"#{shade:02X}{shade:02X}{shade:02X}\" stroke=\"#000\" stroke-width=\"0.5\"/>");
            if v.is_finite() {
                let t = if i == j { "1".to_string() } else { crate::apa::no_leading_zero(v, 2) };
                let _ = write!(out, "<text x=\"{:.2}\" y=\"{:.2}\" text-anchor=\"middle\" dominant-baseline=\"middle\" dy=\"0.35em\" font-size=\"{font:.1}\" fill=\"{}\">{}</text>", x + cell / 2.0, y + cell / 2.0, if shade < 150 { "#FFFFFF" } else { "#000" }, esc(&t));
            }
        }
    }
    out.push_str("<g fill=\"#000\">");
    for (i, n) in names.iter().enumerate() {
        let _ = write!(out, "<text x=\"{:.2}\" y=\"{:.2}\" text-anchor=\"end\" dominant-baseline=\"middle\" dy=\"0.35em\">{}</text>", x0 - 8.0, TOP + cell * (i as f64 + 0.5), esc(n));
        let _ = write!(out, "<text transform=\"translate({:.2} {:.2}) rotate(-40)\" text-anchor=\"end\">{}</text>", x0 + cell * (i as f64 + 0.5) + 4.0, TOP + cell * k as f64 + 16.0, esc(n));
    }
    out.push_str("</g>");
    close(out)
}
