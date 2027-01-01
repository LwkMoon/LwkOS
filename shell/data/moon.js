// The sign of LwkMoon for the pages. shell/src/mark.rs draws the same one on the desktop.
const NS = 'http://www.w3.org/2000/svg';

function shape(name, props, ...kids) {
  const e = document.createElementNS(NS, name);
  for (const [k, v] of Object.entries(props)) e.setAttribute(k, v);
  e.append(...kids);
  return e;
}
const disc = (cx, cy, r, color) => shape('circle', { cx, cy, r, ...(color && { fill: color }) });
export const STAR = 'M0.538 -0.697Q0.555 -0.398 0.754 -0.252Q0.508 -0.177 0.358 0.153Q0.354 -0.210 0.160 -0.378Q0.401 -0.431 0.538 -0.697Z';

/** A crescent in layers of light, and its star. The colors come from the page. */
export function moon() {
  const css = getComputedStyle(document.documentElement), ink = (name) => css.getPropertyValue(name).trim();
  const [gold, amber, cream, deep] = [ink('--gold'), ink('--amber'), ink('--cream'), ink('--deep')];
  const clip = (id, what) => shape('clipPath', { id }, what), inside = (id, ...kids) => shape('g', { 'clip-path': `url(#${id})` }, ...kids);
  return shape('svg', { viewBox: '-1 -1 2 2', class: 'sign', 'aria-hidden': 'true' },
    shape('mask', { id: 'moon-cut', maskUnits: 'userSpaceOnUse', x: -1, y: -1, width: 2, height: 2 }, disc(0, 0, 1, '#fff'), disc(0.46, -0.3, 0.86, '#000')),
    clip('moon-shade', disc(0.36, -0.2, 0.93)), clip('moon-star', shape('path', { d: STAR })),
    shape('g', { mask: 'url(#moon-cut)' },
      disc(0, 0, 1, amber), disc(0.261, -0.978, 1.348, cream), disc(0.36, -0.2, 0.93, deep),
      inside('moon-shade', disc(0.261, -0.978, 1.348, gold))),
    shape('path', { d: STAR, fill: gold }), inside('moon-star', disc(0.337, -0.435, 0.272, cream)));
}
