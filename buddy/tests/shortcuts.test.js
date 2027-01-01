import test from 'node:test';
import assert from 'node:assert/strict';
import { Book, clockTime, learned, showTime, step, unclear, wantsShortcut } from '../ui/shortcuts.js';
import { task, wantsTranslation } from '../ui/translate.js';
import { NAMES } from '../ui/desk.js';

test('he understands the lines of a shortcut, and says which he does not', () => {
  for (const [t, type] of [['open visual studio code', 'open'], ['Turn on do not disturb.', 'desk'], ['volume 30', 'volume'], ['wait 5 seconds', 'wait'], ['say lets go', 'say'], ['focus 50', 'focus'], ['pause', 'tune'], ['glass solid', 'desk'], ['night light on', 'desk'], ['screenshot', 'shot']]) assert.equal(step(t)?.type, type, t);
  for (const t of ['make me a sandwich', 'focus 0', 'find the essay pdf', '']) assert.equal(step(t), null, t);
  assert.deepEqual(unclear('open spotify\n\nbark\nvolume 30\nmeow'), [3, 5]);
});

test('times the way people write them', () => {
  for (const [t, n] of [['9:00', 540], ['at 9 pm', 1260], ['12 am', 0], ['12pm', 720], ['21.30', 1290], ['every day at 7:05', 425]]) assert.equal(clockTime(t), n, t);
  for (const t of ['25:00', '9:75', '13 pm', 'noonish', '']) assert.equal(clockTime(t), null, t);
  assert.equal(showTime(425), '07:05');
});

test('the book keeps, changes and forgets', () => {
  const b = new Book([{ name: 'Work Mode', steps: 'open spotify', at: 540 }, { nonsense: 1 }, null]);
  assert.equal(b.list.length, 1);
  assert.ok(b.get('work mode!'));
  b.put({ name: 'deep work', steps: 'focus 50', at: null }, 'Work Mode');
  assert.deepEqual([b.list.length, b.get('work mode'), b.get('Deep Work').steps], [1, null, 'focus 50']);
  assert.equal(b.put({ name: '!!!', steps: 'x' }), null);
  assert.equal(b.put({ name: 'empty', steps: ' \n ' }), null);
  b.drop('deep work');
  assert.equal(b.list.length, 0);
});

test('by the clock: once a day, and never hours late', () => {
  const b = new Book([{ name: 'morning', steps: 'open spotify', at: 540 }]), at = (h, m, d = 4) => new Date(2027, 0, d, h, m);
  assert.equal(b.due(at(8, 59)).length, 0);
  assert.equal(b.due(at(9, 3)).length, 1);
  assert.equal(b.due(at(9, 4)).length, 0);
  assert.equal(b.due(at(13, 0, 5)).length, 0);
  assert.equal(new Book(JSON.parse(JSON.stringify(b.list))).due(at(9, 4)).length, 0, 'also after a restart');
});

test('show him once', () => {
  const before = { switches: { quiet: false, stage: false }, glass: 'bend', night: 'off', power: 'normal', volume: 60, apps: ['terminal'] };
  const after = { switches: { quiet: true, stage: false }, glass: 'solid', night: 'evening', power: 'quiet', volume: 30, apps: ['terminal', 'terminal', 'spotify'], called: Object.fromEntries(Object.entries(NAMES).map(([id, n]) => [id, n[0]])) };
  const steps = learned(before, after);
  assert.deepEqual(steps, ['turn on do not disturb', 'glass solid', 'night light in the evening', 'battery saver', 'volume 30', 'open terminal', 'open spotify']);
  assert.deepEqual(unclear(steps.join('\n')), []);
  assert.deepEqual(learned(before, { ...before }), []);
  // Whatever he writes down he also understands.
  for (const [, names] of Object.entries(NAMES)) for (const on of ['on', 'off']) assert.ok(step(`turn ${on} ${names[0]}`), names[0]);
});

test('talking about shortcuts', () => {
  const b = new Book([{ name: 'work mode', steps: 'focus 50' }]);
  assert.equal(wantsShortcut('Work mode!', b).run.name, 'work mode');
  assert.equal(wantsShortcut('start work mode', b).run.name, 'work mode');
  assert.deepEqual(wantsShortcut('watch me', b), { watch: true });
  assert.deepEqual(wantsShortcut("that's it, call it gaming", b), { save: 'gaming' });
  assert.deepEqual(wantsShortcut('call it gaming', b), { save: 'gaming' });
  assert.deepEqual(wantsShortcut('save my apps as morning', b), { apps: 'morning' });
  for (const t of ['i love my work', 'mode', 'open spotify']) assert.equal(wantsShortcut(t, b), null, t);
});

test('what to translate', () => {
  assert.deepEqual(wantsTranslation('translate this'), { into: null });
  assert.deepEqual(wantsTranslation('Translate this to urdu.'), { into: 'Urdu' });
  assert.deepEqual(wantsTranslation('translate "good night" to Hindi'), { text: 'good night', into: 'Hindi' });
  assert.deepEqual(wantsTranslation('how do you say thank you in turkish?'), { text: 'thank you', into: 'Turkish' });
  for (const t of ['translate this to klingon', 'what is love', 'what is the best phone in 2027']) assert.equal(wantsTranslation(t), null, t);
  assert.match(task('Urdu', 'English'), /into Urdu\. If it already is Urdu, translate it into English/);
});
