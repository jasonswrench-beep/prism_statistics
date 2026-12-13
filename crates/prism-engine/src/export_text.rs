//! Markdown, LaTeX and presentation export of results (OUT-04), written from the same bundles as the .docx and HTML
//! exports (export.rs), so the numbers are the screen's.
//!
//! * **Markdown**: a `.zip` with `output.md` (GitHub-flavoured: pipe tables, `*italic*`, `<sub>`) and its figures as
//!   SVG in `figures/`, each with its alternative text.
//! * **LaTeX**: a `.zip` with `output.tex` (article class with booktabs, graphicx and caption; APA-style tables: label,
//!   title, rules, a note) and its figures as PNG in `figures/`. It compiles with pdflatex.
//! * **Presentation**: one self-contained HTML file of slides, a slide for each result's figure and paragraph and one
//!   for each table, full-window, moved through with Page Down, the arrow keys or the space bar (scroll snapping, no
//!   script), and printed one slide to a landscape page.

use std::io::{Cursor, Write};

use crate::error::{Error, Result};
use crate::export::{cases_line, cell_text, heading_runs, paragraph_heading, runs, Block, Header, Item, Run, STALE};
use crate::result::{Status, Table};

fn zip(files: &[(String, Vec<u8>)]) -> Result<Vec<u8>> {
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let err = |e: zip::result::ZipError| Error::Invalid(format!("The export could not be written: {e}"));
    for (n, b) in files {
        z.start_file(n.as_str(), opt).map_err(err)?;
        z.write_all(b)?;
    }
    Ok(z.finish().map_err(err)?.into_inner())
}

// ---------------------------------------------------------------- Markdown

fn md_esc(s: &str) -> String {
    // Characters Markdown would read as markup in running text; the asterisks the templates use for italics stay.
    s.replace('\\', "\\\\").replace('|', "\\|").replace('<', "&lt;").replace('>', "&gt;").replace('_', "\\_").replace('#', "\\#").replace('[', "\\[").replace(']', "\\]")
}

fn md_runs(r: &[Run]) -> String {
    r.iter().map(|x| if x.italic { format!("*{}*", md_esc(&x.text)) } else if x.sub { format!("<sub>{}</sub>", md_esc(&x.text)) } else { md_esc(&x.text) }).collect()
}

fn md_table(t: &Table, n: usize) -> String {
    let mut s = format!("**Table {n}**\n\n*{}*\n\n", md_esc(&t.title));
    let cols = t.columns.len().max(t.rows.iter().map(Vec::len).max().unwrap_or(0)).max(1);
    let head: Vec<String> = (0..cols).map(|i| t.columns.get(i).map(|c| md_runs(&heading_runs(c))).unwrap_or_default()).collect();
    s += &format!("| {} |\n", head.iter().map(|h| if h.is_empty() { " ".to_string() } else { h.clone() }).collect::<Vec<_>>().join(" | "));
    s += &format!("|{}|\n", (0..cols).map(|i| if i == 0 { " :--- " } else { " :---: " }).collect::<Vec<_>>().join("|"));
    for row in &t.rows {
        let cells: Vec<String> = (0..cols).map(|i| row.get(i).map(|c| md_esc(&cell_text(c))).unwrap_or_default()).collect();
        s += &format!("| {} |\n", cells.join(" | "));
    }
    if !t.footnotes.is_empty() {
        s += &format!("\n*Note.* {}\n", md_esc(&t.footnotes.join(" ")));
    }
    s + "\n"
}

fn md_blocks(bl: &[Block]) -> String {
    bl.iter().map(|b| if b.heading { format!("## {}\n\n", md_esc(&b.text)) } else { format!("{}\n\n", md_runs(&runs(&b.text))) }).collect()
}

/// The results as Markdown with their figures, zipped.
pub fn markdown(header: &Header, items: &[Item]) -> Result<Vec<u8>> {
    let mut s = format!("# {}\n\n", md_esc(&header.title));
    if let Some(src) = &header.source {
        s += &format!("Data: {} · ", md_esc(src));
    }
    s += &format!("Exported {} by PrismStatistics {}\n\n", md_esc(&header.date), env!("CARGO_PKG_VERSION"));
    let mut files = Vec::new();
    let (mut tn, mut fig) = (0, 0);
    for it in items {
        let b = it.bundle;
        s += &md_blocks(&it.before);
        s += &format!("## {}\n\n{}\n\n", md_esc(&b.title), md_esc(&cases_line(b)));
        for note in &it.notes {
            s += &format!("{note}\n\n");
        }
        for c in b.charts.iter().filter(|_| it.parts.charts) {
            fig += 1;
            let name = format!("figures/figure-{fig}.svg");
            s += &format!("**Figure {fig}**\n\n*{}*\n\n![{}]({name})\n\n", md_esc(&c.title), md_esc(&c.alt));
            files.push((name, c.svg.clone().into_bytes()));
        }
        if it.stale {
            s += &format!("> {}\n\n", md_esc(STALE));
        }
        if let Status::Failed { reason } = &b.status {
            s += &format!("> **Not interpreted.** {}\n\n", md_esc(reason));
        }
        for t in b.tables.iter().filter(|_| it.parts.tables) {
            tn += 1;
            s += &md_table(t, tn);
        }
        if it.parts.checks && !b.diagnostics.is_empty() {
            s += "### Checks\n\n";
            for d in &b.diagnostics {
                s += &format!("- **{}:** {}. {}\n", md_esc(&d.title), d.state.words(), md_esc(&d.message));
            }
            s += "\n";
        }
        if let Some(p) = it.paragraph.filter(|_| it.parts.paragraph) {
            s += &format!("### {}\n\n{}\n\n", md_esc(&paragraph_heading(it)), md_runs(&runs(p)));
        }
        if it.parts.method {
            s += &format!("**Method.** {}\n\n", md_esc(&b.method_note));
        }
    }
    s += &md_blocks(&header.after);
    let mut all = vec![("output.md".to_string(), s.into_bytes())];
    all.extend(files);
    zip(&all)
}

// ---------------------------------------------------------------- LaTeX

/// Text with LaTeX's special characters escaped, and the few non-ASCII symbols the results use set as LaTeX.
fn tex_esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => o.push_str("\\textbackslash{}"),
            '&' | '%' | '$' | '#' | '_' | '{' | '}' => {
                o.push('\\');
                o.push(ch);
            }
            '~' => o.push_str("\\textasciitilde{}"),
            '^' => o.push_str("\\textasciicircum{}"),
            '<' => o.push_str("\\textless{}"),
            '>' => o.push_str("\\textgreater{}"),
            '−' => o.push_str("\\textminus{}"),
            '–' => o.push_str("--"),
            '—' => o.push_str("---"),
            '≤' => o.push_str("$\\leq$"),
            '≥' => o.push_str("$\\geq$"),
            '±' => o.push_str("$\\pm$"),
            '×' => o.push_str("$\\times$"),
            '²' => o.push_str("\\textsuperscript{2}"),
            '³' => o.push_str("\\textsuperscript{3}"),
            '√' => o.push_str("$\\surd$"),
            '·' => o.push_str("\\textperiodcentered{}"),
            '‘' | '’' => o.push('\''),
            '“' => o.push_str("``"),
            '”' => o.push_str("''"),
            '…' => o.push_str("\\ldots{}"),
            'α' => o.push_str("$\\alpha$"),
            'β' => o.push_str("$\\beta$"),
            'χ' => o.push_str("$\\chi$"),
            'η' => o.push_str("$\\eta$"),
            'μ' => o.push_str("$\\mu$"),
            'ω' => o.push_str("$\\omega$"),
            'π' => o.push_str("$\\pi$"),
            'ρ' => o.push_str("$\\rho$"),
            'σ' => o.push_str("$\\sigma$"),
            'τ' => o.push_str("$\\tau$"),
            'θ' => o.push_str("$\\theta$"),
            'φ' => o.push_str("$\\phi$"),
            'ε' => o.push_str("$\\varepsilon$"),
            'λ' => o.push_str("$\\lambda$"),
            'Δ' => o.push_str("$\\Delta$"),
            c => o.push(c),
        }
    }
    o
}

fn tex_runs(r: &[Run]) -> String {
    r.iter().map(|x| if x.italic { format!("\\textit{{{}}}", tex_esc(&x.text)) } else if x.sub { format!("\\textsubscript{{{}}}", tex_esc(&x.text)) } else { tex_esc(&x.text) }).collect()
}

fn tex_table(t: &Table) -> String {
    let cols = t.columns.len().max(t.rows.iter().map(Vec::len).max().unwrap_or(0)).max(1);
    let spec: String = (0..cols).map(|i| if i == 0 { 'l' } else { 'c' }).collect();
    let mut s = format!("\\begin{{table}}[htbp]\n\\centering\n\\caption{{{}}}\n\\begin{{tabular}}{{{spec}}}\n\\toprule\n", tex_esc(&t.title));
    s += &(0..cols).map(|i| t.columns.get(i).map(|c| tex_runs(&heading_runs(c))).unwrap_or_default()).collect::<Vec<_>>().join(" & ");
    s += " \\\\\n\\midrule\n";
    for row in &t.rows {
        s += &(0..cols).map(|i| row.get(i).map(|c| tex_esc(&cell_text(c))).unwrap_or_default()).collect::<Vec<_>>().join(" & ");
        s += " \\\\\n";
    }
    s += "\\bottomrule\n\\end{tabular}\n";
    if !t.footnotes.is_empty() {
        s += &format!("\\par\\smallskip\\begin{{minipage}}{{\\linewidth}}\\small\\textit{{Note.}} {}\\end{{minipage}}\n", tex_esc(&t.footnotes.join(" ")));
    }
    s + "\\end{table}\n\n"
}

fn tex_blocks(bl: &[Block]) -> String {
    bl.iter().map(|b| if b.heading { format!("\\section*{{{}}}\n\n", tex_esc(&b.text)) } else { format!("{}\n\n", tex_runs(&runs(&b.text))) }).collect()
}

/// The results as a LaTeX document with its figures (PNG, from `item.images`), zipped.
pub fn latex(header: &Header, items: &[Item]) -> Result<Vec<u8>> {
    let mut s = String::from("% Written by PrismStatistics. Compile with pdflatex output.tex.\n\\documentclass[12pt]{article}\n\\usepackage[T1]{fontenc}\n\\usepackage[utf8]{inputenc}\n\\usepackage{lmodern}\n\\usepackage{textcomp}\n\\usepackage{booktabs}\n\\usepackage{graphicx}\n\\usepackage[margin=1in]{geometry}\n% APA style: a bold label, the title in italics on its own line, above the table or figure.\n\\usepackage[labelfont=bf,textfont=it,labelsep=newline,singlelinecheck=false,justification=raggedright]{caption}\n\\captionsetup[figure]{position=top}\n");
    s += &format!("\\title{{{}}}\n\\author{{}}\n\\date{{{}}}\n\\begin{{document}}\n\\maketitle\n\n", tex_esc(&header.title), tex_esc(&format!("{}{} · PrismStatistics {}", header.source.as_ref().map(|x| format!("Data: {x} · ")).unwrap_or_default(), header.date, env!("CARGO_PKG_VERSION"))));
    let mut files = Vec::new();
    let mut fig = 0;
    for it in items {
        let b = it.bundle;
        s += &tex_blocks(&it.before);
        s += &format!("\\section*{{{}}}\n{}\n\n", tex_esc(&b.title), tex_esc(&cases_line(b)));
        for note in &it.notes {
            s += &format!("{}\n\n", tex_esc(note));
        }
        if it.parts.charts {
            for (i, c) in b.charts.iter().enumerate() {
                let Some(png) = it.images.get(i).filter(|p| !p.is_empty()) else { continue };
                fig += 1;
                let name = format!("figures/figure-{fig}.png");
                s += &format!("\\begin{{figure}}[htbp]\n\\caption{{{}}}\n\\centering\n\\includegraphics[width=0.85\\linewidth]{{{name}}}\n% {}\n\\end{{figure}}\n\n", tex_esc(&c.title), tex_esc(&c.alt).replace('\n', " "));
                files.push((name, png.clone()));
            }
        }
        if it.stale {
            s += &format!("\\textbf{{{}}}\n\n", tex_esc(STALE));
        }
        if let Status::Failed { reason } = &b.status {
            s += &format!("\\textbf{{Not interpreted.}} {}\n\n", tex_esc(reason));
        }
        for t in b.tables.iter().filter(|_| it.parts.tables) {
            s += &tex_table(t);
        }
        if it.parts.checks && !b.diagnostics.is_empty() {
            s += "\\subsection*{Checks}\n\\begin{itemize}\n";
            for d in &b.diagnostics {
                s += &format!("\\item \\textbf{{{}:}} {}. {}\n", tex_esc(&d.title), d.state.words(), tex_esc(&d.message));
            }
            s += "\\end{itemize}\n\n";
        }
        if let Some(p) = it.paragraph.filter(|_| it.parts.paragraph) {
            s += &format!("\\subsection*{{{}}}\n{}\n\n", tex_esc(&paragraph_heading(it)), tex_runs(&runs(p)));
        }
        if it.parts.method {
            s += &format!("\\noindent\\textbf{{Method.}} {}\n\n", tex_esc(&b.method_note));
        }
        s += "\\clearpage\n\n";
    }
    s += &tex_blocks(&header.after);
    s += "\\end{document}\n";
    let mut all = vec![("output.tex".to_string(), s.into_bytes())];
    all.extend(files);
    zip(&all)
}

// ---------------------------------------------------------------- Presentation

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn html_runs(r: &[Run]) -> String {
    r.iter().map(|x| if x.italic { format!("<i>{}</i>", esc(&x.text)) } else if x.sub { format!("<sub>{}</sub>", esc(&x.text)) } else { esc(&x.text) }).collect()
}

/// The results as HTML slides in one file.
pub fn slides(header: &Header, items: &[Item]) -> String {
    let mut s = format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; img-src data:\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<meta name=\"generator\" content=\"PrismStatistics {v}\">\n<title>{t}</title>\n<style>{SLIDE_CSS}</style>\n</head>\n<body>\n<main>\n<section class=\"slide title\" aria-label=\"Title\"><h1>{t}</h1><p>{m}</p><p class=\"hint\">Page Down, the arrow keys or the space bar move through the slides.</p></section>\n",
        v = env!("CARGO_PKG_VERSION"),
        t = esc(&header.title),
        m = esc(&format!("{}Exported {} by PrismStatistics {}", header.source.as_ref().map(|x| format!("Data: {x} · ")).unwrap_or_default(), header.date, env!("CARGO_PKG_VERSION")))
    );
    let mut n = 0;
    let (mut tn, mut fig) = (0, 0);
    let mut slide = |s: &mut String, title: &str, body: String| {
        n += 1;
        *s += &format!("<section class=\"slide\" aria-label=\"Slide {n}\"><h2>{}</h2>{body}</section>\n", esc(title));
    };
    for it in items {
        let b = it.bundle;
        for bl in it.before.iter().filter(|b| b.heading) {
            slide(&mut s, &bl.text, String::new());
        }
        let mut first = format!("<p class=\"meta\">{}</p>", esc(&cases_line(b)));
        for note in &it.notes {
            first += &format!("<p class=\"meta\">{}</p>", esc(note));
        }
        if it.stale {
            first += &format!("<p class=\"warn\">{}</p>", esc(STALE));
        }
        if let Status::Failed { reason } = &b.status {
            first += &format!("<p class=\"warn\"><b>Not interpreted.</b> {}</p>", esc(reason));
        }
        let charts: Vec<_> = b.charts.iter().filter(|_| it.parts.charts).collect();
        if let Some(c) = charts.first() {
            fig += 1;
            first += &format!("<figure><figcaption><b>Figure {fig}</b> <i>{}</i></figcaption>{}</figure>", esc(&c.title), c.svg);
        }
        if let Some(p) = it.paragraph.filter(|_| it.parts.paragraph) {
            first += &format!("<p class=\"para\">{}</p>", html_runs(&runs(p)));
        }
        slide(&mut s, &b.title, first);
        for c in charts.iter().skip(1) {
            fig += 1;
            slide(&mut s, &b.title, format!("<figure><figcaption><b>Figure {fig}</b> <i>{}</i></figcaption>{}</figure>", esc(&c.title), c.svg));
        }
        for t in b.tables.iter().filter(|_| it.parts.tables) {
            tn += 1;
            let mut body = format!("<table><caption><b>Table {tn}</b> <i>{}</i></caption><thead><tr>", esc(&t.title));
            for c in &t.columns {
                body += &format!("<th scope=\"col\">{}</th>", html_runs(&heading_runs(c)));
            }
            body += "</tr></thead><tbody>";
            for row in &t.rows {
                body += "<tr>";
                for (i, c) in row.iter().enumerate() {
                    body += &if i == 0 { format!("<th scope=\"row\">{}</th>", esc(&cell_text(c))) } else { format!("<td>{}</td>", esc(&cell_text(c))) };
                }
                body += "</tr>";
            }
            body += "</tbody></table>";
            if !t.footnotes.is_empty() {
                body += &format!("<p class=\"note\"><i>Note.</i> {}</p>", esc(&t.footnotes.join(" ")));
            }
            slide(&mut s, &b.title, body);
        }
    }
    s + "</main>\n</body>\n</html>\n"
}

const SLIDE_CSS: &str = "html{scroll-snap-type:y mandatory}body{margin:0;background:#fff;color:#1b1b24;font:22px/1.45 Arial,Helvetica,sans-serif}.slide{box-sizing:border-box;min-height:100vh;scroll-snap-align:start;padding:4vh 6vw;display:flex;flex-direction:column;gap:1rem;border-bottom:1px solid #ddd}.slide.title{justify-content:center}h1{font-size:2.4rem;margin:0}h2{font-size:1.6rem;margin:0}.meta,.hint{color:#555;font-size:1rem;margin:0}.warn{background:#fff4e5;border-left:4px solid #b45309;padding:.5rem .75rem}figure{margin:0;flex:1;display:flex;flex-direction:column;min-height:0}figure svg{max-width:100%;max-height:62vh;height:auto;display:block}table{border-collapse:collapse;font-size:1rem}caption{text-align:left;padding-bottom:.5rem}thead th{border-top:2px solid #000;border-bottom:1px solid #000;font-weight:normal;padding:.3rem .7rem}tbody td{padding:.25rem .7rem;text-align:center}tbody th{font-weight:normal;text-align:left;padding:.25rem .7rem}tbody tr:last-child>*{border-bottom:2px solid #000}.note{font-size:.9rem}.para{font-size:1.05rem;background:#f7f6fb;padding:.75rem 1rem;border-radius:8px}@media print{@page{size:landscape;margin:12mm}html{scroll-snap-type:none}.slide{min-height:auto;height:auto;break-after:page;border:none}figure svg{max-height:120mm}}";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::Parts;
    use std::io::Read;

    fn sample() -> crate::result::ResultBundle {
        let (ds, _) = crate::import::read_bytes("d.csv", "d", b"g,y\n1,3\n1,4\n2,6\n2,8\n", None).unwrap();
        crate::analysis::descriptives::run(&ds, &serde_json::from_value(serde_json::json!({ "variables": ["y"] })).unwrap()).unwrap()
    }

    fn items(b: &crate::result::ResultBundle) -> Vec<Item<'_>> {
        vec![Item { bundle: b, paragraph: Some("The mean was *M* = 5.25 (50% & more_)."), stale: false, ai_model: None, images: vec![], parts: Parts { charts: true, tables: true, checks: true, paragraph: true, method: true }, before: vec![], notes: vec![] }]
    }

    fn header() -> Header {
        Header { title: "Study #1: R&D_results".into(), source: Some("d.csv".into()), date: "2026-11-29".into(), after: vec![] }
    }

    fn unzip(bytes: &[u8], name: &str) -> String {
        let mut z = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut s = String::new();
        z.by_name(name).unwrap().read_to_string(&mut s).unwrap();
        s
    }

    #[test]
    fn markdown_has_pipe_tables_and_escapes_markup() {
        let b = sample();
        let md = unzip(&markdown(&header(), &items(&b)).unwrap(), "output.md");
        assert!(md.starts_with("# Study \\#1: R&D\\_results"));
        assert!(md.contains("| :--- |") && md.contains("**Table 1**"));
        assert!(md.contains("*M* = 5.25"), "italics kept: {md}");
    }

    #[test]
    fn latex_escapes_specials_and_uses_booktabs() {
        let b = sample();
        let tex = unzip(&latex(&header(), &items(&b)).unwrap(), "output.tex");
        assert!(tex.contains("\\title{Study \\#1: R\\&D\\_results}"));
        assert!(tex.contains("\\toprule") && tex.contains("\\bottomrule") && tex.contains("\\end{document}"));
        assert!(tex.contains("50\\% \\& more\\_"), "{tex}");
        assert!(tex.contains("\\textit{M}"));
        // Braces balance.
        assert_eq!(tex.matches('{').count() - tex.matches("\\{").count(), tex.matches('}').count() - tex.matches("\\}").count());
    }

    #[test]
    fn slides_are_one_file_with_a_slide_per_table() {
        let b = sample();
        let html = slides(&header(), &items(&b));
        assert_eq!(html.matches("<section class=\"slide").count(), 1 + 1 + b.tables.len());
        assert!(html.contains("scroll-snap") && !html.contains("<script"));
        assert!(html.ends_with("</html>\n"));
    }
}
