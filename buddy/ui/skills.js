// Useful things he does on this PC when you ask: listening to you, your music, apps, files, the disk,
// screenshots and clips. Understanding is in wants.js, this part does it and shows it.
import { invoke, listen } from './host.js';
import { film, SCENES } from './clip.js';
import { FACES } from './chat.js';
import { setPhoto } from './draw.js';
import { line } from './lines.js';
import { drawRoom, HIGH, WIDE } from './room.js';
import { bestApp, explain, size, SITES, Taste, want } from './wants.js';
import { allowed } from './desk.js';


const MIN = 60_000;
const PHOTO = { prop: 'photo', lookY: 0.8, lid: 0.16, mouth: 'smile', lhx: -20, rhx: 20, lhy: -36, rhy: -36 };
const CLUE = { lid: 0.02, wide: 0.5, mouth: 'o', sleuth: 1, rhx: 44, rhy: -44, glow: 1 };
/** Handled, and there is nothing left to say about it. */
export const DONE = Symbol('done');

/** The others are functions, because they are all made at the same time. */
export function createSkills({ buddy, speech, talk, settings, effects, menu, soul, hands, sidekick, save, live = () => ({ busy: false }) }) {
  let taste = new Taste(null), names = null, namesAt = 0, tuneAt = 0, saidAt = 0, volume = null, asked = 0;
  let files = [], found = '', scan = null, looking = false, filming = false, scene = 'dance', film_ = null, ears = false, sharp = '', urdu = '', wakeWhy = '';
  const say = (text) => { speech.say(text, talk.open); speech.slow = true; };
  const face = (name, seconds = 5) => buddy.feel(FACES[name], seconds);
  const keep = () => invoke('store_save', { name: 'songs', value: taste.save() }).catch(console.error);

  const skills = {
    store,
    async start() {
      taste = new Taste(await invoke('store_load', { name: 'songs' }));
      const how = await invoke('ears_state');
      ears = !!how?.ready;
      if (how?.sharp) sharp = 'on';
      if (how?.urdu) { urdu = 'here'; await invoke('ears_urdu', { on: !!settings.urdu }); }
      mic.hidden = !ears;
      await listenFor();
    },

    menu() { return { songs: settings.songs !== false, sharp, ears, urdu, urduOn: !!settings.urdu, access: settings[talk.purse] ?? 'none', free_brain: talk.free, wake: !!settings.wake, wakeWords: settings.wakeWords, wakeBattery: !!settings.wakeBattery, wakeWhy }; },

    /** Talking to him without the key: he works out for himself when you are done if `alone`. */
    listenFor,
    ear(alone = false) { invoke('ears_open', { alone }); },
    unear(forget = false) { invoke('ears_close', { forget }); },

    chose(kind, value) {
      if (kind === 'disk') investigate().then((t) => typeof t === 'string' && say(t));
      else if (kind === 'songs') { settings.songs = settings.songs === false; if (settings.songs === false) taste.now = null; }
      else if (kind === 'sharp') sharpen();
      else if (kind === 'urdu') widen();
      else if (kind === 'urduoff') { settings.urdu = false; urdu = ''; invoke('ears_urdu_forget'); }
      else if (kind === 'listen') skills.ear(true);
      else if (kind === 'wake') { settings.wake = !settings.wake; listenFor().then(() => menu().refresh()); }
      else if (kind === 'wakebattery') { settings.wakeBattery = !settings.wakeBattery; listenFor(); }
      else if (kind === 'access') {
        // Each brain has its own, because they belong to different companies.
        settings[talk.purse] = value;
        // Taking it away counts from this second, also when he is in the middle of something.
        if (talk.waiting) talk.interrupt();
        invoke('mind_reset');
        say(line(`access_${value}`));
      } else return false;
      save();
      return true;
    },

    /** Does one wish of a shortcut. */
    run: (w) => run(w),

    /** Typed or spoken requests. Returns his answer, DONE, a promise of either, or null for his brain. */
    local(text) { const w = want(text); return w ? run(w) : null; },

    /** His brain asked for one of these. Only the harmless ones, in the same words you would use. */
    async tagged({ pc, show }) {
      if (show && !(await invoke('pc_show', { path: show }))) say(line('showLost'));
      const w = pc && (want(pc) ?? (/^find /i.test(pc) ? want(`${pc} file`) : null));
      if (!w || !['open', 'tune', 'volume', 'shot', 'find', 'disk', 'desk'].includes(w.type) || (w.type === 'desk' && !allowed(w))) return;
      const said = await run({ ...w, site: null });
      if (w.type === 'find' && !files.length) say(line('foundNone', Math.random, { x: w.kind }));
      else if (said === null) say(line('openLost', Math.random, { x: w.name ?? 'that' }));
    },

    summary() {
      // Only when he may read them anyway.
      const seen = files.length && talk.access !== 'none' ? ` your last file search found: ${files.slice(0, 5).map((f) => `${f.folder}/${f.name}`).join(' ; ')} (~ is their user folder).` : '';
      return (settings.songs === false ? '' : taste.summary()) + seen;
    },

    /** A few times a second. */
    async tick() {
      const now = Date.now();
      if (settings.songs === false || now - tuneAt < 6000) return;
      tuneAt = now;
      const had = taste.counted && taste.now?.title, song = buddy.music ? await invoke('tune_now') : null, moment = taste.hear(song);
      if (taste.counted && taste.now && taste.now.title !== had) { soul().heard(taste.name); keep(); }
      if (!moment || now - saidAt < (moment === 'again' ? 8 : 25) * MIN || (moment === 'new' && Math.random() < 0.5)) return;
      saidAt = now;
      soul().later(line({ new: 'songNew', again: 'songAgain', fav: 'songFav' }[moment], Math.random, { x: taste.now.title.toLowerCase(), n: ordinal(taste.entry?.today ?? 3) }), { eyes: 'happy', mouth: 'cat', tilt: 0.08 }, 2);
    },

    /** The menu just opened: find out what is playing, then show it. */
    async opened() {
      const mine = ++asked, [song, v] = await Promise.all([invoke('tune_now'), invoke('volume')]);
      if (mine !== asked) return;
      volume = v;
      skills.song = song;
      menu().refresh();
    },
    song: null,

    /** Pages for his menu. */
    pages: {
      player({ el, icon }) {
        const s = skills.song;
        if (!s && !volume) return null;
        const press = (act) => async () => { await invoke('tune_do', { what: act }); if (skills.song && /p(?:lay|ause)/.test(act)) skills.song.playing = act === 'play'; menu().refresh(); setTimeout(skills.opened, 900); };
        const key = (name, title, act) => el('button', { title, onclick: press(act) }, icon(name));
        const slide = el('input', { type: 'range', min: 0, max: 100, value: volume?.[0] ?? 0, title: 'Volume' });
        slide.setAttribute('aria-label', 'Volume');
        slide.addEventListener('input', () => { volume = [Number(slide.value), false]; invoke('volume_set', { level: volume[0], mute: false }); });
        return el('div', { className: 'player' },
          el('div', {}, el('b', { textContent: s?.title ?? 'Nothing playing', title: s?.title ?? '' }), el('small', { textContent: s?.artist || (s ? '' : 'it\'s quiet. too quiet.') })),
          s ? el('div', { className: 'keys' }, key('prev', 'Previous', 'prev'), key(s.playing ? 'pause' : 'go', s.playing ? 'Pause' : 'Play', s.playing ? 'pause' : 'play'), key('next', 'Next', 'next')) : el('div'),
          volume ? slide : null);
      },

      found: (_, __, { group, row, note }) => ['Found', [note(found), files.length ? group(...files.map((f) => {
        const b = row('card', f.name, () => { menu().close(); invoke('found_open', { id: f.id, folder: false }); }, { side: when(f.at) });
        b.title = `${f.folder}/${f.name}`;
        b.addEventListener('contextmenu', () => invoke('found_open', { id: f.id, folder: true }));
        return b;
      })) : null, files.length ? note('Click to open. Right click to see it in its folder.') : null]],

      disk: (_, __, { el, turn, note, group }) => {
        if (!scan) return ['Disk detective', [note('No case open. Ask him: what\'s eating my disk?')]];
        const top = scan.hogs[0]?.size ?? 1;
        return ['Disk detective', [note(`${scan.free} GB free of ${scan.total}. He looked at ${scan.looked.toLocaleString('en-US')} files${scan.cut ? ' and ran out of time, so this is not everything' : ''}.`),
          group(...scan.hogs.map((h) => {
            const bar = el('i');
            bar.style.setProperty('--full', `${Math.max(2, (h.size / top) * 100)}%`);
            return el('button', { className: 'hog', title: h.path, onclick: turn('hog', h) }, el('span', { textContent: h.name }), el('b', { textContent: size(h.size) }), el('small', { textContent: h.path }), bar);
          }))]];
      },

      hog: (_, h, { group, row, note, turn }) => [h.name, [note(`${size(h.size)}. ${explain(h)}`), note(h.path), group(
        row('open', h.kind === 'bin' ? 'Open the trash' : 'Show me', () => { menu().close(); invoke('disk_show', { id: h.id }); }),
        { temp: row('disk', 'Sweep out the old ones', turn('sure', h), { more: true }), bin: row('disk', 'Empty it', turn('sure', h), { more: true }), mine: row('disk', 'Move it to the trash', turn('sure', h), { more: true }) }[h.kind])]],

      sure: (_, h, { group, row, note, menu: m }) => ['Are you sure?', [
        note({ temp: 'Deletes temporary files nobody has touched for a week. Anything in use stays. This cannot be undone.', bin: `Deletes everything in the trash for good, ${size(h.size)}. This cannot be undone.`, mine: `Moves "${h.name}" to the trash. You can still bring it back, so the space is only free once the trash is emptied.` }[h.kind]),
        group(row('go', 'Yes, do it', () => { m.close(); clean(h); }), row('back', 'No, leave it', () => m.close()))]],

      room: (s, _, { el, note, onTidy, menu: m }) => {
        const life = soul().life, ratio = window.devicePixelRatio, c = el('canvas', { className: 'scene', width: WIDE * ratio, height: HIGH * ratio, title: 'His tent, from the inside' }), g = c.getContext('2d');
        const things = life.room(), night = new Date().getHours() < 7 || new Date().getHours() >= 18, p = life.plant;
        let on = true, last = 0, hop = -1;
        const paint = (now) => {
          if (!on) return;
          requestAnimationFrame(paint);
          if (now - last < 66) return;
          last = now;
          const t = now / 1000, up = hop < 0 ? 0 : Math.max(0, Math.sin((t - hop) * 7)) * (t - hop < 0.9 ? 12 : 0), nap = s.asleep;
          g.setTransform(ratio, 0, 0, ratio, 0, 0);
          drawRoom(g, { outfit: s.outfit, out: things.filter((x) => x.out).map((x) => x.id), garden: life.garden, plant: p && p.minutes < 240 ? { kind: p.kind, grown: life.growth, thirsty: life.thirsty() } : null, time: t, sleeping: nap, night,
            buddy: { y: -up, eyes: nap ? 'shut' : up ? 'happy' : t % 4.3 < 0.14 ? 'shut' : 'open', mouth: nap ? 'o' : 'cat', lid: 0.2, sy: 1 + Math.sin(t * 2.1) * 0.012, tilt: nap ? 0.2 : Math.sin(t * 0.7) * 0.04, headY: nap ? 10 : 0, lookX: Math.sin(t * 0.5) * 0.6, turn: Math.sin(t * 0.5) * 0.25 } });
        };
        c.addEventListener('click', () => { hop = performance.now() / 1000; });
        onTidy(() => { on = false; });
        requestAnimationFrame(paint);
        return ['His room', [c, el('div', { className: 'chips' }, ...things.map((x) => el('button', { className: x.out ? 'on' : '', disabled: !x.earned, title: x.how || (x.out ? 'Put it away' : 'Put it out'), textContent: x.name, onclick: () => { life.arrange(x.id); soul().keep(); m.refresh(); } }))),
          note(things.every((x) => x.earned) ? 'He has everything. Even the fish.' : `Next: ${things.filter((x) => !x.earned).slice(0, 2).map((x) => `${x.name.toLowerCase()} (${x.how})`).join(', ')}`)]];
      },

      voice: (s, _, { el, note, group, row, act, turn, menu: m }) => {
        const box = el('input', { className: 'key', type: 'text', autocomplete: 'off', spellcheck: false, maxLength: 40, value: settings.wakeWords, placeholder: 'hey buddy' });
        box.setAttribute('aria-label', 'The words that wake him');
        const keep = () => { settings.wakeWords = box.value.trim().toLowerCase() || 'hey buddy'; save(); listenFor().then(() => { box.blur(); m.refresh(); }); };
        box.addEventListener('change', keep);
        box.addEventListener('keydown', (e) => { if (e.key === 'Enter') box.blur(); });
        const why = { short: 'That is too short. He would hear it everywhere. At least five letters.', common: 'People say that all day. Pick something only he is called.', risky: 'One short word is easy to mix up. Two words work better.' }[wakeWhy];
        return ['Talk out loud', !ears ? [
          note('He can understand what you say, on this PC, without the internet. For that he needs ears first: one download of 60 MB.'),
          group(row('talk', 'His voice', turn('aloud'), { side: s.speak ? s.voiceName : 'off', more: true })),
          group(row('mic', sharp ? 'On their way...' : 'Get his ears', act('sharp', true), { side: sharp || '60 MB' }))] : [
          group(row('mic', 'Say something', act('listen'))),
          note('Or press Windows key, Shift and Space from anywhere.'),
          group(row('heart', 'My voice', turn('mine'), { side: s.knowsMe ? 'he knows it' : 'not yet', more: true }), row('talk', 'His voice', turn('aloud'), { side: s.speak ? s.voiceName : 'off', more: true })),
          group(row('', 'Wake him by voice', act('wake', true), { on: settings.wake && !['short', 'common'].includes(wakeWhy) })),
          note('Pick any words you like:'),
          box,
          why ? el('p', { className: 'warn', textContent: why }) : note(`Say "${settings.wakeWords}", and then what you want. In one go works too: "${settings.wakeWords}, skip this song".`),
          group(row('', 'Urdu and Hindi too', act('urdu', true), { on: s.urduOn && urdu === 'here', side: urdu && urdu !== 'here' ? urdu : '' })),
          note(urdu === 'here' ? 'He works out by himself which one you speak, and writes it in Roman letters: "awaz thori kam karo".' : 'Turn it on and he understands both, mixed with English as you like, and writes them in Roman letters. For that he gets one download of 32 MB.'),
          urdu === 'here' && !s.urduOn ? group(row('bye', 'Delete his Urdu ears', act('urduoff', true))) : null,
          group(row('spark', sharp && sharp !== 'on' ? 'On their way...' : 'Sharper ears', sharp ? () => {} : act('sharp', true), { side: sharp === 'on' ? 'in use' : sharp || '60 MB' })),
          note(sharp === 'on' ? 'Short wishes go to his quick ears, and everything longer to the sharp ones.' : 'He hears you fast already. With these he understands longer sentences and more accents better, and takes a second or two more for them.'),
          group(row('', 'On battery too', act('wakebattery', true), { on: settings.wakeBattery })),
          note('While this is on, the microphone is open, and the gold light in the menu bar shows it. What he hears is never saved and never leaves this PC.')]];
      },

      clip: (s, _, { el, note, group, row, menu: m }) => ['Clip', [
        note('He does something cute for five seconds, and you get a video and a GIF for Instagram or your friends.'),
        el('div', { className: 'chips' }, ...Object.entries(SCENES).map(([id, x]) => el('button', { className: id === scene ? 'on' : '', textContent: x.name, onclick: () => { scene = id; m.refresh(); } }))),
        group(row('clip', filming ? 'Still working on the last one...' : 'Action', () => { if (filming) return; m.close(); shoot(s.outfit); }),
          film_ ? row('go', 'Watch the last one', () => { m.close(); invoke('found_open', { id: film_.id, folder: false }); }) : null)]],
    },
  };

  const ordinal = (n) => ['zeroth', 'first', 'second', 'third', 'fourth', 'fifth', 'sixth', 'seventh', 'eighth', 'ninth', 'tenth'][n] ?? `${n}th`;
  const when = (at) => { const d = Math.floor((new Date().setHours(24, 0, 0, 0) - at) / 86_400_000); return d < 1 ? 'today' : d < 2 ? 'yesterday' : new Date(at).toLocaleDateString('en-US', { month: 'short', day: 'numeric' }); };

  // ---- Doing it --------------------------------------------------------------

  function run(w) {
    if (w.type === 'song') return song();
    if (w.type === 'tune') return tune(w.act);
    if (w.type === 'volume') return loud(w);
    if (w.type === 'open') return open(w);
    if (w.type === 'find') return find(w);
    if (w.type === 'shot') return shot();
    if (w.type === 'disk') return investigate();
    if (w.type === 'desk') return desk(w);
    if (w.type === 'love') return love();
    const top = taste.top(5);
    return top.length ? line('songTop', Math.random, { x: top.map((s) => s.title.toLowerCase()).join(', ') }) : line('songTopNone');
  }

  async function song() {
    const s = await invoke('tune_now');
    if (!s) return line('songNone');
    taste.hear(s);
    const n = taste.entry?.today ?? 0;
    return `${taste.name.toLowerCase()}.${n > 1 ? ` ${ordinal(n)} time today.` : ''}${taste.entry?.loved ? ' your favorite. i know.' : ''}`;
  }

  async function desk(w) {
    if (!(await invoke('desk', { words: w.words }))) return line('deskNo');
    // What comes now needs your mouse, not his box.
    if (['record', 'color', 'text', 'emoji', 'launcher', 'switches'].includes(w.words[0])) setTimeout(() => talk.end(), 900);
    return line(w.say, Math.random, { x: w.name ?? '' });
  }

  async function love() {
    const s = await invoke('tune_now');
    if (!s) return null;
    taste.hear(s); taste.love(); keep();
    face('love', 4);
    return line('songLove', Math.random, { x: taste.now.title.toLowerCase() });
  }

  async function tune(act) {
    if (!(await invoke('tune_now'))) return null; // "next" can mean a lot of things
    return (await invoke('tune_do', { what: act })) ? line({ next: 'tuneNext', prev: 'tunePrev', pause: 'tunePause', play: 'tunePlay' }[act]) : line('tuneNo');
  }

  async function loud(w) {
    const now = await invoke('volume');
    if (!now) return line('noSpeakers');
    if (w.mute !== undefined) { await invoke('volume_set', { level: null, mute: w.mute }); return line(w.mute ? 'muted' : 'unmuted'); }
    if (w.level === undefined && w.by === undefined) return line('volumeIs', Math.random, { x: String(now[0]) });
    const level = Math.max(0, Math.min(100, w.level ?? now[0] + w.by));
    await invoke('volume_set', { level, mute: false });
    return line(level > 85 ? 'volumeLoud' : 'volumeSet', Math.random, { x: String(level) });
  }

  async function open(w) {
    if (w.site) return (await invoke('site_open', { site: w.site })) ? line('opened', Math.random, { x: w.site }) : null;
    if (!names || Date.now() - namesAt > 10 * MIN) { names = await invoke('apps') ?? []; namesAt = Date.now(); }
    const i = bestApp(names, w.name);
    if (i >= 0) return (await invoke('app_open', { id: i })) ? line('opened', Math.random, { x: names[i].toLowerCase() }) : null;
    const site = SITES[w.name];
    return site && (await invoke('site_open', { site })) ? line('opened', Math.random, { x: w.name }) : null;
  }

  async function find(w) {
    files = await invoke('find_files', { want: { words: w.words, exts: w.exts, from: w.from, to: w.to } }) ?? [];
    // With access to this PC his brain can look further than the names.
    if (!files.length) return talk.access !== 'none' || w.kind === 'book' ? null : line('foundNone', Math.random, { x: w.kind });
    found = line(files.length === 1 ? 'foundOne' : 'found', Math.random, { x: String(files.length) });
    setTimeout(() => { if (talk.waiting) return; talk.end(); menu().open('found'); }, 900);
    return found;
  }

  async function shot() {
    if (!(await invoke('snap'))) return line('shotFail');
    const at = await invoke('snap_copy');
    if (!at) return line('shotFail');
    const [w, h] = at, c = document.createElement('canvas');
    c.width = w; c.height = h;
    c.getContext('2d').putImageData(new ImageData(new Uint8ClampedArray(await invoke('crop', { x: 0, y: 0, w, h })), w, h), 0, 0);
    const small = document.createElement('canvas');
    small.width = 160; small.height = Math.round((160 * h) / w);
    small.getContext('2d').drawImage(c, 0, 0, small.width, small.height);
    let kept;
    try { kept = await store('shot', await new Promise((r) => c.toBlob(r, 'image/png'))); } catch (e) { console.error(e); return line('shotFail'); }
    setPhoto(small);
    hands().show({ pose: PHOTO, text: `${line('shot')}\n(poke me to open it)`, done: () => invoke('found_open', { id: kept.id, folder: false }) });
    return DONE;
  }

  /** Saves a picture or a film in your Pictures folder. */
  async function store(kind, blob) {
    const stamp = new Date(Date.now() - new Date().getTimezoneOffset() * MIN).toISOString().slice(0, 19).replace('T', '-').replace(/:/g, '');
    return invoke('keep_picture', new Uint8Array(await blob.arrayBuffer()), { headers: { kind, stamp } });
  }

  // ---- The disk detective ----------------------------------------------------

  async function investigate() {
    if (looking) return line('diskBusy');
    looking = true;
    buddy.settle();
    buddy.sleuth = true;
    (async () => {
      try {
        const [look, health] = await Promise.all([invoke('disk_look'), invoke('health')]);
        scan = { ...look, free: health.free_gb, total: Math.round(health.total_gb) };
        const big = scan.hogs[0];
        if (big) hands().show({ ring: true, pose: CLUE, text: `${line('diskDone', Math.random, { x: big.name, n: size(big.size) })}\n(poke me to see all the suspects)`, done: () => { talk.end(); menu().open('disk'); } });
        else say(line('diskClean'));
      } catch (e) { console.error(e); say(line('diskFail')); }
      buddy.sleuth = false; looking = false;
    })();
    setTimeout(() => { if (looking && !talk.waiting) talk.end(); }, 4500);
    return line('diskGo');
  }

  async function clean(h) {
    const freed = await invoke('disk_clean', { id: h.id });
    if (freed === null) { face('worried'); return say(line('cleanFail')); }
    if (scan) scan.hogs = scan.hogs.filter((x) => x !== h);
    face('proud');
    effects.add('confetti');
    say(h.kind === 'mine' ? line('cleanMoved', Math.random, { x: h.name }) : line('cleanDone', Math.random, { x: size(h.kind === 'bin' ? h.size : freed) }));
  }

  // ---- Clips -----------------------------------------------------------------

  async function shoot(outfit) {
    filming = true;
    say(line('clipGo'));
    try {
      const { video, picture } = await film(scene, outfit);
      const small = await store('gif', picture), mine = video ? await store('mp4', video) : small;
      film_ = mine;
      hands().show({ ring: false, party: true, pose: { ...FACES.proud, prop: 'star', lhx: -14, rhx: 14, lhy: -34, rhy: -34 }, text: `${line('clipDone')}\n(poke me to see it in its folder)`, done: () => invoke('found_open', { id: mine.id, folder: true }) });
    } catch (e) { console.error(e); say(line('clipFail')); }
    filming = false;
  }

  // ---- Hold the key and talk ---------------------------------------------------

  const mic = document.querySelector('#mic');
  mic.addEventListener('pointerdown', (e) => e.preventDefault()); // the text box keeps the keyboard
  mic.addEventListener('click', () => { if (buddy.listening) skills.unear(); else skills.ear(true); });

  /** Tells his program which words wake him. Hears back if they are a bad idea. */
  async function listenFor() {
    const r = await invoke('wake', { on: !!settings.wake && ears && !live().busy, words: settings.wakeWords, battery: !!settings.wakeBattery });
    wakeWhy = r?.why ?? '';
  }
  listen('called', ({ payload: text }) => {
    if (buddy.state === 'sleep') buddy.wake(null);
    if (text) talk.heard(text);
  });

  /** Fetches the listening program's words. Until then he is deaf. */
  async function sharpen() {
    if (sharp) return;
    const { free_gb: free } = await invoke('health') ?? {};
    if (free < 0.4) return say(line('earsFull'));
    sharp = '0%';
    say(line('earsGet'));
    try {
      await invoke('ears_get');
      sharp = 'on';
      ears = true;
      mic.hidden = false;
      listenFor();
      face('proud');
      say(line('earsDone'));
    } catch (e) { console.error(e); sharp = ''; say(line('earsFail')); }
    save();
    menu().refresh();
  }
  /** Urdu and Hindi: fetches the ears for them the first time, and after that it is a switch. */
  async function widen() {
    if (urdu && urdu !== 'here') return;
    if (urdu === 'here') { settings.urdu = !settings.urdu; invoke('ears_urdu', { on: settings.urdu }); return; }
    const { free_gb: free } = await invoke('health') ?? {};
    if (free < 0.4) return say(line('earsFull'));
    urdu = '0%';
    say(line('urduGet'));
    try {
      await invoke('ears_urdu_get');
      urdu = 'here';
      settings.urdu = true;
      await invoke('ears_urdu', { on: true });
      face('proud');
      say(line('urduDone'));
    } catch (e) { console.error(e); urdu = ''; say(line('earsFail')); }
    save();
    menu().refresh();
  }
  listen('ears_urdu', ({ payload }) => { if (urdu && urdu !== 'here' && urdu !== `${payload}%`) { urdu = `${payload}%`; menu().refresh(); } });
  listen('ears', ({ payload }) => { if (sharp && sharp !== 'on' && sharp !== `${payload}%`) { sharp = `${payload}%`; menu().refresh(); } });

  const bars = document.querySelectorAll('#bars i');
  async function hear() {
    // The same keys end the live mode.
    if (live().busy) { skills.unear(true); return live().stop(); }
    if (buddy.listening) return;
    if (hands().looking || buddy.state === 'held' || sidekick().asking) return skills.unear(true);
    menu().close(true);
    if (talk.waiting) talk.interrupt();
    if (buddy.state === 'away') buddy.popIn();
    if (buddy.state === 'sleep') buddy.wake(null);
    if (buddy.state === 'home') buddy.leaveHome(null);
    if (buddy.state === 'walk' || buddy.state === 'peek') { buddy.goal = null; buddy.sink = 0; buddy.go('idle'); }
    buddy.listening = true;
    speech.listen();
    if (!talk.signedOut) invoke('mind_wake', talk.brain()).catch(console.error); // so the answer comes sooner
    const heights = [0, 0, 0, 0, 0];
    while (buddy.listening && speech.hearing) {
      heights.push(await invoke('ears_level') ?? 0); heights.shift();
      bars.forEach((b, i) => { b.style.height = `${4 + Math.min(1, heights[i] * 1.6) * 15}px`; });
      await new Promise((r) => setTimeout(r, 70));
    }
  }

  listen('hold', ({ payload: on }) => { if (on) hear(); else if (buddy.listening) speech.think(); });
  listen('heard', ({ payload: { kind, text } }) => {
    if (!buddy.listening) return;
    buddy.listening = false;
    if (kind === 'never') return speech.clear();
    if (kind === 'words') return talk.heard(text);
    if (!talk.open) face(kind === 'silence' ? 'neutral' : 'worried');
    speech.say(line({ silence: 'heardNothing', nomic: 'noMic' }[kind] ?? 'deaf'), talk.open);
  });

  return skills;
}
