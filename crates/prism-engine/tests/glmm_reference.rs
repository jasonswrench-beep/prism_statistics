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
        // Likelihood-ratio tests of each predictor and of both, refitted on the same cases (PS-155): R's
        // drop1(glmer(...), test = "Chisq") gives 23.11916817717 for x1 and 0.48731739393 for x2, and anova(null, fit)
        // 23.40574 on 2 df.
        if name == "logistic_laplace" {
            close(b.number("lrt.1.chi2").unwrap(), 23.11916817717, 1e-6, "LRT x1");
            close(b.number("lrt.2.chi2").unwrap(), 0.48731739393, 1e-5, "LRT x2");
            close(b.number("lrt.all.chi2").unwrap(), 23.40574, 1e-5, "LRT all");
            assert_eq!(b.number("lrt.all.df"), Some(2.0));
        }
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

/// The null model: no fixed effects but the intercept, with its latent-scale ICC (PS-155). R:
/// glmer(pass ~ 1 + (1 | school), family = binomial) on the same data.
#[test]
fn null_model_matches_glmer() {
    let (ds, _) = read_file(&reference_dir().join("glmm_data.csv")).unwrap();
    let b = glmm::run(&ds, &serde_json::from_value(serde_json::json!({ "dependent": "pass", "group": "school" })).unwrap()).unwrap();
    assert!(!matches!(b.status, prism_engine::result::Status::Failed { .. }), "{:?}", b.status);
    close(b.number("term.0.b").unwrap(), -0.556645829871525, 1e-5, "intercept");
    close(b.number("term.0.se").unwrap(), 0.180457735687421, 1e-4, "intercept SE");
    close(b.number("re.sd").unwrap(), 0.587108875001024, 1e-5, "SD");
    close(b.number("loglik").unwrap(), -150.833725067398, 1e-8, "log-likelihood");
    close(b.number("icc").unwrap(), 0.0948385389842113, 1e-5, "ICC");
    assert!(!b.tables.iter().any(|t| t.id == "lrt"));
}
