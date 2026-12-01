# Random Forest

Grows hundreds of decision trees, each on a bootstrap sample of the cases and trying a random subset of predictors at each split, and averages their predictions. Forests usually predict far better than a single tree.

## When to use it
- You want accurate prediction of a numeric or categorical outcome from many predictors, with interactions and nonlinear effects found automatically.
- You want a ranking of which predictors matter most.
- For a single, readable set of rules, use **Decision Tree**. For a boosted alternative that is often even more accurate when tuned, use **Gradient Boosting**.

## How to run it
Choose **Analyze › Classify › Random Forest**. Move the outcome into **Outcome** and the predictors into **Predictors**; both can be numeric or categorical.

## Options
- **Forest**: From the outcome (default; classification for a text or nominal outcome), Regression, or Classification.
- **Trees**: 500.
- **Predictors tried at each split**: left empty, p/3 for regression or √p for classification, where p is the number of predictors.
- **Largest node left unsplit**: left empty, 5 for regression or 1 for classification.
- **Permutation importance**: on by default.
- **Seed**: 20260101. Forests rely on random draws, so the seed makes a run repeatable.

## Training and test cases
Cross-validation estimates how the model does on new data; a test set measures it. Give **Hold out for testing (%)** (such as 25) to keep a random share of the cases out of the fitting altogether, drawn with the **Seed of the split** so the same cases are held out every time; or put a variable in **Test cases** that is 1 for the cases to hold out (any other value is training). The model is fitted, and cross-validated, on the training cases only. **Performance on the test cases** then gives the RMSE, MAE and R² (a numeric outcome) or the accuracy and each class's correct predictions (categories) for cases the model never saw. Use the test set once, at the end: choosing settings by its numbers makes them optimistic again.

## What you get
- Out-of-bag performance: each case is predicted only by the trees that did not see it, which gives an honest error estimate without a separate test set. For regression, the out-of-bag mean squared error and the percentage of variance explained; for classification, the out-of-bag error rate and the confusion matrix with each class's error.
- Variable importance: the mean decrease in accuracy when a predictor's values are shuffled (scaled), and the total increase in node purity (or mean decrease in Gini). Larger values mean the predictor matters more for prediction; they do not show the direction of its effect.

## Checked against
R's randomForest.
The test-set scoring was checked against R's predict on the same split (rpart, randomForest, gbm and cv.glmnet), each in a setting where both programs are deterministic.
