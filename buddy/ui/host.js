// The way out of the page, to his program.
const waiting = new Map(), ears = new Map();
let count = 0;

/** These come back as bytes. */
const BYTES = ['bite', 'crop'];

const packed = (bytes) => {
  let text = '';
  for (let i = 0; i < bytes.length; i += 0x8000) text += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(text);
};
const unpacked = (text) => Uint8Array.from(atob(text), (c) => c.charCodeAt(0)).buffer;

/** Bytes that go out are all there is to say, so what they are is told in `headers`. */
export function invoke(name, args = {}, { headers } = {}) {
  if (args instanceof Uint8Array) args = { ...headers, data: packed(args) };
  return new Promise((well, fail) => {
    const id = ++count, done = BYTES.includes(name) ? (value) => well(unpacked(value)) : well;
    waiting.set(id, { done, fail });
    window.webkit.messageHandlers.lwk.postMessage(JSON.stringify({ id, name, args }));
  });
}

export function listen(name, does) {
  if (!ears.has(name)) ears.set(name, []);
  ears.get(name).push(does);
}

globalThis.lwk = {
  answer(id, good, value) {
    const one = waiting.get(id);
    waiting.delete(id);
    if (good) one?.done(value); else one?.fail(value);
  },
  tell(name, payload) { for (const does of ears.get(name) ?? []) does({ payload }); },
};
