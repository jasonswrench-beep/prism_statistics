//! The 3PL, trait scores and information of item response models (PS-112) against mirt: coef(), M2(), fscores(EAP),
//! empirical_rxx(), testinfo() and iteminfo() (reference/make_irt_more_reference.R).

use prism_engine::analysis::irt;
use prism_engine::import::read_file;
use prism_engine::result::Status;
use prism_engine::{Dataset, ResultBundle};

fn reference_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("reference")
}

fn data(name: &str) -> Dataset {
    read_file(&reference_dir().join(name)).unwrap().0
}

fn r() -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(reference_dir().join("irt_more_reference.json")).unwrap()).unwrap()
}

fn fit(ds: &Dataset, items: &[&str], model: &str) -> ResultBundle {
    let b = irt::run(ds, &serde_json::from_value(serde_json::json!({ "items": items, "model": model })).unwrap()).unwrap();
    assert_eq!(b.status, Status::Ok, "{:?}", b.status);
    b
}

fn close(got: Option<f64>, want: &serde_json::Value, tol: f64, what: &str) {
    let got = got.unwrap_or_else(|| panic!("no field for {what}"));
    let want = want.as_f64().unwrap_or_else(|| panic!("no reference value for {what}"));
    assert!((got - want).abs() <= tol * want.abs().max(1.0), "{what}: {got}, mirt gives {want}");
}

#[test]
fn three_parameter_logistic_matches_mirt() {
    let r = r();
    let ds = data("threepl_data.csv");
    let items = ["q1", "q2", "q3", "q4", "q5", "q6"];
    let b = fit(&ds, &items, "3pl");
    // The maximum: PrismStatistics' log-likelihood must be at least mirt's.
    let ll = b.number("logl").unwrap();
    assert!(ll >= r["tpl.logl"].as_f64().unwrap() - 1e-7, "{ll}");
    close(Some(ll), &r["tpl.logl"], 1e-8, "log-likelihood");
    for it in items {
        close(b.number(&format!("a1.{it}")), &r[format!("tpl.a.{it}")], 1e-4, &format!("a {it}"));
        close(b.number(&format!("d.{it}")), &r[format!("tpl.d.{it}")], 1e-4, &format!("d {it}"));
        close(b.number(&format!("g.{it}")), &r[format!("tpl.g.{it}")], 1e-4, &format!("g {it}"));
        close(b.number(&format!("a1.se.{it}")), &r[format!("tpl.a.se.{it}")], 2e-3, &format!("SE a {it}"));
        close(b.number(&format!("d.se.{it}")), &r[format!("tpl.d.se.{it}")], 2e-3, &format!("SE d {it}"));
        close(b.number(&format!("logit_g.se.{it}")), &r[format!("tpl.lg.se.{it}")], 2e-3, &format!("SE logit g {it}"));
    }
    // M2 against the formula written out in R; mirt's M2() gives a different value for the 3PL (tpl.m2.mirt).
    close(b.number("m2"), &r["tpl.m2"], 1e-5, "M2");
    close(b.number("m2.df"), &r["tpl.m2.df"], 0.0, "M2 df");
    for i in 0..5 {
        close(b.number(&format!("theta.{}", i + 1)), &r["tpl.eap"][i], 1e-4, "EAP");
        close(b.number(&format!("theta.se.{}", i + 1)), &r["tpl.eap.se"][i], 1e-4, "EAP SE");
        close(b.number(&format!("info.{}", i + 1)), &r["tpl.info"][i], 1e-4, "test information");
        close(b.number(&format!("info.{}.q3", i + 1)), &r["tpl.info.q3"][i], 1e-4, "item information");
    }
    close(b.number("theta.rxx"), &r["tpl.rxx"], 1e-4, "marginal reliability");
    assert!(b.charts.iter().any(|c| c.id == "item_information"));
    assert!(b.title.starts_with("Three-Parameter"));
}

#[test]
fn trait_scores_and_information_match_mirt() {
    let r = r();
    let lsat = fit(&data("lsat7.csv"), &["i1", "i2", "i3", "i4", "i5"], "graded");
    for i in 0..5 {
        close(lsat.number(&format!("theta.{}", i + 1)), &r["lsat.eap"][i], 1e-5, "LSAT EAP");
        close(lsat.number(&format!("theta.se.{}", i + 1)), &r["lsat.eap.se"][i], 1e-5, "LSAT EAP SE");
        close(lsat.number(&format!("info.{}", i + 1)), &r["lsat.info"][i], 1e-5, "LSAT information");
        close(lsat.number(&format!("info.{}.i2", i + 1)), &r["lsat.info.i2"][i], 1e-5, "LSAT item 2 information");
    }
    close(lsat.number("theta.rxx"), &r["lsat.rxx"], 1e-5, "LSAT marginal reliability");
    let sci = fit(&data("science.csv"), &["Comfort", "Work", "Future", "Benefit"], "graded");
    for i in 0..5 {
        close(sci.number(&format!("theta.{}", i + 1)), &r["sci.eap"][i], 1e-5, "Science EAP");
        close(sci.number(&format!("theta.se.{}", i + 1)), &r["sci.eap.se"][i], 1e-5, "Science EAP SE");
        close(sci.number(&format!("info.{}", i + 1)), &r["sci.info"][i], 1e-5, "Science information");
    }
    // Four four-category items: 10 moments and 16 parameters, so M2* has nothing to test, and the check says why.
    let fit_check = sci.diagnostics.iter().find(|d| d.id == "fit").unwrap();
    assert!(fit_check.message.contains("10 moments") && fit_check.message.contains("16 free parameters"), "{}", fit_check.message);
}
