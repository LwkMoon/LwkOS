import { invoke } from './host.js';
import { became, less, parts, plain, size, wishes } from './say.js';

const $ = (id) => document.getElementById(id);
const el = (tag, props = {}, ...kids) => {
  const e = Object.assign(document.createElement(tag), props);
  e.append(...kids.filter((k) => k !== null && k !== undefined && k !== false));
  return e;
};
const SIGNS = {
  Picture: '<rect x="3" y="4" width="18" height="16" rx="3"/><circle cx="9" cy="10" r="1.6"/><path d="M4 18l5.5-4.5 3.5 2.5 3-2.5 4.5 4"/>', Drawing: '<path d="M4 20l4-1L19 8l-3-3L5 16zM14 7l3 3"/>',
  Video: '<rect x="3" y="5" width="18" height="14" rx="3"/><path d="M10 9.3v5.4l4.6-2.7z"/>', Sound: '<path d="M9 18V6l10-2v12"/><circle cx="6.5" cy="18" r="2.5"/><circle cx="16.5" cy="16" r="2.5"/>',
  Text: '<path d="M6 3h8l4 4v14H6zM14 3v4h4M9 12h6M9 16h6"/>', Sheet: '<rect x="4" y="4" width="16" height="16" rx="2"/><path d="M4 10h16M4 15h16M10 4v16"/>', Archive: '<rect x="3" y="4" width="18" height="5" rx="1.5"/><path d="M5 9v11h14V9M10 13h4"/>',
  Font: '<path d="M5 19l6-14h2l6 14M8 13h8"/>', Data: '<path d="M9 4c-4 0 0 8-4 8 4 0 0 8 4 8M15 4c4 0 0 8 4 8-4 0 0 8-4 8"/>', cross: '<path d="M6.5 6.5l11 11M17.5 6.5l-11 11"/>', folder: '<path d="M3.5 18V6.5h6l2 2.5h9v9z"/>', bin: '<path d="M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13"/>',
  on: '<path d="M5 12h13M13 7l5 5-5 5"/>', words: '<path d="M5 7V5h14v2M12 5v14M9 19h6"/>', clean: '<path d="M12 21s-6.500-5.800-6.500-11a6.500 6.500 0 0 1 11-4.700M18.400 9c.5 5-6.400 12-6.400 12M4 4l16 16"/>',
  turn: '<path d="M5 11a7 7 0 0 1 12.5-3.5L20 10M20 5v5h-5M19 13a7 7 0 0 1-12.5 3.5L4 14M4 19v-5h5"/>',
};
SIGNS.Pdf = SIGNS.Slides = SIGNS.Book = SIGNS.Subtitle = SIGNS.Text;
const sign = (name) => el('span', { innerHTML: `<svg viewBox="0 0 24 24">${SIGNS[name] ?? SIGNS.Text}</svg>` }).firstChild;

const GOALS = { docx: 'word', one: 'pdf', small: 'small', clean: 'clean', txt: 'text' };
let files = [], about = { files: [], goals: [], office: true }, goal = '', wish = {}, jobs = [], fetching = '', turns = 0;

function say(text) {
  $('word').textContent = text;
  $('word').classList.add('up');
  clearTimeout(say.t);
  say.t = setTimeout(() => $('word').classList.remove('up'), 3800);
}
const ask = (name, args) => invoke(name, args).catch((e) => { say(String(e)); throw e; });

// ---- The files and what they can become --------------------------------------------------
async function take(more) {
  files = [...new Set([...files, ...more])];
  const turn = ++turns;
  const now = await ask('about', { files });
  if (turn !== turns) return;
  about = now;
  if (!about.goals.some((g) => g.id === goal)) { goal = about.goals[0]?.id ?? ''; }
  draw();
}

const heavy = () => about.files.some((f) => ['Text', 'Sheet', 'Slides'].includes(f.kind) && !(/\.(txt|md|html?)$/i.test(f.name) && ['pdf', 'html'].includes(goal)));

function draw() {
  $('start').hidden = $('ways').hidden = files.length > 0;
  $('all').classList.toggle('busy', files.length > 0);
  $('work').hidden = !files.length;
  $('files').replaceChildren(...about.files.slice(0, 40).map((f) => el('div', { className: 'file', title: f.file }, sign(f.kind), el('b', { textContent: f.name }), el('small', { textContent: f.size ? size(f.size) : '' }),
    el('button', { ariaLabel: `Take ${f.name} away`, onclick: () => { files = files.filter((x) => x !== f.file); files.length ? take([]) : draw(); } }, sign('cross')))),
  about.files.length > 40 && el('div', { className: 'file', textContent: `and ${about.files.length - 40} more` }) || '');
  $('goals').replaceChildren(...about.goals.map((g) => {
    const b = el('button', { className: g.id === goal ? 'goal on' : 'goal', onclick: () => { goal = g.id; draw(); } }, el('b', { textContent: g.name }), el('small', { textContent: g.word }));
    b.setAttribute('role', 'option');
    b.setAttribute('aria-selected', g.id === goal);
    return b;
  }));
  drawWishes();
}

const FIELDS = {
  quality: () => slide('Quality', 'quality', 0, 100, (v) => (v ? `${v}` : 'Best for most')),
  side: () => pick('Size', 'side', about.files[0]?.kind === 'Video' ? [[0, 'As it is'], [2160, '4K'], [1440, '1440p'], [1080, '1080p'], [720, '720p'], [480, '480p'], [360, '360p']]
    : [[0, 'As it is'], [3840, '3840 px'], [2560, '2560 px'], [1920, '1920 px'], [1280, '1280 px'], [800, '800 px'], [400, '400 px']]),
  turn: () => pick('Turn', 'turn', [[0, 'No'], [90, 'To the right'], [270, 'To the left'], [180, 'Upside down']]),
  grey: () => tick('Without colors', 'grey'),
  clean: () => tick('Without place, date and camera', 'clean'),
  part: () => text('Only a part', 'part', '0:10-1:30'),
  mute: () => tick('Without sound', 'mute'),
  fps: () => pick('Pictures in a second', 'fps', [[0, 'Best for most'], [60, '60'], [30, '30'], [24, '24'], [15, '15'], [10, '10'], [1, '1']]),
  rate: () => pick('Sound', 'rate', [[0, 'Best for most'], [320, '320 kbit'], [256, '256 kbit'], [192, '192 kbit'], [128, '128 kbit'], [96, '96 kbit'], [64, '64 kbit']]),
  dots: () => pick('Sharpness', 'dots', [[0, 'For screens'], [72, 'Small'], [300, 'For printing'], [600, 'Very fine']]),
  pages: () => text('Pages', 'pages', 'All, or 1-3,7'),
};
const row = (name, ...kids) => el('label', { className: 'wish' }, el('span', { textContent: name }), ...kids);
function slide(name, key, min, max, word) {
  const out = el('output', { textContent: word(wish[key] || 0) });
  return row(name, el('input', { type: 'range', min, max, step: 5, value: wish[key] || 0, oninput: (e) => { wish[key] = Number(e.target.value); out.textContent = word(wish[key]); } }), out);
}
function pick(name, key, list) {
  const s = el('select', { onchange: (e) => { wish[key] = Number(e.target.value); } }, ...list.map(([v, t]) => el('option', { value: v, textContent: t })));
  s.value = String(wish[key] || 0);
  if (s.selectedIndex < 0) s.value = '0';
  return row(name, s);
}
const tick = (name, key) => row(name, el('input', { type: 'checkbox', checked: Boolean(wish[key]), onchange: (e) => { wish[key] = e.target.checked; } }));
const text = (name, key, hint) => row(name, el('input', { type: 'text', className: 'field', placeholder: hint, value: wish[key] || '', spellcheck: false, oninput: (e) => { wish[key] = e.target.value.trim(); } }));

const fits = () => wishes(about.files.map((f) => f.kind), goal);
/// Only what this goal knows, so that an old wish does not sneak in.
const wanted = () => { const k = new Set([...fits(), 'folder']); return plain(Object.fromEntries(Object.entries(wish).filter(([n]) => k.has(n)))); };

function drawWishes() {
  const where = el('button', { className: 'small', type: 'button', textContent: wish.folder ? wish.folder.split('/').pop() : 'Next to the old one', onclick: async () => { wish.folder = wish.folder ? '' : (await ask('pickfolder')) || ''; drawWishes(); } });
  $('wishes').replaceChildren(...fits().map((w) => FIELDS[w]()), row('Goes', where));
  const need = heavy() && !about.office;
  $('note').textContent = need ? (fetching === 'runs' ? 'LibreOffice is on its way. This takes a few minutes.' : 'Papers need LibreOffice. It is fetched once: about 125 MB, and it takes your password.') : 'The old files stay as they are.';
  $('go').textContent = need ? (fetching === 'runs' ? 'Fetching' : 'Fetch it') : files.length > 1 ? `Turn ${files.length}` : 'Turn';
  $('go').disabled = need && fetching === 'runs';
  $('go').onclick = need ? () => ask('office').then(tick_) : start;
}

async function start() {
  await ask('start', { files, goal, wish: wanted() });
  files = [];
  about = { files: [], goals: [], office: about.office };
  draw();
  tick_();
}

// ---- What is going on --------------------------------------------------------------------
function drawJobs() {
  $('done').hidden = !jobs.length;
  $('jobs').replaceChildren(...[...jobs].reverse().map((j) => {
    const [old, from] = parts(j.files[0]), [now, to] = j.made ? parts(j.made) : ['', ''];
    const name = j.files.length > 1 && !now ? `${old} and ${j.files.length - 1} more` : now || old;
    const word = { waits: 'Waits for its turn', works: 'Works on it', done: became(j.before, j.after), failed: j.word }[j.state];
    const nav = el('nav', {});
    if (j.state === 'done') nav.append(el('button', { title: 'Show in its folder', ariaLabel: 'Show in its folder', onclick: () => ask('folder', { file: j.made }) }, sign('folder')));
    if (j.state === 'waits' || j.state === 'works') nav.append(el('button', { title: 'Stop', ariaLabel: 'Stop', onclick: () => ask('stop', { id: j.id }).then(tick_) }, sign('cross')));
    const bar = j.state === 'works' && el('div', { className: j.far ? 'bar' : 'bar open' }, Object.assign(el('i'), { style: j.far ? `width:${j.far / 10}%` : '' }));
    const told = j.state === 'works' ? (j.far ? `${Math.round(j.far / 10)}%` : '') : j.state === 'done' ? less(j.before, j.after) : '';
    return el('div', { className: `row ${j.state}`, ondblclick: () => j.made && ask('open', { file: j.made }) }, el('span', { className: 'from', textContent: from || 'file' }), sign('on'), el('span', { className: 'from to', textContent: to || GOALS[j.goal] || j.goal }),
      el('div', {}, el('b', { textContent: name }), el('p', { textContent: word })), told && el('em', { textContent: told }), bar, nav);
  }));
}

let timer = 0;
async function tick_() {
  clearTimeout(timer);
  const v = await invoke('jobs').catch(() => null);
  if (!v) return;
  const was = fetching;
  jobs = v.jobs;
  fetching = v.fetch;
  drawJobs();
  if (was !== fetching || v.office !== about.office) {
    about.office = v.office;
    if (was === 'runs') say(v.office ? 'LibreOffice is here.' : fetching || 'It was not fetched.');
    if (files.length) drawWishes();
  }
  if (fetching === 'runs' || jobs.some((j) => j.state === 'waits' || j.state === 'works')) timer = setTimeout(tick_, 300);
}

// ---- Presets and folders -------------------------------------------------------------------
async function sheet() {
  const [presets, watches] = await Promise.all([ask('presets'), ask('watches')]);
  const box = $('sheet');
  box.hidden = false;
  const line = (title, more, away) => el('div', { className: 'set' }, el('div', {}, el('b', { textContent: title }), el('p', { textContent: more })), el('button', { className: 'small', textContent: 'Remove', onclick: away }));
  const names = Object.keys(presets);
  const which = el('select', {}, ...names.map((n) => el('option', { textContent: n })));
  box.replaceChildren(
    el('h1', {}, 'Folders and presets', el('button', { className: 'quiet', textContent: 'Close', onclick: () => { box.hidden = true; } })),
    el('h2', { textContent: 'Presets' }),
    el('p', { className: 'tell', textContent: names.length ? 'They are in the ring too, when they fit.' : 'Choose files and how you want them, then press Keep as preset.' }),
    ...names.map((n) => line(n, `${presets[n].goal.toUpperCase()} ${Object.entries(presets[n].wish ?? {}).map(([k, v]) => `${k} ${v === true ? '' : v}`).join(', ')}`, () => ask('keep', { name: n, preset: null }).then(sheet))),
    el('h2', { textContent: 'Folders it looks after' }),
    el('p', { className: 'tell', textContent: 'Whatever lands in them is turned by itself, for example every HEIC from your phone into a JPG.' }),
    ...watches.map((w, i) => line(w.folder, `becomes ${w.goal.toUpperCase()}`, () => ask('watch', { watches: watches.filter((_, k) => k !== i) }).then(sheet))),
    names.length ? el('div', { className: 'set' }, el('div', {}, which), el('button', { className: 'small', textContent: 'Choose a folder', onclick: async () => {
      const folder = await ask('pickfolder');
      if (folder) await ask('watch', { watches: [...watches, { folder, goal: presets[which.value].goal, wish: presets[which.value].wish ?? {} }] });
      sheet();
    } })) : el('p', { className: 'tell', textContent: 'It needs a preset first.' }),
  );
}

function keep() {
  const box = $('sheet');
  box.hidden = false;
  const name = el('input', { type: 'text', className: 'field wide', placeholder: 'For the web', maxLength: 40 });
  const yes = async (e) => { e.preventDefault(); if (!name.value.trim()) return name.focus(); await ask('keep', { name: name.value.trim(), preset: { goal, wish: wanted() } }); sheet(); };
  box.replaceChildren(el('h1', {}, 'Keep as preset', el('button', { className: 'quiet', textContent: 'Close', onclick: () => { box.hidden = true; } })),
    el('p', { className: 'tell', textContent: `It makes ${goal.toUpperCase()} the way you set it now.` }), el('form', { className: 'set', onsubmit: yes }, el('div', {}, name), el('button', { className: 'gold', textContent: 'Keep' })));
  name.focus();
}

// ---- Nothing chosen yet ----------------------------------------------------------------------
// One click for what most people want. Files can be let go right on them, too.
const QUICK = [
  ['small', 'Video', 'Small enough to send', 'For mails and chats'], ['one', 'Pdf', 'All in one PDF', 'Photos and papers together'], ['jpg', 'Picture', 'Opens everywhere', 'iPhone photos to JPG'],
  ['clean', 'clean', 'Forget the place', 'No location, no camera in it'], ['mp3', 'Sound', 'Only the sound', 'Video to MP3'], ['txt', 'words', 'Text from a picture', 'Ready to copy'],
];
async function begin(want, more) {
  const f = more ?? (await ask('pick'));
  if (!f.length) return;
  goal = want;
  await take(f);
  // One paper alone needs no joining.
  if (want === 'one' && goal !== want && about.goals.some((g) => g.id === 'pdf')) { goal = want = 'pdf'; draw(); }
  if (goal !== want) say('These files cannot become that. Here is what they can be.');
}
$('quick').append(...QUICK.map(([id, face, name, word]) => { const b = el('button', { className: 'way', onclick: () => begin(id) }, el('span', { className: 'sq' }, sign(face)), el('span', {}, el('b', { textContent: name }), el('small', { textContent: word }))); b.dataset.goal = id; return b; }));
{
  const list = [['jpg', 'Picture', 'JPG'], ['png', 'Picture', 'PNG'], ['pdf', 'Pdf', 'PDF'], ['mp4', 'Video', 'MP4'], ['mp3', 'Sound', 'MP3'], ['docx', 'words', 'WORD'], ['zip', 'Archive', 'ZIP'], ['gif', 'Picture', 'GIF']];
  const at = (a, r) => [200 + r * Math.sin(a), 200 - r * Math.cos(a)].map((n) => n.toFixed(1)).join(' ');
  $('ring').innerHTML = '<defs><radialGradient id="lit" gradientUnits="userSpaceOnUse" cx="200" cy="200" r="190"><stop offset=".45" stop-color="#d98f2b"/><stop offset="1" stop-color="#f4c877"/></radialGradient></defs>' + list.map(([id, face, name], i) => {
    const m = (i * Math.PI) / 4, a = m - Math.PI / 8 + 0.021, b = m + Math.PI / 8 - 0.021, [x, y] = at(m, 138).split(' ').map(Number);
    return `<g class="${id === 'pdf' ? 'on' : ''}" data-goal="${id}" role="button" tabindex="0" aria-label="${name}"><path d="M${at(a, 92)}L${at(a, 184)}A184 184 0 0 1 ${at(b, 184)}L${at(b, 92)}A92 92 0 0 0 ${at(a, 92)}Z"/><g class="s" transform="translate(${x - 11} ${y - 21}) scale(.92)">${SIGNS[face]}</g><text x="${x}" y="${y + 14}">${name}</text></g>`;
  }).join('');
  for (const g of $('ring').querySelectorAll('[data-goal]')) {
    g.onclick = () => begin(g.dataset.goal);
    g.onkeydown = (e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); begin(g.dataset.goal); } };
  }
}

$('pick').onclick = $('more').onclick = async () => { const f = await ask('pick'); if (f.length) take(f); };
$('none').onclick = () => { files = []; draw(); };
$('gear').onclick = sheet;
$('keep').onclick = keep;
$('sweep').onclick = () => ask('clear').then(tick_);
document.addEventListener('dragover', (e) => { e.preventDefault(); document.body.classList.add('over'); });
document.addEventListener('dragleave', (e) => { if (!e.relatedTarget) document.body.classList.remove('over'); });
document.addEventListener('drop', async (e) => { e.preventDefault(); document.body.classList.remove('over'); const on = e.target.closest?.('[data-goal]')?.dataset.goal, f = await ask('dropped'); if (f.length) on ? begin(on, f) : take(f); });
document.addEventListener('keydown', (e) => { if (e.key === 'Escape') $('sheet').hidden = true; });
window.lwk.called = async () => { const f = await invoke('opened'); if (f.length) take(f); };
window.lwk.called();
draw();
tick_();
