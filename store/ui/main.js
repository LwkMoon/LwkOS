import { invoke } from './host.js';
import { showApp } from './app.js';
import { button, KINDS, LIKED, OWN, PICKS, SIGNS, size, STARS } from './lists.js';

const $ = (sel, root = document) => root.querySelector(sel);
/** Makes an element. Words from the list only ever come in as text. */
export function el(tag, more = {}, ...inside) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(more)) if (k in e && k !== 'list') e[k] = v; else e.setAttribute(k, v);
  e.append(...inside.flat().filter((x) => x != null && x !== false));
  return e;
}
export const drawn = (path) => { const s = document.createElementNS('http://www.w3.org/2000/svg', 'svg'), p = document.createElementNS(s.namespaceURI, 'path'); s.setAttribute('viewBox', '0 0 24 24'); p.setAttribute('d', path); s.append(p); return s; };

export const state = { has: new Map(), news: new Map(), jobs: new Map(), room: null, ready: false };
let place = { at: 'front' }, back = [], asked = 0, counted = {}, polling = false;

const PLACES = [
  ['front', 'Discover', 'M12 3l2.6 5.9 6.4.6-4.8 4.3 1.4 6.3L12 16.8 6.4 20.1l1.4-6.3L3 9.5l6.4-.6z'],
  ['own', 'Installed', 'M5 12.5l4.5 4.5L19 7.5'],
  ['news', 'Updates', 'M20 11a8 8 0 1 0-2.3 6.3M20 5v6h-6'],
];

export function say(text) {
  $('#say')?.remove();
  const note = el('div', { id: 'say', role: 'status' }, text);
  document.body.append(note);
  setTimeout(() => note.remove(), 4200);
}

export function ask(head, text, yes) {
  return new Promise((done) => {
    const box = $('#ask'), end = (v) => { box.hidden = true; box.replaceChildren(); removeEventListener('keydown', key, true); done(v); };
    const key = (e) => { if (e.key === 'Escape') { e.stopPropagation(); end(false); } };
    addEventListener('keydown', key, true);
    const go = el('button', { className: 'yes', onclick: () => end(true) }, yes);
    box.replaceChildren(el('div', { role: 'alertdialog' }, el('h2', {}, head), el('p', {}, text), el('footer', {}, el('button', { onclick: () => end(false) }, 'No'), go)));
    box.hidden = false;
    go.focus();
  });
}

export const icon = (id, name) => {
  const own = OWN.find((o) => o[0] === id), box = el('span', { className: 'pic' }, (name || id).trim()[0]?.toUpperCase() ?? '?');
  if (own) { box.className = 'pic own'; box.replaceChildren(drawn(own[3])); return box; }
  if (SIGNS[id]) { box.className = 'pic sign'; box.style.background = SIGNS[id][0]; box.replaceChildren(drawn(SIGNS[id][1])); }
  const img = el('img', { alt: '', loading: 'lazy', src: `icon/${id}`, onload: () => { box.className = 'pic'; box.style.background = ''; box.replaceChildren(img); } });
  // Not on this PC yet: it is fetched, and the letter stays until then.
  img.onerror = async () => {
    img.onerror = null;
    if (!id.startsWith('lwk.') && await invoke('icon', { id }).catch(() => false)) img.src = `icon/${id}?new`;
  };
  // Loading only starts for pictures that are in the page.
  if (img.loading) { img.loading = 'eager'; }
  return box;
};

/** The one button that every app has. It changes by itself while something goes on. */
export function doer(id, name) {
  const b = el('button', { className: 'do' });
  b.dataset.id = id;
  b.dataset.name = name;
  dress(b);
  b.onclick = (e) => { e.stopPropagation(); act(b.dataset.does, id, name); };
  return b;
}
function dress(b) {
  const id = b.dataset.id, now = button(id, state.has.has(id), state.news.has(id), state.jobs.get(id));
  // The one for everything at once has no app of its own.
  if (!id && !now.part && now.does !== 'stop') Object.assign(now, { word: 'Update all', does: 'update' });
  b.textContent = now.word;
  b.dataset.does = now.does ?? '';
  b.disabled = !now.does;
  b.title = now.does === 'stop' ? 'Click to stop' : '';
  b.classList.toggle('runs', now.part != null);
  b.style.setProperty('--part', `${now.part ?? 0}%`);
}
const dressAll = () => document.querySelectorAll('.do').forEach(dress);

export async function act(does, id, name) {
  if (!does) return;
  try {
    if (does === 'open') return say((await invoke('open', { id })) ? `${name} is opening` : `${name} does not start`);
    if (does === 'stop') return await invoke('stop', { id });
    if (does === 'remove' && !(await ask(`Remove ${name}?`, 'The app goes. What you made with it stays, and is there again if you get it back.', 'Remove'))) return;
    await invoke('add', { what: does, id });
    follow();
  } catch (e) { say(String(e)); }
}

/** Watches the work until there is none left. */
async function follow() {
  if (polling) return;
  polling = true;
  let again = false;
  try {
    for (;;) {
      const { busy, jobs } = await invoke('jobs');
      for (const job of jobs) {
        const before = state.jobs.get(job.id)?.state, ended = !['waits', 'runs'].includes(job.state);
        state.jobs.set(job.id, job);
        if (!ended || before === job.state) continue;
        if (before == null) continue;
        again = true;
        if (job.what === 'list') { await learn(); continue; }
        const name = $(`.do[data-id="${CSS.escape(job.id)}"]`)?.dataset.name ?? job.id;
        if (job.state === 'failed') say(job.why);
        else if (job.state === 'done') say(job.what === 'get' ? `${name} is ready` : job.what === 'remove' ? `${name} is gone` : job.id ? `${name} is up to date` : 'Everything is up to date');
        await own();
        if (job.what === 'update') { await fresh(); if (place.at === 'news') show(place); }
        if (place.at === 'own') show(place);
        document.dispatchEvent(new CustomEvent('changed', { detail: job.id }));
      }
      dressAll();
      document.dispatchEvent(new CustomEvent('jobs'));
      if (!busy) break;
      await new Promise((r) => setTimeout(r, 400));
    }
  } catch (e) { console.error(e); } finally { polling = false; }
  if (again) dressAll();
}

async function own() {
  try { state.has = new Map((await invoke('installed')).map((a) => [a.id, a])); } catch (e) { console.error(e); state.has = new Map(); }
  places();
}
async function fresh() {
  try { state.news = new Map((await invoke('updates')).map((a) => [a.id, a])); state.newsWhy = ''; } catch (e) { state.newsWhy = String(e); }
  places();
}

function places() {
  const one = ([at, name, path]) => {
    const count = at === 'news' ? state.news.size : 0;
    return el('button', { className: place.at === at ? 'on' : '', onclick: () => go({ at }) }, drawn(path), el('span', {}, name), count ? el('b', {}, String(count)) : null);
  };
  const kinds = KINDS.filter(([k]) => counted[k]).map(([kind, name, path]) =>
    el('button', { className: place.at === 'kind' && place.kind === kind ? 'on small' : 'small', onclick: () => go({ at: 'kind', kind, name }) }, drawn(path), el('span', {}, name)));
  $('#places').replaceChildren(...PLACES.map(one), ...(kinds.length ? [el('h3', {}, 'By kind'), ...kinds] : []));
}

/** Opens a place, and remembers the way back. */
export function go(to) {
  if (place.at !== 'load') back.push({ ...place, top: $('#page').scrollTop });
  if (back.length > 40) back.shift();
  show(to);
}
export function goBack() {
  const to = back.pop() ?? { at: 'front' };
  if (to.at === 'found') $('#find input').value = to.text;
  show(to);
}

const card = (a) => {
  const c = el('div', { className: 'card', tabIndex: 0, role: 'link', onclick: () => go({ at: 'app', id: a.id }), onkeydown: (e) => { if (e.key === 'Enter' && e.target === c) c.click(); } },
    icon(a.id, a.name),
    el('div', {}, el('b', {}, el('span', {}, a.name), a.checked ? checked() : null), el('p', {}, a.summary)),
    doer(a.id, a.name));
  return c;
};
export const checked = () => { const s = drawn('M7 12.5l3.5 3.5L17 9'); s.classList.add('seal'); const t = el('i', { title: 'Really comes from its maker' }, s); return t; };
const cards = (apps) => el('div', { className: 'cards' }, apps.map(card));
const head = (name, more) => el('header', {}, el('h1', {}, name), more ? el('p', {}, more) : null);

/** A small card for the rows of the front page. */
const tile = (a) => {
  const own = a.id.startsWith('lwk.own.'), open = () => (own ? act('open', a.id, a.name) : go({ at: 'app', id: a.id }));
  const t = el('div', { className: 'tile', tabIndex: 0, role: 'link', onclick: open, onkeydown: (e) => { if (e.key === 'Enter' && e.target === t) open(); } },
    el('div', {}, icon(a.id, a.name), doer(a.id, a.name)), el('b', {}, el('span', {}, a.name), a.checked ? checked() : null), el('p', { title: a.summary }, a.summary));
  return t;
};
const row = (name, apps, all) => [el('h2', {}, name, all ? el('button', { className: 'all', onclick: all }, 'See all') : null), el('div', { className: all ? 'tiles' : 'tiles own' }, apps.map(tile))];

/** One app, large, in front of the eclipse. The next one comes by itself, unless somebody is reading. */
function stage(apps) {
  const stars = STARS.map((s) => [...s, apps.find((a) => a.id === s[0])]).filter((s) => s[4]);
  if (!stars.length) return null;
  const say = el('div', { className: 'say' }), big = el('div', { className: 'sun' }), dots = el('nav', { 'aria-label': 'Which app' });
  const box = el('section', { className: 'stage' }, big, say, dots);
  let at = 0;
  const turn = (to) => {
    at = (to + stars.length) % stars.length;
    const [id, head, words, from, a] = stars[at];
    big.replaceChildren(icon(id, a.name));
    say.replaceChildren(el('small', {}, head), el('h1', {}, a.name), el('p', {}, words), el('footer', {}, doer(id, a.name), el('span', {}, from)));
    dots.replaceChildren(...stars.map((s, i) => el('button', { className: i === at ? 'on' : '', 'aria-label': s[4].name, onclick: (e) => { e.stopPropagation(); turn(i); } })));
  };
  box.onclick = () => go({ at: 'app', id: stars[at][0] });
  turn(Math.floor(Date.now() / 864e5) % stars.length);
  const clock = setInterval(() => {
    if (!box.isConnected) return clearInterval(clock);
    if (!document.hidden && !box.matches(':hover, :focus-within') && !matchMedia('(prefers-reduced-motion: reduce)').matches) turn(at + 1);
  }, 9000);
  return box;
}

async function show(to) {
  const mine = ++asked, page = $('#page'), fill = (...what) => { if (mine === asked) { page.replaceChildren(...what.filter(Boolean)); page.scrollTop = to.top ?? 0; } };
  place = to;
  if (to.at !== 'found') $('#find input').value = '';
  places();
  try {
    if (!state.ready && !['own'].includes(to.at)) return fill(...missing());
    if (to.at === 'front') {
      const rows = await Promise.all(PICKS.map(async ([name, ids]) => [name, await invoke('some', { ids })]));
      const own = OWN.map(([id, name, summary]) => ({ id, name, summary })), list = rows.filter((r) => r[1].length).map(([name, apps]) => row(name, apps, () => go({ at: 'pick', name })));
      list.splice(1, 0, row('Made for LwkOS', own));
      fill(stage(await invoke('some', { ids: STARS.map((s) => s[0]) })), ...list.flat(), el('p', { className: 'quiet' }, `${state.count.toLocaleString('en')} apps. Looking around stays on this PC.`));
    } else if (to.at === 'pick') {
      const ids = PICKS.find((p) => p[0] === to.name)?.[1] ?? [];
      fill(head(to.name), cards(await invoke('some', { ids })));
    } else if (to.at === 'kind') {
      const got = await invoke('kind', { kind: to.kind, liked: LIKED, from: 0 }), box = cards(got.apps);
      let have = got.apps.length;
      const more = el('button', { className: 'more', onclick: async () => {
        const next = await invoke('kind', { kind: to.kind, liked: LIKED, from: have });
        box.append(...next.apps.map(card));
        have += next.apps.length;
        more.hidden = have >= next.all;
      } }, 'More');
      more.hidden = have >= got.all;
      fill(head(to.name, `${got.all} apps`), box, more);
    } else if (to.at === 'found') {
      const got = await invoke('search', { text: to.text, liked: LIKED });
      fill(head(`"${to.text}"`, got.all ? `${got.all} ${got.all === 1 ? 'app' : 'apps'}` : ''), got.all ? cards(got.apps) : el('p', { className: 'none' }, 'Nothing on Flathub fits that. Try another word, or fewer. Small tools of Debian are not in here: in the terminal, sudo apt install and the name gets one.'));
    } else if (to.at === 'own') {
      const list = [...state.has.values()].sort((a, b) => a.name.localeCompare(b.name));
      const row = (a) => el('div', { className: 'row' }, icon(a.id, a.name), el('div', { onclick: () => state.ready && go({ at: 'app', id: a.id }) }, el('b', {}, a.name), el('p', {}, [a.version, a.size].filter(Boolean).join(', '))),
        el('button', { className: 'plain', onclick: () => act('remove', a.id, a.name) }, 'Remove'), doer(a.id, a.name));
      fill(head('Installed', list.length ? 'What came with LwkOS is not in this list.' : ''), list.length ? el('div', { className: 'rows' }, list.map(row)) : el('p', { className: 'none' }, 'Nothing yet. What you get here shows up in this list.'));
    } else if (to.at === 'news') {
      const list = [...state.news.values()], apps = list.filter((a) => state.has.has(a.id)), rest = list.length - apps.length;
      const row = (a) => el('div', { className: 'row' }, icon(a.id, a.name), el('div', {}, el('b', {}, a.name || a.id), el('p', {}, [a.version, a.size].filter(Boolean).join(', '))), doer(a.id, a.name));
      const all = list.length ? el('button', { className: 'big do', onclick: (e) => act(e.currentTarget.dataset.does, '', 'Everything') }, 'Update all') : null;
      if (all) all.dataset.id = '';
      fill(head('Updates', state.newsWhy || (list.length ? '' : 'Everything is up to date.')), all, apps.length ? el('div', { className: 'rows' }, apps.map(row)) : null,
        rest ? el('p', { className: 'quiet' }, `And ${rest} shared ${rest === 1 ? 'part' : 'parts'} that apps need.`) : null, el('button', { className: 'plain again', onclick: async (e) => { e.target.textContent = 'Looking...'; await fresh(); show(place); } }, 'Look again'));
    } else if (to.at === 'app') {
      await showApp(to.id, fill);
    }
    dressAll();
  } catch (e) {
    fill(head('That did not work', String(e)));
  }
}

/** The first time there is no list of apps yet. */
function missing() {
  const job = state.jobs.get(''), runs = job && ['waits', 'runs'].includes(job.state);
  if (runs) return [head('One moment'), el('p', { className: 'none load' }, el('span', { className: 'spin' }), 'Getting the list of apps from Flathub. Only the first time.')];
  return [head('Almost there', job?.state === 'failed' ? job.why : ''), el('p', { className: 'none' }, 'LwkStore shows the apps of Flathub, the biggest place for Linux apps. It needs their list once, about 12 MB.'),
    el('button', { className: 'more', onclick: load }, 'Get the list')];
}
async function load() {
  await invoke('add', { what: 'list', id: '' });
  state.jobs.set('', { id: '', what: 'list', state: 'runs', percent: 0 });
  show(place.at === 'load' ? { at: 'front' } : place);
  follow();
}
async function learn() {
  try {
    const start = await invoke('start');
    [state.ready, state.count, counted] = [true, start.apps, start.kinds];
  } catch { state.ready = false; }
  show(place);
}

/** Called from outside, with something to look for. */
async function called() {
  const text = await invoke('word');
  if (text) look(text);
}
globalThis.lwk.called = called;

function look(text) {
  $('#find input').value = text;
  if (text.trim()) { if (place.at === 'found') show({ at: 'found', text }); else go({ at: 'found', text }); } else if (place.at === 'found') goBack();
}

let typing;
$('#find input').oninput = (e) => { clearTimeout(typing); typing = setTimeout(() => look(e.target.value), 140); };
addEventListener('keydown', (e) => {
  const field = $('#find input');
  if (e.key === 'Escape') { if (document.activeElement === field && field.value) { field.value = ''; look(''); } else if (back.length) goBack(); } else if ((e.ctrlKey && e.key === 'f') || (e.key === '/' && document.activeElement !== field)) { e.preventDefault(); field.focus(); field.select(); } else if (e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey && /\S/.test(e.key) && document.activeElement?.tagName !== 'INPUT') field.focus();
});

(async () => {
  await Promise.all([own(), learn()]);
  if (state.ready) {
    await called();
    // The list is refreshed quietly, for the next look. First what you came for.
    fresh();
    setTimeout(() => invoke('newer').catch(console.error), 20_000);
  } else await load();
  try { const { busy } = await invoke('jobs'); if (busy) follow(); } catch { /* No work, then. */ }
})();
export { size };
