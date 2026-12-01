# Impute Missing Values

Makes the completed datasets of a multiple imputation and opens them as data, so they can be kept, checked, exported or analysed in other ways.

## When to use it
- To look at the imputed values, or to compare them with the observed ones.
- To analyse the imputations in a way **Analysis with Multiple Imputation** doesn't offer, or to take them to R.

## How to run it
Choose **Analyze › Missing Values › Impute Missing Values**, tick the numeric variables to impute together (each is imputed from all the others), choose the method, the number of imputations and iterations, and the seed, and choose **Impute**. The open data are offered for saving first, since the completed datasets open in their place.

## What you get
One dataset holding every completed dataset, one under another, as R's mice::complete(action = "long", include = TRUE) lays them out:
- **imp**: 0 for the data as they were (missing values still empty), then 1, 2, … for each imputation.
- **id**: the case's number in the original data.
- the imputed variables, with their labels and value labels.

**Data › Split File** by **imp** runs an analysis on each completed dataset. In R, mice::as.mids(d, .imp = "imp", .id = "id") turns the exported file back into an imputation object that mice::pool can pool.

The record keeps the variables, method, number of imputations and the seed, so the same datasets can be made again.
