// What the mouse does on a page: taking words, marking, writing, moving things, filling in.
import { extract, noteCard, readCard, signCard } from './cards.js';
import { invoke } from './host.js';
import { $, ask, at, change, current, desk, drawGrid, drawSide, drawTop, el, find, go, ico, paper, quiet, say, sheet, visible, zoom } from './main.js';
import { between, box, dragged, hex, joined, lines, nearest, text, thin } from './say.js';
import { sign } from './signs.js';

export const MODES = { read: 'Read', mark: 'Mark', edit: 'Edit', fill: 'Sign', pages: 'Pages' };
/// Each tool: its sign, its name, and how the mouse works with it.
const TOOLS = {
  hand: ['hand', 'Words', 'words'], look: ['scan', 'Copy out of a picture', 'box'],
  Highlight: ['light', 'Highlight', 'words'], Underline: ['under', 'Underline', 'words'], StrikeOut: ['strike', 'Strike out', 'words'], Ink: ['pen', 'Pen', 'free'], Arrow: ['arrow', 'Arrow', 'line'], Line: ['line', 'Line', 'line'],
  Square: ['square', 'Box', 'box'], Circle: ['circle', 'Circle', 'box'], Note: ['note', 'Note', 'spot'], marks: ['hand', 'Change a mark', 'none'],
  words: ['words', 'Words', 'none'], text: ['text', 'New text', 'box'], images: ['picture', 'Pictures', 'none'], black: ['black', 'Black out', 'box'], crop: ['crop', 'Crop', 'box'],
  fields: ['words', 'Fields', 'none'], write: ['text', 'Write', 'spot'], check: ['check', 'Check mark', 'spot'], no: ['cross', 'Cross', 'spot'], date: ['date', 'Date', 'spot'],
};
const SETS = { read: ['hand', 'look'], mark: ['marks', 'Highlight', 'Underline', 'StrikeOut', 'Ink', 'Arrow', 'Line', 'Square', 'Circle', 'Note'], edit: ['words', 'text', 'images', 'black', 'crop'], fill: ['fields', 'write', 'check', 'no', 'date'], pages: [] };
const HINTS = { words: 'Click some words to change them.', images: 'Drag a picture, or click it.', black: 'Draw over what nobody may see. It is gone for good, not only covered.', crop: 'Draw around what should stay.', text: 'Draw a box, and write.', look: 'Draw around something, and its words are read.', marks: 'Click a mark to move it, or to take it off.', write: 'Click where you want to write.', Note: 'Click where the note should be.' };
/// What does not fit under a sign, in fewer words.
const SHORT = { 'Copy out of a picture': 'Picture text', 'Change a mark': 'Change', 'Strike out': 'Strike', 'Check mark': 'Check', 'Save as their own file': 'Take out', 'Add another file': 'Add file', 'Add a picture': 'Add picture' };
const INKS = ['#f4c877', '#7bd88f', '#7fb8ff', '#ff8fa3', '#e5484d', '#14110d'];
const now = { read: 'hand', mark: 'Highlight', edit: 'words', fill: 'fields', pages: '' };
let color = { soft: INKS[0], hard: '#e5484d' }, width = 2, picked = null, held = null, turn = 0;

export const tool = { busy: () => !!held };
const using = () => now[at.mode];
const soft = () => ['Highlight', 'Note'].includes(using());
const spot = (n, e) => { const r = sheet(n).getBoundingClientRect(), z = zoom(); return [(e.clientX - r.left) / z, (e.clientY - r.top) / z]; };

// ---- Modes and the row of tools --------------------------------------------------------
export function setMode(mode) {
  calm();
  const was = at.mode;
  at.mode = mode;
  picked = null;
  const grid = mode === 'pages';
  $('grid').hidden = !grid;
  for (const id of ['side', 'view', 'zoom']) $(id).hidden = grid;
  if (grid) { $('find').hidden = true; drawGrid(); } else { if (was === 'pages') drawSide(); over(); }
  drawTop();
}

function use(id) {
  calm();
  now[at.mode] = id;
  picked = null;
  drawTools();
  over();
}

const button = (name, text, onclick, more = {}) => el('button', { className: 'tool', title: text, onclick, ...more }, sign(name), el('span', { textContent: SHORT[text] ?? text }));

export function drawTools() {
  if (!paper) return;
  const t = using(), row = SETS[at.mode].map((id) => button(TOOLS[id][0], TOOLS[id][1], () => use(id), { className: id === t ? 'tool on' : 'tool' }));
  const cut = () => el('i', { className: 'cut' }), extra = [];
  if (at.mode === 'mark' && t !== 'marks') {
    const key = soft() ? 'soft' : 'hard';
    extra.push(...INKS.map((c) => { const b = el('button', { className: c === color[key] ? 'ink on' : 'ink', title: 'Color', onclick: () => { color[key] = c; drawTools(); } }); b.style.backgroundColor = c; if (c === '#14110d') b.style.boxShadow = 'inset 0 0 0 1px #6b6355'; return b; }));
    if (['Ink', 'Arrow', 'Line', 'Square', 'Circle'].includes(t)) extra.push(cut(), ...[1, 2, 4, 8].map((w) => { const b = button('minus', `${w}`, () => { width = w; drawTools(); }, { className: w === width ? 'tool on' : 'tool', title: 'How thick' }); b.firstChild.style.strokeWidth = 1 + w * 0.8; b.lastChild.remove(); return b; }));
  }
  if (at.mode === 'edit') row.push(cut(), button('plus', 'Add a picture', addPicture));
  if (at.mode === 'fill') { row.unshift(button('sign', 'Sign', addSign), cut()); row.push(button('picture', 'Add a picture', addPicture)); }
  if (at.mode === 'pages') {
    const p = paper, some = [...p.picked].sort((a, b) => a - b), off = { disabled: !some.length }, end = some.length ? some.at(-1) + 1 : p.pages.length;
    const go = (...a) => () => quiet(change(...a));
    row.push(button('turn', 'Turn', go('turn', { which: some, by: 90 }), off), button('twice', 'Copy', go('twice', { which: some }), off), button('bin', 'Delete', go('order', { order: p.pages.map((_, i) => i).filter((i) => !some.includes(i)) }), { disabled: !some.length || some.length === p.pages.length }),
      button('out', 'Save as their own file', () => quiet(extract(some)), off), cut(), button('blank', 'Empty page', go('blank', { at: end })), button('join', 'Add another file', async () => { const files = await ask('pick'); if (files.length) quiet(change('insert', { files, at: end }, 'Puts them in')); }));
    extra.push(el('span', { className: 'hint', textContent: some.length ? `${some.length} picked` : 'Click pages to pick them, and drag them to move them.' }));
  } else if (HINTS[t] && !extra.length) extra.push(el('span', { className: 'hint', textContent: HINTS[t] }));
  $('tools').replaceChildren(...row);
  $('extra').replaceChildren(...extra);
  $('extra').hidden = !extra.length;
  fitting();
}

/** In a narrow window the tools have no names, and if that is not enough the zoom goes over them. */
function fitting() {
  const [tools, zoom, stage] = ['tools', 'zoom', 'stage'].map((id) => document.getElementById(id));
  const meets = () => tools.offsetWidth + 2 * (zoom.offsetWidth + 20) > stage.clientWidth;
  tools.classList.remove('tight');
  stage.classList.remove('high');
  if (meets()) tools.classList.add('tight');
  if (meets()) stage.classList.add('high');
}
addEventListener('resize', fitting);

// ---- What lies over a page -------------------------------------------------------------
const place = (e, [x0, y0, x1, y1]) => { const z = zoom(); Object.assign(e.style, { left: `${x0 * z}px`, top: `${y0 * z}px`, width: `${(x1 - x0) * z}px`, height: `${(y1 - y0) * z}px` }); return e; };
const spotAt = (className, rect, props = {}) => place(el('div', { className, ...props }), rect);

async function wordsOf(n) {
  const p = paper;
  if (!p.words.has(n)) p.words.set(n, invoke('desk', { do: 'words', id: p.id, n }).catch(() => ({ words: [], links: [] })));
  return p.words.get(n);
}

/// Draws it again for one page, or for all that can be seen.
export function over(only) {
  if (!paper || at.mode === 'pages') return;
  const mine = ++turn;
  for (const n of only === undefined ? visible() : [only]) if (sheet(n)) draw(n, mine);
}

async function draw(n, mine) {
  const p = paper, t = using(), o = sheet(n).lastChild;
  o.className = `over ${TOOLS[t][2] === 'words' ? 't-hand' : TOOLS[t][2] === 'none' ? '' : 't-draw'}`;
  const parts = [];
  if (find.hits.length) find.hits.forEach(([m, r], i) => m === n && parts.push(spotAt(i === find.on ? 'hit on' : 'hit', r)));
  if (picked?.n === n) parts.push(...lines(picked.words).map((r) => spotAt('hl', r)));
  const get = (what) => invoke('desk', { do: what, id: p.id, n }).catch(() => []);
  if (t === 'hand') {
    const { links } = await wordsOf(n);
    parts.unshift(...links.map((l) => spotAt('link', l.rect, { title: typeof l.to === 'string' ? l.to : `Page ${l.to + 1}`, onclick: () => (typeof l.to === 'string' ? quiet(ask('link', { to: l.to })) : go(l.to)) })));
  }
  if (t === 'words') parts.push(...(await get('pieces')).map((q) => spotAt('piece', q.rect, { title: 'Change it', onclick: () => edit(n, q) })));
  if (t === 'images') parts.push(...(await get('images')).map((q) => spotAt('pictureframe', q.rect, { onpointerdown: (e) => { e.stopPropagation(); takePicture(n, q, e); } })));
  if (t === 'marks') parts.push(...(await get('marks')).filter((q) => !['Link', 'Popup', 'Widget'].includes(q.kind)).map((q) => spotAt('markframe', q.rect, { title: q.text || 'Change it', onclick: () => takeMark(n, q) })));
  if (at.mode === 'fill' || (p.form && t === 'hand')) parts.push(await fields(n, o));
  if (p !== paper || using() !== t || !sheet(n) || sheet(n).lastChild !== o || (mine !== turn && o.dataset.turn > mine)) return;
  o.dataset.turn = mine;
  const stays = [...o.children].filter((c) => held?.parts.includes(c) || parts.includes(c));
  for (const c of [...o.children]) if (!stays.includes(c)) c.remove();
  o.prepend(...parts.filter((c) => !stays.includes(c)));
}

// ---- Words: taking and marking them ----------------------------------------------------
async function takeWords(n, e) {
  const from = spot(n, e), { words } = await wordsOf(n);
  let last = from, moved = false;
  const a = nearest(words, ...from);
  const show = () => { picked = moved ? { n, words: between(words, a, nearest(words, ...last)) } : null; over(n); };
  const old = picked?.n;
  picked = null;
  if (old !== undefined) over(old);
  follow((m) => { last = spot(n, m); moved ||= Math.hypot(last[0] - from[0], last[1] - from[1]) > 3; show(); }, async () => {
    const t = using();
    if (!picked?.words.length || t === 'hand') return;
    const rects = lines(picked.words);
    picked = null;
    await change('mark', { n, kind: t, rects, color: soft() ? color.soft : color.hard });
  });
}

/// Until the button is let go.
function follow(move, up) {
  const end = (e) => { window.removeEventListener('pointermove', move); window.removeEventListener('pointerup', end); quiet(Promise.resolve(up?.(e))); };
  window.addEventListener('pointermove', move);
  window.addEventListener('pointerup', end);
}

// ---- Drawing ---------------------------------------------------------------------------
function drawShape(n, e, kind) {
  const t = using(), from = spot(n, e), o = sheet(n).lastChild, z = zoom(), ns = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(ns, 'svg');
  svg.setAttribute('class', 'draw');
  const line = document.createElementNS(ns, 'path');
  line.setAttribute('style', `fill:${t === 'black' ? '#000' : 'none'};stroke:${['text', 'crop', 'look'].includes(t) ? '#d68e30' : t === 'black' ? '#000' : color.hard};stroke-width:${['text', 'crop', 'look', 'black'].includes(t) ? 1.5 : width * z};${['text', 'crop', 'look'].includes(t) ? 'stroke-dasharray:5 4' : ''}`);
  svg.append(line);
  o.append(svg);
  const points = [from];
  const path = () => {
    const p = points.map(([x, y]) => [x * z, y * z]);
    if (kind === 'free') return `M${p.map((q) => q.join(' ')).join('L')}`;
    const [a, b] = [p[0], p.at(-1)];
    if (kind === 'line') return `M${a.join(' ')}L${b.join(' ')}`;
    const [x0, y0, x1, y1] = box(a, b);
    if (t !== 'Circle') return `M${x0} ${y0}H${x1}V${y1}H${x0}Z`;
    const [rx, ry] = [(x1 - x0) / 2, (y1 - y0) / 2];
    return `M${x0} ${y0 + ry}a${rx} ${ry} 0 1 0 ${2 * rx} 0a${rx} ${ry} 0 1 0 ${-2 * rx} 0`;
  };
  follow((m) => { for (const q of (kind === 'free' && m.getCoalescedEvents?.()) || [m]) points.push(spot(n, q)); line.setAttribute('d', path()); }, async () => {
    try { await shape(n, t, points); } finally { svg.remove(); }
  });
}

async function shape(n, t, points) {
  const [a, b] = [points[0], points.at(-1)], rect = box(a, b), tiny = rect[2] - rect[0] < 4 && rect[3] - rect[1] < 4;
  if (t === 'Ink') return change('mark', { n, kind: 'Ink', points: [thin(points, 0.4)], color: color.hard, width });
  if (t === 'text') return write(n, tiny ? [a[0], a[1], Math.min(a[0] + 230, paper.pages[n][0] - 8), a[1] + 22] : rect);
  if (tiny) return;
  if (t === 'Line' || t === 'Arrow') return change('mark', { n, kind: t, points: [a, b], color: color.hard, width });
  if (t === 'Square' || t === 'Circle') return change('mark', { n, kind: t, rect, color: color.hard, width });
  if (t === 'black') { await change('black', { n, rects: [rect] }); return say('It is gone. Until you save it, Undo still brings it back.'); }
  if (t === 'crop') return change('crop', { which: [n], rect });
  const said = await desk('look', { n, rect });
  if (said) await readCard(said); else say('There are no words in there that can be read.');
}

async function click(n, e) {
  const [x, y] = spot(n, e), t = using();
  if (t === 'Note') { const said = await noteCard(); if (said) await change('mark', { n, kind: 'Note', points: [[x - 9, y - 9]], text: said, color: color.soft }); return; }
  if (t === 'check') return change('mark', { n, kind: 'Ink', points: [[[x - 5, y], [x - 1.5, y + 4], [x + 6, y - 6]]], color: '#14110d', width: 1.8 });
  if (t === 'no') { await change('mark', { n, kind: 'Ink', points: [[[x - 4.5, y - 4.5], [x + 4.5, y + 4.5]], [[x + 4.5, y - 4.5], [x - 4.5, y + 4.5]]], color: '#14110d', width: 1.8 }); return; }
  const r = [x, y - 8, Math.min(x + 230, paper.pages[n][0] - 8), y + 8];
  write(n, r, t === 'date' ? new Date().toLocaleDateString() : '', 11);
}

// This is read before main.js, so it looks for the page itself.
const sheets = document.getElementById('sheets');
sheets.addEventListener('pointerdown', (e) => {
  const s = e.target.closest?.('.sheet');
  if (e.button !== 0 || !s || e.target.closest('.box, .edit, .float, .field, .link, .piece, .pictureframe, .markframe')) return;
  const n = +s.dataset.n, kind = TOOLS[using()]?.[2];
  $('view').focus();
  e.preventDefault();
  if (held) return calm();
  if (kind === 'words') takeWords(n, e); else if (kind === 'spot') follow(() => {}, () => click(n, e)); else if (kind !== 'none') drawShape(n, e, kind);
});
sheets.addEventListener('dblclick', async (e) => {
  const s = e.target.closest?.('.sheet');
  if (!s || using() !== 'hand' || !e.target.classList.contains('over')) return;
  const n = +s.dataset.n, { words } = await wordsOf(n), i = nearest(words, ...spot(n, e));
  if (i >= 0) { picked = { n, words: [words[i]] }; over(n); }
});

// ---- Things that are held: a box with corners, or words that are written ----------------
/// Lets go of it, and keeps what was done.
export async function calm(keep = true) {
  const h = held;
  held = null;
  if (!h) return;
  h.parts[1].remove();
  try {
    // The words are read while they can still be seen, and stay until the page has them.
    if (keep) { h.parts[0].style.pointerEvents = 'none'; await quiet(Promise.resolve(h.done())); }
  } finally { h.parts[0].remove(); }
}

function beside(bar, rect, n) {
  const z = zoom(), top = rect[1] * z > 56, right = rect[2] * z + 14;
  // Something new has its button right next to it, if there is room.
  const next = bar.classList.contains('new') && right + bar.offsetWidth < paper.pages[n][0] * z;
  bar.classList.toggle('next', next);
  if (next) return Object.assign(bar.style, { left: `${right}px`, top: `${((rect[1] + rect[3]) * z - bar.offsetHeight) / 2}px` });
  bar.style.left = `${Math.max(Math.min(rect[0] * z, paper.pages[n][0] * z - 330), 0)}px`;
  bar.style.top = top ? `${rect[1] * z - 50}px` : `${rect[3] * z + 12}px`;
}

/// A box that can be dragged and made larger. `bar` is what stands over it.
function hold(n, rect, { picture, bar = [], grips = ['nw', 'ne', 'sw', 'se'], keep = true, done, start, soft, fresh }) {
  calm();
  const b = spotAt(soft ? 'box soft' : 'box', rect), f = el('div', { className: fresh ? 'float new' : 'float' }, ...bar);
  if (picture) b.append(el('img', { src: picture, alt: '' }));
  const first = rect;
  const grab = (e, grip) => {
    e.preventDefault();
    e.stopPropagation();
    const from = spot(n, e), old = rect;
    follow((m) => { const [x, y] = spot(n, m); rect = dragged(old, grip, x - from[0], y - from[1], keep && !m.shiftKey); place(b, rect); beside(f, rect, n); });
  };
  for (const g of grips) b.append(el('b', { className: g, onpointerdown: (e) => grab(e, g) }));
  b.onpointerdown = (e) => grab(e, '');
  held = { n, parts: [b, f], done: () => done(rect, rect !== first) };
  sheet(n).lastChild.append(b, f);
  if (!bar.length) f.hidden = true;
  beside(f, rect, n);
  if (start) grab(start, '');
  return b;
}

const MOVES = ['Square', 'Circle', 'Ink', 'Line', 'Text', 'Stamp', 'FreeText'];
function takeMark(n, q) {
  const off = () => { calm(false); quiet(change('remark', { n, ref: q.ref, gone: true })); };
  const say = async () => { calm(false); const said = await noteCard(q.text); if (said !== null) quiet(change('remark', { n, ref: q.ref, ...(said || q.kind !== 'Text' ? { text: said } : { gone: true }) })); };
  const inks = INKS.map((c) => { const b = el('button', { className: 'ink', title: 'Color', onclick: () => { calm(false); quiet(change('remark', { n, ref: q.ref, color: c })); } }); b.style.backgroundColor = c; return b; });
  hold(n, q.rect, { soft: true, keep: false, grips: ['Square', 'Circle', 'Ink'].includes(q.kind) ? undefined : [], bar: [...inks, el('i', { className: 'cut' }), ico('note', 'Note', say), ico('bin', 'Take it off', off)],
    done: (rect, moved) => moved && MOVES.includes(q.kind) && change('remark', { n, ref: q.ref, rect }) });
}

function takePicture(n, q, start) {
  const act = (more) => { calm(false); quiet(change('image', { n, i: q.i, ...more })); };
  const other = async () => { const f = await ask('pick', { pictures: true }); if (f.length) act({ file: f[0] }); };
  hold(n, q.rect, { start, bar: [ico('turn', 'Turn it', () => act({ turn: 90 })), ico('picture', 'Another picture', () => quiet(other())), ico('bin', 'Take it away', () => act({ gone: true }))], done: (rect, moved) => moved && change('image', { n, i: q.i, rect }) });
}

/// Something new that is put on the page in front.
function bring(picture, w, h, file) {
  const n = current(), s = sheet(n), v = $('view'), z = zoom(), [pw, ph] = paper.pages[n];
  const y = Math.min(Math.max((v.scrollTop + v.clientHeight * 0.45 - s.offsetTop) / z, h / 2 + 8), Math.max(ph - h / 2 - 8, h / 2));
  const rect = [pw / 2 - w / 2, y - h / 2, pw / 2 + w / 2, y + h / 2];
  const done = (rect) => change('stamp', { n, rect, file });
  hold(n, rect, { picture, done, fresh: true, bar: [el('button', { className: 'gold', textContent: 'Put it here', onclick: () => calm() }), ico('cross', 'Leave it', () => calm(false))] });
}
const sizeOf = (src) => new Promise((well, fail) => { const i = new Image(); i.onload = () => well([i.naturalWidth, i.naturalHeight]); i.onerror = () => fail(new Error('no picture')); i.src = src; });

async function addPicture() {
  const files = await ask('pick', { pictures: true });
  if (!files.length) return;
  const src = await desk('peek', { file: files[0] }), [w, h] = await sizeOf(src), [pw, ph] = paper.pages[current()];
  const k = Math.min(0.75, (pw * 0.6) / w, (ph * 0.5) / h);
  bring(src, w * k, h * k, files[0]);
}

async function addSign() {
  let src = await signCard();
  if (!src) return;
  if (!src.startsWith('data:')) src = await desk('peek', { file: src, signature: true });
  const [w, h] = await sizeOf(src), k = Math.min(150 / w, 60 / h);
  bring(src, w * k, h * k, src);
}

// ---- Writing ---------------------------------------------------------------------------
const FACES = (l) => `${l.font && !/^f\d+$/.test(l.font) ? `"${l.font.split('+').pop().split(/[-,]/)[0]}", ` : ''}${l.mono ? '"Liberation Mono", monospace' : l.serif ? '"Liberation Serif", serif' : '"Liberation Sans", "IBM Plex Sans", sans-serif'}`;

/// What was written, with how each part of it looks.
function runsOf(e, looks, k) {
  const out = [];
  const walk = (node, look) => {
    if (node.nodeType === 3) {
      const s = getComputedStyle(node.parentElement);
      out.push({ text: node.data.replace(/\u00a0/g, ' ').replace(/\u200b/g, ''), look: { ...look, bold: +s.fontWeight >= 600, italic: s.fontStyle === 'italic', color: hex(s.color), ...(s.textDecorationLine?.includes('underline') ? { under: true } : {}), size: Math.round(look.size * k * 100) / 100 } });
    } else if (node.nodeName === 'BR') { if (node.nextSibling || node.parentElement !== e) out.push({ text: '\n', look: { ...look, size: Math.round(look.size * k * 100) / 100 } }); } else {
      const mine = node.dataset?.i ? looks[+node.dataset.i] : look;
      if (['DIV', 'P'].includes(node.nodeName) && out.length) out.push({ text: '\n', look: out.at(-1).look });
      node.childNodes.forEach((c) => walk(c, mine));
    }
  };
  e.childNodes.forEach((c) => walk(c, looks[0]));
  // A line break looks like the words before it.
  out.forEach((r, i) => { if (r.text === '\n' && i) r.look = out[i - 1].look; });
  const all = joined(out);
  while (all.length && !all.at(-1).text.trimEnd()) all.pop();
  return all;
}

/// The color of the paper there, so that the old words do not shine through.
function ground(n, rect) {
  try {
    const i = sheet(n).firstChild, c = el('canvas', { width: 1, height: 1 }).getContext('2d'), k = i.naturalWidth / paper.pages[n][0];
    c.drawImage(i, Math.max((rect[0] - 2.5) * k, 0), Math.max((rect[1] + 1) * k, 0), 1, 1, 0, 0, 1, 1);
    const d = c.getImageData(0, 0, 1, 1).data;
    return `rgb(${d[0]},${d[1]},${d[2]})`;
  } catch { return '#fff'; }
}

/// Words that are there, to be changed.
function edit(n, q) {
  const looks = q.runs.map((r) => r.look);
  editor(n, q.rect, { looks, align: q.align, step: q.step, one: q.lines.length === 1, ground: ground(n, q.rect), fill: q.runs.map((r, i) => part(r.text, i, r.look)), old: joined(q.runs),
    done: (runs, { align, dx, dy, wide }) => change('write', { n, piece: { ...q, align }, runs, dx, dy, wide }) });
}

/// New words.
function write(n, rect, words = '', size = 13) {
  const look = { size, color: '#14110d', bold: false, italic: false };
  editor(n, rect, { looks: [look], align: 'left', step: 1.25, one: false, ground: 'transparent', fill: words ? [part(words, 0, look)] : [], old: [], fresh: true,
    done: (runs, { align, dx, dy, wide }) => change('text', { n, rect: [rect[0] + dx, rect[1] + dy, (wide ? rect[0] + wide : rect[2]) + dx, rect[3] + dy], runs, align }) });
}

function part(text, i, look) {
  const s = el('span', { textContent: text });
  s.dataset.i = i;
  const z = zoom();
  Object.assign(s.style, { fontSize: `${look.size * z}px`, fontWeight: look.bold ? 700 : 400, fontStyle: look.italic ? 'italic' : 'normal', color: look.color, fontFamily: FACES(look) });
  return s;
}

function editor(n, rect, { looks, align, step, one, ground, fill, old, fresh, done }) {
  calm();
  const z = zoom(), e = el('div', { className: 'edit', contentEditable: 'true', spellcheck: false }, ...fill);
  let k = 1, dx = 0, dy = 0, wide = 0;
  const first = { align };
  Object.assign(e.style, { left: `${rect[0] * z}px`, top: `${rect[1] * z}px`, [one ? 'minWidth' : 'width']: `${(rect[2] - rect[0] + 2) * z}px`, maxWidth: `${(paper.pages[n][0] - rect[0] - 4) * z}px`, minHeight: `${(rect[3] - rect[1]) * z}px`, lineHeight: step, textAlign: align, background: ground, color: looks[0].color, fontSize: `${looks[0].size * z}px`, fontFamily: FACES(looks[0]) });
  const f = el('div', { className: 'float' });
  const keep = (b) => { b.onpointerdown = (x) => x.preventDefault(); return b; };
  const sized = (by) => { k = Math.max(0.2, k * by); for (const s of e.querySelectorAll('[data-i]')) s.style.fontSize = `${looks[+s.dataset.i].size * k * z}px`; e.style.fontSize = `${looks[0].size * k * z}px`; size.textContent = Math.round(looks[0].size * k * 10) / 10; };
  const size = el('span', { className: 'size', title: 'Size', textContent: Math.round(looks[0].size * 10) / 10 });
  const ink = el('input', { type: 'color', value: looks[0].color, title: 'Color' });
  const style = (what) => () => { if (getSelection().isCollapsed) { const r = document.createRange(); r.selectNodeContents(e); getSelection().removeAllRanges(); getSelection().addRange(r); } document.execCommand('styleWithCSS', false, true); document.execCommand(what); };
  ink.oninput = () => { const s = getSelection(); if (!s.rangeCount || s.isCollapsed || !e.contains(s.anchorNode)) { const r = document.createRange(); r.selectNodeContents(e); s.removeAllRanges(); s.addRange(r); } document.execCommand('styleWithCSS', false, true); document.execCommand('foreColor', false, ink.value); if (!e.textContent) { looks[0].color = ink.value; e.style.color = ink.value; } };
  const sides = ['left', 'center', 'right'].map((a) => keep(ico(a, a === 'left' ? 'At the left' : a === 'right' ? 'At the right' : 'In the middle', () => { align = a; e.style.textAlign = a; sides.forEach((b, i) => b.classList.toggle('on', ['left', 'center', 'right'][i] === a)); }, a === align)));
  const mover = ico('hand', 'Drag it somewhere else', () => {});
  mover.onpointerdown = (x) => {
    x.preventDefault();
    const from = spot(n, x), [ox, oy] = [dx, dy];
    follow((m) => { const q = spot(n, m); dx = ox + q[0] - from[0]; dy = oy + q[1] - from[1]; e.style.left = `${(rect[0] + dx) * z}px`; e.style.top = `${(rect[1] + dy) * z}px`; beside(f, [rect[0] + dx, rect[1] + dy, rect[2] + dx, rect[3] + dy], n); });
  };
  const edge = ico('arrow', 'Drag it to make it wider', () => {});
  edge.onpointerdown = (x) => { x.preventDefault(); const from = spot(n, x), w = e.offsetWidth / z; follow((m) => { wide = Math.max(w + spot(n, m)[0] - from[0], 20); e.style.width = `${wide * z}px`; e.style.minWidth = '0'; }); };
  const gone = keep(ico('bin', 'Take it away', () => { e.replaceChildren(); calm(!fresh); }));
  f.append(mover, edge, el('i', { className: 'cut' }), keep(ico('minus', 'Smaller', () => sized(1 / 1.08))), size, keep(ico('plus', 'Larger', () => sized(1.08))), el('i', { className: 'cut' }), keep(ico('bold', 'Bold', style('bold'))), keep(ico('italic', 'Slanted', style('italic'))), keep(ico('under', 'Underlined', style('underline'))), ink, ...sides,
    el('i', { className: 'cut' }), gone, keep(el('button', { className: 'gold', textContent: 'Done', onclick: () => calm() })));
  e.onkeydown = (x) => {
    x.stopPropagation();
    if (x.key === 'Escape') { x.preventDefault(); calm(false); $('view').focus(); } else if (x.key === 'Enter' && (x.ctrlKey || x.metaKey)) { x.preventDefault(); calm(); } else if (x.key === 'Enter') { x.preventDefault(); document.execCommand('insertLineBreak'); } else if ((x.ctrlKey || x.metaKey) && x.key.toLowerCase() === 's') { x.preventDefault(); calm().then(() => $('save').click()); }
  };
  e.onpaste = (x) => { x.preventDefault(); document.execCommand('insertText', false, x.clipboardData.getData('text/plain')); };
  held = { n, parts: [e, f], done: () => {
    const runs = runsOf(e, looks, k);
    const same = JSON.stringify(runs.map((r) => [r.text, r.look.size, r.look.bold, r.look.italic, r.look.color])) === JSON.stringify(trimmedEnd(old).map((r) => [r.text, r.look.size, r.look.bold, r.look.italic, r.look.color]));
    if (fresh ? !runs.length : same && !dx && !dy && !wide && align === first.align) return;
    return done(runs, { align, dx, dy, wide });
  } };
  sheet(n).lastChild.append(e, f);
  beside(f, rect, n);
  e.focus();
  const s = getSelection();
  s.selectAllChildren(e);
  s.collapseToEnd();
}
function trimmedEnd(runs) { const all = runs.map((r) => ({ ...r })); while (all.length && !all.at(-1).text.trimEnd()) all.pop(); return all; }

// ---- Forms -----------------------------------------------------------------------------
async function fields(n, o) {
  const there = o.querySelector('.fields');
  // Somebody is writing in one of them.
  if (there?.contains(document.activeElement)) return there;
  const all = await invoke('desk', { do: 'fields', id: paper.id, n }).catch(() => []), z = zoom();
  const fill = (q, value) => quiet(change('fill', { n, ref: q.ref, value }));
  const box = el('div', { className: 'fields' });
  for (const q of all) {
    let e;
    const size = `${Math.min(q.size || 11, (q.rect[3] - q.rect[1]) * 0.78) * z}px`;
    if (q.kind === 'CheckBox' || q.kind === 'RadioButton') {
      e = el('button', { className: 'field', title: q.name, onclick: () => { if (q.kind === 'RadioButton' && q.on) return; q.on = !q.on; e.replaceChildren(...(q.on ? [sign('check')] : [])); fill(q, q.on); } }, q.on && sign('check'));
      e.setAttribute('role', q.kind === 'CheckBox' ? 'checkbox' : 'radio');
      e.setAttribute('aria-checked', q.on);
    } else if (q.kind === 'ComboBox' || q.kind === 'ListBox') {
      e = el('select', { className: 'field', title: q.name, onchange: () => fill(q, e.value) }, ...(q.choices.includes(q.value) ? [] : [el('option', { value: q.value, textContent: q.value })]), ...q.choices.map((c) => el('option', { value: c, textContent: c })));
      e.value = q.value;
    } else if (q.kind === 'Text') {
      e = el(q.many ? 'textarea' : 'input', { className: 'field', title: q.name, value: q.value, onchange: () => fill(q, e.value), spellcheck: false });
      if (q.most) e.maxLength = q.most;
      e.onkeydown = (x) => { x.stopPropagation(); if (x.key === 'Escape') e.blur(); };
    } else continue;
    e.disabled = q.locked;
    e.style.fontSize = size;
    box.append(place(e, q.rect));
  }
  return box;
}

// ---- Keys ------------------------------------------------------------------------------
export function key(e, typing) {
  if (typing) return;
  const ctrl = e.ctrlKey || e.metaKey, k = e.key;
  if (ctrl && k.toLowerCase() === 'c' && picked) { e.preventDefault(); quiet(ask('copy', { text: text(picked.words) }).then(() => say('Copied.'))); return; }
  if (ctrl && k.toLowerCase() === 'a' && using() === 'hand') { e.preventDefault(); const n = current(); wordsOf(n).then(({ words }) => { picked = { n, words }; over(n); }); return; }
  if (ctrl) return;
  if (k === 'Escape') { if (held) calm(false); else if (picked) { const n = picked.n; picked = null; over(n); } return; }
  if ((k === 'Delete' || k === 'Backspace') && at.mode === 'pages') return $('tools').querySelector('[title=Delete]')?.click();
  if ((k === 'Delete' || k === 'Backspace') && held) return held.parts[1].querySelector('[title^="Take it"]')?.click();
  if (at.mode === 'pages') return;
  const v = $('view'), h = v.clientHeight - 60;
  const to = { PageDown: () => v.scrollBy(0, h), PageUp: () => v.scrollBy(0, -h), ' ': () => v.scrollBy(0, e.shiftKey ? -h : h), ArrowDown: () => v.scrollBy(0, 60), ArrowUp: () => v.scrollBy(0, -60), ArrowRight: () => go(Math.min(current() + 1, paper.pages.length - 1)), ArrowLeft: () => go(Math.max(current() - 1, 0)), Home: () => go(0), End: () => go(paper.pages.length - 1) }[k];
  if (to) { e.preventDefault(); to(); }
}
