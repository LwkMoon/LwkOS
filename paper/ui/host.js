// The way out of the page, to its program.
const waiting = new Map();
let count = 0;

export function invoke(name, args = {}) {
  return new Promise((well, fail) => {
    const id = ++count;
    waiting.set(id, { well, fail });
    window.webkit.messageHandlers.lwk.postMessage(JSON.stringify({ id, name, args }));
  });
}

globalThis.lwk = {
  answer(id, good, value) {
    const one = waiting.get(id);
    waiting.delete(id);
    if (good) one?.well(value); else one?.fail(value);
  },
};
