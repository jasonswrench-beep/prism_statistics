// Finding a procedure by name (FAM-02, SCR05): the search box above the workspace takes familiar names and aliases,
// so "t test", "ttest", "independent samples" and "compare two means" all reach the same dialog. Results are the menu's
// own items, so a search opens exactly what the menu opens, with the same settings. An alias is a name people use for
// a method, not a claim that another program's syntax runs here.

import type { Menu, MenuEntry } from './components/MenuBar';

export interface Procedure {
  /** The dialog id, when the item opens one; otherwise the item's label. */
  id: string;
  label: string;
  /** Where it is in the menus: ["Analyze", "Compare Means"]. */
  path: string[];
  onSelect: () => void;
  disabled: boolean;
}

/** Other names for each procedure, keyed by dialog id. Words already in the menu label needn't be repeated. */
export const ALIASES: Record<string, string[]> = {
  ttest: ['t test', 'ttest', 't-test', 'independent samples', 'independent samples t test', 'two sample t test', 'compare two means', 'compare two groups', 'welch', 'student t'],
  ttest_one_sample: ['one sample t', 'single sample t test', 'compare a mean to a value', 'test a mean'],
  ttest_paired: ['paired t', 'dependent t test', 'related samples t test', 'repeated measures t test', 'before and after', 'pre post'],
  anova_oneway: ['anova', 'one way anova', 'oneway', 'f test', 'compare several means', 'compare three groups', 'welch anova', 'tukey', 'post hoc'],
  anova_factorial: ['two way anova', 'factorial', 'univariate glm', 'general linear model', 'ancova', 'type iii', 'interaction'],
  rm_anova: ['repeated measures', 'within subjects anova', 'rm anova', 'sphericity', 'mauchly'],
  manova: ['multivariate anova', 'pillai', 'wilks', 'factorial manova', 'box m'],
  discriminant: ['lda', 'linear discriminant', 'discriminant function analysis', 'classify into groups', 'classification'],
  yuen: ['trimmed means', 'robust t test'],
  yuen_paired: ['paired trimmed means', 'robust paired t test'],
  trimmed_anova: ['robust anova', 'welch trimmed'],
  frequencies: ['frequency table', 'counts', 'percentages', 'freq', 'tabulate', 'mode'],
  descriptives: ['descriptive statistics', 'summary statistics', 'mean and sd', 'means', 'standard deviation', 'summarize', 'skewness', 'kurtosis'],
  explore: ['examine', 'normality test', 'shapiro wilk', 'outliers', 'percentiles', 'stem and leaf'],
  bootstrap: ['resampling', 'bootstrap confidence interval', 'bca'],
  crosstabs: ['cross tabulation', 'contingency table', 'chi square test of independence', 'chi squared', 'pearson chi square', 'fisher exact', 'two way table', 'cramer v', 'odds ratio'],
  custom_tables: ['tables', 'report table', 'nested table', 'ctables'],
  correlation: ['pearson', 'pearson r', 'spearman', 'kendall', 'correlate', 'correlation matrix', 'bivariate correlation', 'relationship between two variables'],
  partial_correlation: ['partial r', 'controlling for'],
  canonical: ['canonical correlation', 'cca'],
  regression: ['linear regression', 'ols', 'least squares', 'multiple regression', 'predict', 'lm', 'hierarchical regression', 'stepwise'],
  robust_regression: ['robust regression', 'huber', 'm-estimation', 'rlm', 'outliers', 'influential cases'],
  curve: ['curve fitting', 'nonlinear', 'quadratic', 'exponential', 'polynomial regression'],
  mediation: ['indirect effect', 'process macro', 'mediator'],
  moderation: ['interaction effect', 'moderator', 'simple slopes', 'johnson neyman'],
  logistic: ['logistic regression', 'logit', 'binary outcome', 'glm binomial', 'odds ratio'],
  ordinal_regression: ['ordinal logit', 'proportional odds', 'polr', 'cumulative logit'],
  multinomial_regression: ['multinomial logit', 'mlogit', 'nominal outcome'],
  glm: ['generalized linear model', 'glm', 'gamma regression', 'probit', 'complementary log log', 'inverse gaussian', 'link function', 'family'],
  count_regression: ['poisson regression', 'negative binomial', 'count data', 'glm poisson', 'rate'],
  panel: ['fixed effects', 'random effects', 'plm', 'longitudinal regression', 'within estimator'],
  pgmm: ['arellano bond', 'blundell bond', 'gmm', 'dynamic panel'],
  penalized: ['lasso', 'ridge', 'elastic net', 'glmnet', 'regularized regression'],
  cfa: ['confirmatory factor analysis', 'measurement model', 'cfa'],
  sem: ['structural equation modeling', 'path analysis', 'lavaan', 'latent variable model', 'sem'],
  sem_invariance: ['measurement invariance', 'configural metric scalar', 'multigroup cfa'],
  pls: ['partial least squares', 'pls sem', 'pls path'],
  survey_estimates: ['complex samples', 'survey weights', 'design effect', 'strata', 'clusters'],
  survey_regression: ['survey glm', 'weighted regression complex sample'],
  ts_acf: ['autocorrelation', 'acf', 'pacf', 'ljung box', 'correlogram'],
  ts_smooth: ['moving average', 'exponential smoothing', 'holt winters'],
  arima: ['time series model', 'forecast', 'box jenkins'],
  kaplan_meier: ['survival curve', 'log rank', 'km', 'survival analysis'],
  propensity: ['propensity score', 'matching', 'inverse probability weighting', 'iptw', 'causal effect', 'matchit', 'covariate balance', 'treatment effect'],
  iv_regression: ['instrumental variables', 'two stage least squares', '2sls', 'tsls', 'ivreg', 'endogeneity', 'instrument'],
  firth_logistic: ['firth', 'penalized logistic', 'logistf', 'separation', 'rare events', 'small sample logistic'],
  competing_risks: ['competing risks', 'cumulative incidence', 'fine gray', 'subdistribution hazard', 'aalen johansen', 'competing events'],
  cox_regression: ['proportional hazards', 'hazard ratio', 'cox model'],
  roc: ['roc curve', 'auc', 'area under the curve', 'sensitivity specificity'],
  lca: ['latent class', 'mixture model categorical', 'poLCA'],
  lpa: ['latent profile', 'gaussian mixture', 'mclust'],
  tree: ['decision tree', 'cart', 'classification tree', 'regression tree', 'rpart'],
  forest: ['random forest', 'randomforest', 'bagging'],
  boost: ['gradient boosting', 'xgboost', 'gbm', 'boosted trees'],
  spc: ['control chart', 'shewhart', 'xbar', 'quality control', 'process capability'],
  design: ['design of experiments', 'doe', 'factorial design', 'create design', 'central composite', 'box behnken', 'plackett burman'],
  doe_effects: ['factorial effects', 'main effects', 'half normal plot'],
  rsm: ['response surface', 'rsm', 'optimization'],
  doe_mixture: ['mixture design', 'scheffe'],
  meta: ['meta analysis', 'metaanalysis', 'forest plot', 'effect sizes', 'random effects meta', 'metafor'],
  perm_two_groups: ['permutation test', 'randomization test two groups'],
  perm_paired: ['permutation paired'],
  perm_correlation: ['permutation correlation'],
  perm_anova: ['permutation anova'],
  missing_patterns: ['missing data', 'missing values analysis', 'little mcar', 'missingness'],
  mi_regression: ['multiple imputation', 'imputation', 'mice', 'rubin rules'],
  mi_analysis: ['multiple imputation', 'pooled t test', 'pooled anova', 'pooled logistic', 'mice', 'rubin rules', 'impute and analyze'],
  simulation: ['simulation', 'central limit theorem', 'sampling distribution', 'confidence interval coverage', 'simulate power', 'teaching'],
  practice: ['practice data', 'fake data', 'generate data', 'simulated dataset', 'teaching'],
  assignment: ['assignment', 'homework', 'exercise', 'answer key', 'instructor', 'teaching'],
  impute: ['impute', 'imputed datasets', 'complete datasets', 'mice complete', 'stacked imputations'],
  mixed_model: ['multilevel model', 'hierarchical linear model', 'hlm', 'lmer', 'lme4', 'random intercept', 'linear mixed effects', 'mixed effects'],
  glmm: ['generalized linear mixed model', 'glmm', 'glmer', 'mixed logistic', 'multilevel logistic', 'mixed poisson', 'random intercept logistic', 'hierarchical logistic'],
  gee: ['generalized estimating equations', 'gee', 'population averaged'],
  factor: ['exploratory factor analysis', 'efa', 'principal components', 'pca', 'principal axis', 'varimax', 'oblimin', 'parallel analysis'],
  joint_display: ['mixed methods', 'prismqda', 'qualitative themes'],
  reliability: ['cronbach alpha', 'alpha', 'internal consistency', 'omega', 'scale reliability'],
  item_analysis: ['test scoring', 'item difficulty', 'discrimination', 'point biserial'],
  kappa: ['cohen kappa', 'inter rater agreement', 'interrater reliability'],
  fleiss: ['fleiss kappa', 'many raters'],
  kripp: ['krippendorff', 'krippendorff alpha'],
  icc: ['intraclass correlation', 'icc', 'rater reliability'],
  irt: ['item response theory', 'rasch', '2pl', 'graded response', 'mirt'],
  kirkpatrick: ['training evaluation', 'kirkpatrick', 'four levels'],
  mann_whitney: ['mann whitney', 'wilcoxon rank sum', 'u test', 'nonparametric two groups'],
  wilcoxon: ['wilcoxon signed rank', 'signed rank', 'nonparametric paired'],
  kruskal: ['kruskal wallis', 'h test', 'nonparametric anova'],
  friedman: ['friedman test', 'nonparametric repeated measures'],
  mcnemar: ['mcnemar test', 'paired proportions'],
  cochran: ['cochran q'],
  sign_test: ['sign test'],
  median_test: ['mood median test'],
  ks2: ['kolmogorov smirnov', 'ks test'],
  chisq_gof: ['goodness of fit', 'chi square goodness of fit', 'one way chi square'],
  binomial: ['binomial test', 'proportion test', 'test a proportion'],
  runs: ['runs test', 'randomness'],
  power: ['sample size', 'power analysis', 'how many participants', 'g power', 'effect size planning'],
  chart_builder: ['chart', 'graph', 'plot', 'figure', 'visualize', 'ggplot', 'line chart', 'density', 'heatmap', 'dot plot'],
  chart_histogram: ['histogram', 'distribution'],
  chart_boxplot: ['boxplot', 'box and whisker'],
  chart_bar: ['bar graph', 'bar chart', 'column chart', 'error bars'],
  chart_scatter: ['scatter plot', 'scatterplot', 'xy plot'],
  chart_qq: ['qq plot', 'quantile plot', 'normal probability plot'],
  compute: ['compute variable', 'new variable', 'formula', 'calculate', 'expression', 'generate', 'mutate'],
  recode: ['recode variable', 'collapse categories', 'into different variables', 'categorize'],
  reverse: ['reverse score', 'reverse code', 'flip scale'],
  scale: ['scale score', 'sum score', 'mean score', 'composite'],
  rank: ['rank cases', 'ranks', 'percentile rank', 'ntiles'],
  standardize: ['z scores', 'standardise', 'zscore'],
  dates: ['date and time', 'date difference', 'age from birth date', 'extract year'],
  sort: ['sort cases', 'order cases'],
  cases_filter: ['select cases', 'filter', 'subset', 'if'],
  cases_split: ['split file', 'by group', 'separately for each group'],
  cases_weight: ['weight cases', 'frequency weights'],
  add_cases: ['append', 'merge cases', 'stack files', 'rbind'],
  add_variables: ['merge', 'join', 'merge variables', 'match files', 'lookup'],
  aggregate: ['aggregate', 'collapse', 'group by', 'summarize by group'],
  restructure: ['reshape', 'wide to long', 'long to wide', 'pivot', 'varstocases', 'casestovars'],
  health: ['data health', 'data cleaning', 'check data', 'data quality'],
  new_dataset: ['new dataset', 'blank data', 'enter data', 'manual entry', 'type in data'],
  paste_data: ['paste data', 'clipboard', 'import from clipboard', 'paste as new dataset'],
  convert: ['convert files', 'batch convert', 'save as another format'],
};

/** Lower case, with punctuation and dashes turned into spaces: "Mann-Whitney U…" → "mann whitney u". */
export function normalize(s: string): string {
  return s
    .toLowerCase()
    .replace(/[’'`]/g, '')
    .replace(/[^a-z0-9]+/g, ' ')
    .trim();
}

/** The procedures the menus offer: every item that does something, with where it is. */
export function collect(menus: Menu[]): Procedure[] {
  const out: Procedure[] = [];
  const walk = (entries: MenuEntry[], path: string[]) => {
    for (const e of entries) {
      if (e === '-') continue;
      if (e.submenu) walk(e.submenu, [...path, e.label]);
      else if (e.onSelect && !e.later && !e.noSearch) out.push({ id: e.id ?? e.label, label: e.label.replace(/…$/, ''), path, onSelect: e.onSelect, disabled: !!e.disabled });
    }
  };
  for (const m of menus) walk(m.items, [m.label]);
  return out;
}

/** How well a query matches one procedure: 0 for not at all. */
export function score(p: Procedure, query: string): number {
  const q = normalize(query);
  if (!q) return 0;
  const qc = q.replace(/ /g, '');
  const names = [p.label, ...(ALIASES[p.id] ?? [])];
  let best = 0;
  for (const name of names) {
    const n = normalize(name);
    const nc = n.replace(/ /g, '');
    if (nc === qc) best = Math.max(best, name === p.label ? 100 : 95);
    else if (nc.startsWith(qc)) best = Math.max(best, 70);
    else if (qc.length >= 3 && nc.includes(qc)) best = Math.max(best, 50);
    // Every word typed starts a word of the name: "comp two" finds "compare two means".
    const words = n.split(' ');
    if (q.split(' ').every((w) => words.some((x) => x.startsWith(w)))) best = Math.max(best, 40);
  }
  // A word of the menu path ("nonparametric", "regression") counts a little.
  if (!best && q.split(' ').every((w) => w.length >= 3 && p.path.some((x) => normalize(x).split(' ').some((y) => y.startsWith(w))))) best = 10;
  return best;
}

/** The procedures matching a query, best first; among equals, the menu's order. */
export function search(procedures: Procedure[], query: string, limit = 12): Procedure[] {
  return procedures
    .map((p, i) => ({ p, i, s: score(p, query) }))
    .filter((x) => x.s > 0)
    .sort((a, b) => b.s - a.s || a.i - b.i)
    .slice(0, limit)
    .map((x) => x.p);
}
