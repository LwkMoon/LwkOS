// Live mode: he listens all the time, sees what you let him see, and does things while you go on talking.
import { invoke, listen } from './host.js';
import { FACES, THINKING } from './chat.js';
import { line } from './lines.js';
import { level } from './errands.js';

export const SEES = [['window', 'One window'], ['screen', 'Everything'], ['voice', 'Nothing']];
export const MAY = [['none', 'Only talk'], ['look', 'Look'], ['use', 'Use my apps']];
export const VOICES = [['own', 'His own'], ['google', 'Google\'s']];

const SIGNS = { 'अ': 'a', 'आ': 'aa', 'इ': 'i', 'ई': 'ee', 'उ': 'u', 'ऊ': 'oo', 'ए': 'e', 'ऐ': 'ai', 'ओ': 'o', 'औ': 'au', 'ऑ': 'o', 'ऋ': 'ri', 'क': 'k', 'ख': 'kh', 'ग': 'g', 'घ': 'gh', 'ङ': 'n', 'च': 'ch', 'छ': 'chh', 'ज': 'j', 'झ': 'jh', 'ञ': 'n',
  'ट': 't', 'ठ': 'th', 'ड': 'd', 'ढ': 'dh', 'ण': 'n', 'त': 't', 'थ': 'th', 'द': 'd', 'ध': 'dh', 'न': 'n', 'प': 'p', 'फ': 'ph', 'ब': 'b', 'भ': 'bh', 'म': 'm', 'य': 'y', 'र': 'r', 'ल': 'l', 'व': 'w', 'श': 'sh', 'ष': 'sh', 'स': 's', 'ह': 'h',
  'ऑ': 'o' };
const DOTTED = { 'क': 'q', 'ख': 'kh', 'ग': 'gh', 'ज': 'z', 'ड': 'r', 'ढ': 'rh', 'फ': 'f' };
const MARKS = { 'ा': 'a', 'ि': 'i', 'ी': 'i', 'ु': 'u', 'ू': 'oo', 'े': 'e', 'ै': 'ai', 'ो': 'o', 'ौ': 'au', 'ॉ': 'o', 'ृ': 'ri', 'ं': 'n', 'ँ': 'n', 'ः': 'h' };

// In the middle of a word they are written longer: haal, theek.
const LONG = { 'ा': 'aa', 'ी': 'ee' };

/** Hindi letters in Roman ones. Urdu letters leave the vowels out, so they can't be read: then it is empty. */
export function latin(text) {
  if (/[\u0600-\u06ff\u0750-\u077f\ufb50-\ufdff\ufe70-\ufeff]/.test(text)) return '';
  return text.normalize('NFD').replace(/।/g, '.').replace(/[\u0900-\u097f]+/g, (word) => {
    const c = [...word];
    let out = '';
    for (let i = 0; i < c.length; i++) {
      // A dot below makes another letter of it.
      const dot = c[i + 1] === '\u093c', sound = dot ? DOTTED[c[i]] ?? SIGNS[c[i]] : SIGNS[c[i]];
      if (sound && /[\u0915-\u0939]/.test(c[i])) {
        if (dot) i++;
        // A letter without a mark has an "a" behind it, except at the end and where it is cut off.
        const next = c[i + 1];
        out += sound + (next !== undefined && !MARKS[next] && next !== '\u094d' ? 'a' : '');
      } else out += sound ?? (c[i + 1] === undefined ? undefined : LONG[c[i]]) ?? MARKS[c[i]] ?? (/[\u0966-\u096f]/.test(c[i]) ? String(c[i].charCodeAt(0) - 0x966) : '');
    }
    return out;
  });
}

export function createLive({ buddy, speech, talk, settings, menu, save, aloud, wake }) {
  let on = false, starting = false, windows = [], pick = null, said = '', place = '', busy = 0, blind = false;
  const sees = () => settings.liveSees ?? 'window';
  const own = () => settings.liveVoice !== 'google' && aloud().there;

  async function look() {
    windows = await invoke('windows') ?? [];
    if (!windows.some((w) => w.id === pick)) pick = (windows.find((w) => w.front) ?? windows.find((w) => !w.hidden) ?? windows[0])?.id ?? null;
    menu().refresh();
  }

  async function start() {
    if (on || starting) return;
    if (!talk.menu().freeKey) return talk.pickFree();
    const window = windows.find((w) => w.id === pick);
    if (sees() === 'window' && !window) { await look(); if (!pick) return speech.say(line('liveNoWindow'), true); return start(); }
    starting = true; blind = false; said = ''; menu().close(true);
    if (talk.waiting) talk.interrupt();
    if (buddy.state === 'sleep') buddy.wake(null);
    talk.end();
    wake();
    place = sees() === 'window' ? window.title || window.app : sees() === 'screen' ? 'everything' : 'only your voice';
    speech.say(line('liveStarts'), true);
    aloud().forced = own();
    aloud().warm();
    try {
      await invoke('live_start', { access: level(settings.freeAccess, settings.asks), sees: sees(), window: pick ?? '', theirs: !own(), loud: Number(settings.loud), over: !!settings.liveOver });
    } catch (e) { ended(String(e)); }
    save();
  }

  function ended(why) {
    const was = on || starting;
    on = starting = false; busy = 0; said = '';
    buddy.listening = false;
    if (!was) return;
    wake();
    speech.clear();
    speech.say(line({ bye: 'liveBye', alone: 'liveAlone', nomic: 'noMic', offline: 'liveCut', cut: 'liveCut', key: 'freeFail', missing: 'freeFail', used: 'liveUsed' }[why] ?? 'liveNot'));
    setTimeout(() => { if (!on) aloud().forced = false; }, 6000);
    save();
  }

  const live = {
    get on() { return on; },
    get busy() { return on || starting; },
    /** For the notch, for as long as it runs. */
    get sign() { return on || starting ? `live ${busy ? 'working' : place.slice(0, 30)}` : ''; },
    /** "go live" */
    local(text) { if (!/^(?:(?:go|start|turn on) live(?: mode)?|live mode(?: on| chalu karo| shuru karo)?)[.!]?$/i.test(text.trim())) return null; setTimeout(() => live.chose('live'), 50); return line('liveOpens'); },
    menu() { return { live: on ? 'on' : '' }; },
    start, look,
    stop() { if (on || starting) { invoke('live_stop'); ended('bye'); } },
    type(text) { said = ''; invoke('live_say', { text }); },

    chose(kind, value) {
      if (kind === 'live') { if (on || starting) live.stop(); else if (value === 'off') return true; else if (settings.liveOk) look().then(start); else { look(); menu().open('live'); } }
      else if (kind === 'golive') { settings.liveOk = true; start(); }
      else if (kind === 'livesees') { settings.liveSees = value; look(); }
      else if (kind === 'livewindow') pick = value;
      else if (kind === 'livemay') settings.freeAccess = value;
      else if (kind === 'livevoice') settings.liveVoice = value;
      else if (kind === 'liveover') settings.liveOver = !settings.liveOver;
      else return false;
      save();
      return true;
    },

    pages: {
      live: (_, __, { el, note, group, row, act, turn, choice }) => {
        if (on || starting) return ['Live mode', [
          note(`He listens, and he sees: ${place}.`),
          group(row('pause', 'End it', act('live'))),
          note('Say "bye", press Windows key, Shift and Space, or click the red light in the notch. Take the mouse and he lets go of it at once.')]];
        const key = talk.menu().freeKey;
        return ['Live mode', [
          note('You talk, he does it, and you can go on talking meanwhile. Like a friend who sits next to you.'),
          choice('What he sees', 'livesees', sees(), SEES),
          sees() !== 'window' ? null : windows.length
            ? group(...windows.slice(0, 5).map((w) => row('', w.title || w.app, act(`livewindow:${w.id}`, true), { side: w.id === pick ? 'this one' : '' })))
            : note('No window is open. Open the one he should see first.'),
          choice('What he may do', 'livemay', settings.freeAccess ?? 'none', MAY),
          el('p', { className: 'warn', textContent: 'While it is on, your voice and what he sees go to Google all the time. With a free key Google may use it to make its products better, and people there may see it. So keep private things out of sight.' }),
          el('button', { className: 'next', textContent: key ? 'Go live' : 'Get the free Gemini key first', onclick: act('golive') }),
          note('Windows with passwords are never sent. The notch shows a red light the whole time, and it ends by itself after four quiet minutes.'),
          group(row('gear', 'Voice and headphones', turn('livemore'), { more: true }))]];
      },
      livemore: (_, __, { note, group, row, act, choice }) => ['Voice and headphones', [
        aloud().there ? choice('Which voice', 'livevoice', settings.liveVoice ?? 'own', VOICES) : note('He talks with one of Google\'s voices. For his own, get it first: habits and settings, talk out loud, his voice.'),
        aloud().there ? note('His own voice starts a moment later. Google\'s is faster, and better at Urdu.') : null,
        group(row('', 'I wear headphones', act('liveover', true), { on: !!settings.liveOver })),
        note('With headphones you can talk over him. Without them he waits until he has finished, or he would hear himself.')]],
    },
  };

  listen('live', ({ payload: { kind, text } }) => {
    if (kind === 'off') return ended(text);
    if (!on && !starting) return;
    if (kind === 'on') { starting = false; on = true; buddy.listening = false; buddy.feel(FACES.surprised, 3); speech.say(line('liveOn')); save(); }
    else if (kind === 'heard') { said = ''; if (!speech.typing) buddy.feel(FACES.neutral ?? THINKING, 2); }
    else if (kind === 'said') {
      if (!said) speech.say(' ', true);
      said += text;
      const shown = latin(said).trim();
      // What can't be written in Roman letters is only heard.
      if (shown) speech.stream(shown);
    } else if (kind === 'turn') { if (said && latin(said).trim()) speech.finish(); else if (said) speech.clear(); speech.keep = false; said = ''; }
    else if (kind === 'interrupted') { said = ''; speech.clear(); }
    else if (kind === 'step') { busy++; buddy.feel(THINKING, 20); }
    else if (kind === 'did') busy = Math.max(0, busy - 1);
    else if (kind === 'blind' && !blind) { blind = true; place = 'only your voice'; speech.say(line('liveBlind')); }
  });
  listen('grabbed', () => { if (on) { buddy.feel(FACES.surprised, 4); speech.say(line('grabbed')); } });

  return live;
}
