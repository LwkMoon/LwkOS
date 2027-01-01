import { studio } from '../ui/studio.js';
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { OTHERS } from '../ui/licenses.js';
import { INKS, PLACES, SETS, ago, day, find, hour, long, rainbow, room, rows, told, turnOf } from '../ui/places.js';

const read = (path) => readFileSync(new URL(path, import.meta.url), 'utf8');
const rust = read('../../shell/src/settings.rs');
const labels = new Map([...rust.split('pub const SWITCHES')[1].split('];')[0].matchAll(/\("(\w+)", "([^"]+)", /g)].map((m) => [m[1], m[2]]));
const label = (row) => row.label ?? labels.get(row.name);

test('every switch of the desktop is here once', () => {
  const mine = rows().filter((r) => r.kind === 'switch').map((r) => r.name);
  assert.ok(labels.size > 40);
  for (const name of labels.keys()) assert.equal(mine.filter((m) => m === name).length, 1, name);
  for (const r of rows().filter((r) => r.kind === 'switch')) {
    assert.ok(label(r), `${r.name} has a name`);
    assert.ok(rust.includes(`"${r.name}" => &mut self.${r.name}`), r.name);
  }
});

test('every row can be drawn, and every page opens something the program knows', () => {
  const main = read('../ui/main.js'), program = read('../src/main.rs');
  const drawn = main.split('const ROWS = {')[1].split('\n};')[0];
  for (const kind of new Set(rows().map((r) => r.kind))) assert.match(drawn, new RegExp(`\\n  ${kind}: `), kind);
  for (const r of rows().filter((r) => r.kind === 'open')) assert.ok(program.includes(`"${r.what}"`), r.what);
  assert.equal(new Set(PLACES.map((p) => p.id)).size, PLACES.length);
});

test('every page is in one group, and the small desktop is all of our own words', () => {
  assert.deepEqual(SETS.flatMap((s) => s[2]).sort(), PLACES.map((p) => p.id).sort());
  const look = { wall: null, glass: 'bend', icons: 'theme', left: true, halo: true, stars: true, notch: true, bar: true };
  const seen = ['bend', 'frost', 'solid'].map((glass) => studio({ ...look, glass }));
  assert.equal(new Set(seen).size, 3);
  for (const s of [...seen, studio({ ...look, wall: 2, icons: 'original', left: false })]) assert.doesNotMatch(s, /undefined|null|NaN/);
  assert.match(studio({ ...look, wall: 2 }), /icon\/2"/);
});

test('everybody who made a part is named with terms and a page', () => {
  const all = OTHERS.flatMap((g) => g[1]);
  assert.ok(all.length > 40);
  assert.equal(new Set(all.map((a) => a[0])).size, all.length);
  for (const [name, what, terms, text, home] of all) {
    assert.ok(what && terms, name);
    assert.match(home, /^https:\/\/\S+$/, name);
    assert.match(text, /^[a-zA-Z0-9.+\/-]*$/, name);
  }
});

test('the search finds what people call it', () => {
  const first = (text) => label(find(text, label)[0] ?? {});
  assert.equal(first('seconds'), 'Seconds');
  assert.equal(first('urdu'), 'Languages');
  assert.equal(first('lock'), 'Lock it now');
  assert.equal(first('wallpaper'), 'Wallpaper');
  assert.match(first('night warm'), /armer|warm/i);
  assert.equal(find('no such thing at all', label).length, 0);
  assert.deepEqual(find('  ', label), []);
});

test('numbers for people', () => {
  assert.deepEqual([hour('7'), hour('0730'), hour('19.30'), hour('24:00'), hour('x')], ['07:00', '07:30', '19:30', null, null]);
  assert.deepEqual([room(16 * 1024 ** 3, 1024), room(8246337208, 1024), room(238e9), room(512e6), room(0)], ['16 GB', '7.7 GB', '238 GB', '512 MB', '']);
  assert.deepEqual([long(5), long(60), long(3700), long(90000 + 86400)], ['a moment', '1 minute', '1 hour, 1 minute', '2 days, 1 hour']);
});

test('the rainbow goes round', () => {
  for (const turn of [0, 35, 120, 217, 300]) assert.ok(Math.abs(turnOf(rainbow(turn)) - turn) <= 1, String(turn));
  assert.match(rainbow(359), /^#[0-9a-f]{6}$/);
  assert.equal(turnOf('#c0c0c0'), null);
  assert.ok(INKS.every(([name, c]) => name && (c === '' || /^#[0-9a-f]{6}$/.test(c))));
});

test('what an app may do is one sentence', () => {
  const names = { internet: 'Internet', files: 'Your files' }, may = (net, files) => ({ may: [{ what: 'internet', on: net }, { what: 'files', on: files, more: 'Music, Downloads' }] });
  assert.equal(told(may(true, true), names), 'May use: internet, Music, Downloads.');
  assert.equal(told(may(true, false), names), 'May use: internet. Not: Music, Downloads.');
  assert.equal(told(may(false, false), names), 'All of it is switched off.');
});

test('copies of the system have a day', () => {
  assert.deepEqual([day('2027-01-03_14-05'), day('2027-12-24_09-30-12'), day('no')], ['3 January, 14:05', '24 December, 09:30', 'no']);
  assert.deepEqual([ago(100, 130), ago(0, 3700), ago(0, 300)], ['just now', '1 hour ago', '5 minutes ago']);
});

test('nothing in the texts is unclear', () => {
  for (const r of rows()) assert.doesNotMatch(`${label(r)} ${r.more}`, /\u2014|undefined|\bAlt\b/);
});
