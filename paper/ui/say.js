// What can be worked out without a window.

/// The word at a place, or the nearest one in the same line, or the nearest at all.
export function nearest(words, x, y) {
  let best = -1, least = Infinity;
  words.forEach(([x0, y0, x1, y1], i) => {
    const dx = Math.max(x0 - x, 0, x - x1), dy = Math.max(y0 - y, 0, y - y1);
    const far = dx + dy * 8;
    if (far < least) { least = far; best = i; }
  });
  return best;
}

/// The words from one to another, whichever comes first.
export const between = (words, a, b) => (a < 0 || b < 0 ? [] : words.slice(Math.min(a, b), Math.max(a, b) + 1));

/// One box for each line of them.
export function lines(words) {
  const out = [];
  let last;
  for (const [x0, y0, x1, y1, , line] of words) {
    if (last && last.line === line) {
      Object.assign(last, { x0: Math.min(last.x0, x0), y0: Math.min(last.y0, y0), x1: Math.max(last.x1, x1), y1: Math.max(last.y1, y1) });
    } else out.push(last = { x0, y0, x1, y1, line });
  }
  return out.map((l) => [l.x0, l.y0, l.x1, l.y1]);
}

export function text(words) {
  let out = '', last;
  for (const w of words) {
    out += last === undefined ? '' : last === w[5] ? ' ' : '\n';
    out += w[4];
    last = w[5];
  }
  return out;
}

/// "1-3, 7" as numbers that begin at 0. Nothing is all of them, and null is nonsense.
export function pages(said, many) {
  const out = [];
  for (const part of said.split(',').map((p) => p.trim()).filter(Boolean)) {
    const m = /^(\d+)?\s*(-)?\s*(\d+)?$/.exec(part);
    if (!m || (!m[1] && !m[3])) return null;
    const a = m[1] ? +m[1] : 1, b = m[2] ? (m[3] ? +m[3] : many) : a;
    for (let n = a; n <= b; n++) if (n >= 1 && n <= many && !out.includes(n - 1)) out.push(n - 1);
  }
  return said.trim() ? (out.length ? out : null) : Array.from({ length: many }, (_, i) => i);
}

/// The pages after some of them were dragged in front of another one.
export function moved(many, which, to) {
  const held = [...which].sort((a, b) => a - b);
  const rest = Array.from({ length: many }, (_, i) => i).filter((n) => !held.includes(n));
  const at = rest.filter((n) => n < to).length;
  return [...rest.slice(0, at), ...held, ...rest.slice(at)];
}

/// Two corners as a box that is never inside out.
export const box = (a, b) => [Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.max(a[0], b[0]), Math.max(a[1], b[1])];

/// A line that was drawn by hand, without the dots that nobody would miss.
export function thin(points, far = 0.6) {
  if (points.length < 3) return points;
  const [a, b] = [points[0], points.at(-1)];
  const long = Math.hypot(b[0] - a[0], b[1] - a[1]);
  let worst = 0, at = 0;
  for (let i = 1; i < points.length - 1; i++) {
    const p = points[i];
    const off = long ? Math.abs((b[0] - a[0]) * (a[1] - p[1]) - (a[0] - p[0]) * (b[1] - a[1])) / long : Math.hypot(p[0] - a[0], p[1] - a[1]);
    if (off > worst) { worst = off; at = i; }
  }
  return worst <= far ? [a, b] : [...thin(points.slice(0, at + 1), far).slice(0, -1), ...thin(points.slice(at), far)];
}

/// A box that is dragged by one of its corners ("nw" to "se"), or as a whole. With `keep` it keeps its shape.
export function dragged([x0, y0, x1, y1], grip, dx, dy, keep = false, least = 8) {
  if (!grip) return [x0 + dx, y0 + dy, x1 + dx, y1 + dy];
  let w = Math.max(x1 - x0 + (grip.includes('e') ? dx : grip.includes('w') ? -dx : 0), least);
  let h = Math.max(y1 - y0 + (grip.includes('s') ? dy : grip.includes('n') ? -dy : 0), least);
  if (keep && grip.length === 2) {
    const k = Math.max(w / (x1 - x0), h / (y1 - y0));
    [w, h] = [(x1 - x0) * k, (y1 - y0) * k];
  }
  return [grip.includes('w') ? x1 - w : x0, grip.includes('n') ? y1 - h : y0, grip.includes('w') ? x1 : x0 + w, grip.includes('n') ? y1 : y0 + h];
}

export function hex(color) {
  const m = /rgba?\((\d+)[, ]+(\d+)[, ]+(\d+)/.exec(color);
  return m ? '#' + m.slice(1, 4).map((v) => (+v).toString(16).padStart(2, '0')).join('') : color;
}

/// Neighbours that look the same become one.
export function joined(runs) {
  const out = [];
  for (const r of runs) {
    const last = out.at(-1);
    if (last && JSON.stringify(last.look) === JSON.stringify(r.look)) last.text += r.text;
    else if (r.text) out.push({ text: r.text, look: { ...r.look } });
  }
  return out;
}

/// What a file is called when something was done to it.
export const named = (name, more) => name.replace(/(\.pdf)?$/i, `${more}.pdf`);
