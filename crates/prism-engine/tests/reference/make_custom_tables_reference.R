# Reference values for Custom Tables (prism-engine/tests/custom_tables_reference.rs), from base R.
# Run from this folder: Rscript make_custom_tables_reference.R
#
# Each cell is keyed as the engine keys it: <statistic>.<row>.<column>, where a row is "var=code" (nested rows joined
# by "/", or "total") and a column is "var=code" or "total". A table of counts uses the cases valid on its row
# variables and its column variable; the total column uses every case valid on the row variables, or, with a single
# column variable, the cases valid on it too, so that the total is the sum of the columns (PS-38).
v <- c()
put <- function(name, x) v[[name]] <<- unname(x)

hs <- read.csv("holzinger.csv")
air <- read.csv("airquality.csv")

key <- function(d, rows) do.call(paste, c(lapply(rows, function(r) paste0(r, "=", d[[r]])), sep = "/"))

counts <- function(p, d, rows, cols, pre = "") {
  d <- d[complete.cases(d[rows]), ]
  d$.row <- paste0(pre, key(d, rows))
  rk <- sort(unique(d$.row))
  for (cv in cols) {
    e <- d[!is.na(d[[cv]]), ]
    t <- table(factor(e$.row, rk), e[[cv]])
    for (r in rk) for (c in colnames(t)) {
      k <- paste0(r, ".", cv, "=", c)
      put(paste0(p, ".count.", k), t[r, c])
      put(paste0(p, ".row_pct.", k), 100 * prop.table(t, 1)[r, c])
      put(paste0(p, ".col_pct.", k), 100 * prop.table(t, 2)[r, c])
      put(paste0(p, ".table_pct.", k), 100 * prop.table(t)[r, c])
    }
    for (c in colnames(t)) put(paste0(p, ".count.", pre, "total.", cv, "=", c), sum(t[, c]))
  }
  if (length(cols) == 1) d <- d[!is.na(d[[cols]]), ]
  tt <- table(factor(d$.row, rk))
  for (r in rk) {
    put(paste0(p, ".count.", r, ".total"), tt[[r]])
    put(paste0(p, ".col_pct.", r, ".total"), 100 * tt[[r]] / sum(tt))
  }
  put(paste0(p, ".count.", pre, "total.total"), sum(tt))
}

summaries <- function(p, d, rows, cols, scale, pre = "") {
  d <- d[complete.cases(d[rows]), ]
  d$.row <- paste0(pre, key(d, rows))
  stats <- list(n = function(x) length(x), mean = mean, sd = sd, median = median, min = min, max = max, sum = sum)
  for (s in scale) {
    e <- d[!is.na(d[[s]]), ]
    for (st in names(stats)) {
      f <- stats[[st]]
      for (cv in cols) {
        g <- e[!is.na(e[[cv]]), ]
        m <- tapply(g[[s]], list(g$.row, g[[cv]]), f)
        for (r in rownames(m)) for (c in colnames(m)) if (!is.na(m[r, c])) put(paste0(p, ".", s, ".", st, ".", r, ".", cv, "=", c), m[r, c])
        m <- tapply(g[[s]], g[[cv]], f)
        for (c in names(m)) put(paste0(p, ".", s, ".", st, ".", pre, "total.", cv, "=", c), m[[c]])
      }
      if (length(cols) == 1) e <- e[!is.na(e[[cols]]), ]
      m <- tapply(e[[s]], e$.row, f)
      for (r in names(m)) put(paste0(p, ".", s, ".", st, ".", r, ".total"), m[[r]])
      put(paste0(p, ".", s, ".", st, ".", pre, "total.total"), f(e[[s]]))
    }
  }
}

# Sex with grade nested in it (grade has an empty cell), across school.
counts("nest", hs, c("sex", "grade"), "school")
# Grade alone, across school and sex side by side.
counts("stack", hs, "grade", c("school", "sex"))
# Three levels: age within grade within sex, across school.
counts("deep", hs, c("sex", "grade", "ageyr"), "school")
# Layers: grade within sex across age, a table for each school.
for (s in sort(unique(hs$school))) counts("layer", hs[hs$school == s, ], c("sex", "grade"), "ageyr", paste0("school=", s, "/"))
for (s in sort(unique(hs$school))) summaries("layerscale", hs[hs$school == s, ], "sex", character(), "x1", paste0("school=", s, "/"))
# Two scores by sex across school.
summaries("scale", hs, "sex", "school", c("x1", "x4"))
# A column variable with a missing value (grade): the total is the sum of its columns (PS-38).
counts("gmiss", hs, "sex", "grade")
summaries("gscale", hs, "sex", "grade", "x1")
# Ozone and solar radiation (with empty cells) by month, no column variable.
summaries("air", air, "Month", character(), c("Ozone", "SolarR"))

lines <- sprintf('  "%s": %s', names(v), sprintf("%.17g", unlist(v)))
writeLines(c("{", paste0('  "_made_with": "', R.version.string, '",'), paste(lines, collapse = ",\n"), "}"), "custom_tables_reference.json")
