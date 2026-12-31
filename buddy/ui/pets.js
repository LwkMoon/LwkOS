// A small friend beside him, if you want one. It sleeps when he sleeps and runs along when he walks.
import { ellipse, gradient, starPath } from './draw.js';

export const PETS = [['none', 'Nobody'], ['cat', 'Luna'], ['star', 'Twinkle'], ['bot', 'Bit'], ['moth', 'Dusty']];
export const known = (id) => PETS.some(([p]) => p === id);

/** What it does now. `clock` is in seconds. */
export function mood({ state, clock, still }) {
  const asleep = state === 'sleep', run = state === 'walk' && !still;
  return {
    asleep,
    blink: !asleep && clock % 5.3 < 0.16,
    hop: run ? Math.abs(Math.sin(clock * 9)) * 7 : 0,
    sway: Math.sin(clock * (asleep ? 0.9 : run ? 8 : 1.7)),
    float: Math.sin(clock * 1.3) * 3,
  };
}

function cat(ctx, m, ink, paint) {
  if (m.asleep) {
    // Curled up, with the tail around it.
    const r = 1 + m.sway * 0.015;
    paint(ellipse(0, -11 * r, 21, 11.5 * r), '#1f1b18');
    const head = ellipse(-11, -11, 10.5, 9);
    ears(ctx, -11, -16, 0.9, paint);
    paint(head, '#2a2521');
    ink([[-16.5, -10.5, -14.5, -9, -12.5, -10.5], [-9.5, -10.5, -7.5, -9, -5.5, -10.5]], '#e9a23d', 1.4);
    const tail = new Path2D(); tail.moveTo(18, -7); tail.quadraticCurveTo(8, 1, -7, -2.5);
    ctx.strokeStyle = '#2a2521'; ctx.lineWidth = 6; ctx.stroke(tail);
    return;
  }
  const tail = new Path2D();
  tail.moveTo(12, -5); tail.bezierCurveTo(27, -5, 23 + m.sway * 4, -22, 25 + m.sway * 6, -31);
  ctx.strokeStyle = '#5a4b38'; ctx.lineWidth = 7.4; ctx.stroke(tail);
  ctx.strokeStyle = '#2a2521'; ctx.lineWidth = 5.4; ctx.stroke(tail);
  const body = new Path2D();
  body.moveTo(-12, 0); body.quadraticCurveTo(-15, -23, 0, -25); body.quadraticCurveTo(15, -23, 13, 0); body.closePath();
  paint(body, gradient(ctx, 0, -25, 0, 0, ['#2f2924', '#1a1714']));
  ears(ctx, 0, -40, 1, paint);
  paint(ellipse(0, -33, 14.5, 12.5), '#2a2521');
  if (m.blink) ink([[-8.5, -33, -6, -31.5, -3.5, -33], [3.5, -33, 6, -31.5, 8.5, -33]], '#e9a23d', 1.6);
  else for (const x of [-6, 6]) {
    ctx.fillStyle = '#f0b04f'; ctx.fill(ellipse(x, -33.5, 3.5, 4));
    ctx.fillStyle = '#14110f'; ctx.fill(ellipse(x, -33.5, 1.2, 3.3));
    ctx.fillStyle = '#fff'; ctx.fill(ellipse(x + 1, -35, 0.9, 0.9));
  }
  ctx.fillStyle = '#e2a58c'; ctx.fill(ellipse(0, -28.6, 1.5, 1.1));
  ink([[-3, -26.8, -1.4, -25.4, 0, -27.2], [0, -27.2, 1.4, -25.4, 3, -26.8]], '#8b7a68', 1.1);
  // The moon on its collar.
  ctx.strokeStyle = '#e9a23d'; ctx.lineWidth = 2; ctx.beginPath(); ctx.ellipse(0, -23, 9, 3, 0, 0.1, Math.PI - 0.1); ctx.stroke();
  ctx.fillStyle = '#f4c877'; ctx.fill(ellipse(0, -18.6, 2.6, 2.6));
}

function ears(ctx, x, y, k, paint) {
  for (const s of [-1, 1]) {
    const e = new Path2D();
    e.moveTo(x + s * 13.5 * k, y + 5 * k); e.lineTo(x + s * 11 * k, y - 11 * k); e.lineTo(x + s * 2.5 * k, y - 2 * k); e.closePath();
    paint(e, '#2a2521');
  }
}

function star(ctx, m, ink, paint) {
  ctx.translate(0, m.asleep ? -15 : -34 + m.float);
  ctx.rotate(m.asleep ? 0.35 : m.sway * 0.09);
  const glow = ctx.createRadialGradient(0, 0, 5, 0, 0, 30);
  glow.addColorStop(0, `rgba(244,200,119,${m.asleep ? 0.16 : 0.42})`); glow.addColorStop(1, 'rgba(244,200,119,0)');
  ctx.fillStyle = glow; ctx.fill(ellipse(0, 0, 30, 30));
  const s = starPath(0, 0, 17, 5, 0.6);
  ctx.strokeStyle = '#e9a23d'; ctx.lineWidth = 5; ctx.stroke(s);
  paint(s, gradient(ctx, 0, -17, 0, 17, ['#ffe9bd', '#f0b04f']));
  if (m.asleep || m.blink) ink([[-6.5, 0, -4.5, 1.6, -2.5, 0], [2.5, 0, 4.5, 1.6, 6.5, 0]], '#4a3517', 1.5);
  else { ctx.fillStyle = '#33230e'; for (const x of [-4.5, 4.5]) ctx.fill(ellipse(x, 0, 1.9, 2.5)); ctx.fillStyle = '#fff'; for (const x of [-3.9, 5.1]) ctx.fill(ellipse(x, -0.9, 0.7, 0.7)); }
  ink([[-2, 4.2, 0, 6, 2, 4.2]], '#4a3517', 1.3);
}

function bot(ctx, m, ink, paint) {
  const down = m.asleep ? 4 : 0;
  for (const x of [-8, 8]) paint(ellipse(x, -4, 5, 4), '#4b443b');
  const body = new Path2D(); body.roundRect(-12, -22 + down / 2, 24, 17, 5);
  paint(body, gradient(ctx, 0, -22, 0, -5, ['#efe6d6', '#c9b99f']));
  ctx.fillStyle = m.asleep ? '#7a5a2a' : '#e9a23d'; ctx.fill(ellipse(0, -13 + down / 2, 2.6, 2.6));
  ctx.translate(0, down);
  ctx.strokeStyle = '#8b7a5e'; ctx.lineWidth = 2; ctx.beginPath(); ctx.moveTo(0, -43); ctx.lineTo(m.sway * 2, -50); ctx.stroke();
  paint(ellipse(m.sway * 2, -51.5, 2.8, 2.8), m.asleep ? '#7a5a2a' : '#f4c877');
  const head = new Path2D(); head.roundRect(-16, -44, 32, 22, 8);
  paint(head, gradient(ctx, 0, -44, 0, -22, ['#fff7e8', '#d8c9b0']));
  ctx.fillStyle = '#17130f'; const face = new Path2D(); face.roundRect(-12, -40, 24, 14, 5); ctx.fill(face);
  if (m.asleep || m.blink) ink([[-8, -33, -5.5, -32, -3, -33], [3, -33, 5.5, -32, 8, -33]], '#f4c877', 1.8);
  else { ctx.fillStyle = '#f4c877'; for (const x of [-5.5, 5.5]) ctx.fill(ellipse(x, -33.5, 2.3, 3)); }
}

function moth(ctx, m, ink, paint) {
  ctx.translate(0, m.asleep ? -9 : -36 + m.float * 1.4);
  const open = m.asleep ? 0.35 : 0.78 + m.sway * 0.2;
  for (const s of [-1, 1]) {
    paint(ellipse(s * 12 * open, 5, 9 * open, 8, s * 0.5), '#b88a4e');
    paint(ellipse(s * 15 * open, -5, 14 * open, 10, s * -0.5), gradient(ctx, 0, -14, 0, 6, ['#ffe3b0', '#d9a55e']));
    ctx.fillStyle = '#7a5222'; ctx.fill(ellipse(s * 17 * open, -6, 3.4 * open, 3.6));
  }
  for (const s of [-1, 1]) { const a = new Path2D(); a.moveTo(s * 2, -12); a.quadraticCurveTo(s * 5, -20, s * 10, -20 + m.sway); ctx.strokeStyle = '#d9a55e'; ctx.lineWidth = 2; ctx.stroke(a); }
  paint(ellipse(0, 2, 5.5, 11), '#f3dfbd');
  paint(ellipse(0, -9, 7.5, 6.5), '#fff2da');
  if (m.asleep || m.blink) ink([[-5, -9, -3.4, -7.8, -1.8, -9], [1.8, -9, 3.4, -7.8, 5, -9]], '#2b1c0c', 1.3);
  else { ctx.fillStyle = '#2b1c0c'; for (const x of [-3.2, 3.2]) ctx.fill(ellipse(x, -9, 1.7, 2.2)); }
}

const DRAW = { cat, star, bot, moth };

/** Its feet are at 0, 0. */
export function drawPet(ctx, id, m, outline) {
  if (!DRAW[id]) return;
  ctx.save();
  ctx.lineCap = ctx.lineJoin = 'round';
  ctx.translate(0, -m.hop);
  const paint = (path, fill) => { ctx.strokeStyle = outline; ctx.lineWidth = 2.6; ctx.stroke(path); ctx.fillStyle = fill; ctx.fill(path); };
  const ink = (lines, color, w) => { ctx.strokeStyle = color; ctx.lineWidth = w; for (const [a, b, c, d, e, f] of lines) { ctx.beginPath(); ctx.moveTo(a, b); ctx.quadraticCurveTo(c, d, e, f); ctx.stroke(); } };
  DRAW[id](ctx, m, ink, paint);
  ctx.restore();
}
