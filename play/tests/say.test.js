import test from 'node:test';
import assert from 'node:assert/strict';
import { brief, long, places, shown, stars, when } from '../ui/say.js';

const g = (name, more = {}) => ({ name, from: 'Steam', last: 0, played: 0, star: false, hidden: false, ...more });

test('times as people say them', () => {
  assert.deepEqual([long(0), long(29), long(60), long(3540), long(3600), long(36e5)], ['', '', '1 minute', '59 minutes', '1 hour', '1,000 hours']);
  const now = new Date(2027, 0, 1, 12).getTime() / 1000;
  assert.deepEqual([when(0, now), when(now - 60, now), when(now - 86400, now), when(now - 5 * 86400, now), when(now - 200 * 86400, now)], ['', 'today', 'yesterday', '5 days ago', 'in June 2026']);
  assert.deepEqual([brief(g('a'), now), brief(g('a', { played: 7200, last: now }), now)], ['Not played yet', '2 hours, today']);
});

test('what is in front', () => {
  const all = [g('Zelda'), g('Alan'), g('Portal', { last: 5 }), g('Half-Life', { star: true }), g('Old', { hidden: true }), g('Moon World', { from: 'Minecraft' })];
  assert.deepEqual(shown(all).map((x) => x.name), ['Half-Life', 'Portal', 'Alan', 'Moon World', 'Zelda']);
  assert.deepEqual(shown(all, 'half life').map((x) => x.name), ['Half-Life']);
  assert.deepEqual(shown(all, 'halflife').map((x) => x.name), ['Half-Life']);
  assert.deepEqual(shown(all, '', 'Minecraft').map((x) => x.name), ['Moon World']);
  assert.deepEqual(shown(all, '', '', true).map((x) => x.name), ['Old']);
  assert.deepEqual(places(all), ['Steam', 'Minecraft']);
});

test('a game without a picture has its own stars', () => {
  assert.deepEqual(stars('Pinball'), stars('Pinball'));
  assert.notDeepEqual(stars('Pinball'), stars('Pinball 2'));
  for (const [x, y, r] of ['', 'a', 'Night Chess', '月'].flatMap(stars)) assert.ok(x >= 24 && x <= 186 && y >= 20 && y <= 190 && r >= 2);
});
