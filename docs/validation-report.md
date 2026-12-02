# Validation report

Generated 2026-12-01 by `python tools/validate.py` at commit `1356457` (engine 1.0.0).
R 4.6.1.

**207 of 207 reference tests passed**.

Each suite compares the engine with values computed independently: R scripts in `crates/prism-engine/tests/reference` (re-run them with `--regenerate`), and for SEM the product owner's reference packages. Tolerances are written in each test file: exact (to about 1e-8) where the reference is deterministic, and within the spread of repeated reference runs where it depends on random draws. The core methods shared with PrismQDA (t tests, ANOVA, correlation, regression, nonparametric tests and more) are validated against R in the `prismqda-stats` crate's own suite (published from openstage-core, pinned by tag), and the engine's unit tests (`cargo test -p prism-engine --lib`) cover each analysis module.

## Suites

| Suite | Reference | R packages | Tests |
|---|---|---|---|
| `bmeta_reference` | `make_bmeta_reference.R` | bayesmeta 3.5, metafor 5.2.1 | 2/2 |
| `boost_reference` | `make_boost_reference.R` | gbm 2.3.1 | 3/3 |
| `c3_reference` | `make_reference.R` | — | 7/7 |
| `competing_reference` | `make_competing_reference.R` | jsonlite 2.0.0, survival 3.8.6 | 1/1 |
| `convert_edges` | — | — | 1/1 |
| `convert_reference` | `make_convert_reference.R` | haven 2.5.5, readxl 1.6.0 | 2/2 |
| `custom_tables_reference` | `make_custom_tables_reference.R` | — | 4/4 |
| `dates_reference` | `make_dates.R` | haven 2.5.5, hms 1.1.4, tools 4.6.1 | 6/6 |
| `descriptives_reference` | `make_descriptives_reference.R` | — | 4/4 |
| `doe_reference` | `make_doe_reference.R` | AlgDesign 1.2.1.2, BsMD 2023.920, FrF2 2.3.5, rcdd 1.6.1, rsm 2.10.6 | 10/10 |
| `dta_extended_reference` | `make_dta_extended.R` | haven 2.5.5, jsonlite 2.0.0 | 1/1 |
| `firth_reference` | `make_firth_reference.R` | jsonlite 2.0.0 | 1/1 |
| `forest_reference` | `make_forest_reference.R` | randomForest 4.7.1.2 | 3/3 |
| `gee_reference` | `make_gee_reference.R` | MASS 7.3.65, geepack 1.3.13 | 4/4 |
| `glm_reference` | `make_glm_reference.R` | jsonlite 2.0.0 | 2/2 |
| `glmm_reference` | `make_glmm_reference.R` | jsonlite 2.0.0, lme4 2.1.0 | 1/1 |
| `graphs_reference` | `make_graphs_reference.R` | — | 4/4 |
| `health` | — | — | 3/3 |
| `holdout_reference` | `make_holdout_reference.R` | gbm 2.3.1, glmnet 5.2, jsonlite 2.0.0, randomForest 4.7.1.2, rpart 4.1.27 | 1/1 |
| `irt_fit_reference` | `make_irt_fit_reference.R` | mirt 1.48, psych 2.6.9 | 2/2 |
| `item_analysis_reference` | `make_item_analysis_reference.R` | psych 2.6.9 | 4/4 |
| `iv_reference` | `make_iv_reference.R` | jsonlite 2.0.0 | 1/1 |
| `jasp_import` | — | — | 3/3 |
| `joint_display_reference` | `make_joint_display_reference.R` | — | 2/2 |
| `latent_reference` | `make_latent_reference.R` | mirt 1.48, poLCA 1.6.0.2 | 3/3 |
| `lpa_reference` | `make_lpa_reference.R` | mclust 6.1.3 | 2/2 |
| `merge_preview` | — | — | 2/2 |
| `meta_reference` | `make_meta_reference.R` | metafor 5.2.1 | 7/7 |
| `mi_reference` | `make_mi_reference.R` | jsonlite 2.0.0, mice 3.19.0 | 1/1 |
| `more_reference` | `make_more_reference.R` | BayesFactor 0.9.12.4.8, DescTools 0.99.60, GPArotation 2026.8.2, MASS 7.3.65, WRS2 1.1.7, afex 1.5.1, car 3.1.5, coin 1.4.6, emmeans 2.0.4, interactions 1.3.0, irr 0.85, lavaan 0.7.3, lme4 2.1.0, lmerTest 3.2.1, lmtest 0.9.40, mice 3.19.0, naniar 1.1.0, nnet 7.3.20, norm 1.0.11.1, pROC 1.19.1, psych 2.6.9, sandwich 3.1.3, survey 4.5, survival 3.8.6 | 38/38 |
| `owner_sem_reference` | `make_owner_sem_reference.do`, `make_owner_sem_reference.ps1` | — | 6/6 |
| `panel_reference` | `make_panel_reference.R` | plm 2.6.7 | 4/4 |
| `pgmm_reference` | `make_pgmm_reference.R`, `make_sgmm_reference.R` | plm 2.6.7 | 3/3 |
| `pls_reference` | `make_pls_reference.R` | seminr 2.6.0 | 4/4 |
| `predict_reference` | `make_predict_reference.R` | MASS 7.3.65, glmnet 5.2, pROC 1.19.1 | 3/3 |
| `preview_reference` | `make_preview_reference.R` | — | 8/8 |
| `propensity_reference` | `make_propensity_reference.R` | jsonlite 2.0.0, sandwich 3.1.3 | 1/1 |
| `reshape_reference` | `make_reshape_reference.R` | — | 4/4 |
| `sem_reference` | `make_sem_reference.R` | lavaan 0.7.3, semTools 0.5.10 | 18/18 |
| `sem_text_lavaan` | — | — | 1/1 |
| `spc_reference` | `make_spc_reference.R` | qcc 2.7 | 5/5 |
| `statfile_reference` | `make_statfiles.R` | haven 2.5.5 | 5/5 |
| `survey_fpc_reference` | `make_survey_fpc_reference.R` | jsonlite 2.0.0, survey 4.5 | 1/1 |
| `training_reference` | `make_training_reference.R` | — | 4/4 |
| `transform_reference` | `make_transform_reference.R` | — | 4/4 |
| `tree_reference` | `make_tree_reference.R` | MASS 7.3.65, rpart 4.1.27 | 4/4 |
| `ttest_reference` | `make_ttest_reference.R` | — | 7/7 |

### bmeta_reference

Bayesian random-effects meta-analysis against bayesmeta (reference/bmeta_reference.json, made by make_bmeta_reference.R): the posterior of τ as bayesmeta reports it (exact integrals), and the posteriors of μ, a new study's effect and each study's shrinkage estimate as exact mixtures over bayesmeta's own posterior of τ and conditional moments (bayesmeta's printed summaries of these come from its DIRECT grid approximation).

- ✓ `crins_with_three_priors`
- ✓ `bcg_and_normand`

### boost_reference

Gradient boosting against gbm (reference/boost_reference.json, made by make_boost_reference.R). With bag.fraction = 1 gbm is deterministic, so every iteration's training deviance, every fitted value and the relative influences are compared: squared error with one and three splits per tree (Boston), Bernoulli (Pima), missing predictor values (airquality) and a categorical predictor (birth weight).

- ✓ `bernoulli`
- ✓ `squared_error`
- ✓ `cross_validation_chooses_the_trees`

### c3_reference

The shared item-analysis test set (C3, openstage-core `testsets/item-analysis`, set 2.0.0, copied whole into reference/c3-item-analysis). Every figure in its reference.json was computed in base R from the case files alone (make_reference.R there). Each case's .pstat file (profile `OpenAssess item results 1`, or 2 for `letters-60` and `credited-40`) is opened as a project and run through Reliability (the listwise figures), Item Analysis on the scored points (the figures OpenAssess also reports, and `item_analysis_listwise`), and for the profile-2 cases Item Analysis on the letters with the key from the file's `assessment.json` (`answers`), where a question credited to everyone is never counted blank (set 2.0.0, PSTAT-1 revision 1.3). Tolerances are the set's: 1e-9, and 1e-8 for Feldt's limits.

- ✓ `a_box_scored_by_a_person_is_analysed_from_its_points`
- ✓ `a_profile_part_survives_a_save`
- ✓ `letters_scored_with_the_files_key_match_the_set`
- ✓ `question_details_are_offered_as_subscores`
- ✓ `item_analysis_as_a_scale_analysis_matches_the_set`
- ✓ `the_two_correlations_are_labelled_as_the_set_asks`
- ✓ `every_case_matches_the_shared_test_set`

### competing_reference

Competing risks against R's survival package (reference/make_competing_reference.R): the Aalen-Johansen cumulative incidence by group (survfit with a multi-state status) and Fine-Gray regression (finegray, then coxph with the robust variance clustered by case).

- ✓ `cumulative_incidence_and_fine_gray_match_survival`

### convert_edges

File › Convert Files with awkward data: no cases, no variables, empty columns, names a format can't take, text at and past a format's limits, extreme numbers and dates at the edges of what each format counts. Each dataset is written to every format PrismStatistics writes and read back by PrismStatistics. With `PRISM_EDGE_OUT=<folder>` the .dta and .xlsx files are also left there for reference/check_convert_edges.R to read in R.

- ✓ `awkward_data_converts_to_every_format_and_reads_back`

### convert_reference

File › Convert Files and File › Export: the .dta and .xlsx files PrismStatistics writes, read by R (haven and readxl, reference/make_convert_reference.R) and compared with R's reading of the original .sav files: each variable's values, value labels and label. The files R read are kept in reference/converted; this test checks that the writer still writes exactly those files, so a change to the writer has R read its new files before the test passes again.  After changing a writer: `PRISM_REWRITE=1 cargo test -p prism-engine --test convert_reference`, then run `Rscript make_convert_reference.R` in tests/reference, then this test.

- ✓ `r_reads_what_the_original_holds`
- ✓ `the_written_files_are_the_ones_r_read`

### custom_tables_reference

Custom Tables against R (reference/custom_tables_reference.json, made by make_custom_tables_reference.R): counts and row, column and table percentages with nested and stacked rows and two column variables side by side, and N, mean, SD, median, minimum, maximum and sum of numeric variables, with empty cells left out where each variable is used.

- ✓ `plain_refusals`
- ✓ `counts_and_percentages_match_r`
- ✓ `summaries_of_numeric_variables_match_r`
- ✓ `three_levels_of_nesting_and_layers_match_r`

### dates_reference

Date variables from .sav, .dta and .sas7bdat files, against R's own values and haven's reading of the same files (reference/make_dates.R): every value's number, its text, the summaries, and what Compute, Select Cases and Sort make of them; and what saving, exporting and merging keep.

- ✓ `a_saved_dataset_keeps_dates_and_an_older_reader_sees_text`
- ✓ `every_format_gives_rs_dates`
- ✓ `changing_and_combining_dates`
- ✓ `opening_a_file_measures_only_identifiers_as_nominal`
- ✓ `exports_keep_dates`
- ✓ `summaries_formulas_filters_and_sorting_match_r`

### descriptives_reference

Frequencies and Descriptives against R (reference/descriptives_reference.json), and the participants paragraph.

- ✓ `category_percentages_add_to_100`
- ✓ `frequencies_count_like_r_and_keep_missing_apart`
- ✓ `descriptives_match_r`
- ✓ `participants_paragraph_reports_what_was_run`

### doe_reference

Designed experiments against R (reference/doe_reference.json, made by make_doe_reference.R): fractional factorials (FrF2: every setting in standard order, resolution, word-length pattern, aliases), full factorials (DoE.base), central composite and Box-Behnken designs (rsm), factorial effects with Lenth's method (BsMD) and t tests (lm), and response-surface analysis (rsm: coefficients, sequential ANOVA, lack of fit, stationary point, eigenvalues).

- ✓ `constrained_mixture_designs`
- ✓ `factorial_effects`
- ✓ `fractional_factorials`
- ✓ `full_factorial_and_response_surface_designs`
- ✓ `mixture_models`
- ✓ `i_optimal_designs`
- ✓ `response_surface`
- ✓ `mixture_designs`
- ✓ `plackett_burman_designs`
- ✓ `d_optimal_designs`

### dta_extended_reference

A .dta file with extended missing values (.a to .z) against R's haven (reference/make_dta_extended.R): every cell haven reads as missing, plain or extended, arrives empty; the other values are the same; the opening message counts the cells that held an extended code; and a value label on an extended code is left out, the others kept.

- ✓ `extended_missing_values_match_haven`

### firth_reference

Firth's penalized logistic regression against a direct maximization of the penalized likelihood in base R (reference/make_firth_reference.R): estimates, standard errors, penalized likelihood-ratio tests, profile intervals and the model test, on ordinary data and on completely separated data.

- ✓ `firth_matches_the_penalized_likelihood_maximized_in_r`

### forest_reference

Random forests against randomForest (reference/forest_reference.json, made by make_forest_reference.R). Deterministic trees (every predictor tried, every case used once) must equal randomForest's exactly. Forests depend on random draws that cannot be reproduced, so their out-of-bag error and importances must fall within the spread of ten randomForest runs.

- ✓ `deterministic_trees_match_exactly`
- ✓ `classification_forests_agree_statistically`
- ✓ `regression_forest_agrees_statistically`

### gee_reference

Generalized estimating equations against geepack (reference/gee_reference.json, made by make_gee_reference.R): coefficients, robust and model-based standard errors, Wald tests, the scale, the working correlation and QIC, for the binomial, Gaussian and Poisson families and every working correlation.

- ✓ `input_errors_are_plain`
- ✓ `count_outcome`
- ✓ `gaussian_outcome_with_waves_and_a_factor`
- ✓ `binary_outcome_every_working_correlation`

### glm_reference

Generalized linear models with a family and a link, checked against R's glm (reference/make_glm_reference.R).

- ✓ `an_outcome_outside_the_family_is_refused`
- ✓ `families_and_links_match_glm`

### glmm_reference

Generalized linear mixed models with a random intercept, checked against R's lme4::glmer (reference/make_glmm_reference.R): the Laplace approximation and adaptive Gauss-Hermite quadrature, logistic and Poisson (with an offset).

- ✓ `random_intercept_models_match_glmer`

### graphs_reference

The Chart Builder's computed charts against R (reference/graphs_reference.json, made by make_graphs_reference.R): density curves as R's density() with its defaults, and correlation heatmaps as cor() with pairwise-complete cases. Also: the chart a set of variables suggests, error bars, titles, and the tables behind the new kinds.

- ✓ `the_chart_is_suggested_from_the_variables`
- ✓ `error_bars_titles_and_tables`
- ✓ `correlation_heatmaps_match_r`
- ✓ `density_curves_match_r`

### health

Data health and paste preview: every finding on a dataset built to have each problem once, the fixes (preview, then apply), and pastes with a non-number in a numeric variable, values past the last variable and new cases.

- ✓ `paste_preview`
- ✓ `fixes_preview_then_apply`
- ✓ `every_finding_is_reported`

### holdout_reference

Training/test splits for the predictive models against R (reference/make_holdout_reference.R): each model fitted on the training cases and scored on the test cases, in settings where both programs are deterministic: a regression and a classification tree (rpart), a random forest using every predictor and case (randomForest), boosting with a bag fraction of 1 (gbm), and the lasso with the folds given (cv.glmnet).

- ✓ `every_predictive_model_scores_its_test_cases_as_r_does`

### irt_fit_reference

Item response model fit against R's mirt (reference/irt_fit_reference.json, made by make_irt_fit_reference.R): M2 (M2* for ordered items) with RMSEA and its 90% interval, SRMSR, TLI and CFI, and each item's S-X² with its df, RMSEA and p value, for the Rasch and 2PL models on LSAT7 and the graded response model on Science and on bfi3.  PrismStatistics's estimates agree with mirt's to about 1e-6 (latent_reference.rs), so the fit statistics, which are computed from them, are compared at 1e-4 relative; the ends of mirt's RMSEA interval come from R's uniroot, whose default tolerance is about 1e-4, so they are compared at 1e-3.

- ✓ `rasch_and_2pl_fit_match_mirt`
- ✓ `graded_model_fit_matches_mirt`

### item_analysis_reference

Test scoring and item analysis from letter answers against R (reference/item_analysis_reference.json, made by make_item_analysis_reference.R from item_letters.csv): every item and test figure from base R, and difficulty and the item-in-total point-biserial of the single-answer questions also from psych's score.multiple.choice.

- ✓ `small_classes_are_flagged_and_not_split`
- ✓ `keys_adjustments_and_answer_forms`
- ✓ `letters_scored_against_the_key_match_r`
- ✓ `single_answer_questions_match_psych`

### iv_reference

Instrumental variables regression against two-stage least squares computed in base R as ivreg computes it (reference/make_iv_reference.R): coefficients, standard errors, the residual SE, the first-stage F tests of the instruments, the Wu-Hausman test and the Sargan test, for an over-identified and an exactly identified model.

- ✓ `two_stage_least_squares_matches_r`

### jasp_import

JASP data import.  The committed test builds a small .jasp file the way JASP 0.19 lays one out (a zip holding `internal.sqlite`), with a labelled numeric category, a text category with a missing-value string, a scale variable with a title and an empty cell, and a filtered row. The second test runs on the product owner's JASP data library when it is present in `samples-private/` (never committed) and compares every file with the CSV copy beside it.

- ✓ `old_and_damaged_files_are_refused_plainly`
- ✓ `reads_values_labels_and_missing_cells`
- ✓ `local_data_library_matches_its_csv_copies`

### joint_display_reference

The joint display against R (reference/joint_display_reference.json, made by make_joint_display_reference.R): each theme's cases, share and excerpts, the outcome's means with and without it and Welch's interval for the difference (as t.test), and the share of each group's cases with each theme. Also: the evidence names cases only by ID unless names are asked for, and the source project is named when the case table's part gives it.

- ✓ `evidence_is_case_ids_unless_names_are_asked_for`
- ✓ `the_display_matches_r`

### latent_reference

Latent class analysis against poLCA and item response models against mirt (reference/latent_reference.json, made by make_latent_reference.R from the packages' example data).

- ✓ `latent_class_analysis`
- ✓ `item_response_models`
- ✓ `bayesian_sem`

### lpa_reference

Latent profile analysis against mclust (reference/lpa_reference.json, made by make_lpa_reference.R): for every covariance structure and number of classes on iris, Old Faithful and its eruption times alone. mclust starts EM from a hierarchical clustering, PrismStatistics from many seeded starts, so the test is that our log-likelihood is at least mclust's, and where both reach the same maximum, that the parameters, BIC and ICL agree.

- ✓ `iris_every_structure`
- ✓ `faithful_and_one_indicator`

### merge_preview

The merge preview (INT-01 to INT-03) says what Add Variables would do before it does it, and agrees with the merge.

- ✓ `repeats_in_both_files_are_named_before_the_merge_refuses`
- ✓ `matched_unmatched_and_repeated_ids_before_the_join`

### meta_reference

Meta-analysis against metafor (reference/meta_reference.json, made by make_meta_reference.R): effect sizes and variances, every τ² estimator, the Knapp-Hartung adjustment, meta-regression, heterogeneity and its Q-profile intervals, prediction intervals, Egger's test, trim and fill and leave-one-out.

- ✓ `input_errors_are_plain`
- ✓ `generic_effects_from_standard_errors`
- ✓ `odds_ratios_with_bias_and_leave_one_out`
- ✓ `means_and_correlations`
- ✓ `meta_regression`
- ✓ `every_tau2_estimator`
- ✓ `three_level_models`

### mi_reference

Analyses with multiple imputation, checked against R's mice on the same completed datasets.  The imputations are PrismStatistics's own (R's generator gives other draws), so each case's completed datasets are written out as mice::complete(action = "long", include = TRUE) lays them out (reference/mi_<case>.csv), and make_mi_reference.R reads them with mice::as.mids, fits each analysis with lm or glm, and pools with mice::pool and mice::D1. The test checks the files are still what the engine makes, then compares every pooled number.  After a change to the imputation: `PRISM_REWRITE=1 cargo test -p prism-engine --test mi_reference`, then `Rscript make_mi_reference.R` in tests/reference, then the test again.

- ✓ `pooled_results_match_mice_on_the_same_completed_datasets`

### more_reference

The analyses added after the preview, against R (reference/more_reference.json, made by make_more_reference.R from preview.csv and scale.csv). As in preview_reference.rs, the data have empty cells and user-missing codes, and R gets the same exclusions written out by hand.

- ✓ `classic_nonparametric_tests`
- ✓ `canonical_correlation`
- ✓ `cochran_q`
- ✓ `crosstabs_risk_ordinal_and_layers`
- ✓ `cronbach_alpha`
- ✓ `curve_estimation`
- ✓ `data_changes`
- ✓ `explore_with_normality`
- ✓ `factorial_anova_type_iii`
- ✓ `bayes_factor_formulas`
- ✓ `fisher_exact_in_crosstabs`
- ✓ `friedman_test`
- ✓ `hierarchical_regression_with_a_centered_interaction`
- ✓ `factorial_follow_ups_and_ancova`
- ✓ `logistic_blocks_and_roc`
- ✓ `logistic_regression`
- ✓ `mcnemar_test`
- ✓ `factor_analysis`
- ✓ `linear_mixed_models`
- ✓ `noncentral_f_against_r`
- ✓ `bootstrap_intervals`
- ✓ `one_sided_tests`
- ✓ `one_way_manova`
- ✓ `missing_patterns_and_multiple_imputation`
- ✓ `oneway_contrasts_and_adjusted_pairs`
- ✓ `ordinal_multinomial_and_count_regression`
- ✓ `partial_correlation`
- ✓ `mediation_and_moderation`
- ✓ `rater_agreement`
- ✓ `repeated_measures_and_mixed_anova`
- ✓ `robust_errors_and_trimmed_means`
- ✓ `power_and_sample_size`
- ✓ `select_weight_and_split_cases`
- ✓ `survey_design`
- ✓ `survival_and_roc`
- ✓ `one_sided_bayes_factors`
- ✓ `time_series`
- ✓ `permutation_tests`

### owner_sem_reference

Structural equation models against the product owner's two SEM reference packages (checklist C4b), on shared example models: a three-factor CFA, a path model, the political democracy model, configural and metric two-group CFAs, a latent growth model and the Satorra-Bentler correction.  - The command-driven package: reference/owner_sem_cd.json, made by make_owner_sem_reference.do in its batch mode. It always models means, so PrismStatistics is run with a mean structure; standard errors are from the expected information (as PrismStatistics'). - The graphical package: reference/owner_sem_gr.json, made by make_owner_sem_reference.ps1 through its scripting engine with maximum-likelihood moments and without a mean structure (except in the two-group and growth models). It reports χ² as (N − G)·F rather than N·F, and its standard errors are from an information matrix scaled by N − G rather than N; both are converted here.  Each package names parameters its own way; the functions below map the names to PrismStatistics' labels.

- ✓ `latent_growth_model`
- ✓ `path_model`
- ✓ `confirmatory_factor_analysis`
- ✓ `political_democracy_model`
- ✓ `satorra_bentler_correction`
- ✓ `two_group_models`

### panel_reference

Linear panel models against plm (reference/panel_reference.json, made by make_panel_reference.R): pooled, fixed effects (individual, time, two-way), random effects (Swamy-Arora), between and first differences, conventional and cluster-robust standard errors, R², the overall test, the variance components and the F, Hausman and Breusch-Pagan tests, on balanced (Grunfeld, Produc) and unbalanced (EmplUK) panels.

- ✓ `balanced_panel_with_more_predictors`
- ✓ `balanced_panel_every_model`
- ✓ `unbalanced_panel`
- ✓ `two_way_and_time_random_effects`

### pgmm_reference

Dynamic panel GMM against plm's pgmm (reference/pgmm_reference.json, made by make_pgmm_reference.R): Arellano and Bond's employment equation (one and two steps, individual and two-way effects, collapsed instruments, limited lags) and Grunfeld (where plm falls back on generalized inverses): coefficients, robust (Windmeijer) and conventional standard errors, Sargan, AR(1), AR(2) and Wald tests. System GMM (plm's transformation "ld") against reference/sgmm_reference.json, made by make_sgmm_reference.R: the same equation in one and two steps, individual and two-way effects, collapsed and limited instruments, and a one-lag model whose first level row has no lagged difference.

- ✓ `arellano_bond`
- ✓ `system_gmm`
- ✓ `generalized_inverse_fallback`

### pls_reference

PLS-SEM against seminr (reference/pls_reference.json, made by make_pls_reference.R from seminr's mobi data): path coefficients, R², loadings, weights, reliability, HTMT, f², total effects, VIF, the factorial scheme, and each group of a two-group split; SRMR and Q²predict against independent R computations of their definitions.

- ✓ `model_errors`
- ✓ `pls_path_model`
- ✓ `factorial_scheme_and_groups`
- ✓ `bootstrap`

### predict_reference

Penalized regression with cross-validation against glmnet (reference/predict_reference.json, made by make_predict_reference.R): the λ sequence and where it stops, coefficients along the path, the CV error and its standard error at every λ (same folds), λ_min and λ_1se with their coefficients, and the out-of-fold performance.

- ✓ `logistic_lasso_and_ridge`
- ✓ `random_folds_are_reproducible`
- ✓ `linear_lasso_ridge_and_elastic_net`

### preview_reference

The preview analyses against R (reference/preview_reference.json, made by make_preview_reference.R from preview.csv). The data have an empty cell or a user-missing code in most variables, and R gets the same exclusions written out by hand, so these tests check the case handling as well as the numbers.

- ✓ `failures_say_why_and_never_interpret`
- ✓ `crosstabs_and_chi_square`
- ✓ `correlations`
- ✓ `linear_regression`
- ✓ `one_sample_t`
- ✓ `rank_tests`
- ✓ `paired_t`
- ✓ `one_way_anova_with_post_hoc`

### propensity_reference

Propensity scores against base R with the sandwich package (reference/make_propensity_reference.R): weighting for the ATE and the ATT, and 1:1 nearest-neighbor matching with and without a caliper; balance before and after, effective sample sizes, and the effect with its robust or pair-clustered standard error.

- ✓ `weighting_and_matching_match_r`

### reshape_reference

The data tools against base R (reference/make_reshape_reference.R writes the inputs and the expected datasets): append with a source variable, merges (left, inner, all, one-to-many), aggregate (eleven summaries, and added to cases), and restructuring wide to long (with and without dropping missing rows) and back to wide.

- ✓ `append_cases`
- ✓ `aggregate`
- ✓ `restructure`
- ✓ `merges`

### sem_reference

Structural equation models against lavaan (reference/sem_reference.json, made by make_sem_reference.R): every parameter estimate, standard error, standardized estimate and its standard error, fit measure, R² and the chosen modification indices.

- ✓ `confirmatory_factor_analysis`
- ✓ `full_structural_model`
- ✓ `higher_order_factor`
- ✓ `latent_growth_curves`
- ✓ `full_information_maximum_likelihood`
- ✓ `measurement_invariance`
- ✓ `measurement_invariance_with_a_covariate`
- ✓ `model_errors_are_plain`
- ✓ `fiml_corrected_robust_indices`
- ✓ `ordinal_indicators_by_wlsmv`
- ✓ `multigroup_models`
- ✓ `path_analysis_with_fixed_x`
- ✓ `path_diagram_figure`
- ✓ `reliability_and_validity`
- ✓ `robust_maximum_likelihood`
- ✓ `two_level_models`
- ✓ `bootstrap_intervals`
- ✓ `measurement_invariance_with_missing_data`

### sem_text_lavaan

The model text the R script export writes (`sem::syntax::for_r`), read by every parser lavaan has: models made to be read as calls run nothing, and ordinary ones mean what they meant as typed. Needs R with lavaan: PRISM_RSCRIPT, or Rscript on the path, or R in its usual Windows folder. Without it the test says so and passes, unless PRISM_REQUIRE_R is set.

- ✓ `lavaan_runs_nothing_from_a_written_model`

### spc_reference

Control charts and process capability against qcc 2.7 (reference/spc_reference.json, made by make_spc_reference.R): every plotted statistic and limit, the center lines, σ, the points flagged beyond the limits and in runs, and the capability indices with their intervals.

- ✓ `individuals_and_moving_range`
- ✓ `capability`
- ✓ `attribute_charts`
- ✓ `cusum_and_ewma`
- ✓ `xbar_r_and_s_charts`

### statfile_reference

Imports of .sav, .dta and .sas7bdat files against R's haven package (reference/statfiles_reference.json, made with the fixtures by make_statfiles.R). Every format must give the same values; the .sav file also carries a user-missing code and a missing range, which must arrive as missing-value settings rather than as empty cells.

- ✓ `damaged_files_are_refused_plainly`
- ✓ `sas_catalog_labels_attach_by_format_name`
- ✓ `sas7bdat_matches_haven`
- ✓ `dta_matches_haven`
- ✓ `sav_matches_haven_and_keeps_missing_settings`

### survey_fpc_reference

Survey designs sampled without replacement at the first stage (finite population correction), checked against R's survey package (reference/make_survey_fpc_reference.R).

- ✓ `a_finite_population_correction_matches_svydesign`

### training_reference

The training evaluation report by Kirkpatrick level against R (reference/training_reference.json, made by make_training_reference.R with base R's t.test from the Training evaluation example data), and xAPI statements read as data.

- ✓ `xapi_statements_open_as_data_without_identities`
- ✓ `nothing_chosen_is_refused_in_words`
- ✓ `learning_from_two_unlinked_groups_matches_welch`
- ✓ `every_level_matches_r`

### transform_reference

Sort Cases, Rank Cases, Standardize, Reverse Score and Date and Time against R (reference/transform_reference.json, made by make_transform_reference.R from preview.csv). The data have user-missing codes, which R gets as NA.

- ✓ `z_scores_and_reverse_scores_match_r`
- ✓ `sorting_matches_r`
- ✓ `ranks_match_r`
- ✓ `dates_match_r`

### tree_reference

Decision trees against rpart (reference/tree_reference.json, made by make_tree_reference.R): the complexity table with its cross-validated error and standard error (same folds), every node of the tree (size, prediction, risk, split point) and the trees pruned at the minimum CV error and by the one-SE rule, for regression and classification (two and three classes), with numeric and categorical predictors.

- ✓ `classification_trees`
- ✓ `categorical_predictor`
- ✓ `missing_values_and_surrogates`
- ✓ `regression_tree`

### ttest_reference

The independent-samples t test against R (reference/ttest_reference.json, made by make_ttest_reference.R).  The data include every kind of case the test must leave out: an empty grouping cell, a user-missing group code, a third group, an empty score and a user-missing score. R gets the same exclusions written out by hand, so the test checks the case handling as well as the numbers.

- ✓ `small_groups_are_flagged`
- ✓ `student_at_90_percent_matches_r`
- ✓ `every_excluded_case_has_one_reason`
- ✓ `too_few_cases_fails_without_numbers`
- ✓ `template_paragraph_reads_correctly`
- ✓ `swapping_groups_flips_the_sign_only`
- ✓ `welch_matches_r`

## Sign-off

The product owner signs each suite in `docs/validation-signoff.md` after reviewing its comparison. This script adds a row there for any new suite and never changes a signed row.
