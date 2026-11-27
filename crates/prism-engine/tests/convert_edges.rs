//! File › Convert Files with awkward data: no cases, no variables, empty columns, names a format can't take, text at
//! and past a format's limits, extreme numbers and dates at the edges of what each format counts. Each dataset is
//! written to every format PrismStatistics writes and read back by PrismStatistics. With `PRISM_EDGE_OUT=<folder>` the
//! .dta and .xlsx files are also left there for reference/check_convert_edges.R to read in R.

use prism_engine::convert::{target, write, TARGETS};
use prism_engine::dates::DateKind;
use prism_engine::import::read_bytes;
use prism_engine::model::{Measure, ValueLabel};
use prism_engine::{Column, Dataset};

fn num(v: &[Option<f64>]) -> Column {
    Column::Numeric(v.to_vec())
}

fn text(v: &[Option<&str>]) -> Column {
    Column::Text(v.iter().map(|s| s.map(str::to_string)).collect())
}

/// The datasets, by name.
fn cases() -> Vec<(&'static str, Dataset)> {
    let mut out = Vec::new();

    let mut ds = Dataset::new("no cases");
    ds.add_variable("x", num(&[])).unwrap();
    ds.add_variable("t", text(&[])).unwrap();
    ds.add_variable("d", num(&[])).unwrap();
    ds.variables[2].date = Some(DateKind::Date);
    out.push(("nocases", ds));

    out.push(("novariables", Dataset::new("nothing")));

    let mut ds = Dataset::new("empty columns");
    ds.add_variable("x", num(&[None, None, None])).unwrap();
    ds.add_variable("t", text(&[None, Some(""), None])).unwrap();
    ds.add_variable("d", num(&[None, None, None])).unwrap();
    ds.variables[2].date = Some(DateKind::DateTime);
    ds.add_variable("k", num(&[Some(1.0), Some(2.0), Some(3.0)])).unwrap();
    out.push(("empty", ds));

    let mut ds = Dataset::new("names");
    for name in ["str10", "if", "strL", "long", "aé", "a_", "x1234567890123456789012345678901234567890", "x12345678901234567890123456789012345678901", "Ünïcødé"] {
        ds.add_variable(name, num(&[Some(1.0), Some(2.0)])).unwrap();
    }
    out.push(("names", ds));

    let mut ds = Dataset::new("text");
    let at = "a".repeat(2045);
    let past = "b".repeat(2046);
    let wide = "é".repeat(1023); // 2046 bytes in 1023 characters
    ds.add_variable("at_limit", text(&[Some(&at), Some("x")])).unwrap();
    ds.add_variable("past_limit", text(&[Some(&past), None])).unwrap();
    ds.add_variable("wide_chars", text(&[Some(&wide), Some("ü")])).unwrap();
    ds.add_variable("odd", text(&[Some("  spaces  "), Some("<a & \"b\"> 'c' \u{1F600} tab\there\nline")])).unwrap();
    ds.add_variable("cut", text(&[Some("ééé"), Some("€")])).unwrap();
    out.push(("text", ds));

    let mut ds = Dataset::new("numbers");
    ds.add_variable("big", num(&[Some(1e300), Some(-8.98e307), Some(1e15 + 1.0)])).unwrap();
    ds.add_variable("small", num(&[Some(5e-324), Some(-0.0), Some(0.1 + 0.2)])).unwrap();
    ds.add_variable("whole", num(&[Some(9_007_199_254_740_993.0), Some(-1e16), Some(123_456_789_012.0)])).unwrap();
    out.push(("numbers", ds));

    let mut ds = Dataset::new("dates");
    // 1800-01-01, 1899-12-31, 1900-02-28, 1900-03-01, 9999-12-31, 1960-01-01
    ds.add_variable("day", num(&[Some(-61_730.0), Some(-25_568.0), Some(-25_509.0), Some(-25_508.0), Some(2_932_896.0), Some(-3653.0)])).unwrap();
    ds.variables[0].date = Some(DateKind::Date);
    // with milliseconds, before 1900, at the epoch, a leap day
    ds.add_variable("moment", num(&[Some(1_700_000_000.123), Some(-2_300_000_000.0), Some(0.0), Some(951_782_400.5), None, Some(-1.0)])).unwrap();
    ds.variables[1].date = Some(DateKind::DateTime);
    // negative, over a day, zero, fractional seconds
    ds.add_variable("span", num(&[Some(-3600.0), Some(90_000.0), Some(0.0), Some(1.25), Some(86_400.0), None])).unwrap();
    ds.variables[2].date = Some(DateKind::Time);
    out.push(("dates", ds));

    let mut ds = Dataset::new("labels");
    ds.add_variable("q", num(&[Some(1.0), Some(-3.0), Some(99.0), Some(98.0), Some(5.0), None])).unwrap();
    ds.add_variable("t", text(&[Some("a"), Some("b"), Some("c"), Some("d"), Some("e"), Some("f")])).unwrap();
    let q = &mut ds.variables[0];
    q.label = "L".repeat(100);
    q.measure = Measure::Ordinal;
    q.value_labels = vec![
        ValueLabel { value: 5.0, label: "Five".into() },
        ValueLabel { value: 1.0, label: "One".into() },
        ValueLabel { value: -3.0, label: "Minus three".into() },
        ValueLabel { value: 99.0, label: "Refused".into() },
        ValueLabel { value: 98.0, label: "Don't know".into() },
        ValueLabel { value: 2.0, label: "Ü".repeat(200) },
    ];
    q.missing_values = vec![99.0];
    q.missing_ranges = vec![(97.0, 98.0)];
    ds.variables[1].value_labels = vec![ValueLabel { value: 1.0, label: "never used".into() }];
    out.push(("labels", ds));

    let mut ds = Dataset::new("wide");
    for j in 0..800 {
        ds.add_variable(&format!("v{j}"), num(&[Some(j as f64), None])).unwrap();
    }
    out.push(("wide", ds));

    out
}

/// Whether `back` holds what `wrote` held, allowing for what the format can't keep and says so in its notes or by its
/// nature: an empty text is a missing one; .sav pads text, and text files and workbooks are read with surrounding
/// spaces trimmed; a column with no values comes back as text from a workbook or a text file, and dates come back as
/// text from a text file (or a workbook, where a date it can't count is written as text); .sav keeps a date and time
/// to the microsecond.
fn same(key: &str, wrote: &Column, back: &Column, dated: bool) -> bool {
    let plain = matches!(key, "xlsx" | "csv" | "csv_labels" | "tsv");
    match (wrote, back) {
        (Column::Text(a), Column::Text(b)) => a.len() == b.len() && a.iter().zip(b).all(|(x, y)| {
            let tidy = |s: &Option<String>| s.as_deref().map(|t| if matches!(key, "pstat" | "dta") { t.to_string() } else if matches!(key, "sav" | "zsav") { t.trim_end().to_string() } else { t.trim().to_string() }).filter(|t| !t.is_empty());
            tidy(x) == tidy(y)
        }),
        (Column::Numeric(a), Column::Numeric(b)) => a.len() == b.len() && a.iter().zip(b).all(|(x, y)| match (x, y) {
            (Some(x), Some(y)) => x == y || (dated && matches!(key, "sav" | "zsav") && (x - y).abs() <= 1e-6),
            (None, None) => true,
            _ => false,
        }),
        (Column::Numeric(a), Column::Text(b)) if plain => a.len() == b.len() && (dated || a.iter().all(Option::is_none)),
        _ => false,
    }
}

#[test]
fn awkward_data_converts_to_every_format_and_reads_back() {
    let keep = std::env::var_os("PRISM_EDGE_OUT").map(std::path::PathBuf::from);
    let mut problems = Vec::new();
    for (name, ds) in cases() {
        for t in &TARGETS {
            let written = match write(&ds, None, target(t.key).unwrap()) {
                Ok(w) => w,
                Err(e) if ds.variables.is_empty() && e.to_string() == "There are no variables to write." => continue,
                Err(e) => {
                    problems.push(format!("{name} → {}: not written: {e}", t.key));
                    continue;
                }
            };
            if let Some(dir) = &keep {
                if t.key == "dta" || t.key == "xlsx" {
                    std::fs::write(dir.join(format!("{name}.{}", t.key)), &written.bytes).unwrap();
                }
            }
            let back = match read_bytes(&format!("{name}.{}", written.ext), name, &written.bytes, None) {
                Ok((back, _)) => back,
                Err(e) => {
                    problems.push(format!("{name} → {}: doesn't read back: {e}", t.key));
                    continue;
                }
            };
            // Blank cases at the end may be left out by the reader of a workbook or text file, as the notes say.
            let said_blank = written.notes.iter().any(|n| n.contains("may read back with"));
            let rows = back.n_rows();
            if rows != ds.n_rows() && !(said_blank && rows < ds.n_rows()) {
                problems.push(format!("{name} → {}: {rows} cases back, not {}", t.key, ds.n_rows()));
            }
            if back.variables.len() != ds.variables.len() {
                problems.push(format!("{name} → {}: {} variables back, not {}", t.key, back.variables.len(), ds.variables.len()));
            }
            for (j, (a, b)) in ds.columns.iter().zip(back.columns.iter()).enumerate() {
                let v = &ds.variables[j];
                if t.key == "csv_labels" && !v.value_labels.is_empty() {
                    continue; // the labels are written in place of the codes, as the notes say
                }
                let mut a = first(a, rows);
                if t.key == "dta" {
                    // A missing-value code became an extended missing value, which reads as missing.
                    if let Column::Numeric(x) = &mut a {
                        x.iter_mut().filter(|c| c.is_some_and(|c| v.is_user_missing(c))).for_each(|c| *c = None);
                    }
                }
                if !same(t.key, &a, b, ds.variables[j].date.is_some()) {
                    problems.push(format!("{name} → {}: {} differs\n  wrote {}\n  read  {}\n  notes {:?}", t.key, ds.variables[j].name, short(&a), short(b), written.notes));
                }
                if ds.variables[j].date.is_some() && matches!(t.key, "pstat" | "sav" | "zsav" | "dta") && back.variables[j].date != ds.variables[j].date {
                    problems.push(format!("{name} → {}: {} reads back as {:?}, not {:?}", t.key, ds.variables[j].name, back.variables[j].date, ds.variables[j].date));
                }
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

fn short(c: &Column) -> String {
    let s = format!("{c:?}");
    match s.char_indices().nth(300) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s,
    }
}

/// The first `n` cases of a column (all of it when it has fewer).
fn first(c: &Column, n: usize) -> Column {
    match c {
        Column::Numeric(x) => Column::Numeric(x.iter().take(n).cloned().collect()),
        Column::Text(x) => Column::Text(x.iter().take(n).cloned().collect()),
    }
}
