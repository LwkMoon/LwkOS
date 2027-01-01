// Live mode: Hindi letters in Roman ones, and nothing that starts without a clear yes.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { latin } from '../ui/live.js';

test('hindi letters become roman ones', () => {
  for (const [from, to] of [['नमस्ते', 'namaste'], ['क्या हाल है?', 'kya haal hai?'], ['ठीक है।', 'theek hai.'], ['ज़रा', 'zara'], ['ज़रा', 'zara'], ['हाँ', 'haan'], ['५ बजे', '5 baje'], ['Spotify खोलो', 'Spotify kholo'], ['done.', 'done.']])
    assert.equal(latin(from), to);
});

test('urdu letters are only heard', () => assert.equal(latin('ٹھیک ہے'), ''));

test('the page says what goes to google before the button', () => {
  const page = readFileSync(new URL('../ui/live.js', import.meta.url), 'utf8');
  assert.ok(page.indexOf('go to Google all the time') > 0 && page.indexOf('go to Google all the time') < page.indexOf("? 'Go live'"));
  assert.match(page, /else if \(settings\.liveOk\)/);
});
