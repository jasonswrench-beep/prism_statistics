//! Factorial MANOVA, MANOVA follow-up comparisons and linear discriminant analysis (PS-86) against R: car::Manova
//! (type III, sum-to-zero contrasts), TukeyHSD and pairwise.t.test, and MASS::lda (reference/make_manova_reference.R).

use prism_engine::analysis::{discriminant, manova};
use prism_engine::import::read_file;
use prism_engine::model::ValueLabel;
use prism_engine::result::Status;
use prism_engine::templates::paragraph;
use prism_engine::{Dataset, ResultBundle};

fn reference_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("reference")
}

fn preview() -> Dataset {
    let (mut ds, _) = read_file(&reference_dir().join("preview.csv")).unwrap();
    let c = ds.variable_mut("cond").unwrap();
    c.value_labels = [(1.0, "Lecture"), (2.0, "Discussion"), (3.0, "Online")].iter().map(|(v, l)| ValueLabel { value: *v, label: l.to_string() }).collect();
    c.missing_values = vec![9.0];
    for v in ["pre", "post"] {
        ds.variable_mut(v).unwrap().missing_values = vec![-99.0];
    }
    ds
}

fn r() -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(reference_dir().join("manova_reference.json")).unwrap()).unwrap()
}

fn num(b: &ResultBundle, k: &str) -> f64 {
    b.number(k).unwrap_or_else(|| panic!("no field {k}"))
}

fn close(got: f64, want: &serde_json::Value, tol: f64, what: &str) {
    let want = want.as_f64().unwrap_or_else(|| panic!("no reference value for {what}"));
    assert!((got - want).abs() <= tol * want.abs().max(1.0), "{what}: {got}, R gives {want}");
}

#[test]
fn factorial_manova_matches_car_type_iii() {
    let r = r();
    let b = manova::run(&preview(), &serde_json::from_value(serde_json::json!({ "dependent": ["pre", "post", "score"], "factor": "cond", "factors": ["sex"] })).unwrap()).unwrap();
    assert!(matches!(b.status, Status::Ok), "{:?}", b.status);
    close(num(&b, "n"), &r["fac.n"], 0.0, "n");
    for (e, key) in [(1, "cond"), (2, "sex"), (3, "condxsex")] {
        close(num(&b, &format!("effect.{e}.pillai.stat")), &r[format!("fac.{key}.pillai")], 1e-9, &format!("{key} Pillai"));
        close(num(&b, &format!("effect.{e}.pillai.F")), &r[format!("fac.{key}.pillai.F")], 1e-9, &format!("{key} Pillai F"));
        close(num(&b, &format!("effect.{e}.pillai.df2")), &r[format!("fac.{key}.pillai.df2")], 1e-9, &format!("{key} Pillai df2"));
        close(num(&b, &format!("effect.{e}.wilks.stat")), &r[format!("fac.{key}.wilks")], 1e-9, &format!("{key} Wilks"));
        close(num(&b, &format!("effect.{e}.wilks.F")), &r[format!("fac.{key}.wilks.F")], 1e-9, &format!("{key} Wilks F"));
        close(num(&b, &format!("effect.{e}.hotelling.stat")), &r[format!("fac.{key}.hl")], 1e-9, &format!("{key} HL"));
        close(num(&b, &format!("effect.{e}.roy.stat")), &r[format!("fac.{key}.roy")], 1e-9, &format!("{key} Roy"));
        for j in 0..3 {
            close(num(&b, &format!("dv.{}.effect.{e}.F", j + 1)), &r[format!("fac.{key}.uni.F")][j], 1e-9, &format!("{key} univariate F {j}"));
        }
    }
    assert_eq!(b.text("effect.3.label"), Some("cond × sex"));
    assert!(b.tables.iter().any(|t| t.id == "boxm"));
    let text = paragraph(&b).unwrap();
    assert!(text.contains("2-way multivariate analysis") && text.contains("the cond × sex interaction"), "{text}");
}

#[test]
fn manova_follow_ups_match_tukey_and_bonferroni() {
    let r = r();
    for (method, key) in [("tukey", "tukey"), ("bonferroni", "bonf")] {
        let b = manova::run(&preview(), &serde_json::from_value(serde_json::json!({ "dependent": ["pre", "post", "score"], "factor": "cond", "post_hoc": method })).unwrap()).unwrap();
        assert!(b.tables.iter().any(|t| t.id == "posthoc" && t.title.contains("Condition") || t.id == "posthoc"));
        assert!(b.tables.iter().any(|t| t.id == "boxm"), "Box's M table");
        for (j, y) in ["pre", "post", "score"].iter().enumerate() {
            for c in 0..3 {
                // R reports later minus earlier groups (2−1, 3−1, 3−2); the app earlier minus later (1−2, 1−3, 2−3).
                close(num(&b, &format!("posthoc.{}.{}.p", j + 1, c + 1)), &r[format!("ph.{y}.{key}.p")][c], 1e-6, &format!("{y} {method} p {c}"));
                if method == "tukey" {
                    close(-num(&b, &format!("posthoc.{}.{}.diff", j + 1, c + 1)), &r[format!("ph.{y}.tukey.diff")][c], 1e-9, &format!("{y} diff {c}"));
                }
            }
        }
    }
}

#[test]
fn discriminant_analysis_matches_mass_lda() {
    let r = r();
    let spec = |priors: &str| -> discriminant::Spec { serde_json::from_value(serde_json::json!({ "group": "cond", "variables": ["pre", "post", "score"], "priors": priors })).unwrap() };
    let b = discriminant::run(&preview(), &spec("proportional")).unwrap();
    assert!(matches!(b.status, Status::Ok), "{:?}", b.status);
    close(num(&b, "n"), &r["da.n"], 0.0, "n");
    for f in 0..2 {
        close(num(&b, &format!("fn.{}.eigen", f + 1)), &r["da.eigen"][f], 1e-8, "eigenvalue");
        close(num(&b, &format!("fn.{}.cancor", f + 1)), &r["da.cancor"][f], 1e-8, "canonical correlation");
        close(num(&b, &format!("fn.{}.lambda", f + 1)), &r["da.wilks"][f], 1e-8, "Wilks");
        close(num(&b, &format!("fn.{}.chi2", f + 1)), &r["da.chi2"][f], 1e-8, "chi-square");
        close(num(&b, &format!("fn.{}.df", f + 1)), &r["da.df"][f], 0.0, "df");
        for j in 0..3 {
            close(num(&b, &format!("std.{}.{}", j + 1, f + 1)).abs(), &r[format!("da.std{}", f + 1)][j], 1e-6, "standardized coefficient");
            close(num(&b, &format!("str.{}.{}", j + 1, f + 1)).abs(), &r[format!("da.str{}", f + 1)][j], 1e-6, "structure coefficient");
        }
    }
    for g in 0..3 {
        close(num(&b, &format!("centroid.{}.1", g + 1)).abs(), &r["da.centroid1"][g], 1e-6, "centroid");
    }
    close(num(&b, "correct"), &r["da.correct"], 1e-12, "correct");
    // R's table(actual, predicted) in column order: [actual 1..3 for predicted 1], then predicted 2, then 3.
    for a in 0..3 {
        for p in 0..3 {
            close(num(&b, &format!("class.{}.{}", a + 1, p + 1)), &r["da.table"][p * 3 + a], 0.0, "classification table");
        }
    }
    close(num(&b, "cv.correct"), &r["da.cv.correct"], 1e-12, "leave-one-out");
    let eq = discriminant::run(&preview(), &spec("equal")).unwrap();
    close(num(&eq, "correct"), &r["da.equal.correct"], 1e-12, "equal priors");
    let text = paragraph(&b).unwrap();
    assert!(text.contains("linear discriminant analysis") && text.contains("leave-one-out"), "{text}");
}
