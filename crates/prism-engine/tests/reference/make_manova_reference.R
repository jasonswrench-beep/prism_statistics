# Reference values for factorial MANOVA, MANOVA follow-up comparisons and linear discriminant analysis (PS-86), from
# the preview data. Run from this folder: Rscript make_manova_reference.R. Needs car and MASS.
options(digits = 15)
d <- read.csv("preview.csv")
d$cond[d$cond %in% 9] <- NA; d$pre[d$pre %in% -99] <- NA; d$post[d$post %in% -99] <- NA
v <- list()
put <- function(name, x) v[[name]] <<- unname(x)

# Factorial MANOVA, cond × sex, type III sums of squares and cross-products with sum-to-zero contrasts (car::Manova).
f <- d[complete.cases(d[, c("pre", "post", "score", "cond", "sex")]), ]; f$cond <- factor(f$cond); f$sex <- factor(f$sex)
fit <- lm(cbind(pre, post, score) ~ cond * sex, f, contrasts = list(cond = contr.sum, sex = contr.sum))
man <- car::Manova(fit, type = 3)
dfe <- man$error.df
put("fac.n", nrow(f)); put("fac.dfe", dfe)
for (term in c("cond", "sex", "cond:sex")) {
  H <- man$SSP[[term]]; E <- man$SSPE; q <- man$df[[term]]
  eig <- Re(eigen(solve(E) %*% H)$values)
  key <- gsub(":", "x", term)
  pil <- stats:::Pillai(eig, q, dfe); wil <- stats:::Wilks(eig, q, dfe); hl <- stats:::HL(eig, q, dfe); ro <- stats:::Roy(eig, q, dfe)
  put(paste0("fac.", key, ".pillai"), pil[1]); put(paste0("fac.", key, ".pillai.F"), pil[2]); put(paste0("fac.", key, ".pillai.df1"), pil[3]); put(paste0("fac.", key, ".pillai.df2"), pil[4])
  put(paste0("fac.", key, ".wilks"), wil[1]); put(paste0("fac.", key, ".wilks.F"), wil[2])
  put(paste0("fac.", key, ".hl"), hl[1]); put(paste0("fac.", key, ".roy"), ro[1])
  # Each outcome's univariate type III F.
  put(paste0("fac.", key, ".uni.F"), (diag(H) / q) / (diag(E) / dfe))
}

# One-way follow-ups: Tukey's HSD and Bonferroni t tests for each outcome across cond.
m <- d[complete.cases(d[, c("pre", "post", "score", "cond")]), ]; m$cond <- factor(m$cond)
for (y in c("pre", "post", "score")) {
  tk <- TukeyHSD(aov(m[[y]] ~ m$cond))[[1]]
  put(paste0("ph.", y, ".tukey.diff"), tk[, "diff"]); put(paste0("ph.", y, ".tukey.p"), tk[, "p adj"])
  bf <- pairwise.t.test(m[[y]], m$cond, p.adjust.method = "bonferroni")$p.value
  put(paste0("ph.", y, ".bonf.p"), c(bf["2", "1"], bf["3", "1"], bf["3", "2"]))
}

# Linear discriminant analysis of cond from pre, post and score.
X <- as.matrix(m[, c("pre", "post", "score")]); g <- m$cond; n <- nrow(X); k <- nlevels(g); p <- ncol(X)
grand <- colMeans(X)
E <- Reduce(`+`, lapply(split(as.data.frame(X), g), function(z) cov(z) * (nrow(z) - 1)))
H <- Reduce(`+`, lapply(split(as.data.frame(X), g), function(z) nrow(z) * tcrossprod(colMeans(z) - grand)))
eig <- Re(eigen(solve(E) %*% H)$values)[1:min(p, k - 1)]
put("da.n", n); put("da.eigen", eig); put("da.cancor", sqrt(eig / (1 + eig)))
lam <- sapply(seq_along(eig), function(j) prod(1 / (1 + eig[j:length(eig)])))
put("da.wilks", lam); put("da.chi2", -(n - 1 - (p + k) / 2) * log(lam)); put("da.df", sapply(seq_along(eig), function(j) (p - j + 1) * (k - j)))
fit <- MASS::lda(cond ~ pre + post + score, m)
W <- E / (n - k)
std <- fit$scaling * sqrt(diag(W))
put("da.std1", abs(std[, 1])); put("da.std2", abs(std[, 2]))
structure <- (W %*% fit$scaling) / sqrt(diag(W))
put("da.str1", abs(structure[, 1])); put("da.str2", abs(structure[, 2]))
sc <- predict(fit)$x
put("da.centroid1", abs(tapply(sc[, 1], g, mean)))
pr <- predict(fit)$class
put("da.correct", mean(pr == g)); put("da.table", as.vector(table(g, pr)))
cv <- MASS::lda(cond ~ pre + post + score, m, CV = TRUE)$class
put("da.cv.correct", mean(cv == g))
eq <- predict(MASS::lda(cond ~ pre + post + score, m, prior = rep(1 / k, k)))$class
put("da.equal.correct", mean(eq == g))
writeLines(jsonlite::toJSON(v, digits = NA, auto_unbox = TRUE, pretty = TRUE), "manova_reference.json")
