import { test } from 'node:test';
import assert from 'node:assert/strict';
import { cellText, fileName, maskAccount, withoutAccount, headingRuns, italicRuns, italicStats, fixed, num, parseCodes, parseValueLabels, pCell, plainText } from './format';

test('numbers and p values read like the engine writes them', () => {
  assert.equal(num(-1.5, 2), '−1.50');
  assert.equal(num(-0.001, 2), '0.00');
  assert.equal(pCell(0.0004), '< .001');
  assert.equal(pCell(0.0451), '.045');
  assert.equal(cellText({ kind: 'p', value: 0.5 }), '.500');
  assert.equal(cellText({ kind: 'number', value: Number.NaN, decimals: 2 }), '—');
  assert.equal(cellText({ kind: 'bare', value: 0.0104, decimals: 3 }), '.010');
  assert.equal(cellText({ kind: 'bare', value: -0.25, decimals: 2 }), '−.25');
  assert.equal(cellText({ kind: 'number', value: -118109.6293, decimals: 2 }), '\u2212118,109.63');
  assert.equal(cellText({ kind: 'count', value: 1182 }), '1,182');
  assert.equal(cellText({ kind: 'number', value: 999.5, decimals: 1 }), '999.5');
});

test('a table heading italicizes its leading statistic symbol, as the exports do', () => {
  assert.deepEqual(headingRuns('p (two-sided)'), [{ text: 'p', italic: true }, { text: ' (two-sided)', italic: false }]);
  assert.deepEqual(headingRuns('χ²'), [{ text: 'χ²', italic: true }]);
  assert.deepEqual(headingRuns('Mean'), [{ text: 'Mean', italic: false }]);
  assert.deepEqual(headingRuns('Predictor'), [{ text: 'Predictor', italic: false }]);
});

test('italic markers become runs', () => {
  assert.deepEqual(italicRuns('*t*(10) = 2'), [
    { text: 't', italic: true },
    { text: '(10) = 2', italic: false },
  ]);
  assert.deepEqual(italicRuns('*d*<sub>z</sub> = 1'), [
    { text: 'd', italic: true },
    { text: 'z', italic: false, sub: true },
    { text: ' = 1', italic: false },
  ]);
  assert.equal(plainText('*r*<sub>s</sub>(55) = .44'), 'rₛ(55) = .44');
  assert.equal(plainText('*d*<sub>z</sub> = 0.45, η²<sub>G</sub>'), 'dz = 0.45, η²G');
});

test('value labels and missing codes parse, and bad lines are named', () => {
  assert.deepEqual(parseValueLabels('1 = Urban\n2: Rural\n\n').labels, [
    { value: 1, label: 'Urban' },
    { value: 2, label: 'Rural' },
  ]);
  assert.match(parseValueLabels('Urban').error ?? '', /Line 1/);
  assert.match(parseValueLabels('1 = A\n1 = B').error ?? '', /two labels/);
  assert.deepEqual(parseCodes('-99, 9 9').codes, [-99, 9]);
  assert.match(parseCodes('x').error ?? '', /not a number/);
  // A range is refused with a message that says how to type codes, and negative codes still work.
  for (const r of ['90 to 99', '90-99', '90..99', '90 thru 99']) assert.match(parseCodes(r).error ?? '', /separated by commas/);
  assert.deepEqual(parseCodes('-9, -99, 1e-3').codes, [-9, -99, 0.001]);
});

test('messages name a file without its folders', () => {
  assert.equal(fileName('C:\\Users\\someone\\Documents\\study.pstat'), 'study.pstat');
  assert.equal(fileName('/home/someone/report.docx'), 'report.docx');
  assert.equal(fileName('study.pstat'), 'study.pstat');
});

test('a setting is shown without the account name in its paths', () => {
  assert.equal(maskAccount('{ "command": "C:\\\\Users\\\\some one\\\\AppData\\\\x.exe" }'), '{ "command": "C:\\\\Users\\\\•••\\\\AppData\\\\x.exe" }');
  assert.equal(maskAccount('C:\\Users\\someone\\x.exe'), 'C:\\Users\\•••\\x.exe');
  assert.equal(maskAccount('/home/someone/x and /Users/other/y'), '/home/•••/x and /Users/•••/y');
  assert.equal(maskAccount('D:\\Programs\\x.exe'), 'D:\\Programs\\x.exe');
});

test('a folder is shown without the account name', () => {
  assert.equal(withoutAccount('C:\\Users\\someone\\AppData\\Local\\PrismStatistics\\models'), 'your user folder\\AppData\\Local\\PrismStatistics\\models');
  assert.equal(withoutAccount('/home/someone/.local/share/prism'), 'your user folder/.local/share/prism');
  assert.equal(withoutAccount('C:/Users/someone/AppData/Local/org.prism/appdata\\models\\qwen3-4b-q4km'), 'your user folder\\AppData\\Local\\org.prism\\appdata\\models\\qwen3-4b-q4km');
  assert.equal(withoutAccount('D:\\Models'), 'D:\\Models');
});

test('decimal halves round up as written, not as stored in binary', () => {
  assert.equal(fixed(62.415, 2), '62.42');
  assert.equal(fixed(13.124999999999998, 2), '13.13');
  assert.equal(fixed(13.125, 2), '13.13');
  assert.equal(fixed(70.765, 2), '70.77');
  assert.equal(fixed(1.005, 2), '1.01');
  assert.equal(fixed(9.995, 2), '10.00');
  assert.equal(fixed(-2.675, 2), '-2.68');
  assert.equal(fixed(-0.0004, 3), '0.000');
  assert.equal(fixed(1234.5, 0), '1235');
  assert.equal(fixed(1e-12, 2), '0.00');
  assert.equal(num(62.415, 2), '62.42');
});

test('check messages italicize statistic symbols before a comparison or df (PS-59)', () => {
  assert.equal(italicStats('Levene: F(2, 57) = 3.1, p < .05; n = 40 each.'), 'Levene: *F*(2, 57) = 3.1, *p* < .05; *n* = 40 each.');
  assert.equal(italicStats('Tops and dips (p) stay; SD = 1.2'), 'Tops and dips (p) stay; *SD* = 1.2');
  assert.equal(italicStats('Already *p* < .05'), 'Already *p* < .05');
});
