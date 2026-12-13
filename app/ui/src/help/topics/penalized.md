# Penalized Regression (Lasso, Ridge, Elastic Net)

Fits linear or logistic regression with a penalty that shrinks coefficients toward zero, choosing the penalty's strength (λ) by cross-validation, to build models that predict well on new data.

## When to use it
- Many predictors, possibly correlated, and the goal is prediction rather than testing each coefficient.
- The lasso can drop predictors entirely, which helps pick a smaller set; ridge keeps them all but tames unstable estimates.
- To test hypotheses about specific predictors, ordinary **Linear** or **Binary Logistic** regression gives p values; this procedure does not.

## How to run it
Choose **Analyze › Regression › Penalized (Lasso, Ridge, Elastic Net)**. Put the outcome in **Dependent** (numeric, or two categories), predictors in **Numeric predictors** and **Categorical predictors** (dummy-coded), and optionally your own folds in **Fold variable**.

## Options
- **Outcome**: **Continuous (linear)** (default) or **Two categories (logistic)**, which models the second category.
- **Penalty**: **Lasso (default)**, **Ridge** or **Elastic net**.
- **Elastic-net α (0 = ridge, 1 = lasso)**: default 0.5.
- **Choose λ by**: **One-standard-error rule (default)**, the simplest model about as good as the best, or **Minimum cross-validated error**.
- **Folds**: default 10. **Repeat the cross-validation**: default 1. **Seed**: default 20260101.

## Training and test cases
Cross-validation estimates how the model does on new data; a test set measures it. Give **Hold out for testing (%)** (such as 25) to keep a random share of the cases out of the fitting altogether, drawn with the **Seed of the split** so the same cases are held out every time; or put a variable in **Test cases** that is 1 for the cases to hold out (any other value is training). The model is fitted, and cross-validated, on the training cases only. **Performance on the test cases** then gives the RMSE, MAE and R² (a numeric outcome) or the accuracy and each class's correct predictions (categories) for cases the model never saw. Use the test set once, at the end: choosing settings by its numbers makes them optimistic again.

## What you get
- **Choice of λ**: λ at the minimum error and by the one-standard-error rule.

The λ sequence is glmnet's, and the path stops where glmnet's rule stops it: when the deviance explained changes by less than 10⁻⁵ of itself, or passes 0.999. Each point is solved to full precision, so the path can end one λ before glmnet's with its default settings (glmnet's looser convergence moves its stop); glmnet with a tight threshold (thresh = 1e-14) ends at the same λ. The results at the chosen λ are not affected.
- **Coefficients at** the chosen λ, on the predictors' original scale. Zeros mean the lasso dropped that predictor.
- **Predictive performance**: cross-validated error (and accuracy measures for two categories) from out-of-fold predictions, an honest guide to performance on new data.
- A **Cross-validation curve** and **Coefficient paths** showing how estimates shrink as λ grows (dotted lines mark λ min and λ 1SE on both; with more than eight predictors the ten largest paths are named at their left ends instead of in a legend), with notes on **Fold size** and on **No predictive signal** when nothing beats the intercept.

## Checked against
R's `glmnet::cv.glmnet()`, with pROC for the area under the curve.
The test-set scoring was checked against R's predict on the same split (rpart, randomForest, gbm and cv.glmnet), each in a setting where both programs are deterministic.
