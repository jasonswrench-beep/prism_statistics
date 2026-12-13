import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ANALYSES, dialogFor, optionShown, parseKey, problem, restore, roiValues, subscoreLabels } from './analyses';

// The arguments each dialog would send, as recorded in a project. Reopening a result (Settings…) must give a dialog that
// sends exactly these again.
const SAMPLES: Record<string, Record<string, unknown>> = {
  joint_display: { themes: ['code_12_present', 'code_20_present'], outcome: 'score', group: 'role', names: false, level: 0.9 },
  custom_tables: { rows: ['sex', 'region', 'age_group'], nest: true, columns: ['smoker'], counts: ['count', 'column_percent'], scale: [], stats: ['n', 'mean', 'sd'], totals: true, layers: ['year'] },
  crosstabs: { row: 'sex', column: 'smoker', percentages: ['row', 'total'], chi_square: true, continuity: false, expected: true, residuals: false, fisher: true, risk: true, ordinal: false, layer: 'region', bayes: true, sampling: 'rows' },
  ttest_one_sample: { test_variables: ['score', 'hours'], test_value: 60, alternative: 'greater', bayes: true, level: 0.9, equivalence: [-2.5, 2.5] },
  ttest_paired: { pairs: [['pre', 'post']], alternative: 'less', bayes: false, level: 0.95, equivalence: null },
  anova_oneway: { dependent: ['score'], factor: 'cond', estimator: 'welch', post_hoc: 'games_howell', contrasts: [[1, -0.5, -0.5], [0, 1, -1]], polynomial: true, contrast_adjust: 'holm', plots: true, bayes: true, level: 0.99 },
  correlation: { variables: ['pre', 'post', 'score'], coefficients: ['pearson', 'kendall'], missing: 'pairwise', alternative: 'two_sided', adjust: 'holm', bayes: true, level: 0.95, equivalence: null, plots: false },
  regression: { dependent: 'score', covariates: ['hours'], factors: [{ name: 'cond', reference: '2' }], level: 0.95, blocks: [{ covariates: ['pre'], factors: [{ name: 'sex', reference: null }] }], interactions: [['hours', 'cond']], center: true, plots: true, robust: 'hc3', bayes: false },
  robust_regression: { dependent: 'score', covariates: ['hours'], factors: [{ name: 'cond', reference: '2' }], level: 0.9 },
  mann_whitney: { test_variables: ['score'], grouping_variable: 'sex', groups: [1, 2], alternative: 'less', p_method: 'exact', continuity: true },
  wilcoxon: { pairs: [['pre', 'post'], ['hours', 'score']], alternative: 'greater', p_method: 'normal', continuity: false, pratt: true },
  kruskal: { dependent: ['score'], factor: 'cond', post_hoc: 'dunn', dunn_adjust: 'bonferroni' },
  partial_correlation: { variables: ['hours', 'score'], controls: ['pre'], zero_order: false, level: 0.95 },
  mcnemar: { pairs: [['before', 'after']] },
  friedman: { variables: ['i1', 'i2', 'i3'], post_hoc: false },
  anova_factorial: { dependent: 'score', factors: ['cond', 'sex'], covariates: ['pre'], interactions: true, ss_type: '2', emmeans: true, post_hoc: 'tukey', simple_effects: true, plots: false, level: 0.95 },
  sem: { model: 'visual =~ x1 + x2 + x3\ntextual =~ x4 + x5 + x6', std_lv: false, meanstructure: true, growth: true, fixed_x: true, estimator: 'mlr', h1_information: 'unstructured', missing: 'fiml', group: 'school', cluster: null, group_equal: ['loadings', 'intercepts'], group_partial: ['x3 ~1'], reliability: false, bootstrap: 1000, bias_corrected: true, seed: 7, chains: 2, burnin: 400, samples: 800, prior_paths: 2.5, prior_intercepts: null, prior_sd_rate: 1, modindices: false, level: 0.9 },
  forest: { dependent: 'medv', predictors: ['rm', 'lstat'], kind: 'regression', n_trees: 200, mtry: 1, nodesize: null, importance: false, seed: 4, holdout: { fraction: 0.25, seed: 9 } },
  boost: { dependent: 'medv', predictors: ['rm', 'lstat'], fold_variable: 'fold', distribution: 'gaussian', n_trees: 300, depth: 2, shrinkage: 0.05, bag_fraction: 1, min_obs: 10, cv_folds: 5, seed: 4 },
  lpa: { indicators: ['eruptions', 'waiting'], min_classes: 2, max_classes: 4, models: ['EEI', 'VVV'], starts: 20, seed: 7 },
  lca: { variables: ['a', 'b', 'c'], classes: 3, starts: 40, seed: 5, compare: true },
  doe_effects: { response: 'rate', factors: ['A', 'B', 'C', 'D'], order: 2, level: 0.9 },
  doe_mixture: { response: 'elongation', components: ['x1', 'x2', 'x3'], model: 'special_cubic', level: 0.9 },
  rsm: { response: 'Yield', factors: ['x1', 'x2'], block: 'Block', order: 2, level: 0.95, natural: [{ center: 85, step: 5 }, { center: 175, step: 5 }] },
  spc: { chart: 'xbar_s', measures: ['diameter'], subgroup: 'sample', nsigmas: 3, run_length: 8, lsl: 73.95, usl: 74.05, target: null },
  tree: { dependent: 'species', predictors: ['petal_length', 'petal_width'], fold_variable: null, kind: 'classification', prune: 'min', minsplit: 10, cp: 0.005, maxsurrogate: 3, maxdepth: 5, folds: 5, seed: 3, holdout: { variable: 'test' } },
  penalized: { dependent: 'type', covariates: ['glu', 'bmi'], factors: [], fold_variable: 'fold', outcome: 'binary', penalty: 'elastic', alpha: 0.3, choice: 'min', folds: 5, repeats: 2, seed: 7 },
  pgmm: { dependent: 'lemp', covariates: ['lwage', 'lcap'], individual: 'firm', time: 'year', model: 'onestep', effect: 'individual', transformation: 'system', y_lags: 2, x_lags: 1, gmm_min: 2, gmm_max: 4, collapse: true, robust: false, level: 0.9 },
  panel: { dependent: 'inv', covariates: ['value', 'capital'], factors: [], individual: 'firm', time: 'year', model: 'random', effect: 'individual', robust: true, tests: false, level: 0.95 },
  gee: { dependent: 'resp', covariates: ['age'], factors: [{ name: 'smoke', reference: '1' }], cluster: 'id', wave: 'time', family: 'binomial', corstr: 'ar1', level: 0.9 },
  meta: { measure: 'or', events1: 'tpos', n1: 'n1', events2: 'cpos', n2: 'n2', study: 'label', moderators: ['ablat', 'alloc'], method: 'dl', knha: true, bias: false, leave_one_out: true, forest: true, funnel: false, level: 0.9 },
  irt: { items: ['a', 'b', 'c'], model: 'rasch', level: 0.9 },
  pls: { model: 'A =~ x1 + x2\nB <~ x3 + x4\nB ~ A', scheme: 'factorial', bootstrap: 500, seed: 9, folds: 5, group: 'g', permutations: 200, level: 0.9 },
  sem_invariance: { model: 'visual =~ x1 + x2 + x3', group: 'school', steps: ['configural', 'metric'], group_partial: [], std_lv: false, estimator: 'ml', missing: 'listwise' },
  survey_estimates: { variables: ['api00', 'sch_wide'], weight: 'pw', strata: 'stype', cluster: null, fpc: 'fpc', statistic: 'mean', level: 0.95 },
  survey_regression: { dependent: 'api00', covariates: ['ell', 'meals'], factors: [], weight: 'pw', strata: null, cluster: 'dnum', fpc: null, level: 0.95, family: 'logistic' },
  ts_acf: { variable: 'level', lags: 12 },
  ts_smooth: { variable: 'flow', method: 'exponential', alpha: null, window: 3, forecast: 4, level: 0.95 },
  arima: { variable: 'flow', p: 0, d: 1, q: 1, mean: true, forecast: 3, level: 0.95 },
  kaplan_meier: { time: 'time', status: 'status', events: [2], group: 'sex', plot: true, level: 0.95, times: [], bands: false },
  propensity: { treatment: 'smoker', treated: '1', covariates: ['age'], factors: [{ name: 'sex', reference: null }], outcome: 'score', method: 'matching', estimand: 'att', caliper: 0.2, level: 0.95 },
  iv_regression: { dependent: 'score', endogenous: ['hours'], exogenous: ['pre'], instruments: ['distance', 'cost'], level: 0.95 },
  firth_logistic: { dependent: 'smoker', event: '1', covariates: ['hours'], factors: [{ name: 'cond', reference: '2' }], level: 0.9 },
  competing_risks: { time: 'time', status: 'status', events: [1], competing: [2, 3], times: [], group: 'arm', covariates: ['age'], factors: [], level: 0.95 },
  cox_regression: { time: 'time', status: 'status', events: [2, 3], covariates: ['age'], factors: [{ name: 'sex', reference: null }], level: 0.95 },
  roc: { variables: ['score', 'hours'], state: 'smoker', positive: 2, plot: false, level: 0.9 },
  perm_two_groups: { test: 'two_groups', variables: ['score'], group: 'sex', groups: [1, 2], resamples: 5000, exact_limit: 100000, seed: 9, alternative: 'two_sided' },
  perm_paired: { test: 'paired', variables: ['pre', 'post'], resamples: 10000, exact_limit: 100000, seed: 20260101, alternative: 'greater' },
  perm_correlation: { test: 'correlation', variables: ['hours', 'score'], resamples: 10000, exact_limit: 50000, seed: 1, alternative: 'two_sided' },
  perm_anova: { test: 'anova', variables: ['score'], group: 'cond', resamples: 20000, exact_limit: 100000, seed: 2 },
  missing_patterns: { variables: ['pre', 'post', 'score'] },
  mi_regression: { dependent: 'score', covariates: ['hours', 'pre'], auxiliary: ['post'], imputations: 30, iterations: 15, seed: 3, level: 0.95 },
  mi_analysis: { analysis: 'ttest', variables: [], outcome: 'score', group: 'sex', groups: [1, 2], predictors: [], auxiliary: ['post'], method: 'pmm', imputations: 20, iterations: 10, seed: 5, level: 0.95 },
  mixed_model: { dependent: 'Reaction', covariates: ['Days'], factors: [], group: 'Subject', random_slopes: ['Days'], reml: false, level: 0.95 },
  yuen: { test_variables: ['score'], grouping_variable: 'sex', groups: [1, 2], trim: 0.1, level: 0.95 },
  yuen_paired: { pairs: [['pre', 'post']], trim: 0.2, level: 0.9 },
  trimmed_anova: { dependent: ['score'], factor: 'cond', trim: 0.2, pairwise: false },
  ordinal_regression: { dependent: 'cond', covariates: ['hours'], factors: [{ name: 'sex', reference: '2' }], level: 0.95 },
  multinomial_regression: { dependent: 'cond', reference: '3', covariates: ['hours'], factors: [{ name: 'sex', reference: null }], level: 0.95 },
  count_regression: { dependent: 'cnt', family: 'negative_binomial', covariates: ['pre'], factors: [], exposure: 'hours', zeros: 'hurdle', level: 0.95 },
  glmm: { dependent: 'cnt', family: 'poisson', covariates: ['pre'], factors: [], group: 'grp', offset: 'hours', quadrature: 1, level: 0.95 },
  glm: { dependent: 'cnt', family: 'gamma', link: 'log', covariates: ['pre'], factors: [], offset: null, level: 0.95 },
  logistic: { dependent: 'smoker', event: '1', covariates: ['hours'], factors: [{ name: 'cond', reference: null }], level: 0.95, blocks: [{ covariates: ['pre'], factors: [] }], interactions: [['hours', 'cond']], center: false, roc: true },
  reliability: { items: ['i1', 'i2', 'i3', 'i4'], reverse: ['i4'], scale_min: 1, scale_max: 5, level: 0.95 },
  canonical: { set1: ['pre', 'post'], set2: ['hours', 'score'], name1: 'Test scores', name2: null, redundancy: true },
  kirkpatrick: { reaction: ['i1', 'i2'], favorable: 4, reaction_max: 5, learning: [{ pre: 'pre', post: 'post' }], learning_groups: { score: 'score', time: 'cond', pre: '1', post: '2' }, learning_max: 20, behavior: [{ pre: 'hours', post: 'i3' }], behavior_items: ['i4'], results: [], results_items: ['i5'], level: 0.9 },
  item_analysis: { items: ['q1', 'q2', 'q3', 'q4'], key: [{ correct: ['B'], points: 1, adjustment: 'none' }, { correct: ['A', 'C'], points: 2, adjustment: 'none' }, { correct: [], points: 1, adjustment: 'dropped' }, { correct: [], points: 1, adjustment: 'credit_all' }], scored: false, group_fraction: 0.27 },
  chisq_gof: { variable: 'region', expected: [1, 2, 2] },
  binomial: { variables: ['sex'], test_proportion: 0.5, alternative: 'two_sided', level: 0.95 },
  runs: { variables: ['score'], cut: 'value', value: 60 },
  sign_test: { pairs: [['pre', 'post']] },
  median_test: { dependent: ['score'], factor: 'cond', ties: 'drop' },
  ks2: { test_variables: ['score'], grouping_variable: 'sex', groups: [1, 2] },
  cochran: { variables: ['before', 'after'] },
  explore: { dependent: ['score'], factor: 'cond', percentiles: true, normality: false, plots: true, extremes: false, level: 0.9 },
  mediation: { x: 'hours', mediators: ['pre', 'post'], y: 'score', covariates: ['sex'], resamples: 2000, seed: 7, level: 0.95 },
  moderation: { x: 'hours', w: 'pre', y: 'score', covariates: [], center: true, probe: 'mean_sd', johnson_neyman: true, plot: false, level: 0.9 },
  factor: { variables: ['i1', 'i2', 'i3', 'i4', 'i5'], extraction: 'paf', rotation: 'promax', factors: 2, parallel: true, scree: false, hide_below: 0.3 },
  manova: { dependent: ['pre', 'post', 'score'], factor: 'cond', factors: [], test: 'wilks', univariate: true, post_hoc: 'none' },
  discriminant: { group: 'cond', variables: ['pre', 'post', 'score'], priors: 'proportional', leave_one_out: true },
  rm_anova: { measures: ['pre', 'post', 'score'], between: 'sex', factor_name: 'phase', correction: 'huynh_feldt', post_hoc: 'holm', plots: true, level: 0.95 },
  bootstrap: { statistic: 'regression', variables: ['hours', 'pre'], dependent: 'score', coefficient: 'pearson', resamples: 1000, seed: 42, level: 0.95 },
  curve: { dependent: ['score'], independent: 'hours', models: ['linear', 'quadratic', 'power'], plot: true, drop_nonpositive: false, level: 0.95 },
  kappa: { rater1: 'i1', rater2: 'i2', weights: 'linear', level: 0.95 },
  fleiss: { raters: ['i1', 'i2', 'i3'] },
  kripp: { raters: ['i1', 'i2', 'i3'], metric: 'ordinal' },
  icc: { raters: ['i1', 'i2', 'i3'], model: 'two_way', kind: 'consistency', unit: 'average', level: 0.95 },
  chart_builder: { builder: true, kind: 'auto', variables: ['hours', 'score'], group: null, bar_stat: 'count', error: 'ci', level: 0.95, normal: false, line: false, title: null, x_label: null, y_label: null },
  chart_histogram: { kind: 'histogram', variables: ['score'], normal: true, title: null, x_label: null, y_label: null },
  chart_boxplot: { kind: 'boxplot', variables: ['score'], group: 'cond', log_scale: false, title: null, x_label: null, y_label: null },
  chart_bar: { kind: 'bar', variables: ['cond'], bar_stat: 'mean', mean_of: 'score', group: null, error: 'se', level: 0.95, title: 'Scores by condition', x_label: null, y_label: 'Mean score' },
  chart_scatter: { kind: 'scatter', x: 'hours', y: 'score', line: true, log_x: false, log_scale: false, title: null, x_label: null, y_label: null },
  chart_qq: { kind: 'qq', variables: ['score', 'hours'], title: null, x_label: null, y_label: null },
};

test('every analysis has a sample here', () => {
  assert.deepEqual(Object.keys(SAMPLES).sort(), Object.keys(ANALYSES).sort());
});

for (const [id, args] of Object.entries(SAMPLES)) {
  test(`${id}: reopening gives the same settings`, () => {
    const def = ANALYSES[id];
    assert.deepEqual(def.build(restore(def, args)), args);
  });
}

test('a training evaluation with each kind of return on investment reopens the same', () => {
  const def = ANALYSES.kirkpatrick;
  const base = { reaction: [], favorable: null, reaction_max: null, learning: [], learning_groups: null, learning_max: null, behavior: [], behavior_items: [], results: [{ pre: 'pre', post: 'post' }, { pre: 'hours', post: 'i3' }], results_items: [] };
  for (const [cost, cost_variable, credit] of [
    [12000, null, { kind: 'share', share: 0.35 }],
    [null, 'hours', { kind: 'estimates', share: 'i1', confidence: 'i2' }],
    [5000, null, { kind: 'comparison', group: 'cond', trained: '1' }],
  ] as const) {
    const args = { ...base, roi: { values: [-45, 12.5], cost, cost_variable, credit, covers_months: 1, months: 12, currency: '$' }, level: 0.95 };
    assert.deepEqual(def.build(restore(def, args)), args);
  }
});

test('money values may carry a true minus sign or a currency sign', () => {
  assert.deepEqual(roiValues('−45, 12.5'), [-45, 12.5]);
  assert.deepEqual(roiValues('$1200'), [1200]);
  assert.equal(roiValues('45, x'), null);
  assert.deepEqual(roiValues(''), []);
});

test('a reliability analysis without reversed items and with empty endpoints', () => {
  const def = ANALYSES.reliability;
  const args = { items: ['i1', 'i2'], reverse: [], scale_min: null, scale_max: null, level: 0.95 };
  assert.deepEqual(def.build(restore(def, args)), args);
});

test('an item analysis of points already earned, with points taken from the data', () => {
  const def = ANALYSES.item_analysis;
  const args = { items: ['q01', 'q02'], key: [], scored: true, group_fraction: 0.25 };
  assert.deepEqual(def.build(restore(def, args)), args);
});

test('an item analysis with subscores keeps each item’s label, an empty one included', () => {
  const def = ANALYSES.item_analysis;
  const args = { items: ['q01', 'q02', 'q03'], key: [], scored: true, group_fraction: 0.27, groups: ['Apply', '', 'Remember'], group_name: 'Bloom level' };
  assert.deepEqual(def.build(restore(def, args)), args);
});

test('the answer key parses as the engine parses it', () => {
  assert.deepEqual(
    parseKey('b; A/c  ca - *').map((k) => [k.correct, k.adjustment]),
    [[['B'], 'none'], [['A', 'C'], 'none'], [['AC'], 'none'], [[], 'dropped'], [[], 'credit_all']],
  );
});

test('a regression without later blocks or interactions sends empty lists', () => {
  const def = ANALYSES.regression;
  const args = { dependent: 'score', covariates: ['hours'], factors: [], level: 0.95, blocks: [], interactions: [], center: false, plots: false, robust: null, bayes: false };
  assert.deepEqual(def.build(restore(def, args)), args);
});

test('a chart’s appearance reopens as it was set', () => {
  const def = ANALYSES.chart_builder;
  const args = { builder: true, kind: 'bar', variables: ['cond'], group: null, bar_stat: 'count', error: 'ci', level: 0.95, normal: false, line: false, title: null, x_label: null, y_label: null, appearance: { order: ['B', 'A'], palette: 'custom', colors: ['#112233', '#abc'], by_category: true, legend: 'bottom', font: 'serif', font_size: 15, width: 800, lines: [{ axis: 'y', value: 4, label: 'Target' }, { axis: 'x', value: 2.5, label: '' }], notes: [{ x: 0.1, y: 0.9, text: 'Pilot study' }] } };
  assert.deepEqual(def.build(restore(def, args)), args);
});

test('the Chart Builder shows only the options of the chart chosen, and its results reopen in it', () => {
  const def = ANALYSES.chart_builder;
  const shown = (kind: string, error = 'ci') => def.options.filter((o) => optionShown(o, { kind, error }, def.options)).map((o) => o.key);
  const look = ['look_palette', 'look_by_category', 'look_legend', 'look_font', 'look_font_size', 'look_width', 'look_lines', 'look_notes'];
  assert.deepEqual(shown('histogram'), ['kind', 'normal', 'title', 'x_label', 'y_label', ...look]);
  assert.deepEqual(shown('bar'), ['kind', 'bar_stat', 'error', 'level', 'title', 'x_label', 'y_label', 'look_order', ...look]);
  assert.ok(!shown('line', 'se').includes('level'), 'no confidence level for standard-error bars');
  assert.equal(dialogFor('chart', { builder: true, kind: 'density' }), 'chart_builder');
  assert.equal(dialogFor('chart', { kind: 'histogram' }), 'chart_histogram');
});

test('roles set in Variable View fill a new dialog where the boxes take them, and nothing else', async () => {
  const { fromRoles } = await import('./analyses');
  const vars = [
    { name: 'score', type: 'numeric' as const, role: 'outcome' },
    { name: 'age', type: 'numeric' as const, role: 'predictor' },
    { name: 'school', type: 'text' as const, role: 'cluster' },
    { name: 'group', type: 'numeric' as const, role: 'factor' },
    { name: 'note', type: 'text' as const, role: 'outcome' },
    { name: 'x', type: 'numeric' as const, role: null },
  ];
  const reg = fromRoles(ANALYSES.regression, vars);
  assert.deepEqual(reg.dependent, ['score'], 'a numeric outcome, the text one left out');
  assert.deepEqual(reg.covariates, ['age']);
  assert.equal(Object.values(reg).flat().includes('x'), false);
  assert.deepEqual(fromRoles(ANALYSES.regression, vars.map((v) => ({ ...v, role: null }))), {});
  const anova = fromRoles(ANALYSES.anova_oneway, vars);
  assert.ok(Object.values(anova).flat().includes('group'), JSON.stringify(anova));
});

test('a number left empty where the hint says it may be is not an error', () => {
  const filled = (id: string, roles: Record<string, string[]>) => {
    const def = ANALYSES[id];
    const options = Object.fromEntries(def.options.map((o) => [o.key, o.default]));
    return problem(def, { roles, pairs: {}, groups: {}, references: {}, options });
  };
  assert.equal(filled('factor', { variables: ['a', 'b', 'c', 'd'] }), null);
  // Robust regression takes numeric predictors, categorical ones or both, as linear regression does.
  assert.equal(filled('robust_regression', { dependent: ['y'], covariates: ['a'], factors: [] }), null);
  assert.equal(filled('robust_regression', { dependent: ['y'], covariates: [], factors: ['g'] }), null);
  assert.match(filled('robust_regression', { dependent: ['y'], covariates: [], factors: [] }) ?? '', /at least one predictor/);
  const pen = filled('penalized', { dependent: ['y'], covariates: ['a', 'b'], factors: [] });
  assert.ok(!pen || !pen.includes('must be a number'), pen ?? '');
});

test('a random slope placed only in its own box is a fixed effect too', () => {
  const def = ANALYSES.mixed_model;
  const c = restore(def, { dependent: 'Reaction', covariates: [], factors: [], group: 'Subject', random_slopes: ['Days'], reml: true, level: 0.95 });
  assert.deepEqual(c.roles.covariates, []);
  assert.deepEqual((def.build(c) as { covariates: string[] }).covariates, ['Days']);
});

test('a hidden number option is not checked, and optional ones may stay empty', () => {
  for (const [id, args] of [
    ['propensity', SAMPLES.propensity],
    ['ts_acf', SAMPLES.ts_acf],
    ['ts_smooth', SAMPLES.ts_smooth],
  ] as const) {
    const def = ANALYSES[id];
    const c = restore(def, args);
    for (const o of def.options) if (o.type === 'number' && o.default === '') c.options[o.key] = '';
    if (id === 'propensity') {
      c.options.method = 'weighting';
      c.options.caliper = 'not a number';
    }
    assert.equal(problem(def, c), null, id);
  }
});

test('an individuals chart keeps its sample label', () => {
  const def = ANALYSES.spc;
  const args = { chart: 'imr', measures: ['rate'], label: 'day', nsigmas: 3, run_length: 8, lsl: null, usl: null, target: null };
  assert.deepEqual(def.build(restore(def, args)), args);
});

test('a hold-out of 0% or an empty box means no split, and an empty box does not stop Run', () => {
  const def = ANALYSES.tree;
  const c = restore(def, { dependent: 'y', predictors: ['x'] });
  c.options.holdout_percent = '0';
  assert.equal((def.build(c) as Record<string, unknown>).holdout, undefined);
  c.options.holdout_percent = '';
  c.roles.test_marker = ['test'];
  assert.deepEqual((def.build(c) as Record<string, unknown>).holdout, { variable: 'test' });
});

test('equivalence bounds must be both given, lower first', () => {
  const def = ANALYSES.ttest_one_sample;
  const c = restore(def, { test_variables: ['score'], test_value: 0, level: 0.95 });
  assert.equal((def.build(c) as { equivalence: unknown }).equivalence, null);
  c.options.eq_lo = '0.5';
  assert.match(problem(def, c) ?? '', /both equivalence bounds/);
  c.options.eq_hi = '−0.5';
  assert.match(problem(def, c) ?? '', /lower below the upper/);
  c.options.eq_lo = '−0.5';
  c.options.eq_hi = '0.5';
  assert.equal(problem(def, c), null);
  assert.deepEqual((def.build(c) as { equivalence: unknown }).equivalence, [-0.5, 0.5]);
});

test('subscore labels repeat a label for several items in a row (PS-129)', () => {
  assert.deepEqual(subscoreLabels('Ch 3 * 2; Ch 4 × 3; ; B'), ['Ch 3', 'Ch 3', 'Ch 4', 'Ch 4', 'Ch 4', '', 'B']);
  assert.deepEqual(subscoreLabels('3; 3; 4'), ['3', '3', '4']);
  assert.deepEqual(subscoreLabels('  '), []);
});
