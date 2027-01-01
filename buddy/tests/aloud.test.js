import assert from 'node:assert/strict';
import { test } from 'node:test';
import { KINDS, LOUD, lessons, whole } from '../ui/aloud.js';
import { LINES } from '../ui/lines.js';
import { trouble } from '../ui/chat.js';

test('whole sentences go out while the answer grows', () => {
  const answer = 'hi there. it is 3.5 gb! want more? yes';
  let at = 0;
  const out = [];
  for (let n = 1; n <= answer.length; n++) { const w = whole(answer.slice(0, n), at); at = w.at; if (w.said) out.push(w.said); }
  out.push(answer.slice(at).trim());
  assert.deepEqual(out, ['hi there.', 'it is 3.5 gb!', 'want more?', 'yes']);
  assert.deepEqual(whole('', 0), { said: '', at: 0 });
});

test('there are five sentences to read, and his name comes first', () => {
  const all = lessons('hey buddy');
  assert.equal(all.length, 5);
  assert.ok(all[0].startsWith('hey buddy'));
  assert.ok(all.every((s) => s.split(' ').length >= 7));
});

test('every choice and every problem has words', () => {
  assert.ok(KINDS.some(([v]) => v === '1.08') && LOUD.some(([v]) => v === '0.7'));
  for (const k of ['askSay', 'askClick', 'askDraft', 'draftHere', 'voiceTry', 'voiceFail', 'whoKnown', 'smallGet', 'smallOn', 'smallUse', 'smallFail', 'smallFull', 'smallBye', 'loneOn', 'loneOff', 'ownOn', 'otherDropped']) assert.ok(LINES[k]?.length, k);
  for (const m of ['out', 'odd', 'gone', 'used', 'busy', 'heavy', 'eyes', 'small', 'address', 'name', 'empty']) assert.ok(LINES[trouble(`other:${m}`)]?.length, m);
});
