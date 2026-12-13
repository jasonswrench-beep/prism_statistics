//! Generalized linear mixed models with a random intercept, checked against R's lme4::glmer
//! (reference/make_glmm_reference.R): the Laplace approximation and adaptive Gauss-Hermite quadrature, logistic and
//! Poisson (with an offset).

use prism_engine::analysis::glmm;
use prism_engine::import::read_file;

fn reference_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("reference")
}

fn close(a: f64, b: f64, tol: f64, what: &str) {
    assert!((a - b).abs() <= tol * b.abs().max(1.0), "{what}: {a} vs R {b}");
}

#[test]
fn random_intercept_models_match_glmer() {
    let (ds, _) = read_file(&reference_dir().join("glmm_data.csv")).unwrap();
    let r: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(reference_dir().join("glmm_reference.json")).unwrap()).unwrap();
    let cases = [
        ("logistic_laplace", serde_json::json!({ "dependent": "pass", "covariates": ["x1", "x2"], "group": "school" })),
        ("logistic_agq", serde_json::json!({ "dependent": "pass", "covariates": ["x1", "x2"], "group": "school", "quadrature": 10 })),
        ("poisson_offset", serde_json::json!({ "dependent": "events", "covariates": ["x1", "x2"], "group": "school", "family": "poisson", "offset": "logt" })),
        ("poisson_agq", serde_json::json!({ "dependent": "events", "covariates": ["x1"], "group": "school", "family": "poisson", "quadrature": 7 })),
    ];
    for (name, spec) in cases {
        let b = glmm::run(&ds, &serde_json::from_value(spec).unwrap()).unwrap();
        // Overdispersion of the Poisson model with an offset, against lme4's Pearson residuals over df.residual
        // (glmer with bobyqa; reference/make_glmm_reference.R's model): 228.524598528 on 228, p 0.477763362694 (PS-198).
        if name == "poisson_offset" {
            close(b.number("dispersion.chi2").unwrap(), 228.524598528, 1e-4, "Pearson chi-square");
            assert_eq!(b.number("dispersion.df"), Some(228.0));
            close(b.number("dispersion.p").unwrap(), 0.477763362694, 1e-3, "dispersion p");
            assert!(b.diagnostics.iter().any(|d| d.id == "groups"));
        }
        assert!(!matches!(b.status, prism_engine::result::Status::Failed { .. }), "{name}: {:?}", b.status);
        let want = &r[name];
        // The likelihood is the same function as glmer's: its maximum agrees closely.
        close(b.number("loglik").unwrap(), want["loglik"].as_f64().unwrap(), 1e-8, &format!("{name} log-likelihood"));
        close(b.number("aic").unwrap(), want["aic"].as_f64().unwrap(), 1e-8, &format!("{name} AIC"));
        close(b.number("re.sd").unwrap(), want["sigma"].as_f64().unwrap(), 1e-5, &format!("{name} SD"));
        for (j, (bv, sv)) in want["b"].as_array().unwrap().iter().zip(want["se"].as_array().unwrap()).enumerate() {
            close(b.number(&format!("term.{j}.b")).unwrap(), bv.as_f64().unwrap(), 1e-5, &format!("{name} b{j}"));
            // Both programs take the standard errors from a finite-difference Hessian.
            close(b.number(&format!("term.{j}.se")).unwrap(), sv.as_f64().unwrap(), 1e-4, &format!("{name} se{j}"));
        }
    }
}
