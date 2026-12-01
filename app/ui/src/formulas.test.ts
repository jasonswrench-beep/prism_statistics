// Compute Variable's function list matches the functions the engine reads, and random draws are spotted as it spots them.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { drawsRandom, FUNCTIONS } from './formulas';

test('every function the formula language has is listed, with an example that uses it', () => {
  const rust = readFileSync(new URL('../../../crates/prism-api/src/rexpr.rs', import.meta.url), 'utf8');
  const line = rust.split('\n').find((l) => l.startsWith('const FUNCTIONS'));
  assert.ok(line, 'the R export lists the formula functions');
  const engine = [...line!.matchAll(/"([a-z0-9.]+)"/g)].map((m) => m[1]).filter((n) => n !== 'c');
  const listed = new Set(FUNCTIONS.map((f) => f.name));
  assert.deepEqual(engine.filter((n) => !listed.has(n)), [], 'functions the engine has but the list lacks');
  for (const f of FUNCTIONS) assert.ok(f.example.includes(`${f.name}(`), `${f.name}'s example uses it`);
  assert.equal(new Set(FUNCTIONS.map((f) => f.name)).size, FUNCTIONS.length);
});

test('random draws are found outside quoted text and backtick names only', () => {
  assert.equal(drawsRandom('round(rnorm(100, 15))'), true);
  assert.equal(drawsRandom('runif () < .5'), true);
  assert.equal(drawsRandom('ifelse(g == "rnorm(1)", 1, 0)'), false);
  assert.equal(drawsRandom('`rpois(1)` + 1'), false);
  assert.equal(drawsRandom('myrnorm(2)'), false);
  assert.equal(drawsRandom('score * 2'), false);
});
