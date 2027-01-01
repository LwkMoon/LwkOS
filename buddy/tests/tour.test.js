// A feature is only finished when he can show it.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { CHAPTERS, STOPS, route, answer, createTour } from '../ui/tour.js';
import { NAMES, allowed } from '../ui/desk.js';
import { want } from '../ui/wants.js';
import { LINES } from '../ui/lines.js';
import { desk } from './desk.js';

const read = (path) => readFileSync(new URL(`../../${path}`, import.meta.url), 'utf8');
const switches = [...read('shell/src/settings.rs').split('pub const SWITCHES')[1].split('];')[0].matchAll(/^ {4}\("(\w+)"/gm)].map((m) => m[1]);
const sorted = (list) => [...list].sort();

test('he carries his whole page with him', () => {
  const carried = [...read('buddy/src/main.rs').split('= page![')[1].split('];')[0].matchAll(/"([^"]+)"/g)].map((m) => m[1]);
  assert.deepEqual(sorted(carried), sorted(readdirSync(new URL('../ui/', import.meta.url))));
});

test('every switch has its stop, and he understands its name', () => {
  assert.ok(switches.length > 40, `${switches.length} switches found`);
  assert.deepEqual(sorted(STOPS.flatMap((s) => s.switches)), sorted(switches));
  assert.deepEqual(sorted(Object.keys(NAMES)), sorted(switches));
  const all = Object.values(NAMES).flat();
  assert.equal(new Set(all).size, all.length, 'two switches share a name');
  for (const [id, names] of Object.entries(NAMES)) for (const n of names) {
    assert.deepEqual(want(`turn on ${n}`)?.words, ['on', id], n);
    assert.deepEqual(want(`Turn the ${n} off.`)?.words, ['off', id], n);
  }
});

test('every key and gesture has its stop', () => {
  const keys = [...read('README.md').matchAll(/^\| ((?:Windows|Control) \+ [^|]+?) \|/gm)].map((m) => m[1]);
  assert.ok(keys.length > 12);
  assert.deepEqual(sorted(STOPS.flatMap((s) => s.keys)), sorted(keys));
  assert.deepEqual(sorted(STOPS.flatMap((s) => s.gestures ?? [])), ['down', 'left', 'right', 'up']);
});

test('the bubble has room for every stop, and nothing needs alt', () => {
  assert.equal(new Set(STOPS.map((s) => s.id)).size, STOPS.length);
  for (const s of STOPS) {
    assert.ok(s.say.split(/\s+/).length <= 42, `${s.id} is too long`);
    assert.equal(s.say, s.say.toLowerCase(), s.id);
    assert.ok(!/\u2014/.test(s.say), s.id);
  }
  assert.ok(route('quick').length <= 23 && route('all').length === STOPS.length);
  assert.deepEqual(route('new', STOPS.slice(1).map((s) => s.id)).map((s) => s.id), [STOPS[0].id]);
  for (const c of CHAPTERS) assert.ok(route(c.id).length > 1, c.id);
});

test('asking him how something works', () => {
  for (const [q, id] of [
    ['how do i take a screenshot?', 'shots'], ['How can I record my screen', 'film'], ['how do i copy text from a picture', 'text'],
    ['where is the clipboard', 'clips'], ['how do i connect to wifi', 'bar'], ['how do i split the screen', 'halves'], ['what is stage manager', 'stage'],
    ['how do i shut down', 'moon'], ['how to type an emoji', 'emoji'], ['how do i switch between apps', 'switching'], ['can i open exe files', 'exe'], ['can i use android apps', 'missing'],
    ['how do i see all my windows', 'glance'], ['how do i close a window', 'closing'], ['how do i change the wallpaper', 'wallpaper'],
  ]) assert.equal(answer(q)?.id, id, q);
  for (const q of ['how do i talk to my mum about it', 'what is the capital of france', 'i took a screenshot', 'how are you', 'explain quantum physics', 'how do i write a good essay about the history of the printing press and who used it first']) assert.equal(answer(q), null, q);
});

test('wishes for the desktop', () => {
  for (const [t, words] of [
    ['night light on', ['night', 'always']], ['turn off night light', ['night', 'off']], ['night light in the evening', ['night', 'evening']],
    ['brighter', ['brighter']], ['make the screen darker', ['darker']], ['record my screen', ['record']], ['pick a color', ['color']],
    ['copy the text from the screen', ['text']], ['make the glass solid', ['glass', 'solid']], ['set my city to new york', ['weather', 'new york']],
    ['mirror my screens', ['screens', 'same']], ['do not disturb', ['on', 'quiet']], ['disable the notch', ['off', 'notch']], ['mute my mic', ['mic']],
  ]) { const w = want(t); assert.deepEqual(w?.words, words, t); assert.ok(LINES[w.say]?.length, w.say); }
  for (const t of ['turn on the oven', 'turn it off', 'turn off the pc', 'the notch is nice']) assert.notEqual(want(t)?.type, 'desk', t);
  assert.ok(!allowed(want('turn off the camera light')) && allowed(want('turn on the camera light')) && allowed(want('turn off the notch')));
});

/** A tour with nothing around it. */
function guided(kind, { notch = { x: 580, y: 0, w: 200, h: 30 } } = {}) {
  const d = desk(), settings = {}, said = [];
  d.notch = notch;
  d.run(3);
  const speech = { active: false, clear() { this.active = false; }, say(t) { said.push(t); this.active = true; } };
  const tour = createTour({ buddy: d.b, speech, talk: { open: false, end() {} }, settings, menu: () => ({ screen: null }), save() {} });
  let now = Date.now();
  const go = (seconds, each) => { for (let i = 0; i < seconds * 3; i++) { d.run(1 / 3); each?.(); tour.tick(now += 333); } };
  tour.start(kind);
  return { d, tour, settings, said, go };
}

test('he goes through all of it and remembers what you saw', () => {
  const g = guided('all');
  for (let i = 0; i < STOPS.length + 2 && g.tour.on; i++) { g.go(9); g.d.b.today.pokes += 1; g.go(1); }
  assert.ok(!g.tour.on && !g.d.b.meeting);
  for (const s of STOPS) assert.ok(g.said.some((t) => t.startsWith(s.say)), `never said ${s.id}`);
  assert.equal(g.tour.fresh, 0);
  assert.equal(g.tour.offer(), null);
});

test('he walks to the thing he talks about, and sees when you did it', () => {
  const g = guided('notch');
  g.go(12);
  assert.ok(Math.abs(g.d.b.x - 680) < 80, `stands at ${g.d.b.x}`);
  g.d.notch = { x: 480, y: 0, w: 400, h: 200 };
  g.go(6);
  assert.ok(g.settings.tour.seen.includes('notch'));
  g.tour.stop();
  assert.ok(!g.tour.on && !g.d.b.meeting);
});

test('he gives up when you are gone', () => {
  const g = guided('quick');
  g.go(260);
  assert.ok(!g.tour.on);
  assert.equal(g.tour.offer(), 'tourAsk');
});
