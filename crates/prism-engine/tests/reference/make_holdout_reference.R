# Training/test splits for the predictive models: each model fitted on the training cases (test = 0) and used to
# predict the test cases (test = 1), in settings where R and PrismStatistics are deterministic: rpart unpruned at its cp,
# randomForest with every predictor tried, every case used once and nodes of 20 (smaller nodes can tie, which randomForest breaks at random), gbm with bag.fraction = 1 and no CV, cv.glmnet
# with the folds given. Writes holdout_data.csv and holdout_reference.json.
#   Rscript make_holdout_reference.R
suppressPackageStartupMessages({ library(rpart); library(randomForest); library(gbm); library(glmnet); library(jsonlite) })
set.seed(20261204)
n <- 240
x1 <- round(rnorm(n), 3); x2 <- round(runif(n, 0, 10), 2); g <- sample(c("a", "b", "c"), n, replace = TRUE)
y <- round(2 + 1.5 * x1 + 0.3 * x2 + ifelse(g == "b", 1, 0) + rnorm(n), 3)
cls <- ifelse(y + rnorm(n) > median(y), "high", "low")
test <- as.integer(seq_len(n) %% 4 == 0)
fold <- rep(1:5, length.out = n)
d <- data.frame(y, cls, x1, x2, g, test, fold, stringsAsFactors = FALSE)
write.csv(d, "holdout_data.csv", row.names = FALSE)
d$g <- factor(d$g); d$cls <- factor(d$cls)
tr <- d[d$test == 0, ]; te <- d[d$test == 1, ]
rmse <- function(p) sqrt(mean((te$y - p)^2))
acc <- function(p) mean(as.character(p) == as.character(te$cls))
ctl <- rpart.control(xval = 0)
t1 <- rpart(y ~ x1 + x2 + g, data = tr, method = "anova", control = ctl)
t2 <- rpart(cls ~ x1 + x2 + g, data = tr, method = "class", control = ctl)
rf <- randomForest(y ~ x1 + x2 + g, data = tr, ntree = 3, mtry = 3, replace = FALSE, sampsize = nrow(tr), nodesize = 20)
bm <- gbm(y ~ x1 + x2 + g, data = tr, distribution = "gaussian", n.trees = 50, interaction.depth = 2, shrinkage = 0.1, bag.fraction = 1, n.minobsinnode = 10, cv.folds = 0)
X <- model.matrix(~ x1 + x2 + g, d)[, -1]
cv <- cv.glmnet(X[d$test == 0, ], tr$y, alpha = 1, foldid = tr$fold, control = list(thresh = 1e-16, maxit = 1e7))
pg <- drop(predict(cv, X[d$test == 1, ], s = "lambda.min"))
ref <- list(
  tree_reg = rmse(predict(t1, te)),
  tree_class = acc(predict(t2, te, type = "class")),
  forest = rmse(predict(rf, te)),
  boost = rmse(predict(bm, te, n.trees = 50)),
  lasso = rmse(pg),
  n_test = nrow(te), n_train = nrow(tr)
)
writeLines(toJSON(ref, auto_unbox = TRUE, digits = NA, pretty = TRUE), "holdout_reference.json")
cat("wrote holdout_reference.json\n")
