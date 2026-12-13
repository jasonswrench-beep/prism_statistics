//! Measurement invariance (checklist C1l): the same model fitted across groups with more and more parameters held
//! equal (configural, metric, scalar, strict), each compared with the one before by a likelihood-ratio (χ² difference)
//! test, as lavaan's lavTestLRT does, and by the change in CFI and RMSEA. With MLM or MLR the difference test is the
//! Satorra-Bentler (2001) scaled one, and CFI and RMSEA are the robust ones (with missing data, the FIML-corrected ones of
//! Zhang and Savalei, 2020, as lavaan reports them).

use prismqda_stats::dist::chisq_sf;
use serde::{Deserialize, Serialize};

use super::{core, prepare, Estimator, Missing, Spec};
use crate::analysis::common::{self, *};
use crate::error::{Error, Result};
use crate::model::Dataset;
use crate::result::{Diagnostic, DiagnosticState, ResultBundle, Table};

pub const INVARIANCE: &str = "sem.invariance";
/// 2: with fixed observed predictors, the scaled (MLM, MLR) tests leave the predictors' own moments out, as lavaan.
/// 3: with MLR and missing data, CFI and RMSEA are the FIML-corrected robust ones (Zhang and Savalei 2020) rather than
/// the scaled ones.
pub const METHOD_VERSION: u32 = 4;

fn yes() -> bool {
    true
}

fn default_steps() -> Vec<String> {
    STEPS.iter().map(|s| s.0.to_string()).collect()
}

/// The steps and what each holds equal.
const STEPS: [(&str, &str, &[&str]); 4] = [
    ("configural", "Configural", &[]),
    ("metric", "Metric (equal loadings)", &["loadings"]),
    ("scalar", "Scalar (equal loadings and intercepts)", &["loadings", "intercepts"]),
    ("strict", "Strict (equal loadings, intercepts and residual variances)", &["loadings", "intercepts", "residuals"]),
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InvarianceSpec {
    pub model: String,
    pub group: String,
    #[serde(default = "default_steps")]
    pub steps: Vec<String>,
    /// Parameters left free across groups in every step (partial invariance), such as "x3 ~1".
    #[serde(default)]
    pub group_partial: Vec<String>,
    #[serde(default)]
    pub std_lv: bool,
    #[serde(default = "yes")]
    pub fixed_x: bool,
    #[serde(default)]
    pub estimator: Estimator,
    #[serde(default)]
    pub missing: Missing,
}

struct StepFit {
    label: &'static str,
    chisq: f64,
    df: f64,
    c: Option<f64>,
    cfi: f64,
    rmsea: f64,
    srmr: f64,
}

pub fn run(ds: &Dataset, spec: &InvarianceSpec) -> Result<ResultBundle> {
    let mut steps: Vec<&(&str, &str, &[&str])> = Vec::new();
    for s in &spec.steps {
        steps.push(STEPS.iter().find(|x| x.0 == s).ok_or_else(|| Error::Invalid(format!("\"{s}\" is not an invariance step; use configural, metric, scalar or strict.")))?);
    }
    steps.sort_by_key(|s| STEPS.iter().position(|x| x.0 == s.0));
    steps.dedup_by_key(|s| s.0);
    if steps.len() < 2 {
        return Err(Error::Invalid("Choose at least two invariance steps to compare.".into()));
    }
    let robust = spec.estimator != Estimator::Ml;
    let gname = ds.variable(&spec.group)?.display_name().to_string();
    let mut fits: Vec<StepFit> = Vec::new();
    let mut accounting = None;
    let mut fiml = false;
    // Whether any step fell back to the scaled CFI and RMSEA because its FIML-corrected ones couldn't be computed.
    let mut scaled_only = false;
    let mut failure = None;
    let mut labels = Vec::new();
    // Score tests of each step's equality constraints (ML only), and the latent means of the model with equal
    // intercepts (PS-150).
    let mut scores: Vec<(&str, &str, Vec<(String, usize, f64)>)> = Vec::new();
    let mut latent: Option<(&str, Vec<(String, usize, f64, f64)>)> = None;
    for (key, label, equal) in &steps {
        let s = Spec {
            model: spec.model.clone(),
            std_lv: spec.std_lv,
            fixed_x: spec.fixed_x,
            estimator: spec.estimator,
            missing: spec.missing,
            group: Some(spec.group.clone()),
            group_equal: equal.iter().map(|e| e.to_string()).collect(),
            group_partial: spec.group_partial.clone(),
            modindices: false,
            ..Spec::default()
        };
        let pr = prepare(ds, &s)?;
        fiml = pr.fiml;
        labels = pr.group_labels.clone();
        let n = super::estimate::total_n(&pr.blocks);
        accounting.get_or_insert_with(|| pr.tally.clone().accounting(pr.total, n as usize));
        match core(&pr, &s) {
            Ok(c) => {
                let m = &c.m;
                let (cfi, rmsea) = match &m.scaled {
                    Some(sc) if sc.cfi_robust.is_finite() && sc.rmsea_robust.is_finite() => (sc.cfi_robust, sc.rmsea_robust),
                    Some(sc) if fiml => {
                        scaled_only = true;
                        (sc.cfi, sc.rmsea)
                    }
                    Some(sc) => (sc.cfi_robust, sc.rmsea_robust),
                    None => (m.cfi, m.rmsea),
                };
                fits.push(StepFit { label, chisq: m.chisq, df: m.df, c: m.scaled.as_ref().map(|s| s.c), cfi, rmsea, srmr: m.srmr });
                if !equal.is_empty() && !robust && pr.ordinal.is_none() {
                    scores.push((key, label, super::score_tests(&c.model, &pr.blocks, &c.fit.theta)));
                }
                if equal.contains(&"intercepts") && latent.is_none() {
                    let p = c.model.p();
                    let means: Vec<(String, usize, f64, f64)> = c
                        .model
                        .params
                        .iter()
                        .filter(|q| q.op == "~1" && q.i >= p && q.group > 0)
                        .filter_map(|q| q.free.map(|k| (q.lhs.clone(), q.group, q.value, c.v[k][k].max(0.0).sqrt())))
                        .collect();
                    if !means.is_empty() {
                        latent = Some((label, means));
                    }
                }
            }
            Err(why) => {
                failure = Some(format!("The {key} model could not be fitted. {why}"));
                break;
            }
        }
    }
    let kind = match (robust, fiml, scaled_only) {
        (false, _, _) => "",
        (true, false, _) => " CFI and RMSEA are the robust ones.",
        (true, true, false) => " CFI and RMSEA are the robust ones; with missing data, the FIML-corrected ones of Zhang and Savalei (2020), as lavaan reports them.",
        (true, true, true) => " CFI and RMSEA are the scaled ones: the FIML-corrected robust ones of Zhang and Savalei (2020) could not be computed for every step.",
    };
    let note = format!(
        "Measurement invariance across {gname}: the model is fitted to each group with more parameters held equal at each step (lavaan's group.equal), groups in order of first appearance in the data ({}). Each step is compared with the one before it by {}.{kind}{} Computed by PrismStatistics.",
        labels.join(", "),
        if robust { "the Satorra-Bentler (2001) scaled χ² difference test" } else { "the χ² difference (likelihood-ratio) test" },
        if spec.group_partial.is_empty() { String::new() } else { format!(" Left free in every group (partial invariance): {}.", spec.group_partial.join(", ")) },
    );
    let mut b = common::bundle(INVARIANCE, METHOD_VERSION, format!("Measurement Invariance: {gname}"), serde_json::to_value(spec).expect("a spec always serializes"), accounting.unwrap_or_default(), note);
    set_text(&mut b, "group.label", gname);
    set_text(&mut b, "group.name", &spec.group);
    set(&mut b, "robust", f64::from(u8::from(robust)));
    if let Some(f) = failure {
        fail(&mut b, f);
        return Ok(b);
    }
    let small = |v: f64| crate::apa::no_leading_zero(v, 3);
    let mut rows = Vec::new();
    for (k, s) in fits.iter().enumerate() {
        let key = format!("step.{}", k + 1);
        set_text(&mut b, format!("{key}.label"), s.label);
        set_text(&mut b, format!("{key}.id"), steps[k].0);
        for (f, v) in [("chisq", s.chisq), ("df", s.df), ("cfi", s.cfi), ("rmsea", s.rmsea), ("srmr", s.srmr)] {
            set(&mut b, format!("{key}.{f}"), v);
        }
        let mut row = vec![text(s.label), num(s.chisq, 2), num(s.df, 0), text(small(s.cfi)), text(small(s.rmsea)), text(small(s.srmr))];
        if k == 0 {
            row.extend([text(""), text(""), text(""), text(""), text("")]);
        } else {
            let a = &fits[k - 1];
            let ddf = s.df - a.df;
            let dchisq = match (a.c, s.c) {
                (Some(ca), Some(cb)) => {
                    let cd = (s.df * cb - a.df * ca) / ddf;
                    (s.chisq - a.chisq) / cd
                }
                _ => s.chisq - a.chisq,
            };
            let pv = if dchisq.is_finite() && dchisq >= 0.0 && ddf > 0.0 { chisq_sf(dchisq, ddf) } else { f64::NAN };
            for (f, v) in [("dchisq", dchisq), ("ddf", ddf), ("p", pv), ("dcfi", s.cfi - a.cfi), ("drmsea", s.rmsea - a.rmsea)] {
                set(&mut b, format!("{key}.{f}"), v);
            }
            row.extend([num(dchisq, 2), num(ddf, 0), if pv.is_finite() { common::p(pv) } else { text("") }, text(small(s.cfi - a.cfi)), text(small(s.rmsea - a.rmsea))]);
        }
        rows.push(row);
    }
    set(&mut b, "steps", fits.len() as f64);
    b.tables.push(Table {
        id: "invariance".into(),
        title: "Measurement invariance".into(),
        columns: vec!["Model".into(), if robust { "Scaled χ²".into() } else { "χ²".into() }, "df".into(), "CFI".into(), "RMSEA".into(), "SRMR".into(), "Δχ²".into(), "Δdf".into(), "p".into(), "ΔCFI".into(), "ΔRMSEA".into()],
        rows: rows
            .into_iter()
            .enumerate()
            .map(|(k, mut r)| {
                // Show the scaled χ² in the table; the difference test above uses the unscaled ones as it should.
                if let Some(c) = fits[k].c {
                    r[1] = num(fits[k].chisq / c, 2);
                }
                r
            })
            .collect(),
        footnotes: vec!["Each model is compared with the one above it. A common supplement to the χ² difference test (which is sensitive to sample size) is the change in CFI: a drop of more than .010, with an RMSEA increase of more than .015, suggests the added equality constraints do not hold (Chen, 2007).".into()],
    });
    for (key, label, tests) in &scores {
        let mut sorted: Vec<&(String, usize, f64)> = tests.iter().collect();
        sorted.sort_by(|a, c| c.2.total_cmp(&a.2));
        for (name, g, x2) in &sorted {
            let field = format!("score.{key}.{}.{}", name.replace(' ', ""), labels.get(*g).map_or("", String::as_str));
            set(&mut b, field.clone(), *x2);
            set(&mut b, format!("{field}.p"), chisq_sf(*x2, 1.0));
        }
        let rows: Vec<_> = sorted.iter().take(20).map(|(name, g, x2)| vec![text(name.clone()), text(labels.get(*g).cloned().unwrap_or_default()), num(*x2, 2), common::p(chisq_sf(*x2, 1.0))]).collect();
        if !rows.is_empty() {
            b.tables.push(Table {
                id: format!("score_{key}"),
                title: format!("Score tests: {}", label.to_lowercase()),
                columns: vec!["Parameter".into(), "Group".into(), "χ²(1)".into(), "p".into()],
                rows,
                footnotes: vec![format!("Univariate score (Lagrange multiplier) tests of the model's equality constraints, as lavaan's lavTestScore: the expected drop in χ² if one group's copy of the parameter were freed (the group compared with {}). The largest point to the parameters to release for partial invariance (group.partial). Up to 20, largest first.", labels.first().cloned().unwrap_or_default())],
            });
        }
    }
    if let Some((label, means)) = &latent {
        let mut rows = Vec::new();
        for (f, g, est, se) in means {
            let z = est / se;
            let pv = prismqda_stats::dist::norm_two_sided(z);
            let gl = labels.get(*g).cloned().unwrap_or_default();
            for (k, v) in [("est", *est), ("se", *se), ("z", z), ("p", pv)] {
                set(&mut b, format!("lmean.{f}.{gl}.{k}"), v);
            }
            rows.push(vec![text(f.clone()), text(gl), num(*est, 3), num(*se, 3), num(z, 2), common::p(pv)]);
        }
        b.tables.push(Table {
            id: "latent_means".into(),
            title: "Latent means".into(),
            columns: vec!["Factor".into(), "Group".into(), "Mean".into(), "SE".into(), "z".into(), "p".into()],
            rows,
            footnotes: vec![format!("From the {} model: each factor's mean in a group relative to {} (fixed at 0), comparable once loadings and intercepts are equal. Read them only if that step holds.", label.to_lowercase(), labels.first().cloned().unwrap_or_default())],
        });
    }
    // Checks (PS-198): the configural model is the baseline, so it has to fit; then the first step whose CFI drops
    // by more than .010 (Chen, 2007) is where invariance stops holding.
    let first = &fits[0];
    let fits_ok = first.cfi >= 0.95 && first.rmsea <= 0.08;
    let said = format!("The {} model: CFI = {}, RMSEA = {}", first.label.to_lowercase(), small(first.cfi), small(first.rmsea));
    b.diagnostics.push(if fits_ok {
        Diagnostic { id: "baseline".into(), title: "Baseline fit".into(), state: DiagnosticState::NoConcernDetected, message: format!("{said}.") }
    } else {
        Diagnostic { id: "baseline".into(), title: "Baseline fit".into(), state: DiagnosticState::ReviewNeeded, message: format!("{said}. The first model fits poorly (CFI below .95 or RMSEA above .08), so the later steps are compared with a poor baseline. Improve the measurement model in each group first.") }
    });
    let drop = fits.windows(2).position(|w| w[1].cfi - w[0].cfi < -0.010);
    b.diagnostics.push(match drop {
        None => Diagnostic { id: "steps".into(), title: "Change in fit".into(), state: DiagnosticState::NoConcernDetected, message: format!("CFI drops by .010 or less at every step, so invariance holds through the {} model by Chen's (2007) criterion.", fits[fits.len() - 1].label.to_lowercase()) },
        Some(i) => Diagnostic { id: "steps".into(), title: "Change in fit".into(), state: DiagnosticState::ReviewNeeded, message: { let (a, z) = (fits[i].label.to_lowercase(), fits[i + 1].label.to_lowercase()); format!("CFI drops by {} from the {a} to the {z} model, more than .010 (Chen, 2007): invariance holds through the {a} model but not the {z} one. Free the parameters that differ (partial invariance) before comparing the groups on what the {z} model holds equal.", small(fits[i].cfi - fits[i + 1].cfi)) } },
    });
    Ok(b)
}
