// Your own shortcuts: a name, and what should happen, one wish per line, in the words you would use with him.
// Or show him once: he looks at what is different afterwards. No brain needed.
import { invoke } from './host.js';
import { line } from './lines.js';
import { want } from './wants.js';

const MOST = 30, STEPS = 12;
export const PLAIN = (t) => t.toLowerCase().replace(/[^\p{L}\p{N}' ]+/gu, ' ').replace(/\s+/g, ' ').trim();

/** One line of a shortcut: a wish, "wait 3", "say ...", "focus 25", or null when he doesn't get it. */
export function step(text) {
  const t = text.trim().replace(/[.!]+$/, '');
  let m;
  if ((m = t.match(/^wait(?: for)? (\d{1,3})(?: ?s(?:ec(?:onds?)?)?)?$/i))) return { type: 'wait', seconds: Math.min(600, Number(m[1])) };
  if ((m = t.match(/^say (.{1,200})$/i))) return { type: 'say', text: m[1] };
  if ((m = t.match(/^focus(?: for)? (\d{1,3})(?: ?min(?:utes?)?)?$/i)) && Number(m[1])) return { type: 'focus', minutes: Math.min(240, Number(m[1])) };
  const w = want(t);
  // Cleaning up and searching need you, so they can't run by themselves.
  return w && !['find', 'disk', 'song', 'top', 'love'].includes(w.type) ? w : null;
}

/** Lines he does not understand, counted from 1. */
export const unclear = (text) => text.split('\n').map((l, i) => [l.trim(), i + 1]).filter(([l]) => l && !step(l)).map(([, i]) => i);

/** "9:00", "at 9 pm" or "21.30" as minutes, or null. */
export function clockTime(text) {
  const m = text.trim().toLowerCase().match(/^(?:at |every day at )?(\d{1,2})(?:[:.](\d\d))? ?(am|pm)?$/);
  if (!m) return null;
  let h = Number(m[1]); const min = Number(m[2] ?? 0);
  if (m[3] ? h < 1 || h > 12 : h > 23) return null;
  if (m[3]) h = (h % 12) + (m[3] === 'pm' ? 12 : 0);
  return min < 60 ? h * 60 + min : null;
}
export const showTime = (n) => `${String(Math.floor(n / 60)).padStart(2, '0')}:${String(n % 60).padStart(2, '0')}`;

export class Book {
  constructor(saved) {
    this.list = (Array.isArray(saved) ? saved : []).filter((s) => typeof s?.name === 'string' && typeof s.steps === 'string').slice(0, MOST)
      .map((s) => ({ name: s.name.slice(0, 40), steps: s.steps.slice(0, 2000), at: Number.isInteger(s.at) && s.at >= 0 && s.at < 1440 ? s.at : null, ran: typeof s.ran === 'string' ? s.ran : '' }));
  }

  get(name) { const n = PLAIN(name); return this.list.find((s) => PLAIN(s.name) === n) ?? null; }

  /** Adds one, or changes the one with that name. */
  put({ name, steps, at = null }, was = null) {
    const clean = name.trim().slice(0, 40), lines = steps.split('\n').map((l) => l.trim()).filter(Boolean).slice(0, STEPS).join('\n');
    if (!PLAIN(clean) || !lines) return null;
    const now = { name: clean, steps: lines, at, ran: '' }, old = this.get(was ?? clean) ?? this.get(clean);
    if (old) Object.assign(old, now);
    else if (this.list.length >= MOST) return null;
    else this.list.push(now);
    return this.get(clean);
  }

  drop(name) { this.list = this.list.filter((s) => PLAIN(s.name) !== PLAIN(name)); }

  /** What should run now by the clock. Each once a day, and not hours later when the laptop opens again. */
  due(now) {
    const day = now.toLocaleDateString('en-CA'), min = now.getHours() * 60 + now.getMinutes();
    const all = this.list.filter((s) => s.at !== null && s.ran !== day && min >= s.at && min < s.at + 10);
    all.forEach((s) => { s.ran = day; });
    return all;
  }
}

/** What is different between two looks at the PC, as steps. */
export function learned(before, after) {
  const steps = [];
  for (const [name, on] of Object.entries(after.switches ?? {})) if (before.switches?.[name] !== undefined && before.switches[name] !== on) steps.push(`turn ${on ? 'on' : 'off'} ${after.called?.[name] ?? name}`);
  if (after.glass !== before.glass) steps.push(`glass ${after.glass}`);
  if (after.night !== before.night) steps.push(after.night === 'evening' ? 'night light in the evening' : `night light ${after.night === 'always' ? 'on' : 'off'}`);
  if (after.power !== before.power) steps.push({ quiet: 'battery saver', normal: 'normal power', fast: 'full power' }[after.power]);
  if (after.volume != null && before.volume != null && Math.abs(after.volume - before.volume) > 2) steps.push(`volume ${after.volume}`);
  const had = [...before.apps ?? []];
  for (const app of after.apps ?? []) { const i = had.indexOf(app); if (i >= 0) had.splice(i, 1); else if (!steps.includes(`open ${app}`)) steps.push(`open ${app}`); }
  return steps;
}

/** What you say about shortcuts: { run }, { watch }, { save }, { apps }, { open }, or null. */
export function wantsShortcut(text, book) {
  const t = PLAIN(text);
  let m;
  if (/^(?:open |show )?(?:my )?shortcuts$/.test(t)) return { open: true };
  if (/^(?:watch me|let me show you(?: something)?|learn this|teach)$/.test(t)) return { watch: true };
  if ((m = t.match(/^(?:(?:that's it|that is it|ok|done|ok done) )?(?:call (?:it|that)|save (?:it|that)(?: as)?) (.{2,40})$/))) return { save: m[1] };
  if (/^(?:that's it|that is it|done|ok done|save it)$/.test(t)) return { save: '' };
  if ((m = t.match(/^save my apps as (.{2,40})$/))) return { apps: m[1] };
  const name = t.replace(/^(?:run|start|do) (?:my )?/, '').replace(/ shortcut$/, ''), hit = book.get(t) ?? book.get(name);
  return hit ? { run: hit } : null;
}

/** The others are functions, because they are all made at the same time. */
export function createShortcuts({ buddy, speech, talk, menu, hands, skills, names }) {
  let book = new Book(null), loaded = false, running = false, seen = null, seenAt = 0;
  const say = (text) => { speech.say(text, talk.open); speech.slow = true; };
  const keep = () => invoke('store_save', { name: 'shortcuts', value: book.list }).catch(console.error);
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  const look = async () => ({ ...await invoke('desk_now'), called: Object.fromEntries(Object.entries(names).map(([id, n]) => [id, n[0]])) });

  async function run(s) {
    if (running) return;
    running = true;
    const missed = [];
    let last = '';
    for (const text of s.steps.split('\n')) {
      const w = step(text);
      try {
        if (!w) missed.push(text);
        else if (w.type === 'wait') await wait(w.seconds * 1000);
        else if (w.type === 'say') { last = w.text; say(w.text); await wait(1500); }
        else if (w.type === 'focus') hands().chose('focus', w.minutes);
        else { if (await skills().run(w) === null) missed.push(text); await wait(350); }
      } catch (e) { console.error(e); missed.push(text); }
    }
    running = false;
    if (missed.length) say(line('cutMissed', Math.random, { x: missed[0] }));
    else if (!last) say(line('cutDone', Math.random, { x: s.name }));
  }

  function save(name) {
    const before = seen;
    seen = null;
    look().then((after) => {
      const steps = learned(before, after);
      if (!steps.length) return say(line('cutNothing'));
      const free = name || (() => { for (let i = 1; ; i++) if (!book.get(`shortcut ${i}`)) return `shortcut ${i}`; })();
      if (!book.put({ name: free, steps: steps.join('\n') })) return say(line('cutFull'));
      keep();
      say(line('cutLearned', Math.random, { x: free, y: String(steps.length) }));
      setTimeout(() => { talk.end(); menu().open('shortcut', free); }, 2200);
    }).catch((e) => { console.error(e); say(line('deskNo')); });
    return line('cutThinking');
  }

  return {
    async start() { book = new Book(await invoke('store_load', { name: 'shortcuts' })); loaded = true; },
    get count() { return book.list.length; },

    local(text) {
      const w = wantsShortcut(text, book);
      if (!w) return null;
      if (w.open) { setTimeout(() => { talk.end(); menu().open('shortcuts'); }, 700); return line('done'); }
      if (w.watch) { look().then((now) => { seen = now; seenAt = Date.now(); }); setTimeout(() => talk.end(), 3000); return line('cutWatch'); }
      if (w.apps) { seen = { apps: [] }; return look().then((now) => { seen = { ...now, apps: [] }; return save(w.apps); }); }
      if (w.save !== undefined) return seen ? save(w.save) : null;
      run(w.run);
      setTimeout(() => talk.end(), 1200);
      return line('cutGo', Math.random, { x: w.run.name });
    },

    chose(kind, value) {
      if (kind !== 'run') return false;
      const s = book.get(value);
      if (s) run(s); else menu().open('shortcuts');
      return true;
    },

    tick(now = new Date()) {
      if (!loaded) return;
      if (seen && Date.now() - seenAt > 30 * 60_000) seen = null;
      const due = book.due(now);
      if (due.length) { keep(); due.reduce((all, s) => all.then(() => run(s)), Promise.resolve()); }
    },

    pages: {
      shortcuts: (_, __, { row, group, note, turn, el }) => ['Shortcuts', [
        note('One word, many things at once. Say its name to him, or click it here.'),
        book.list.length ? group(...book.list.map((s) => el('div', { className: 'pair' }, row('go', s.name, () => { menu().close(); run(s); }, { side: s.at === null ? '' : showTime(s.at) }), row('gear', '', turn('shortcut', s.name))))) : null,
        el('button', { className: 'next', textContent: 'New shortcut', onclick: turn('shortcut', '') }),
        note('Or show him: tell him "watch me", do it once, and then "call it work mode". He sees which apps you opened and which switches, sound and light changed.')]],

      shortcut: (_, was, { el, note, group, row }) => {
        const s = book.get(was ?? '') ?? { name: '', steps: '', at: null };
        const name = el('input', { className: 'key', type: 'text', maxLength: 40, value: s.name, placeholder: 'work mode' });
        const steps = el('textarea', { rows: 6, maxLength: 2000, value: s.steps, placeholder: 'open visual studio code\nopen spotify\nturn on do not disturb\nvolume 30\nfocus 50' });
        const at = el('input', { className: 'key', type: 'text', maxLength: 12, value: s.at === null ? '' : showTime(s.at), placeholder: 'every day at, like 9:00 (can stay empty)' });
        [[name, 'Its name'], [steps, 'What should happen, one per line'], [at, 'Every day at']].forEach(([box, label]) => box.setAttribute('aria-label', label));
        const warn = el('p', { className: 'warn' });
        const check = () => { const bad = unclear(steps.value); warn.textContent = bad.length ? `He doesn't understand line ${bad.join(', ')}.` : ''; };
        steps.addEventListener('input', check);
        check();
        const done = () => {
          const time = at.value.trim() ? clockTime(at.value) : null;
          if (at.value.trim() && time === null) { warn.textContent = 'The time should look like 9:00 or 9 pm.'; return; }
          if (!book.put({ name: name.value, steps: steps.value, at: time }, s.name || null)) { warn.textContent = 'It needs a name and at least one line.'; return; }
          keep(); menu().open('shortcuts');
        };
        return [s.name || 'New shortcut', [name, steps, warn, at,
          el('button', { className: 'next', textContent: 'Save', onclick: done }),
          note('You can use: open an app or a website, turn on or off any switch, volume 30, pause, skip, brighter, night light on, glass solid, screenshot, focus 25, wait 5, say something.'),
          s.name ? group(row('bye', 'Delete it', () => { book.drop(s.name); keep(); menu().open('shortcuts'); })) : null]];
      },
    },
  };
}
