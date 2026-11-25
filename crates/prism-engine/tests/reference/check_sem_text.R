# Run by tests/sem_text_lavaan.rs: Rscript check_sem_text.R <folder>
# The folder holds models as files: control_*.txt (must run a call, or this check sees nothing), same_N_a.txt and
# same_N_b.txt (a model as typed and as written for R, which must mean the same to lavaan), and hostile_*.txt (written
# for R from models made to be read as calls; nothing may run). Every parser lavaan has reads every one. Prints "ok" last.
suppressWarnings(suppressMessages(library(lavaan)))
dir <- commandArgs(TRUE)[1]
parsers <- Filter(function(p) !inherits(try(lavParseModelString("y ~ x", parser = p), silent = TRUE), "try-error"), c("open", "new", "old"))
cat("lavaan", as.character(packageVersion("lavaan")), "parsers:", parsers, "\n")
mark <- function(...) cat("RAN\n")
text <- function(f) paste(readLines(f, warn = FALSE, encoding = "UTF-8"), collapse = "\n")
run <- function(m, p) {
  said <- capture.output(r <- try(suppressWarnings(suppressMessages(lavParseModelString(m, parser = p))), silent = TRUE))
  list(said = said, model = r)
}
files <- function(kind) list.files(dir, pattern = paste0("^", kind, "_.*[.]txt$"), full.names = TRUE)
bad <- 0
fail <- function(...) { cat("FAIL:", ..., "\n"); bad <<- bad + 1 }

control <- files("control")
if (!length(control)) fail("no control")
for (f in control) if (!any(vapply(parsers, function(p) length(run(text(f), p)$said) > 0, TRUE))) fail("the control runs nothing:", f)

table <- function(m, p) {
  groups <- if (grepl("c(", m, fixed = TRUE)) 2 else 1
  t <- lavaanify(m, ngroups = groups, auto = TRUE, model.type = "sem", warn = FALSE)
  t <- t[, intersect(c("lhs", "op", "rhs", "group", "level", "free", "ustart", "label"), names(t))]
  t$free <- t$free > 0
  t <- t[do.call(order, lapply(t[c("group", "op", "lhs", "rhs")], as.character)), ]
  rownames(t) <- NULL
  t
}
same <- sub("_a[.]txt$", "", files("same")[grepl("_a[.]txt$", files("same"))])
if (!length(same)) fail("no models to compare")
for (s in same) for (p in parsers) {
  a <- run(text(paste0(s, "_a.txt")), p); b <- run(text(paste0(s, "_b.txt")), p)
  if (inherits(b$model, "try-error")) { fail(p, s, "can't be read:", b$model); next }
  if (length(b$said)) fail(p, s, "said", b$said)
  if (inherits(a$model, "try-error")) next
  ta <- try(table(a$model, p), silent = TRUE); tb <- try(table(b$model, p), silent = TRUE)
  if (inherits(ta, "try-error") != inherits(tb, "try-error")) fail(p, s, "only one can be set up:", ta, tb)
  else if (!inherits(ta, "try-error")) {
    # Constraints and defined parameters are the same arithmetic with other spacing and parentheses.
    ops <- c(":=", "==")
    ca <- ta[!ta$op %in% ops, ]; cb <- tb[!tb$op %in% ops, ]; rownames(ca) <- rownames(cb) <- NULL
    if (!isTRUE(all.equal(ca, cb))) fail(p, s, paste(all.equal(ca, cb), collapse = "; "))
    if (sum(ta$op %in% ops) != sum(tb$op %in% ops)) fail(p, s, "constraints differ")
    names <- unique(c(ta$label, ta$lhs)); v <- as.list(setNames(seq(0.3, by = 0.17, length.out = length(names)), names))
    value <- function(t) sort(vapply(which(t$op == ":="), function(i) as.numeric(eval(str2lang(t$rhs[i]), v)), 0))
    if (!isTRUE(all.equal(value(ta), value(tb)))) fail(p, s, "a defined parameter has another value")
  }
}

calls <- function(e) if (is.call(e)) c(deparse(e[[1]]), unlist(lapply(as.list(e)[-1], calls)))
hostile <- files("hostile")
for (f in hostile) for (p in parsers) {
  r <- run(text(f), p)
  if (length(r$said)) fail(p, f, "ran:", r$said, "|", gsub("\n", " // ", text(f)))
  if (inherits(r$model, "try-error")) next
  # lavaan evaluates both sides of these later, when the model is fitted.
  for (con in attr(r$model, "constraints")) for (side in con[c("lhs", "rhs")]) {
    called <- calls(str2lang(side))
    if (length(x <- setdiff(called, c("sqrt", "exp", "log", "abs", "+", "-", "*", "/", "^", "(")))) fail(p, f, "calls", x)
  }
}
cat(length(control), "control,", length(same), "compared,", length(hostile), "hostile,", bad, "failures\n")
cat(if (bad) "NOT ok\n" else "ok\n")
