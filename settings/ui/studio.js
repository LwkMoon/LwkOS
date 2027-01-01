// The small desktop on the first page. It looks like the real one with what is picked now.

// Where its stars are: x, y and how large.
const STARS = [[18, 40, 7], [39, 28, 5], [22, 96, 5], [33, 77, 7], [92, 50, 9], [90, 170, 5], [103, 168, 5], [140, 164, 7], [146, 142, 7], [322, 33, 7], [352, 41, 5], [371, 16, 5], [383, 40, 7], [300, 55, 5], [403, 132, 5], [413, 196, 7], [378, 218, 9], [301, 186, 5], [240, 176, 5], [262, 180, 7], [300, 178, 5], [60, 212, 7], [70, 128, 5], [120, 88, 5], [406, 88, 5], [318, 206, 5]];
// Nobody's icons, only as colorful as they are.
const APPS = ['#5865f2', '#1ed760', '#f4f4f5', '#3b82f6', '#ef4444', '#a855f7'];
const WAYS = { bend: ['translate(-9 -5) scale(1.05)', 0.34], frost: ['', 0.62], solid: ['', 1] };

/** As text, because all of it is numbers and words of our own. `wall` is the number of a picture or null for the eclipse. */
export function studio({ wall, glass, icons, left, halo, stars, notch, bar }) {
  const [moved, thick] = WAYS[glass] ?? WAYS.bend;
  const behind = wall === null
    ? `<rect width="424" height="238" fill="var(--bg)"/>${stars ? STARS.map(([x, y, r]) => `<circle cx="${x}" cy="${y}" r="${r / 10}" fill="#fff" opacity=".55"/>`).join('') : ''}<circle cx="212" cy="104" r="112" fill="url(#halo)"/><circle cx="212" cy="104" r="56" fill="#070606" stroke="var(--cream)" stroke-opacity=".8"/>`
    : `<image href="icon/${wall}" width="424" height="238" preserveAspectRatio="xMidYMid slice"/>`;
  // What shines through a piece of glass, and the glass in front of it.
  const pane = (id, x, y, w, h, r, more = '') => `<clipPath id="${id}"><rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${r}"/></clipPath>${glass === 'solid' ? '' : `<g clip-path="url(#${id})"><use href="#behind" ${glass === 'frost' ? 'filter="url(#soft)"' : `transform="${moved}"`}/></g>`}<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${r}" fill="var(--bg)" fill-opacity="${thick}"/><rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${r}" fill="none" stroke="var(--gold)" ${halo ? 'filter="url(#glow)"' : ''}/>${more}`;
  const dots = ['gold', 'amber', 'cream'].map((c, i) => `<circle cx="${left ? 259 + i * 7 : 381 - i * 7}" cy="70" r="2.300" fill="var(--${c})"/>`).join('');
  const dock = APPS.map((c, i) => `<rect x="${142 + i * 24}" y="207" width="19" height="19" rx="5" ${icons === 'theme' ? 'fill="var(--tile)" stroke="var(--line)" stroke-width=".8"' : `fill="${c}"`}/><circle cx="${151.5 + i * 24}" cy="216.5" r="4" fill="none" stroke="${icons === 'theme' ? 'var(--amber)' : i === 2 ? '#26262b' : '#fff'}" stroke-width="1.3"/>`).join('');
  return `<svg viewBox="0 0 424 238" role="img" aria-label="How the desktop looks now"><defs>
    <radialGradient id="halo"><stop offset=".5" stop-color="var(--gold)" stop-opacity=".75"/><stop offset=".63" stop-color="var(--gold)" stop-opacity=".2"/><stop offset="1" stop-color="var(--gold)" stop-opacity="0"/></radialGradient>
    <filter id="soft" x="-5%" y="-5%" width="110%" height="110%"><feGaussianBlur stdDeviation="5"/></filter>
    <filter id="glow" x="-20%" y="-40%" width="140%" height="180%"><feDropShadow dx="0" dy="0" stdDeviation="3" flood-color="var(--gold)" flood-opacity=".55"/></filter></defs>
    <g id="behind">${behind}</g>
    ${bar ? `<rect width="424" height="11" fill="var(--bg)" opacity=".8"/><rect x="380" y="3.5" width="36" height="4" rx="2" fill="#8f8a80"/><circle cx="9" cy="5.5" r="2.5" fill="var(--amber)"/>` : ''}
    ${notch ? `<path d="M176 0h72c-3 0-4 2-4 5v4c0 4-2 6-6 6h-52c-4 0-6-2-6-6V5c0-3-1-5-4-5z" fill="#050505" stroke="var(--gold)" stroke-width=".8" ${halo ? 'filter="url(#glow)"' : ''}/>` : ''}
    ${pane('window', 250, 62, 140, 92, 8, `${dots}<rect x="258" y="82" width="32" height="64" rx="4" fill="var(--tile)"/><rect x="297" y="82" width="52" height="6" rx="3" fill="var(--cream)"/><rect x="297" y="96" width="84" height="21" rx="5" fill="var(--tile)"/><rect x="297" y="123" width="84" height="21" rx="5" fill="var(--tile)"/><rect x="363" y="103" width="13" height="7" rx="3.5" fill="var(--gold)"/>`)}
    ${pane('dock', 134, 201, 155, 31, 10, dock)}</svg>`.replaceAll('2.300', '2.3');
}
