import test from 'node:test';
import assert from 'node:assert/strict';
import { english, sound } from '../ui/roman.js';
import { want } from '../ui/wants.js';

test('however you spell it, it sounds the same', () => {
  for (const [a, b] of [['aawaaz', 'awaz'], ['avaaz', 'awaz'], ['thodi', 'thodee'], ['gaana', 'gana'], ['zyaada', 'zyada'], ['kholoo', 'kholo']]) assert.equal(sound(a), sound(b), `${a} ${b}`);
});

test('the short wishes of Roman Urdu', () => {
  const all = {
    'spotify kholo': 'open spotify', 'Spotify khol do.': 'open spotify', 'yaar chrome kholo zara': 'open chrome', 'vs code chalao': 'open vs code',
    'awaz kam karo': 'volume down', 'aavaaz thodi kam karo': 'volume down', 'volume barhao': 'volume up', 'awaz 30 kar do': 'volume 30', 'awaz band kar do': 'mute',
    'ye gana skip karo': 'next song', 'agla gana lagao': 'next song', 'pichla gana chalao': 'previous song', 'gana roko': 'pause the music', 'gaana band karo': 'pause the music', 'yaar kuch acha sa gana lagao': 'play music',
    'screenshot le lo': 'screenshot', 'laptop lock kar do': 'lock', 'computer lock karo': 'lock', 'screen ki light kam karo': 'darker', 'brightness zyada karo': 'brighter',
    'fps counter on karo': 'turn on fps counter', 'notifications band kar do': 'turn off notifications', 'living wallpaper band karo': 'turn off living wallpaper', 'do not disturb on kar do': 'turn on do not disturb',
  };
  for (const [said, means] of Object.entries(all)) assert.equal(english(said), means, said);
  for (const said of Object.keys(all)) assert.ok(want(said), `he does "${said}" without a brain`);
});

test('what he does not fully understand goes to his brain', () => {
  for (const said of ['wifi band karo', 'spotify mat kholo', 'awaz kyun kam hai', 'mujhe bees minute baad yaad dilana ke ammi ko phone karna hai', 'aaj mausam kaisa hai', 'ali ko message karo ke main late aaunga',
    'mera laptop itna slow kyun hai', 'chrome band kar do', 'do you like this song', 'the sound of music', 'what should i do next', 'turn the page', 'i want to lock in and study', 'screen time', 'ye gana bohat acha hai', '']) assert.equal(english(said), null, said);
});
