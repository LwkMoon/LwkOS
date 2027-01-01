import test from 'node:test';
import assert from 'node:assert/strict';
import { bytes, find, group, keep, long, mood, percent, rate, sort, stateOf, top, tree } from '../ui/sums.js';

const t = (pid, parent, root, name, more = {}) => ({ pid, parent, root, name, start: 1, mine: true, cpu: 1, memory: 1e6, disk: 0, time: 5, threads: 2, nice: 0, state: 'S', ...more });
const look = {
  tasks: [t(10, 5, 10, 'code', { memory: 5e6 }), t(11, 10, 10, 'code', { cpu: 4 }), t(12, 5, 12, 'foot'), t(13, 5, 13, 'foot'), t(14, 13, 13, 'bash'), t(1, 0, 1, 'systemd', { mine: false })],
  groups: { 10: { name: 'Visual Studio Code', id: 'code', icon: 'code', kind: 'app' }, 12: { name: 'Terminal', id: 'foot', icon: 'foot', kind: 'app' }, 13: { name: 'Terminal', id: 'foot', icon: 'foot', kind: 'app' }, 1: { name: 'The base of the system', id: null, icon: null, kind: 'lwkos', why: 'x' } },
};

test('numbers people can read', () => {
  assert.deepEqual([bytes(0), bytes(999), bytes(2048), bytes(5.5 * 2 ** 20), bytes(1.25 * 2 ** 30), bytes(300 * 2 ** 20)], ['0 B', '999 B', '2 KB', '5.50 MB', '1.25 GB', '300 MB']);
  assert.deepEqual([rate(12), rate(2 ** 21), percent(0), percent(0.04), percent(7.25), percent(99.6)], ['0 KB/s', '2.0 MB/s', '0.0%', '0.1%', '7.3%', '100%']);
  assert.deepEqual([long(5), long(125), long(7300), long(90000)], ['5 s', '2 min 5 s', '2 h 1 min', '1 d 1 h']);
});

test('apps with their helpers', () => {
  const g = group(look), code = g.find((r) => r.id === 'code'), term = g.find((r) => r.id === 'foot');
  assert.equal(g.length, 3);
  assert.deepEqual([code.cpu, code.memory, code.parts.length, code.heads.map((h) => h.pid)], [5, 6e6, 2, [10]]);
  assert.deepEqual([term.parts.length, term.heads.length], [3, 2]);
  assert.equal(g.find((r) => r.kind === 'lwkos').mine, false);
});

test('sorted, searched and as a tree', () => {
  assert.deepEqual(sort(group(look), 'cpu', true).map((r) => r.name), ['Visual Studio Code', 'Terminal', 'The base of the system']);
  assert.equal(sort(group(look), 'name', false)[0].name, 'Terminal');
  assert.deepEqual(find(group(look), 'BASH').map((r) => r.id), ['foot']);
  assert.deepEqual(find(look.tasks, '11').map((r) => r.pid), [11]);
  assert.deepEqual(tree(look.tasks, 'cpu', true).map((r) => [r.pid, r.deep]).slice(-6).filter(([, d]) => d), [[11, 1], [14, 1]]);
  const circle = [t(3, 4, 3, 'a'), t(4, 3, 3, 'b')];
  assert.equal(tree(circle, 'cpu', true).length, 2);
});

test('paused only if all of it is', () => {
  assert.equal(stateOf([{ state: 'T' }, { state: 'T' }]), 'paused');
  assert.equal(stateOf([{ state: 'T' }, { state: 'S' }]), '');
});

test('graphs', () => {
  assert.deepEqual([top(5), top(1025), top(9, 8)], [1024, 2048, 16]);
  const l = []; for (let i = 0; i < 10; i++) keep(l, i, 3);
  assert.deepEqual(l, [7, 8, 9]);
});

test('how it goes, in plain words', () => {
  const now = { ...look, cpu: { all: 20, heat: 50 }, memory: { used: 3, total: 8 }, disk: { rooms: [{ at: '/', size: 2e11, free: 1e11 }] }, battery: null }, rows = group(look);
  const say = (more, cpu = 20, was = null) => mood({ ...now, ...more }, rows, cpu, was);
  assert.deepEqual([say({}).head, say({}).say], ['All calm', 'Visual Studio Code works the most right now. Nothing needs your help.']);
  assert.deepEqual([say({}, 60).head, say({}, 95).head], ['Busy', 'Hard at work']);
  assert.match(say({ memory: { used: 7.6, total: 8 } }, 95).say, /^Visual Studio Code takes the most, .* Closing it makes room\.$/);
  assert.equal(say({ battery: { percent: 7, how: 'discharging' } }).head, 'The battery is nearly empty');
  assert.equal(say({ battery: { percent: 7, how: 'charging' } }).head, 'All calm');
  assert.equal(say({ disk: { rooms: [{ at: '/', size: 2e11, free: 1e9 }] } }).head, 'The disk is nearly full');
  // The name does not jump between two that work about the same.
  const two = [{ key: 'a', name: 'A', kind: 'app', cpu: 5 }, { key: 'b', name: 'B', kind: 'app', cpu: 6 }];
  assert.deepEqual([mood(now, two, 20, 'a').who, mood(now, two, 20).who, mood(now, [], 1).who], ['a', 'b', null]);
});
