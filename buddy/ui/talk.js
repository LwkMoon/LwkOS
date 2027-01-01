// The conversation: your text box, his reply arriving in the bubble, and what he does about it.
import { invoke, listen } from './host.js';
import { FACES, THINKING, describe, grounded, read, trouble } from './chat.js';
import { line } from './lines.js';
import { DONE } from './skills.js';
import { level } from './errands.js';


/** What they are called, and where he keeps what each of them may do. */
const NAMES = { claude: 'Claude Code', free: 'Gemini', own: 'Your own', local: 'Small, on this PC' };
const PURSE = { claude: 'access', free: 'freeAccess', own: 'ownAccess' };

const HINTS = ['say something...', 'what\'s up?', 'tell me things', 'i\'m listening. kind of.'];

export function createTalk({ buddy, speech, settings, relayout, act, save, news, secret, local, tagged, told, asking, offer, aloud, live = () => ({ on: false }) }) {
  const form = document.querySelector('#chat');
  const input = form.querySelector('input');
  const past = [];
  let back = 0, run = null, raw = '', asked = '', waiting = false, focused = false, idleSince = 0, usedAt = 0, face = null;
  let pending = null, handed = false; // a picture waiting for your question, and whether this turn came with one
  let status = 'unknown'; // ready, signed-out, missing
  let has = { claude: true, free: false, own: false, local: false }, joining = false, lone = false, small = null, coming = null; // the brains on this PC, and whether he is trying a key
  let heardAt = 0, nudged = 0, last = null, retried = false, tool = false, touched = false; // for when his brain is slow or stuck

  const today = () => new Date().toLocaleDateString('en-CA');
  const stamp = () => `${today()} ${new Date().toTimeString().slice(0, 5)}`;

  // `lone`: there is no internet, so the small brain on this PC stands in for a while.
  const mind = () => (lone ? 'local' : settings.mind);
  const free = () => mind() === 'free';
  const brain = () => ({ model: mind() === 'claude' ? settings.brain : mind(), access: PURSE[mind()] ? level(settings[PURSE[mind()]], settings.asks) : 'none' });

  const talk = {
    open: false,
    /** He has no brain to chat with right now. Everything else still works. */
    get signedOut() { return status === 'signed-out' || status === 'missing'; },
    get free() { return free(); },
    get mind() { return mind(); },
    /** Where it is written down what this brain may do. */
    get purse() { return PURSE[settings.mind] ?? 'access'; },
    /** What he may use of this PC with the brain he has now. */
    get access() { return brain().access; },
    brain,
    menu() { return { signedOut: talk.signedOut, free: free(), mind: settings.mind, mindName: NAMES[settings.mind], lone, has, freeKey: has.free, claude: has.claude, joining, offline: settings.offline !== false, small: coming }; },

    /** Finds out what there is to think with, without waking anything. */
    async wakeUp() {
      has = await invoke('mind_brains') ?? has;
      if (!free() && !has.claude && has.free) settings.mind = 'free';
      if (!has[settings.mind]) status = 'missing';
      save();
    },

    /** Shows him the ways to get a brain. */
    async offer() {
      talk.end();
      has = await invoke('mind_brains') ?? has;
      offer('mind');
      speech.say(line('needBrain'));
      speech.slow = true;
    },

    /** Thinks with this one from now on. */
    use(mind) {
      if (waiting) talk.interrupt();
      settings.mind = mind;
      lone = false;
      status = 'unknown';
      invoke('mind_reset');
      save();
    },

    async pickClaude() {
      talk.use('claude');
      status = await invoke('mind_status', brain());
      save();
      if (status === 'missing') {
        speech.say(line('getClaude'), true);
        has.claude = await invoke('mind_install');
        if (settings.mind !== 'claude') return; // you picked another one meanwhile
        status = await invoke('mind_status', brain());
        save();
        if (status === 'missing') return speech.say(line('noClaude'));
      }
      if (status === 'signed-out') return talk.signIn();
      speech.say(line('claudeOn'));
    },

    async pickFree() {
      if (has.free) { talk.use('free'); status = 'ready'; return speech.say(line('freeOn')); }
      talk.end();
      offer('key');
      speech.say(line('freeGoing'));
      speech.slow = true;
    },

    /** Google is asked whether it is one before he keeps it. */
    async takeKey(key) {
      if (joining || !key.trim()) return false;
      joining = true; save();
      let bad = null;
      try { await invoke('free_key', { key }); } catch (e) { bad = String(e); }
      joining = false;
      if (bad === null) {
        has.free = true;
        talk.use('free');
        status = 'ready';
        buddy.feel(FACES.surprised, 4);
        speech.say(line('signedIn'));
      } else {
        save();
        buddy.feel(FACES.worried, 5);
        speech.say(line({ offline: 'offline', 'free:busy': 'freeBusy', 'free:odd': 'freeOdd', 'free:place': 'freePlace' }[bad] ?? 'freeFail'));
      }
      speech.slow = true;
      return bad === null;
    },

    async dropFree() {
      await invoke('free_forget');
      has.free = false;
      if (free()) { talk.use('claude'); if (!has.claude) status = 'missing'; }
      save();
      speech.say(line('freeDropped'));
    },

    /** One of your own, or the small one on this PC. */
    pick(mind) {
      if (!NAMES[mind]) return;
      if (!has[mind]) { talk.end(); return offer(mind); }
      talk.use(mind);
      status = 'ready';
      speech.say(line(mind === 'local' ? 'smallUse' : 'ownOn'));
    },

    async drop() {
      await invoke('other_forget');
      has.own = false;
      if (settings.mind === 'own') { talk.use('claude'); if (!has.claude) status = 'missing'; }
      save();
      speech.say(line('otherDropped'));
    },

    /** It gets one small question before he keeps it. Returns what was wrong, or nothing. */
    async take(how) {
      if (joining) return '';
      joining = true; save();
      let bad = '';
      try { await invoke('other_take', how); } catch (e) { bad = trouble(String(e)); }
      joining = false;
      if (bad) { save(); return bad; }
      has.own = true;
      talk.use('own');
      status = 'ready';
      buddy.feel(FACES.surprised, 4);
      speech.say(line('ownOn'));
      return '';
    },

    /** Fetches a small brain for this PC. It goes on where it stopped last time. */
    async fetchSmall(which) {
      if (coming) return;
      coming = { id: which, percent: 0 };
      speech.say(line('smallGet'));
      save();
      try {
        await invoke('local_get', { which });
        has.local = true;
        buddy.feel(FACES.proud, 5);
        speech.say(line('smallOn'));
        if (talk.signedOut) { talk.use('local'); status = 'ready'; }
      } catch (e) { console.error(e); buddy.feel(FACES.worried, 5); speech.say(line(/room/.test(String(e)) ? 'smallFull' : 'smallFail')); }
      coming = null;
      small = await invoke('local_state');
      save();
    },

    get waiting() { return waiting; },
    /** He uses something on this PC right now. */
    get working() { return waiting && tool; },

    /** `shown` can carry a hint for the text box, and a picture you just showed him: { hint, block }. */
    async start(shown = null, quietly = false) {
      pending = shown?.block ? shown : null;
      if (talk.open) {
        if (quietly) return;
        // While he used an app, the keys went there.
        if (!focused) await invoke('take_focus', { on: true });
        return input.focus();
      }
      talk.open = true;
      buddy.openChat();
      relayout();
      form.classList.add('on');
      input.placeholder = shown?.hint ?? HINTS[Math.floor(Math.random() * HINTS.length)];
      // When you talk out loud, whatever you were typing in keeps the keyboard.
      if (!quietly) {
        await invoke('take_focus', { on: true });
        input.focus();
        focused = true;
      }
      // Waking up takes a while, so he starts before you finish typing.
      if (!talk.signedOut) invoke('mind_wake', brain()).catch(console.error);
      if (status !== 'ready') check();
    },

    end() {
      if (!talk.open) return;
      if (buddy.listening) invoke('ears_close', { forget: true });
      if (waiting) talk.interrupt();
      talk.open = false; pending = null;
      buddy.chatting = false;
      buddy.emote = null;
      input.value = '';
      input.blur();
      form.classList.remove('on');
      speech.clear();
      relayout();
      invoke('take_focus', { on: false });
    },

    // Another window may have taken the keyboard. Then you want it back, and not that he leaves.
    toggle() { return talk.open && focused ? talk.end() : talk.start(); },

    /** Something you said out loud. Shows what he heard for a moment, then answers it. */
    async heard(text) {
      await talk.start(null, true);
      if (!talk.open || waiting) return;
      // What he can do without thinking he does at once.
      if (!pending && (await quickly(text))) return;
      if (!talk.open || waiting) return;
      input.value = text;
      speech.think();
      await new Promise((r) => setTimeout(r, 500));
      if (!talk.open || waiting || input.value !== text) return; // you are fixing it yourself
      input.value = '';
      const block = pending?.block;
      pending = null;
      out.add(text);
      send(text, `(they said this out loud, and simple software wrote it down, so some words may be wrong. go by what they probably meant.) ${text}`, block ? [block] : []);
    },

    /** Hands him something and asks about it in one go. `asks` is how it goes in his diary. */
    async show(asks, prompt, blocks, hint = null) {
      await talk.start(hint && { hint });
      if (!waiting) send(asks, prompt, blocks);
    },

    /** Takes n messages from today's allowance, or says no. */
    spend(n, claude = false) {
      if (mind() !== 'claude' && !claude) return true; // they keep count themselves, or cost nothing
      if (settings.day !== today()) { settings.day = today(); settings.count = 0; }
      if (settings.count + n > settings.dailyLimit) return false;
      settings.count += n;
      save();
      return true;
    },

    write(you, him) { invoke('mind_keep', { you, him, at: stamp(), day: today(), facts: [] }).catch(console.error); },

    /** Poking him mid-sentence shuts him up. */
    interrupt() {
      if (!waiting) return;
      waiting = false; run = null;
      aloud().hush();
      invoke('mind_stop');
      const said = read(raw).text;
      if (said) invoke('mind_keep', { you: asked, him: `${said}... (they interrupted you)`, at: stamp(), day: today(), facts: [] });
      buddy.emote = null;
      speech.say(said ? `${said}...` : line('interrupted'), true);
    },

    /** Called every frame: tidies up after you wander off to something else. */
    tick(now) {
      if (waiting) watch();
      // An empty box left open for a while closes too, or he would never get to nap.
      if (!talk.open || waiting || input.value) usedAt = now;
      if (talk.open && now - usedAt > 120_000 + speech.text.length * 55) return talk.end();
      if (!talk.open || focused || waiting || input.value) { idleSince = now; return; }
      if (now - idleSince > 7000 + speech.text.length * 55) talk.end();
    },

    async signIn() {
      if (mind() !== 'claude') talk.use('claude');
      speech.say(line('signingIn'), true);
      try { await invoke('mind_sign_in'); } catch (e) { return fail(String(e)); }
      for (let i = 0; i < 75; i++) {
        await new Promise((r) => setTimeout(r, 4000));
        status = await invoke('mind_status', brain());
        if (settings.mind !== 'claude') return; // you picked another one meanwhile
        if (status === 'ready') {
          save();
          await invoke('mind_reset'); // so he notices
          invoke('mind_wake', brain()).catch(console.error);
          buddy.feel(FACES.surprised, 4);
          return speech.say(line('signedIn'), talk.open);
        }
      }
    },
  };

  talk.pages = {
    key: (_, __, { el, note, row, group, menu }) => {
      const box = el('input', { className: 'key', type: 'password', autocomplete: 'off', spellcheck: false, maxLength: 300, placeholder: 'paste your key here' });
      box.setAttribute('aria-label', 'Your Gemini key');
      const done = async () => { const key = box.value; if (key.trim()) { box.value = ''; menu.close(); await talk.takeKey(key); } };
      box.addEventListener('keydown', (e) => { if (e.key === 'Enter') done(); });
      return ['Gemini', [
        note('Get a free key from Google AI Studio, copy it and paste it here. You need a Google account and have to be 18 or older.'),
        group(row('open', 'Get a key', () => invoke('free_page'), { side: 'in your browser' })),
        box,
        el('button', { className: 'next', textContent: 'Use this key', onclick: done }),
        note('It stays on this PC, in a file only you can read, and is only ever sent to Google. You can make him forget it at any time.')]];
    },

    own: (_, __, t) => {
      const { el, note } = t;
      const url = field(t, 'https://openrouter.ai/api/v1', { type: 'text' }, 'The address'), model = field(t, 'the name of the model', { type: 'text' }, 'The model'), key = field(t, 'key, if it needs one', { type: 'password' }, 'The key');
      return ['A brain of your own', [
        note('Anything that speaks the way OpenAI does: OpenRouter, Groq, OpenAI itself, or Ollama and LM Studio on this PC or another one in the house.'),
        el('div', { className: 'chips' }, ...Object.entries({ OpenRouter: 'https://openrouter.ai/api/v1', OpenAI: 'https://api.openai.com/v1', Groq: 'https://api.groq.com/openai/v1', Ollama: 'http://localhost:11434/v1', 'LM Studio': 'http://localhost:1234/v1' }).map(([label, at]) => el('button', { textContent: label, onclick: () => { url.value = at; } }))),
        url, model, key, ...join(t, () => ({ url: url.value, name: model.value, key: key.value }), () => !url.value.trim()),
        note('Your words go to that address, and its owner decides what it costs and what happens with them. What he may do on this PC you set separately, and it starts at nothing.')]];
    },

    local: (s, _, t) => {
      const { el, note, row, group, menu: m } = t;
      if (!small) invoke('local_state').then((x) => { small = x; m.refresh(); });
      const list = small?.models ?? [], there = list.some((x) => x.there), best = list.find((x) => x.best);
      const does = (x) => (coming?.id === x.id ? null : x.there ? async () => { await invoke('local_use', { which: x.id }); small = await invoke('local_state'); m.refresh(); } : () => talk.fetchSmall(x.id));
      return ['Without the internet', [
        note('A small brain that lives on this PC. Nothing you say to it ever leaves, and it costs nothing. It is slower and not as clever: good for a chat, a reminder or a short message, not for news, prices or hard questions.'),
        !there && best ? note(`This PC has ${small.memory} GB of memory, so ${best.name} fits best. Three steps: you press the button, he fetches it once, and then it is ready. You can keep working.`) : null,
        !there && best ? el('button', { className: 'next', disabled: !!coming, textContent: coming ? `On its way... ${coming.percent}%` : `Get it, ${best.gb} GB`, onclick: () => talk.fetchSmall(best.id) }) : null,
        there ? group(row('spark', 'Always think with this one', () => { talk.pick('local'); m.refresh(); }, { side: s.mind === 'local' ? 'in use' : 'use it' }), row('', 'Only when the internet is gone', () => { settings.offline = settings.offline === false; save(); m.refresh(); }, { on: settings.offline !== false })) : null,
        there || list.length > 1 ? el('div', { className: 'choice tall' }, el('b', { textContent: there ? 'Small brains' : 'Or pick another one' })) : null,
        group(...list.filter((x) => there || !x.best).map((x) => row('', x.name, does(x), { side: coming?.id === x.id ? `${coming.percent}%` : x.using ? 'in use' : x.there ? 'use it' : `${x.gb} GB${x.fits ? '' : ', needs more memory'}` }))),
        ...list.filter((x) => x.there).map((x) => group(row('bye', `Delete ${x.name}`, async () => {
          await invoke('local_drop', { which: x.id });
          small = await invoke('local_state');
          has.local = small.models.some((y) => y.there);
          if (!has.local && settings.mind === 'local') { talk.use('claude'); if (!has.claude) status = 'missing'; }
          save(); m.refresh(); speech.say(line('smallBye'));
        }, { side: `frees ${x.gb} GB` }))),
        there ? note('It wakes up when you talk to him and goes to sleep ten minutes later, so that it uses no memory in between.') : null]];
    },
  };

  listen('small', ({ payload }) => { if (coming && payload.percent !== coming.percent) { coming = payload; save(); } });

  function field({ el }, hint, more, label) {
    const box = el('input', { className: 'key', autocomplete: 'off', spellcheck: false, maxLength: 300, placeholder: hint, ...more });
    box.setAttribute('aria-label', label);
    return box;
  }

  /** The button that tries it, and what went wrong right below. */
  function join({ el, note, menu }, how, empty) {
    const said = note('');
    const go = el('button', { className: 'next', textContent: 'Use this brain', onclick: async () => {
      if (empty() || joining) return;
      said.textContent = 'Trying it...';
      const bad = await talk.take(how());
      if (!bad) return menu.close();
      said.textContent = line(bad);
    } });
    return [go, said];
  }

  async function check() {
    status = await invoke('mind_status', brain());
    save();
    if (talk.open && !waiting && (status === 'missing' || status === 'signed-out')) fail(status === 'missing' ? 'missing' : 'not logged in');
  }

  function fail(message) {
    const key = trouble(message);
    if (key === 'signedOut') status = 'signed-out';
    if (key === 'freeOut') { status = 'missing'; has.free = false; }
    if (key === 'otherOut') { status = 'missing'; has.own = false; }
    if (waiting) giveBack();
    waiting = false; run = null;
    buddy.feel(['usedUp', 'freeUsed'].includes(key) ? FACES.sleepy : FACES.worried, 6);
    speech.say(line(key), talk.open);
    save();
  }

  /** An answer that never came costs you nothing, and you don't have to type it again. */
  function giveBack() {
    if (mind() === 'claude') settings.count = Math.max(0, settings.count - 1);
    if (last && !last.blocks.length && !input.value) input.value = last.text;
  }

  /** He never thinks forever: he says it is slow, and in the end he gives up. */
  function watch() {
    if (asking()) heardAt = Date.now(); // he is waiting for you, not the other way round
    const quiet = (Date.now() - heardAt) / 1000;
    if (!read(raw).text && !tool) {
      if (nudged < 1 && quiet > 10) { nudged = 1; speech.meanwhile(line('slowBrain')); }
      if (nudged < 2 && quiet > 40) { nudged = 2; speech.meanwhile(line('slowerBrain')); }
    }
    if (quiet < (tool ? 300 : 90)) return;
    invoke('mind_reset');
    fail('stuck');
  }

  /** Before he asks you to sign in, he checks whether that is really the problem. */
  async function problem(message) {
    const key = trouble(message);
    if (key === 'offline' && !raw && !lone && has.local && settings.offline !== false && settings.mind !== 'local') {
      if (last.blocks.length) return fail('other:eyes');
      lone = true;
      save();
      speech.meanwhile(line('loneOn'));
      return ask();
    }
    if (retried || raw || !['signedOut', 'brainFog'].includes(key)) return fail(message);
    retried = true;
    const mine = last;
    if (key === 'signedOut') {
      const now = await invoke('mind_status', brain());
      if (!waiting || mine !== last) return;
      if (now === 'signed-out' || now === 'missing') return fail(now === 'missing' ? now : 'not logged in');
    }
    await invoke('mind_reset');
    if (waiting && mine === last) ask();
  }

  async function ask() {
    const mine = last;
    // Back to the big one as soon as there is a way out again.
    if (lone && await invoke('mind_online')) { lone = false; save(); await invoke('mind_reset'); speech.meanwhile(line('loneOff')); }
    if (!waiting || mine !== last) return;
    run = null; raw = ''; tool = false; touched = false; heardAt = Date.now();
    try {
      const id = await invoke('mind_send', { text: mine.prompt, extras: mine.blocks, ...brain() });
      if (waiting && mine === last) run = id; else if (!waiting) invoke('mind_stop');
    } catch (e) { if (waiting && mine === last) problem(String(e)); }
  }

  /** What was said out loud was looked at already. */
  const out = new Set();

  /** Secrets, and everything he can do by himself. True: that was it. */
  async function quickly(text) {
    // A secret stays one: not in the chat history, and his brain never hears it.
    const psst = secret(text);
    if (psst) { back = 0; speech.say(psst, talk.open); return true; }
    let quick = local(text);
    if (quick?.then) {
      speech.think();
      quick = await quick.catch((e) => { console.error(e); return null; });
      if (waiting) return true;
      if (quick === DONE || (quick && !talk.open)) { past.push(text); if (quick !== DONE) speech.say(quick); else if (!speech.slow) speech.clear(); return true; }
    }
    if (!quick) return false;
    past.push(text); back = 0; buddy.feel(FACES.proud, 4); talk.write(text, quick); speech.say(quick, true);
    return true;
  }

  async function send(text, prompt = text, blocks = []) {
    if (live().on && !blocks.length && !secret(text)) return live().type(text);
    if (!blocks.length && !out.has(text) && await quickly(text)) return;
    out.delete(text);
    if (waiting) return;
    if (talk.signedOut) return talk.offer();
    if (!talk.spend(1)) {
      buddy.feel(FACES.sleepy, 8);
      return speech.say(line('tired'), true);
    }
    if (!blocks.length) past.push(text);
    back = 0; handed = blocks.length > 0;
    aloud().warm();
    asked = text; raw = ''; run = null; waiting = true; face = null;
    if (buddy.state === 'sleep') buddy.wake(null);
    buddy.feel(THINKING, 120);
    speech.think();
    last = { text, prompt: `${describe(buddy, new Date(), news())}\n${prompt}`, blocks };
    nudged = 0; retried = false;
    ask();
  }

  listen('mind', ({ payload: p }) => {
    if (!waiting || (run !== null && p.run !== run)) return;
    heardAt = Date.now();
    if (p.kind === 'error') return problem(p.text);
    if (p.kind === 'limit') return;
    if (p.kind === 'step') {
      const [, kind, x] = p.text.match(/^(\w+) ?(.*)$/s);
      raw = ''; tool = true; touched = true;
      return speech.meanwhile(line(`step_${kind}`, Math.random, { x: x || 'something' }));
    }
    tool = false;
    raw = p.kind === 'done' ? p.text || raw : raw + p.text;
    const reply = mind() === 'local' ? grounded(read(raw), asked) : read(raw);
    if (reply.mood && reply.mood !== face) {
      face = reply.mood;
      const { mood, ...pose } = FACES[face];
      buddy.feel(pose, 120, mood ?? null);
    }
    if (p.kind === 'delta') { if (reply.text) speech.stream(reply.text); return; }

    waiting = false; run = null; status = 'ready';
    speech.stream(reply.text || line('brainFog'));
    speech.finish();
    if (buddy.emote) buddy.emote.until = buddy.clock + 5 + reply.text.length * 0.05;
    invoke('mind_keep', { you: asked, him: reply.text, at: stamp(), day: today(), facts: handed || touched ? [] : reply.facts, gone: handed || touched ? [] : reply.gone }).catch(console.error);
    // What is written inside a file or picture may not send him anywhere or become a memory.
    if (!handed) tagged(touched ? { ...reply, trip: null, write: null, screen: false } : reply, asked);
    told();
    if (reply.action) setTimeout(() => act(reply.action), 500 + reply.text.length * 18);
  });

  // Somebody took the mouse while he was using it.
  listen('grabbed', () => {
    if (!waiting) return;
    talk.interrupt();
    buddy.feel(FACES.surprised, 4);
    speech.say(line('grabbed'), talk.open);
  });

  form.addEventListener('submit', (e) => {
    e.preventDefault();
    const text = input.value.trim();
    if (waiting || (!text && !talk.signedOut && !pending)) return;
    if (!text && talk.signedOut) return talk.offer();
    input.value = '';
    if (pending && !talk.signedOut) {
      const { block } = pending, q = text || 'what is this?';
      pending = null;
      return send(`(showed you part of their screen) ${q}`, `they are showing you a piece of their screen, the picture above. ${q}`, [block]);
    }
    send(text);
  });

  input.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') return waiting ? talk.interrupt() : talk.end();
    if (e.key !== 'ArrowUp' && e.key !== 'ArrowDown') return;
    e.preventDefault();
    back = Math.max(0, Math.min(past.length, back + (e.key === 'ArrowUp' ? 1 : -1)));
    input.value = back ? past[past.length - back] : '';
  });
  window.addEventListener('focus', () => { focused = true; if (talk.open) input.focus(); });
  window.addEventListener('blur', () => { focused = false; });

  return talk;
}
