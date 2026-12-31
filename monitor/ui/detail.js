// The side with everything about one app or program, and what can be done with it.
import { invoke } from './host.js';
import { bytes, long, percent, rate } from './sums.js';

const PORTS = { 80: 'web', 443: 'web, encrypted', 53: 'names', 22: 'ssh', 993: 'mail', 587: 'mail', 4070: 'Spotify', 5222: 'chat', 25565: 'Minecraft', 5353: 'devices nearby' };
const NO = { notYours: 'That one belongs to the system. LwkMonitor can only touch your own programs.', gone: 'It is gone already.', failed: 'That didn\'t work.' };

export function createDetail({ box, ask, pic, el, current, again, shut }) {
  let shown = null, facts = null, asked = 0, ending = new Map();
  const X = '<svg viewBox="0 0 24 24"><path d="M6 6l12 12M18 6L6 18"/></svg>';

  function tell(text) {
    document.querySelector('#say')?.remove();
    const s = el('div', { id: 'say', textContent: text, role: 'status' });
    document.body.append(s);
    setTimeout(() => s.remove(), 4000);
  }

  function sure(title, text, yes) {
    return new Promise((done) => {
      const end = (v) => { ask.hidden = true; ask.replaceChildren(); removeEventListener('keydown', key, true); done(v); };
      const key = (e) => { if (e.key === 'Escape') { e.stopPropagation(); end(false); } };
      const no = el('button', { textContent: 'Leave it', onclick: () => end(false) });
      ask.replaceChildren(el('div', { role: 'alertdialog' }, el('h2', { textContent: title }), el('p', { textContent: text }), el('footer', {}, no, el('button', { className: 'yes', textContent: yes, onclick: () => end(true) }))));
      ask.hidden = false;
      no.focus();
      addEventListener('keydown', key, true);
    });
  }

  const who = (parts) => parts.map((p) => [p.pid, p.start]);
  async function act(what, parts, good) {
    try { await invoke('act', { what, who: who(parts) }); if (good) tell(good); } catch (e) { tell(NO[e] ?? NO.failed); }
    setTimeout(again, 250);
  }

  async function end(force = false) {
    const one = current();
    if (!one || !one.mine) return;
    if (one.why && !await sure(`End ${one.name}?`, one.why, 'End it')) return;
    if (force && !await sure(`Force ${one.name} to stop?`, 'It gets no chance to save. What you did not save in it is lost.', 'Force it')) return;
    ending.set(one.key, Date.now());
    // An app closes its own helpers. Only if it hangs all of it goes at once.
    act(force ? 'force' : 'end', force ? one.parts : one.heads.length ? one.heads : one.parts, force ? '' : `${one.name} is asked to close.`);
  }

  const fact = (dl, label, value) => { if (value !== null && value !== undefined && value !== '') dl.append(el('dt', { textContent: label }), el('dd', { textContent: value, title: String(value) })); };

  function build(one) {
    const hangs = ending.has(one.key) && Date.now() - ending.get(one.key) > 3500, paused = one.state === 'paused', calm = one.parts.every((p) => p.nice >= 10);
    const button = (text, does, on = true, title = '') => el('button', { textContent: text, onclick: does, disabled: !on, title });
    const kind = one.part ? `Program ${one.parts[0].pid}` : { app: 'App', mine: 'Runs in the background', lwkos: 'Part of LwkOS', system: 'Part of the system' }[one.kind];
    const dl = el('dl');
    fact(dl, 'Processor', percent(one.cpu));
    fact(dl, 'Memory', bytes(one.memory));
    if (facts?.fair && one.parts.length === 1) fact(dl, 'With its share of what others use too', bytes(facts.fair));
    if (one.mine) fact(dl, 'Disk', rate(one.disk));
    fact(dl, 'Parts', one.parts.length > 1 ? one.parts.length : '');
    fact(dl, 'Threads', one.threads);
    fact(dl, 'Work so far', long(one.time));
    if (facts) {
      fact(dl, 'Running since', long(facts.since));
      fact(dl, 'Started by', facts.by);
      fact(dl, 'Open files', facts.open);
    }
    const out = [
      el('header', {}, pic(one), el('div', {}, el('h2', { textContent: one.name, title: one.name }), el('p', { textContent: kind })), el('button', { className: 'shut', innerHTML: X, title: 'Close', onclick: shut })),
      hangs && el('p', { className: 'note', textContent: 'It has not closed yet. Maybe it asks you something, or it hangs. Then you can force it.' }),
      el('div', { className: 'does' },
        button('End', () => end(), one.mine),
        button('Force it', () => end(true), one.mine, 'For apps that hang'),
        paused ? button('Go on', () => act('go', one.parts, `${one.name} goes on.`), one.mine) : button('Pause', () => act('pause', one.parts, `${one.name} is paused and uses no power.`), one.mine && !one.why, 'It stays open and stops using the processor'),
        button(calm ? 'Less important' : 'Make less important', () => act('calm', one.parts, `Others go before ${one.name} now, until it is started again.`), one.mine && !calm && !one.why, 'Other apps get the processor first')),
      !one.mine && el('p', { className: 'note', textContent: 'It belongs to the system, so it can only be looked at.' }),
      one.why && one.mine && el('p', { className: 'note', textContent: one.why }),
      dl,
    ];
    if (facts?.command) out.push(el('section', {}, el('h3', { textContent: 'Started with' }), el('p', { className: 'words', textContent: facts.command })));
    if (facts?.folder) out.push(el('section', {}, el('h3', { textContent: 'Works in' }), el('a', { textContent: facts.folder, onclick: () => invoke('show', { file: facts.folder }) })));
    if (facts?.talks?.length) {
      const seen = new Map();
      for (const t of facts.talks) { const k = t.waits ? `waits on ${t.port}` : `${t.with}, ${PORTS[t.port] ?? t.port}`; seen.set(k, (seen.get(k) ?? 0) + 1); }
      out.push(el('section', {}, el('h3', { textContent: 'Talks to' }), el('p', { className: 'words', textContent: [...seen].slice(0, 30).map(([k, n]) => (n > 1 ? `${k}  (${n})` : k)).join('\n'), style: 'white-space: pre-wrap' })));
    }
    if (facts?.files?.length) out.push(el('section', {}, el('h3', { textContent: 'Has open' }), el('p', { className: 'words', textContent: facts.files.join('\n'), style: 'white-space: pre-wrap' })));
    return out.filter(Boolean);
  }

  function paint(one) {
    // Marking text or pressing a button must not be interrupted.
    if (String(getSelection()).length || box.querySelector('button:active')) return;
    const at = box.scrollTop, focus = [...box.querySelectorAll('button')].indexOf(document.activeElement);
    box.replaceChildren(...build(one));
    box.scrollTop = at;
    if (focus >= 0) box.querySelectorAll('button')[focus]?.focus();
  }

  async function ask_(one) {
    const pid = (one.heads[0] ?? one.parts[0]).pid, turn = ++asked;
    try { const f = await invoke('about', { pid }); if (turn === asked && shown === one.key) { facts = f; paint(current() ?? one); } } catch { /* It ended meanwhile. */ }
  }

  return {
    end: () => end(),
    show() {
      const one = current();
      if (!one) { box.hidden = true; shown = null; return; }
      if (shown !== one.key) { facts = null; shown = one.key; box.scrollTop = 0; }
      box.hidden = false;
      paint(one);
      ask_(one);
    },
    refresh() {
      if (!shown) return;
      const one = current();
      if (!one) { ending.delete(shown); return shut(); }
      paint(one);
      ask_(one);
    },
  };
}
