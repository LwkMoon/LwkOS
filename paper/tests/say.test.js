import assert from 'node:assert/strict';
import { test } from 'node:test';
import { between, dragged, hex, joined, lines, moved, named, nearest, pages, text, thin } from '../ui/say.js';

const WORDS = [[10, 10, 30, 20, 'The', 1], [35, 9, 60, 20, 'moon', 1], [10, 25, 40, 35, 'rose', 2], [300, 10, 330, 20, 'apart', 3]];

test('words are found and taken', () => {
  assert.equal(nearest(WORDS, 40, 15), 1);
  assert.equal(nearest(WORDS, 200, 30), 2);
  assert.equal(nearest([], 1, 1), -1);
  const some = between(WORDS, 2, 0);
  assert.equal(text(some), 'The moon\nrose');
  assert.deepEqual(lines(some), [[10, 9, 60, 20], [10, 25, 40, 35]]);
  assert.deepEqual(between(WORDS, -1, 2), []);
});

test('pages are read and moved', () => {
  assert.deepEqual(pages('1-3, 7, 2', 9), [0, 1, 2, 6]);
  assert.deepEqual([pages('', 3), pages('3-', 4), pages('-2', 4)], [[0, 1, 2], [2, 3], [0, 1]]);
  assert.deepEqual([pages('x', 3), pages('9', 3), pages('-', 3)], [null, null, null]);
  assert.deepEqual(moved(5, [3, 1], 0), [1, 3, 0, 2, 4]);
  assert.deepEqual(moved(5, [0], 5), [1, 2, 3, 4, 0]);
  assert.deepEqual(moved(5, [1, 2], 2), [0, 1, 2, 3, 4]);
});

test('boxes follow the hand', () => {
  assert.deepEqual(dragged([10, 10, 30, 20], '', 5, -5), [15, 5, 35, 15]);
  assert.deepEqual(dragged([10, 10, 30, 20], 'se', 20, 0, true), [10, 10, 50, 30]);
  assert.deepEqual(dragged([10, 10, 30, 20], 'nw', 100, 100), [22, 12, 30, 20]);
  assert.deepEqual(dragged([10, 10, 30, 20], 'e', 10, 99), [10, 10, 40, 20]);
});

test('lines by hand get lighter', () => {
  const straight = Array.from({ length: 50 }, (_, i) => [i, i * 2]);
  assert.deepEqual(thin(straight), [[0, 0], [49, 98]]);
  const bent = [...straight, ...Array.from({ length: 50 }, (_, i) => [50 + i, 98 - i])];
  assert.ok(thin(bent).length <= 4);
});

test('looks are joined', () => {
  assert.equal(hex('rgb(233, 162, 61)'), '#e9a23d');
  const a = { size: 1 };
  assert.deepEqual(joined([{ text: 'a', look: a }, { text: 'b', look: { size: 1 } }, { text: '', look: {} }, { text: 'c', look: { size: 2 } }]), [{ text: 'ab', look: a }, { text: 'c', look: { size: 2 } }]);
  assert.deepEqual([named('Bill.PDF', ' signed'), named('x', '')], ['Bill signed.pdf', 'x.pdf']);
});
