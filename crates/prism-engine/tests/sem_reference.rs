//! Structural equation models against lavaan (reference/sem_reference.json, made by make_sem_reference.R): every
//! parameter estimate, standard error, standardized estimate and its standard error, fit measure, R² and the chosen
//! modification indices.

use std::path::PathBuf;

use prism_engine::analysis::sem;
use prism_engine::import::read_file;
use prism_engine::result::Status;
use prism_engine::templates::paragraph;
use prism_engine::{Dataset, ResultBundle};

fn reference_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests").join("reference")
}

fn r() -> serde_json::Map<String, serde_json::Value> {
    serde_json::from_str(&std::fs::read_to_string(reference_dir().join("sem_reference.json")).unwrap()).unwrap()
}

fn data(file: &str) -> Dataset {
    read_file(&reference_dir().join(file)).unwrap().0
}

const HS: &str = "visual =~ x1 + x2 + x3
textual =~ x4 + x5 + x6
speed =~ x7 + x8 + x9";

const PD: &str = "ind60 =~ x1 + x2 + x3
dem60 =~ y1 + a*y2 + b*y3 + c*y4
dem65 =~ y5 + a*y6 + b*y7 + c*y8
dem60 ~ g1*ind60
dem65 ~ g2*ind60 + g3*dem60
y1 ~~ y5
y2 ~~ y4 + y6
y3 ~~ y7
y4 ~~ y8
y6 ~~ y8
indirect := g1*g3
total := g2 + g1*g3";

fn fit(ds: &Dataset, spec: serde_json::Value) -> ResultBundle {
    // The R script export can write every model here (syntax::for_r), and it says the same to this reader.
    let model = spec["model"].as_str().unwrap();
    let again = sem::syntax::for_r(model).unwrap();
    assert_eq!(sem::syntax::for_r(&again).unwrap(), again);
    let b = sem::run(ds, &serde_json::from_value(spec).unwrap()).unwrap();
    assert_eq!(b.status, Status::Ok, "{:?}", b.status);
    b
}

/// Compares every reference value under `prefix` and returns how many were compared.
fn compare(b: &ResultBundle, prefix: &str, tol_est: f64, tol_se: f64) -> usize {
    let r = r();
    let n = b.number("par.count").unwrap() as usize;
    // Multigroup parameters are keyed by group, as "Pasteur:visual=~x1".
    let labels: Vec<String> = (1..=n)
        .map(|k| {
            let l = b.text(&format!("par.{k}.label")).unwrap().replace(' ', "");
            b.text(&format!("par.{k}.group")).map_or(l.clone(), |g| format!("{g}:{l}"))
        })
        .collect();
    let mis = b.number("mi.count").unwrap_or(0.0) as usize;
    let mi_labels: Vec<String> = (1..=mis).map(|k| b.text(&format!("mi.{k}.label")).unwrap().replace(' ', "")).collect();
    let mut checked = 0;
    let mut failures: Vec<String> = Vec::new();
    let mut worst: Vec<(f64, String)> = Vec::new();
    // With missing data lavaan's robust CFI, TLI and RMSEA are the FIML-corrected ones of Zhang and Savalei (2020).
    // PrismStatistics computes them for robust (MLR) fits; for plain ML with missing data lavaan reports a variant of
    // them as well (its "V6"), which PrismStatistics does not.
    // With ordinal data, lavaan's robust indices are the catML ones of Savalei (2021), which are not computed either;
    // its scale parameters (~*~) are fixed at 1 and its intercepts and means (~1) at 0 in the delta parameterization.
    let skip = |k: &str| {
        (prefix == "fiml" && k.ends_with(".robust"))
            || (prefix == "ord" && (k.ends_with(".robust") || k.contains("~*~") || k.contains("~1.") || k.contains(".polychoric.") || k.contains(".gamma.") || k.ends_with("fit.shift")))
    };
    for (key, want) in r.iter().filter(|(k, _)| k.starts_with(&format!("{prefix}.")) && !skip(k)) {
        let rest = &key[prefix.len() + 1..];
        let want = want.as_f64().unwrap();
        let (got, tol) = if let Some(m) = rest.strip_prefix("fit.") {
            let field = match m {
                "rmsea.ci.lower" => "fit.rmsea.lower".to_string(),
                m if m.ends_with(".robust") && m.starts_with("rmsea.ci") => format!("fit.{m}"),
                "rmsea.ci.upper" => "fit.rmsea.upper".to_string(),
                "npar" => "npar".to_string(),
                other => format!("fit.{other}"),
            };
            (b.number(&field).unwrap_or_else(|| panic!("no {field}")), if m.starts_with("rmsea.ci") || m == "rmsea.pvalue" { 1e-5 } else { tol_est })
        } else if rest.starts_with("rel.") {
            (b.number(rest).unwrap_or_else(|| panic!("no {rest}")), tol_est)
        } else if let Some(v) = rest.strip_prefix("r2.") {
            (b.number(&format!("r2.{v}")).unwrap_or_else(|| panic!("no r2.{v}")), tol_est)
        } else if let Some((kind, par)) = ["mi.", "epc.", "sepc."].iter().find_map(|p| rest.strip_prefix(p).map(|x| (*p, x))) {
            let k = mi_labels.iter().position(|l| l == par).unwrap_or_else(|| panic!("no modification index for {par}")) + 1;
            let f = match kind {
                "mi." => "mi",
                "epc." => "epc",
                _ => "sepc",
            };
            (b.number(&format!("mi.{k}.{f}")).unwrap(), tol_se)
        } else {
            let (par, field) = rest.rsplit_once('.').unwrap();
            let Some(k) = labels.iter().position(|l| l == par) else { panic!("{prefix}: no parameter {par}") };
            let got = b.number(&format!("par.{}.{field}", k + 1)).unwrap_or_else(|| panic!("{prefix}: no {field} for {par}"));
            (got, if field == "est" || field == "std" { tol_est } else { tol_se })
        };
        let err = (got - want).abs() / want.abs().max(1.0);
        worst.push((err, key.clone()));
        if err > tol {
            failures.push(format!("{key}: got {got}, lavaan gives {want} (relative error {err:e})"));
        }
        checked += 1;
    }
    assert!(failures.is_empty(), "{} of {checked} values differ:
{}", failures.len(), failures.join("
"));
    worst.sort_by(|a, c| c.0.total_cmp(&a.0));
    eprintln!("{prefix}: {checked} values, largest relative errors {:?}", &worst[..3.min(worst.len())]);
    checked
}

#[test]
fn confirmatory_factor_analysis() {
    let hs = data("holzinger.csv");
    let b = fit(&hs, serde_json::json!({ "model": HS }));
    assert!(compare(&b, "cfa", 1e-6, 1e-5) > 80);
    let b = fit(&hs, serde_json::json!({ "model": HS, "std_lv": true }));
    assert!(compare(&b, "cfastd", 1e-6, 1e-5) > 60);
    let b = fit(&hs, serde_json::json!({ "model": HS, "meanstructure": true }));
    assert!(compare(&b, "cfamean", 1e-6, 1e-5) > 80);
}

#[test]
fn higher_order_factor() {
    let hs = data("holzinger.csv");
    let b = fit(&hs, serde_json::json!({ "model": format!("{HS}\ng =~ visual + textual + speed") }));
    assert!(compare(&b, "ho", 1e-6, 1e-5) > 60);
}

#[test]
fn full_structural_model() {
    let pd = data("poldem.csv");
    let b = fit(&pd, serde_json::json!({ "model": PD }));
    // With the loadings held equal across waves the likelihood is very flat: lavaan's optimizers all stop where χ²
    // still changes in the eleventh digit and some estimates in the sixth or seventh. PrismStatistics reaches a lower
    // χ² (that is, a better maximum likelihood solution), so the estimates are compared to 1e-5 here.
    assert!(b.number("fit.chisq").unwrap() <= r()["pd.fit.chisq"].as_f64().unwrap() + 1e-12);
    assert!(compare(&b, "pd", 1e-5, 1e-5) > 100);
}

#[test]
fn path_analysis_with_fixed_x() {
    let hs = data("holzinger.csv");
    let b = fit(&hs, serde_json::json!({ "model": "x4 ~ a*x1 + x2\nx9 ~ b*x4 + c*x1\nx5 ~ x2\nab := a*b" }));
    assert!(compare(&b, "path", 1e-6, 1e-5) > 40);
    let b = fit(&hs, serde_json::json!({ "model": "x4 ~ a*x1 + x2
x9 ~ b*x4 + c*x1
x5 ~ x2
ab := a*b", "fixed_x": false }));
    assert!(compare(&b, "pathfree", 1e-6, 1e-5) > 50);
}

#[test]
fn model_errors_are_plain() {
    let hs = data("holzinger.csv");
    let err = |m: &str| sem::run(&hs, &serde_json::from_value(serde_json::json!({ "model": m })).unwrap()).unwrap_err().to_string();
    assert!(err("visual =~ x1 + nothere").contains("not a variable in the data"));
    assert!(err("x1 =~ x2 + x3").contains("can't also be a latent"));
    assert!(err("visual =~ x1 + x2\nab := q*2").contains("not a label"));
    // Two indicators and a free variance: not identified.
    let b = sem::run(&hs, &serde_json::from_value(serde_json::json!({ "model": "f =~ NA*x1 + x2\nf ~~ f" })).unwrap()).unwrap();
    assert!(matches!(b.status, Status::Failed { .. }));
}

#[test]
fn robust_maximum_likelihood() {
    let hs = data("holzinger.csv");
    let b = fit(&hs, serde_json::json!({ "model": HS, "estimator": "mlm" }));
    assert!(compare(&b, "mlm", 1e-6, 1e-5) > 90);
    let text = paragraph(&b).unwrap();
    assert!(text.contains("Satorra-Bentler") && text.contains("χ²(24) = 80.87") && text.contains("robust CFI = .932") && text.contains("90% CI [.070, .113]"), "{text}");
    let b = fit(&hs, serde_json::json!({ "model": HS, "estimator": "mlm", "h1_information": "unstructured" }));
    assert!(compare(&b, "mlmu", 1e-6, 1e-5) > 90);
    let b = fit(&hs, serde_json::json!({ "model": HS, "estimator": "mlr" }));
    assert!(compare(&b, "mlr", 1e-6, 1e-5) > 90);
    let pd = data("poldem.csv");
    let b = fit(&pd, serde_json::json!({ "model": PD, "estimator": "mlr" }));
    assert!(compare(&b, "pdmlr", 1e-5, 1e-5) > 100);
    // Observed predictors fixed at their sample moments: their own moments drop out of the scaling, as in lavaan.
    let path = "x4 ~ a*x1 + x2\nx9 ~ b*x4 + c*x1\nx5 ~ x2\nab := a*b";
    let b = fit(&hs, serde_json::json!({ "model": path, "estimator": "mlr" }));
    assert!(compare(&b, "pathmlr", 1e-6, 1e-5) > 40);
    let b = fit(&hs, serde_json::json!({ "model": path, "estimator": "mlm" }));
    assert!(compare(&b, "pathmlm", 1e-6, 1e-5) > 40);
}

#[test]
fn full_information_maximum_likelihood() {
    let hm = data("holzinger_missing.csv");
    // As with the political democracy model, lavaan stops slightly short of the maximum (its χ² is higher in the tenth
    // digit), so estimates are compared to 1e-5 and PrismStatistics' χ² must be no higher.
    let b = fit(&hm, serde_json::json!({ "model": HS, "missing": "fiml" }));
    assert_eq!(b.number("n").unwrap(), 301.0);
    assert!(b.number("fit.chisq").unwrap() <= r()["fiml.fit.chisq"].as_f64().unwrap() + 1e-12);
    assert!(compare(&b, "fiml", 1e-5, 1e-5) > 100);
    assert!(paragraph(&b).unwrap().starts_with("A confirmatory factor analysis was estimated by full-information maximum likelihood"));
    let b = fit(&hm, serde_json::json!({ "model": HS, "missing": "fiml", "estimator": "mlr" }));
    assert!(compare(&b, "fimlr", 1e-5, 1e-5) > 100);
}

/// The FIML-corrected robust CFI, TLI and RMSEA (Zhang and Savalei 2020) of robust fits with missing data, against
/// lavaan's cfi.robust, tli.robust, rmsea.robust, its interval and p value: a CFA (also across two groups), a path model
/// with observed predictors, and the political democracy model with values missing.
#[test]
fn fiml_corrected_robust_indices() {
    let hm = data("holzinger_missing.csv");
    let robust = ["cfi.robust", "tli.robust", "rmsea.robust", "rmsea.ci.lower.robust", "rmsea.ci.upper.robust", "rmsea.pvalue.robust"];
    let check = |b: &ResultBundle, prefix: &str| {
        let r = r();
        for k in robust {
            let (got, want) = (b.number(&format!("fit.{k}")).unwrap_or_else(|| panic!("{prefix}: no fit.{k}")), r[&format!("{prefix}.fit.{k}")].as_f64().unwrap());
            let err = (got - want).abs() / want.abs().max(1.0);
            eprintln!("{prefix}.{k}: {got} vs lavaan {want} (relative error {err:e})");
            assert!(err < 1e-6, "{prefix}.{k}: got {got}, lavaan gives {want} (relative error {err:e})");
        }
    };
    let b = fit(&hm, serde_json::json!({ "model": HS, "missing": "fiml", "estimator": "mlr" }));
    check(&b, "fimlr");
    let text = paragraph(&b).unwrap();
    assert!(text.contains("robust CFI = .936") && text.contains("robust RMSEA = .089, 90% CI [.065, .114]") && text.contains("FIML-corrected ones of Zhang and Savalei"), "{text}");
    let fit_table = b.tables.iter().find(|t| t.id == "fit").unwrap();
    let rows: Vec<String> = fit_table.rows.iter().map(|r| format!("{:?}", r[0])).collect();
    assert!(["Scaled CFI", "Robust CFI", "Robust RMSEA [90% CI]", "p (robust RMSEA ≤ .05)"].iter().all(|l| rows.iter().any(|r| r.contains(l))), "{rows:?}");
    assert!(b.method_note.contains("FIML-corrected ones of Zhang and Savalei") && !b.method_note.contains("not computed"), "{}", b.method_note);
    let b = fit(&hm, serde_json::json!({ "model": HS, "missing": "fiml", "estimator": "mlr", "group": "school" }));
    check(&b, "fimlrmg");
    assert!(compare(&b, "fimlrmg", 1e-5, 1e-5) > 150);
    let b = fit(&hm, serde_json::json!({ "model": "x4 ~ a*x2 + x3\nx9 ~ b*x4 + x3\nx5 ~ x2\nab := a*b", "missing": "fiml", "estimator": "mlr" }));
    check(&b, "fimlrpath");
    assert!(compare(&b, "fimlrpath", 1e-5, 1e-5) > 30);
    let pm = data("poldem_missing.csv");
    let b = fit(&pm, serde_json::json!({ "model": PD, "missing": "fiml", "estimator": "mlr" }));
    check(&b, "pdfimlr");
    assert!(compare(&b, "pdfimlr", 1e-5, 1e-5) > 100);
}

#[test]
fn multigroup_models() {
    let hs = data("holzinger.csv");
    for (step, equal) in [("configural", vec![]), ("metric", vec!["loadings"]), ("scalar", vec!["loadings", "intercepts"]), ("strict", vec!["loadings", "intercepts", "residuals"])] {
        let b = fit(&hs, serde_json::json!({ "model": HS, "group": "school", "group_equal": equal }));
        assert_eq!(b.text("group.1.label"), Some("Pasteur"));
        assert!(b.number("fit.chisq").unwrap() <= r()[&format!("mg{step}.fit.chisq")].as_f64().unwrap() + 1e-9, "{step}");
        assert!(compare(&b, &format!("mg{step}"), 1e-5, 1e-5) > 150, "{step}");
    }
    let b = fit(&hs, serde_json::json!({ "model": HS, "group": "school", "group_equal": ["loadings", "intercepts"], "group_partial": ["x3 ~1"] }));
    assert!(compare(&b, "mgpartial", 1e-5, 1e-5) > 150);
    let b = fit(&hs, serde_json::json!({ "model": HS, "group": "school", "group_equal": ["loadings"], "std_lv": true }));
    assert!(compare(&b, "mgstd", 1e-5, 1e-5) > 150);
    let b = fit(&hs, serde_json::json!({ "model": HS, "group": "school", "group_equal": ["loadings", "intercepts"], "estimator": "mlr" }));
    for k in ["chisq.scaled", "chisq.scaling.factor", "cfi.robust", "rmsea.robust"] {
        let (got, want) = (b.number(&format!("fit.{k}")).unwrap(), r()[&format!("mgrscalar.fit.{k}")].as_f64().unwrap());
        assert!((got - want).abs() / want.abs().max(1.0) < 1e-6, "{k}: {got} vs {want}");
    }
}

#[test]
fn reliability_and_validity() {
    let hs = data("holzinger.csv");
    let b = fit(&hs, serde_json::json!({ "model": HS }));
    let r = r();
    let mut n = 0;
    for (k, want) in r.iter().filter(|(k, _)| k.starts_with("rel.")) {
        let got = b.number(k).unwrap_or_else(|| panic!("no {k}"));
        assert!((got - want.as_f64().unwrap()).abs() < 1e-6, "{k}: {got} vs {want}");
        n += 1;
    }
    assert_eq!(n, 12);
}

/// The paragraph names the grouping variable, with a label that differs in quotes (PS-151).
#[test]
fn invariance_paragraph_names_the_group_variable() {
    let mut hs = data("holzinger.csv");
    let spec = serde_json::from_value(serde_json::json!({ "model": HS, "group": "school" })).unwrap();
    assert!(paragraph(&sem::invariance::run(&hs, &spec).unwrap()).unwrap().starts_with("Measurement invariance across school was tested"));
    hs.variable_mut("school").unwrap().label = "Where the pupils go to school".into();
    let text = paragraph(&sem::invariance::run(&hs, &spec).unwrap()).unwrap();
    assert!(text.starts_with("Measurement invariance across the groups of school (\"Where the pupils go to school\") was tested"), "{text}");
}

#[test]
fn modification_indices_under_fiml() {
    // PS-150: lavaan's modindices() with missing = "ml" (reference/make_fiml_mi_reference.R), every index of at least
    // 3.84, for a factor model and for one with an observed predictor (whose missing cases are dropped, as fixed.x does).
    let hm = data("holzinger_missing.csv");
    let r: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(reference_dir().join("fiml_mi_reference.json")).unwrap()).unwrap();
    for (key, model) in [("cfa", HS), ("pred", "visual =~ x1 + x2 + x3\ntextual =~ x4 + x5 + x6\ntextual ~ visual + x7")] {
        let b = fit(&hm, serde_json::json!({ "model": model, "missing": "fiml" }));
        assert!(b.tables.iter().any(|t| t.id == "modindices"), "{key}: no table");
        let n = b.number("mi.count").unwrap() as usize;
        let got: std::collections::HashMap<String, (f64, f64)> = (1..=n).map(|k| (b.text(&format!("mi.{k}.label")).unwrap().replace(' ', ""), (b.number(&format!("mi.{k}.mi")).unwrap(), b.number(&format!("mi.{k}.epc")).unwrap()))).collect();
        let mut count = 0;
        for (k, want) in r.iter().filter(|(k, _)| k.starts_with(&format!("{key}.")) && k.ends_with(".mi")) {
            let label = &k[key.len() + 1..k.len() - 3];
            let (mi, epc) = got.get(label).unwrap_or_else(|| panic!("{key}: no index for {label}"));
            let (wmi, wepc) = (want.as_f64().unwrap(), r[&format!("{key}.{label}.epc")].as_f64().unwrap());
            assert!((mi - wmi).abs() <= 1e-4 * wmi.max(1.0), "{key} {label}: MI {mi} vs lavaan {wmi}");
            assert!((epc - wepc).abs() <= 1e-4 * wepc.abs().max(1.0), "{key} {label}: EPC {epc} vs lavaan {wepc}");
            count += 1;
        }
        assert!(count >= 3, "{key}: {count}");
    }
}

#[test]
fn invariance_score_tests_and_latent_means() {
    // PS-150: lavTestScore's univariate tests of the metric and scalar constraints, and the scalar model's latent means
    // (reference/make_invariance_more_reference.R).
    let hs = data("holzinger.csv");
    let b = sem::invariance::run(&hs, &serde_json::from_value(serde_json::json!({ "model": HS, "group": "school" })).unwrap()).unwrap();
    let r: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(reference_dir().join("invariance_more_reference.json")).unwrap()).unwrap();
    let mut n = 0;
    for (key, want) in r.iter().filter(|(k, _)| k.starts_with("score.")) {
        let got = b.number(key).unwrap_or_else(|| panic!("no {key}"));
        let want = want.as_f64().unwrap();
        // A score statistic is a squared gradient at the constrained optimum, so it carries both programs' convergence
        // error magnified; 1e-4 covers lavaan's stopping rule (its values agree here to four or five digits).
        assert!((got - want).abs() <= 1e-4 * want.abs().max(1.0), "{key}: {got} vs lavaan {want}");
        n += 1;
    }
    assert_eq!(n, 21);
    for f in ["visual", "textual", "speed"] {
        for k in ["est", "se"] {
            let (got, want) = (b.number(&format!("lmean.{f}.Grant-White.{k}")).unwrap(), r[&format!("lmean.{f}.{k}")].as_f64().unwrap());
            assert!((got - want).abs() <= 1e-5 * want.abs().max(1.0), "{f} {k}: {got} vs lavaan {want}");
        }
    }
    assert!(b.tables.iter().any(|t| t.id == "latent_means") && b.tables.iter().any(|t| t.id == "score_scalar"));
}

#[test]
fn measurement_invariance() {
    let hs = data("holzinger.csv");
    let run = |est: &str| sem::invariance::run(&hs, &serde_json::from_value(serde_json::json!({ "model": HS, "group": "school", "estimator": est })).unwrap()).unwrap();
    let r = r();
    let close = |got: f64, key: &str, tol: f64| {
        let want = r[key].as_f64().unwrap();
        assert!((got - want).abs() / want.abs().max(1.0) <= tol, "{key}: {got} vs {want}");
    };
    let b = run("ml");
    assert_eq!(b.number("steps"), Some(4.0));
    let text = paragraph(&b).unwrap();
    assert!(text.contains("metric invariance was not rejected (Δχ²(6) = 8.19, *p* = .224; ΔCFI = −.002") && text.contains("scalar invariance was rejected"), "{text}");
    // The checks (PS-198): the configural model fits poorly by the usual cut-offs (lavaan: CFI .923, RMSEA .097), and
    // CFI drops by more than .010 at the scalar step.
    let check = |id: &str| b.diagnostics.iter().find(|d| d.id == id).unwrap();
    assert_eq!(check("baseline").state, prism_engine::result::DiagnosticState::ReviewNeeded, "{}", check("baseline").message);
    assert!(check("steps").message.contains("not the scalar (equal loadings and intercepts) one"), "{}", check("steps").message);
    for (k, step) in ["configural", "metric", "scalar", "strict"].iter().enumerate() {
        let key = format!("step.{}", k + 1);
        close(b.number(&format!("{key}.chisq")).unwrap(), &format!("mg{step}.fit.chisq"), 1e-8);
        close(b.number(&format!("{key}.cfi")).unwrap(), &format!("mg{step}.fit.cfi"), 1e-8);
        if k > 0 {
            close(b.number(&format!("{key}.dchisq")).unwrap(), &format!("inv.{step}.dchisq"), 1e-7);
            close(b.number(&format!("{key}.ddf")).unwrap(), &format!("inv.{step}.ddf"), 0.0);
            close(b.number(&format!("{key}.p")).unwrap(), &format!("inv.{step}.p"), 1e-7);
        }
    }
    let b = run("mlr");
    for (k, step) in ["configural", "metric", "scalar", "strict"].iter().enumerate() {
        let key = format!("step.{}", k + 1);
        close(b.number(&format!("{key}.cfi")).unwrap(), &format!("mgr{step}.fit.cfi.robust"), 1e-6);
        // The scaled difference divides by (df₁c₁ − df₀c₀)/Δdf, a small difference of two large products, which
        // multiplies the 1e-6 differences in the scaling factors (from lavaan's looser optimum) about ninefold.
        if k > 0 {
            close(b.number(&format!("{key}.dchisq")).unwrap(), &format!("invr.{step}.dchisq"), 2e-5);
            close(b.number(&format!("{key}.p")).unwrap(), &format!("invr.{step}.p"), 2e-5);
        }
    }
}

/// Measurement invariance with values missing, by FIML and MLR: each step's CFI and RMSEA are lavaan's FIML-corrected
/// cfi.robust and rmsea.robust, and the steps are compared by the scaled difference test.
#[test]
fn measurement_invariance_with_missing_data() {
    let hm = data("holzinger_missing.csv");
    let b = sem::invariance::run(&hm, &serde_json::from_value(serde_json::json!({ "model": HS, "group": "school", "estimator": "mlr", "missing": "fiml" })).unwrap()).unwrap();
    let r = r();
    let close = |got: f64, key: &str, tol: f64| {
        let want = r[key].as_f64().unwrap();
        let err = (got - want).abs() / want.abs().max(1.0);
        eprintln!("{key}: {got} vs lavaan {want} (relative error {err:e})");
        assert!(err <= tol, "{key}: {got} vs {want}");
    };
    assert_eq!(b.number("steps"), Some(4.0));
    assert!(b.method_note.contains("FIML-corrected ones of Zhang and Savalei (2020), as lavaan reports them."), "{}", b.method_note);
    for (k, step) in ["configural", "metric", "scalar", "strict"].iter().enumerate() {
        let key = format!("step.{}", k + 1);
        close(b.number(&format!("{key}.chisq")).unwrap(), &format!("mgmr{step}.fit.chisq"), 1e-7);
        close(b.number(&format!("{key}.df")).unwrap(), &format!("mgmr{step}.fit.df"), 0.0);
        close(b.number(&format!("{key}.cfi")).unwrap(), &format!("mgmr{step}.fit.cfi.robust"), 1e-6);
        close(b.number(&format!("{key}.rmsea")).unwrap(), &format!("mgmr{step}.fit.rmsea.robust"), 1e-6);
        close(b.number(&format!("{key}.srmr")).unwrap(), &format!("mgmr{step}.fit.srmr"), 1e-6);
        if k > 0 {
            close(b.number(&format!("{key}.ddf")).unwrap(), &format!("invmr.{step}.ddf"), 0.0);
            close(b.number(&format!("{key}.dchisq")).unwrap(), &format!("invmr.{step}.dchisq"), 2e-5);
            close(b.number(&format!("{key}.p")).unwrap(), &format!("invmr.{step}.p"), 2e-5);
        }
    }
}

/// Measurement invariance of a model with an observed predictor (fixed at its sample moments), by ML and by MLR.
#[test]
fn measurement_invariance_with_a_covariate() {
    let hs = data("holzinger.csv");
    let model = format!("{HS}\nvisual + textual + speed ~ ageyr");
    let run = |est: &str| sem::invariance::run(&hs, &serde_json::from_value(serde_json::json!({ "model": model, "group": "school", "estimator": est })).unwrap()).unwrap();
    let r = r();
    let close = |got: f64, key: &str, tol: f64| {
        let want = r[key].as_f64().unwrap();
        assert!((got - want).abs() / want.abs().max(1.0) <= tol, "{key}: {got} vs {want}");
    };
    for (est, fitp, invp) in [("ml", "mgx", "invx"), ("mlr", "mgxr", "invxr")] {
        let b = run(est);
        assert_eq!(b.number("steps"), Some(4.0));
        for (k, step) in ["configural", "metric", "scalar", "strict"].iter().enumerate() {
            let key = format!("step.{}", k + 1);
            close(b.number(&format!("{key}.chisq")).unwrap(), &format!("{fitp}{step}.fit.chisq"), 1e-7);
            close(b.number(&format!("{key}.df")).unwrap(), &format!("{fitp}{step}.fit.df"), 0.0);
            if est == "ml" {
                close(b.number(&format!("{key}.cfi")).unwrap(), &format!("{fitp}{step}.fit.cfi"), 1e-7);
                close(b.number(&format!("{key}.rmsea")).unwrap(), &format!("{fitp}{step}.fit.rmsea"), 1e-7);
            } else {
                close(b.number(&format!("{key}.cfi")).unwrap(), &format!("{fitp}{step}.fit.cfi.robust"), 1e-6);
                close(b.number(&format!("{key}.rmsea")).unwrap(), &format!("{fitp}{step}.fit.rmsea.robust"), 1e-6);
            }
            if k > 0 {
                // lavTestLRT's table holds the difference to about ten digits; the scaled difference amplifies the
                // scaling factors' 1e-6 differences as in measurement_invariance.
                let tol = if est == "ml" { 1e-7 } else { 2e-5 };
                close(b.number(&format!("{key}.dchisq")).unwrap(), &format!("{invp}.{step}.dchisq"), tol);
                close(b.number(&format!("{key}.p")).unwrap(), &format!("{invp}.{step}.p"), tol);
            }
        }
    }
}

/// Bootstrap intervals use resampling that can't reproduce R's random draws, so they are checked for sense: the
/// bootstrap standard errors agree with the robust (MLR) ones within sampling error (these data are not normal, and
/// lavaan's bootstrap SEs track its MLR ones the same way), the intervals contain the estimate, the indirect effect's
/// interval is not symmetric, and the same seed gives the same result.
#[test]
fn bootstrap_intervals() {
    let hs = data("holzinger.csv");
    let model = "x4 ~ a*x1 + x2\nx9 ~ b*x4 + c*x1\nx5 ~ x2\nab := a*b";
    let plain = fit(&hs, serde_json::json!({ "model": model, "estimator": "mlr" }));
    let boot = fit(&hs, serde_json::json!({ "model": model, "bootstrap": 500, "seed": 7 }));
    assert_eq!(boot.number("boot.used"), Some(500.0));
    let n = boot.number("par.count").unwrap() as usize;
    for k in 1..=n {
        let key = format!("par.{k}");
        let (Some(se_b), Some(se_a)) = (boot.number(&format!("{key}.se")), plain.number(&format!("{key}.se"))) else { continue };
        let ratio = se_b / se_a;
        assert!((0.85..1.15).contains(&ratio), "{}: bootstrap SE {se_b} vs robust {se_a}", boot.text(&format!("{key}.label")).unwrap());
        let est = boot.number(&format!("{key}.est")).unwrap();
        assert!(boot.number(&format!("{key}.lower")).unwrap() < est && est < boot.number(&format!("{key}.upper")).unwrap());
    }
    let ab = (1..=n).find(|k| boot.text(&format!("par.{k}.label")).unwrap().starts_with("ab :=")).unwrap();
    let (est, lo, hi) = (boot.number(&format!("par.{ab}.est")).unwrap(), boot.number(&format!("par.{ab}.lower")).unwrap(), boot.number(&format!("par.{ab}.upper")).unwrap());
    assert!(((est - lo) - (hi - est)).abs() > 1e-6, "an indirect effect's percentile interval is not symmetric");
    let again = fit(&hs, serde_json::json!({ "model": model, "bootstrap": 500, "seed": 7 }));
    assert_eq!(again.number(&format!("par.{ab}.lower")), Some(lo));
    let bc = fit(&hs, serde_json::json!({ "model": model, "bootstrap": 500, "seed": 7, "bias_corrected": true }));
    assert_ne!(bc.number(&format!("par.{ab}.lower")), Some(lo));
    assert!(bc.method_note.contains("bias-corrected percentile intervals are from 500 bootstrap resamples"));
}

#[test]
fn ordinal_indicators_by_wlsmv() {
    let ho = data("holzinger_ordinal.csv");
    let r = r();
    // The sample statistics: polychoric correlations, and entries of their asymptotic covariance Γ (thresholds first,
    // then correlations column by column, as lavaan orders them).
    let cats: Vec<Vec<usize>> = (1..=9)
        .map(|i| ho.numeric_cells(&format!("x{i}")).unwrap().iter().map(|c| match c { prism_engine::model::NumericCell::Value(v) => *v as usize - 1, _ => panic!("complete") }).collect())
        .collect();
    let smp = sem::ordinal::sample(&cats, &[4; 9]).unwrap();
    for (k, want) in r.iter().filter(|(k, _)| k.starts_with("ord.polychoric.")) {
        let pair: Vec<&str> = k["ord.polychoric.".len()..].split('.').collect();
        let (j, i) = (pair[0][1..].parse::<usize>().unwrap() - 1, pair[1][1..].parse::<usize>().unwrap() - 1);
        // lavaan's polychoric optimizer stops within about 3e-8 of the maximum (for x6 and x7 an independent
        // maximization with mvtnorm agrees with PrismStatistics to 2e-9), so 1e-7 here.
        assert!((smp.r[i][j] - want.as_f64().unwrap()).abs() < 1e-7, "{k}: {} vs {want}", smp.r[i][j]);
    }
    for (a, c) in [(1, 1), (28, 28), (28, 29), (1, 28)] {
        let want = r[&format!("ord.gamma.{a}.{c}")].as_f64().unwrap();
        assert!((smp.gamma[a - 1][c - 1] - want).abs() < 1e-6 * want.abs().max(1.0), "gamma {a},{c}: {} vs {want}", smp.gamma[a - 1][c - 1]);
    }
    let b = fit(&ho, serde_json::json!({ "model": HS, "estimator": "wlsmv" }));
    let shift = b.number("fit.chisq.scaled").unwrap() - b.number("fit.chisq").unwrap() / b.number("fit.chisq.scaling.factor").unwrap();
    assert!((shift - r["ord.fit.shift"].as_f64().unwrap()).abs() < 1e-6, "shift {shift}");
    assert!(compare(&b, "ord", 1e-6, 1e-5) > 150);
    let text = paragraph(&b).unwrap();
    assert!(text.contains("polychoric correlations") && text.contains("χ²(24) = 74.15") && text.contains("scaled CFI = .962"), "{text}");
}

#[test]
fn path_diagram_figure() {
    let pd = data("poldem.csv");
    let b = fit(&pd, serde_json::json!({ "model": PD }));
    let chart = b.charts.iter().find(|c| c.id == "diagram").expect("a path diagram");
    assert!(chart.alt.contains("dem60 is a latent variable measured by y1 (") && chart.alt.contains("Paths: ind60 to dem60 (.45)"), "{}", chart.alt);
    assert!(chart.svg.contains(r#"data-param="dem65 ~ dem60""#));
    if let Ok(dir) = std::env::var("PRISM_DIAGRAM_DIR") {
        std::fs::write(format!("{dir}/pd.svg"), &chart.svg).unwrap();
        let hs = data("holzinger.csv");
        let c = fit(&hs, serde_json::json!({ "model": format!("{HS}\ng =~ visual + textual + speed") }));
        std::fs::write(format!("{dir}/ho.svg"), &c.charts[0].svg).unwrap();
        let c = fit(&hs, serde_json::json!({ "model": HS }));
        std::fs::write(format!("{dir}/cfa.svg"), &c.charts[0].svg).unwrap();
    }
}

#[test]
fn latent_growth_curves() {
    let g = data("growth.csv");
    let lg = "i =~ 1*t1 + 1*t2 + 1*t3 + 1*t4
s =~ 0*t1 + 1*t2 + 2*t3 + 3*t4";
    let b = fit(&g, serde_json::json!({ "model": lg, "growth": true }));
    assert!(compare(&b, "lgm", 1e-6, 1e-5) > 70);
    assert_eq!(b.title, "Latent Growth Model");
    assert!(paragraph(&b).unwrap().starts_with("A latent growth model was estimated by maximum likelihood"));
    // Growth factors are not measured constructs: no composite reliability, AVE or HTMT (PS-151).
    assert!(b.number("rel.omega.i").is_none() && b.number("rel.omega.s").is_none() && !b.tables.iter().any(|t| t.id.contains("htmt")), "{:?}", b.tables.iter().map(|t| &t.id).collect::<Vec<_>>());
    assert!(!paragraph(&b).unwrap().contains("Composite reliability"));
    let b = fit(&g, serde_json::json!({ "model": format!("{lg}
i + s ~ x1 + x2
t1 ~ c1
t2 ~ c2
t3 ~ c3
t4 ~ c4"), "growth": true }));
    assert!(compare(&b, "lgmc", 1e-6, 1e-5) > 150);
}

#[test]
fn two_level_models() {
    let d = data("twolevel.csv");
    let m = "level: 1\n  fw =~ y1 + y2 + y3\n  fw ~ x1 + x2 + x3\nlevel: 2\n  fb =~ y1 + y2 + y3\n  fb ~ w1 + w2";
    let b = fit(&d, serde_json::json!({ "model": m, "cluster": "cluster" }));
    // lavaan's two-level optimizer stops early (it fails outright with a tighter tolerance): its between-level
    // estimates are good to about 1e-4, and PrismStatistics reaches a lower χ².
    assert!(b.number("fit.chisq").unwrap() <= r()["ml.fit.chisq"].as_f64().unwrap() + 1e-9);
    assert!(compare(&b, "ml", 2e-4, 2e-4) > 100);
    let text = paragraph(&b).unwrap();
    assert!(text.starts_with("A two-level structural equation model was estimated by maximum likelihood (*N* = 2,500 in 200 clusters)"), "{text}");
    assert_eq!(b.charts.len(), 2);
    let b = fit(&d, serde_json::json!({ "model": "level: 1\n  fw =~ y1 + y2 + y3\nlevel: 2\n  fb =~ y1 + y2 + y3", "cluster": "cluster" }));
    assert!(compare(&b, "mlcfa", 2e-4, 2e-4) > 40);
}

#[test]
fn two_level_predictor_at_both_levels() {
    // y1 predicts y2 within and between clusters; with fixed.x (lavaan's default) and without it the model is
    // saturated (χ² 0 on 0 df) and the slopes are lavaan's (reference/make_twolevel_fixedx_reference.R).
    let d = data("twolevel.csv");
    let r: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(reference_dir().join("twolevel_fixedx_reference.json")).unwrap()).unwrap();
    let m = "level: 1\n  y2 ~ y1\nlevel: 2\n  y2 ~ y1 + w1";
    for (prefix, fx) in [("fx", true), ("nfx", false)] {
        let b = fit(&d, serde_json::json!({ "model": m, "cluster": "cluster", "fixed_x": fx }));
        assert_eq!(b.number("fit.df"), Some(0.0), "{prefix}");
        assert!(b.number("fit.chisq").unwrap() < 1e-4, "{prefix}: χ² {:?}", b.number("fit.chisq"));
        let n = b.number("par.count").unwrap() as usize;
        for (par, level, key) in [("y2~y1", "within", "y2~y1.1"), ("y2~y1", "between", "y2~y1.2"), ("y2~w1", "between", "y2~w1.2")] {
            let k = (1..=n).find(|&k| b.text(&format!("par.{k}.label")).unwrap().replace(' ', "") == par && b.text(&format!("par.{k}.group")).as_deref() == Some(level)).unwrap_or_else(|| panic!("{prefix}: no {level} {par}"));
            for (field, tol) in [("est", 1e-4), ("se", 2e-3)] {
                let (got, want) = (b.number(&format!("par.{k}.{field}")).unwrap(), r[&format!("{prefix}.{key}.{field}")].as_f64().unwrap());
                assert!((got - want).abs() <= tol * want.abs().max(1.0), "{prefix} {level} {par} {field}: {got} vs lavaan {want}");
            }
        }
    }
}

#[test]
fn two_level_defined_parameters_and_constraints() {
    // PS-150: a contextual effect (between slope less within slope) and the same slope at both levels, by a shared
    // label or by b1 == b2 (reference/make_twolevel_fixedx_reference.R).
    let d = data("twolevel.csv");
    let r: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(reference_dir().join("twolevel_fixedx_reference.json")).unwrap()).unwrap();
    let want = |k: &str| r[k].as_f64().unwrap();
    let b = fit(&d, serde_json::json!({ "model": "level: 1\n  y2 ~ bw*y1\nlevel: 2\n  y2 ~ bb*y1 + w1\n  ctx := bb - bw", "cluster": "cluster" }));
    assert!((b.number("def.ctx.est").unwrap() - want("ctx.est")).abs() < 1e-4, "{:?}", b.number("def.ctx.est"));
    assert!((b.number("def.ctx.se").unwrap() - want("ctx.se")).abs() < 2e-3 * want("ctx.se"), "{:?}", b.number("def.ctx.se"));
    assert!(b.tables.iter().any(|t| t.id == "defined"));
    for m in ["level: 1\n  y2 ~ b*y1\nlevel: 2\n  y2 ~ b*y1 + w1", "level: 1\n  y2 ~ b1*y1\nlevel: 2\n  y2 ~ b2*y1 + w1\n  b1 == b2"] {
        let b = fit(&d, serde_json::json!({ "model": m, "cluster": "cluster" }));
        assert_eq!(b.number("fit.df"), Some(want("eq.fit.df")), "{m}");
        assert!((b.number("fit.chisq").unwrap() - want("eq.fit.chisq")).abs() < 1e-4 * want("eq.fit.chisq"), "{m}: {:?}", b.number("fit.chisq"));
        let n = b.number("par.count").unwrap() as usize;
        for level in ["within", "between"] {
            let k = (1..=n).find(|&k| b.text(&format!("par.{k}.label")).unwrap().replace(' ', "") == "y2~y1" && b.text(&format!("par.{k}.group")).as_deref() == Some(level)).unwrap();
            assert!((b.number(&format!("par.{k}.est")).unwrap() - want("eq.b.est")).abs() < 1e-4, "{m} {level}");
            assert!((b.number(&format!("par.{k}.se")).unwrap() - want("eq.b.se")).abs() < 2e-3 * want("eq.b.se"), "{m} {level}");
        }
    }
    let err = sem::run(&d, &serde_json::from_value(serde_json::json!({ "model": "level: 1\n  y2 ~ y1\nlevel: 2\n  y2 ~ y1\n  q := nope * 2", "cluster": "cluster" })).unwrap()).unwrap_err().to_string();
    assert!(err.contains("nope"), "{err}");
}

#[test]
fn a_two_indicator_factor_correlated_with_another_is_identified() {
    // Two indicators are enough when the factor correlates with another (lavaan: χ²(4) = 7.0199145016, the second
    // loading 0.4753912313, the covariance 0.4629943715).
    let hs = data("holzinger.csv");
    let b = fit(&hs, serde_json::json!({ "model": "visual =~ x1 + x2\ntextual =~ x4 + x5 + x6" }));
    assert!((b.number("fit.chisq").unwrap() - 7.019_914_501_6).abs() < 1e-6, "{:?}", b.number("fit.chisq"));
    assert_eq!(b.number("fit.df"), Some(4.0));
    let est = |label: &str| (1..=b.number("par.count").unwrap() as usize).find(|k| b.text(&format!("par.{k}.label")) == Some(label)).and_then(|k| b.number(&format!("par.{k}.est"))).unwrap();
    assert!((est("visual =~ x2") - 0.475_391_231_3).abs() < 1e-6);
    assert!((est("visual ~~ textual") - 0.462_994_371_5).abs() < 1e-6);
}
