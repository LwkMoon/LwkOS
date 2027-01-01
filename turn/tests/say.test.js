import assert from 'node:assert/strict';
import { test } from 'node:test';
import { became, less, parts, plain, size, wishes } from '../ui/say.js';

test('sizes', () => {
  assert.deepEqual([size(0), size(999), size(4_100_000), size(99_960_000)], ['0 B', '999 B', '4.1 MB', '100 MB']);
  assert.equal(became(4_100_000, 900_000), '4.1 MB became 900 KB');
  assert.deepEqual([less(4_100_000, 900_000), less(100, 99), less(100, 200), less(0, 5)], ['78% smaller', '', '', '']);
  assert.deepEqual([parts('/a/holiday.final.mov'), parts('/a/.hidden'), parts('/a/Dr. Moon')], [['holiday.final', 'mov'], ['.hidden', ''], ['Dr. Moon', '']]);
  assert.equal(became(100, 200), '100 B became 200 B');
  assert.equal(became(100, null), 'Ready');
});

test('only wishes that change something', () => {
  assert.deepEqual(wishes(['Picture'], 'jpg'), ['quality', 'side', 'turn', 'grey', 'clean']);
  assert.deepEqual(wishes(['Picture'], 'pdf'), []);
  assert.deepEqual(wishes(['Video'], 'mp3'), ['part', 'rate']);
  assert.ok(wishes(['Video'], 'mp4').includes('mute') && !wishes(['Video'], 'gif').includes('mute'));
  assert.deepEqual(wishes(['Pdf'], 'png'), ['dots', 'pages']);
  assert.deepEqual(wishes(['Video', 'Sound'], 'wav'), ['part', 'clean']);
  assert.deepEqual(wishes(['Picture', 'Video'], 'gif'), []);
  assert.deepEqual(wishes([], 'zip'), []);
  assert.deepEqual(plain({ quality: 0, side: 1080, grey: false, part: '', mute: true }), { side: 1080, mute: true });
});
