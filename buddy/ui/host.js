// The way out of the page, to his program.
const waiting = new Map(), ears = new Map();
let count = 0;

export function invoke(name, args = {}) {
  return new Promise((done, fail) => {
    const id = ++count;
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
