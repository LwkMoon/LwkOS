// The page of one app.
import { invoke } from './host.js';
import { act, checked, doer, drawn, el, goBack, icon, state } from './main.js';
import { bytes, GOOD, size } from './lists.js';
import { reach } from './reach.js';

const LINKS = { homepage: 'Website', bugtracker: 'Report a problem', help: 'Help', donation: 'Support them', 'vcs-browser': 'Its code' };
const free = (license) => license && !/proprietary|LicenseRef/i.test(license);

export async function showApp(id, fill) {
  const a = await invoke('app', { id });
  const facts = el('dl'), fact = (name, value) => { if (value) facts.append(el('dt', {}, name), el('dd', { title: value }, value)); };
  const may = el('ul', { className: 'may' }, el('li', {}, 'Looking...'));
  const remove = el('button', { className: 'plain', onclick: () => act('remove', id, a.name) }, 'Remove'), going = el('p', { className: 'going' });
  const shots = a.shots.length ? el('div', { className: 'shots' }, a.shots.map((src) => el('img', { src, alt: '', loading: 'lazy', onerror: (e) => e.target.remove(), onclick: () => enlarge(src) }))) : null;
  // Points that follow each other belong into one list.
  const about = el('div', { className: 'about' });
  for (const [point, text] of a.about) {
    if (!point) about.append(el('p', {}, text));
    else { if (about.lastElementChild?.tagName !== 'UL') about.append(el('ul')); about.lastElementChild.append(el('li', {}, text)); }
  }
  const links = a.links.filter(([kind]) => LINKS[kind]).map(([kind, url]) => el('button', { className: 'link', title: url, onclick: () => invoke('link', { url }) }, LINKS[kind]));
  const refresh = () => {
    if (!facts.isConnected && going.dataset.seen) return void document.removeEventListener('jobs', refresh);
    going.dataset.seen = '1';
    const job = state.jobs.get(id);
    remove.hidden = !state.has.has(id) || ['waits', 'runs'].includes(job?.state);
    going.textContent = job?.state === 'runs' && job.what !== 'remove' ? [job.speed, job.left && !/^[0:]+$/.test(job.left) && `${job.left} left`].filter(Boolean).join(', ') : job?.state === 'failed' ? job.why : '';
  };
  fact('Version', a.version && `${a.version}${a.updated ? `, ${new Date(a.updated * 1000).toLocaleDateString('en', { day: 'numeric', month: 'short', year: 'numeric' })}` : ''}`);
  fact('Kind', free(a.license) ? 'Open source' : 'Not open source');
  fill(
    el('button', { className: 'back', onclick: goBack }, drawn('M14 6l-6 6 6 6'), 'Back'),
    el('div', { className: 'top' }, icon(id, a.name), el('div', {}, el('h1', {}, a.name), el('p', {}, a.maker || id, a.checked ? checked() : null), el('p', { className: 'sum' }, a.summary)),
      el('div', { className: 'does' }, doer(id, a.name), remove, going)),
    shots ?? (GOOD[id] ? el('div', { className: 'good' }, GOOD[id].map(([name, words]) => el('div', {}, el('b', {}, name), el('p', {}, words)))) : null),
    el('div', { className: 'two' }, about, el('div', {}, facts, el('h3', {}, 'What it may do'), may, links.length ? el('div', { className: 'links' }, links) : null)));
  refresh();
  document.addEventListener('jobs', refresh);
  document.addEventListener('changed', refresh);
  invoke('cost', { id }).then((c) => {
    fact('Download', c.load);
    fact('On the disk', c.disk);
    fact('Room left', size(c.room));
    if (c.room != null && !state.has.has(id) && (bytes(c.disk) ?? 0) * 1.6 > c.room) facts.after(el('p', { className: 'warn' }, 'There may not be enough room for this.'));
    may.replaceChildren(...reach(c.reach).map((r) => el('li', { className: r.wide ? 'wide' : '' }, r.text)));
  }).catch((e) => may.replaceChildren(el('li', {}, String(e))));
}

function enlarge(src) {
  const box = document.querySelector('#ask'), end = () => { box.hidden = true; box.replaceChildren(); removeEventListener('keydown', key, true); };
  const key = (e) => { if (e.key === 'Escape') { e.stopPropagation(); end(); } };
  addEventListener('keydown', key, true);
  box.replaceChildren(el('img', { src, alt: '', className: 'large', onclick: end }));
  box.onclick = (e) => { if (e.target === box) { box.onclick = null; end(); } };
  box.hidden = false;
}
