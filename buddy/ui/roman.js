// Roman Urdu and Hinglish: "spotify kholo" is "open spotify". Everybody spells it their own way, so
// the words are compared by how they sound. Null means it was something else. No system calls in here.

import { deskWant } from './desk.js';

/** How a word sounds: "aawaaz", "avaz" and "awaz" are one. */
export const sound = (w) => w.toLowerCase().replace(/[^a-z0-9]/g, '')
  .replace(/chh/g, 'ch').replace(/ph/g, 'f').replace(/v/g, 'w').replace(/z/g, 'j').replace(/q/g, 'k').replace(/ee|ea|y(?=.)/g, 'i').replace(/oo|ou/g, 'u').replace(/e(?=i)/g, '').replace(/([kgtdb])h/g, '$1')
  .replace(/(.)\1+/g, '$1').replace(/(?<=.)n$/, '').replace(/(?<=.)h$/, '').replace(/u$/, 'o');

const set = (words) => new Set(words.split(' ').map(sound));
const SAYS = {
  open: set('kholo khol kholdo kholna kholiye kholein chalao chalu chala'), less: set('kam ghatao ghata dheemi dheema dheere ahista aahista halki halka neeche'), more: set('zyada ziada zyaada jyada barhao badhao badha barha tez unchi upar'),
  on: set('on chalu lagao laga chala chalao jala jalao'), off: set('off band bandh bujha bujhao hata hatao'), play: set('chalao chala lagao laga bajao baja sunao suna'), stop: set('roko rok ruko band bandh thehro'),
  phone: set('phone fon mobile mobail'), find: set('dhundo dhoondo dhoondho dhundho dhund dhoond bajao baja ghanti'), show: set('dikhao dikha dikhado dikhana screen skreen iskreen mirror mirar'),
  sound: set('awaz awaaz aavaaz volume sound saund valyum'), song: set('gana gaana gaane ganay song song music miyuzik myusik'), screen: set('screen skreen iskreen brightness roshni light lait'), next: set('agla agli aglay skip iskip next badlo badal change chenj'), prev: set('pichla pichhla pichli pehla pehle wapas'),
};
// Words that only carry the others along.
const SMALL = set('ko ka ki ke se do dou de dena dein dijiye karo kar kardo karna karein kijiye kr krdo lo lena le lijiye zara zra thora thoda thori thodi sa si please plz yaar bhai ye yeh is iss wo woh mera meri mere apna apni app wala wali aap tum ab abhi na hai hey lwk ek aik mein me main pe par kuch koi acha achha achhi');
const NO = set('nahi nahin nai naa na mat nahee');

/** A short Roman Urdu wish in English, or null. */
export function english(text) {
  const all = text.toLowerCase().replace(/[^a-z0-9 ]+/g, ' ').replace(/\bdo not disturb\b/, 'donotdisturb').split(/\s+/).filter(Boolean);
  if (!all.length || all.length > 9) return null;
  const words = all.map((w) => ({ w, s: sound(w) })), has = (kind) => words.some(({ s }) => SAYS[kind].has(s));
  const rest = words.filter(({ s }) => !SMALL.has(s));
  // What is left when the words in `kinds` are gone. Nothing may be left that he did not understand.
  const but = (...kinds) => rest.filter(({ s }) => !kinds.some((k) => SAYS[k].has(s))).map(({ w }) => w);
  const clear = (...kinds) => !but(...kinds).length;
  const number = all.find((w) => /^\d{1,3}$/.test(w));
  if (words.some(({ s }) => NO.has(s)) && !words.every(({ s }) => NO.has(s) || SMALL.has(s))) return null; // "don't open it"
  const last = rest.at(-1)?.w ?? '';
  const wish = words.some(({ s }) => ['kar', 'karo', 'kardo', 'do', 'lo', 'de', 'dena', 'karna', 'kr', 'krdo'].map(sound).includes(s)) || ['open', 'play', 'less', 'more', 'stop', 'off', 'next', 'find', 'show'].some((k) => SAYS[k].has(sound(last)));
  if (!wish) return null;

  if (has('sound')) {
    if (number && but('sound', 'less', 'more').every((w) => w === number || /^(?:percent|parsent|fisad)$/.test(w))) return `volume ${number}`;
    if (has('less') && clear('sound', 'less')) return 'volume down';
    if (has('more') && clear('sound', 'more')) return 'volume up';
    if (has('off') && clear('sound', 'off')) return 'mute';
  }
  if (has('phone') && !has('off')) {
    if (has('find') && clear('phone', 'find')) return 'ring my phone';
    if (has('show') && clear('phone', 'show', 'open', 'on')) return 'show my phone';
  }
  if (has('screen')) {
    if (has('less') && clear('screen', 'less')) return 'darker';
    if (has('more') && clear('screen', 'more')) return 'brighter';
  }
  if (has('song')) {
    if (has('next') && clear('song', 'next', 'play')) return 'next song';
    if (has('prev') && clear('song', 'prev', 'play')) return 'previous song';
    if (has('stop') && clear('song', 'stop')) return 'pause the music';
    if (has('play') && clear('song', 'play')) return 'play music';
  }
  const names = but('open', 'on', 'off').join(' ');
  if (/^(?:screen ?shot|skreen ?shot|iskreen ?shot)$/.test(names)) return 'screenshot';
  if (/^(?:computer|kampyutar|laptop|pc|screen)? ?(?:lock|lok)$/.test(names)) return 'lock';
  if (names.length < 2) return null;
  const thing = names.replace('donotdisturb', 'do not disturb');
  // Every switch he knows in English.
  const turn = has('off') ? `turn off ${thing}` : `turn on ${thing}`;
  if ((has('on') || has('off')) && deskWant(turn)) return turn;
  if (has('open') && !has('off') && names.split(' ').length <= 3) return `open ${thing}`;
  return null;
}
