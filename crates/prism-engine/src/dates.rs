//! Date variables. A date, a date with a time, and a time (or a span of time) are numeric variables with a
//! [`DateKind`]: dates count days since 1970-01-01, the other two count seconds (since 1970-01-01, or of the time
//! itself), as R's Date, POSIXct and difftime do. Counting in numbers is what lets them be sorted, subtracted, grouped
//! and charted; the kind is what makes Data View, tables and charts show `2026-01-05` and not 20458.
//!
//! **In a project file** a date variable is written as ISO text with its kind beside it (see `Dataset`'s serde in
//! model.rs). PSTAT-1 asks a writer to put nothing in a member other readers don't know that the user would miss if it
//! were dropped: a reader that doesn't know the kind shows the same text PrismStatistics 0.2.2 and earlier did.

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::model::Dataset;
use crate::transform::{civil_from_days, days_from_civil};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DateKind {
    /// Days since 1970-01-01.
    Date,
    /// Seconds since 1970-01-01 (no time zone: the clock reading the file held).
    DateTime,
    /// Seconds: a time of day, or a span that may pass 24 hours or be negative.
    Time,
}

pub const DAY: f64 = 86_400.0;

impl DateKind {
    pub fn words(self) -> &'static str {
        match self {
            DateKind::Date => "date",
            DateKind::DateTime => "date and time",
            DateKind::Time => "time",
        }
    }

    /// The kind [`words`](DateKind::words) names.
    pub fn from_words(s: &str) -> Option<DateKind> {
        [DateKind::Date, DateKind::DateTime, DateKind::Time].into_iter().find(|k| k.words() == s)
    }

    /// What one unit of the number is.
    pub fn unit(self) -> &'static str {
        match self {
            DateKind::Date => "days",
            _ => "seconds",
        }
    }

    fn example(self) -> &'static str {
        match self {
            DateKind::Date => "2026-01-05",
            DateKind::DateTime => "2026-01-05 14:30",
            DateKind::Time => "14:30",
        }
    }

    /// How the number is counted, for a method note.
    pub fn counted(self) -> &'static str {
        match self {
            DateKind::Date => "the number of days since 1970-01-01",
            DateKind::DateTime => "the number of seconds since 1970-01-01",
            DateKind::Time => "a number of seconds",
        }
    }
}

/// Seconds to the microsecond, the finest any file here keeps, so a value reads back exactly as it was written.
pub fn micro(x: f64) -> f64 {
    (x * 1e6).round() / 1e6
}

/// "14:30:05", or "14:30:05.25" when there is a fraction. `secs` is 0 or more.
fn clock(secs: f64) -> String {
    let total = (secs * 1e6).round() as i128;
    let (whole, frac) = (total / 1_000_000, total % 1_000_000);
    let base = format!("{:02}:{:02}:{:02}", whole / 3600, whole % 3600 / 60, whole % 60);
    if frac == 0 {
        base
    } else {
        format!("{base}.{}", format!("{frac:06}").trim_end_matches('0'))
    }
}

fn day_text(days: i64) -> String {
    let (y, m, d) = civil_from_days(days);
    if y < 0 {
        format!("-{:04}-{m:02}-{d:02}", -y)
    } else {
        format!("{y:04}-{m:02}-{d:02}")
    }
}

/// Days beyond which a count isn't a year anyone could mean (and whole-number arithmetic could overflow).
const FAR: f64 = 4e9;

/// A value as ISO text: 2026-01-05, 2026-01-05T14:30:00 (the time left out at midnight) or 14:30:00.
pub fn format(kind: DateKind, v: f64) -> String {
    let days = if kind == DateKind::Date { v } else { v / DAY };
    if !v.is_finite() || days.abs() > FAR {
        return crate::model::format_code(v);
    }
    match kind {
        DateKind::Date => day_text(v.floor() as i64),
        DateKind::DateTime => {
            let v = micro(v);
            let day = (v / DAY).floor();
            let rest = v - day * DAY;
            if rest.abs() < 5e-7 {
                day_text(day as i64)
            } else {
                format!("{}T{}", day_text(day as i64), clock(rest))
            }
        }
        DateKind::Time if v < 0.0 => format!("-{}", clock(-v)),
        DateKind::Time => clock(v),
    }
}

fn read_day(s: &str) -> Option<i64> {
    let (neg, s) = match s.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, s),
    };
    let p: Vec<&str> = s.split(['-', '/']).collect();
    if p.len() != 3 || p[0].len() < 4 || p[0].len() > 7 || p[1].len() > 2 || p[2].len() > 2 || p.iter().any(|x| x.is_empty() || !x.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    let (y, m, d): (i64, i64, i64) = (p[0].parse().ok()?, p[1].parse().ok()?, p[2].parse().ok()?);
    let y = if neg { -y } else { y };
    if !(1..=12).contains(&m) || d < 1 {
        return None;
    }
    let days = days_from_civil(y, m, d);
    (civil_from_days(days) == (y, m, d)).then_some(days)
}

/// Seconds of a clock reading; `span` allows more than 24 hours.
fn read_clock(s: &str, span: bool) -> Option<f64> {
    let p: Vec<&str> = s.split(':').collect();
    if !(2..=3).contains(&p.len()) || p[..2].iter().any(|x| x.is_empty() || !x.bytes().all(|b| b.is_ascii_digit())) || p[1].len() > 2 || p[0].len() > 12 {
        return None;
    }
    let (h, m): (f64, f64) = (p[0].parse().ok()?, p[1].parse().ok()?);
    let sec = match p.get(2) {
        None => 0.0,
        Some(x) => {
            let whole = x.split('.').next().unwrap_or("");
            if whole.is_empty() || whole.len() > 2 || !x.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
                return None;
            }
            x.parse::<f64>().ok()?
        }
    };
    if m > 59.0 || sec >= 60.0 || (!span && h > 23.0) {
        return None;
    }
    Some(h * 3600.0 + m * 60.0 + sec)
}

/// Reads a value as [`format`] writes it, or as a person types it (2026/1/5, 2026-01-05 14:30). None: not one.
pub fn parse(kind: DateKind, s: &str) -> Option<f64> {
    let s = s.trim();
    match kind {
        DateKind::Date => read_day(s).map(|d| d as f64),
        DateKind::DateTime => {
            let (d, t) = match s.split_once(['T', ' ']) {
                Some((d, t)) => (d, Some(t.trim())),
                None => (s, None),
            };
            let secs = t.map_or(Some(0.0), |t| read_clock(t, false))?;
            Some(micro(read_day(d)? as f64 * DAY + secs))
        }
        DateKind::Time => match s.strip_prefix('-') {
            Some(r) => read_clock(r, true).map(|x| -micro(x)),
            None => read_clock(s, true).map(micro),
        },
    }
}

/// [`parse`], with the message for text that isn't one.
pub fn read(kind: DateKind, s: &str, name: &str) -> std::result::Result<f64, String> {
    parse(kind, s).ok_or_else(|| format!("\"{s}\" is not a {}, and {name} holds {}s. Type it as {}, or leave the cell empty for a missing value.", kind.words(), kind.words(), kind.example()))
}

/// A date column as text, to save.
pub fn to_text(kind: DateKind, v: &[Option<f64>]) -> Vec<Option<String>> {
    v.iter().map(|x| x.map(|x| format(kind, x))).collect()
}

/// Text read back as a date column; None if any cell isn't one (the column then stays text, so nothing is lost).
pub fn from_text(kind: DateKind, v: &[Option<String>]) -> Option<Vec<Option<f64>>> {
    v.iter().map(|x| match x {
        None => Some(None),
        Some(s) => parse(kind, s).map(Some),
    }).collect()
}

/// Every date as days since 1970-01-01 (with a fraction for the time), for Date and Time.
pub fn as_days(kind: DateKind, x: f64) -> f64 {
    match kind {
        DateKind::Date => x,
        _ => x / DAY,
    }
}

// ---------- Dates in formulas ----------

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Name(String),
    Text(String),
    Other(char),
    Space(String),
}

fn tokens(text: &str) -> Vec<(Tok, String)> {
    let c: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let start = i;
        if c[i] == '"' || c[i] == '\'' {
            let q = c[i];
            i += 1;
            while i < c.len() && c[i] != q {
                i += if c[i] == '\\' { 2 } else { 1 };
            }
            i = (i + 1).min(c.len());
            let raw: String = c[start..i].iter().collect();
            let inner = raw.trim_start_matches(q).trim_end_matches(q).to_string();
            out.push((Tok::Text(inner), raw));
        } else if c[i] == '`' {
            // A quoted name.
            i += 1;
            while i < c.len() && c[i] != '`' {
                i += 1;
            }
            i = (i + 1).min(c.len());
            let raw: String = c[start..i].iter().collect();
            out.push((Tok::Name(raw.trim_matches('`').to_string()), raw));
        } else if c[i].is_alphabetic() || c[i] == '_' || c[i] == '.' {
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_' || c[i] == '.') {
                i += 1;
            }
            let s: String = c[start..i].iter().collect();
            out.push((Tok::Name(s.clone()), s));
        } else if c[i].is_whitespace() {
            while i < c.len() && c[i].is_whitespace() {
                i += 1;
            }
            let s: String = c[start..i].iter().collect();
            out.push((Tok::Space(s.clone()), s));
        } else {
            i += 1;
            out.push((Tok::Other(c[start]), c[start].to_string()));
        }
    }
    out
}

/// A number the formula language reads as one value, negative ones too.
fn literal(x: f64) -> String {
    let s = crate::model::format_code(x);
    if x < 0.0 { format!("({s})") } else { s }
}

/// A formula with its dates written as numbers: `date("2026-01-05")`, `datetime("2026-01-05 14:30")` and
/// `time("14:30")` anywhere, and quoted text compared with a date variable (`visit >= "2026-01-05"`). Quoted text that
/// looks like a date beside a date variable in any other way is refused: compared as text it would give wrong answers.
pub fn expand(ds: &Dataset, text: &str) -> Result<String> {
    let kind_of = |n: &str| ds.find(n).and_then(|i| ds.variables[i].date);
    let toks = tokens(text);
    let solid: Vec<usize> = (0..toks.len()).filter(|&i| !matches!(toks[i].0, Tok::Space(_))).collect();
    let at = |k: usize| solid.get(k).map(|&i| &toks[i].0);
    let other = |k: usize, c: char| matches!(at(k), Some(Tok::Other(x)) if *x == c);
    let mut out: Vec<String> = toks.iter().map(|t| t.1.clone()).collect();
    let mut done = vec![false; toks.len()];
    let uses_dates = toks.iter().any(|(t, _)| matches!(t, Tok::Name(n) if kind_of(n).is_some()));
    for k in 0..solid.len() {
        // date("...") and its relatives, unless a variable has that name.
        if let Some(Tok::Name(n)) = at(k) {
            let kind = match n.as_str() {
                "date" => Some(DateKind::Date),
                "datetime" => Some(DateKind::DateTime),
                "time" => Some(DateKind::Time),
                _ => None,
            };
            if let (Some(kind), true, Some(Tok::Text(s)), true) = (kind, other(k + 1, '('), at(k + 2), other(k + 3, ')')) {
                let x = parse(kind, s).ok_or_else(|| Error::Invalid(format!("{n}(\"{s}\") can't be read; write {n}(\"{}\").", kind.example())))?;
                out[solid[k]] = literal(x);
                for j in 1..4 {
                    out[solid[k + j]].clear();
                }
                done[solid[k + 2]] = true;
            }
        }
    }
    for k in 0..solid.len() {
        let Some(Tok::Text(s)) = at(k) else { continue };
        if done[solid[k]] {
            continue;
        }
        // Beside a comparison with a date variable on its other side.
        let is_cmp = |k: usize| matches!(at(k), Some(Tok::Other('=' | '<' | '>' | '!')));
        let mut before = k;
        while before > 0 && is_cmp(before - 1) {
            before -= 1;
        }
        let mut after = k + 1;
        while is_cmp(after) {
            after += 1;
        }
        let name_kind = |k: Option<usize>| k.and_then(at).and_then(|t| if let Tok::Name(n) = t { kind_of(n) } else { None });
        let kind = if before < k { name_kind(before.checked_sub(1)) } else { None }.or(if after > k + 1 { name_kind(Some(after)) } else { None });
        match kind {
            Some(kind) => {
                let x = parse(kind, s).ok_or_else(|| Error::Invalid(format!("\"{s}\" is compared with a {} variable; write it as \"{}\".", kind.words(), kind.example())))?;
                out[solid[k]] = literal(x);
            }
            None if uses_dates && [DateKind::Date, DateKind::DateTime, DateKind::Time].iter().any(|kd| parse(*kd, s).is_some()) => {
                return Err(Error::Invalid(format!("Write the date \"{s}\" as date(\"{s}\") here, so it is compared as a date and not as text (datetime(\"...\") and time(\"...\") for the others).")));
            }
            None => {}
        }
    }
    Ok(out.concat())
}

/// The date variables among `names`.
pub fn kinds<'a>(ds: &'a Dataset, names: impl Iterator<Item = usize> + 'a) -> Vec<(&'a str, DateKind)> {
    names.filter_map(|i| ds.variables[i].date.map(|k| (ds.variables[i].display_name(), k))).collect()
}

// ---------- Axis ticks ----------

/// Tick values at round dates or times covering [lo, hi], about `n` of them.
pub fn ticks(kind: DateKind, lo: f64, hi: f64, n: usize) -> Vec<f64> {
    let unit = if kind == DateKind::Date { 1.0 } else { DAY };
    if !(lo.is_finite() && hi.is_finite()) || lo.abs().max(hi.abs()) / unit > FAR {
        return Vec::new();
    }
    let n = n.max(2) as f64;
    let (lo, hi) = if hi > lo { (lo, hi) } else { (lo - 1.0, hi + 1.0) };
    let span_days = (hi - lo) / unit;
    if kind == DateKind::Time || (kind == DateKind::DateTime && span_days < n) {
        let raw = (hi - lo) / n;
        let steps = [1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0, 900.0, 1800.0, 3600.0, 7200.0, 10_800.0, 21_600.0, 43_200.0, DAY];
        let step = steps.into_iter().find(|s| *s >= raw).unwrap_or_else(|| (raw / DAY).ceil() * DAY);
        let start = (lo / step).floor() * step;
        return (0..=1000).map(|k| start + k as f64 * step).take_while(|v| *v < hi + step - step * 1e-9).collect();
    }
    let raw = span_days / n;
    let (lo_d, hi_d) = ((lo / unit).floor() as i64, hi / unit);
    if raw <= 14.0 {
        let step = [1i64, 2, 7, 14].into_iter().find(|s| *s as f64 >= raw).unwrap_or(14);
        // Weeks start on a Monday (1970-01-05).
        let origin = if step >= 7 { 4 } else { 0 };
        let start = (lo_d - origin).div_euclid(step) * step + origin;
        return (0..=1000).map(|k| (start + k * step) as f64).take_while(|v| *v < hi_d + step as f64 - 1e-9).map(|v| v * unit).collect();
    }
    let raw_months = raw / 30.4375;
    let months = [1i64, 2, 3, 6, 12, 24, 60, 120, 240, 600, 1200, 2400, 6000].into_iter().find(|m| *m as f64 >= raw_months).unwrap_or_else(|| ((raw_months / 12_000.0).ceil() as i64) * 12_000);
    let (y, m, _) = civil_from_days(lo_d);
    let first = (y * 12 + m - 1).div_euclid(months) * months;
    let mut out = Vec::new();
    for k in 0..=1000 {
        let t = first + k * months;
        let v = days_from_civil(t.div_euclid(12), t.rem_euclid(12) + 1, 1) as f64;
        out.push(v * unit);
        if v >= hi_d {
            break;
        }
    }
    out
}

/// A tick's label: as much of the date or time as the step needs. A day's label is in two parts (year, month and day),
/// for an axis where they are written one above the other.
pub fn tick_label(kind: DateKind, v: f64, step: f64) -> (String, Option<String>) {
    let unit = if kind == DateKind::Date { 1.0 } else { DAY };
    if kind == DateKind::Time || (kind == DateKind::DateTime && step < DAY) {
        let s = clock(if kind == DateKind::Time { v.abs() } else { v.rem_euclid(DAY) });
        let s = if step >= 60.0 { s[..s.len().min(s.rfind(':').unwrap_or(s.len()))].to_string() } else { s };
        let sign = if kind == DateKind::Time && v < 0.0 { "\u{2212}" } else { "" };
        let day = (kind == DateKind::DateTime && v.rem_euclid(DAY) == 0.0).then(|| day_text((v / DAY).floor() as i64)[5..].to_string());
        return (format!("{sign}{s}"), day);
    }
    let full = day_text((v / unit).floor() as i64);
    let days = step / unit;
    let parts: Vec<&str> = full.rsplitn(3, '-').collect();
    if days >= 360.0 {
        (parts[2].to_string(), None)
    } else if days >= 28.0 {
        (format!("{}-{}", parts[2], parts[1]), None)
    } else {
        (parts[2].to_string(), Some(format!("{}-{}", parts[1], parts[0])))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Column;
    use DateKind::*;

    #[test]
    fn values_write_and_read_back() {
        for (k, v, s) in [
            (Date, 0.0, "1970-01-01"),
            (Date, 20_458.0, "2026-01-05"),
            (Date, -141_428.0, "1582-10-14"),
            (DateTime, 20_458.0 * DAY, "2026-01-05"),
            (DateTime, 20_458.0 * DAY + 52_200.0, "2026-01-05T14:30:00"),
            (DateTime, -1.5, "1969-12-31T23:59:58.5"),
            (Time, 52_205.25, "14:30:05.25"),
            (Time, 100_000.0, "27:46:40"),
            (Time, -90.0, "-00:01:30"),
        ] {
            assert_eq!(format(k, v), s);
            assert_eq!(parse(k, s), Some(v), "{s}");
        }
        let mut x = -1e9;
        while x < 3e9 {
            let v = micro(x + 0.123_456_7);
            assert_eq!(parse(DateTime, &format(DateTime, v)), Some(v));
            x += 77_777_777.7;
        }
        assert_eq!(parse(Date, " 2026/1/5 "), Some(20_458.0));
        assert_eq!(parse(DateTime, "2026-01-05 14:30"), Some(20_458.0 * DAY + 52_200.0));
        for bad in ["2026-02-30", "26-01-05", "2026-13-01", "2026-01", "x", "2026-01-05-06", "2026--01-05", ""] {
            assert_eq!(parse(Date, bad), None, "{bad}");
        }
        for bad in ["24:00", "14:60", "14:30:60"] {
            assert_eq!(parse(DateTime, &format!("2026-01-05 {bad}")), None, "{bad}");
        }
        assert!(format(Date, f64::INFINITY).contains("inf") && !format(Date, 1e300).is_empty());
    }

    fn data() -> Dataset {
        let mut d = Dataset::new("t");
        d.add_variable("visit", Column::Numeric(vec![Some(20_458.0), Some(20_459.0), None])).unwrap();
        d.variable_mut("visit").unwrap().date = Some(Date);
        d.add_variable("s", Column::Text(vec![Some("a".into()), None, None])).unwrap();
        d.add_variable("x", Column::Numeric(vec![Some(1.0), None, None])).unwrap();
        d
    }

    #[test]
    fn formulas_read_dates() {
        let d = data();
        assert_eq!(expand(&d, "visit >= \"2026-01-05\" & x > 0").unwrap(), "visit >= 20458 & x > 0");
        assert_eq!(expand(&d, "'2026-01-05' == visit").unwrap(), "20458 == visit");
        assert_eq!(expand(&d, "`visit` <= \"2026-01-05\"").unwrap(), "`visit` <= 20458");
        assert_eq!(expand(&d, "visit - date(\"1969-12-31\")").unwrap(), "visit - (-1)");
        assert_eq!(expand(&d, "datetime('1970-01-01 00:01') + time(\"00:00:30\")").unwrap(), "60 + 30");
        assert_eq!(expand(&d, "s == \"2026-01-05\"").unwrap(), "s == \"2026-01-05\"", "no date variable: text is text");
        assert_eq!(expand(&d, "ifelse(visit > date(\"2026-01-05\"), \"late\", \"on time\")").unwrap(), "ifelse(visit > 20458, \"late\", \"on time\")");
        assert!(expand(&d, "visit >= \"May\"").unwrap_err().to_string().contains("2026-01-05"));
        assert!(expand(&d, "visit %in% c(\"2026-01-05\")").unwrap_err().to_string().contains("date(\"2026-01-05\")"));
        assert!(expand(&d, "date(\"2026-02-30\")").is_err());
        assert_eq!(expand(&d, "x + 1.5 # \"").unwrap(), "x + 1.5 # \"");
    }

    #[test]
    fn ticks_fall_on_round_dates() {
        let d = |s: &str| parse(Date, s).unwrap();
        let t: Vec<String> = ticks(Date, d("2024-03-10"), d("2026-02-20"), 5).iter().map(|v| format(Date, *v)).collect();
        assert_eq!(t, ["2024-01-01", "2024-07-01", "2025-01-01", "2025-07-01", "2026-01-01", "2026-07-01"]);
        assert!((4..=8).contains(&ticks(Date, d("1559-04-26"), d("2106-11-24"), 5).len()), "centuries");
        let t = ticks(Date, d("2026-01-05"), d("2026-01-09"), 5);
        assert_eq!((t[0], *t.last().unwrap()), (d("2026-01-05"), d("2026-01-09")));
        assert_eq!(tick_label(Date, d("2026-01-05"), 1.0), ("2026".into(), Some("01-05".into())));
        assert_eq!(tick_label(Date, d("2026-07-01"), 181.0).0, "2026-07");
        assert_eq!(tick_label(Date, d("1990-01-01"), 3652.0).0, "1990");
        assert_eq!(tick_label(Time, 52_200.0, 1800.0).0, "14:30");
        assert_eq!(tick_label(DateTime, *ticks(DateTime, -2.3e9, 4.2e9, 6).last().unwrap(), 1e9).0.len(), 4, "far date-times keep round years");
        assert_eq!(format(DateTime, *ticks(DateTime, -2.3e9, 4.2e9, 6).last().unwrap()), "2150-01-01");
        for (lo, hi) in [(0.0, 1.0), (0.0, 1e6), (-1e6, 1e6), (5.0, 5.0)] {
            for k in [Date, DateTime, Time] {
                let t = ticks(k, lo, hi, 6);
                assert!(t.len() >= 2 && t[0] <= lo && *t.last().unwrap() >= hi && t.windows(2).all(|w| w[0] < w[1]), "{k:?} {lo} {hi} {t:?}");
            }
        }
    }
}
