//! Training/test splits for the predictive models against R (reference/make_holdout_reference.R): each model fitted on
//! the training cases and scored on the test cases, in settings where both programs are deterministic: a regression and
//! a classification tree (rpart), a random forest using every predictor and case (randomForest), boosting with a bag
//! fraction of 1 (gbm), and the lasso with the folds given (cv.glmnet).

use prism_engine::analysis::{boost, forest, predict, tree};
use prism_engine::import::read_file;
use prism_engine::model::Measure;
use prism_engine::result::Status;

fn dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("reference")
}

fn close(a: f64, b: f64, tol: f64, what: &str) {
    assert!((a - b).abs() <= tol * b.abs().max(1.0), "{what}: {a} vs R {b}");
}

#[test]
fn every_predictive_model_scores_its_test_cases_as_r_does() {
    let (mut ds, _) = read_file(&dir().join("holdout_data.csv")).unwrap();
    // The category is text, so it is categorical already; the outcome class too.
    let gi = ds.find("g").unwrap();
    ds.variables[gi].measure = Measure::Nominal;
    let r: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir().join("holdout_reference.json")).unwrap()).unwrap();
    let ho = serde_json::json!({ "variable": "test" });
    let ok = |b: &prism_engine::result::ResultBundle, what: &str| {
        assert!(!matches!(b.status, Status::Failed { .. }), "{what}: {:?}", b.status);
        assert_eq!((b.number("train.n"), b.number("test.n")), (r["n_train"].as_f64(), r["n_test"].as_f64()), "{what}");
        // Test cases are analyzed, not counted among the excluded.
        let held = (b.number("train.n").unwrap() + b.number("test.n").unwrap()) as usize;
        assert_eq!(b.cases.analyzed, held, "{what}");
        assert_eq!(b.cases.total - b.cases.analyzed, b.cases.excluded.iter().map(|e| e.count).sum::<usize>(), "{what}");
    };
    let t = tree::run(&ds, &serde_json::from_value(serde_json::json!({ "dependent": "y", "predictors": ["x1", "x2", "g"], "kind": "regression", "prune": "none", "holdout": ho })).unwrap()).unwrap();
    ok(&t, "tree");
    close(t.number("test.rmse").unwrap(), r["tree_reg"].as_f64().unwrap(), 1e-9, "regression tree RMSE");
    let c = tree::run(&ds, &serde_json::from_value(serde_json::json!({ "dependent": "cls", "predictors": ["x1", "x2", "g"], "kind": "classification", "prune": "none", "holdout": ho })).unwrap()).unwrap();
    ok(&c, "classification tree");
    close(c.number("test.accuracy").unwrap(), r["tree_class"].as_f64().unwrap(), 1e-12, "classification tree accuracy");
    let f = forest::run(&ds, &serde_json::from_value(serde_json::json!({ "dependent": "y", "predictors": ["x1", "x2", "g"], "kind": "regression", "n_trees": 3, "mtry": 3, "replace": false, "sample_size": 180, "nodesize": 20, "importance": false, "holdout": ho })).unwrap()).unwrap();
    ok(&f, "forest");
    close(f.number("test.rmse").unwrap(), r["forest"].as_f64().unwrap(), 1e-9, "forest RMSE");
    let g = boost::run(&ds, &serde_json::from_value(serde_json::json!({ "dependent": "y", "predictors": ["x1", "x2", "g"], "distribution": "gaussian", "n_trees": 50, "depth": 2, "shrinkage": 0.1, "bag_fraction": 1.0, "min_obs": 10, "cv_folds": 0, "holdout": ho })).unwrap()).unwrap();
    ok(&g, "boosting");
    close(g.number("test.rmse").unwrap(), r["boost"].as_f64().unwrap(), 1e-9, "boosting RMSE");
    let l = predict::run(&ds, &serde_json::from_value(serde_json::json!({ "dependent": "y", "covariates": ["x1", "x2"], "factors": [{ "name": "g" }], "penalty": "lasso", "fold_variable": "fold", "choice": "min", "holdout": ho })).unwrap()).unwrap();
    ok(&l, "lasso");
    close(l.number("test.rmse").unwrap(), r["lasso"].as_f64().unwrap(), 1e-6, "lasso RMSE");
    // Test cases need no fold: with the test cases' folds emptied, the same cases are scored the same way.
    let mut nofold = ds.clone();
    let (fi, ti) = (nofold.find("fold").unwrap(), nofold.find("test").unwrap());
    let tests: Vec<bool> = match &nofold.columns[ti] { prism_engine::Column::Numeric(c) => c.iter().map(|v| *v == Some(1.0)).collect(), _ => unreachable!() };
    if let prism_engine::Column::Numeric(c) = &mut nofold.columns[fi] {
        for (v, t) in c.iter_mut().zip(&tests) {
            if *t {
                *v = None;
            }
        }
    }
    let l2 = predict::run(&nofold, &serde_json::from_value(serde_json::json!({ "dependent": "y", "covariates": ["x1", "x2"], "factors": [{ "name": "g" }], "penalty": "lasso", "fold_variable": "fold", "choice": "min", "holdout": ho })).unwrap()).unwrap();
    ok(&l2, "lasso, test cases without a fold");
    close(l2.number("test.rmse").unwrap(), r["lasso"].as_f64().unwrap(), 1e-6, "lasso RMSE without test folds");
    // A random split is seeded: the same seed gives the same test cases.
    let a = tree::run(&ds, &serde_json::from_value(serde_json::json!({ "dependent": "y", "predictors": ["x1", "x2"], "holdout": { "fraction": 0.3, "seed": 5 } })).unwrap()).unwrap();
    let b = tree::run(&ds, &serde_json::from_value(serde_json::json!({ "dependent": "y", "predictors": ["x1", "x2"], "holdout": { "fraction": 0.3, "seed": 5 } })).unwrap()).unwrap();
    assert_eq!(a.number("test.rmse"), b.number("test.rmse"));
    assert_eq!(a.number("test.n"), Some(72.0));
}
