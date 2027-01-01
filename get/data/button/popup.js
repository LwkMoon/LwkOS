const api = globalThis.browser ?? chrome;
const box = document.getElementById('box');
const ask = (m) => api.runtime.sendMessage(m).then((r) => { if (r?.bad) throw new Error(r.bad); return r?.good; });
const make = (tag, props, ...kids) => { const e = Object.assign(document.createElement(tag), props); e.append(...kids); return e; };

async function pair() {
  const word = [...crypto.getRandomValues(new Uint8Array(16))].map((b) => b.toString(16).padStart(2, '0')).join('');
  const name = /OPR|Opera/.test(navigator.userAgent) ? 'Opera' : /Firefox/.test(navigator.userAgent) ? 'Firefox' : /Edg/.test(navigator.userAgent) ? 'Edge' : 'Your browser';
  box.replaceChildren(make('p', { textContent: 'Now click Yes in the window of LwkGet.' }));
  for (let i = 0; i < 90; i++) {
    try { if (await ask({ ask: 'pair', word, name })) return draw(); } catch (e) { box.replaceChildren(make('p', { textContent: e.message === 'Failed to fetch' ? 'LwkGet does not answer. Turn on "Button in the browser" in its settings.' : e.message })); return; }
    await new Promise((r) => setTimeout(r, 1000));
  }
}

async function draw() {
  const s = await api.storage.local.get({ on: true, least: 1, skip: 'html htm php', key: '' });
  const there = s.key && await ask({ ask: 'hello' }).catch(() => false);
  if (!there) {
    return box.replaceChildren(make('p', { textContent: s.key ? 'LwkGet does not know this browser any more, or it is off.' : 'Connect this browser with LwkGet on this PC.' }), make('button', { className: 'gold', textContent: 'Connect', onclick: pair }));
  }
  const keep = (k, v) => api.storage.local.set({ [k]: v });
  const [tab] = await api.tabs.query({ active: true, currentWindow: true });
  box.replaceChildren(
    make('button', { className: 'gold', textContent: 'What is on this page?', onclick: () => ask({ ask: 'look', url: tab.url }).then(() => close()) }),
    make('label', {}, 'Downloads go to LwkGet', make('input', { type: 'checkbox', checked: s.on, onchange: (e) => keep('on', e.target.checked) })),
    make('label', {}, 'Only from this many MB', make('input', { type: 'number', min: 0, value: s.least, onchange: (e) => keep('least', Number(e.target.value) || 0) })),
    make('label', {}, 'Never these kinds', make('input', { type: 'text', value: s.skip, onchange: (e) => keep('skip', e.target.value.toLowerCase()) })),
    make('p', { textContent: 'Hold Shift while you click, and the browser does it itself.' }));
}
draw();
