// The window of LwkVault. Passwords only come here when somebody looks at them.
import { invoke } from './host.js';
import { moon } from './moon.js';
import { make } from './make.js';
import { code, read } from './codes.js';

const $ = (id) => document.getElementById(id);
const page = $('page'), side = document.querySelector('aside'), search = $('find').querySelector('input');
let all = null, place = 'all', chosen = null, here = false, ticking = 0;
const wish = { long: 20, numbers: true, signs: true };

/** An element. Text stays text, so a name can never become part of the page. */
function el(tag, props = {}, ...kids) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (k.startsWith('on')) e.addEventListener(k.slice(2), v);
    else if (k === 'class') e.className = v;
    else if (v === true) e.setAttribute(k, '');
    else if (v !== false && v != null) e.setAttribute(k, v);
  }
  e.append(...kids.flat().filter((k) => k != null && k !== false));
  return e;
}
const button = (name, kind, go) => el('button', { class: kind, type: 'button', onclick: go }, name);

let saying = 0;
function say(text) {
  $('say')?.remove();
  clearTimeout(saying);
  document.body.append(el('div', { id: 'say', role: 'status' }, String(text)));
  saying = setTimeout(() => $('say')?.remove(), 4200);
}

/** Asks the program. If it has locked itself meanwhile, the door is shown. */
async function ask(name, args) {
  try {
    return await invoke(name, args);
  } catch (e) {
    if (e === 'locked') { await start(); return null; }
    throw e;
  }
}
async function act(name, args) {
  document.body.classList.add('works');
  try {
    const now = await ask(name, args);
    if (now) { all = now; return now; }
  } catch (e) { say(e); }
  finally { document.body.classList.remove('works'); }
  return null;
}

function sure(title, text, yes, go) {
  const shut = () => { $('ask').hidden = true; $('ask').replaceChildren(); };
  const well = button(yes, 'yes', () => { shut(); go(); });
  $('ask').replaceChildren(el('div', { role: 'dialog', 'aria-label': title }, el('h2', {}, title), el('p', {}, text), el('footer', {}, button('Not now', '', shut), well)));
  $('ask').hidden = false;
  well.focus();
}

// ---- The door ----

function door(problem = '') {
  clearInterval(ticking);
  side.hidden = true;
  chosen = null;
  place = 'all';
  search.value = '';
  const files = all.files;
  let file = files[0]?.path, fresh = !files.length;
  const draw = (bad = '') => {
    const word = el('input', { class: 'in', type: 'password', 'aria-label': 'Password', placeholder: fresh ? 'Pick one password you will not forget' : 'Your password', autocomplete: 'off' });
    const twice = el('input', { class: 'in', type: 'password', 'aria-label': 'The same again', placeholder: 'The same again', autocomplete: 'off' });
    const told = el('p', { class: 'bad', role: 'alert' }, bad);
    const gate = el('form', { class: 'gate', onsubmit: async (e) => {
      e.preventDefault();
      if (gate.classList.contains('works')) return;
      if (fresh && word.value !== twice.value) return void (told.textContent = 'The two are not the same.');
      gate.classList.add('works');
      told.textContent = '';
      try {
        all = await invoke(fresh ? 'make' : 'open', { word: word.value, file });
        word.value = twice.value = '';
        show();
      } catch (err) { gate.classList.remove('works'); told.textContent = String(err); word.select(); }
    } },
    el('div', { class: 'moon' }, moon()), el('h1', {}, 'LwkVault'),
    el('p', {}, fresh ? 'One password for all the others. It is not written down anywhere: if it is lost, nobody can open the file, not even us.'
      : files.find((f) => f.path === file)?.name ?? ''),
    word, fresh && twice, told,
    el('button', { class: 'more', type: 'submit' }, fresh ? 'Make my vault' : 'Open'),
    el('div', { class: 'links' },
      !fresh && files.filter((f) => f.path !== file).slice(0, 4).map((f) => button(f.name, 'link', () => { file = f.path; draw(); })),
      fresh && files.length > 0 && button('Open one I have', 'link', () => { fresh = false; draw(); }),
      !fresh && !files.some((f) => f.name === 'Documents/Passwords.kdbx') && button('Make a new one', 'link', () => { fresh = true; draw(); })),
    fresh && !files.length && el('p', {}, 'You have a file of KeePass already? Put it into Documents, and it shows up here.'));
    page.replaceChildren(gate);
    word.focus();
  };
  draw(problem);
}

// ---- Inside ----

const living = () => all.list.filter((e) => !e.gone);
const PLACES = {
  all: ['All', () => living(), 'M4 6h16M4 12h16M4 18h16'],
  codes: ['With codes', () => living().filter((e) => e.code), 'M12 4a8 8 0 100 16 8 8 0 000-16zM12 8v4l3 2'],
  poor: ['Worth changing', () => living().filter((e) => e.weak || e.again), 'M12 4l9 16H3zM12 10v4M12 17v.01'],
  gone: ['Removed', () => all.list.filter((e) => e.gone), 'M5 7h14M9 7V4h6v3M7 7l1 13h8l1-13'],
};
const groups = () => [...new Set(living().map((e) => e.group))].filter(Boolean).sort();
const host = (url) => url.replace(/^\w+:\/\//, '').replace(/^www\./, '').split('/')[0];

function drawSide() {
  const go = (to) => () => { place = to; chosen = null; search.value = ''; show(); };
  const sign = (d) => { const s = el('i'); s.innerHTML = `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${d}"/></svg>`; return s.firstChild; };
  const one = (id, name, n, d) => el('button', { class: place === id && !chosen ? 'on' : '', onclick: go(id) }, sign(d), el('span', {}, name), n > 0 && id === 'poor' && el('b', {}, String(n)));
  $('places').replaceChildren(
    ...Object.entries(PLACES).map(([id, [name, list, d]]) => one(id, name, list().length, d)),
    ...(groups().length > 1 ? [el('h3', {}, 'Groups'), ...groups().map((g) => one(`group:${g}`, g, 0, 'M4 6h6l2 2h8v11H4z'))] : []),
    el('h3', {}, 'Vault'), one('more', 'Bring in, lock, password', 0, 'M8 11V8a4 4 0 018 0v3M6 11h12v9H6z'));
}

function rows() {
  const q = search.value.trim().toLowerCase();
  const from = q ? living() : place.startsWith('group:') ? living().filter((e) => e.group === place.slice(6)) : PLACES[place][1]();
  return q ? from.filter((e) => [e.title, e.user, e.url, e.notes, e.group].some((t) => t.toLowerCase().includes(q))) : from;
}

function copy(entry, which) {
  ask('copy', { id: entry.id, which }).then((n) => n && say(which === 'user' ? 'Copied.' : `Copied. It is gone again in ${n} seconds.`), say);
}

function drawList() {
  const list = rows(), name = search.value ? 'Found' : place.startsWith('group:') ? place.slice(6) : PLACES[place][0];
  const open = (e) => () => { chosen = e.id; show(); };
  page.replaceChildren(
    el('div', { class: 'head' }, el('h1', {}, name), button('Add', 'do', () => { chosen = 'new'; show(); })),
    list.length ? el('div', { class: 'rows' }, list.map((e) => el('div', { class: 'row', tabindex: 0, role: 'button', onclick: open(e), onkeydown: (k) => { if (k.target === k.currentTarget && (k.key === 'Enter' || k.key === ' ')) { k.preventDefault(); open(e)(); } } },
      el('div', { class: 'pic', 'aria-hidden': 'true' }, (e.title[0] ?? '?').toUpperCase()),
      el('div', {}, el('b', {}, e.title || 'Without a name'), el('p', {}, e.user || host(e.url) || 'No user name')),
      e.code && el('span', { class: 'tag soft' }, 'Code'), e.again && el('span', { class: 'tag soft' }, 'Used twice'), e.weak && el('span', { class: 'tag' }, 'Weak'),
      e.has && !e.gone && button('Copy', 'do', (k) => { k.stopPropagation(); copy(e, 'password'); }))))
      : el('p', { class: 'none' }, search.value ? 'Nothing has that in it.' : { all: 'Nothing in here yet. Add one, or bring the passwords from your browser.', codes: 'None has a code yet.', poor: 'All of them are good.', gone: 'Nothing was removed.' }[place] ?? 'Nothing here.'));
}

function field(name, value, ...more) {
  return el('div', { class: 'field' }, el('span', {}, name), el('div', { class: 'with' }, value, ...more));
}

function drawOne(e) {
  const hidden = '\u2022'.repeat(12), word = el('div', { class: 'value secret' }, hidden);
  const look = button('Show', 'plain', async () => {
    if (word.textContent !== hidden) { word.textContent = hidden; look.textContent = 'Show'; return; }
    const secret = await ask('secret', { id: e.id, which: 'password' }).catch(say);
    if (secret) { word.textContent = secret; look.textContent = 'Hide'; }
  });
  const parts = [button('\u2039 Back', 'back', () => { chosen = null; show(); }), el('div', { class: 'head' }, el('h1', {}, e.title || 'Without a name'), !e.gone && button('Change', 'do', () => drawForm(e)))];
  const form = el('div', { class: 'form' },
    e.user && field('User name', el('div', { class: 'value' }, e.user), button('Copy', 'do', () => copy(e, 'user'))),
    e.has && field('Password', word, look, button('Copy', 'do', () => copy(e, 'password'))),
    e.weak && el('p', { class: 'warn' }, 'This one could be guessed. Change it on the website first, then here.'),
    e.again && el('p', { class: 'warn' }, 'Another entry has the same password. If one website loses it, both are open.'));
  if (e.code) {
    const now = el('div', { class: 'value code secret' }, '\u2022\u2022\u2022'), ring = el('i', { class: 'ring' });
    form.append(field('Code', now, ring, button('Copy', 'do', () => ask('copy', { text: now.dataset.code, which: 'code' }).then((n) => n && say('Copied.'), say))));
    ask('secret', { id: e.id, which: 'code' }).then((uri) => {
      const how = uri && read(uri);
      if (!how) return void (now.textContent = 'This kind is not understood');
      const tick = async () => {
        if (!now.isConnected) return clearInterval(ticking);
        const c = await code(how).catch((why) => { now.textContent = String(why); });
        if (!c) return clearInterval(ticking);
        now.dataset.code = c.code;
        now.textContent = c.code.replace(/^(\d{3})(\d{3})$/, '$1 $2');
        ring.style.setProperty('--part', c.left / how.period);
      };
      clearInterval(ticking);
      ticking = setInterval(tick, 1000);
      tick();
    }, say);
  }
  if (e.url) form.append(field('Website', el('div', { class: 'value' }, e.url)));
  if (e.notes) form.append(field('Notes', el('div', { class: 'value' }, e.notes)));
  if (e.group) form.append(el('p', { class: 'quiet' }, `In the group ${e.group}.`));
  if (e.files || e.more.length) form.append(el('p', { class: 'quiet' }, `KeePassXC shows more of it: ${[...(e.files ? [`${e.files} ${e.files > 1 ? 'files' : 'file'}`] : []), ...e.more].join(', ')}.`));
  form.append(el('div', { class: 'foot' }, e.gone
    ? [button('Put back', 'do', async () => { if (await act('back', { id: e.id })) { chosen = null; show(); } }),
      button('Remove for good', 'plain', () => sure('Remove it for good?', `${e.title} can't be brought back after this.`, 'Remove', async () => { if (await act('remove', { id: e.id })) { chosen = null; show(); } }))]
    : button('Remove', 'plain', async () => { if (await act('remove', { id: e.id })) { chosen = null; show(); say('It is under Removed now.'); } })));
  page.replaceChildren(...parts, form);
}

function drawForm(e) {
  const fresh = !e;
  const input = (value, kind = '') => { const i = el('input', { class: `in ${kind}`, type: 'text', spellcheck: 'false', autocomplete: 'off' }); i.value = value ?? ''; return i; };
  const title = input(e?.title), user = input(e?.user), url = input(e?.url), word = input('', 'secret'), uri = input('', 'secret');
  const notes = el('textarea', { class: 'in', spellcheck: 'false' });
  notes.value = e?.notes ?? '';
  let was = { word: '', uri: '' };
  if (fresh) word.value = make(wish);
  else for (const [which, to, key] of [['password', word, 'word'], ['code', uri, 'uri']]) if (which === 'password' ? e.has : e.code) ask('secret', { id: e.id, which }).then((t) => { if (t) to.value = was[key] = t; }, () => {});
  const long = el('input', { type: 'range', min: 10, max: 48, 'aria-label': 'How long' }), told = el('span', {}, String(wish.long));
  long.value = wish.long;
  const again = () => { word.value = make(wish); told.textContent = `${wish.long} long`; };
  long.addEventListener('input', () => { wish.long = Number(long.value); again(); });
  const kind = (name, key) => { const b = button(name, '', () => { wish[key] = !wish[key]; b.setAttribute('aria-checked', wish[key]); again(); }); b.setAttribute('role', 'switch'); b.setAttribute('aria-checked', wish[key]); return b; };
  told.textContent = `${wish.long} long`;
  const label = (name, what, ...more) => el('label', {}, el('span', {}, name), what, ...more);
  const form = el('form', { class: 'form', onsubmit: async (k) => {
    k.preventDefault();
    const typed = { id: e?.id ?? '', title: title.value, user: user.value, url: url.value, notes: notes.value };
    if (fresh || word.value !== was.word) typed.password = word.value;
    if (uri.value !== was.uri) typed.code = uri.value;
    const now = await act('keep', typed);
    if (now) { chosen = now.id; show(); say('Saved.'); }
  } },
  label('Name', title), label('User name or email', user),
  label('Password', word), el('div', { class: 'maker' }, button('New', '', again), long, told, kind('Numbers', 'numbers'), kind('Signs', 'signs')),
  label('Website', url), label('Key for codes, if the website gives one', uri), label('Notes', notes),
  el('div', { class: 'foot' }, el('button', { class: 'more', type: 'submit' }, 'Save'), button('Not now', 'plain', () => { if (fresh) chosen = null; show(); })));
  page.replaceChildren(el('div', { class: 'head' }, el('h1', {}, fresh ? 'A new one' : `Change ${e.title}`)), form);
  title.focus();
}

async function drawMore() {
  const list = el('div', { class: 'rows' }, el('p', { class: 'quiet' }, 'Looking for lists.'));
  const old = el('input', { class: 'in', type: 'password', placeholder: 'The password now', 'aria-label': 'The password now' });
  const one = el('input', { class: 'in', type: 'password', placeholder: 'The new one', 'aria-label': 'The new one' });
  const two = el('input', { class: 'in', type: 'password', placeholder: 'The new one again', 'aria-label': 'The new one again' });
  const minutes = el('div', { class: 'maker' }, [1, 5, 15, 60].map((m) => el('button', { type: 'button', role: 'radio', 'aria-checked': String(all.minutes === m), onclick: async () => { if (await act('minutes', { to: m })) show(); } }, m === 60 ? 'An hour' : m === 1 ? 'A minute' : `${m} minutes`)));
  page.replaceChildren(el('div', { class: 'head' }, el('h1', {}, 'Your vault')),
    el('div', { class: 'box' }, el('h3', {}, 'From your browser'), el('p', {}, 'In Opera GX or Chrome: settings, passwords, and there "Export passwords". Save the file in Downloads, and it shows up here.'), list),
    el('div', { class: 'box' }, el('h3', {}, 'Locks itself after'), minutes, el('p', {}, 'Also when the screen locks, and when you close the window.')),
    el('form', { class: 'box', onsubmit: async (k) => {
      k.preventDefault();
      if (one.value !== two.value) return say('The two new ones are not the same.');
      if (await act('word', { old: old.value, new: one.value })) { say('From now on the new password opens it.'); show(); }
    } }, el('h3', {}, 'Another password for the vault'), old, one, two, el('div', { class: 'foot' }, el('button', { class: 'do', type: 'submit' }, 'Change it'))),
    el('div', { class: 'box' }, el('h3', {}, 'The file'), el('div', { class: 'value' }, all.file.name), el('p', {}, 'It is encrypted, and of the same kind as with KeePass. KeePassXC opens it on Windows and Macs, and there are apps for phones. Your backups have it too.')));
  const found = await ask('sheets').catch(() => []);
  if (!found) return;
  list.replaceChildren(...(found.length ? found.map((f) => el('div', { class: 'with' }, el('div', { class: 'value' }, f.name), button('Bring in', 'do', async () => {
    const now = await act('bring', { path: f.path });
    if (!now) return;
    show();
    sure(now.many ? `${now.many} are in the vault now` : 'They were all in the vault already', `${f.name} has all of them in plain text. Anybody who opens it can read them. Remove that file?`, 'Remove it', async () => { if (await act('burn', { path: f.path })) { say('The file is gone.'); show(); } });
  }))) : [el('p', { class: 'quiet' }, 'There is no such file yet.')]));
}

function show() {
  if (!all.open) return door();
  side.hidden = false;
  clearInterval(ticking);
  drawSide();
  const e = all.list.find((l) => l.id === chosen);
  if (chosen === 'new') drawForm(null);
  else if (e) drawOne(e);
  else if (place === 'more' && !search.value) drawMore();
  else drawList();
  page.scrollTop = 0;
}

async function start() {
  all = await invoke('state');
  show();
}

search.addEventListener('input', () => { chosen = null; if (!search.value && place === 'more') place = 'all'; drawSide(); drawList(); });
$('lock').addEventListener('click', async () => { all = await invoke('lock'); show(); });
for (const k of ['pointermove', 'keydown', 'wheel']) addEventListener(k, () => { here = true; }, { passive: true });
addEventListener('keydown', (k) => {
  if (k.key === 'Escape') {
    if (!$('ask').hidden) { $('ask').hidden = true; $('ask').replaceChildren(); } else if (all?.open && chosen) { chosen = null; show(); } else if (search.value) { search.value = ''; show(); }
  } else if ((k.ctrlKey || k.metaKey) && k.key === 'f' && all?.open) { k.preventDefault(); search.focus(); search.select(); }
});
// It may have locked itself. Asking does not keep it open, but somebody who is there does.
setInterval(async () => {
  if (!all?.open) return;
  const open = await invoke('still', { here });
  here = false;
  if (!open) start();
}, 3000);
start();
