import test from 'node:test';
import assert from 'node:assert/strict';
import { bars, lines, parse, sleeps } from '../ui/past.js';

test('what came in between two looks', () => {
  const p = parse('100 a 1000 10 80 0\n400 a 1500 30 79 0\nnonsense\n700 a 200 5 78 0\n1000 b 900 9 77 1\n1300 b 901 9 - 1\n');
  assert.deepEqual(p.map((x) => x.down), [0, 500, 0, 900, 1]);
  assert.deepEqual(p.map((x) => x.up), [0, 20, 0, 9, 0]);
  assert.deepEqual([p[0].percent, p[3].cable, p[4].percent], [80, true, null]);
  assert.deepEqual(parse(''), []);
});

test('the battery has no line while the PC was off', () => {
  const p = parse('1000 a 0 0 80 0\n1300 a 0 0 79 0\n9000 a 0 0 60 0\n9300 a 0 0 - 1\n');
  const l = lines(p, 1000, 11000);
  assert.deepEqual(l.map((x) => x.length), [2, 1]);
  assert.deepEqual([l[0][0].x, l[0][0].y, l[1][0].x], [0, 0.8, 0.8]);
  assert.deepEqual(lines(p, 20000, 30000), []);
});

test('every hour and every day has its place', () => {
  const now = new Date(2027, 0, 9, 15, 20).getTime() / 1000, day = bars([{ at: now - 60, down: 5, up: 1 }, { at: now - 3600, down: 7, up: 0 }, { at: now - 9e5, down: 99, up: 9 }], 1, now);
  assert.equal(day.length, 24);
  assert.deepEqual([day[23].down, day[22].down, day.reduce((n, b) => n + b.down, 0)], [5, 7, 12]);
  assert.equal(new Date(day[23].from * 1000).getHours(), 15);
  const week = bars([{ at: now, down: 1, up: 2 }, { at: now - 86400, down: 3, up: 4 }], 7, now);
  assert.deepEqual([week.length, week[6].down, week[5].up, new Date(week[0].from * 1000).getDate()], [7, 1, 4, 3]);
});

test('how well it slept', () => {
  const s = sleeps('0 28800 823 791 0\n30000 30100 790 790 0\n40000 43600 700 600 0\n50000 53600 600 900 1\n60000 63600 - - 0\n');
  assert.deepEqual(s.map((x) => x.used), [null, null, 10, 3.2]);
  assert.deepEqual(s.map((x) => x.much), [false, false, true, false]);
  assert.equal(s[3].long, 28800);
});
