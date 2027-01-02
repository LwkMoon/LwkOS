// LwkMonitor. Asks its program for a look every moment, and shows it.
import { invoke } from './host.js';
import { draw } from './graph.js';
import { bytes, COLUMNS, find, group, keep, long, mood, percent, rate, sort, top, tree } from './sums.js';
import { createDetail } from './detail.js';
import { createStarts } from './starts.js';
import { createHistory } from './history.js';

const $ = (q) => document.querySelector(q);
function el(name, props = {}, ...kids) {
  const e = Object.assign(document.createElement(name), props);
  e.append(...kids.filter((k) => k !== null && k !== undefined && k !== false));
  return e;
}
const PAST = 60;
const past = {};
const settings = { view: 'apps', pace: 2000, by: 'cpu', down: true, look: 'cpu' };
let look = null, open = new Set(), picked = null, words = '', busy = false, hover = false, order = [];

// ---- The tiles and the big graph --------------------------------------------

const line = (label, value) => (value === null || value === undefined || value === '' ? null : el('div', {}, el('span', { textContent: label }), el('b', { textContent: value, title: String(value) })));
const split = (...parts) => { const s = el('div', { className: 'split' }); for (const p of parts) { const i = el('i'); i.style.setProperty('--v', `${p}%`); s.append(i); } return s; };

const calm = (n) => (n < 1024 ? 'resting' : rate(n));
/** What each tile shows. One that has nothing to tell is not there. */
const LOOKS = {
  cpu: {
    name: 'Processor', lines: (l) => [l.cpu.all], most: () => 100,
    says: (l) => percent(l.cpu.all), about: () => '',
    facts: (l) => {
      const cores = el('div', { className: 'cores' });
      l.cpu.cores.forEach((c, i) => { const bar = el('i', { title: `Core ${i + 1}: ${percent(c)}` }); bar.style.setProperty('--v', `${c}%`); cores.append(bar); });
      return [cores, line('Speed', l.cpu.ghz ? `${l.cpu.ghz.toFixed(2)} GHz` : null), line('Heat', l.cpu.heat ? `${l.cpu.heat} °C` : null), line('Fan', l.cpu.fan ? `${l.cpu.fan} a minute` : null), line('Running for', long(l.up))];
    },
  },
  memory: {
    name: 'Memory', lines: (l) => [l.memory.used], most: (l) => l.memory.total,
    says: (l) => `${(l.memory.used / 2 ** 30).toFixed(1)} of ${(l.memory.total / 2 ** 30).toFixed(1).replace('.0', '')} GB`, about: () => '',
    facts: (l) => { const m = l.memory, of = (n) => (n / m.total) * 100; return [split(of(m.used), of(m.kept)), line('In use', bytes(m.used)), line('Kept ready, can go', bytes(m.kept)), line('Free', bytes(Math.max(0, m.total - m.used - m.kept))), m.swapTotal ? line('Moved out of the way', `${bytes(m.swap)} of ${bytes(m.swapTotal)}`) : null]; },
  },
  disk: {
    name: 'Disk', lines: (l) => [l.disk.read, l.disk.write], most: (_, all) => top(Math.max(...all.flat()), 1 << 20),
    says: (l) => calm(l.disk.read + l.disk.write), about: () => 'line: read, dashes: written',
    facts: (l) => [line('Reading', rate(l.disk.read)), line('Writing', rate(l.disk.write)), ...(l.disk.rooms ?? []).slice(0, 3).flatMap((r) => [split(((r.size - r.free) / r.size) * 100), line(r.at === '/' ? 'Free on LwkOS' : `Free on ${r.at.split('/').pop()}`, `${bytes(r.free)} of ${bytes(r.size)}`)])],
  },
  net: {
    name: 'Internet', lines: (l) => [l.net.down, l.net.up], most: (_, all) => top(Math.max(...all.flat()), 1 << 17),
    says: (l) => calm(l.net.down), about: () => 'line: coming in, dashes: going out',
    facts: (l) => [line('Coming in', rate(l.net.down)), line('Going out', rate(l.net.up)), line('In since the start', bytes(l.net.gotAll)), line('Out since the start', bytes(l.net.sentAll))],
  },
  graphics: {
    name: 'Graphics', there: (l) => l.graphics && (l.graphics.busy ?? l.graphics.awake) !== null, lines: (l) => [l.graphics.busy ?? l.graphics.awake], most: () => 100,
    says: (l) => percent(l.graphics.busy ?? l.graphics.awake), about: (l) => (l.graphics.busy === null ? 'how much of the time it was awake' : 'how busy it is'),
    facts: (l) => [line('Speed', l.graphics.mhz !== null ? (l.graphics.mhz ? `${l.graphics.mhz} MHz` : 'asleep') : null)],
  },
  battery: {
    name: 'Battery', there: (l) => l.battery?.percent !== undefined && l.battery?.percent !== null, lines: (l) => [l.battery.watts ?? 0], most: (_, all) => top(Math.max(...all.flat()), 8),
    says: (l) => `${l.battery.percent}%`, about: (l) => (l.battery.watts === null ? l.battery.how : 'watts, the line is what it uses or takes in'),
    facts: (l) => { const b = l.battery; return [split(b.percent), line(b.how === 'charging' ? 'Taking in' : 'Using', b.watts === null ? null : `${b.watts} W`), line(b.how === 'charging' ? 'Full in' : 'Lasts about', b.minutes === null ? null : long(b.minutes * 60)), line('Holds of what it did when new', b.health === null ? null : `${b.health}%`), line('Times charged', b.cycles)]; },
  },
};
const there = () => Object.entries(LOOKS).filter(([, t]) => !t.there || t.there(look));

/** How much time the graph has room for. */
const SPAN = { 0: 'standing still', 1000: 'the last minute', 2000: 'the last two minutes', 5000: 'the last five minutes' };

let most = null;
function headline() {
  const last = past.cpu?.[0]?.slice(-5) ?? [look.cpu.all], now = mood(look, group(look), last.reduce((n, v) => n + v, 0) / last.length, most);
  most = now.who;
  for (const [q, text] of [['#mood', now.head], ['#why', now.say]]) if ($(q).textContent !== text) $(q).textContent = text;
}

function tiles() {
  const box = $('#tiles'), now = there(), ids = now.map(([id]) => id).join();
  if (box.dataset.ids !== ids) {
    box.dataset.ids = ids;
    box.replaceChildren(...now.map(([id, t]) => { const b = el('button', { onclick: () => { settings.look = id; save(); show(); } }, el('canvas'), el('span', { textContent: t.name }), el('b')); b.dataset.id = id; return b; }));
  }
  if (!now.some(([id]) => id === settings.look)) settings.look = 'cpu';
  for (const b of box.children) {
    const t = LOOKS[b.dataset.id];
    b.classList.toggle('on', b.dataset.id === settings.look);
    b.setAttribute('aria-pressed', b.dataset.id === settings.look);
    // The same words stay as they are: a press gets lost when what is under it is made anew.
    const says = b.querySelector('b'), now = t.says(look);
    if (!says.firstChild) says.textContent = now; else if (says.firstChild.data !== now) says.firstChild.data = now;
    draw(b.querySelector('canvas'), past[b.dataset.id], { most: t.most(look, past[b.dataset.id]), count: PAST, small: true });
  }
  const t = LOOKS[settings.look], lines = past[settings.look];
  $('#big h2').textContent = t.name;
  $('#big p').textContent = [SPAN[settings.pace], t.about(look)].filter(Boolean).join(', ');
  $('#big p').title = settings.look === 'cpu' ? look.cpu.model ?? '' : '';
  $('#facts').replaceChildren(...t.facts(look).filter(Boolean));
  draw($('#big > canvas'), lines, { most: t.most(look, lines), count: PAST });
}

// ---- The list ----------------------------------------------------------------

const HEADS = [['name', 'Name'], ['cpu', 'Processor'], ['memory', 'Memory'], ['disk', 'Disk']];
const KINDS = [['app', 'Apps'], ['mine', 'In the background'], ['lwkos', 'LwkOS'], ['system', 'System']];
const ARROW = '<svg viewBox="0 0 24 24"><path d="M9 5l7 7-7 7"/></svg>';

function pic(row) {
  const letter = (row.name.match(/[\p{L}\p{N}]/u)?.[0] ?? '?').toUpperCase(), box = el('div', { className: 'pic', textContent: letter });
  if (row.icon) { const img = el('img', { alt: '', src: `icon/${encodeURIComponent(row.id)}` }); img.onload = () => box.replaceChildren(img); }
  return box;
}

const made = new Map();
/** What a full bar stands for: the one who works the most, but never so little that resting looks like work. */
let scale = 25;
/** Who works in the background, but so much that it has to be seen. */
const loud = new Set();
function rowFor(r) {
  let e = made.get(r.key);
  if (!e) {
    const arrow = el('button', { className: 'open', innerHTML: ARROW, tabIndex: -1, title: 'Show its parts' });
    arrow.onclick = (ev) => { ev.stopPropagation(); fold(r.key); };
    const name = el('span'), small = el('small'), sign = el('em');
    e = el('div', { className: 'row' }, el('div', { className: 'who' }, arrow, r.part ? null : pic(r), name, small, sign), ...HEADS.slice(1).map(() => el('div', { className: 'n' })));
    e.setAttribute('role', 'row');
    e.onclick = () => pick(r.key === picked ? null : r.key);
    e.ondblclick = () => fold(r.key, true);
    Object.assign(e, { arrow, name, small, sign });
    made.set(r.key, e);
  }
  const put = (node, text) => { if (node.textContent !== text) node.textContent = text; };
  put(e.name, r.name);
  put(e.small, r.note ?? '');
  put(e.sign, r.state ?? '');
  e.sign.hidden = !r.state;
  e.arrow.className = `open ${r.many ? (open.has(r.key) ? 'yes' : '') : 'no'}`;
  e.classList.toggle('on', r.key === picked);
  e.classList.toggle('part', !!r.part);
  e.setAttribute('aria-selected', r.key === picked);
  e.style.setProperty('--deep', r.deep ?? 0);
  const [cpu, memory, disk] = [...e.children].slice(1), rests = r.cpu < 0.05;
  if (!cpu.firstChild) { cpu.className = 'use'; cpu.append(el('s', {}, el('u')), el('b')); }
  cpu.classList.toggle('rests', rests);
  cpu.firstChild.firstChild.style.width = `${Math.min(100, (r.cpu / scale) * 100).toFixed(1)}%`;
  put(cpu.lastChild, rests ? 'resting' : percent(r.cpu));
  put(memory, r.memory ? bytes(r.memory) : '');
  put(disk, r.mine && r.disk >= 1024 ? rate(r.disk) : '');
  e.classList.toggle('hot', r.cpu >= 10 && !r.part);
  return e;
}

const task = (t, deep) => ({ ...t, key: `pid:${t.pid}`, part: true, deep, note: String(t.pid), state: { T: 'paused', Z: 'ended' }[t.state] ?? '' });

/** All rows as they are now, and what stands between them. */
function lines() {
  const { by, down, view } = settings;
  if (view !== 'apps') {
    const all = find(look.tasks, words);
    return (view === 'tree' && !words ? tree(all, by, down) : sort(all, by, down)).map((t) => task(t, t.deep ?? 0));
  }
  const rows = find(group(look), words), out = [], put = (some) => {
    for (const r of sort(some, by, down)) {
      out.push({ ...r, many: r.parts.length > 1, note: r.parts.length > 1 ? `${r.parts.length} parts` : '' });
      if (open.has(r.key)) out.push(...r.parts.map((t) => task(t, 1.6)));
    }
  };
  // Who is looked for is shown, wherever it runs.
  if (words) {
    for (const [kind, title] of KINDS) { const some = rows.filter((r) => r.kind === kind); if (some.length) { out.push({ key: `title:${kind}`, title }); put(some); } }
    return out;
  }
  for (const r of rows) if (r.kind !== 'app') { if (r.cpu >= 6) loud.add(r.key); else if (r.cpu < 2) loud.delete(r.key); }
  const front = (r) => r.kind === 'app' || loud.has(r.key), rest = rows.filter((r) => !front(r));
  put(rows.filter(front));
  const many = rest.reduce((n, r) => n + r.parts.length, 0), cpu = rest.reduce((n, r) => n + r.cpu, 0);
  if (!out.length) out.push({ key: 'title:free', title: 'No app is open' });
  if (many) out.push({ key: 'helpers', helpers: true, many, cpu });
  if (open.has('helpers')) for (const [kind, title] of KINDS) { const some = rest.filter((r) => r.kind === kind); if (some.length) { out.push({ key: `title:${kind}`, title }); put(some); } }
  return out;
}

/** All the small things nobody asked for, in one line. */
function helpers(r) {
  let e = made.get(r.key);
  if (!e) {
    e = el('button', { className: 'helpers', innerHTML: ARROW, onclick: () => fold('helpers') }, el('b'), el('span', { textContent: 'in the background' }), el('i'));
    made.set(r.key, e);
  }
  e.classList.toggle('yes', open.has('helpers'));
  e.setAttribute('aria-expanded', open.has('helpers'));
  e.children[1].textContent = r.many === 1 ? '1 small helper' : `${r.many} small helpers`;
  e.lastChild.textContent = r.cpu < 0.05 ? 'all resting' : `${percent(r.cpu)} together`;
  return e;
}

function list() {
  const other = starts.show(settings.view === 'start');
  if (history.show(settings.view === 'past') || other) return;
  let all = lines();
  // Rows don't jump away from under the mouse.
  if (hover && order.length) {
    const at = new Map(order.map((k, i) => [k, i]));
    if (all.filter((r) => !at.has(r.key)).length < 6) all = all.map((r, i) => [at.get(r.key) ?? i, r]).sort((a, b) => a[0] - b[0]).map(([, r]) => r);
  } else order = all.map((r) => r.key);
  const box = $('#rows'), keys = new Set(all.map((r) => r.key));
  scale = Math.max(25, ...all.map((r) => (r.helpers ? 0 : r.cpu ?? 0)));
  all.forEach((r, i) => {
    let e;
    if (r.title) { e = made.get(r.key) ?? el('div', { className: 'title', textContent: r.title }); made.set(r.key, e); } else e = r.helpers ? helpers(r) : rowFor(r);
    if (box.children[i] !== e) box.insertBefore(e, box.children[i] ?? null);
  });
  while (box.children.length > all.length) box.lastChild.remove();
  for (const k of made.keys()) if (!keys.has(k)) made.delete(k);
  $('#none').hidden = all.length > 0;
  for (const h of $('#heads').children) { h.classList.toggle('on', h.dataset.v === settings.by); h.classList.toggle('up', !settings.down); }
  const say = settings.view === 'apps' ? 'Search' : `Search ${look.tasks.length} programs`;
  if ($('#find input').placeholder !== say) $('#find input').placeholder = say;
}

function fold(key, only = false) {
  if (only && !made.get(key)?.arrow.className.trim().match(/open( yes)?$/)) return;
  if (!open.delete(key)) open.add(key);
  order = [];
  list();
}

/** What is picked, as the detail page wants it. */
function current() {
  if (!picked || !look) return null;
  if (picked.startsWith('pid:')) {
    const t = look.tasks.find((x) => x.pid === Number(picked.slice(4)));
    if (!t) return null;
    const g = look.groups[t.root];
    return { ...task(t, 0), id: null, icon: false, kind: g?.kind, why: t.pid === t.root ? g?.why : '', parts: [t], heads: [t] };
  }
  return group(look).find((r) => r.key === picked) ?? null;
}

const detail = createDetail({ box: $('#one'), ask: $('#ask'), pic, el, current, again: () => tick(), shut: () => pick(null) });
const starts = createStarts({ list: $('#list'), el, pic, words: () => words });
const history = createHistory({ list: $('#list'), el, settings, save: () => save() });
function pick(key) { picked = key; list(); detail.show(); }

// ---- What you do ---------------------------------------------------------------

function save() { invoke('save', { what: settings }).catch(console.error); }
function show() {
  if (!look) return;
  for (const [id, key] of [['#view', 'view'], ['#pace', 'pace']]) for (const b of $(id).children) { const on = b.dataset.v === String(settings[key]); b.classList.toggle('on', on); b.setAttribute('aria-pressed', on); }
  headline();
  tiles();
  list();
}

$('#heads').append(...HEADS.map(([id, label]) => { const b = el('button', { textContent: label, onclick: () => { if (settings.by === id) settings.down = !settings.down; else { settings.by = id; settings.down = id !== 'name'; } order = []; save(); list(); } }); b.dataset.v = id; return b; }));
$('#view').onclick = (e) => { const v = e.target.dataset.v; if (!v) return; settings.view = v; order = []; $('#list').scrollTop = 0; save(); show(); };
$('#pace').onclick = (e) => { const v = e.target.dataset.v; if (!v) return; settings.pace = Number(v); save(); show(); plan(); };
$('#find input').oninput = (e) => { words = e.target.value; order = []; if (look) list(); };
$('#rows').onmouseenter = () => { hover = true; };
$('#rows').onmouseleave = () => { hover = false; };

window.addEventListener('keydown', (e) => {
  const input = $('#find input'), asking = !$('#ask').hidden;
  if (asking) return;
  if (e.key === 'Escape') { if (picked) pick(null); else if (words) { input.value = words = ''; order = []; list(); } else input.blur(); return; }
  if (['ArrowDown', 'ArrowUp'].includes(e.key) && look) {
    const keys = [...$('#rows').children].filter((r) => r.classList.contains('row')), at = keys.findIndex((r) => r.classList.contains('on'));
    const next = keys[Math.max(0, Math.min(keys.length - 1, at + (e.key === 'ArrowDown' ? 1 : -1)))];
    const key = [...made].find(([, v]) => v === next)?.[0];
    if (key) { pick(key); next.scrollIntoView({ block: 'nearest' }); }
    return e.preventDefault();
  }
  if (e.target === input) return;
  if (['ArrowRight', 'ArrowLeft'].includes(e.key) && picked && open.has(picked) === (e.key === 'ArrowLeft')) return fold(picked, true);
  if ((e.key === 'Delete' || e.key === 'Backspace') && picked) return detail.end();
  // Typing anywhere searches.
  if (e.key.length === 1 && !e.ctrlKey && !e.metaKey && e.key !== ' ') input.focus();
  if (e.key === 'f' && e.ctrlKey) { input.focus(); input.select(); e.preventDefault(); }
});

// ---- The beat --------------------------------------------------------------------

let timer = 0;
function plan() { clearTimeout(timer); if (settings.pace && !document.hidden) timer = setTimeout(tick, settings.pace); }

async function tick() {
  if (busy) return;
  busy = true;
  try {
    look = await invoke('look');
    for (const [id, t] of there()) {
      past[id] ??= t.lines(look).map(() => []);
      t.lines(look).forEach((n, i) => keep(past[id][i], n, PAST));
    }
    show();
    detail.refresh();
  } catch (e) { console.error(e); }
  busy = false;
  plan();
}
document.addEventListener('visibilitychange', () => { if (!document.hidden) tick(); });
window.addEventListener('resize', () => { if (look) tiles(); });

const saved = await invoke('load').catch(() => null) ?? {};
for (const k of Object.keys(settings)) if (typeof saved[k] === typeof settings[k]) settings[k] = saved[k];
if (!LOOKS[settings.look]) settings.look = 'cpu';
if (!COLUMNS.includes(settings.by)) settings.by = 'cpu';
if (![0, 1000, 2000, 5000].includes(settings.pace)) settings.pace = 2000;
tick();
