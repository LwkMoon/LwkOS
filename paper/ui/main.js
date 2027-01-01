import { ask as askName, lockCard, more, openLocked, leaving, printCard } from './cards.js';
import { invoke } from './host.js';
import { moved, named } from './say.js';
import { sign } from './signs.js';
import { MODES, calm, drawTools, key as toolKey, over, setMode, tool } from './tools.js';

export const $ = (id) => document.getElementById(id);
export const el = (tag, props = {}, ...kids) => {
  const e = Object.assign(document.createElement(tag), props);
  e.append(...kids.filter((k) => k !== null && k !== undefined && k !== false));
  return e;
};
export const ico = (name, title, onclick, on = false) => el('button', { className: on ? 'ico on' : 'ico', title, ariaLabel: title, onclick }, sign(name));

export function say(text) {
  $('said').textContent = text;
  $('said').classList.add('up');
  clearTimeout(say.t);
  say.t = setTimeout(() => $('said').classList.remove('up'), 4200);
}
/// Asks the program. If something goes wrong it is said, and whoever asked stops.
export const ask = (name, args) => invoke(name, args).catch((e) => { say(String(e)); if (String(e).includes('fell over')) fallen(); throw e; });
const quiet = (p) => p.catch(() => {});

/// The papers that are open, and the one in front.
export const papers = [];
export let paper = null;
export const at = { mode: 'read' };

// ---- The helper ------------------------------------------------------------------------
/// Something the file is asked, or that is done to it.
export const desk = (what, more = {}) => ask('desk', { do: what, id: paper?.id, ...more });

/// Something that changes it. The pages that look different are drawn again.
export async function change(what, more = {}, word = '') {
  const p = paper;
  const end = word && busy(word);
  try {
    const now = await ask('desk', { do: what, id: p.id, ...more });
    hear(p, now);
    return now;
  } finally { end && end(); }
}

function hear(p, now) {
  const all = now.changed === 'all';
  Object.assign(p, { name: now.name, file: now.file || p.file, dirty: now.dirty, undo: now.undo, redo: now.redo, lock: now.lock });
  const resized = JSON.stringify(now.pages) !== JSON.stringify(p.pages);
  p.pages = now.pages;
  if (all) { p.shots.clear(); p.small.clear(); p.words.clear(); } else for (const n of now.changed ?? []) { p.shots.get(n) && (p.shots.get(n).old = true); p.small.delete(n); p.words.delete(n); }
  p.picked = p.picked.filter((n) => n < p.pages.length);
  if (p !== paper) return;
  if (all || resized) lay(); else { for (const n of now.changed ?? []) fresh(n); }
  drawTop();
  drawSide();
  drawGrid();
}

/// A card for things that take a while, with how far they are.
function busy(word) {
  let gone = false;
  $('doing').textContent = word;
  $('done').style.width = '0';
  const show = setTimeout(() => { $('busy').hidden = false; }, 350);
  const look = setInterval(async () => {
    const how = await invoke('how').catch(() => null);
    if (!gone && how?.of) $('done').style.width = `${(100 * how.done) / how.of}%`;
  }, 500);
  return () => { gone = true; clearTimeout(show); clearInterval(look); $('busy').hidden = true; };
}

/// The helper is new, so it knows nothing of what was open.
async function fallen() {
  const files = papers.map((p) => p.file).filter(Boolean);
  papers.length = 0;
  front(null);
  say('Something went wrong with a file. The papers were opened again as they were last saved.');
  for (const f of files) await quiet(open(f));
}

// ---- Papers ----------------------------------------------------------------------------
export async function open(file, password) {
  const end = busy('Opens it');
  let s;
  try { s = await ask('desk', { do: 'open', file, ...(password ? { password } : {}) }); } finally { end(); }
  if (s.locked) return openLocked(file, s.wrong);
  if (s.again) return front(papers.find((p) => p.id === s.id));
  take(s);
  if (s.signed) say('This one has a digital signature. It stays valid only as long as nothing is changed.');
}

function take(s) {
  const p = { ...s, zoom: 0, top: 0, shots: new Map(), small: new Map(), words: new Map(), picked: [], toc: s.toc ?? [] };
  papers.push(p);
  front(p);
  drawRecent();
}

export const empty = async () => take(await ask('desk', { do: 'new' }));

export function front(p) {
  if (paper) paper.top = $('view').scrollTop;
  calm();
  paper = p;
  for (const id of ['top', 'bar', 'main']) $(id).hidden = !p;
  $('start').hidden = !!p;
  document.title = p ? `${p.name}, LwkPaper` : 'LwkPaper';
  if (p) {
    lay();
    $('view').scrollTop = p.top;
    setMode(at.mode);
    drawSide();
    find.clear();
    $('view').focus();
  }
  drawTop();
}

export async function shut(p = paper, sure = false) {
  if (p.dirty && !sure) {
    front(p);
    const said = await askName({ title: `Save ${p.name}?`, text: 'What you changed is not in the file yet.', yes: 'Save', no: 'Throw it away' });
    if (!said) return false;
    if (said === 'yes' && !(await save(p))) return false;
  }
  await quiet(ask('desk', { do: 'close', id: p.id }));
  const i = papers.indexOf(p);
  papers.splice(i, 1);
  if (paper === p) { paper = null; front(papers[Math.min(i, papers.length - 1)] ?? null); } else drawTop();
  return true;
}

export async function save(p = paper, as = false) {
  await calm();
  let to = p.file;
  if (as || !to) {
    const name = (p.wish || p.file || 'New.pdf').split('/').pop();
    to = await ask('where', { name: as && p.file ? named(name, ' copy') : name, folder: (p.wish || p.file || '').replace(/\/[^/]*$/, '') });
    if (!to) return false;
    if (!/\.pdf$/i.test(to)) to += '.pdf';
  }
  const end = busy('Saves it');
  try { hear(p, { ...(await ask('desk', { do: 'save', id: p.id, to })), changed: [] }); } catch { return false; } finally { end(); }
  say('Saved.');
  return true;
}

// ---- The top ---------------------------------------------------------------------------
function drawTop() {
  $('tabs').replaceChildren(...papers.map((p) => {
    const t = el('div', { className: p === paper ? 'tab on' : 'tab', title: p.file || 'Not saved yet', onclick: () => p !== paper && front(p) }, p.dirty && el('i', { title: 'Not saved yet' }), el('b', { textContent: p.name }),
      el('button', { ariaLabel: `Close ${p.name}`, onclick: (e) => { e.stopPropagation(); shut(p); } }, sign('cross')));
    t.onauxclick = (e) => e.button === 1 && shut(p);
    return t;
  }));
  $('undo').disabled = !paper?.undo;
  $('redo').disabled = !paper?.redo;
  $('save').disabled = !paper?.dirty;
  invoke('asks', { on: papers.some((p) => p.dirty) }).catch(() => {});
  $('modes').replaceChildren(...Object.entries(MODES).map(([id, name]) => {
    const b = el('button', { textContent: name, className: id === at.mode ? 'on' : '', onclick: () => setMode(id) });
    b.setAttribute('role', 'tab');
    b.setAttribute('aria-selected', id === at.mode);
    return b;
  }));
  drawTools();
}
export { drawTop };

async function drawRecent() {
  const all = await invoke('recent').catch(() => []);
  $('recent').replaceChildren(...all.slice(0, 6).map((r) => el('button', { title: r.file, onclick: () => quiet(open(r.file)) }, sign('blank'), el('div', {}, el('b', { textContent: r.name }), el('small', { textContent: r.folder })))));
}

// ---- The pages -------------------------------------------------------------------------
export const zoom = () => paper.zoom || Math.min(Math.max(($('view').clientWidth - 62) / Math.max(...paper.pages.map((p) => p[0]), 1), 0.1), 1.6);
export const sheet = (n) => $('sheets').children[n];
const seen = new Set();
const watcher = new IntersectionObserver((all) => {
  for (const e of all) {
    const n = +e.target.dataset.n;
    if (e.isIntersecting) seen.add(n); else seen.delete(n);
  }
  pump();
  over();
}, { root: $('view'), rootMargin: '500px 0px' });

export const visible = () => [...seen].sort((a, b) => a - b);

/// All pages as empty sheets. What is on them comes when they are looked at.
export function lay() {
  const z = zoom();
  watcher.disconnect();
  seen.clear();
  $('sheets').replaceChildren(...paper.pages.map(([w, h], n) => {
    const s = el('div', { className: 'sheet' }, el('img', { alt: '' }), el('div', { className: 'over' }));
    s.dataset.n = n;
    s.style.cssText = `width:${w * z}px;height:${h * z}px`;
    const shot = paper.shots.get(n);
    if (shot) s.firstChild.src = shot.url; else s.firstChild.hidden = true;
    watcher.observe(s);
    return s;
  }));
  $('fit').textContent = paper.zoom ? `${Math.round(z * 100)}%` : 'Fit';
  where();
}

let pumping = false;
/// One after the other, the one in the middle of the window first.
async function pump() {
  if (pumping) return;
  pumping = true;
  try {
    for (;;) {
      const p = paper;
      if (!p) return;
      const want = zoom() * (window.devicePixelRatio || 1), mid = current();
      const n = visible().filter((n) => n < p.pages.length && (!p.shots.has(n) || p.shots.get(n).old || Math.abs(p.shots.get(n).scale - want) > 0.01)).sort((a, b) => Math.abs(a - mid) - Math.abs(b - mid))[0];
      if (n === undefined) break;
      const shot = { scale: want };
      p.shots.set(n, { ...p.shots.get(n), ...shot, old: false });
      const url = await invoke('desk', { do: 'page', id: p.id, n, scale: want }).catch(() => null);
      if (!url || !p.shots.has(n)) continue;
      p.shots.get(n).url = url;
      if (p === paper && sheet(n)) { sheet(n).firstChild.src = url; sheet(n).firstChild.hidden = false; }
      // Long papers would fill the memory.
      if (p.shots.size > 24) for (const k of p.shots.keys()) if (!seen.has(k) && p.shots.size > 16) { p.shots.delete(k); if (p === paper && sheet(k)) { sheet(k).firstChild.removeAttribute('src'); sheet(k).firstChild.hidden = true; } }
    }
  } finally { pumping = false; }
}

/// A page that was changed: the old picture stays until the new one is there.
function fresh(n) { pump(); over(n); }

export function current() {
  const v = $('view'), all = $('sheets').children;
  const y = v.scrollTop + v.clientHeight * 0.4;
  let a = 0, b = all.length - 1;
  while (a < b) { const m = (a + b) >> 1; if (all[m].offsetTop + all[m].offsetHeight < y) a = m + 1; else b = m; }
  return a;
}

export function go(n, y = 0) {
  if (at.mode === 'pages') setMode('read');
  const s = sheet(n);
  if (s) $('view').scrollTop = s.offsetTop - 20 + Math.max(y * zoom() - 140, 0);
}

let shown = -1;
function where() {
  if (!paper) return;
  const n = current();
  $('where').textContent = `${n + 1} / ${paper.pages.length}`;
  if (n !== shown) {
    shown = n;
    for (const t of $('side').querySelectorAll('.thumb')) t.classList.toggle('on', +t.dataset.n === n);
    $('side').querySelector('.thumb.on')?.scrollIntoView({ block: 'nearest' });
  }
}

export function zoomTo(z, mx = null, my = null) {
  const v = $('view'), old = zoom(), n = current(), s = sheet(n);
  const inside = (v.scrollTop + (my ?? v.clientHeight * 0.4) - s.offsetTop) / old, side = (v.scrollLeft + (mx ?? v.clientWidth / 2) - s.offsetLeft) / old;
  calm();
  paper.zoom = z && Math.min(Math.max(z, 0.1), 6);
  lay();
  const t = sheet(n);
  v.scrollTop = t.offsetTop + inside * zoom() - (my ?? v.clientHeight * 0.4);
  v.scrollLeft = t.offsetLeft + side * zoom() - (mx ?? v.clientWidth / 2);
  pump();
}
const STEPS = [0.1, 0.25, 0.33, 0.5, 0.67, 0.8, 1, 1.25, 1.5, 2, 3, 4, 6];
const nudge = (up) => zoomTo(up ? STEPS.find((s) => s > zoom() + 0.02) ?? 6 : STEPS.findLast((s) => s < zoom() - 0.02) ?? 0.1);

// ---- The small ones at the side --------------------------------------------------------
const thin = new IntersectionObserver((all) => { for (const e of all) if (e.isIntersecting) { thin.unobserve(e.target); small(paper, +e.target.dataset.n, e.target); } }, { rootMargin: '300px' });

async function small(p, n, t) {
  if (!p) return;
  let url = p.small.get(n);
  if (!url) {
    url = await invoke('desk', { do: 'page', id: p.id, n, scale: +t.dataset.k }).catch(() => null);
    if (!url) return;
    p.small.set(n, url);
  }
  t.querySelector('img').src = url;
  t.querySelector('img').hidden = false;
}

function thumb(n, wide) {
  const [w, h] = paper.pages[n];
  const k = Math.min(wide / w, (wide * 1.5) / h);
  const t = el('div', { className: 'thumb' }, el('div', { className: 'pic' }, el('img', { alt: '', hidden: true })), el('span', { textContent: n + 1 }));
  t.firstChild.style.cssText = `width:${w * k}px;height:${h * k}px`;
  Object.assign(t.dataset, { n, k: Math.min((170 / w) * (window.devicePixelRatio || 1), 1) });
  thin.observe(t);
  return t;
}

export function drawSide() {
  if (!paper || at.mode === 'pages') return;
  const held = $('side').scrollTop;
  const toc = paper.toc.map(([level, title, n]) => { const t = el('button', { className: 'toc', textContent: title, title, onclick: () => go(n) }); t.style.paddingLeft = `${level * 9}px`; return t; });
  $('side').replaceChildren(...toc, ...paper.pages.map((_, n) => { const t = thumb(n, 92); t.onclick = () => go(n); return t; }));
  $('side').scrollTop = held;
  shown = -1;
  where();
}

// ---- All pages next to each other ------------------------------------------------------
export function drawGrid() {
  if (!paper || at.mode !== 'pages') return;
  const p = paper, held = $('grid').scrollTop;
  $('grid').replaceChildren(...p.pages.map((_, n) => {
    const t = thumb(n, 138);
    t.classList.toggle('on', p.picked.includes(n));
    t.onpointerdown = (e) => e.button === 0 && hold(e, n);
    t.ondblclick = () => go(n);
    return t;
  }));
  $('grid').scrollTop = held;
  drawTools();
}

let anchor = 0;
function choose(e, n) {
  const p = paper;
  if (e.shiftKey) { const [a, b] = [Math.min(anchor, n), Math.max(anchor, n)]; p.picked = Array.from({ length: b - a + 1 }, (_, i) => a + i); } else if (e.ctrlKey || e.metaKey) { p.picked = p.picked.includes(n) ? p.picked.filter((x) => x !== n) : [...p.picked, n]; anchor = n; } else { p.picked = [n]; anchor = n; }
  for (const t of $('grid').children) t.classList.toggle('on', p.picked.includes(+t.dataset.n));
  drawTools();
}

/// A click picks a page, and dragging moves all that are picked.
function hold(e, n) {
  const p = paper, x = e.clientX, y = e.clientY;
  let to = null;
  const all = [...$('grid').children];
  const move = (m) => {
    if (to === null && Math.hypot(m.clientX - x, m.clientY - y) < 7) return;
    if (to === null && !p.picked.includes(n)) choose({}, n);
    const r = (t) => t.getBoundingClientRect();
    const over = all.findIndex((t) => m.clientY < r(t).bottom + 10 && m.clientX < r(t).left + r(t).width / 2);
    const line = all.findLastIndex((t) => m.clientY > r(t).top - 10);
    to = over >= 0 && r(all[over]).top <= m.clientY + 10 ? over : line + 1;
    all.forEach((t, i) => { t.classList.toggle('held', p.picked.includes(i)); t.classList.toggle('to', i === to); t.classList.toggle('end', to === all.length && i === all.length - 1); });
  };
  const up = (m) => {
    window.removeEventListener('pointermove', move);
    window.removeEventListener('pointerup', up);
    if (to === null) return choose(m, n);
    const order = moved(p.pages.length, p.picked, to);
    for (const t of all) t.classList.remove('held', 'to', 'end');
    if (order.some((v, i) => v !== i)) {
      const first = order.indexOf([...p.picked].sort((a, b) => a - b)[0]);
      p.picked = p.picked.map((_, i) => first + i);
      quiet(change('order', { order }));
    }
  };
  window.addEventListener('pointermove', move);
  window.addEventListener('pointerup', up);
}

// ---- Finding ---------------------------------------------------------------------------
export const find = {
  hits: [], on: -1, turn: 0, text: '',
  clear() { this.turn++; this.hits = []; this.on = -1; this.text = ''; $('hits').textContent = ''; over(); },
  async start(text) {
    const turn = ++this.turn, p = paper, here = current();
    Object.assign(this, { hits: [], on: -1, text });
    if (!text.trim()) return this.clear();
    for (let start = 0; start !== null;) {
      const now = await invoke('desk', { do: 'find', id: p.id, text, start }).catch(() => null);
      if (!now || turn !== this.turn) return;
      this.hits.push(...now.hits);
      if (this.on < 0) { const i = this.hits.findIndex((h) => h[0] >= here); if (i >= 0) this.show(i); }
      this.tell(now.next !== null);
      start = now.next;
    }
    if (this.on < 0 && this.hits.length) this.show(0);
    this.tell(false);
    over();
  },
  tell(more) { $('hits').textContent = this.hits.length ? `${this.on + 1} of ${this.hits.length}${more ? '+' : ''}` : more ? '' : 'Nothing'; },
  show(i) {
    if (!this.hits.length) return;
    this.on = (i + this.hits.length) % this.hits.length;
    go(this.hits[this.on][0], this.hits[this.on][1][1]);
    this.tell(false);
    over();
  },
};
export function look() { if (at.mode === 'pages') setMode('read'); $('find').hidden = false; $('word').focus(); $('word').select(); }
function unlook() { $('find').hidden = true; $('word').value = ''; find.clear(); $('view').focus(); }

// ---- Keys and the rest -----------------------------------------------------------------
const back = async (what) => { await calm(); if (paper?.[what]) quiet(change(what)); };
const pick = async () => { for (const f of await ask('pick')) await quiet(open(f)); };

window.addEventListener('keydown', (e) => {
  const typing = e.target.matches('input, textarea, select, [contenteditable]');
  const ctrl = e.ctrlKey || e.metaKey, k = e.key.toLowerCase();
  if (!$('cards').hidden) return;
  if (ctrl && k === 'o') { e.preventDefault(); return quiet(pick()); }
  if (!paper) return;
  const ways = { s: () => save(paper, e.shiftKey), p: () => printCard(), f: look, w: () => shut(), '=': () => nudge(true), '+': () => nudge(true), '-': () => nudge(false), 0: () => zoomTo(0) };
  if (!typing) Object.assign(ways, { z: () => back(e.shiftKey ? 'redo' : 'undo'), y: () => back('redo') });
  if (ctrl && ways[k]) { e.preventDefault(); return quiet(Promise.resolve(ways[k]())); }
  if (e.key === 'Escape' && !$('menu').hidden) { $('menu').hidden = true; return; }
  if (e.key === 'Escape' && !$('find').hidden) return unlook();
  if (!typing && at.mode === 'pages' && ctrl && k === 'a') { paper.picked = paper.pages.map((_, i) => i); return drawGrid(); }
  toolKey(e, typing);
});

for (const [id, name, way] of [['open', 'plus', () => quiet(pick())], ['undo', 'undo', () => back('undo')], ['redo', 'redo', () => back('redo')], ['look', 'find', look], ['print', 'print', () => printCard()], ['more', 'more', () => more()],
  ['prev', 'up', () => find.show(find.on - 1)], ['next', 'down', () => find.show(find.on + 1)], ['shut', 'cross', unlook], ['less', 'minus', () => nudge(false)], ['larger', 'plus', () => nudge(true)]]) { $(id).append(sign(name)); $(id).onclick = way; }
$('fit').onclick = () => zoomTo(paper.zoom ? 0 : 1);
$('save').onclick = () => quiet(save());
$('pick').onclick = () => quiet(pick());
$('blank').onclick = () => quiet(empty());
$('word').oninput = () => { clearTimeout(find.t); find.t = setTimeout(() => find.start($('word').value), 220); };
$('word').onkeydown = (e) => { if (e.key === 'Enter') { e.preventDefault(); if (find.text !== $('word').value) find.start($('word').value); else find.show(find.on + (e.shiftKey ? -1 : 1)); } };
$('view').addEventListener('scroll', () => { if (!where.t) where.t = setTimeout(() => { where.t = 0; where(); }, 60); });
$('view').addEventListener('wheel', (e) => {
  if (!e.ctrlKey) return;
  e.preventDefault();
  const r = $('view').getBoundingClientRect();
  zoomTo(zoom() * Math.exp(-Math.max(Math.min(e.deltaY, 60), -60) / 220), e.clientX - r.left, e.clientY - r.top);
}, { passive: false });
let sized;
window.addEventListener('resize', () => { clearTimeout(sized); sized = setTimeout(() => paper && !paper.zoom && at.mode !== 'pages' && !tool.busy() && zoomTo(0), 120); });

// Files that are dropped. The page is not told where they are, the program is.
window.addEventListener('dragover', (e) => { e.preventDefault(); document.body.classList.add('over'); });
window.addEventListener('dragleave', (e) => { if (!e.relatedTarget) document.body.classList.remove('over'); });
window.addEventListener('drop', async (e) => {
  e.preventDefault();
  document.body.classList.remove('over');
  const files = await invoke('dropped').catch(() => []);
  if (!files.length) return;
  // In the pages they become part of it.
  if (paper && at.mode === 'pages') return quiet(change('insert', { files, at: paper.pages.length }, 'Puts them in'));
  for (const f of files) await quiet(open(f));
});

globalThis.lwk.leaving = leaving;
globalThis.lwk.called = async () => { for (const f of await invoke('opened')) await quiet(open(f)); };
drawRecent();
globalThis.lwk.called();
export { lockCard, quiet };
