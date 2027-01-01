// What was written down, made into what the pictures show. Nothing here touches the page.

/** Nothing was written for longer than this: the PC was off or asleep. */
const GAP = 1200;

/** The lines LwkShell wrote, `when start in out percent plugged`, as what happened between one and the next. */
export function parse(text) {
  const out = [];
  let last = null;
  for (const line of text.split('\n')) {
    const w = line.split(' ');
    if (w.length !== 6 || !(Number(w[0]) > 0)) continue;
    const now = { at: Number(w[0]), start: w[1], down: Number(w[2]), up: Number(w[3]) };
    // After a start it counts from zero again. Less than before in the same start means that a card was taken out.
    const since = (k) => (!last ? 0 : now.start !== last.start ? now[k] : Math.max(0, now[k] - last[k]));
    out.push({ at: now.at, down: since('down'), up: since('up'), percent: w[4] === '-' ? null : Number(w[4]), cable: w[5] === '1' });
    last = now;
  }
  return out;
}

/** The battery as lines without the time it was off: each has points from 0 to 1, to the right and up. */
export function lines(points, from, to) {
  const out = [];
  let last = null;
  for (const p of points) {
    if (p.at < from || p.at > to || p.percent === null) continue;
    if (!last || p.at - last.at > GAP || p.at < last.at) out.push([]);
    out.at(-1).push({ x: (p.at - from) / (to - from), y: p.percent / 100, at: p.at, percent: p.percent, cable: p.cable });
    last = p;
  }
  return out;
}

/** The internet in hours or days, all of them, also those with nothing. `to` is now. */
export function bars(points, days, to) {
  const out = [], now = new Date(to * 1000);
  const hourly = days === 1;
  for (let i = hourly ? 23 : days - 1; i >= 0; i--) {
    // Through the calendar, as some days have 23 or 25 hours.
    const at = (k) => (hourly ? new Date(now.getFullYear(), now.getMonth(), now.getDate(), now.getHours() - k) : new Date(now.getFullYear(), now.getMonth(), now.getDate() - k)).getTime() / 1000;
    out.push({ from: at(i), to: at(i - 1), down: 0, up: 0 });
  }
  for (const p of points) {
    const b = out.find((o) => p.at >= o.from && p.at < o.to);
    if (b) { b.down += p.down; b.up += p.up; }
  }
  return out;
}

/** The newest sleeps first, `from to before after plugged` with the battery in tenths of a percent. */
export function sleeps(text, most = 7) {
  return text.split('\n').map((l) => l.split(' ')).filter((w) => w.length === 5 && Number(w[1]) - Number(w[0]) >= 300).reverse().slice(0, most).map(([from, to, was, is, cable]) => {
    const used = cable === '1' || was === '-' || is === '-' ? null : Math.max(0, (Number(was) - Number(is)) / 10), long = to - from;
    return { from: Number(from), to: Number(to), long, used, cable: cable === '1', much: used !== null && used > 2 && used / (long / 3600) > 2 };
  });
}
