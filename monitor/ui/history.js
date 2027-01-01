// The last day, week or month: the battery, the internet, and how the PC slept.
import { invoke } from './host.js';
import { bars, lines, parse, sleeps } from './past.js';
import { bytes, long } from './sums.js';

const SVG = 'http://www.w3.org/2000/svg';
const shape = (name, props) => { const e = document.createElementNS(SVG, name); for (const [k, v] of Object.entries(props)) e.setAttribute(k, v); return e; };
const clock = (at) => new Date(at * 1000).toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' });
const day = (at, weekday = 'short') => new Date(at * 1000).toLocaleDateString('en-GB', { weekday, day: 'numeric', month: 'short' });

export function createHistory({ list, el, settings, save }) {
  const box = list.querySelector('#history');
  let on = false, known = null, asked = 0;

  const note = (text) => el('p', { textContent: text });
  const head = (name, said) => el('div', { className: 'title' }, el('span', { textContent: name }), el('b', { textContent: said }));
  /** What is under the mouse, in words. `at` gives the place from 0 to 1 and the text, or nothing. */
  function hover(field, at) {
    const mark = el('i', { className: 'mark', hidden: true }), tip = el('div', { className: 'tip', hidden: true });
    field.append(mark, tip);
    field.onmousemove = (e) => {
      const r = field.getBoundingClientRect(), now = at(Math.min(1, Math.max(0, (e.clientX - r.left) / r.width)));
      mark.hidden = tip.hidden = !now;
      if (!now) return;
      mark.style.left = `${now.x * 100}%`;
      tip.textContent = now.text;
      tip.style.left = `${Math.min(r.width - tip.offsetWidth - 4, Math.max(4, now.x * r.width - tip.offsetWidth / 2))}px`;
    };
    field.onmouseleave = () => { mark.hidden = tip.hidden = true; };
  }
  const under = (words) => el('div', { className: 'under' }, ...words.map((w) => el('span', { textContent: w })));

  function battery(points, from, to, days) {
    const all = lines(points, from, to), flat = all.flat();
    if (!flat.length) return [];
    const svg = shape('svg', { viewBox: '0 0 1000 100', preserveAspectRatio: 'none', 'aria-hidden': 'true' });
    const xy = (p) => `${(p.x * 1000).toFixed(1)} ${(100 - p.y * 100).toFixed(1)}`;
    for (const l of all) {
      const path = `M${l.map(xy).join('L')}`, end = (p) => (p.x * 1000).toFixed(1);
      svg.append(shape('path', { class: 'fill', d: `${path}L${end(l.at(-1))} 100L${end(l[0])} 100z` }));
      // One look alone is a dot, which a line of no length with round ends is.
      svg.append(shape('path', { class: 'line', d: l.length > 1 ? path : `${path}h.1` }));
      for (let i = 1, start = null; i <= l.length; i++) {
        if (i < l.length && l[i].cable) start ??= l[i - 1];
        else if (start) { svg.append(shape('path', { class: 'cable', d: `M${end(start)} 99H${end(l[i - 1])}` })); start = null; }
      }
    }
    const field = el('div', { className: 'field', role: 'img' }, svg), last = flat.at(-1), least = Math.min(...flat.map((p) => p.percent));
    field.setAttribute('aria-label', `The battery is at ${last.percent}%. The lowest was ${least}%.`);
    for (const y of [50, 100]) { const s = el('span', { className: 'level', textContent: `${y}%` }); s.style.bottom = `${y}%`; field.append(s); }
    hover(field, (x) => {
      const p = flat.reduce((a, b) => (Math.abs(b.x - x) < Math.abs(a.x - x) ? b : a));
      return Math.abs(p.x - x) > 0.02 ? null : { x: p.x, text: `${days > 1 ? `${day(p.at)}, ` : ''}${clock(p.at)}: ${p.percent}%${p.cable ? ', plugged in' : ''}` };
    });
    const marks = days === 1 ? [0, 6, 12, 18].map((h) => clock(from + h * 3600)).concat('now') : [0, 1, 2, 3].map((i) => day(from + (i * (to - from)) / 4)).concat('now');
    return [head('Battery', `${last.percent}% now, ${least}% was the lowest`), field, under(marks), note('The bright line at the bottom means it was plugged in. Where there is nothing, the PC was off or asleep.')];
  }

  function net(points, days, to) {
    const all = bars(points, days, to), most = Math.max(...all.map((b) => b.down + b.up), 1);
    const down = all.reduce((n, b) => n + b.down, 0), up = all.reduce((n, b) => n + b.up, 0);
    const field = el('div', { className: 'field bars', role: 'img' }, ...all.map((b) => { const i = el('i'); i.style.setProperty('--v', `${((b.down + b.up) / most) * 100}%`); if (!(b.down + b.up)) i.className = 'none'; return i; }));
    field.setAttribute('aria-label', `${bytes(down)} came in and ${bytes(up)} went out.`);
    const level = el('span', { className: 'level', textContent: most > 1 ? bytes(most) : '' });
    level.style.bottom = '100%';
    field.append(level);
    hover(field, (x) => {
      const i = Math.min(all.length - 1, Math.floor(x * all.length)), b = all[i];
      return { x: (i + 0.5) / all.length, text: `${days === 1 ? `${clock(b.from)} to ${clock(b.to)}` : day(b.from, 'long')}: ${bytes(b.down)} in, ${bytes(b.up)} out` };
    });
    const some = days === 7 ? all : [0, 1, 2, 3].map((i) => all[Math.floor((i * all.length) / 4)]);
    const words = some.map((b) => (days === 1 ? clock(b.from) : day(b.from)));
    const foot = under(days === 7 ? words : [...words, 'now']);
    if (days === 7) foot.classList.add('each');
    return [head('Internet', `${bytes(down)} in, ${bytes(up)} out`), field, foot];
  }

  function slept(text) {
    const all = sleeps(text);
    if (!all.length) return [];
    return [head('Sleep', ''), ...all.map((s) => el('div', { className: 'row' },
      el('span', { textContent: `${day(s.from)}, ${clock(s.from)} to ${clock(s.to)}` }),
      el('span', { className: 'n', textContent: long(s.long) }),
      el('span', { className: 'n', textContent: s.used === null ? (s.cable ? 'plugged in' : '') : `${s.used}% used`, title: s.much ? 'That is a lot. Something kept it awake, often a mouse or another thing on USB.' : '' }, s.much ? el('b', { textContent: ' a lot' }) : null)))];
  }

  function draw() {
    const days = settings.days ?? 1, to = Date.now() / 1000, from = to - days * 86400, points = parse(known.looks);
    const pick = el('div', { className: 'seg', role: 'group' }, ...[[1, '24 hours'], [7, '7 days'], [30, '30 days']].map(([n, word]) => { const b = el('button', { textContent: word, className: n === days ? 'on' : '', onclick: () => { settings.days = n; save(); draw(); } }); b.setAttribute('aria-pressed', n === days); return b; }));
    pick.setAttribute('aria-label', 'How far back');
    box.replaceChildren(pick, ...(points.length ? [...battery(points, from, to, days), ...net(points, days, to)] : [note('Nothing yet. It is written down every five minutes, and stays on this PC. The switch for it is in LwkSettings, under Battery and lock.')]), ...slept(known.sleeps));
  }
  async function load() {
    asked = Date.now();
    known = await invoke('history');
    draw();
  }

  return {
    /** Shows itself instead of the list. */
    show(yes) {
      list.classList.toggle('past', yes);
      box.hidden = !yes;
      if (yes) document.querySelector('#none').hidden = true;
      // There is something new every five minutes, and the mouse may be on it.
      if (yes && (!on || (Date.now() - asked > 60000 && !box.matches(':hover')))) load().catch(console.error);
      on = yes;
      return yes;
    },
  };
}
