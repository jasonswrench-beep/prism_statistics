import { test } from 'node:test';
import assert from 'node:assert/strict';
import { hiddenParagraphs, type RecordState } from './record';
import { pathsFrom } from './format';

test('template paragraphs stay hidden until each result is interpreted, only when asked', () => {
  const results = [{ id: 1 }, { id: 2 }, { id: 3 }];
  const off: RecordState = { entries: [], hide_generated: false, interpreted: [] };
  assert.deepEqual([...hiddenParagraphs(off, results)], []);
  assert.deepEqual([...hiddenParagraphs({ ...off, hide_generated: true, interpreted: [2] }, results)], [1, 3]);
  assert.deepEqual([...hiddenParagraphs(null, results)], []);
});

test('typed paths are one to a line, quotes and blank lines dropped', () => {
  assert.deepEqual(pathsFrom(' D:\a.sav \n\n"D:\My files\b.dta"\r\n'), ['D:\a.sav', 'D:\My files\b.dta']);
});
