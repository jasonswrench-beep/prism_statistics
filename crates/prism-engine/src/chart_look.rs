//! A chart's appearance (CHART-02): category order, colors, font, size, legend and annotations, applied to the SVG a
//! chart function drew, so every chart keeps one drawing and the APA defaults stay what a chart gets unless asked.
//!
//! * **Colors**: greys (the default, so a chart prints), a palette safe for color-blind readers (Okabe and Ito's), or
//!   the user's own colors (#RGB or #RRGGBB only). One color for every mark, or a color for each category (bars,
//!   boxes, dots), with a legend; the category names stay on the axis too, so color is never the only cue.
//! * **Font**: sans serif (Arial, the default), serif or monospaced, at 9 to 20 px.
//! * **Size**: the width in pixels, the height in proportion (the drawing is scaled, so text grows with it).
//! * **Legend**: at the right, at the bottom, or none.
//! * **Annotations**: reference lines at a value of the vertical (or a numeric horizontal) axis, with a label, and
//!   notes placed by their share of the plotting area. Each is described in the alternative text.
//!
//! Chart functions mark what this needs: each category's mark carries `data-k="i"`, and the axes write their scales in
//! a comment (`<!--scale:y d0 d1 p0 p1-->`, and `x` for a numeric horizontal axis).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Palette {
    #[default]
    Grey,
    ColorBlind,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Font {
    #[default]
    Sans,
    Serif,
    Mono,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Legend {
    /// At the right when categories are colored, otherwise none.
    #[default]
    Auto,
    Right,
    Bottom,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Axis {
    #[default]
    Y,
    X,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RefLine {
    #[serde(default)]
    pub axis: Axis,
    pub value: f64,
    #[serde(default)]
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub text: String,
    /// From the left of the plotting area, 0 to 1.
    pub x: f64,
    /// From the bottom of the plotting area, 0 to 1.
    pub y: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Appearance {
    /// Categories in this order (their labels); those not listed follow in their usual order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<String>,
    #[serde(default)]
    pub palette: Palette,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colors: Vec<String>,
    /// A color for each category instead of one for every mark.
    #[serde(default)]
    pub by_category: bool,
    #[serde(default)]
    pub font: Font,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(default)]
    pub legend: Legend,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<RefLine>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<Note>,
}

impl Appearance {
    pub fn is_default(&self) -> bool {
        *self == Appearance::default()
    }
}

const OKABE_ITO: [&str; 8] = ["#0072B2", "#E69F00", "#009E73", "#CC79A7", "#56B4E9", "#D55E00", "#F0E442", "#000000"];
const GREYS: [&str; 6] = ["#BDBDBD", "#636363", "#F0F0F0", "#969696", "#252525", "#D9D9D9"];
const FILL: &str = "#BDBDBD";

fn hex_ok(c: &str) -> bool {
    let h = c.strip_prefix('#').unwrap_or("");
    (h.len() == 3 || h.len() == 6) && h.chars().all(|c| c.is_ascii_hexdigit())
}

/// Checks the settings, with a message for the first that can't be used.
pub fn check(a: &Appearance) -> Result<(), String> {
    if a.palette == Palette::Custom {
        if a.colors.is_empty() {
            return Err("Give at least one color for your own palette, as #RRGGBB.".into());
        }
        if let Some(c) = a.colors.iter().find(|c| !hex_ok(c)) {
            return Err(format!("\"{c}\" isn't a color: write it as #RRGGBB (or #RGB)."));
        }
    }
    if let Some(s) = a.font_size.filter(|s| !(9.0..=20.0).contains(s)) {
        return Err(format!("Use a font size from 9 to 20 px, not {s}."));
    }
    if let Some(w) = a.width.filter(|w| !(320.0..=1600.0).contains(w)) {
        return Err(format!("Use a width from 320 to 1,600 px, not {w}."));
    }
    if a.lines.iter().any(|l| !l.value.is_finite()) {
        return Err("A reference line needs a number.".into());
    }
    if a.notes.iter().any(|n| !(0.0..=1.0).contains(&n.x) || !(0.0..=1.0).contains(&n.y)) {
        return Err("Place a note with shares of the plotting area from 0 to 1.".into());
    }
    if a.lines.len() + a.notes.len() > 20 {
        return Err("Use at most 20 reference lines and notes.".into());
    }
    Ok(())
}

fn colors(a: &Appearance) -> Vec<String> {
    match a.palette {
        Palette::Grey => GREYS.iter().map(|s| s.to_string()).collect(),
        Palette::ColorBlind => OKABE_ITO.iter().map(|s| s.to_string()).collect(),
        Palette::Custom => a.colors.iter().filter(|c| hex_ok(c)).cloned().collect(),
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The four numbers after `<!--scale:{axis} `.
fn scale(svg: &str, axis: char) -> Option<[f64; 4]> {
    let tag = format!("<!--scale:{axis} ");
    let at = svg.find(&tag)? + tag.len();
    let end = at + svg[at..].find("-->")?;
    let v: Vec<f64> = svg[at..end].split(' ').filter_map(|s| s.parse().ok()).collect();
    (v.len() == 4).then(|| [v[0], v[1], v[2], v[3]])
}

fn map(s: [f64; 4], v: f64) -> f64 {
    if s[1] == s[0] {
        return (s[2] + s[3]) / 2.0;
    }
    s[2] + (v - s[0]) / (s[1] - s[0]) * (s[3] - s[2])
}

/// The canvas's width and height, from the root element's viewBox.
fn canvas(svg: &str) -> (f64, f64) {
    let at = svg.find("viewBox=\"0 0 ").map(|i| i + 13).unwrap_or(0);
    let end = at + svg[at..].find('"').unwrap_or(0);
    let v: Vec<f64> = svg[at..end].split(' ').filter_map(|s| s.parse().ok()).collect();
    (v.first().copied().unwrap_or(crate::chart::WIDTH), v.get(1).copied().unwrap_or(crate::chart::HEIGHT))
}

fn resize_canvas(svg: &str, w: f64, h: f64) -> String {
    let (w0, h0) = canvas(svg);
    svg.replacen(&format!("viewBox=\"0 0 {w0} {h0}\" width=\"{w0}\" height=\"{h0}\""), &format!("viewBox=\"0 0 {w} {h}\" width=\"{w}\" height=\"{h}\""), 1)
        .replacen(&format!("<rect width=\"{w0}\" height=\"{h0}\" fill=\"#FFFFFF\"/>"), &format!("<rect width=\"{w}\" height=\"{h}\" fill=\"#FFFFFF\"/>"), 1)
}

/// The chart with its appearance applied, and the sentences the alternative text gains (the annotations, the legend).
pub fn apply(svg: &str, a: &Appearance, categories: &[String]) -> (String, String) {
    let mut out = svg.to_string();
    let mut said = Vec::new();
    let pal = colors(a);
    let colored = a.by_category && categories.len() > 1 && !pal.is_empty();
    // Colors: each category's mark, or every mark.
    for (i, _) in categories.iter().enumerate().rev() {
        let mark = format!(" data-k=\"{i}\"");
        if colored {
            let c = &pal[i % pal.len()];
            out = out.replace(&format!(" fill=\"{FILL}\"{mark}"), &format!(" fill=\"{c}\"")).replace(&mark, &format!(" fill=\"{c}\""));
        } else {
            out = out.replace(&mark, "");
        }
    }
    if !colored && a.palette != Palette::Grey {
        if let Some(c) = pal.first() {
            out = out.replace(&format!("fill=\"{FILL}\""), &format!("fill=\"{c}\""));
        }
    }
    // Font.
    let family = match a.font {
        Font::Sans => None,
        Font::Serif => Some("'Times New Roman', Times, 'Liberation Serif', serif"),
        Font::Mono => Some("Consolas, 'Courier New', 'Liberation Mono', monospace"),
    };
    if let Some(f) = family {
        out = out.replacen("font-family=\"Arial, Helvetica, 'Liberation Sans', sans-serif\"", &format!("font-family=\"{}\"", esc(f)), 1);
    }
    if let Some(s) = a.font_size {
        out = out.replacen(" font-size=\"13\"", &format!(" font-size=\"{s}\""), 1);
    }
    // Annotations, on the plotting area the axes' scales give.
    let mut marks = String::new();
    let ys = scale(&out, 'y');
    let xs = scale(&out, 'x');
    let (w, _) = canvas(&out);
    for l in &a.lines {
        let label = if l.label.trim().is_empty() { String::new() } else { format!(" ({})", l.label.trim()) };
        match (l.axis, ys, xs) {
            (Axis::Y, Some(y), _) => {
                let p = map(y, l.value);
                let (x0, x1) = xs.map_or((78.0, w - 24.0), |x| (x[2], x[3]));
                marks += &format!("<line x1=\"{x0:.2}\" y1=\"{p:.2}\" x2=\"{x1:.2}\" y2=\"{p:.2}\" stroke=\"#000\" stroke-width=\"1\" stroke-dasharray=\"5 4\"/>");
                if !l.label.trim().is_empty() {
                    // A white halo keeps the label readable where it crosses a bar (PS-24).
                    marks += &format!("<text x=\"{:.2}\" y=\"{:.2}\" text-anchor=\"end\" fill=\"#000\" paint-order=\"stroke\" stroke=\"#FFFFFF\" stroke-width=\"4\" stroke-linejoin=\"round\">{}</text>", x1 - 2.0, p - 5.0, esc(l.label.trim()));
                }
                said.push(format!("A dashed reference line marks {} on the vertical axis{label}.", crate::apa::plain(l.value)));
            }
            (Axis::X, _, Some(x)) => {
                let p = map(x, l.value);
                let (y0, y1) = ys.map_or((20.0, 356.0), |y| (y[3], y[2]));
                marks += &format!("<line x1=\"{p:.2}\" y1=\"{y0:.2}\" x2=\"{p:.2}\" y2=\"{y1:.2}\" stroke=\"#000\" stroke-width=\"1\" stroke-dasharray=\"5 4\"/>");
                if !l.label.trim().is_empty() {
                    marks += &format!("<text x=\"{:.2}\" y=\"{:.2}\" fill=\"#000\" paint-order=\"stroke\" stroke=\"#FFFFFF\" stroke-width=\"4\" stroke-linejoin=\"round\">{}</text>", p + 4.0, y0 + 12.0, esc(l.label.trim()));
                }
                said.push(format!("A dashed reference line marks {} on the horizontal axis{label}.", crate::apa::plain(l.value)));
            }
            _ => {}
        }
    }
    if let Some(y) = ys {
        let (x0, x1) = xs.map_or((78.0, w - 24.0), |x| (x[2], x[3]));
        for n in a.notes.iter().filter(|n| !n.text.trim().is_empty()) {
            let px = x0 + n.x * (x1 - x0);
            let py = y[2] + n.y * (y[3] - y[2]);
            marks += &format!("<text x=\"{px:.2}\" y=\"{py:.2}\" fill=\"#000\" text-anchor=\"{}\">{}</text>", if n.x > 0.66 { "end" } else if n.x < 0.33 { "start" } else { "middle" }, esc(n.text.trim()));
            said.push(format!("A note reads \"{}\".", n.text.trim()));
        }
    }
    if !marks.is_empty() {
        out = out.replacen("</svg>", &format!("<g>{marks}</g></svg>"), 1);
    }
    // The legend: swatches with the category names, in new room at the right or the bottom.
    let legend = match a.legend {
        Legend::Auto if colored => Legend::Right,
        Legend::Auto => Legend::None,
        l => l,
    };
    if legend != Legend::None && colored {
        let (w0, h0) = canvas(&out);
        let mut g = String::from("<g fill=\"#000\">");
        match legend {
            Legend::Right => {
                let lx = w0 + 4.0;
                for (i, c) in categories.iter().enumerate() {
                    let yy = 28.0 + 22.0 * i as f64;
                    g += &format!("<rect x=\"{lx}\" y=\"{:.2}\" width=\"14\" height=\"14\" fill=\"{}\" stroke=\"#000\" stroke-width=\"0.75\"/><text x=\"{}\" y=\"{:.2}\">{}</text>", yy - 11.0, pal[i % pal.len()], lx + 20.0, yy, esc(c));
                }
                g += "</g>";
                let longest = categories.iter().map(|c| c.chars().count()).max().unwrap_or(4) as f64 * 7.4;
                out = resize_canvas(&out, (w0 + 30.0 + longest).ceil(), h0.max(40.0 + 22.0 * categories.len() as f64));
            }
            _ => {
                let mut x = 78.0;
                let mut row = 0.0;
                for (i, c) in categories.iter().enumerate() {
                    let wide = 26.0 + c.chars().count() as f64 * 7.4 + 14.0;
                    if x + wide > w0 - 10.0 && x > 78.0 {
                        x = 78.0;
                        row += 1.0;
                    }
                    let yy = h0 + 16.0 + 22.0 * row;
                    g += &format!("<rect x=\"{x:.2}\" y=\"{:.2}\" width=\"14\" height=\"14\" fill=\"{}\" stroke=\"#000\" stroke-width=\"0.75\"/><text x=\"{:.2}\" y=\"{yy:.2}\">{}</text>", yy - 11.0, pal[i % pal.len()], x + 20.0, esc(c));
                    x += wide;
                }
                g += "</g>";
                out = resize_canvas(&out, w0, h0 + 28.0 + 22.0 * row);
            }
        }
        out = out.replacen("</svg>", &format!("{g}</svg>"), 1);
        said.push(format!("The legend gives each category's color: {}.", categories.join(", ")));
    }
    // Size last: the drawing scales to the width asked.
    if let Some(wanted) = a.width {
        let (w0, h0) = canvas(&out);
        let h = (h0 * wanted / w0).round();
        out = out.replacen(&format!(" width=\"{w0}\" height=\"{h0}\" role="), &format!(" width=\"{wanted}\" height=\"{h}\" role="), 1);
    }
    (out, said.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bars() -> String {
        crate::chart::bars(&[("A".into(), 3.0), ("B".into(), 5.0), ("C".into(), 2.0)], None, "Group", "Count", "Bars")
    }

    #[test]
    fn the_defaults_change_nothing_visible() {
        let (svg, said) = apply(&bars(), &Appearance::default(), &["A".into(), "B".into(), "C".into()]);
        assert!(!svg.contains("data-k") && said.is_empty());
        assert!(svg.contains("fill=\"#BDBDBD\""));
    }

    #[test]
    fn colors_fonts_size_lines_and_a_legend_apply() {
        let a: Appearance = serde_json::from_value(serde_json::json!({ "palette": "color_blind", "by_category": true, "font": "serif", "font_size": 15, "width": 960, "lines": [{ "value": 4, "label": "Target" }], "notes": [{ "text": "Pilot", "x": 0.1, "y": 0.9 }] })).unwrap();
        check(&a).unwrap();
        let (svg, said) = apply(&bars(), &a, &["A".into(), "B".into(), "C".into()]);
        for c in ["#0072B2", "#E69F00", "#009E73"] {
            assert!(svg.matches(c).count() >= 2, "{c}: a bar and its swatch");
        }
        assert!(svg.contains("Times New Roman") && svg.contains("font-size=\"15\"") && svg.contains("width=\"960\""));
        assert!(svg.contains("stroke-dasharray=\"5 4\"") && svg.contains(">Target<") && svg.contains(">Pilot<"));
        assert!(said.contains("reference line marks 4") && said.contains("legend"));
        assert!(roxmltree_ok(&svg));
    }

    #[test]
    fn bad_settings_are_refused() {
        let bad = |v: serde_json::Value| check(&serde_json::from_value(v).unwrap()).is_err();
        assert!(bad(serde_json::json!({ "palette": "custom", "colors": ["red"] })));
        assert!(bad(serde_json::json!({ "palette": "custom" })));
        assert!(bad(serde_json::json!({ "font_size": 40 })));
        assert!(bad(serde_json::json!({ "notes": [{ "text": "x", "x": 2, "y": 0 }] })));
        // Text is escaped.
        let a: Appearance = serde_json::from_value(serde_json::json!({ "notes": [{ "text": "<script>", "x": 0.5, "y": 0.5 }] })).unwrap();
        assert!(!apply(&bars(), &a, &[]).0.contains("<script>"));
    }

    /// The SVG is well formed: every element opened is closed.
    fn roxmltree_ok(svg: &str) -> bool {
        roxmltree::Document::parse(svg).is_ok()
    }
}
