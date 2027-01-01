import { invoke } from './host.js';
import { moon } from './moon.js';
import { brief, long, places, shown, stars, when } from './say.js';

const $ = (id) => document.getElementById(id);
const el = (tag, props = {}, ...kids) => {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) if (k in e) e[k] = v; else e.setAttribute(k, v);
  e.append(...kids.filter((k) => k !== null && k !== undefined && k !== false && k !== ''));
  return e;
};
const WHAT = {
  'com.valvesoftware.Steam': 'The largest shop, also for many Windows games', 'org.prismlauncher.PrismLauncher': 'Minecraft, with mods',
  'com.heroicgameslauncher.hgl': 'Your games from Epic, GOG and Amazon', 'net.lutris.Lutris': 'Battle.net, emulators and old discs',
};

let all = { games: [], shops: [], now: 0 }, from = '', hidden = false, turn = 0, order = new Map();

function say(text) {
  $('word').textContent = text;
  $('word').classList.add('up');
  clearTimeout(say.t);
  say.t = setTimeout(() => $('word').classList.remove('up'), 4200);
}
const ask = (name, args) => invoke(name, args).catch((e) => say(String(e)));
const take = (told) => { if (told?.games) { all = told; turn += 1; order = new Map(told.games.map((g, i) => [g.id, i])); draw(); } };
const tell = async (name, args) => take(await ask(name, args));

const url = (g, kind) => `icon/${kind}/${order.get(g.id)}/${turn}`;
function cover(g) {
  const made = () => el('span', { className: 'made' }, sky(g.name), g.icon && el('img', { src: url(g, 'icon'), alt: '', onerror: (e) => e.target.remove() }), el('b', {}, g.name));
  const star = g.star && el('span', { innerHTML: '<svg class="star" viewBox="0 0 24 24"><path d="M12 2.5l2.9 6.2 6.6.8-4.9 4.6 1.3 6.7-5.9-3.4-5.9 3.4 1.3-6.7-4.9-4.6 6.6-.8z"/></svg>' }).firstChild;
  return el('span', { className: 'cover' }, g.cover ? el('img', { src: url(g, 'cover'), alt: '', loading: 'lazy', onerror: (e) => e.target.replaceWith(made()) }) : made(), star);
}

/// A little sky of its own for a game without a picture.
function sky(name) {
  const all = stars(name);
  return el('span', { innerHTML: `<svg class="sky" viewBox="0 0 210 280" preserveAspectRatio="xMidYMid slice"><circle class="glow" cx="${all[2][0]}" cy="70" r="120"/><polyline points="${all.map((s) => `${s[0]},${s[1]}`).join(' ')}"/>${all.map(([x, y, r]) => `<circle cx="${x}" cy="${y}" r="${r}"/>`).join('')}</svg>` }).firstChild;
}

async function play(g) {
  if (await ask('play', { id: g.id })) say(`${g.name} is starting.`);
}

const shop = (s) => el('button', { onclick: () => ask('shop', { id: s.id, here: s.here }) }, el('b', {}, s.here ? `Open ${s.name}` : `Get ${s.name}`), el('small', {}, WHAT[s.id] ?? ''));

function empty(title, text, more) {
  return el('div', { className: 'empty' }, moon(), el('h1', {}, title), el('p', {}, text), more);
}

function draw() {
  const names = places(all.games), text = $('search').value;
  if (from && !names.includes(from)) from = '';
  $('places').replaceChildren(...(names.length > 1 ? ['', ...names] : []).map((n) => el('button', { role: 'radio', 'aria-checked': String(n === from), onclick: () => { from = n; draw(); } }, n || 'All')));
  if (!all.games.some((g) => g.hidden)) hidden = false;
  const list = shown(all.games, text, from, hidden), page = $('page'), down = page.scrollTop, here = document.activeElement?.dataset?.id;
  if (!all.games.length) {
    behind(null);
    page.replaceChildren(empty('Your games come here by themselves', 'Get one of these, install something in it, and it is on the shelf the next time you look. Anything else you add yourself.', el('div', { className: 'shops' }, ...all.shops.map(shop))));
    return;
  }
  const last = !text && !hidden && !from && [...all.games].filter((g) => !g.hidden && g.last).sort((a, b) => b.last - a.last)[0];
  const more = el('button', { className: 'soft dots', title: 'More', 'aria-label': 'More' }, sign('M5.5 12h.01M12 12h.01M18.5 12h.01'));
  more.onclick = () => { const b = more.getBoundingClientRect(); menu(last, b.left, b.bottom + 6); };
  const top = last && el('section', { id: 'last' }, cover({ ...last, star: false }),
    el('div', { className: 'text' }, el('small', {}, 'Go on where you were'), el('h1', {}, last.name), el('p', {}, [long(last.played), `last played ${when(last.last, all.now)}`].filter(Boolean).join(', ')),
      el('div', { className: 'do' }, el('button', { className: 'gold', onclick: () => play(last) }, sign('M8 5.5v13l10.5-6.5z'), 'Play'), more)));
  behind(last);
  const head = el('div', { className: 'head' }, el('h2', {}, hidden ? 'Hidden' : from || 'Your shelf'), el('small', {}, `${list.length === 1 ? 'One game' : `${list.length} games`}${list.length > 2 && !text ? ', the last one you played first' : ''}`));
  const game = (g) => {
    const b = el('button', { className: 'game', title: g.name, onclick: () => play(g), oncontextmenu: (e) => { e.preventDefault(); menu(g, e.clientX || b.getBoundingClientRect().left + 30, e.clientY || b.getBoundingClientRect().top + 60); } },
      cover(g), el('b', { className: 'name' }, g.name), el('small', {}, brief(g, all.now)));
    b.dataset.id = g.id;
    return b;
  };
  const many = all.games.filter((g) => g.hidden).length;
  page.replaceChildren(...[top, list.length > 0 && head, list.length ? el('div', { id: 'shelf' }, ...list.map(game)) : empty('Nothing found', 'No game of yours is called that.'),
    !text && el('div', { className: 'under' }, many > 0 && el('button', { className: 'quiet', onclick: () => { hidden = !hidden; draw(); } }, hidden ? 'Back to the shelf' : `${many} hidden`),
      ...all.shops.filter((s) => s.here).map((s) => el('button', { className: 'quiet', onclick: () => ask('shop', { id: s.id, here: true }) }, `Open ${s.name}`)))].filter(Boolean));
  page.scrollTop = down;
  if (here) [...page.querySelectorAll('.game')].find((b) => b.dataset.id === here)?.focus({ preventScroll: true });
}

const sign = (d) => el('span', { innerHTML: `<svg viewBox="0 0 24 24"><path d="${d}"/></svg>` }).firstChild;

/// Your last game fills the top of the window.
function behind(g) {
  const key = g ? `${g.id} ${turn}` : '';
  if (behind.key === key) return;
  behind.key = key;
  $('back').className = g ? (g.cover ? 'art' : 'sky') : '';
  $('back').replaceChildren(...(g ? [g.cover ? el('i', { style: `background-image: url(${url(g, 'cover')})` }) : sky(g.name)] : []));
}
$('page').addEventListener('scroll', () => { $('back').style.opacity = Math.max(0, 1 - $('page').scrollTop / 220); }, { passive: true });

// ---- The menu of a game, and adding one ------------------------------------------------

function menu(g, x, y) {
  const row = (text, act) => el('button', { role: 'menuitem', onclick: () => { shut(); act(); } }, text);
  $('menu').replaceChildren(row('Play', () => play(g)), row(g.star ? 'Not in front any more' : 'Put in front', () => tell('star', { id: g.id })), row('Another picture', () => tell('cover', { id: g.id })),
    ...(g.yours ? [row('Its own picture again', () => tell('plain', { id: g.id }))] : []), row(g.hidden ? 'Show it again' : 'Hide', () => tell('hide', { id: g.id })),
    ...(g.own ? [row('Take off the shelf', () => tell('drop', { id: g.id }))] : []));
  $('menu').hidden = false;
  const box = $('menu').getBoundingClientRect();
  Object.assign($('menu').style, { left: `${Math.min(x, innerWidth - box.width - 8)}px`, top: `${Math.min(y, innerHeight - box.height - 8)}px` });
  $('menu').firstChild.focus();
}
function shut() { $('menu').hidden = true; $('veil').hidden = true; }

async function add() {
  const apps = (await ask('apps')) ?? [];
  const list = el('div', { className: 'list' });
  const fill = (text) => list.replaceChildren(...shown(apps.map((a) => ({ ...a, last: 0, star: false })), text).sort((a, b) => (b.from === 'Windows') - (a.from === 'Windows'))
    .map((a) => el('button', { onclick: () => { shut(); tell('add', { id: a.id }); } }, a.name, el('small', {}, a.from === 'Windows' ? 'Windows' : ''))));
  const word = el('input', { type: 'text', className: 'find', placeholder: 'Search your apps', spellcheck: false, oninput: (e) => fill(e.target.value) });
  fill('');
  $('card').replaceChildren(el('h2', {}, 'Which one is a game?'), el('p', {}, 'Windows programs you installed are at the top. Or pick the file of a game.'), word, list,
    el('nav', {}, el('button', { className: 'quiet', onclick: shut }, 'Cancel'), el('button', { className: 'gold', onclick: () => { shut(); tell('file'); } }, 'Pick a file')));
  $('veil').hidden = false;
  word.focus();
}

// ---- Keys --------------------------------------------------------------------------------

document.addEventListener('keydown', (e) => {
  if (e.key === 'Escape') {
    if (!$('menu').hidden || !$('veil').hidden) return shut();
    if ($('search').value) { $('search').value = ''; return draw(); }
  }
  if (!$('menu').hidden) {
    const rows = [...$('menu').children], i = rows.indexOf(document.activeElement);
    if (e.key === 'ArrowDown') rows[(i + 1) % rows.length].focus();
    if (e.key === 'ArrowUp') rows[(i + rows.length - 1) % rows.length].focus();
    return;
  }
  if (!$('veil').hidden) return;
  const all = [...document.querySelectorAll('.game')], i = all.indexOf(document.activeElement);
  const typing = document.activeElement === $('search');
  if (e.key.startsWith('Arrow') && all.length && !(typing && e.key !== 'ArrowDown')) {
    e.preventDefault();
    const wide = Math.max(1, all.findIndex((b) => b.offsetTop > all[0].offsetTop)) || 1, across = all.every((b) => b.offsetTop === all[0].offsetTop) ? all.length : wide;
    const to = i < 0 ? 0 : i + { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -across, ArrowDown: across }[e.key];
    (all[to] ?? (e.key === 'ArrowUp' ? $('search') : all[i]))?.focus();
  } else if (!typing && (e.key.length === 1 && e.key !== ' ' && !e.metaKey || e.key === 'f' && e.ctrlKey)) $('search').focus();
});
document.addEventListener('pointerdown', (e) => { if (!$('menu').hidden && !$('menu').contains(e.target)) shut(); if (e.target === $('veil')) shut(); });
$('search').addEventListener('input', draw);
$('search').addEventListener('keydown', (e) => { if (e.key === 'Enter') { const g = shown(all.games, $('search').value, from, hidden)[0]; if (g) play(g); } });
$('add').addEventListener('click', add);
// Something may have been installed or played meanwhile.
addEventListener('focus', () => { if ($('menu').hidden && $('veil').hidden) tell('games'); });
tell('games');
