// The buttons that open the other Prism apps: which analysis points to which app, and what is said after a press.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ANALYSES } from './analyses';
import { appFor, opened, PRISM_APPS, type AppId } from './prismapps';

test('each app is reached from the analyses it goes further with, and from no others', () => {
  const reached = Object.values(ANALYSES).flatMap((a) => (appFor(a.command) ? [`${a.command}: ${appFor(a.command)}`] : []));
  assert.deepEqual([...new Set(reached)].sort(), ['fleiss: reliability', 'icc: reliability', 'kappa: reliability', 'kripp: reliability', 'meta: meta', 'sem: sem', 'sem_invariance: sem']);
  assert.equal(appFor('power'), 'power');
});

test('what is said names the app, and says how to get one that is not here', () => {
  for (const id of Object.keys(PRISM_APPS) as AppId[]) {
    const { name } = PRISM_APPS[id];
    assert.equal(opened(id, 'app'), `Opening ${name}.`);
    for (const did of ['hub', 'page'] as const) assert.match(opened(id, did), new RegExp(`^${name} isn’t on this computer yet\\. .*Prism Hub.* beside ${name}\\.$`));
  }
});
