// What the page says about a game. Nothing in here touches the page.

/** For how long: "3 hours", "40 minutes". */
export function long(seconds) {
  const m = Math.round(seconds / 60), h = Math.round(m / 60);
  if (m < 1) return '';
  if (m < 60) return m === 1 ? '1 minute' : `${m} minutes`;
  return h === 1 ? '1 hour' : `${h.toLocaleString('en')} hours`;
}

/** When it was: "today", "3 days ago", "in May 2026". */
export function when(last, now) {
  if (!last) return '';
  const day = (s) => { const d = new Date(s * 1000); return Math.round(new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime() / 864e5); };
  const days = day(now) - day(last);
  if (days <= 0) return 'today';
  if (days === 1) return 'yesterday';
  if (days < 30) return `${days} days ago`;
  return `in ${new Date(last * 1000).toLocaleDateString('en', { month: 'long', year: 'numeric' })}`;
}

/** A few words for under its picture. */
export function brief(g, now) {
  return [long(g.played), when(g.last, now)].filter(Boolean).join(', ') || 'Not played yet';
}

const plain = (text) => text.toLowerCase().normalize('NFD').replace(/[^\p{L}\p{N} ]+/gu, '').trim();

/** What is shown: yours first, then what you played last, then by name. */
export function shown(games, text = '', from = '', hidden = false) {
  const words = plain(text).split(/\s+/).filter(Boolean);
  return games.filter((g) => (hidden ? g.hidden : !g.hidden) && (!from || g.from === from) && words.every((w) => plain(g.name).includes(w)))
    .sort((a, b) => b.star - a.star || b.last - a.last || a.name.localeCompare(b.name));
}

/** The places that are in the list, the one with the most games first. */
export function places(games) {
  const count = new Map();
  for (const g of games) if (!g.hidden) count.set(g.from, (count.get(g.from) ?? 0) + 1);
  return [...count].sort((a, b) => b[1] - a[1]).map(([name]) => name);
}

/** The stars for a game without a picture: [x, y, size] in 210 by 280. Its name decides, so it always has the same ones. */
export function stars(name) {
  let seed = 2166136261;
  for (const c of name) seed = Math.imul(seed ^ c.codePointAt(0), 16777619) >>> 0;
  const next = (from, to) => { seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0; return from + Math.floor((seed / 2 ** 32) * (to - from + 1)); };
  return Array.from({ length: 6 }, (_, i) => [next(24, 186), 30 + i * 30 + next(-10, 10), [2, 2.6, 3.8][next(0, 2)]]);
}
