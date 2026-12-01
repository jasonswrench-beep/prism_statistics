// Data View's one-case form (ACC-03): what a screen reader hears for each kind of value.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spoken } from './components/CaseForm';
import type { VariableInfo } from './types';

const v = (over: Partial<VariableInfo> = {}): VariableInfo => ({ id: 1, name: 'g', label: '', measure: 'nominal', type: 'numeric', value_labels: [{ value: 1, label: 'Agree' }, { value: -99, label: 'No answer' }], missing_values: [-99], empty: 0, ...over });

test('values are read with their labels, and missing values say which kind', () => {
  assert.deepEqual(spoken(v(), 1), { value: '1 (Agree)', status: '' });
  assert.deepEqual(spoken(v(), 2), { value: '2', status: '' });
  assert.deepEqual(spoken(v(), null), { value: '', status: 'missing (empty)' });
  assert.deepEqual(spoken(v(), { missing: -99 }), { value: '-99 (No answer)', status: 'missing (a missing-value code)' });
  assert.deepEqual(spoken(v({ type: 'text' }), 'North'), { value: 'North', status: '' });
});
