import test from 'node:test';
import assert from 'node:assert/strict';
import { Buddy, DOCK } from '../ui/brain.js';
import { REST } from '../ui/draw.js';
import { change, picture, rest } from '../ui/pace.js';

const desk = { monitors: [{ full: { x: 0, y: 0, w: 1366, h: 768 }, work: { x: 0, y: 0, w: 1366, h: 728 } }], windows: [], idle_ms: 0 };
const seated = () => {
  const b = new Buddy({ random: () => 0.5 });
  b.k = 0.58; b.stay = true; b.x = 900; b.y = 700; b.world = desk;
  for (let i = 0; i < 300; i++) b.step(0.016, { cursor: { x: 20, y: 20 }, down: false, ride: null, hour: 12 });
  b.emote = null; b.wait = 1e6; b.nextChat = 1e6; b.blink = 1e6; b.blinkT = 0;
  return b;
};

test('a new picture only when an eye could tell', () => {
  const at = picture(REST, 0.58);
  assert.equal(change(at, picture({ ...REST, sy: 1.001, tilt: 0.002, lookX: 0.05 }, 0.58)), 0);
  for (const seen of [{ sy: 1.02 }, { tilt: 0.05 }, { lookX: 0.6 }, { lid: 1 }, { mouth: 'cat' }, { prop: 'star' }, { hat: 0.1 }, { lhx: -28 }, { step: 0.5 }]) assert.ok(change(at, picture({ ...REST, ...seen }, 0.58)), JSON.stringify(seen));
  assert.equal(change(at, picture({ ...REST, lhx: -28 }, 0.58)), 2);
  assert.equal(change(null, at), 2);
  // Big screens show smaller movements.
  assert.ok(change(picture(REST, 2), picture({ ...REST, lhx: -30.6 }, 2)));
  assert.ok(!change(at, picture({ ...REST, lhx: -30.8 }, 0.58)));
});

test('sitting still needs only a few pictures a second', () => {
  const b = seated();
  let was = null, n = 0, big = 0;
  for (let i = 0; i < 200; i++) {
    b.step(0.05, { cursor: { x: 20, y: 20 }, down: false, ride: null, hour: 12 });
    const now = picture(b.look(), b.k);
    const c = change(was, now);
    if (c) n++;
    if (was && c > 1) big++;
    was = now;
  }
  assert.equal(b.state, 'idle');
  assert.ok(n >= 8 && n <= 60, `${n} pictures in 10 seconds`); // he still visibly breathes
  assert.equal(big, 0, 'breathing is not moving')
});

test('when nothing goes on he sits perfectly still, and only blinks', () => {
  const b = seated(), at = (x, y) => ({ cursor: { x, y }, down: false, ride: null, hour: 12 });
  const count = (seconds, s) => {
    let was = picture(b.look(), b.k), n = 0;
    for (let i = 0; i < seconds * 20; i++) { b.step(0.05, s(i)); const now = picture(b.look(), b.k); if (change(was, now)) n++; was = now; }
    return n;
  };
  assert.ok(!b.hushed);
  count(20, () => at(20, 20));
  assert.ok(b.hushed);
  assert.equal(count(30, () => at(20, 20)), 0);
  assert.deepEqual(rest(b, { still: 9000 }), { min: 100, max: 1000 });
  b.blink = 0.3;
  assert.equal(rest(b, { still: 9000 }).max, 300, 'up in time to blink');
  assert.ok(rest(b, { still: 9000, near: true }).min < 20);
  b.blink = 1e6;
  assert.ok(count(5, (i) => at(880 + i % 9 * 3, 650)) > 8, 'he wakes up when your hand comes close');
  assert.ok(!b.hushed);
});

test('a question he holds up does not keep him moving', () => {
  for (const what of ['alert', 'asking', 'chatting', 'attentive', 'meeting']) {
    const b = seated(), s = { cursor: { x: 20, y: 20 }, down: false, ride: null, hour: 12 };
    for (let i = 0; i < 400; i++) b.step(0.05, s);
    assert.ok(b.hushed);
    b[what] = true;
    b.feel({ lid: 0.02, mouth: 'wobble', tilt: -0.08 }, 1e6);
    b.step(0.05, s);
    if (what !== 'meeting') assert.ok(b.stirredAt === b.clock, `${what} wakes him`);
    for (let i = 0; i < 400; i++) b.step(0.05, s);
    assert.ok(b.hushed, what);
    let was = picture(b.look(), b.k), n = 0;
    for (let i = 0; i < 1200; i++) { b.step(0.05, s); const now = picture(b.look(), b.k); if (change(was, now)) n++; was = now; }
    assert.equal(n, 0, `${what}: ${n} pictures in a minute`);
    assert.deepEqual(rest(b, { still: 9000 }), { min: 100, max: 1000 });
  }
});

test('how long he holds still', () => {
  const b = seated();
  assert.deepEqual(rest(b, { still: 1000 }), { min: 80, max: 200 });
  assert.deepEqual(rest(b, { still: 0 }), { min: 80, max: 80 });
  assert.ok(rest(b, { still: 1000, near: true }).min < 20, 'quick when you come close');
  assert.equal(rest(b, { busy: true }), 24);
  b.blink = 0.05;
  assert.ok(rest(b, { still: 1000 }).max <= 50, 'wakes up in time to blink');
  b.blinkT = 0.1;
  assert.equal(rest(b, { still: 1000 }), 32);
  b.blinkT = 0; b.blink = 9;
  b.carried = true;
  assert.equal(rest(b, { still: 1000 }), 0, 'keeps up with the window he sits on');
  b.carried = false;
  b.feel({}, 3); b.t = 9;
  assert.equal(rest(b, { still: 1000 }), 24, 'a new face shows at once');
  b.emote = null; b.feltAt = -1;
  b.go('sleep'); b.world = { ...desk, idle_ms: 600_000 };
  assert.ok(rest(b, { still: 1000 }).max <= 250, 'never longer than one step can catch up on');
  assert.ok(rest(b, { still: 0, near: true }).max >= 100, 'a mouse lying next to him does not keep him up');
  b.go('air');
  assert.equal(rest(b), 0);
  b.go('walk'); b.goal = { x: 10 };
  assert.equal(rest(b), 24);
  b.goal.run = true;
  assert.equal(rest(b), 0);
});

test('wherever he wants to go along the dock, he gets there and sits down', () => {
  for (const wide of [381, 700, 1290]) {
    const at = (1366 - wide) / 2, dock = { id: DOCK, x: at, y: 700, w: wide, h: 57 };
    for (const from of [60, 1300, 683]) for (const out of [true, false]) for (let to = 40; to < 1330; to += 9) {
      const b = new Buddy({ random: () => 0.5 });
      b.k = 0.58; b.meeting = true;
      b.world = { monitors: [{ full: { x: 0, y: 0, w: 1366, h: 768 }, work: { x: 0, y: 30, w: 1366, h: 738 } }], windows: [dock], idle_ms: 0 };
      b.x = from; b.stand();
      b.goal = { x: to, floor: true, out, brisk: true };
      b.go('walk');
      let t = 0;
      for (; t < 40 && (b.state !== 'idle' || b.goal); t += 0.03) b.step(0.03, { cursor: { x: 20, y: 20 }, down: false, ride: b.ground?.id ? dock : null, hour: 12 });
      assert.equal(b.state, 'idle', `from ${from} to ${to}, a dock of ${wide}, out ${out}`);
      assert.ok(Math.abs(b.x - to) < 70, `from ${from} to ${to}, a dock of ${wide}, out ${out}: he is at ${b.x}`);
    }
  }
});
