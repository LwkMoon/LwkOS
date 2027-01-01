import test from 'node:test';
import assert from 'node:assert/strict';
import { address, APPS, dates, People, readDraft, steps, task, wantsErrand, wantsFind, wantsLook } from '../ui/apps.js';
import { want } from '../ui/wants.js';
import { wantsTranslation } from '../ui/translate.js';

const as = (t) => { const e = wantsErrand(t); return e && `${e.kind} ${e.app}${e.see ? ' see' : ''}`; };

test('writing to people, the way it is said', () => {
  for (const [t, is] of [
    ['open WhatsApp and send a message saying "hello" to Ali', 'chat whatsapp'],
    ['Open WhatsApp and send a message saying hello to this person', 'chat whatsapp see'],
    ['send ali a message on whatsapp that i am late', 'chat whatsapp'],
    ['whatsapp my mom that i\'m on my way', 'chat whatsapp'],
    ['dm lwk.devv on instagram saying nice reel', 'chat instagram'],
    ['message sara on discord and ask if she wants to play', 'chat discord'],
    ['text ali that i\'ll be there at 5', 'chat null'],
    ['send an email to my professor saying that i cannot come to lecture because i\'m sick', 'mail gmail'],
    ['Jarvis', null],
    ['hey lwk, email my professor that I\'m sick today please', 'mail gmail'],
    ['write a polite email to the landlord about the broken heater', 'mail gmail'],
    ['open gmail and write to sam that it works', 'mail gmail'],
    ['reply to this saying yes', 'chat here see'],
    ['write a reply to this email', 'chat here see'],
    ['tweet that lwkos is out', 'post x'],
    ['post on linkedin that i finished my os', 'post linkedin'],
    ['add dentist tomorrow at 5pm to my calendar', 'plan calendar'],
    ['add this to my calendar', 'plan calendar see'],
  ]) assert.equal(as(t), is, t);
});

test('another ai gets a prompt', () => {
  for (const [t, is] of [
    ['Prompt Claude to build a website', 'ask claude'],
    ['open claude and prompt claude to build a website for my shop', 'ask claude'],
    ['tell claude code to make a snake game', 'ask code'],
    ['ask chatgpt how to learn piano', 'ask chatgpt'],
    ['open chatgpt and ask for a meal plan', 'ask chatgpt'],
    ['write me a good prompt for a logo with a moon', 'ask claude'],
  ]) assert.equal(as(t), is, t);
  const how = task('ask', 'claude');
  assert.ok(/Never just repeat the wish/.test(how) && /Do not write the code/.test(how));
});

test('everything else stays what it was', () => {
  for (const t of ['hi', 'what is claude', 'open whatsapp', 'open claude', 'open discord', 'tell me a joke', 'how do i mail a letter', 'the email app is slow', 'text size bigger', 'write a poem about rain', 'whatsapp is not working', 'remind me in 20 min to text ali', 'send me a postcard', 'post office hours', 'make it louder', 'tell me about x']) assert.equal(wantsErrand(t), null, t);
});

test('searching needs no thinking', () => {
  assert.equal(wantsFind('search youtube for lofi beats').link, 'https://www.youtube.com/results?search_query=lofi%20beats');
  assert.equal(wantsFind('find a desk lamp on amazon').app, 'amazon');
  assert.equal(wantsFind('play blinding lights on spotify').what, 'blinding lights');
  assert.equal(wantsFind('google how tall is k2?').app, 'google');
  for (const t of ['google drive', 'find my essay', 'play the music', 'search for it']) assert.equal(wantsFind(t), null, t);
});

test('he looks when it is about the screen, and only then', () => {
  for (const t of ['How can I checkmate in one here?', 'what\'s the best move', 'do all my homework for me', 'solve this', 'what does this mean', 'what is this', 'explain this error', 'what\'s on my screen?', 'is this a scam', 'answer all of these', 'summarize this', 'what is this error about', 'which one is right', 'fix this', 'what should i click', 'look at this', 'help me with this']) assert.ok(wantsLook(t), t);
  for (const t of ['hi', 'what is a black hole', 'how are you', 'what is this song', 'record my screen', 'do you like cats', 'this is nice', 'i did my homework', 'what\'s the weather', 'lock the screen', 'make the screen darker', 'pick a color on the screen', 'take a picture of my screen', 'tell me a story']) assert.ok(!wantsLook(t), t);
  // These belong to somebody else, who is asked first.
  assert.ok(wantsTranslation('translate this') && want('what is this song'));
});

test('what his brain wrote', () => {
  assert.deepEqual(readDraft('ok {"to":"Ali","title":"","text":"hi\u2014there"} bye'), { to: 'Ali', title: '', text: 'hi, there', where: '', start: '', end: '' });
  for (const bad of ['', 'no', '{"to":"x"}', '{"text": 5}', '{']) assert.equal(readDraft(bad), null, bad);
  assert.equal(dates('2027-01-05T17:00', ''), '20270105T170000/20270105T180000');
  assert.equal(dates('2027-01-05', ''), '20270105/20270106');
  assert.equal(dates('2027-01-05', '2027-01-07'), '20270105/20270108');
  assert.equal(dates('tomorrow'), '');
});

test('addresses', () => {
  assert.equal(address('phone', '+92 300 123-4567'), '923001234567');
  assert.equal(address('phone', '0300 1234567'), null);
  assert.equal(address('mail', 'a@b.co'), 'a@b.co');
  for (const bad of ['a@b', 'a b@c.de', 'a@b.de, c@d.ef', 'a@b.de\nBcc: x@y.zz', '<a@b.de>']) assert.equal(address('mail', bad), null, bad);
  assert.equal(address('user', 'https://instagram.com/lwk.devv/'), 'lwk.devv');
  assert.equal(address('user', '../x'), null);
  const p = new People(null);
  p.keep('my professor', 'gmail', 'a@b.co'); p.keep('Professor', 'whatsapp', '923001234567');
  assert.deepEqual([p.names, p.at('My Professor', 'gmail'), p.last('professor')], [['my professor'], 'a@b.co', 'whatsapp']);
  p.drop('my professor');
  assert.equal(p.list.length, 0);
});

test('nothing is sent without being seen in the right window first', () => {
  for (const [app, a] of Object.entries(APPS)) {
    if (a.kind === 'find' || app === 'code') continue;
    const d = { app, who: 'ali', title: 't', text: 'hello there', send: true, window: '{1}' };
    for (const press of [true, false]) {
      const { list, mine } = steps(d, press), verbs = list.map((s) => s[0]);
      const enter = verbs.lastIndexOf('keys');
      assert.equal(mine === 'him', list.at(-1)[0] === 'keys' && list.at(-1)[1] === 'enter', app);
      if (mine === 'him') assert.equal(list[enter - 1][0], 'sees', `${app} looks before it sends`);
      if (!press && app !== 'here') assert.ok(!verbs.includes('type') && !verbs.includes('keys'), app);
      if (mine === 'him' && app !== 'here') assert.ok(verbs.includes('front'), app);
    }
  }
  // Too long for a link: then it is typed, or copied.
  const long = steps({ app: 'claude', text: 'x '.repeat(5000) }, true);
  assert.ok(long.list[0][1] === 'https://claude.ai/new' && long.list.some((s) => s[0] === 'type'));
  assert.ok(steps({ app: 'claude', text: 'x '.repeat(5000) }, false).copy);
});
