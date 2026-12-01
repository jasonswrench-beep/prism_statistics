//! Random draws in Compute Variable (DAT-07): `runif(min, max)`, `rnorm(mean, sd)`, `rbinom(size, prob)` and
//! `rpois(lambda)`, each giving every case its own draw.
//!
//! The formula language (the shared core's) has no random functions, so a formula's random calls are drawn here first and
//! put in as columns of numbers. The draws come from SplitMix64 (the core's fixed generator), by the method below,
//! named and versioned so the same seed gives the same numbers on every computer and in every later version; the
//! operation records the generator, the method's version and the seed. R's generators give other numbers, so the R
//! script says so rather than claim to repeat them.
//!
//! The method, version 1. The k-th random call in the formula (counting from 0, left to right) has its own stream,
//! `SplitMix64::new(seed ^ (k + 1) * 0x9E3779B97F4A7C15)`, and draws for the cases in order, one value per case (cases
//! where the result goes unused still draw, so a case's number doesn't depend on the others). A uniform number is
//! `(next >> 11) * 2^-53`, in [0, 1). `runif(a, b)` is `a + (b - a) * u`. `rnorm(m, s)` takes two uniforms, `u1` and
//! `u2`, and gives `m + s * sqrt(-2 ln(1 - u1)) * cos(2 pi u2)` (Box and Muller). `rbinom(n, p)` counts the uniforms
//! below `p` among `n`. `rpois(l)` inverts the cumulative distribution from 0 upwards with one uniform.

use prismqda_stats::rng::SplitMix64;

use crate::error::{Error, Result};

pub const GENERATOR: &str = "SplitMix64";
pub const METHOD: &str = "PrismStatistics random draws";
pub const VERSION: u32 = 1;

const FUNCTIONS: [&str; 4] = ["runif", "rnorm", "rbinom", "rpois"];

fn invalid<T>(m: impl Into<String>) -> Result<T> {
    Err(Error::Invalid(m.into()))
}

/// One random call found in a formula: where it is in the text, the function and its numbers.
struct Call {
    start: usize,
    end: usize,
    name: &'static str,
    args: Vec<f64>,
}

/// The random calls in a formula, outside quoted text and backtick names.
fn calls(text: &str) -> Result<Vec<Call>> {
    let c: Vec<(usize, char)> = text.char_indices().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let ch = c[i].1;
        if ch == '"' || ch == '\'' || ch == '`' {
            i += 1;
            while i < c.len() && c[i].1 != ch {
                i += if c[i].1 == '\\' { 2 } else { 1 };
            }
            i += 1;
            continue;
        }
        if ch.is_alphabetic() || ch == '.' || ch == '_' {
            let start = i;
            while i < c.len() && (c[i].1.is_alphanumeric() || c[i].1 == '.' || c[i].1 == '_') {
                i += 1;
            }
            let word: String = c[start..i].iter().map(|x| x.1).collect();
            let Some(name) = FUNCTIONS.iter().copied().find(|f| *f == word) else { continue };
            let mut j = i;
            while j < c.len() && c[j].1.is_whitespace() {
                j += 1;
            }
            if j >= c.len() || c[j].1 != '(' {
                continue;
            }
            let close = c[j..].iter().position(|x| x.1 == ')').map(|p| p + j).ok_or_else(|| Error::Invalid(format!("{name}( has no closing bracket.")))?;
            let inside: String = c[j + 1..close].iter().map(|x| x.1).collect();
            let args: Vec<f64> = if inside.trim().is_empty() {
                Vec::new()
            } else {
                inside
                    .split(',')
                    .map(|a| {
                        let t = a.trim().trim_start_matches('(').trim_end_matches(')').replace(' ', "");
                        t.parse::<f64>().ok().filter(|x| x.is_finite()).ok_or_else(|| Error::Invalid(format!("{name} takes numbers only, such as {name}({}); \"{}\" isn't one.", example(name), a.trim())))
                    })
                    .collect::<Result<_>>()?
            };
            let end = c.get(close + 1).map_or(text.len(), |x| x.0);
            out.push(Call { start: c[start].0, end, name, args });
            i = close + 1;
            continue;
        }
        i += 1;
    }
    Ok(out)
}

fn example(name: &str) -> &'static str {
    match name {
        "runif" => "0, 1",
        "rnorm" => "100, 15",
        "rbinom" => "10, 0.5",
        _ => "3",
    }
}

/// Whether a formula draws random numbers.
pub fn uses(text: &str) -> bool {
    calls(text).is_ok_and(|c| !c.is_empty())
}

fn uniform(r: &mut SplitMix64) -> f64 {
    (r.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
}

/// The draws for one call, one per case.
fn draw(call: &Call, k: usize, seed: u64, n: usize) -> Result<Vec<f64>> {
    let a = &call.args;
    let arg = |i: usize, default: f64| a.get(i).copied().unwrap_or(default);
    let wrong = |what: &str| invalid(format!("{}({}) can't be drawn: {what}.", call.name, a.iter().map(|x| crate::model::format_code(*x)).collect::<Vec<_>>().join(", ")));
    let most = match call.name {
        "runif" | "rnorm" | "rbinom" => 2,
        _ => 1,
    };
    if a.len() > most {
        return wrong(&format!("it takes at most {most} number{}", if most == 1 { "" } else { "s" }));
    }
    let mut r = SplitMix64::new(seed ^ (k as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    Ok(match call.name {
        "runif" => {
            let (lo, hi) = (arg(0, 0.0), arg(1, 1.0));
            if hi < lo {
                return wrong("the maximum is below the minimum");
            }
            (0..n).map(|_| lo + (hi - lo) * uniform(&mut r)).collect()
        }
        "rnorm" => {
            let (m, s) = (arg(0, 0.0), arg(1, 1.0));
            if s < 0.0 {
                return wrong("the standard deviation is negative");
            }
            (0..n)
                .map(|_| {
                    let (u1, u2) = (uniform(&mut r), uniform(&mut r));
                    m + s * (-2.0 * (1.0 - u1).ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos()
                })
                .collect()
        }
        "rbinom" => {
            if a.len() < 2 {
                return wrong("give the number of trials and the probability, such as rbinom(10, 0.5)");
            }
            let (size, p) = (a[0], a[1]);
            if size < 0.0 || size.fract() != 0.0 || size > 100_000.0 {
                return wrong("the number of trials must be a whole number from 0 to 100,000");
            }
            if !(0.0..=1.0).contains(&p) {
                return wrong("the probability must be from 0 to 1");
            }
            (0..n).map(|_| (0..size as u64).filter(|_| uniform(&mut r) < p).count() as f64).collect()
        }
        _ => {
            if a.is_empty() {
                return wrong("give the mean, such as rpois(3)");
            }
            let l = a[0];
            if !(0.0..=700.0).contains(&l) {
                return wrong("the mean must be from 0 to 700");
            }
            (0..n)
                .map(|_| {
                    let u = uniform(&mut r);
                    let (mut k, mut p) = (0.0, (-l).exp());
                    let mut f = p;
                    while u >= f && k < 10_000.0 {
                        k += 1.0;
                        p *= l / k;
                        f += p;
                        if p == 0.0 && k > l {
                            break;
                        }
                    }
                    k
                })
                .collect()
        }
    })
}

/// The formula with each random call replaced by the name of a column of its draws, and those columns. A formula
/// without random calls comes back as it is.
pub fn expand(text: &str, n: usize, seed: Option<u64>) -> Result<(String, Vec<(String, Vec<f64>)>)> {
    let found = calls(text)?;
    if found.is_empty() {
        return Ok((text.to_string(), Vec::new()));
    }
    let seed = seed.ok_or_else(|| Error::Invalid("Random draws need a seed, so they can be repeated.".into()))?;
    let mut out = String::new();
    let mut columns = Vec::new();
    let mut at = 0;
    for (k, call) in found.iter().enumerate() {
        let name = format!(".random{}", k + 1);
        out.push_str(&text[at..call.start]);
        out.push_str(&format!("`{name}`"));
        at = call.end;
        columns.push((name, draw(call, k, seed, n)?));
    }
    out.push_str(&text[at..]);
    Ok((out, columns))
}

/// The recorded description of the draws: generator, method and version, seed.
pub fn recorded(seed: u64) -> serde_json::Value {
    serde_json::json!({ "generator": GENERATOR, "method": METHOD, "version": VERSION, "seed": seed })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seed_gives_the_same_draws_every_time_and_each_call_its_own() {
        let (text, cols) = expand("rnorm(100, 15) + runif() * 0 + rpois(4)", 2000, Some(42)).unwrap();
        assert_eq!(text, "`.random1` + `.random2` * 0 + `.random3`");
        let (_, again) = expand("rnorm(100, 15) + runif() * 0 + rpois(4)", 2000, Some(42)).unwrap();
        assert_eq!(cols, again);
        let (_, other) = expand("rnorm(100, 15)", 2000, Some(43)).unwrap();
        assert_ne!(cols[0].1, other[0].1);
        // The first values for seed 42, fixed for good: a change here breaks every recorded seed.
        let first: Vec<String> = cols.iter().map(|(_, v)| format!("{:.6}", v[0])).collect();
        assert_eq!(first, FIRST_42);
        // Means and spreads as they should be.
        let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
        let sd = |v: &[f64]| (v.iter().map(|x| (x - mean(v)).powi(2)).sum::<f64>() / (v.len() - 1) as f64).sqrt();
        assert!((mean(&cols[0].1) - 100.0).abs() < 1.5 && (sd(&cols[0].1) - 15.0).abs() < 1.0);
        assert!((mean(&cols[1].1) - 0.5).abs() < 0.03 && cols[1].1.iter().all(|u| (0.0..1.0).contains(u)));
        assert!((mean(&cols[2].1) - 4.0).abs() < 0.2 && cols[2].1.iter().all(|k| k.fract() == 0.0 && *k >= 0.0));
        let (_, b) = expand("rbinom(10, 0.3)", 2000, Some(1)).unwrap();
        assert!((mean(&b[0].1) - 3.0).abs() < 0.15 && b[0].1.iter().all(|k| (0.0..=10.0).contains(k)));
    }

    const FIRST_42: [&str; 3] = ["98.417253", "0.374314", "3.000000"];

    #[test]
    fn calls_are_found_outside_text_and_need_numbers() {
        assert!(!uses("ifelse(group == \"runif(1)\", 1, 0)"));
        assert!(!uses("`rnorm` + 1"));
        assert!(uses("round(runif(1, 6))"));
        assert!(expand("rnorm(mean_score, 1)", 3, Some(1)).unwrap_err().to_string().contains("numbers only"));
        assert!(expand("rnorm(0, -1)", 3, Some(1)).unwrap_err().to_string().contains("negative"));
        assert!(expand("rbinom(10)", 3, Some(1)).unwrap_err().to_string().contains("probability"));
        assert!(expand("runif()", 3, None).unwrap_err().to_string().contains("seed"));
        assert_eq!(expand("a + 1", 3, None).unwrap(), ("a + 1".to_string(), Vec::new()));
        assert_eq!(expand("rnorm(-5, 2)", 1, Some(9)).unwrap().0, "`.random1`");
    }
}
