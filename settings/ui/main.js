import { invoke } from './host.js';
import { moon } from './moon.js';
import { INKS, PLACES, ago, day, find, hour, long, rainbow, room, told, turnOf } from './places.js';

const $ = (id) => document.getElementById(id);
const page = $('page'), search = $('find').querySelector('input');
/** What the desktop remembers, and the things that are only asked for when their page is open. */
let desk = null, place = 'look';
const known = {};

/** An element. Text stays text, so a name can never become part of the page. */
function el(tag, props = {}, ...kids) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (k.startsWith('on')) e.addEventListener(k.slice(2), v);
    else if (k === 'style') e.style.cssText = v;
    else if (v !== null && v !== undefined && v !== false) e.setAttribute(k === 'cls' ? 'class' : k, v === true ? '' : v);
  }
  e.append(...kids.flat().filter((x) => x !== null && x !== undefined && x !== ''));
  return e;
}
function icon(d) {
  const s = document.createElementNS('http://www.w3.org/2000/svg', 'svg'), p = document.createElementNS('http://www.w3.org/2000/svg', 'path');
  s.setAttribute('viewBox', '0 0 24 24'); p.setAttribute('d', d); s.append(p);
  return s;
}
const CROSS = 'M7 7l10 10M17 7L7 17';

const label = (row) => row.label ?? desk?.switches.find((s) => s.name === row.name)?.label ?? row.name;
const say = (e) => {
  document.querySelector('#say')?.remove();
  const box = el('p', { id: 'say', role: 'status' }, String(e || 'That did not work.'));
  document.body.append(box);
  setTimeout(() => box.remove(), 5000);
};

/** Changes something, and draws the page again with what is true now. */
async function lwk(...words) {
  try { desk = await invoke('lwk', { words }); } catch (e) { say(e); }
  draw();
}
const learn = async (name, ask, args) => { try { known[name] = await invoke(ask, args); } catch (e) { say(e); } draw(); };
/** Asks once, and draws again when the answer is there. */
function once(name) {
  if (known[name] === undefined) { known[name] = null; learn(name, name); }
  return known[name];
}

// ---- Rows --------------------------------------------------------------------

const line = (row, control, tall = false) => el('div', { cls: tall ? 'line tall' : 'line' },
  el('div', {}, el('b', {}, label(row)), row.more && !['walls', 'about', 'news', 'older', 'backup', 'copies', 'versions', 'printers', 'used', 'tidy', 'large', 'hours', 'warmth', 'zone', 'size', 'allowed', 'color', 'looks', 'layouts', 'projects', 'touchpad', 'mouse', 'charge', 'slept'].includes(row.kind) ? el('p', {}, row.more) : ''), control ?? '');
const toggle = (name, on, change) => el('button', { cls: 'toggle', role: 'switch', 'aria-checked': String(!!on), 'aria-label': name, 'data-key': name, onclick: () => change(!on) });
const choose = (name, options, now, change) => el('div', { cls: 'pickone', role: 'radiogroup', 'aria-label': name },
  options.map(([value, word]) => el('button', { role: 'radio', 'aria-checked': String(value === now), 'data-key': `${name} ${value}`, onclick: () => value !== now && change(value) }, word)));
/** Drawn while it moves, told when it is let go. */
const slide = (name, least, most, step, now, change, cls = '') => {
  const at = (v) => `${((v - least) / (most - least)) * 100}%`;
  return el('input', { type: 'range', min: least, max: most, step, value: now, cls, 'aria-label': name, 'data-key': name, style: `--at: ${at(now)}`, oninput: (e) => e.target.style.setProperty('--at', at(e.target.value)), onchange: (e) => change(Number(e.target.value)) });
};
/** Typed, and told with Return or when you go on. */
const write = (name, now, hint, change, cls = 'word') => {
  const tell = (e) => { const text = e.target.value.trim(); if (text !== now) change(text); };
  return el('input', { type: 'text', cls, value: now, placeholder: hint, spellcheck: 'false', autocomplete: 'off', 'aria-label': name, 'data-key': name, onchange: tell, onkeydown: (e) => { if (e.key === 'Enter') e.target.blur(); if (e.key === 'Escape') { e.target.value = now; e.target.blur(); } } });
};
/** A long list to pick from, by typing a part of a name. */
function pick(name, hint, all, change) {
  const list = el('div', { cls: 'found', hidden: true });
  const show = (e) => {
    const words = e.target.value.toLowerCase().split(/\s+/).filter(Boolean);
    const fits = words.length ? all.filter(([id, text]) => words.every((w) => `${text} ${id}`.toLowerCase().includes(w))).slice(0, 40) : [];
    list.hidden = !words.length;
    list.replaceChildren(...(fits.length ? fits.map(([id, text]) => el('button', { onclick: () => change(id) }, text, text === id ? '' : el('small', {}, id))) : [el('p', { cls: 'line side' }, 'Nothing like that')]));
  };
  return [el('input', { type: 'text', cls: 'word', style: 'width: 100%', placeholder: hint, spellcheck: 'false', autocomplete: 'off', 'aria-label': name, 'data-key': name, oninput: show }), list];
}

const pads = (kind, none) => (row) => {
  const all = once('pads');
  if (!all) return line({ label: 'Looking' });
  const it = all[kind];
  if (!it) return line({ label: none });
  const set = (what) => (value) => learn('pads', 'pad', { kind, what, value });
  const own = (text, more, what) => line({ label: text, more, kind: '' }, toggle(`${kind} ${what}`, it[what], set(what)));
  return [
    own('The page follows the fingers', 'Natural scrolling, like on a phone.', 'naturalScroll'),
    kind === 'touchpad' ? own('A tap is a click', 'With two fingers it is the right button.', 'tapToClick') : own('Left handed', 'The right button clicks.', 'leftHanded'),
    kind === 'touchpad' ? own('Asleep while you type', 'So your palm does not move the cursor.', 'disableWhileTyping') : null,
    line({ label: 'Speed' }, slide(`${kind} speed`, -1, 1, 0.1, it.pointerAcceleration ?? 0, set('pointerAcceleration'))),
  ].filter(Boolean);
};

const ROWS = {
  switch: (row) => line(row, toggle(label(row), desk.settings[row.name], (on) => lwk(on ? 'on' : 'off', row.name))),
  one: (row) => line(row, choose(row.label, row.options, String(desk.settings[row.key]), (v) => lwk(row.key, v))),
  open: (row) => line(row, el('button', { cls: 'act', 'data-key': row.label, onclick: () => invoke('open', { what: row.what }).catch(say) }, row.word)),
  fact: (row) => line(row),
  walls: () => {
    const now = desk.settings.wallpaper;
    const first = desk.walls[0]?.path;
    const button = (text, on, words, look) => el('button', { role: 'radio', 'aria-checked': String(on), 'aria-label': text, 'data-key': `wall ${text}`, onclick: () => lwk('wallpaper', words), cls: look ? null : 'dark' }, look, el('span', {}, text));
    const file = el('input', { type: 'file', accept: 'image/jpeg,image/png,video/mp4,video/webm,video/x-matroska', hidden: true, onchange: (e) => add(e.target.files[0]) });
    return el('div', { cls: 'line tall' }, el('div', { cls: 'walls', role: 'radiogroup', 'aria-label': 'Wallpaper' },
      desk.walls.map((w, i) => button(w.name, now === w.path || (now === '' && w.path === first), w.path, el('img', { src: `icon/${i}`, alt: '', loading: 'lazy' }))),
      button('Eclipse', now === 'eclipse', 'eclipse', null),
      el('button', { cls: 'add', 'data-key': 'add wall', onclick: () => file.click() }, icon('M12 5v14M5 12h14'), 'Your own picture or video')), file);
  },
  color: () => {
    const now = desk.settings.accent, own = now && !INKS.some(([, c]) => c === now);
    const typed = (v) => (/^#?[0-9a-f]{6}$/i.test(v) ? lwk('color', v.startsWith('#') ? v : `#${v}`) : (say('Write it like #6fa8ff.'), draw()));
    return [
      el('div', { cls: 'line tall' }, el('div', {}, el('b', {}, 'Color'), el('p', {}, 'It takes the place of gold everywhere: the dock, the notch, windows, the lock screen and all Lwk apps. Some follow when they are opened again.')),
        el('div', { cls: 'inks', role: 'radiogroup', 'aria-label': 'Color' }, INKS.map(([name, c]) => el('button', { role: 'radio', 'aria-checked': String(c === now), 'data-key': `ink ${name}`, onclick: () => lwk('color', c || 'moon') }, el('i', { style: `--ink: ${c || 'hsl(35 80% 58%)'}` }), el('span', {}, name))))),
      line({ label: 'Your own', more: own ? `This one is ${now}.` : 'Slide, or write the code of a color.' }, el('div', { cls: 'chips', style: 'align-items: center; flex-wrap: nowrap' },
        slide('Your own color', 0, 359, 1, turnOf(now || '#eaa23e') ?? 0, (v) => lwk('color', rainbow(v)), 'rainbow'), write('Code of the color', now, '#6fa8ff', typed, 'when code'))),
    ];
  },
  looks: () => {
    const mine = desk.settings.looks ?? [];
    const keep = el('input', { type: 'text', cls: 'word', placeholder: 'A name for it', maxlength: 30, spellcheck: 'false', autocomplete: 'off', 'aria-label': 'A name for this look', 'data-key': 'look name' });
    const save = () => { const name = keep.value.trim().replace(/\s+/g, ' '); if (name) { keep.value = ''; lwk('look', 'save', ...name.split(' ')); } };
    keep.addEventListener('keydown', (e) => { if (e.key === 'Enter') save(); });
    return [
      ...mine.map((l) => el('div', { cls: 'line' }, el('i', { cls: 'ink', style: `--ink: ${l.accent || 'hsl(35 80% 58%)'}` }), el('div', { style: 'flex: 1' }, el('b', {}, l.name)),
        el('div', { cls: 'chips' }, el('button', { cls: 'act', 'data-key': `wear ${l.name}`, onclick: () => lwk('look', 'use', ...l.name.split(' ')) }, 'Use'), el('button', { cls: 'act', 'data-key': `drop ${l.name}`, onclick: () => ask(`Delete ${l.name}?`, 'What you see now stays. Only the saved look goes.', 'Delete', () => lwk('look', 'forget', ...l.name.split(' '))) }, 'Delete')))),
      line({ label: 'Save how it looks now', more: 'The color, icons, glass, wallpaper, halo and stars, under one name.' }, el('div', { cls: 'chips', style: 'flex-wrap: nowrap' }, keep, el('button', { cls: 'act', 'data-key': 'save look', onclick: save }, 'Save'))),
    ];
  },
  city: (row) => line(row, write(row.label, desk.settings.place?.name ?? '', 'None', (v) => lwk('weather', ...(v ? v.split(/\s+/) : ['off'])))),
  github: (row) => line(row, write(row.label, desk.settings.github, 'None', (v) => lwk('github', v || 'off'))),
  hours: () => {
    const { night_from: from, night_to: to } = desk.settings;
    const set = (a, b) => (a && b ? lwk('night', a, b) : (say('Write it like 19:00.'), draw()));
    return line({ label: 'Evening' }, el('div', { cls: 'chips', style: 'align-items: center' }, write('Evening begins', from, '', (v) => set(hour(v), to), 'when'), el('span', { cls: 'side' }, 'to'), write('Evening ends', to, '', (v) => set(from, hour(v)), 'when')));
  },
  // Candles are on the left, daylight on the right.
  warmth: () => line({ label: 'How warm' }, slide('How warm', 2000, 6000, 100, desk.settings.night_warmth, (v) => lwk('night', String(v)), 'warm')),
  size: () => {
    const now = once('size'), steps = [100, 125, 150, 175, 200];
    const shown = now && !steps.includes(now) ? [...steps, now].sort((a, b) => a - b) : steps;
    return line({ label: 'Size of everything', kind: '', more: 'Text, windows and the dock. An app that is open may need to be started again to look sharp.' }, choose('Size of everything', shown.map((n) => [n, `${n}%`]), now, (n) => learn('size', 'set_size', { to: String(n) })));
  },
  touchpad: pads('touchpad', 'This PC has no trackpad'),
  mouse: pads('mouse', 'No mouse is plugged in'),
  layouts: () => {
    const mine = once('keys'), all = once('layouts');
    if (!mine || !all) return line({ label: 'Languages' });
    const names = new Map(all), set = (list) => learn('keys', 'set_keys', { list });
    return el('div', { cls: 'line tall' }, el('div', {}, el('b', {}, 'Languages'), el('p', {}, mine.length > 1 ? 'Control, Windows and K goes to the next one.' : 'Add a second one, and Control, Windows and K switches between them.')),
      el('div', { cls: 'chips' }, mine.map((id) => el('span', { cls: 'chip' }, names.get(id) ?? id, mine.length > 1 ? el('button', { 'aria-label': `Remove ${names.get(id) ?? id}`, 'data-key': `no ${id}`, onclick: () => set(mine.filter((m) => m !== id)) }, icon(CROSS)) : el('i', { style: 'width: 6px' })))),
      mine.length < 4 ? pick('Add a language', 'Add a language, like Urdu or Hindi', all.filter(([id]) => !mine.includes(id)), (id) => set([...mine, id])) : '');
  },
  projects: (row) => {
    const mine = desk.settings.projects, set = (list) => lwk('projects', ...list);
    const add = el('input', { type: 'text', cls: 'word', style: 'width: 100%', placeholder: 'Add a folder, like ~/Work', spellcheck: 'false', 'aria-label': 'Add a folder', 'data-key': 'add folder', onkeydown: (e) => { const v = e.target.value.trim(); if (e.key === 'Enter' && /^[~/]/.test(v) && !mine.includes(v)) { e.target.value = ''; set([...mine, v]); } } });
    return el('div', { cls: 'line tall' }, el('div', {}, el('b', {}, row.label), el('p', {}, 'Every folder in one of these is a project.')),
      el('div', { cls: 'chips' }, mine.map((f) => el('span', { cls: 'chip' }, f, mine.length > 1 ? el('button', { 'aria-label': `Remove ${f}`, 'data-key': `no ${f}`, onclick: () => set(mine.filter((m) => m !== f)) }, icon(CROSS)) : el('i', { style: 'width: 6px' })))), add);
  },
  zone: () => {
    const now = once('zone'), all = once('zones');
    if (now === null || !all) return line({ label: 'Time zone' });
    const plain = (z) => z.replaceAll('_', ' ').replaceAll('/', ', ');
    return el('div', { cls: 'line tall' }, el('div', {}, el('b', {}, 'Time zone'), el('p', {}, `${plain(now)}. The clock sets itself from the internet.`)), pick('Time zone', 'Look for a city, like Karachi', all.map((z) => [z, plain(z)]), (name) => learn('zone', 'set_zone', { name })));
  },
  about: () => {
    const it = once('about');
    if (!it) return line({ label: 'Looking' });
    const facts = [['Computer', it.machine], ['Processor', it.processor && `${it.processor.replace(/\((R|TM)\)/g, '').replace(/ CPU| @.*/g, '')}, ${it.threads} threads`], ['Memory', room(it.memory, 1024)], ['Graphics', it.graphics?.join(', ')],
      ['Disk', it.stick ? 'Runs from a stick. What you change is gone after a restart' : `${room(it.free)} free of ${room(it.disk)}`], ['Kernel', it.kernel], ['Running for', it.on ? long(it.on) : '']];
    return facts.filter((f) => f[1]).map(([name, text]) => el('div', { cls: 'line' }, el('div', {}, el('b', {}, name)), el('span', { cls: 'side told' }, text)))
      .concat(it.stick ? line({ label: 'Install LwkOS', more: 'Puts it on a disk of this PC, so that everything stays. It asks before it touches anything.' }, el('button', { cls: 'act', 'data-key': 'install', onclick: () => invoke('open', { what: 'install' }).catch(say) }, 'Install')) : []);
  },
  news: () => {
    const it = once('updates');
    if (!it) return line({ label: 'Looking' });
    const does = (what) => learn('updates', 'update', { what });
    const daily = line({ label: 'Look once a day', more: 'It only looks. Nothing is installed before you say so.' }, toggle('Look once a day', it.daily, (on) => does(on ? 'daily' : 'never')));
    if (it.stick) return line({ label: 'Not on a stick', more: 'What is installed here would be gone after a restart. Once LwkOS is on a disk, its updates are here.' });
    if (it.runs) return line({ label: `This is LwkOS as it was on ${day(it.runs)}`, more: it.doing ? `${it.doing}.` : it.problem || (it.restart ? 'Restart once, then it is the system.' : 'Restart, and the newer one is back. Or keep this one, and the newer one is gone.') },
      it.doing ? '' : it.restart ? again() : el('button', { cls: 'act', 'data-key': 'keep', onclick: () => ask('Keep this one?', 'This copy becomes the system, and the updates after it are gone. Your files stay as they are.', 'Keep it', () => does('keep')) }, 'Keep this one'));
    if (it.doing) return el('div', { cls: 'line tall' }, el('div', {}, el('b', {}, it.doing), el('p', {}, it.doing === 'Installing' ? 'You can go on with what you do. Please leave the PC on.' : 'This takes a moment.')), el('progress', { max: 100, value: it.part ?? null, 'aria-label': it.doing }));
    const list = it.news.length, when = it.asked ? `Asked ${ago(it.asked, Date.now() / 1000)}.` : 'Not asked yet.';
    return [
      line({ label: it.restart ? 'Ready after a restart' : list ? (list === 1 ? 'One update' : `${list} updates`) : it.asked ? 'Everything is up to date' : 'Updates of the system', more: it.problem || (it.restart ? 'The new versions are used then.' : when) },
        el('div', { cls: 'chips' }, it.restart ? again() : '', el('button', { cls: 'act', 'data-key': 'check', onclick: () => does('check') }, 'Look now'), list ? el('button', { cls: 'act', 'data-key': 'install updates', onclick: () => does('install') }, 'Install') : '')),
      list ? el('div', { cls: 'line tall' }, el('div', { cls: 'found' }, it.news.map((n) => el('div', { cls: 'new' }, n.name, el('small', {}, n.old ? `${n.old} to ${n.new}` : n.new))))) : '',
      daily,
    ].filter(Boolean);
  },
  older: () => {
    const it = once('updates');
    if (!it) return line({ label: 'Looking' });
    if (!it.older.length) return line({ label: 'No copies yet', more: it.stick ? 'There are none on a stick.' : 'The first one is made before the first update. The three newest stay.' });
    return it.older.map(({ id, why }) => line({ label: day(id), more: id === it.runs ? 'This one runs now.' : `${why || 'A copy'}. Also in the menu at the start of the PC.` },
      id === it.runs || it.runs || it.doing ? '' : el('div', { cls: 'chips' },
        el('button', { cls: 'act', 'data-key': `back ${id}`, onclick: () => ask(`Go back to ${day(id)}?`, 'LwkOS restarts as it was then. Your files stay as they are now. If all is well you can keep it, and if not, the next restart brings you back here.', 'Restart into it', async () => {
          try { await invoke('update', { what: `back:${id}` }); await invoke('restart'); } catch (e) { say(e); }
        }) }, 'Go back'),
        el('button', { cls: 'act', 'data-key': `forget ${id}`, onclick: () => ask('Delete this copy?', `You cannot go back to ${day(id)} after that. The system of now stays as it is.`, 'Delete', () => learn('updates', 'update', { what: `forget:${id}` })) }, 'Delete'))));
  },
  backup: () => {
    const it = once('backups');
    if (!it) return line({ label: 'Looking' });
    const does = (what, id = '') => learn('backups', 'backup', { what, id });
    if (it.doing) return el('div', { cls: 'line tall' }, el('div', {}, el('b', {}, it.doing), el('p', {}, 'You can go on with what you do. Please leave the disk plugged in.')), el('progress', { max: 100, value: it.part ?? null, 'aria-label': it.doing }));
    const disks = it.disks.map((d) => line({ label: d.name, more: d.id === it.picked ? 'The copies go here.' : `${room(d.size)}. What is on it stays.` },
      d.id === it.picked ? '' : el('button', { cls: 'act', 'data-key': `use ${d.id}`, onclick: () => (it.picked ? ask(`Use ${d.name} from now on?`, 'The copies on the other disk stay there, and new ones go here.', 'Use it', () => does('use', d.id)) : does('use', d.id)) }, 'Use this one')));
    if (!it.picked) return disks.length ? disks : line({ label: 'Plug in a disk', more: 'Any stick or disk with enough room. What is on it stays.' });
    return [
      line({ label: it.last ? `Last copy ${ago(it.last, Date.now() / 1000)}` : 'No copy yet', more: it.problem || (it.here ? 'Only what changed is written, so most copies are quick.' : 'The disk is not plugged in.') },
        it.here ? el('button', { cls: 'act', 'data-key': 'copy now', onclick: () => does('now') }, 'Copy now') : ''),
      ...disks,
      line({ label: 'By itself, every', more: it.every ? 'When the disk is plugged in. If that has been too long ago, it reminds you.' : 'Only when you press Copy now.' }, choose('By itself, every', [[6, '6 hours'], [24, 'Day'], [168, 'Week'], [0, 'Never']], it.every, (v) => does('every', String(v)))),
    ];
  },
  versions: () => {
    const it = once('updates'), name = 'Keep one every';
    if (!it) return line({ label: 'Looking' });
    if (it.stick) return line({ label: name, more: 'Not on a stick. Once LwkOS is on a disk, it does this by itself.' });
    const does = (v) => learn('updates', 'update', { what: `every:${v}` });
    return line({ label: name, more: `${it.pictures ? `${it.pictures} are there. ` : ''}On this PC. Right click a file or folder in LwkExplorer and pick Older versions. All of the last day stay, then one a day for a week. What you delete takes its room until then.` },
      choose(name, [[1, 'Hour'], [6, '6 hours'], [24, 'Day'], [0, 'Never']], it.every, (v) => (v ? does(v) : ask('Without older versions?', 'Those that are there now are deleted. Your files stay.', 'Turn off', () => does(0)))));
  },
  copies: () => {
    const it = once('backups');
    if (!it) return line({ label: 'Looking' });
    const last = it.times.at(-1);
    return line({ label: 'Look into the copies', more: last ? `${it.times.length === 1 ? 'One copy' : `${it.times.length} copies`}, the newest of ${day(last.slice(0, 16).replace('T', '_').replace(':', '-'))}. Each is a folder. Copy out what you need.` : 'There are none yet.' },
      last && it.here && !it.doing ? el('button', { cls: 'act', 'data-key': 'open copies', onclick: () => learn('backups', 'backup', { what: 'open', id: '' }) }, 'Open') : '');
  },
  printers: () => {
    const it = once('printers');
    if (!it) return line({ label: 'Looking' });
    const does = (what, name) => learn('printers', 'print', { what, name });
    if (!it.list.length) return line({ label: 'None found', more: 'Turn the printer on. It has to be in the same network, or plugged in.' }, el('button', { cls: 'act', 'data-key': 'printers', onclick: () => learn('printers', 'printers') }, 'Look again'));
    return it.list.map((name) => line({ label: name.replaceAll('_', ' '), more: name === it.first ? 'Apps pick this one first.' : '' }, el('div', { cls: 'chips' },
      name === it.first ? '' : el('button', { cls: 'act', 'data-key': `first ${name}`, onclick: () => does('first', name) }, 'Pick first'),
      el('button', { cls: 'act', 'data-key': `test ${name}`, onclick: () => does('test', name) }, 'Test page'))));
  },
  drive: () => {
    const it = once('drive');
    if (!it) return line({ label: 'Looking' });
    const does = (what, more = {}) => learn('drive', 'use_drive', { what, ...more });
    const act = (word, go) => el('button', { cls: 'act', 'data-key': word, onclick: go }, word);
    const site = (word, id) => act(word, () => invoke('use_drive', { what: 'page', id }).catch(say));
    if (it.signing) return [
      line({ label: 'Waiting for your yes', more: 'Google asks in the browser. It says that it does not know this app: that is the key you made yourself. Pick "Advanced", and go on.' }, act('Stop', () => does('stop'))),
      it.link ? line({ label: 'The browser did not open?', more: it.link }) : '',
    ].filter(Boolean);
    if (it.known) {
      const many = it.way === 1 ? 'One file is' : `${it.way} files are`;
      return [
        line({ label: it.here ? 'Connected' : it.on ? 'Connecting' : 'Switched off', more: it.here ? `${it.way ? `${many} on the way to Google. ` : ''}${it.size ? `${room(it.free)} of ${room(it.size)} free. ` : ''}It is in LwkExplorer, on the left.` : it.on ? 'It comes by itself as soon as the internet is there.' : 'The folder is away. Nothing is sent or fetched.' },
          el('div', { cls: 'chips' }, it.here ? act('Open', () => invoke('use_drive', { what: 'show' }).catch(say)) : '', act(it.on ? 'Switch off' : 'Switch on', () => does(it.on ? 'off' : 'on')))),
        line({ label: 'Disconnect', more: 'This PC forgets the key and what it keeps of your files. In your Drive everything stays.' }, act('Disconnect', () => ask('Disconnect Google Drive?', 'To take the permission back as well, remove the app in your Google account afterwards. The page for it opens.', 'Disconnect', async () => { await does('forget'); if (!known.drive?.known) invoke('use_drive', { what: 'page', id: 'gone' }).catch(say); }))),
      ];
    }
    const field = (name, key) => { const i = el('input', { cls: 'word wide', type: 'text', placeholder: name, 'aria-label': name, 'data-key': key, spellcheck: 'false', autocomplete: 'off' }); return i; };
    const id = field('Client ID', 'drive id'), secret = field('Client secret', 'drive secret');
    return [
      it.problem ? line({ label: 'It did not work', more: it.problem }) : '',
      it.browser ? '' : line({ label: 'You need a browser first', more: 'Opera GX is in LwkStore.' }, act('Open LwkStore', () => invoke('open', { what: 'lwkstore' }).catch(say))),
      it.key ? line({ label: 'Your key is here', more: 'Only the yes of Google is missing.' }, el('div', { cls: 'chips' }, act('Sign in', () => does('sign')), act('Use another key', () => does('forget')))) : '',
      ...(it.key ? [] : [
        line({ label: 'Once, about ten minutes', more: 'Google wants a key for each app that asks for files. You make your own, for free, so it belongs to you and nobody else uses it. Be signed in to Google in the browser.' }),
        line({ label: '1. A project', more: 'Any name, like LwkOS. Press Create, and pick it at the top of the page afterwards.' }, site('Open page 1', 'project')),
        line({ label: '2. Switch the Drive on for it', more: 'Press Enable.' }, site('Open page 2', 'api')),
        line({ label: '3. Who may use it', more: 'Get started, a name, your own address, and "External". Then, under Audience, press "Publish app". Without that Google forgets you every week.' }, site('Open page 3', 'who')),
        line({ label: '4. The key', more: 'Pick "Desktop app" and press Create. It shows an ID and a secret: put both below.' }, site('Open page 4', 'key')),
        el('div', { cls: 'line tall' }, el('div', {}, el('b', {}, '5. Put them here')), id, secret,
          el('div', { cls: 'chips' }, act('Sign in with Google', () => does('key', { id: id.value, secret: secret.value })))),
      ]),
    ].filter(Boolean);
  },
  charge: () => {
    const it = once('power'), name = 'Charge up to';
    if (!it) return line({ label: 'Looking' });
    if (!it.battery) return [];
    if (it.most === null) return line({ label: name, more: 'This PC decides that by itself. Some have it in their setup, which opens with F2 at the start.' });
    return line({ label: name, more: 'A battery that is not always full stays good for longer. 80% is best when it is plugged in most of the day. Full is for a long day without a plug.' },
      choose(name, [[60, '60%'], [80, '80%'], [90, '90%'], [100, 'Full']], it.most, (to) => learn('power', 'charge', { to })));
  },
  slept: () => {
    const s = once('power')?.slept;
    if (!s) return [];
    const much = s.used !== null && s.used > 2 && s.used / (s.long / 3600) > 2;
    return line({ label: 'The last sleep', more: `${long(s.long)}, until ${ago(s.to, Date.now() / 1000)}.${s.used === null ? '' : ` It took ${s.used}% of the battery.`}${much ? ' That is a lot. Something kept it awake, often a mouse or another thing on USB.' : ''}` });
  },
  allowed: () => {
    const it = once('allowed');
    if (!it) return line({ label: 'Looking' });
    const NAMES = { internet: 'Internet', sound: 'Sound and microphone', devices: 'Camera and devices', files: 'Your files' };
    const does = (id, what, on) => learn('allowed', 'allow', { id, what, on });
    const open = it.open.length ? [line({ label: it.open.join(', '), more: 'Came straight from the makers and can do what you can do. Flatpak does not guard these, so there is nothing to switch off.' })] : [];
    if (!it.apps.length) return [line({ label: 'No apps yet', more: 'What you get from LwkStore shows up here, with what it may do.' }), ...open];
    return [...it.apps.map((app) => el('div', { cls: 'line tall' },
      el('div', {}, el('b', {}, app.name), el('p', {}, app.may.length ? told(app, NAMES) : 'Asks for nothing. It cannot go online, hear you or open your files by itself.')),
      app.may.length ? el('div', { cls: 'chips', role: 'group', 'aria-label': app.name }, app.may.map((m) => el('button', { cls: 'may', role: 'switch', 'aria-checked': String(m.on), 'data-key': `${app.id} ${m.what}`, onclick: () => does(app.id, m.what, !m.on) }, NAMES[m.what]))) : '')), ...open];
  },
  used: () => {
    const it = once('space');
    if (!it) return line({ label: 'Counting', more: 'With many files this takes a moment.' });
    const most = it.groups[0]?.[1] ?? 1, used = it.disk - it.free;
    return [
      el('div', { cls: 'line tall' }, el('div', {}, el('b', {}, `${room(it.free)} free`), el('p', {}, `of ${room(it.disk)}. What is not in the list below belongs to LwkOS itself.`)), el('progress', { max: it.disk || 1, value: used })),
      ...it.groups.map(([name, size]) => el('div', { cls: 'line' }, el('b', { cls: 'share' }, name), el('i', { cls: 'bar', style: `--part: ${Math.max(size / most, 0.01)}` }), el('span', { cls: 'side' }, room(size)))),
    ];
  },
  tidy: () => {
    const it = once('space');
    if (!it) return line({ label: 'Counting' });
    const does = (what, path = '') => learn('space', 'make_space', { what, path });
    const old = it.old.reduce((n, f) => n + f.size, 0);
    return [
      line({ label: 'Trash', more: it.trash ? `${room(it.trash)}. What is deleted here is gone for good.` : 'It is empty.' }, it.trash ? el('button', { cls: 'act', 'data-key': 'empty trash', onclick: () => ask('Empty the trash?', `${room(it.trash)} are deleted for good. Nobody can bring them back.`, 'Empty it', () => does('empty')) }, 'Empty') : ''),
      line({ label: 'Old installers in Downloads', more: it.old.length ? `${room(old)}: ${it.old.slice(0, 4).map((f) => f.name).join(', ')}${it.old.length > 4 ? ' and more' : ''}. Not touched for two weeks.` : 'There are none.' }, it.old.length ? el('button', { cls: 'act', 'data-key': 'old installers', onclick: () => ask('Put them in the trash?', `${it.old.map((f) => f.name).join(', ')}. What they installed stays.`, 'To the trash', () => does('old')) }, 'To the trash') : ''),
      line({ label: 'Small previews of pictures', more: it.thumbs > 1e6 ? `${room(it.thumbs)}. They are made again when they are needed.` : 'Almost nothing.' }, it.thumbs > 1e6 ? el('button', { cls: 'act', 'data-key': 'previews', onclick: () => does('thumbs') }, 'Delete') : ''),
    ];
  },
  large: () => {
    const it = once('space');
    if (!it) return line({ label: 'Counting' });
    if (!it.large.length) return line({ label: 'None', more: 'No file of yours is larger than 100 MB.' });
    const does = (what, path) => learn('space', 'make_space', { what, path });
    return it.large.map((f) => line({ label: f.name, more: `${room(f.size)} in ${f.folder}` }, el('div', { cls: 'chips' },
      el('button', { cls: 'act', 'data-key': `show ${f.path}`, onclick: () => invoke('make_space', { what: 'show', path: f.path }).catch(say) }, 'Show'),
      el('button', { cls: 'act', 'data-key': `trash ${f.path}`, onclick: () => ask('Put it in the trash?', `${f.name}, ${room(f.size)}. You can take it out again until the trash is emptied.`, 'To the trash', () => does('trash', f.path)) }, 'To the trash'))));
  },
  reset: (row) => line(row, el('button', { cls: 'act', 'data-key': 'reset', onclick: () => ask('Start over?', 'The look, all switches, the apps in the dock and the wallpaper go back to how they were on the first day. The pictures you added stay in their folder.', 'Start over', () => lwk('reset')) }, 'Start over')),
};

const again = () => el('button', { cls: 'act', 'data-key': 'restart', onclick: () => ask('Restart now?', 'Save what is open first.', 'Restart', () => invoke('restart').catch(say)) }, 'Restart');

// While something is installed, the page follows it.
setInterval(async () => {
  // Found through the search, it is asked for as well.
  const name = ['updates', 'backups', 'drive'].find((n) => (search.value ? known[n]?.doing || known[n]?.signing || (n === 'drive' && known[n]) : n === place));
  if (!name || !known[name] || !$('ask').hidden) return;
  const now = await invoke(name).catch(() => null);
  if (now && JSON.stringify(now) !== JSON.stringify(known[name])) { known[name] = now; draw(); }
}, 1200);

async function add(file) {
  if (!file) return;
  if (file.size > 80e6) return say('That one is larger than 80 MB. Put it into Pictures, Wallpapers yourself, and it shows up here.');
  const read = new FileReader();
  read.onload = async () => {
    try { desk = await invoke('wall', { name: file.name, data: read.result.split(',')[1] ?? '' }); } catch (e) { say(e); }
    draw();
  };
  read.readAsDataURL(file);
}

function ask(title, text, word, yes) {
  const close = () => { $('ask').hidden = true; $('ask').replaceChildren(); };
  $('ask').replaceChildren(el('div', { role: 'dialog', 'aria-label': title }, el('h2', {}, title), el('p', {}, text), el('footer', {}, el('button', { onclick: close }, 'Cancel'), el('button', { cls: 'yes', onclick: () => { close(); yes(); } }, word))));
  $('ask').hidden = false;
  $('ask').querySelector('button').focus();
}

// ---- Pages -------------------------------------------------------------------

const box = (list) => el('div', { cls: 'box' }, list.flatMap((row) => ROWS[row.kind](row)));

function draw() {
  if (!desk) return;
  const text = search.value.trim();
  // Where you were stays where it was.
  const down = page.scrollTop, here = document.activeElement?.dataset?.key, typed = document.activeElement?.type === 'text' ? document.activeElement.value : null;
  $('places').replaceChildren(...PLACES.map((p) => el('button', { cls: !text && p.id === place ? 'on' : '', 'aria-current': !text && p.id === place ? 'page' : null, onclick: () => go(p.id) }, icon(p.icon), el('span', {}, p.name))));
  if (text) {
    const found = Map.groupBy ? Map.groupBy(find(text, label), (r) => r.place) : find(text, label).reduce((m, r) => m.set(r.place, [...(m.get(r.place) ?? []), r]), new Map());
    page.replaceChildren(el('header', {}, el('h1', {}, found.size ? 'Found' : 'Nothing found')), ...[...found].flatMap(([p, list]) => [el('h2', {}, p.name), box(list)]));
  } else {
    const p = PLACES.find((x) => x.id === place);
    const top = p.id === 'about' ? el('div', { cls: 'moon' }, el('i', {}, moon()), el('div', {}, el('h1', {}, known.about?.system ?? 'LwkOS'), el('p', {}, 'Made by LwkMoon. Free and open source.'))) : el('header', {}, el('h1', {}, p.name), p.about ? el('p', {}, p.about) : '');
    page.replaceChildren(top, ...p.groups.flatMap(([name, list]) => [name ? el('h2', {}, name) : '', box(list)]).filter(Boolean));
  }
  page.scrollTop = down;
  if (!here) return;
  const again = [...page.querySelectorAll('[data-key]')].find((e) => e.dataset.key === here);
  again?.focus({ preventScroll: true });
  if (again && typed) { again.value = typed; again.dispatchEvent(new Event('input')); }
}

function go(id) {
  place = id;
  search.value = '';
  // Things that can be plugged in and out are asked for again.
  for (const name of ['pads', 'about', 'updates', 'backups', 'printers', 'space', 'allowed', 'drive', 'power']) delete known[name];
  draw();
  page.scrollTop = 0;
}

/** Opened for something, like `lwksettings night light`. */
async function called() {
  const word = await invoke('word');
  if (PLACES.some((p) => p.id === word)) return go(word);
  if (word) { search.value = word; draw(); }
}

search.addEventListener('input', () => { draw(); page.scrollTop = 0; });
document.addEventListener('keydown', (e) => {
  if (e.key === 'Escape' && !$('ask').hidden) return $('ask').querySelector('button').click();
  if (e.key === 'Escape' && document.activeElement === search && search.value) { search.value = ''; return draw(); }
  if ((e.key === 'f' && e.ctrlKey) || (e.key === '/' && document.activeElement?.type !== 'text')) { e.preventDefault(); search.focus(); search.select(); }
});
// Something may have been changed in the menu bar meanwhile.
addEventListener('focus', async () => {
  if (!desk || document.activeElement?.type === 'text') return;
  const now = await invoke('desk').catch(() => null);
  if (now && JSON.stringify(now) !== JSON.stringify(desk)) { desk = now; draw(); }
});
globalThis.lwk.called = called;

try { desk = await invoke('desk'); } catch (e) { page.replaceChildren(el('div', { cls: 'none' }, el('h2', {}, 'The desktop does not answer'), el('p', {}, String(e)))); }
draw();
called();
