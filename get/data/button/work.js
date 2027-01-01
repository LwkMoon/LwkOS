// Hands downloads over to LwkGet on this PC. Nothing goes anywhere else.
const api = globalThis.browser ?? chrome;
const DOOR = 'http://127.0.0.1:47113';
const SET = { on: true, least: 1, skip: 'html htm php', key: '' };
const settings = () => api.storage.local.get(SET);

async function knock(way, body) {
  const { key } = await settings();
  const back = await fetch(DOOR + way, { method: 'POST', headers: { 'content-type': 'application/json', 'x-lwkget': key }, body: JSON.stringify(body) });
  const said = await back.json();
  if (!back.ok) throw new Error(said.bad);
  return said.good;
}

// What the site would get from this browser too, so that it gives the same file.
async function add(urls, page, more = {}) {
  const all = { urls, referer: /^https?:/.test(page ?? '') ? page : '', 'user-agent': navigator.userAgent, ...more };
  // Every site only gets its own cookies, and never those of another one.
  if (urls.length === 1 && more.kind !== 'media') {
    const jar = await api.cookies.getAll({ url: urls[0] }).catch(() => []);
    all.cookie = jar.map((c) => `${c.name}=${c.value}`).join('; ');
  }
  return knock('/add', all);
}

// Hold Shift, and the browser does it itself.
let shift = 0;
// Ours, so that it does not come back.
const ours = new Set();

async function caught(item) {
  const s = await settings();
  const url = item.finalUrl || item.url;
  if (!s.on || !s.key || Date.now() - shift < 4000 || !/^(https?|ftp):/.test(url) || ours.has(item.id)) return false;
  const name = (item.filename || new URL(url).pathname).toLowerCase();
  if (s.skip.split(/[\s,]+/).some((e) => e && name.endsWith(`.${e}`))) return false;
  const size = item.fileSize > 0 ? item.fileSize : item.totalBytes;
  if (size > 0 && size < s.least * 1e6) return false;
  ours.add(item.id);
  // First ask, then stop it here: if nobody is there, the browser goes on as always.
  await knock('/hello', {});
  await api.downloads.cancel(item.id).catch(() => {});
  api.downloads.erase({ id: item.id }).catch(() => {});
  try {
    await add([url], item.referrer, { kind: 'file' });
  } catch {
    api.downloads.download({ url }).then((id) => ours.add(id));
  }
  return true;
}
api.downloads.onCreated.addListener((item) => { if (item.state === 'in_progress') caught(item).catch(() => {}); });

const MENU = [
  ['link', 'Download with LwkGet', ['link']], ['sound', 'Only the sound, with LwkGet', ['link', 'page', 'video']], ['thing', 'Save this with LwkGet', ['image', 'video', 'audio']],
  ['video', 'Get the video of this page', ['page', 'video']], ['all', 'Everything on this page', ['page']],
];
api.runtime.onInstalled.addListener(() => {
  api.contextMenus.removeAll(() => MENU.forEach(([id, title, contexts]) => api.contextMenus.create({ id, title, contexts })));
});
api.contextMenus.onClicked.addListener((info, tab) => menu(info, tab).catch((e) => tell(tab?.id, e)));
async function menu(info, tab) {
  const src = /^https?:/.test(info.srcUrl ?? '') ? info.srcUrl : null;
  if (info.menuItemId === 'link') await knock('/look', { url: info.linkUrl });
  else if (info.menuItemId === 'sound') await add([info.linkUrl ?? tab.url], tab.url, { kind: 'media', audio: true });
  else if (info.menuItemId === 'thing') await (src ? add([src], tab.url, { kind: 'file' }) : knock('/look', { url: tab.url }));
  else await knock('/look', { url: tab.url });
  tell(tab?.id);
}
function tell(tab, e) {
  const text = !e ? '✓' : '!';
  api.action.setBadgeBackgroundColor({ color: '#e9a23d' });
  api.action.setBadgeText({ text });
  setTimeout(() => api.action.setBadgeText({ text: '' }), 2500);
}

api.runtime.onMessage.addListener((m, from, answer) => {
  if (m.shift) { shift = Date.now(); return false; }
  const todo = {
    look: () => knock('/look', { url: m.url }),
    hello: () => knock('/hello', {}),
    pair: async () => {
      const r = await fetch(`${DOOR}/pair`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ word: m.word, name: m.name }) });
      const said = await r.json();
      if (!r.ok) throw new Error(said.bad);
      if (said.good.key) await api.storage.local.set({ key: said.good.key });
      return !!said.good.key;
    },
  }[m.ask];
  if (!todo) return false;
  todo().then((good) => answer({ good }), (e) => answer({ bad: String(e.message ?? e) }));
  return true;
});
