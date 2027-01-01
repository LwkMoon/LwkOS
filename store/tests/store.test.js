import test from 'node:test';
import assert from 'node:assert/strict';
import { bytes, button, KINDS, LIKED, size } from '../ui/lists.js';
import { reach } from '../ui/reach.js';

test('sizes, both ways', () => {
  assert.deepEqual([0, 999, 1500, 253089711, 3.2e9].map(size), ['0 B', '999 B', '1.5 kB', '253 MB', '3.2 GB']);
  assert.equal(size(null), '');
  assert.equal(bytes('598.8 MB'), 598.8e6);
  assert.equal(bytes('12 bytes'), 12);
  assert.equal(bytes('1.5 GiB'), 1.5 * 1024 ** 3);
  assert.equal(bytes('?'), null);
});

test('one button says it all', () => {
  assert.deepEqual(button('a', false, false), { word: 'Get', does: 'get' });
  assert.deepEqual(button('a', true, false), { word: 'Open', does: 'open' });
  assert.deepEqual(button('a', true, true), { word: 'Update', does: 'update' });
  assert.equal(button('a', false, false, { what: 'get', state: 'runs', percent: 37.5 }).word, '37%');
  assert.equal(button('a', false, false, { what: 'get', state: 'waits', percent: 0 }).does, 'stop');
  assert.equal(button('a', true, false, { what: 'remove', state: 'runs', percent: 0 }).does, null);
  assert.deepEqual(button('lwk.maker.code', false, false, { what: 'get', state: 'runs', percent: 12 }), { word: '12%', does: null, part: 12 });
  assert.equal(button('a', false, false, { what: 'get', state: 'failed', percent: 80 }).word, 'Get');
});

test('what an app may do, in plain words', () => {
  const say = (t) => reach(t).map((r) => r.text);
  assert.deepEqual(say('[Application]\nname=x\n[Context]\nshared=network;ipc;\nsockets=x11;wayland;pulseaudio;\ndevices=dri;\nfilesystems=xdg-download;xdg-run/pipewire-0;\n'),
    ['Can read and change your downloads', 'Uses the internet', 'Plays sound, and could listen to the microphone']);
  assert.match(reach(null)[0].text, /Not in a box/);
  assert.deepEqual(say(''), ['Only gets files that you pick', 'Has no internet']);
  const all = reach('[Context]\nshared=network;\nsockets=x11;\ndevices=all;\nfilesystems=host:ro;home;!~/x;\n[Session Bus Policy]\norg.freedesktop.Flatpak=talk\n');
  assert.equal(all[0].text, 'Can read all your files');
  assert.equal(all.filter((r) => r.wide).length, 5);
});

test('the front page has no app twice', () => {
  assert.equal(new Set(LIKED).size, LIKED.length);
  assert.equal(new Set(KINDS.map((k) => k[0])).size, KINDS.length);
  for (const id of LIKED) assert.match(id, /^[\w-]+(\.[\w-]+){2,}$/);
});
