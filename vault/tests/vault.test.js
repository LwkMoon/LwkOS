import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { LETTERS, NUMBERS, SIGNS, below, make } from '../ui/make.js';
import { bytes, code, read } from '../ui/codes.js';

test('the page is packed whole', () => {
  const main = readFileSync(new URL('../src/main.rs', import.meta.url), 'utf8');
  for (const file of readdirSync(new URL('../ui/', import.meta.url))) assert.ok(main.includes(`../ui/${file}"`), file);
});

test('passwords of every kind', () => {
  const seen = new Set();
  for (let i = 0; i < 300; i++) {
    const w = make({ long: 20, numbers: true, signs: true });
    assert.equal(w.length, 20);
    for (const kind of [LETTERS, NUMBERS, SIGNS]) assert.ok([...w].some((l) => kind.includes(l)));
    seen.add(w);
  }
  assert.equal(seen.size, 300);
  assert.match(make({ long: 12, numbers: false, signs: false }), /^[a-zA-Z]{12}$/);
  assert.equal(make({ long: 2 }).length, 8);
});

test('each number is as likely as the others', () => {
  // What is over the last whole round is thrown again.
  const give = [4294967295, 7];
  assert.equal(below(10, (a) => { a[0] = give.shift(); }), 7);
});

test('codes like in the standard', async () => {
  const ascii = (n) => [...'1234567890'.repeat(7)].slice(0, n).map((c) => c.charCodeAt(0));
  const of = (n, hash) => ({ key: new Uint8Array(ascii(n)), hash, digits: 8, period: 30 });
  for (const [t, one, two, five] of [[59, '94287082', '46119246', '90693936'], [1111111109, '07081804', '68084774', '25091201'], [20000000000, '65353130', '77737706', '47863826']]) {
    assert.equal((await code(of(20, 'SHA-1'), t)).code, one);
    assert.equal((await code(of(32, 'SHA-256'), t)).code, two);
    assert.equal((await code(of(64, 'SHA-512'), t)).code, five);
  }
  assert.equal((await code(of(20, 'SHA-1'), 59)).left, 1);
});

test('addresses for codes', () => {
  assert.deepEqual([...bytes('jbsw y3dp')], [...'Hello'].map((c) => c.charCodeAt(0)));
  const r = read('otpauth://totp/Moon:me?secret=JBSWY3DPEHPK3PXP&issuer=Moon&period=60&digits=8&algorithm=SHA256');
  assert.ok(r.period === 60 && r.digits === 8 && r.hash === 'SHA-256' && r.key.length === 10);
  assert.ok(read('otpauth://totp/a?secret=JBSWY3DP&digits=x').digits === 6);
  for (const bad of ['', 'otpauth://hotp/a?secret=JBSWY3DP', 'otpauth://totp/a?secret=1', 'otpauth://totp/a']) assert.equal(read(bad), null, bad);
});
