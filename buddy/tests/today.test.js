import test from 'node:test';
import assert from 'node:assert/strict';
import { asked, diagnose } from '../ui/checkup.js';
import { brief, isDue, wantsBrief } from '../ui/brief.js';

const well = { busy: 12, hog: { name: 'foot', percent: 3 }, memory: { all: 8000, free: 5000 }, eater: { name: 'opera', mb: 900 }, heat: 55, wear: 88, net: 'full', failed: [], crashed: [] };
const fine = { battery: 80, plugged: false, free_gb: 60, total_gb: 120 };

test('he finds what is wrong and says the worst first', () => {
  assert.deepEqual(diagnose(well, fine), []);
  const first = (c, h) => diagnose({ ...well, ...c }, { ...fine, ...h })[0];
  assert.match(first({ memory: { all: 8000, free: 500 }, eater: { name: 'opera', mb: 4096 } }).more, /opera, 4\.0 gb/);
  assert.match(first({ busy: 96, hog: { name: 'kwin_wayland', percent: 60 } }).more, /the windows/);
  assert.match(first({ net: 'none' }).text, /no internet/);
  assert.match(first({ heat: 97 }).text, /hot, 97/);
  assert.equal(first({}, { free_gb: 2 }).fix, 'disk');
  assert.match(first({ wear: 41 }).text, /41%/);
  assert.match(first({ failed: ['a.service', 'b.service'] }).text, /2 parts/);
  const all = diagnose({ ...well, net: 'none', memory: { all: 8000, free: 100 }, crashed: ['foot'] }, fine);
  assert.deepEqual(all.map((f) => f.weight), [...all.map((f) => f.weight)].sort((a, b) => b - a));
  assert.equal(all.length, 3);
  // Nothing known is nothing wrong.
  assert.deepEqual(diagnose({ hog: null, eater: null, heat: null, wear: null, net: null }, { battery: null, total_gb: 0 }), []);
});

test('he knows when you ask about the pc', () => {
  for (const t of ['Why is my laptop so slow?', 'my pc is so slow', 'what makes my laptop slow?', 'why is my computer so loud']) assert.equal(asked(t), 'slow', t);
  for (const t of ['fix my pc', 'what\'s wrong with my laptop', 'is everything ok?', 'why is my wifi not working', 'checkup']) assert.equal(asked(t), 'check', t);
  for (const t of ['why is the sky blue', 'fix my essay', 'what is wrong with people']) assert.equal(asked(t), null, t);
});

test('the day in one bubble', () => {
  const now = new Date(2027, 0, 4, 8, 30).getTime(), h = (n) => new Date(2027, 0, 4, n).getTime();
  const sky = { temp: 21, words: 'clear', high: 27, wet: 16 };
  const full = brief({ now, sky, city: 'karachi', reminders: [{ at: h(17), text: 'call mum' }, { at: h(12), text: 'send the file' }, { at: h(7), text: 'gone' }, { at: h(48) }], health: { battery: 22, plugged: false } });
  assert.match(full, /^good morning\. 21\u00b0 in karachi, clear\. 27\u00b0 at most today\. rain around 4 pm/);
  assert.ok(full.includes('12 pm: send the file, 5 pm: call mum.') && !full.includes('gone') && full.endsWith('battery is at 22%.'), full);
  assert.match(brief({ now, sky, city: 'boston', fahrenheit: true }), /70\u00b0 in boston, clear\. 81\u00b0/);
  assert.match(brief({ now, reminders: [{ at: h(33), text: 'dentist' }] }), /tomorrow at 9 am: dentist/);
  assert.match(brief({ now }), /the day is yours/);
  for (const t of ['brief me', 'What\'s today?', 'daily brief', 'how does my day look?']) assert.ok(wantsBrief(t), t);
  assert.ok(!wantsBrief('today i went to the zoo'));
  assert.ok(isDue('2027-01-03', now) && !isDue('2027-01-04', now) && !isDue(undefined, h(3)));
});
