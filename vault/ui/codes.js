// The codes with six digits that change every half minute (RFC 6238).
const BASE = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567';

export function bytes(secret) {
  let bits = 0, n = 0;
  const out = [];
  for (const l of secret.toUpperCase().replace(/[\s=-]/g, '')) {
    const v = BASE.indexOf(l);
    if (v < 0) return null;
    n = ((n << 5) | v) & 0xfff;
    bits += 5;
    if (bits >= 8) { bits -= 8; out.push((n >> bits) & 255); }
  }
  return new Uint8Array(out);
}

/** What an otpauth address says, or null. */
export function read(uri) {
  const m = /^otpauth:\/\/totp\/[^?]*\?(.+)$/i.exec(uri);
  if (!m) return null;
  const say = new URLSearchParams(m[1]), key = bytes(say.get('secret') ?? '');
  const number = (name, or, most) => { const n = Number(say.get(name) ?? or); return Number.isInteger(n) && n > 0 && n <= most ? n : or; };
  const hash = { SHA1: 'SHA-1', SHA256: 'SHA-256', SHA512: 'SHA-512' }[(say.get('algorithm') ?? 'SHA1').toUpperCase().replace('-', '')];
  return key?.length && hash ? { key, hash, digits: number('digits', 6, 9), period: number('period', 30, 600) } : null;
}

/** The code at a moment in seconds, and how long it still counts. */
export async function code({ key, hash, digits, period }, now = Date.now() / 1000) {
  const step = Math.floor(now / period), count = new DataView(new ArrayBuffer(8));
  count.setUint32(0, Math.floor(step / 2 ** 32));
  count.setUint32(4, step >>> 0);
  const own = await crypto.subtle.importKey('raw', key, { name: 'HMAC', hash }, false, ['sign']);
  const mac = new DataView(await crypto.subtle.sign('HMAC', own, count.buffer));
  const at = mac.getUint8(mac.byteLength - 1) & 15;
  return { code: String((mac.getUint32(at) & 0x7fffffff) % 10 ** digits).padStart(digits, '0'), left: Math.ceil(period - (now % period)) };
}
