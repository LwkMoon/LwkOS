import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { LIVE, NAMES, STOPS, beside, calm, gone, keys, look, told } from '../ui/guide.js';

const rest = { screen: [0, 0, 1366, 768], top: 30, dock: [483, 700, 400, 58], notch: [588, 0, 190, 32], open: null, desk: 'a', wide: false, up: true, views: false, windows: [] };
const window = (app, more = {}) => ({ app, x: 152, y: 30, width: 1062, height: 660, front: true, hidden: false, ...more });
const live = (id) => LIVE.find((s) => s.id === id);

test('every stop has a name in the guide, and no name is left over', () => {
  assert.deepEqual(Object.keys(NAMES).sort(), STOPS.map((s) => s.id).sort());
  assert.equal(new Set(Object.values(NAMES)).size, STOPS.length);
  for (const s of STOPS) assert.ok(NAMES[s.id].length <= 32 && !told(s).includes('poke me'), s.id);
});

test('what you try is noticed, and nothing else is', () => {
  const did = (id, ...states) => { const note = {}; let yes = false; for (const s of states) yes = live(id).did(rest, { ...rest, ...s }, note); return yes; };
  assert.ok(did('dock', { windows: [window('lwkexplorer')] }) && !did('dock', { windows: [window('foot')] }));
  assert.ok(did('buttons', { wide: true }) && !did('buttons', {}));
  assert.ok(did('launcher', { open: 'launcher' }) && !did('launcher', { open: 'moon' }));
  assert.ok(did('notch', { notch: [463, 0, 440, 190] }) && !did('notch', {}));
  assert.ok(did('glance', { views: true }, { views: false }) && !did('glance', { views: true }) && !did('glance', {}));
  assert.ok(did('desktops', { desk: 'b' }, { desk: 'a' }) && !did('desktops', { desk: 'b' }));
  assert.ok(did('shots', { open: 'shot' }, {}) && !did('shots', { open: 'shot' }));
  assert.ok(did('moon', { open: 'moon' }) && did('bar', { open: 'center' }) && did('store', { windows: [window('lwkstore')] }));
  for (const s of LIVE) {
    assert.equal(!!s.turn, !!s.did, s.id);
    for (const id of s.seen) assert.ok(NAMES[id], id);
    assert.ok(!/\u2014|\balt\b/i.test(s.head + s.text), s.id);
  }
});

test('a stop is left out where it makes no sense', () => {
  assert.ok(!live('buttons').when(rest) && live('buttons').when({ ...rest, windows: [window('lwkexplorer')] }));
  assert.ok(live('aside').when({ ...rest, wide: true }) && !live('aside').when(rest));
  assert.ok(!live('bar').when({ ...rest, top: 0 }) && !live('notch').when({ ...rest, notch: null }));
  assert.ok(gone({ open: 'shot' }) && gone({ views: true }) && !gone(rest) && calm({ open: 'launcher' }) && !calm(rest));
});

test('the card never covers what it talks about', () => {
  const card = [500, 270], over = ([x, y, w, h], [a, b]) => x < a + card[0] && a < x + w && y < b + card[1] && b < y + h;
  for (const [W, H] of [[1366, 768], [1920, 1080], [1280, 720]]) {
    const s = { ...rest, screen: [0, 0, W, H], dock: [W / 2 - 200, H - 68, 400, 58], notch: [W / 2 - 95, 0, 190, 32], windows: [window('lwkexplorer')] };
    for (const stop of LIVE) {
      const spot = stop.spot?.(s), at = beside(spot, card, [W, H]);
      assert.ok(at[0] >= 0 && at[1] >= 0 && at[0] + card[0] <= W && at[1] + card[1] <= H, `${stop.id} leaves the screen`);
      if (spot) assert.ok(!over(spot, at), `${stop.id} on ${W}x${H}`);
    }
  }
});

test('the search finds what people ask for', () => {
  const first = (t) => look(t)[0]?.id;
  for (const [t, id] of [['wifi', 'bar'], ['screenshot', 'shots'], ['side by side', 'halves'], ['pdf', 'paper'], ['emoji', 'emoji'], ['update', 'updates']]) assert.equal(first(t), id, t);
  assert.ok(look('zebra crossing').length === 0 && look('', 'dock').length > 3);
  assert.deepEqual(keys({ keys: ['Control + Windows + K'] }), ['Control', 'Windows', 'K']);
});

test('the page only uses parts that are there', () => {
  const page = readFileSync(new URL('../ui/hello.js', import.meta.url), 'utf8') + readFileSync(new URL('../ui/hello.html', import.meta.url), 'utf8');
  const program = readFileSync(new URL('../src/hello.rs', import.meta.url), 'utf8');
  for (const [, name] of page.matchAll(/invoke\('(\w+)'/g)) assert.ok(program.includes(`"${name}"`), name);
});

// KWin asks the first menu entry it finds for his program what he may do.
test('every menu entry of his lets him see and use the mouse', () => {
  const folder = new URL('../data/', import.meta.url);
  for (const file of readdirSync(folder).filter((f) => f.endsWith('.desktop'))) {
    const text = readFileSync(new URL(file, folder), 'utf8');
    if (!/^Exec=(?:\/usr\/bin\/)?lwkbuddy/m.test(text)) continue;
    assert.match(text, /^X-KDE-DBUS-Restricted-Interfaces=.*ScreenShot2/m, file);
    assert.match(text, /^X-KDE-Wayland-Interfaces=.*fake_input/m, file);
  }
});
