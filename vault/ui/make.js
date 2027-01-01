// Passwords that nobody can guess.
export const LETTERS = 'abcdefghijkmnopqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ', NUMBERS = '23456789', SIGNS = '!@#$%&*+-=?_.:;';

/** A number below `n`, each as likely as the others. */
export function below(n, random = (a) => crypto.getRandomValues(a)) {
  const most = Math.floor(2 ** 32 / n) * n, one = new Uint32Array(1);
  do random(one); while (one[0] >= most);
  return one[0] % n;
}

/** Without letters that look like others (l, I, O, 0, 1), and with one of each kind at least. */
export function make({ long = 20, numbers = true, signs = true } = {}) {
  const kinds = [LETTERS, ...(numbers ? [NUMBERS] : []), ...(signs ? [SIGNS] : [])], all = kinds.join('');
  const pick = (from) => from[below(from.length)];
  for (;;) {
    const word = Array.from({ length: Math.max(8, Math.min(64, long)) }, () => pick(all)).join('');
    if (kinds.every((k) => [...word].some((l) => k.includes(l)))) return word;
  }
}
