import test from 'node:test';
import assert from 'node:assert/strict';

test('a pet sleeps and runs when he does', async () => {
  globalThis.Path2D ??= class {};
  const { known, mood } = await import('../ui/pets.js');
  assert.ok(known('cat') && known('none') && !known('dragon'));
  assert.equal(mood({ state: 'sleep', clock: 0.05 }).asleep, true);
  assert.equal(mood({ state: 'sleep', clock: 0.05 }).blink, false);
  assert.ok(mood({ state: 'walk', clock: 0.17 }).hop > 5);
  assert.equal(mood({ state: 'idle', clock: 0.17 }).hop, 0);
});
