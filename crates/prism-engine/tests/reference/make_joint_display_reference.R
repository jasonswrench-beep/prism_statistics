# Reference values for the joint display (prism-engine/tests/joint_display_reference.rs), from base R.
# Run from this folder: Rscript make_joint_display_reference.R
#
# Writes joint_cases.csv: a case table laid out as PrismQDA writes one (PSTAT-1 profile 7.3: case_id, case_name, an
# attribute, and code_<id>_present / code_<id>_count for three codes), with a survey score added, as after Data > Add
# Variables. Five cases hold no documents (their code variables are empty) and three have no score.
set.seed(20261127)
n <- 60
d <- data.frame(case_id = c(1:30, 32:61), case_name = sprintf("P%02d", c(1:30, 32:61)), role = sample(c("Spouse", "Child", "Friend"), n, TRUE))
d$score <- round(rnorm(n, 50, 10), 1)
for (id in c(4, 7, 12)) {
  p <- rbinom(n, 1, c(`4` = 0.5, `7` = 0.3, `12` = 0.15)[[as.character(id)]])
  d[[paste0("code_", id, "_present")]] <- p
  d[[paste0("code_", id, "_count")]] <- ifelse(p == 1, rpois(n, 2) + 1, 0)
}
# Cases with the first code score higher, so the display has something to show.
d$score <- d$score + 6 * d$code_4_present
nodocs <- c(5, 17, 33, 41, 58)
for (v in grep("^code_", names(d), value = TRUE)) d[nodocs, v] <- NA
d$score[c(2, 20, 44)] <- NA
write.csv(d, "joint_cases.csv", row.names = FALSE, na = "")

v <- c()
put <- function(name, x) v[[name]] <<- unname(x)
for (id in c(4, 7, 12)) {
  t <- paste0("code_", id, "_present")
  docs <- d[!is.na(d[[t]]), ]
  with <- docs[docs[[t]] == 1, ]
  put(paste0("theme.", t, ".n"), nrow(with))
  put(paste0("theme.", t, ".cases"), nrow(docs))
  put(paste0("theme.", t, ".pct"), 100 * nrow(with) / nrow(docs))
  put(paste0("theme.", t, ".excerpts"), sum(with[[sub("present", "count", t)]]))
  a <- na.omit(with$score); b <- na.omit(docs$score[docs[[t]] == 0])
  put(paste0("theme.", t, ".mean_with"), mean(a)); put(paste0("theme.", t, ".mean_without"), mean(b))
  tt <- t.test(a, b, var.equal = FALSE, conf.level = 0.95)
  put(paste0("theme.", t, ".diff"), mean(a) - mean(b))
  put(paste0("theme.", t, ".ci_lower"), tt$conf.int[1]); put(paste0("theme.", t, ".ci_upper"), tt$conf.int[2])
  put(paste0("theme.", t, ".p"), tt$p.value)
  for (g in sort(unique(d$role))) {
    e <- docs[docs$role == g, ]
    put(paste0("group.", g, ".", t), 100 * sum(e[[t]] == 1) / nrow(e))
  }
}
lines <- sprintf('  "%s": %s', names(v), sprintf("%.17g", unlist(v)))
writeLines(c("{", paste0('  "_made_with": "', R.version.string, '",'), paste(lines, collapse = ",\n"), "}"), "joint_display_reference.json")
