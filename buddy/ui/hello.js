// The welcome and the guide, as they are on the screen. What they say and what they notice is in guide.js.
import { invoke } from './host.js';
import { drawBuddy, OUTFITS, REST } from './draw.js';
import { CHAPTERS, LIVE, NAMES, STOPS, beside, calm, gone, keys, look, told } from './guide.js';

const $ = (sel, root = document) => root.querySelector(sel);
const stage = $('#stage'), light = $('#light');
function el(tag, more = {}, ...inside) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(more)) if (k in e && k !== 'role') e[k] = v; else e.setAttribute(k, v);
  e.append(...inside.flat().filter((x) => x != null && x !== false));
  return e;
}
const button = (text, onclick, className = '') => el('button', { className, onclick }, text);
const note = (text) => { invoke('note', { text }).catch(() => {}); };
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const still = matchMedia('(prefers-reduced-motion: reduce)').matches;

// ---- Lwk --------------------------------------------------------------------

/** He hops to where he is needed, and breathes, blinks and looks in between. */
const him = (() => {
  const canvas = $('#him'), ctx = canvas.getContext('2d'), sharp = Math.max(1, devicePixelRatio);
  let now = { ...REST }, to = {}, at = null, from = null, goal = null, leapt = 0, k = 1.2, outfit = 'special', last = 0, blink = 2000, glad = 0, timer = 0;
  const size = () => {
    canvas.width = Math.round(260 * k * sharp); canvas.height = Math.round(250 * k * sharp);
    canvas.style.width = `${260 * k}px`; canvas.style.height = `${250 * k}px`;
  };
  function step(t) {
    const dt = Math.min(0.08, (t - last) / 1000 || 0.016);
    last = t;
    const joy = t < glad, want = { ...REST, ...to };
    if (joy) Object.assign(want, { eyes: 'happy', mouth: 'cat', lhx: -46, rhx: 46, lhy: -70, rhy: -70 });
    for (const key of Object.keys(now)) now[key] = typeof want[key] === 'number' ? now[key] + (want[key] - now[key]) * Math.min(1, dt * 11) : want[key];
    const pose = { ...now, sy: now.sy * (1 + Math.sin(t / 900) * 0.008) };
    if (pose.eyes === 'open' && t > blink) { pose.lid = 1; if (t > blink + 130) blink = t + 2200 + Math.random() * 3200; }
    if (joy) pose.y -= Math.abs(Math.sin(t / 130)) * 9;
    let leaping = false;
    if (goal) {
      const p = Math.min(1, (t - leapt) / 560), ease = p * p * (3 - 2 * p);
      at = [from[0] + (goal[0] - from[0]) * ease, from[1] + (goal[1] - from[1]) * ease - Math.sin(p * Math.PI) * 110];
      leaping = p < 1;
      if (leaping) Object.assign(pose, { sit: 0.35, sy: 1.05, sx: 0.96, turn: Math.sign(goal[0] - from[0]) * 0.5 });
      else { goal = null; now.sy = 0.84; now.sx = 1.1; }
    }
    if (at) canvas.style.transform = `translate(${at[0] - 130 * k}px, ${at[1] - 240 * k}px)`;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    ctx.setTransform(k * sharp, 0, 0, k * sharp, canvas.width / 2, canvas.height - 10 * k * sharp);
    drawBuddy(ctx, pose, outfit);
    // Smooth while he moves, and hardly any work while he sits.
    const busy = leaping || joy || Object.keys(want).some((key) => typeof want[key] === 'number' && Math.abs(want[key] - now[key]) > 0.02);
    timer = busy ? requestAnimationFrame(step) : setTimeout(() => requestAnimationFrame(step), 90);
  }
  return {
    wear(o) { if (OUTFITS[o]) outfit = o; },
    /** `big` is his size. He comes from above the first time. */
    go(x, y, pose = {}, big = 1.2) {
      to = pose;
      if (big !== k || !canvas.width) { k = big; size(); }
      if (at && Math.hypot(at[0] - x, at[1] - y) < 4) return;
      from = at ?? [x - 260, -60]; goal = [x, y]; leapt = performance.now();
      if (still) { at = goal; goal = null; }
      if (!timer) timer = requestAnimationFrame(step);
    },
    cheer() { glad = performance.now() + 1500; },
    pose(p) { to = p; },
  };
})();

// ---- Around it --------------------------------------------------------------

const seen = new Set();
let about = {}, brain = null, onKey = {}, round = 0;
const screen = () => [innerWidth, innerHeight];

/** The page takes the mouse here, and nowhere else. */
function shape(...parts) {
  const rects = parts.map((p) => { if (Array.isArray(p)) return p; const r = p.getBoundingClientRect(); return [r.x, r.y, r.width, r.height]; });
  return invoke('shape', { rects });
}
const whole = () => shape([0, 0, ...screen()]);

function shine(spot, how = '') {
  light.className = `on ${spot ? 'spot' : ''} ${how}`;
  const [x, y, w, h] = spot ?? [innerWidth / 2, innerHeight / 2, 0, 0], room = spot ? 6 : 0;
  Object.assign(light.style, { left: `${x - room}px`, top: `${y - room}px`, width: `${w + 2 * room}px`, height: `${h + 2 * room}px` });
}
function show(...what) { stage.replaceChildren(...what); document.body.classList.remove('leaves'); }
const dots = (n) => el('div', { className: 'dots' }, [0, 1, 2, 3, 4, 5].map((i) => el('i', { className: i === n ? 'on' : i < n ? 'was' : '' })));

async function end() {
  round++;
  document.body.classList.add('leaves');
  await shape();
  await invoke('keys', { on: false });
  await wait(300);
  invoke('end', { seen: [...seen], brain });
}

addEventListener('keydown', (e) => { const does = onKey[e.key]; if (does) { e.preventDefault(); does(); } });
addEventListener('contextmenu', (e) => e.preventDefault());

// ---- The welcome ------------------------------------------------------------

async function full(more) { round++; onKey = more; light.className = ''; await whole(); await invoke('keys', { on: true }); }

function sky() {
  let r = 7;
  const n = () => (r = (r * 16807) % 2147483647) / 2147483647;
  return el('div', { className: 'sky' }, Array.from({ length: 80 }, () => el('i', { style: `left:${n() * 100}%;top:${n() * 66}%;width:${1 + n() * 1.6}px;height:${1 + n() * 1.6}px;opacity:${0.15 + n() * 0.6}` })), el('div', { className: 'globe' }));
}

async function greet() {
  const on = () => color(), off = () => done(false);
  show(sky(), el('div', { className: 'hail in' }, el('h1', {}, 'Welcome to ', el('b', {}, 'LwkOS')), el('p', {}, 'hi. i\'m lwk. i live here, and now you do too.')),
    el('div', { className: 'start in' }, el('div', { className: 'row' }, button('Show me around', on, 'go'), button('I know my way', off)), dots(0)));
  const [w, h] = screen();
  him.go(w / 2, h * 0.66 + 32, { eyes: 'happy', mouth: 'cat', rhx: 47, rhy: -66, tilt: 0.05 }, Math.min(1.9, h / 510));
  await full({ Enter: on, Escape: off });
}

function page(n, head, text, body, back, next, name = 'Next') {
  show(el('div', { className: 'sky' }), el('div', { className: 'page glass in' },
    el('aside', {}, el('span', { className: 'tag' }, `${n + 1} of 6`), head, el('p', {}, text)),
    el('section', {}, body, el('footer', {}, dots(n), el('div', { className: 'row' }, button('Back', back), button(name, next, 'go'))))));
  const r = $('.page aside').getBoundingClientRect();
  him.go(r.x + r.width / 2, r.bottom - 22, { lookX: 0.9, turn: 0.3, mouth: 'smile', ...page.pose }, Math.min(1.45, innerHeight / 530));
  return full({ Enter: next, Escape: back });
}

const INKS = [['Gold Moon', ''], ['Harvest moon', '#f0803c'], ['Blood moon', '#e8594f'], ['Rose moon', '#f08bb4'], ['Violet hour', '#a98bff'], ['Blue hour', '#6fa8ff'], ['Silver', '#c9cdd6']];
let ink = '', turn = null;
/** The same colors as in LwkSettings: 0 and 360 are red. */
function rainbow(t) {
  const h = ((t % 360) + 360) % 360, s = 0.86, l = 0.68, a = s * Math.min(l, 1 - l);
  const part = (n) => { const k = (n + h / 30) % 12; return Math.round(255 * (l - a * Math.max(-1, Math.min(k - 3, 9 - k, 1)))).toString(16).padStart(2, '0'); };
  return `#${part(0)}${part(8)}${part(4)}`;
}
async function wear(c) {
  ink = c;
  await invoke('lwk', { words: ['color', c || 'moon'] });
  const old = $('link[rel=stylesheet]'), fresh = el('link', { rel: 'stylesheet', href: `hello.css?${c.slice(1) || 'moon'}` });
  // The old one stays until the new one is there, so nothing flickers.
  fresh.onload = () => old.remove();
  old.after(fresh);
}

function color() {
  const draw = () => {
    const own = turn !== null;
    const one = (name, c, mine) => el('button', { className: 'pick', role: 'radio', 'aria-checked': String(mine ? own : !own && c === ink), onclick: () => { turn = mine ? turn ?? 200 : null; wear(mine ? rainbow(turn) : c); body.replaceChildren(...draw()); } },
      el('div', { className: `mini${mine ? ' own' : ''}`, style: `--c:${c || '#e9a23d'}` }, mine ? null : [el('i'), el('i'), el('i')]), el('b', {}, name));
    const slide = own ? el('input', { type: 'range', className: 'turn', min: 0, max: 359, value: turn, 'aria-label': 'Your own color', onchange: (e) => { turn = +e.target.value; wear(rainbow(turn)); } }) : null;
    return [el('div', { className: 'looks', role: 'radiogroup' }, INKS.map(([n, c]) => one(n, c)), one('Your own', '', true)), slide].filter(Boolean);
  };
  const body = el('div', {}, draw());
  page.pose = { prop: 'star', lhx: -14, rhx: 14, lhy: -32, rhy: -32 };
  page(1, el('h2', {}, 'Make it ', el('b', {}, 'yours')), 'pick a color. everything follows: the dock, the notch, the windows. watch this page.', body, greet, ways);
}

let hand = 'mac';
function ways() {
  const draw = () => [['mac', 'Like on a Mac', 'the three buttons are on the left, and the windows key copies, pastes and closes.', 'Windows'], ['win', 'Like on Windows', 'the buttons are on the right, and control copies and pastes, as ever.', 'Ctrl']].map(([id, name, text, key]) =>
    el('button', { className: 'pick', role: 'radio', 'aria-checked': String(hand === id), onclick: () => {
      hand = id;
      for (const s of ['buttons_left', 'mac_keys']) invoke('lwk', { words: [id === 'mac' ? 'on' : 'off', s] });
      body.replaceChildren(...draw());
    } }, el('div', { className: `pane ${id === 'win' ? 'right' : ''}` }, el('span', {}, el('i'), el('i'), el('i')), el('div', {}, el('kbd', {}, key), el('kbd', {}, 'C'))), el('b', {}, name), el('p', {}, text)));
  const body = el('div', { className: 'ways', role: 'radiogroup' }, draw());
  page.pose = { mouth: 'smile', rhx: 46, rhy: -40 };
  page(2, el('h2', {}, 'How your ', el('b', {}, 'hands'), ' know it'), 'you can change this whenever you want, in lwksettings.', body, color, mind);
}

function mind() {
  const all = [['claude', 'Claude Code', 'the clever one. uses the plan you have with claude, and can look things up on the web.'], ['free', 'Gemini, free', 'costs nothing. you make a key at google, i show you where. it takes a minute.'],
    ['local', 'A small one on this PC', 'private, works without internet, slower and not as clever. it is downloaded once.'], [null, 'Later', 'i still open apps, find files, flip switches and keep you company.']];
  const draw = () => all.map(([id, name, text]) => el('button', { className: 'pick', role: 'radio', 'aria-checked': String(brain === id), onclick: () => { brain = id; body.replaceChildren(...draw()); } }, el('b', {}, name), el('p', {}, text)));
  const body = el('div', { className: 'ways low', role: 'radiogroup' }, draw());
  page.pose = { lookY: 0.2, tilt: -0.08, mouth: 'cat', rhx: 18, rhy: -50 };
  page(3, el('h2', {}, 'I could use a ', el('b', {}, 'brain')), 'to really talk to you i need one. pick, and i help you set it up at the end.', body, ways, () => tour(0), 'Now try it');
}

// ---- Trying it for real -----------------------------------------------------

/** One stop after the other. `only` is a single one, and then it goes back to the guide. */
async function tour(i, by = 1, only = null) {
  const mine = ++round, state = () => invoke('now', { views: !!stop.views }), list = only ? [only] : LIVE;
  const stop = list[i];
  const leave = () => (only ? guide() : i >= LIVE.length || i < 0 ? null : tour(i + 1));
  if (!stop) return only ? guide() : by < 0 ? mind() : done(true);
  onKey = {};
  await invoke('keys', { on: false });
  let before = await state();
  if (mine !== round) return;
  if (stop.when && !stop.when(before)) return only ? guide() : tour(i + by, by);

  const box = stop.turn ? el('div', { className: 'turnbox row' }, el('b', {}, 'Your turn:'), el('span', {}, stop.turn)) : el('div', { style: 'height:20px' });
  const card = el('div', { className: 'card glass small in' },
    el('div', { className: 'row far' }, el('span', { className: 'tag' }, stop.at), el('p', { style: 'font-size:14px' }, only ? '' : `${i + 1} of ${LIVE.length}`)),
    el('h2', {}, stop.head), el('p', {}, stop.text),
    stop.keys ? el('div', { className: 'row keys' }, stop.keys.map((k) => el('kbd', {}, k))) : null,
    stop.fingers ? el('div', { className: `pad ${stop.fingers}` }, el('i'), el('i'), el('i')) : null, box,
    el('div', { className: 'row far' }, button(only ? 'Close' : 'Stop', () => (only ? end() : done(false))),
      el('div', { className: 'row' }, only ? null : button('Back', () => tour(i - 1, -1)), button(only ? 'To the guide' : 'Next', () => { stop.seen.forEach((s) => seen.add(s)); leave(); }, 'go'))));
  const old = $('.card');
  show(card);
  if (old) card.classList.remove('in');

  let was = '', yes = false, yesAt = 0;
  note(`at ${stop.id}`);
  const kept = {};
  const lay = (s) => {
    const spot = stop.spot?.(s) ?? null, [W, H] = screen(), [w, h] = [card.offsetWidth, card.offsetHeight];
    // What opened needs the room: the card waits at the side.
    const aside = calm(s), [x, y] = aside ? [s.open === 'moon' ? W - w - 20 : 150, s.open === 'launcher' ? 44 : H - h - 100] : beside(spot, [w, h], [W, H]);
    const key = JSON.stringify([spot, x, y, aside, gone(s), yes]);
    if (key === was) return;
    was = key;
    note(`card ${x} ${y} ${w} ${h}`);
    document.body.classList.toggle('leaves', gone(s));
    shine(yes ? null : spot, aside || yes ? 'calm' : '');
    Object.assign(card.style, { left: `${x}px`, top: `${y}px` });
    him.go(x - 62, y + h + 4, yes ? { mouth: 'cat' } : spot ? { lookX: Math.sign(spot[0] + spot[2] / 2 - x) * 0.7, lookY: spot[1] > y ? 0.8 : -0.6, mouth: 'smile', rhx: 46, rhy: spot[1] > y ? -18 : -66 } : { lookX: 0.8, turn: 0.3, mouth: 'smile' }, 1.15);
    if (gone(s)) shape(); else shape([x, y, w, h]);
  };
  lay(before);

  while (mine === round) {
    await wait(220);
    const s = await state();
    if (mine !== round) return;
    if (!yes && stop.did?.(before, s, kept)) {
      yes = true; yesAt = Date.now();
      note(`did ${stop.id}`);
      box.className = 'turnbox yes row';
      box.replaceChildren(el('span', { className: 'tick' }, '\u2713'), el('b', {}, 'That\'s it!'));
      him.cheer();
    }
    lay(s);
    // It goes on by itself once you are back. Going somewhere else is fine too.
    if (yes && !s.open && !gone(s) && Date.now() - yesAt > 2400) { stop.seen.forEach((x) => seen.add(x)); return leave(); }
  }
}

async function done(all) {
  if (!all && !seen.size && !ink && turn === null) return end();
  show(sky(), el('div', { className: 'hail in' }, el('h1', {}, all ? 'That\'s ' : 'All ', el('b', {}, all ? 'it' : 'yours')),
    el('p', {}, 'double click me to talk. say "show me around" and everything i know opens as a guide.'),
    about.stick ? el('p', { style: 'font-size:15px;color:#b9ac98' }, 'this runs from a stick: what you change is gone after a restart. "install lwkos" in the launcher keeps it.') : null),
  el('div', { className: 'start in' }, el('div', { className: 'row' }, button('Let\'s go', end, 'go'), button('Open the guide', guide)), dots(5)));
  const [w, h] = screen();
  him.go(w / 2, h * 0.66 + 32, { eyes: 'happy', mouth: 'cat', lhx: -46, rhx: 46, lhy: -70, rhy: -70 }, Math.min(1.9, h / 510));
  if (all) him.cheer();
  await full({ Enter: end, Escape: end });
}

// ---- The guide --------------------------------------------------------------

let chapter = 'dock', typed = '';
async function guide() {
  const list = el('div'), side = el('nav', { 'aria-label': 'Chapters' }), field = el('input', { type: 'text', placeholder: 'Find anything', value: typed, 'aria-label': 'Find anything', oninput: () => { typed = field.value; draw(); } });
  const live = (s) => LIVE.find((l) => l.id === s.id) ?? LIVE.find((l) => l.seen.includes(s.id));
  const draw = () => {
    side.replaceChildren(field, ...CHAPTERS.map((c) => {
      const left = c.stops.filter((s) => !seen.has(s.id)).length;
      return el('button', { className: !typed.trim() && c.id === chapter ? 'on' : '', onclick: () => { chapter = c.id; typed = field.value = ''; draw(); list.scrollTop = 0; } }, c.name, el('span', {}, left ? String(left) : '\u2713'));
    }));
    const found = look(typed, chapter), head = typed.trim() ? 'What I found' : CHAPTERS.find((c) => c.id === chapter).name;
    list.replaceChildren(el('h2', {}, head), el('p', {}, found.length ? 'everything i know, to read whenever you want. or i show you.' : 'nothing. try another word, or ask me.'), ...found.map((s) => {
      const l = live(s), k = keys(s);
      return el('div', { className: `topic${seen.has(s.id) ? ' seen' : ''}` }, el('div', {}, el('b', {}, NAMES[s.id]), el('p', {}, told(s))),
        k.length ? el('div', { className: 'row', style: 'gap:6px' }, k.map((x) => el('kbd', {}, x))) : null, l ? button('Show me', () => tour(0, 1, l)) : null);
    }));
    // What was on the page counts as read.
    if (!typed.trim()) for (const s of found) seen.add(s.id);
    field.focus();
  };
  const book = el('div', { className: 'book glass in' }, side, list, el('button', { className: 'shut', title: 'Close', 'aria-label': 'Close', onclick: end }, '\u00d7'));
  show(book);
  draw();
  await full({ Escape: () => { if (typed) { typed = field.value = ''; draw(); } else end(); } });
  shine(null);
  const r = book.getBoundingClientRect();
  him.go(r.right - 74, r.top + 10, { lookX: -0.8, lookY: 0.5, turn: -0.3, mouth: 'cat' }, Math.min(0.62, r.top / 200));
  field.focus();
}

(async () => {
  about = await invoke('about').catch(() => ({}));
  him.wear(about.outfit ?? 'special');
  for (const id of about.seen ?? []) if (STOPS.some((s) => s.id === id)) seen.add(id);
  const now = await invoke('now', {}).catch(() => ({}));
  await invoke('ready');
  // The window has its size a moment later.
  for (let i = 0; i < 40 && innerWidth < (now.screen?.[2] ?? 600); i++) await wait(50);
  await (location.search.slice(1) === 'guide' ? guide() : greet());
})();
