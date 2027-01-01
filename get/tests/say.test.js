import assert from 'node:assert/strict';
import { test } from 'node:test';
import { choices, lines, long, order, size, state, time } from '../ui/say.js';

test('numbers are said like people say them', () => {
  assert.deepEqual([0, 999, 1000, 1550, 99_960_000, 2_500_000_000].map(size), ['0 B', '999 B', '1 KB', '1.6 KB', '100 MB', '2.5 GB']);
  assert.deepEqual([5, 65, 120, 3000, 7300, 1e6, Infinity].map(time), ['5 s', '1 min 5 s', '2 min', '50 min', '2 h 1 min', 'more than a day', '']);
  assert.deepEqual([0, 65, 3750].map(long), ['', '1:05', '1:02:30']);
  assert.deepEqual([4320, 2160, 1080, 360].map(lines), ['8K', '4K', '1080p', '360p']);
});

test('a download says what it does', () => {
  const j = { state: 'runs', kind: 'file', got: 5e6, size: 1e7, speed: 1e6, wires: 16, word: '' };
  assert.equal(state(j), '5 MB of 10 MB · 1 MB/s · 5 s left · 16 connections');
  assert.equal(state({ ...j, size: 0, wires: 1 }), '5 MB · 1 MB/s');
  assert.equal(state({ ...j, word: 'Joining picture and sound' }), 'Joining picture and sound · 5 MB');
  assert.equal(state({ state: 'done', size: 1e6, host: 'a.de' }), '1 MB · a.de');
});

test('what runs is on top, and the newest of the rest', () => {
  const j = (id, s, ended = 0) => ({ id, state: s, ended });
  assert.deepEqual(order([j(1, 'done', 5), j(2, 'waits'), j(3, 'runs'), j(4, 'done', 9), j(5, 'waits')]).map((x) => x.id), [3, 2, 5, 4, 1]);
  assert.equal(choices([2160, 1440, 1080, 720, 480, 360, 240, 144].map((l) => ({ lines: l }))).at(-1).lines, 240);
});
