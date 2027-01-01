// Numbers and lists, without anything on the screen, so they can be tested.

const UNITS = ['B', 'KB', 'MB', 'GB', 'TB'];
export function bytes(n, short = false) {
  let i = 0;
  while (n >= 1000 && i < UNITS.length - 1) { n /= 1024; i++; }
  const digits = i < 2 || n >= 100 ? 0 : n >= 10 || short ? 1 : 2;
  return `${n.toFixed(digits)} ${UNITS[i]}`;
}
export const rate = (n) => (n < 1024 ? '0 KB/s' : `${bytes(n, true)}/s`);
export const percent = (n) => (n > 0 && n < 0.1 ? '0.1%' : `${n >= 10 ? Math.round(n) : n.toFixed(1)}%`);

/** How long something took, in the two largest parts. */
export function long(seconds) {
  const s = Math.max(0, Math.round(seconds)), d = Math.floor(s / 86400), h = Math.floor(s / 3600) % 24, m = Math.floor(s / 60) % 60;
  if (d) return `${d} d ${h} h`;
  if (h) return `${h} h ${m} min`;
  if (m) return `${m} min ${s % 60} s`;
  return `${s} s`;
}

export const COLUMNS = ['name', 'cpu', 'memory', 'disk'];
const SUMMED = ['cpu', 'memory', 'disk', 'time', 'threads'];

/** One row for each app, with its helpers folded under it. */
export function group({ tasks, groups }) {
  const all = new Map();
  for (const t of tasks) {
    const g = groups[t.root] ?? { name: t.name, kind: t.mine ? 'mine' : 'system' };
    // Two windows of a terminal are two programs, but one app.
    const key = g.id ? `app:${g.id}` : `${g.kind}:${g.name}`;
    if (!all.has(key)) all.set(key, { key, name: g.name, id: g.id ?? null, icon: !!g.icon, kind: g.kind, why: g.why ?? '', parts: [], heads: [], cpu: 0, memory: 0, disk: 0, time: 0, threads: 0 });
    const row = all.get(key);
    row.parts.push(t);
    if (t.pid === t.root) row.heads.push(t);
    for (const c of SUMMED) row[c] += t[c];
  }
  return [...all.values()].map((r) => ({ ...r, state: stateOf(r.parts), mine: r.parts.some((p) => p.mine), parts: r.parts.sort((a, b) => b.memory - a.memory) }));
}

/** Paused only counts when all of it is. */
export const stateOf = (parts) => (parts.length && parts.every((p) => p.state === 'T') ? 'paused' : parts.some((p) => p.state === 'D' && p.cpu === 0) && parts.length === 1 ? 'waiting for the disk' : parts.every((p) => p.state === 'Z') ? 'ended' : '');

export function sort(rows, by, down) {
  const way = down ? -1 : 1;
  return [...rows].sort((a, b) => (by === 'name' ? way * a.name.localeCompare(b.name, undefined, { sensitivity: 'base' }) : way * (a[by] - b[by])) || a.name.localeCompare(b.name) || (a.pid ?? 0) - (b.pid ?? 0));
}

/** The one who started another stands above it. */
export function tree(tasks, by, down) {
  const kids = new Map(), here = new Set(tasks.map((t) => t.pid));
  for (const t of tasks) { const p = here.has(t.parent) && t.parent !== t.pid ? t.parent : 0; if (!kids.has(p)) kids.set(p, []); kids.get(p).push(t); }
  const out = [], seen = new Set();
  const walk = (p, deep) => { for (const t of sort(kids.get(p) ?? [], by, down)) if (!seen.has(t.pid)) { seen.add(t.pid); out.push({ ...t, deep }); walk(t.pid, deep + 1); } };
  walk(0, 0);
  // Whatever goes in a circle still has to be seen.
  for (const t of tasks) if (!seen.has(t.pid)) out.push({ ...t, deep: 0 });
  return out;
}

export function find(rows, words) {
  const all = words.toLowerCase().trim().split(/\s+/).filter(Boolean);
  if (!all.length) return rows;
  return rows.filter((r) => { const text = `${r.name} ${r.id ?? ''} ${r.pid ?? ''} ${(r.parts ?? []).map((p) => `${p.name} ${p.pid}`).join(' ')}`.toLowerCase(); return all.every((w) => text.includes(w)); });
}

/** How it goes, in two sentences. What needs somebody comes first. `cpu` is the work of the last seconds, `was` who worked the most before. */
export function mood(look, rows, cpu, was = null) {
  const apps = rows.filter((r) => r.kind === 'app'), most = (list, by) => list.reduce((a, b) => (b[by] > (a?.[by] ?? 0) ? b : a), null);
  const b = look.battery, m = look.memory, root = look.disk.rooms?.find((r) => r.at === '/'), all = (head, say, who = null) => ({ head, say, who });
  if (b && b.percent !== null && b.percent !== undefined && b.percent <= 10 && b.how === 'discharging') return all('The battery is nearly empty', `${b.percent}% left. Plug it in soon.`);
  if (m.used / m.total > 0.92) { const a = most(apps, 'memory'); return all('The memory is nearly full', a ? `${a.name} takes the most, ${bytes(a.memory)}. Closing it makes room.` : 'Closing an app makes room.'); }
  if (root && root.free < Math.min(2e9, root.size * 0.05)) return all('The disk is nearly full', `${bytes(root.free)} are free. LwkSettings can clean up, under Room on the disk.`);
  if (look.cpu.heat >= 92) return all('It is hot', 'It slows itself down to cool off. Give it some air from below.');
  // Somebody else has to work clearly more before the name changes.
  const now = most(rows, 'cpu'), old = rows.find((r) => r.key === was), who = old && now && now.cpu < old.cpu * 1.4 && old.cpu >= 1 ? old : now;
  const named = who && who.cpu >= 1 ? who : null;
  if (cpu >= 85) return all('Hard at work', named ? `${named.name} takes the most, ${percent(named.cpu)}.` : 'Many small things at once.', named?.key ?? null);
  const head = cpu >= 45 ? 'Busy' : 'All calm';
  return all(head, named ? `${named.name} works the most right now. Nothing needs your help.` : 'Nobody works hard right now, and nothing needs your help.', named?.key ?? null);
}

/** Keeps the last `most` numbers. */
export function keep(list, n, most) { list.push(n); if (list.length > most) list.splice(0, list.length - most); return list; }

/** The next round number above, so a graph does not jump all the time. */
export function top(n, least = 1024) {
  let t = least;
  while (t < n) t *= 2;
  return t;
}

export const doing = { running: ['app'], background: ['mine', 'lwkos', 'system'] };
