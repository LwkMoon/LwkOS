// Draws the lines. Only when there is something new, so it costs almost nothing.
const GOLD = '#e9a23d', AMBER = '#f4c877';

function fit(canvas) {
  const k = window.devicePixelRatio || 1, w = canvas.clientWidth, h = canvas.clientHeight;
  if (!w || !h) return null;
  if (canvas.width !== Math.round(w * k) || canvas.height !== Math.round(h * k)) { canvas.width = Math.round(w * k); canvas.height = Math.round(h * k); }
  const ctx = canvas.getContext('2d');
  ctx.setTransform(k, 0, 0, k, 0, 0);
  ctx.clearRect(0, 0, w, h);
  return { ctx, w, h };
}

/** A soft line through the points: as high as they are, never higher. */
function path(ctx, points) {
  ctx.moveTo(...points[0]);
  for (let i = 1; i < points.length; i++) {
    const [x0, y0] = points[i - 1], [x1, y1] = points[i], mid = (x0 + x1) / 2;
    ctx.bezierCurveTo(mid, y0, mid, y1, x1, y1);
  }
}

/** `lines` are lists of numbers, the newest last. All share `most` as the top. */
export function draw(canvas, lines, { most, count, small = false }) {
  const f = fit(canvas);
  if (!f) return;
  const { ctx, w, h } = f, step = w / (count - 1), pad = small ? 2 : 4;
  if (!small) {
    ctx.strokeStyle = 'rgba(244,200,119,.07)';
    ctx.lineWidth = 1;
    for (let i = 1; i < 4; i++) { const y = Math.round((h * i) / 4) + 0.5; ctx.beginPath(); ctx.moveTo(0, y); ctx.lineTo(w, y); ctx.stroke(); }
    for (let i = 1; i < 6; i++) { const x = Math.round((w * i) / 6) + 0.5; ctx.beginPath(); ctx.moveTo(x, 0); ctx.lineTo(x, h); ctx.stroke(); }
  }
  lines.forEach((list, n) => {
    if (list.length < 2) return;
    const points = list.map((v, i) => [w - (list.length - 1 - i) * step, h - pad - Math.min(1, v / most) * (h - pad * 2)]);
    const ink = n ? AMBER : GOLD;
    if (!n) {
      const g = ctx.createLinearGradient(0, 0, 0, h);
      g.addColorStop(0, small ? 'rgba(233,162,61,.30)' : 'rgba(233,162,61,.34)');
      g.addColorStop(1, 'rgba(233,162,61,0)');
      ctx.beginPath();
      path(ctx, points);
      ctx.lineTo(w, h); ctx.lineTo(points[0][0], h); ctx.closePath();
      ctx.fillStyle = g;
      ctx.fill();
    }
    ctx.beginPath();
    path(ctx, points);
    ctx.strokeStyle = ink;
    ctx.lineWidth = small ? 1.6 : 2;
    ctx.lineJoin = 'round';
    ctx.setLineDash(n ? [5, 4] : []);
    ctx.stroke();
    ctx.setLineDash([]);
    if (!small) {
      const [x, y] = points.at(-1);
      ctx.beginPath(); ctx.arc(x - 1, y, 3.2, 0, 7); ctx.fillStyle = ink; ctx.fill();
    }
  });
}
