# Reference values for the Chart Builder's computed charts (prism-engine/tests/graphs_reference.rs), from base R.
# Run from this folder: Rscript make_graphs_reference.R
#
# Density curves as density() makes them with its defaults (Gaussian kernel, bw.nrd0, n = 512, cut = 3), and
# correlation heatmaps as cor(use = "pairwise.complete.obs").
v <- c()
put <- function(name, x) v[[name]] <<- unname(x)

faithful <- read.csv("faithful.csv")
air <- read.csv("airquality.csv")
hm <- read.csv("holzinger_missing.csv")
dens <- function(p, x) {
  d <- density(na.omit(x))
  put(paste0(p, ".bw"), d$bw)
  put(paste0(p, ".n"), d$n)
  # Every 16th point of the 512, and the last, as the chart's table lists them; and all of them for the check.
  for (i in seq_along(d$x)) {
    put(paste0(p, ".x.", i - 1), d$x[i])
    put(paste0(p, ".y.", i - 1), d$y[i])
  }
}
dens("eruptions", faithful$eruptions)
dens("waiting", faithful$waiting)
# Missing values, and a small sample with ties.
dens("ozone", air$Ozone)
dens("small", c(1, 2, 2, 3, 7))

vars <- c("Ozone", "SolarR", "Wind", "Temp")
r <- cor(air[vars], use = "pairwise.complete.obs")
for (a in vars) for (b in vars) put(paste0("air.r.", a, ".", b), r[a, b])
xs <- paste0("x", 1:9)
r <- cor(hm[xs], use = "pairwise.complete.obs")
for (a in xs) for (b in xs) put(paste0("hm.r.", a, ".", b), r[a, b])

lines <- sprintf('  "%s": %s', names(v), sprintf("%.17g", unlist(v)))
writeLines(c("{", paste0('  "_made_with": "', R.version.string, '",'), paste(lines, collapse = ",\n"), "}"), "graphs_reference.json")
