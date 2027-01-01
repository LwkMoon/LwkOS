// What opens by itself after you log in, each with a switch.
import { invoke } from './host.js';

export function createStarts({ list, el, pic, words }) {
  const box = list.querySelector('#start');
  let on = false, asked = '';

  async function load() {
    const { starts, more } = await invoke('starts'), find = words().toLowerCase().trim();
    asked = words();
    const row = (s, state) => {
      const b = el('button', { className: `switch${state ? ' on' : ''}`, role: 'switch', title: state ? 'Starts by itself' : 'Does not start by itself', onclick: async () => { b.classList.toggle('on'); await invoke('start', { id: s.id, on: !state }).catch(console.error); load(); } });
      b.setAttribute('aria-checked', state);
      b.setAttribute('aria-label', s.name);
      return el('div', { className: 'row' }, el('div', { className: 'who' }, pic({ name: s.name, id: s.app, icon: !!s.app }), el('span', { textContent: s.name, title: s.command ?? '' })), b);
    };
    const fits = (s) => s.name.toLowerCase().includes(find), mine = starts.filter(fits), others = more.filter(fits);
    box.replaceChildren(
      el('div', { className: 'title', textContent: 'Opens after you log in' }),
      ...(mine.length ? mine.map((s) => row(s, s.on)) : [el('p', { textContent: find ? 'Nothing here is called that.' : 'Nothing yet. So LwkOS is ready as fast as it can be.' })]),
      ...(others.length ? [el('div', { className: 'title', textContent: 'Could open too' }), ...others.map((s) => row(s, false))] : []));
  }

  return {
    /** Shows itself instead of the list. */
    show(yes) {
      list.classList.toggle('starts', yes);
      box.hidden = !yes;
      if (yes) document.querySelector('#none').hidden = true;
      if (yes && (!on || asked !== words())) load().catch(console.error);
      on = yes;
      return yes;
    },
  };
}
