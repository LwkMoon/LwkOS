import { invoke } from './host.js';
import { brief, choices, lines, long, order, size, state, tabs } from './say.js';

const $ = (id) => document.getElementById(id);
const el = (tag, props = {}, ...kids) => {
  const e = Object.assign(document.createElement(tag), props);
  e.append(...kids.filter((k) => k !== null && k !== undefined && k !== false));
  return e;
};
const SIGNS = {
  video: '<rect x="3" y="5" width="18" height="14" rx="3"/><path d="M10 9.3v5.4l4.6-2.7z"/>', music: '<path d="M9 18V6l10-2v12"/><circle cx="6.5" cy="18" r="2.5"/><circle cx="16.5" cy="16" r="2.5"/>',
  picture: '<rect x="3" y="4" width="18" height="16" rx="3"/><circle cx="9" cy="10" r="1.6"/><path d="M4 18l5.5-4.5 3.5 2.5 3-2.5 4.5 4"/>', paper: '<path d="M6 3h8l4 4v14H6zM14 3v4h4M9 12h6M9 16h6"/>',
  archive: '<rect x="3" y="4" width="18" height="5" rx="1.5"/><path d="M5 9v11h14V9M10 13h4"/>', program: '<path d="M12 3l8 4.5v9L12 21l-8-4.5v-9zM4 7.5l8 4.5 8-4.5M12 12v9"/>',
  torrent: '<path d="M6 4v8a6 6 0 0 0 12 0V4h-4v8a2 2 0 0 1-4 0V4zM6 8h4M14 8h4"/>', other: '<path d="M12 4v11M7.5 11l4.5 4.5 4.5-4.5M5 20h14"/>', page: '<circle cx="12" cy="12" r="8.5"/><path d="M3.5 12h17M12 3.5c5 5 5 12 0 17M12 3.5c-5 5-5 12 0 17"/>',
  pause: '<path d="M9 6v12M15 6v12"/>', play: '<path d="M8 5.5v13l10.5-6.5z"/>', cross: '<path d="M6.5 6.5l11 11M17.5 6.5l-11 11"/>', folder: '<path d="M3.5 18V6.5h6l2 2.5h9v9z"/>', again: '<path d="M19 12a7 7 0 1 1-2.2-5.1M19 4v4h-4"/>', up: '<path d="M6 14l6-6 6 6"/>', bin: '<path d="M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13"/>', open: '<path d="M14 5h5v5M19 5l-8 8M17 14v5H5V7h5"/>',
  phone: '<rect x="7" y="3" width="10" height="18" rx="2.5"/><path d="M11 18h2"/>', screen: '<rect x="3" y="5" width="18" height="12" rx="2"/><path d="M9 20h6"/>',
  moon: '<path d="M19 14.5A8 8 0 1 1 10 4.2a6.5 6.5 0 0 0 9 10.3z"/><path d="M17.5 4l.7 1.8 1.8.7-1.8.7-.7 1.8-.7-1.8-1.8-.7 1.8-.7z"/>',
};
const sign = (name) => { const s = el('span', { innerHTML: `<svg viewBox="0 0 24 24">${SIGNS[name] ?? SIGNS.other}</svg>` }); return s.firstChild; };

let rules = null, browsers = [], friends = [], all = { jobs: [] }, looks = 0, picked = null;
const past = Array(95).fill(0);

function say(text) {
  $('word').textContent = text;
  $('word').classList.add('up');
  clearTimeout(say.t);
  say.t = setTimeout(() => $('word').classList.remove('up'), 3800);
}
const ask = (name, args) => invoke(name, args).catch((e) => { say(String(e)); throw e; });
const set = (key, value) => ask('set', { key, value }).then(load);

// ---- What is behind a link ------------------------------------------------------------
async function look(text) {
  if (near) { near = null; $('near').classList.remove('on'); }
  const links = text.trim().split(/\s+/).filter(Boolean);
  if (!links.length) return $('url').focus();
  const turn = ++looks;
  if (links.length > 1) return show({ kind: 'links', title: `${links.length} links`, site: '', list: links.map((url) => ({ url, name: url })) });
  show(null);
  try {
    const v = await invoke('look', { url: links[0] });
    if (turn === looks) show(v);
  } catch (e) {
    if (turn === looks) show({ bad: String(e), url: links[0] });
  }
}

const close = () => { looks++; $('found').hidden = true; $('url').value = ''; };

function chips(list, on, pick) {
  const box = el('div', { className: 'chips' });
  const draw = (now) => box.replaceChildren(...list.map(([key, name, more]) => el('button', { type: 'button', className: key === now ? 'on' : '', onclick: () => { pick(key); draw(key); } }, name, more && el('small', { textContent: more }))));
  draw(on);
  return box;
}

function show(v) {
  const box = $('found');
  box.hidden = false;
  box.className = '';
  if (!v) {
    box.className = 'looks';
    return box.replaceChildren(el('i', { className: 'ring' }), el('p', { textContent: 'Looking what is there' }), el('span', { style: 'flex:1' }), el('button', { className: 'quiet', textContent: 'Cancel', onclick: close }));
  }
  if (v.bad) {
    box.className = 'bad';
    const anyway = el('button', { className: 'quiet', textContent: 'Get it as a file', onclick: () => add({ urls: [v.url], kind: 'file' }) });
    return box.replaceChildren(el('div', {}, el('h1', { textContent: v.bad }), el('div', { className: 'ends' }, el('span'), anyway, el('button', { className: 'quiet', textContent: 'Close', onclick: close }))));
  }
  picked = { ...rules?.shape, part: '', subs: '', all: false };
  let to = null;
  const media = v.kind === 'media' || v.kind === 'list';
  const many = v.list && el('div', { className: 'many' });
  const marks = [];
  const go = el('button', { className: 'gold', textContent: 'Download' });
  const count = () => { if (!many) return; const n = marks.filter((m) => m.box.checked).length; go.textContent = `Download ${n}`; go.disabled = !n; };
  if (many) {
    for (const one of v.list) {
      const tick = el('input', { type: 'checkbox', checked: v.kind !== 'page', onchange: count });
      marks.push({ box: tick, one });
      many.append(el('label', {}, tick, el('span', { textContent: one.title ?? one.name, title: one.url }), el('small', { textContent: one.size ? size(one.size) : one.long ? long(one.long) : '' })));
    }
  }
  const kinds = { video: 'Videos', music: 'Music', picture: 'Pictures', paper: 'Documents', archive: 'Archives', program: 'Programs' };
  const there = v.kind === 'page' ? Object.keys(kinds).filter((k) => v.list.some((o) => o.kind === k)) : [];
  const filter = many && el('div', { className: 'chips' },
    el('button', { textContent: 'All', onclick: () => { marks.forEach((m) => { m.box.checked = true; }); count(); } }),
    ...there.map((k) => el('button', { textContent: kinds[k], onclick: () => { marks.forEach((m) => { m.box.checked = m.one.kind === k; }); count(); } })),
    el('button', { textContent: 'None', onclick: () => { marks.forEach((m) => { m.box.checked = false; }); count(); } }));

  const shapes = el('div', { style: 'display:contents' });
  const draw = () => {
    if (!media) return;
    const video = ['mp4', 'mkv', 'webm'], music = ['mp3', 'm4a', 'opus', 'flac', 'wav'];
    if (!(picked.audio ? music : video).includes(picked.format)) picked.format = picked.audio ? 'mp3' : 'mp4';
    const has = v.sizes?.length || v.kind === 'list';
    if (!has) picked.audio = true;
    const sizes = v.kind === 'list' ? [[0, 'Best'], [2160, '4K'], [1080, '1080p'], [720, '720p']] : choices(v.sizes ?? []).map((s, i) => [i ? s.lines : 0, `${lines(s.lines)}${s.fps > 50 ? ` ${Math.round(s.fps)}` : ''}${s.hdr ? ' HDR' : ''}`, s.size ? size(s.size) : '']);
    if (!sizes.some((s) => s[0] === picked.quality)) picked.quality = sizes.find((s) => s[0] && s[0] <= picked.quality)?.[0] ?? 0;
    shapes.replaceChildren(...[
      has && v.sound !== false && chips([[false, 'Video'], [true, 'Only the sound']], picked.audio, (a) => { picked.audio = a; draw(); }),
      !picked.audio && sizes.length > 0 && chips(sizes, picked.quality, (q) => { picked.quality = q; }),
      chips((picked.audio ? music : video).map((f) => [f, f.toUpperCase()]), picked.format, (f) => { picked.format = f; }),
      v.kind === 'media' && el('div', { className: 'chips' },
        v.long > 0 && el('input', { className: 'field', style: 'width:172px', placeholder: 'Only a part: 1:00-2:30', value: picked.part, oninput: (e) => { picked.part = e.target.value; } }),
        !picked.audio && v.subs?.length > 0 && el('select', { onchange: (e) => { picked.subs = e.target.value; } }, el('option', { value: '', textContent: 'No subtitles' }), ...v.subs.map((s) => el('option', { value: s, textContent: `Subtitles: ${s}` })), el('option', { value: 'all', textContent: 'All subtitles' }))),
    ].filter(Boolean));
  };
  draw();
  count();
  const where = el('button', { className: 'quiet', textContent: 'Another folder', onclick: async () => { to = await ask('pick') ?? to; if (to) where.textContent = to.split('/').pop() || to; } });
  const args = () => {
    if (v.kind === 'torrent') {
      const on = marks.filter((m) => m.box.checked).map((m) => m.one);
      // It is one download, whatever is picked of it.
      const some = many && on.length < v.list.length;
      return { urls: [{ url: v.url, name: v.title, size: some ? on.reduce((a, o) => a + o.size, 0) : v.size, guess: true }], kind: 'torrent', shape: { ...rules?.shape, part: some ? on.map((o) => o.n).join(',') : '' }, folder: to ?? undefined };
    }
    const urls = many ? marks.filter((m) => m.box.checked).map((m) => ({ url: m.one.url, name: m.one.name ?? '', size: m.one.size, sha: m.one.sha, guess: v.kind !== 'model' })) : [{ url: v.url, name: v.title, size: v.size, guess: true, picture: v.picture }];
    return { urls, kind: media ? 'media' : v.kind === 'torrent' ? 'torrent' : v.kind === 'links' ? undefined : 'file', shape: media ? picked : undefined, folder: to ?? (v.kind === 'model' && rules ? `${rules.folder}/${v.title.split('/').pop()}` : undefined) };
  };
  go.onclick = () => add(args());
  const later = el('button', { className: 'quiet', textContent: 'Later', title: 'Only put it on the list', onclick: () => add({ ...args(), later: true }) });
  const face = v.picture ? el('img', { className: 'pic', src: `icon/${v.picture}`, alt: '' }) : el('div', { className: `pic${media ? '' : ' small'}` }, sign(media ? 'video' : v.what ?? (v.kind === 'torrent' ? 'torrent' : v.list ? 'page' : 'other')));
  const facts = [v.by, v.site, long(v.long), v.size ? size(v.size) : '', v.live ? 'Live' : '', v.list ? `${v.list.length} things` : ''].filter(Boolean).join(', ');
  box.replaceChildren(face, el('div', {}, el('h1', { textContent: v.title || v.url }), el('p', { textContent: facts }), filter, many, shapes, el('div', { className: 'ends' }, where, el('span'), el('button', { className: 'quiet', textContent: 'Close', onclick: close }), later, go)));
  go.focus();
}

async function add(args) {
  await ask('add', args);
  close();
  tick();
}

// ---- The list -------------------------------------------------------------------------
const rows = new Map();
function row(j) {
  const act = (name, title, run) => el('button', { title, ariaLabel: title, onclick: run }, sign(name));
  const key = [j.state, j.picture, j.what, !!j.fields, !!j.size].join();
  let r = rows.get(j.id);
  if (!r || r.key !== key) {
    const e = el('div', { className: `row ${j.state}` });
    const job = { id: j.id };
    const acts = {
      runs: [act('pause', 'Pause', () => ask('pause', job).then(tick)), act('cross', 'Stop and remove', () => ask('remove', job).then(tick))],
      waits: [act('up', 'Sooner', () => ask('move', { ...job, by: -1 }).then(tick)), act('pause', 'Pause', () => ask('pause', job).then(tick)), act('cross', 'Remove', () => ask('remove', job).then(tick))],
      paused: [act('play', 'Go on', () => ask('resume', job).then(tick)), act('cross', 'Remove', () => ask('remove', job).then(tick))],
      failed: [act('again', 'Try again', () => ask('resume', job).then(tick)), act('cross', 'Remove', () => ask('remove', job).then(tick))],
      done: [act('open', 'Open', () => ask('open', { file: r.job.file })), act('folder', 'Show in folder', () => ask('folder', { file: r.job.file })), act('bin', 'Put the file in the trash', () => ask('remove', { ...job, file: true }).then(tick)), act('cross', 'Only from this list', () => ask('remove', job).then(tick))],
    }[j.state];
    const name = el('b'), word = el('p'), fast = el('em'), part = el('strong');
    const mid = el('div', {}, el('div', { className: 'line' }, name, fast, part), word);
    e.append(j.picture ? el('img', { className: 'face', src: `icon/${j.picture}`, alt: '' }) : el('div', { className: 'face' }, sign(j.what)), mid, el('nav', {}, ...acts));
    let map = null, bar = null;
    if (j.state === 'runs' || (j.state === 'paused' && j.size)) {
      if (j.fields) mid.append(map = el('div', { className: 'map' }, ...Array.from({ length: 64 }, () => el('i'))));
      else mid.append(bar = el('div', { className: 'bar' }, el('i')));
    }
    if (j.state === 'done') e.ondblclick = () => ask('open', { file: r.job.file });
    r = { e, key, name, word, fast, part, map, bar };
    rows.set(j.id, r);
  }
  r.job = j;
  if (r.name.textContent !== j.name) { r.name.textContent = j.name; r.name.title = j.url; }
  const moves = j.state === 'runs' || j.state === 'paused', full = j.size ? Math.min(100, (j.got / j.size) * 100) : 0;
  r.word.textContent = state(j);
  r.fast.textContent = j.state === 'runs' && j.speed > 0 ? `${size(j.speed)}/s` : '';
  r.part.textContent = moves && j.size ? `${Math.floor(full)}%` : '';
  if (r.map) [...r.map.children].forEach((f, i) => { const n = Number(j.fields[i] ?? 0); f.style.background = n ? `color-mix(in srgb, #e9a23d ${19 + n * 9}%, #26201a)` : ''; });
  if (r.bar) { r.bar.classList.toggle('open', j.state === 'runs' && !j.size); r.bar.firstChild.style.width = j.size ? `${full}%` : ''; }
  return r.e;
}

/// Puts them there, and touches nothing that is there already.
function fill(box, list) {
  if (list.length !== box.children.length || list.some((e, i) => box.children[i] !== e)) box.replaceChildren(...list);
}

let mine = 'now';
const lately = new Map();
function draw() {
  const jobs = order(all.jobs), here = tabs(jobs, mine);
  for (const id of rows.keys()) if (!jobs.some((j) => j.id === id)) rows.delete(id);
  for (const id of lately.keys()) if (!jobs.some((j) => j.id === id)) lately.delete(id);
  for (const id of ['now', 'tabs']) $(id).hidden = !jobs.length;
  if (!jobs.length) {
    $('last').replaceChildren();
    if (!$('list').querySelector('.empty')) $('list').replaceChildren(el('div', { className: 'empty' }, sign('moon'), el('h2', { textContent: 'What do you want?' }), el('p', { textContent: 'Paste any link above, or drop it here. Files come over many connections at once, videos and songs in the quality you pick, and from a page you get everything that is on it.' })));
    return;
  }
  const told = here.all.map((t) => `${t.id}${t.jobs.length}${t.id === here.open}`).join();
  if (draw.told !== told) {
    draw.told = told;
    const at = document.activeElement?.dataset?.tab;
    $('tabs').firstElementChild.replaceChildren(...here.all.map((t) => { const b = el('button', { role: 'tab', ariaSelected: String(t.id === here.open), onclick: () => { mine = t.id; draw(); } }, t.name, el('small', { textContent: t.jobs.length })); b.dataset.tab = t.id; return b; }));
    if (at) $('tabs').querySelector(`[data-tab=${at}]`)?.focus();
  }
  fill($('list'), here.all.find((t) => t.id === here.open).jobs.map(row));
  // What came last is there too, without looking for it.
  const done = here.open === 'now' || here.open === 'waits' ? jobs.filter((j) => j.state === 'done').slice(0, 3) : [];
  fill($('last'), done.map((j) => {
    if (!lately.has(j.id)) lately.set(j.id, el('div', { className: 'late' }, el('button', { title: 'Open', onclick: () => ask('open', { file: j.file }) }, el('span', { className: 'face' }, sign(j.what)), el('span', {}, el('b', { textContent: j.name }), el('small', { textContent: [size(j.size), j.folder && `in ${j.folder.split('/').pop()}`].filter(Boolean).join(', ') }))), el('button', { title: 'Show in folder', ariaLabel: 'Show in folder', onclick: () => ask('folder', { file: j.file }) }, sign('folder'))));
    return lately.get(j.id);
  }));
  $('clear').hidden = here.open !== 'done';
  $('where').textContent = here.open === 'done' || !rules ? '' : `Saved in ${rules.folder.split('/').pop()}${rules.rooms ? ', sorted by kind' : ''}`;
  top();
}

// ---- How fast it is ---------------------------------------------------------------------
function top() {
  const jobs = all.jobs, runs = jobs.filter((j) => j.state === 'runs'), speed = runs.reduce((a, j) => a + j.speed, 0);
  past.push(speed);
  if (past.length > 95) past.shift();
  if (!$('then')) {
    const then = el('select', { id: 'then', title: 'When all is there', onchange: (e) => (e.target.value ? ask('set', { key: 'then', value: e.target.value }) : ask('stay')).then(tick) }, ...[['', 'Then do nothing'], ['sleep', 'Then sleep'], ['off', 'Then turn off'], ['run', 'Then run my command']].map(([v, t]) => el('option', { value: v, textContent: t })));
    $('ends').append(el('button', { id: 'halt', className: 'soft' }), then);
  }
  const waits = jobs.some((j) => j.state === 'waits'), any = runs.length > 0 || waits, stopped = jobs.some((j) => j.state === 'paused');
  const [n, unit] = size(speed).split(' ');
  $('now').classList.toggle('rests', !runs.length);
  $('speed').textContent = runs.length ? n : stopped || waits ? 'Resting' : 'All done';
  $('unit').textContent = runs.length ? `${unit}/s` : '';
  const leaves = all.leaves !== null && all.leaves !== undefined;
  $('sum').className = leaves ? 'warn' : '';
  $('sum').textContent = leaves ? `In ${all.leaves} s the PC ${all.then === 'off' ? 'turns off' : 'sleeps'}. Pick "do nothing" to stop that.` : brief(jobs) + (all.limit && runs.length ? `. Not faster than ${size(all.limit * 1024)}/s` : '');
  if (document.activeElement !== $('then')) $('then').value = all.then ?? '';
  $('halt').hidden = !any && !stopped;
  const word = any ? 'Pause all' : 'Go on with all';
  if ($('halt').textContent !== word) $('halt').replaceChildren(sign(any ? 'pause' : 'play'), word);
  $('halt').onclick = () => ask(any ? 'pause' : 'resume').then(tick);
  graph();
}

function graph() {
  const c = $('graph'), box = c.getBoundingClientRect(), dots = Math.min(2, devicePixelRatio || 1);
  if (!box.width) return;
  const w = Math.round(box.width * dots), h = Math.round(box.height * dots);
  if (c.width !== w || c.height !== h) Object.assign(c, { width: w, height: h });
  const g = c.getContext('2d'), most = Math.max(...past, 1) * 1.15, base = h + 2 * dots;
  g.clearRect(0, 0, w, h);
  if (!past.some(Boolean)) return;
  g.beginPath();
  past.forEach((v, i) => g.lineTo((i / (past.length - 1)) * w, base - (v / most) * h * 0.8));
  g.strokeStyle = '#f4c877'; g.lineWidth = 2 * dots; g.lineJoin = 'round'; g.stroke();
  g.lineTo(w, base); g.lineTo(0, base); g.closePath();
  const fade = g.createLinearGradient(0, 0, 0, h);
  fade.addColorStop(0, 'rgba(233,162,61,.42)'); fade.addColorStop(1, 'rgba(233,162,61,0)');
  g.fillStyle = fade; g.fill();
}

// ---- A browser asks -------------------------------------------------------------------
function knock() {
  let box = document.querySelector('.knock');
  if (!all.asks) return box?.remove();
  if (box) return;
  const say = (yes) => ask('friend', { yes }).then(() => { load(); tick(); });
  box = el('section', { id: 'found', className: 'knock' }, el('div', { className: 'pic small' }, sign('page')), el('div', {}, el('h1', { textContent: `${all.asks} wants to hand its downloads over` }), el('p', { textContent: 'Only say yes if you just clicked that in your browser.' }), el('div', { className: 'ends' }, el('span'), el('button', { className: 'quiet', textContent: 'No', onclick: () => say(false) }), el('button', { className: 'gold', textContent: 'Yes', onclick: () => say(true) }))));
  box.id = '';
  box.style.cssText = 'display:flex;gap:16px;padding:14px;border-radius:20px;background:#16130f;border:1px solid #2c261c';
  box.lastChild.style.cssText = 'flex:1;display:flex;flex-direction:column;gap:6px';
  $('page').before(box);
}

// ---- To a device near you ----------------------------------------------------------------
let near = null;
function sending(files) {
  near = { files: files ?? [], around: [], looks: false, timer: near?.timer };
  toggle(false);
  $('near').classList.add('on');
  drawNear();
  around();
}
async function around() {
  if (!near || near.looks) return;
  near.looks = true;
  near.bad = '';
  drawNear();
  const mine = near;
  try { mine.around = await invoke('around'); } catch (e) { mine.bad = String(e); }
  mine.looks = false;
  if (near === mine) drawNear();
}
function drawNear() {
  const box = $('found');
  box.hidden = false;
  box.className = 'nears';
  const typed = box.querySelector('.field')?.value ?? '', many = near.files.length;
  const give = (to) => ask('hand', { to, files: near.files.map((f) => f.file) }).then(hands);
  const pick = async () => { const got = await ask('files'); if (got.length) { near.files = got; drawNear(); } };
  const kind = (d) => (/mobile|phone/.test(d.kind) ? 'phone' : 'screen');
  const at = el('input', { className: 'field', placeholder: 'Or an address: 192.168.1.20', ariaLabel: 'Address', value: typed, spellcheck: false });
  at.onkeydown = (e) => { if (e.key === 'Enter' && at.value.trim()) { const [address, port] = at.value.trim().split(':'); give({ address, port: Number(port) || 53317 }); } };
  box.replaceChildren(el('div', {},
    el('h1', { textContent: many ? `Send ${many === 1 ? near.files[0].name : `${many} files`}` : 'Send to a device near you' }),
    el('p', { textContent: many ? `${size(near.files.reduce((a, f) => a + f.size, 0))} in all. Nothing leaves your Wi-Fi.` : 'Pick files, or drop them here. Phones and PCs with the free app LocalSend take them, and nothing leaves your Wi-Fi.' }),
    el('div', { className: 'around' }, ...near.around.map((d) => el('button', { className: 'near', disabled: !many, title: d.address, onclick: () => give(d) }, sign(kind(d)), el('b', { textContent: d.name }), el('small', { textContent: d.what || d.address }))),
      near.looks ? el('div', { className: 'seeks' }, el('i', { className: 'ring' }), 'Looking who is there') : !near.around.length && el('div', { className: 'seeks' }, near.bad || 'Nobody answered. Open LocalSend over there, in the same Wi-Fi.')),
    el('div', { className: 'hands' }),
    el('div', { className: 'ends' }, at, el('span'), el('button', { className: 'quiet', textContent: 'Look again', onclick: around }), el('button', { className: 'quiet', textContent: 'Close', onclick: closeNear }), el('button', { className: many ? 'quiet' : 'gold', textContent: many ? 'Other files' : 'Pick files', onclick: pick }))));
  hands();
}
async function hands() {
  if (!near) return;
  clearTimeout(near.timer);
  const all = await invoke('hands').catch(() => []), box = document.querySelector('#found .hands');
  if (!near || !box) return;
  const word = (h) => ({ asks: 'Waits for a yes over there', sends: `${Math.round(h.percent)}%`, done: 'Is there', failed: h.why })[h.state] ?? '';
  box.replaceChildren(...all.slice(-4).reverse().map((h) => el('div', { className: `hand ${h.state}` }, el('b', { textContent: h.name }), el('span', { textContent: word(h) }), el('div', { className: 'bar' }, el('i', { style: `width:${h.state === 'done' ? 100 : h.percent}%` })), ['asks', 'sends'].includes(h.state) && el('button', { ariaLabel: 'Stop', title: 'Stop', onclick: () => ask('letgo', { id: h.id }).then(hands) }, sign('cross')))));
  if (all.some((h) => ['asks', 'sends'].includes(h.state))) near.timer = setTimeout(hands, 300);
}
function closeNear() {
  clearTimeout(near?.timer);
  near = null;
  $('near').classList.remove('on');
  close();
}

// ---- Settings -------------------------------------------------------------------------
async function load() {
  ({ rules, browsers, friends } = await invoke('rules'));
  if (!$('sheet').hidden) settings();
}

function settings() {
  const row = (name, text, ...kids) => el('div', { className: 'set' }, el('div', {}, name, text && el('p', { textContent: text })), ...kids);
  const on = (key, name, text) => row(name, text, el('button', { className: 'switch', role: 'switch', ariaChecked: String(!!rules[key]), ariaLabel: name, onclick: () => set(key, !rules[key]) }));
  const num = (key, name, text) => row(name, text, el('input', { className: 'field', type: 'number', min: 0, value: rules[key], ariaLabel: name, onchange: (e) => set(key, Math.max(0, Math.round(Number(e.target.value) || 0))) }));
  const pick = (key, name, text, list) => row(name, text, el('select', { ariaLabel: name, onchange: (e) => set(key, e.target.dataset.n ? Number(e.target.value) : e.target.value) }, ...list.map(([v, t]) => el('option', { value: v, textContent: t, selected: v === rules[key] }))));
  const hours = Array.from({ length: 24 }, (_, h) => [h, `${h}:00`]);
  const hour = (key) => { const s = el('select', { ariaLabel: key, onchange: (e) => set(key, Number(e.target.value)) }, ...hours.map(([v, t]) => el('option', { value: v, textContent: t, selected: v === rules[key] }))); return s; };
  const tool = el('p', { textContent: 'The helper for videos renews itself every few days.' });
  const at = $('sheet').scrollTop;
  $('sheet').replaceChildren(
    el('h1', {}, 'Settings', el('button', { className: 'quiet', ariaLabel: 'Close', onclick: () => toggle(false) }, sign('cross'))),
    el('h2', { textContent: 'Where' }),
    row('Folder', rules.folder, el('button', { className: 'small', textContent: 'Change', onclick: async () => { const f = await ask('pick'); if (f) set('folder', f); } })),
    on('rooms', 'Sort by kind', 'Videos, Music, Pictures, Documents, Archives and Programs get their own folders in there.'),
    el('h2', { textContent: 'How fast' }),
    num('at_once', 'At the same time', 'So many downloads run together. Up to 10.'),
    num('wires', 'Connections for a file', 'Up to 32. Servers that do not like so many get fewer by themselves.'),
    num('limit', 'Not faster than', 'KB in a second. 0 is as fast as it goes.'),
    row('Only between', 'The same hour twice means always.', hour('from'), hour('to')),
    el('h2', { textContent: 'Videos and songs' }),
    on('sponsor', 'Cut the ads out', 'Leaves out the parts where somebody is paid to talk. Viewers of SponsorBlock marked them, and it asks there about the video.'),
    pick('cookies', 'Use your sign in from', 'Some sites only show a video to people who are signed in. Your sign in stays on this PC and only goes to the site itself.', [['', 'No browser'], ...browsers.map((b) => [b, b])]),
    el('div', { className: 'set' }, el('div', {}, 'Helper for videos', tool), el('button', { className: 'small', textContent: 'Renew now', onclick: async (e) => { e.target.disabled = true; tool.textContent = 'Looking for a newer one'; try { tool.textContent = `Version ${await invoke('tool', { now: true })}`; } catch (x) { tool.textContent = String(x); } e.target.disabled = false; } })),
    el('h2', { textContent: 'Your browser' }),
    on('browser', 'Button in the browser', 'Downloads of your browser come here, with a button on every video.'),
    rules.browser && row('Put it into your browser', 'Opens a folder with the button and how to add it. Takes a minute, once.', el('button', { className: 'small', textContent: 'Show me', onclick: () => ask('button') })),
    ...(rules.browser ? friends.map((f) => row(f.name, 'May hand downloads over.', el('button', { className: 'small', textContent: 'Forget', onclick: () => ask('unfriend', { id: f.id }).then(load) }))) : []),
    el('h2', { textContent: 'Near you' }),
    on('near', 'Take files from others', 'Phones and PCs in this Wi-Fi can send you files with the free app LocalSend. You are asked every time.'),
    el('h2', { textContent: 'When all is there' }),
    row('My command', 'Only runs if you pick "Then run my command" below.', el('input', { className: 'field wide', value: rules.run, spellcheck: false, ariaLabel: 'My command', onchange: (e) => set('run', e.target.value) })),
    on('notify', 'Tell me when one is done', 'A note in the notch, with a button to open it.'),
  );
  $('sheet').scrollTop = at;
}
function toggle(on) {
  $('sheet').hidden = !on;
  $('gear').classList.toggle('on', on);
  if (on) settings();
}

// ---- All of it ------------------------------------------------------------------------
async function tick() {
  try { all = await invoke('list'); } catch (e) { return say(String(e)); }
  draw();
  knock();
}
async function called() {
  const files = await invoke('handed').catch(() => null), word = await invoke('word');
  if (files) return sending(files);
  if (word) { $('url').value = word; look(word); } else $('url').focus();
}
globalThis.lwk.called = called;

$('paste').onsubmit = (e) => { e.preventDefault(); look($('url').value); };
$('url').onpaste = (e) => {
  const text = e.clipboardData.getData('text');
  // Nobody pastes a link to then think about it.
  if (!$('url').value && /^\s*(https?|ftps?|magnet):/i.test(text)) { e.preventDefault(); $('url').value = text.trim().replace(/\s+/g, ' '); look(text); }
};
$('clear').onclick = () => ask('clear').then(tick);
addEventListener('resize', graph);
$('near').onclick = () => (near ? closeNear() : sending());
$('gear').onclick = () => toggle($('sheet').hidden);
document.addEventListener('keydown', (e) => {
  if (e.key === 'Escape') { if (!$('sheet').hidden) toggle(false); else if (near) closeNear(); else if (!$('found').hidden) close(); }
  if ((e.ctrlKey || e.metaKey) && e.key === ',') toggle($('sheet').hidden);
});
document.addEventListener('dragover', (e) => e.preventDefault());
document.addEventListener('drop', (e) => { e.preventDefault(); const t = e.dataTransfer.getData('text/uri-list') || e.dataTransfer.getData('text'); if (/^file:/.test(t)) ask('dropped').then((f) => f.length && sending(f)); else if (t) { $('url').value = t; look(t); } });

await load().catch((e) => say(String(e)));
await tick();
await called();
setInterval(() => { if (!document.hidden) tick(); }, 500);
