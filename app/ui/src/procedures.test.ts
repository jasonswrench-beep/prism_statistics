// Finding a procedure (FAM-02): familiar names and aliases reach the same dialog the menu opens.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ALIASES, collect, normalize, search } from './procedures';
import { ANALYSES } from './analyses';
import type { Menu } from './components/MenuBar';

const opened: string[] = [];
const item = (id: string, label: string, disabled = false) => ({ id, label, disabled, onSelect: () => opened.push(id) });
const MENUS: Menu[] = [
  { label: 'Edit', items: [{ label: 'Undo', noSearch: true, onSelect: () => undefined }, { label: 'Find…', onSelect: () => undefined }] },
  {
    label: 'Analyze',
    items: [
      { label: 'Descriptive Statistics', submenu: [item('frequencies', 'Frequencies…'), item('descriptives', 'Descriptives…'), item('crosstabs', 'Crosstabs…')] },
      { label: 'Compare Means', submenu: [item('ttest_one_sample', 'One-Sample T Test…'), item('ttest', 'Independent-Samples T Test…'), item('ttest_paired', 'Paired-Samples T Test…'), item('anova_oneway', 'One-Way ANOVA…')] },
      { label: 'Nonparametric Tests', submenu: [item('mann_whitney', 'Mann-Whitney U (2 independent samples)…'), item('kruskal', 'Kruskal-Wallis (k independent samples)…')] },
      { label: 'Regression', submenu: [item('regression', 'Linear…'), item('logistic', 'Binary Logistic…')] },
      { label: 'Later', submenu: [{ label: 'Not yet', later: true, onSelect: () => undefined }] },
    ],
  },
];
const procs = collect(MENUS);

test('the four names the specification gives all lead first to the independent-samples t test', () => {
  for (const q of ['t test', 'ttest', 'independent samples', 'compare two means', 'T-Test', 'Compare two means']) {
    assert.equal(search(procs, q)[0]?.id, 'ttest', q);
  }
});

test('a result opens what the menu item opens', () => {
  opened.length = 0;
  search(procs, 'ttest')[0].onSelect();
  assert.deepEqual(opened, ['ttest']);
});

test('menu labels, words of a label and the menu path are found too', () => {
  assert.equal(search(procs, 'crosstabs')[0].id, 'crosstabs');
  assert.equal(search(procs, 'chi square')[0].id, 'crosstabs');
  assert.equal(search(procs, 'mann')[0].id, 'mann_whitney');
  assert.equal(search(procs, 'linear regression')[0].id, 'regression');
  assert.equal(search(procs, 'paired t')[0].id, 'ttest_paired');
  assert.equal(search(procs, 'anova')[0].id, 'anova_oneway');
  assert.ok(search(procs, 'nonparametric').some((p) => p.id === 'kruskal'));
  assert.deepEqual(search(procs, 'zzz'), []);
  assert.deepEqual(search(procs, '   '), []);
});

test('items marked for no search, and items for a later release, are left out', () => {
  assert.ok(!procs.some((p) => p.label === 'Undo'));
  assert.ok(!procs.some((p) => p.label === 'Not yet'));
  assert.deepEqual(procs.find((p) => p.id === 'ttest')?.path, ['Analyze', 'Compare Means']);
});

test('aliases name dialogs that exist', () => {
  const own = new Set(['ttest', 'frequencies', 'descriptives', 'power', 'design', 'compute', 'recode', 'reverse', 'scale', 'rank', 'standardize', 'dates', 'sort', 'cases_filter', 'cases_split', 'cases_weight', 'add_cases', 'add_variables', 'aggregate', 'restructure', 'health', 'convert', 'new_dataset', 'paste_data', 'impute', 'simulation', 'practice', 'assignment', 'cfa', 'sem', 'pls', 'perm_two_groups', 'perm_paired', 'perm_correlation', 'perm_anova']);
  for (const id of Object.keys(ALIASES)) assert.ok(own.has(id) || ANALYSES[id], `${id} is a dialog`);
});

test('normalizing drops case, dashes and apostrophes', () => {
  assert.equal(normalize('Mann-Whitney U…'), 'mann whitney u');
  assert.equal(normalize('Cohen’s Kappa'), 'cohens kappa');
});
