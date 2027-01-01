// Cards that ask for something, and the menu.
import { invoke } from './host.js';
import { $, ask as tell, change, desk, el, empty, ico, open, paper, papers, quiet, save, say, shut } from './main.js';
import { named, pages, thin } from './say.js';
import { sign } from './signs.js';

/// Shows a card. `make` gives what is on it, and gets the way to close it with an answer.
export function card(make, wide = false) {
  return new Promise((well) => {
    const before = document.activeElement;
    const end = (v) => { $('cards').hidden = true; $('cards').replaceChildren(); window.removeEventListener('keydown', key, true); before?.focus?.(); well(v); };
    const key = (e) => { if (e.key === 'Escape') { e.stopPropagation(); end(null); } else if (e.key === 'Enter' && !c.contains(document.activeElement)) { e.preventDefault(); c.querySelector('.ends .gold')?.click(); } };
    const c = el('form', { className: wide ? 'card wide' : 'card', onsubmit: (e) => { e.preventDefault(); c.querySelector('.ends .gold')?.click(); } });
    c.setAttribute('role', 'dialog');
    c.append(...make(end).filter(Boolean));
    window.addEventListener('keydown', key, true);
    $('cards').onpointerdown = (e) => { if (e.target === $('cards') && !c.dataset.keep) end(null); };
    $('cards').replaceChildren(c);
    $('cards').hidden = false;
    (c.querySelector('input:not([hidden]), select, textarea') ?? c.querySelector('.gold'))?.focus();
  });
}
const ends = (end, yes, way, others = []) => el('div', { className: 'ends' }, ...others, el('button', { type: 'button', className: 'quiet', textContent: 'Cancel', onclick: () => end(null) }), el('button', { type: 'button', className: 'gold', textContent: yes, onclick: way }));
const head = (title, text) => [el('h2', { textContent: title }), text && el('p', { textContent: text })];
const input = (label, props = {}) => { const i = el('input', { type: 'text', ...props }); return [el('label', {}, label, i), i]; };
const which = () => input('Pages', { placeholder: 'All of them, or 1-3,7' });
/// The pages somebody wrote, or null if that was nonsense.
function read(i) {
  const all = pages(i.value, paper.pages.length);
  if (!all) say('Write the pages like 1-3,7.');
  return all;
}

/// "yes", "no" or null.
export const ask = ({ title, text, yes, no }) => card((end) => [...head(title, text), ends(end, yes, () => end('yes'), no ? [el('button', { type: 'button', className: 'quiet', textContent: no, onclick: () => end('no') })] : [])]);

export async function openLocked(file, wrong) {
  const password = await card((end) => {
    const [l, i] = input('Password', { type: 'password' });
    return [...head('It is locked', `${file.split('/').pop()} only opens with its password.`), l, wrong && el('p', { className: 'bad', textContent: 'That was not it.' }), ends(end, 'Open', () => i.value && end(i.value))];
  });
  if (password) return open(file, password);
}

export async function lockCard() {
  const password = await card((end) => {
    const [l, a] = input('Password', { type: 'password' }), [m, b] = input('Once more', { type: 'password' });
    const bad = el('p', { className: 'bad' });
    const go = () => { if (!a.value) bad.textContent = 'It needs one.'; else if (a.value !== b.value) bad.textContent = 'They are not the same.'; else end(a.value); };
    return [...head(paper.lock ? 'Another password' : 'Lock it with a password', 'Nobody opens it without that, also not you. Nobody can bring it back either, so keep it in LwkVault.'), l, m, bad, ends(end, 'Lock it', go)];
  });
  if (password) await lock(password, 'It is locked as soon as you save it.');
}
async function lock(password, word) {
  await desk('lock', { password });
  Object.assign(paper, { lock: !!password, dirty: true });
  const { drawTop } = await import('./main.js');
  drawTop();
  say(word);
}

export async function leaving() {
  for (const p of [...papers].filter((p) => p.dirty)) if (!(await shut(p))) return;
  invoke('leave');
}

export async function printCard() {
  const all = await tell('printers');
  if (!all.length) return say('There is no printer here yet. Plug one in, or look for it in the settings.');
  const how = await card((end) => {
    const to = el('select', {}, ...all.map((p) => el('option', { value: p, textContent: p.replaceAll('_', ' ') })));
    const [l, some] = which(), [m, copies] = input('Copies', { type: 'number', min: 1, max: 99, value: 1 });
    const both = el('input', { type: 'checkbox' });
    return [...head('Print it'), el('label', {}, 'Printer', to), el('div', { className: 'row' }, l, m), el('label', { className: 'flat' }, both, 'On both sides'),
      ends(end, 'Print', () => { const p = read(some); if (p) end({ printer: to.value, copies: +copies.value || 1, both: both.checked, pages: some.value.trim() ? p.map((n) => n + 1).join(',') : '' }); })];
  });
  if (how) { await tell('print', { id: paper.id, ...how }); say('The printer has it.'); }
}

export async function waterCard() {
  const how = await card((end) => {
    const [l, text] = input('Words', { value: 'DRAFT' }), [m, some] = which();
    const color = el('input', { type: 'color', value: '#8a8a8a' }), strong = el('input', { type: 'range', min: 5, max: 90, value: 22 }), flat = el('input', { type: 'checkbox', checked: true });
    return [...head('Large words across the page'), l, m, el('div', { className: 'row' }, el('label', {}, 'How strong', strong), el('label', {}, 'Color', color)), el('label', { className: 'flat' }, flat, 'Slanted'),
      ends(end, 'Put it on', () => { const which = read(some); if (which && text.value.trim()) end({ which, text: text.value, color: color.value, opacity: strong.value / 100, slanted: flat.checked }); })];
  });
  if (how) await change('water', how, 'Writes on the pages');
}

export async function numbersCard() {
  const how = await card((end) => {
    const form = el('select', {}, ...[['{n} / {all}', '1 / 12'], ['{n}', '1'], ['Page {n} of {all}', 'Page 1 of 12'], ['{file}, {n}', 'Name, 1']].map(([value, textContent]) => el('option', { value, textContent })));
    const place = el('select', {}, ...[['bottom', 'Bottom, middle'], ['bottom right', 'Bottom right'], ['bottom left', 'Bottom left'], ['top', 'Top, middle'], ['top right', 'Top right'], ['top left', 'Top left']].map(([value, textContent]) => el('option', { value, textContent })));
    const [m, some] = which();
    return [...head('Number the pages'), el('div', { className: 'row' }, el('label', {}, 'Like', form), el('label', {}, 'Where', place)), m, ends(end, 'Number them', () => { const which = read(some); if (which) end({ which, form: form.value, place: place.value }); })];
  });
  if (how) await change('numbers', how, 'Numbers the pages');
}

/// The words of a note. Null is cancel, and nothing takes it away.
export const noteCard = (old = '') => card((end) => {
  const t = el('textarea', { value: old, rows: 5, placeholder: 'What should it say?' });
  return [...head('Note'), t, ends(end, 'Done', () => end(t.value.trim()), old ? [el('button', { type: 'button', className: 'quiet', textContent: 'Take it off', onclick: () => end('') })] : [])];
});

export const readCard = (text) => card((end) => {
  const t = el('textarea', { value: text, rows: 9 });
  return [...head('What it says there'), t, ends(end, 'Copy', async () => { await tell('copy', { text: t.value }); say('Copied.'); end(true); })];
}, true);

// ---- Signing ---------------------------------------------------------------------------
/// A signature of yours as a picture, or null.
export const signCard = async () => {
  const mine = await tell('signs');
  if (!mine.length) return makeSign();
  const said = await card((end) => {
    const list = el('div', { className: 'signs' });
    const draw = (all) => list.replaceChildren(...all.map((s) => el('div', {}, el('button', { type: 'button', className: 'one', onclick: () => end(s.data) }, el('img', { src: s.data, alt: 'Your signature' })),
      el('button', { type: 'button', className: 'x', title: 'Forget it', onclick: async () => { const left = await tell('unsign', { name: s.name }); left.length ? draw(left) : end('new'); } }, sign('cross')))));
    draw(mine);
    return [...head('Which signature?', 'They are only kept on this computer.'), list, el('div', { className: 'ends' }, el('button', { type: 'button', className: 'quiet', textContent: 'Cancel', onclick: () => end(null) }), el('button', { type: 'button', className: 'gold', textContent: 'New one', onclick: () => end('new') }))];
  }, true);
  return said === 'new' ? makeSign() : said;
};

function makeSign() {
  return card((end) => {
    const pad = el('canvas', { className: 'pad', width: 1040, height: 380 }), c = pad.getContext('2d');
    const words = el('input', { type: 'text', placeholder: 'Your name', hidden: true });
    const inks = ['#14110d', '#1d3fa8'], dots = el('div', { className: 'ways' });
    let way = 'draw', ink = inks[0], strokes = [];
    const paint = () => {
      // What you drew must not be gone because you clicked beside it.
      const on = pad.closest('form');
      if (on) on.dataset.keep = strokes.length || words.value ? 1 : '';
      c.clearRect(0, 0, pad.width, pad.height);
      c.strokeStyle = c.fillStyle = ink;
      c.lineCap = c.lineJoin = 'round';
      if (way === 'type') {
        let size = 150;
        do { c.font = `${size}px "Dancing Script", "Z003", cursive`; size -= 6; } while (c.measureText(words.value).width > pad.width - 90 && size > 30);
        c.textAlign = 'center';
        c.textBaseline = 'middle';
        c.fillText(words.value, pad.width / 2, pad.height / 2);
        return;
      }
      for (const s of strokes) {
        // A pen is thinner where it is fast.
        for (let i = 1; i < s.length; i++) {
          const fast = Math.hypot(s[i][0] - s[i - 1][0], s[i][1] - s[i - 1][1]);
          s[i][2] ??= (s[i - 1][2] ?? 6) * 0.72 + Math.max(2.6, 8.5 - fast * 0.16) * 0.28;
          c.lineWidth = s[i][2];
          c.beginPath();
          c.moveTo(s[i - 1][0], s[i - 1][1]);
          c.lineTo(s[i][0], s[i][1]);
          c.stroke();
        }
        if (s.length === 1) { c.beginPath(); c.arc(s[0][0], s[0][1], 4, 0, 7); c.fill(); }
      }
    };
    const spot = (e) => { const r = pad.getBoundingClientRect(); return [((e.clientX - r.left) * pad.width) / r.width, ((e.clientY - r.top) * pad.height) / r.height]; };
    pad.onpointerdown = (e) => { if (way !== 'draw') return; pad.setPointerCapture(e.pointerId); strokes.push([spot(e)]); paint(); };
    pad.onpointermove = (e) => { if (way === 'draw' && e.buttons && strokes.length) { for (const q of e.getCoalescedEvents?.() ?? [e]) strokes.at(-1).push(spot(q)); paint(); } };
    words.oninput = paint;
    const ways = el('div', { className: 'ways' });
    const drawWays = () => {
      ways.replaceChildren(...[['draw', 'Draw it'], ['type', 'Type it']].map(([id, textContent]) => el('button', { type: 'button', textContent, className: id === way ? 'on' : '', onclick: () => { way = id; words.hidden = way !== 'type'; drawWays(); paint(); if (way === 'type') words.focus(); } })),
        el('button', { type: 'button', textContent: 'Take a picture of it', onclick: async () => { const f = await tell('pick', { pictures: true }); if (f.length) end({ file: f[0] }); } }));
      dots.replaceChildren(...inks.map((v) => { const d = el('button', { type: 'button', className: v === ink ? 'pen on' : 'pen', title: v === inks[0] ? 'Black' : 'Blue', onclick: () => { ink = v; drawWays(); paint(); } }); d.style.backgroundColor = v; return d; }),
        el('button', { type: 'button', textContent: 'Again', onclick: () => { strokes = []; words.value = ''; paint(); } }));
    };
    drawWays();
    const done = async () => {
      const out = trimmed(pad);
      if (!out) return say('There is nothing on it yet.');
      await tell('sign', { data: out });
      end(out);
    };
    return [...head('Your signature', 'Draw it with the trackpad, or type your name. It is only kept on this computer.'), ways, pad, words, dots, ends(end, 'Use it', done)];
  }, true).then((v) => (v?.file ? v.file : v));
}

/// Without the empty edges, so that it lands where it is put.
function trimmed(pad) {
  const { width: w, height: h } = pad, d = pad.getContext('2d').getImageData(0, 0, w, h).data;
  let x0 = w, y0 = h, x1 = 0, y1 = 0;
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) if (d[(y * w + x) * 4 + 3] > 8) { x0 = Math.min(x0, x); x1 = Math.max(x1, x); y0 = Math.min(y0, y); y1 = Math.max(y1, y); }
  if (x1 <= x0) return null;
  const out = el('canvas', { width: x1 - x0 + 9, height: y1 - y0 + 9 });
  out.getContext('2d').drawImage(pad, 4 - x0, 4 - y0);
  return out.toDataURL('image/png');
}

// ---- The menu --------------------------------------------------------------------------
export function more() {
  if (!$('menu').hidden) { $('menu').hidden = true; return; }
  const p = paper, every = p.pages.map((_, n) => n);
  const row = (name, text, way, key = '') => el('button', { onclick: () => { $('menu').hidden = true; quiet(Promise.resolve(way())); } }, sign(name), text, key && el('small', { textContent: key }));
  const become = async () => { if (p.dirty || !p.file) { const y = await ask({ title: 'Save it first?', text: 'What you changed is not in the file yet.', yes: 'Save' }); if (!y || !(await save())) return; } tell('become', { file: p.file }); };
  const lwk = async () => {
    if (p.dirty || !p.file) { const y = await ask({ title: 'Save it first?', text: 'He reads the file, and what you changed is not in it yet.', yes: 'Save' }); if (!y || !(await save())) return; }
    await tell('lwk', { file: p.file });
    say('Lwk reads it. Ask him anything about it.');
  };
  const clean = async () => {
    if (await ask({ title: 'Take out what nobody sees?', text: 'Your name, the program it was made with, dates, attached files and scripts go. What you see stays.', yes: 'Take it out' })) { await change('clean', {}, 'Cleans it'); say('Done. Save it to keep it that way.'); }
  };
  $('menu').replaceChildren(row('out', 'Save as', () => save(p, true), 'Ctrl Shift S'), p.file && row('open', 'Show in its folder', () => tell('folder', { file: p.file })), row('blank', 'New empty page', empty), el('hr'),
    row('moon', 'Ask Lwk about it', lwk), row('turn', 'Turn into something else', become), row('scan', 'Read scanned pages', async () => { await change('read', { which: every }, 'Reads the pages'); say('Its words can be found and copied now.'); }),
    row('water', 'Large words across', waterCard), row('numbers', 'Number the pages', numbersCard), el('hr'),
    row('sign', p.lock ? 'Another password' : 'Lock with a password', lockCard), ...(p.lock ? [row('cross', 'Take the password off', () => lock('', 'The password goes as soon as you save it.'))] : []),
    row('black', 'Take out what nobody sees', clean), row('join', 'Make marks part of the page', () => change('bake', {}, 'Joins them')));
  const r = $('more').getBoundingClientRect();
  $('menu').style.cssText = `right:${innerWidth - r.right}px;top:${r.bottom + 6}px`;
  $('menu').hidden = false;
  setTimeout(() => window.addEventListener('pointerdown', (e) => { if (!$('menu').contains(e.target) && !$('more').contains(e.target)) $('menu').hidden = true; }, { once: true }));
}

/// The pages that are picked as a file of their own.
export async function extract(which) {
  const to = await tell('where', { name: named(paper.name, which.length === 1 ? ` page ${which[0] + 1}` : ' pages'), folder: paper.file.replace(/\/[^/]*$/, '') });
  if (to) { await desk('extract', { which, to: /\.pdf$/i.test(to) ? to : `${to}.pdf` }); say('They are in a file of their own.'); }
}
export { ico, thin };
