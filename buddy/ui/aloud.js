// His voice, yours, and saying yes instead of clicking it. All of it happens on this PC.
import { invoke, listen } from './host.js';
import { line } from './lines.js';

/** How much higher than the voice really is. */
export const KINDS = [['1', 'Normal'], ['1.08', 'A bit higher'], ['1.17', 'Cute']];
export const LOUD = [['0.4', 'Quiet'], ['0.7', 'Normal'], ['1', 'Loud']];

/** Whole sentences that are new since `from`. Gives them and where to go on. */
export function whole(text, from) {
  const rest = text.slice(from);
  let end = 0;
  for (const m of rest.matchAll(/[.!?\n]+(?=\s)/g)) end = m.index + m[0].length;
  return { said: rest.slice(0, end).trim(), at: from + end };
}

/** What you read out, so that he gets to know you. The words that wake him are the first. */
export const lessons = (wake) => [
  `${wake}, what are you doing right now?`,
  'Open Spotify, and turn the volume down to thirty.',
  'Yes, send it. No, wait, please don\'t send it yet.',
  'Remind me tomorrow morning to call my best friend.',
  'The moon is up, and I am still awake again.',
];

const WHY = { short: 'That was too short. Read all of it, please.', other: 'That did not sound like the sentences before. Is somebody talking next to you?', unclear: 'He could not make that out. Once more, a little closer.', silence: 'He heard nothing. Is the right microphone on?', nomic: 'There is no microphone.', deaf: 'He could not listen just now. Try again.' };

export function createAloud({ buddy, speech, talk, settings, menu, save }) {
  let voices = [], coming = null, me = null, fetching = null, hearing = false, redo = false, why = '', at = 0, mine = false, near = 0, asked = false;
  const waiting = []; // who wants a yes or a no right now

  const voice = () => voices.find((v) => v.id === settings.voice) ?? voices[0];
  const how = () => ({ voice: settings.voice, pitch: Number(settings.pitch), soft: !!settings.soft, loud: Number(settings.loud) });
  const ready = () => (settings.speak || aloud.forced) && !buddy.quiet && !!voice()?.there;
  const out = (text) => { if (text.trim()) invoke('voice_say', { text, ...how() }).catch(console.error); };
  /** You are talking with him, or were a moment ago. */
  const close = () => talk().open || mine || Date.now() - near < 15_000;

  const aloud = {
    /** In live mode he talks, whatever the switch says. */
    forced: false,
    get there() { return !!voice()?.there; },
    async start() {
      voices = await invoke('voice_state') ?? [];
      me = await invoke('who_state');
      await invoke('who_only', { on: settings.onlyMe !== false });
    },

    menu() { return { speak: ready(), voiceName: voice()?.name ?? 'LJ', knowsMe: !!me?.knows }; },

    /** Something new is in the bubble. */
    say(text) {
      at = 0;
      if (!ready() || !text.trim() || (settings.speakAll !== true && !close())) return;
      invoke('voice_stop');
      out(text);
    },
    /** His answer grows. What is a whole sentence goes out already. */
    stream(text) {
      if (!ready()) return;
      if (!at) invoke('voice_stop');
      const next = whole(text, at);
      at = next.at || 0;
      if (next.said) out(next.said);
    },
    finish(text) {
      near = Date.now();
      if (ready() && text.length > at) out(text.slice(at));
      at = 0;
    },
    hush() { at = 0; if (settings.speak || aloud.forced) invoke('voice_stop'); },
    /** Gets the voice out of bed while he still thinks. */
    warm() { if (ready()) invoke('voice_warm', how()); },

    /** You may answer out loud: he knows your voice, and you did not turn it off. */
    get canAnswer() { return settings.sayYes !== false && !!me?.knows; },

    /**
     * Waits for a yes or a no. `heard` gets true, false or null, and the words. It is over
     * when `still` says so.
     */
    expect(id, still, heard) {
      aloud.enough(id);
      if (!aloud.canAnswer) return;
      waiting.push({ id, still, heard });
      listenIn();
    },
    enough(id) { const i = waiting.findIndex((w) => w.id === id); if (i >= 0) waiting.splice(i, 1); listenIn(); },

    /** Every now and then: is the question still there? */
    tick() {
      if (!waiting.length) return;
      for (let i = waiting.length - 1; i >= 0; i--) if (!waiting[i].still()) waiting.splice(i, 1);
      listenIn();
    },

    chose(kind, value) {
      if (kind === 'speak') { settings.speak = !settings.speak; if (!settings.speak) invoke('voice_stop'); else if (voice()?.there) try_(); else get(settings.voice); }
      else if (kind === 'speakall') settings.speakAll = settings.speakAll !== true;
      else if (kind === 'soft') { settings.soft = !settings.soft; try_(); }
      else if (kind === 'pitch') { settings.pitch = Number(value); try_(); }
      else if (kind === 'loud') { settings.loud = Number(value); try_(); }
      else if (kind === 'voiceof') { settings.voice = value; if (voice()?.there) try_(); else get(value); }
      else if (kind === 'onlyme') { settings.onlyMe = settings.onlyMe === false; invoke('who_only', { on: settings.onlyMe }); }
      else if (kind === 'sayyes') { settings.sayYes = settings.sayYes === false; if (!settings.sayYes) { waiting.length = 0; listenIn(); } }
      else if (kind === 'whoget') getWho();
      else if (kind === 'again') { redo = true; why = ''; invoke('who_begin').then(look); }
      else if (kind === 'enough') { redo = false; why = ''; invoke('who_begin').then(look); }
      else if (kind === 'forgetme') invoke('who_forget').then(look);
      else return false;
      save();
      return true;
    },

    pages: {
      aloud: (_, __, { note, group, row, act, choice }) => ['His voice', [
        group(row('', 'Talk out loud', act('speak', true), { on: !!settings.speak && !!voice()?.there, side: coming ? `${coming}%` : '' })),
        note(voice()?.there ? 'He says his answers, and his questions too. What he says is made on this PC and goes nowhere.' : 'For this he needs a voice first: one download of 63 MB. Turn it on and he gets it.'),
        voice()?.there ? group(row('talk', 'Say something', () => try_()), row('pause', 'Stop', () => invoke('voice_stop'))) : null,
        choice('How high', 'pitch', String(settings.pitch), KINDS),
        choice('How loud', 'loud', String(settings.loud), LOUD),
        group(row('', 'Extra soft', act('soft', true), { on: !!settings.soft }), row('', 'His small remarks too', act('speakall', true), { on: settings.speakAll === true })),
        note('Extra soft takes the sharp sounds out. In quiet mode he never talks out loud.'),
        group(...voices.map((v) => row('', v.name, act(`voiceof:${v.id}`, true), { side: v.id === (voice()?.id) ? (coming ? `${coming}%` : v.there ? 'in use' : 'picked') : v.there ? 'use it' : '63 MB' }))),
        voices.some((v) => v.there && v.id !== voice()?.id) ? group(...voices.filter((v) => v.there && v.id !== voice()?.id).map((v) => row('bye', `Delete ${v.name}`, () => invoke('voice_forget', { which: v.id }).then(look)))) : null,
        note('The voices come from the Piper project. LJ and Kristin are free for anything, the others are free too and name who made them.')]],

      mine: (_, __, { el, note, group, row, act }) => {
        if (!me?.ready) return ['My voice', [
          note('He can learn how you sound, and then listens only to you. Your friends can say his name all day.'),
          group(row('mic', fetching ? 'On its way...' : 'Get what he needs for it', act('whoget', true), { side: fetching ?? '27 MB' })),
          note('Then you read five short sentences to him. It takes about a minute.')]];
        if (!me.knows || me.done || redo) {
          const all = lessons(settings.wakeWords), n = Math.min(me.done ?? 0, all.length - 1);
          return ['My voice', [
            note(`Sentence ${n + 1} of ${all.length}. Press the button and read this the way you always talk:`),
            el('p', { className: 'lesson', textContent: all[n] }),
            el('button', { className: 'next', disabled: hearing, textContent: hearing ? 'He listens...' : 'I read it now', onclick: () => { why = ''; hearing = true; invoke('ears_learn'); menu().refresh(); } }),
            why ? el('p', { className: 'warn', textContent: WHY[why] ?? WHY.unclear }) : note('He stops by himself when you are done. Best in a quiet room, where you usually sit.'),
            me.knows && n >= 3 ? note('He knows you already. The last sentences make him surer.') : null,
            me.knows ? group(row('check', redo && n < 3 ? 'Leave it as it was' : 'That is enough', act('enough', true))) : null,
            n ? group(row('back', 'Start over', act('again', true))) : null]];
        }
        return ['My voice', [
          note('He knows your voice.'),
          group(row('', 'Only listen to me', act('onlyme', true), { on: settings.onlyMe !== false }), row('', 'Answer his questions out loud', act('sayyes', true), { on: settings.sayYes !== false })),
          note('When he asks something, say "yes", "send it", "no" or "don\'t". Clicking works as well. Paying, deleting for good and commands always need your click.'),
          me.last ? note(me.last.you ? `The last time he was ${me.last.sure}% sure, and that was enough.` : `The last voice he heard was only ${me.last.sure}% like yours, so he did not react.`) : null,
          note('A recording of you, or somebody who sounds just like you, could fool him. So see it as good manners, not as a lock. When you have a cold, or it is loud, he may not know you: then press the keys instead.'),
          group(row('mic', 'Learn it again', act('again', true)), row('bye', 'Forget my voice', act('forgetme', true))),
          note('He keeps a row of numbers, no recording. It stays on this PC.')]];
      },
    },
  };

  function listenIn() {
    const want = waiting.length > 0;
    if (want !== asked) { asked = want; invoke('ears_answer', { on: want }); }
  }

  const try_ = () => { mine = true; invoke('voice_stop').then(() => { out(line('voiceTry')); mine = false; }); };

  async function look() {
    voices = await invoke('voice_state') ?? voices;
    me = await invoke('who_state') ?? me;
    save();
    menu().refresh();
  }

  async function get(which) {
    if (coming) return;
    coming = '0';
    try { await invoke('voice_get', { which }); } catch (e) { console.error(e); settings.speak = false; speech.say(line(/room/.test(String(e)) ? 'earsFull' : 'voiceFail')); }
    coming = null;
    await look();
    if (ready()) try_();
  }

  async function getWho() {
    if (fetching) return;
    fetching = '0%';
    try { await invoke('who_get'); await invoke('who_begin'); } catch (e) { console.error(e); speech.say(line(/room/.test(String(e)) ? 'earsFull' : 'voiceFail')); }
    fetching = null;
    look();
  }

  listen('voice', ({ payload }) => { if (coming !== null && coming !== String(payload.percent)) { coming = String(payload.percent); menu().refresh(); } });
  listen('who', ({ payload }) => { if (fetching && fetching !== `${payload}%`) { fetching = `${payload}%`; menu().refresh(); } });
  listen('talking', ({ payload: on }) => { speech.aloud = on; });
  listen('stranger', () => { invoke('who_state').then((s) => { me = s ?? me; }); });
  listen('answer', ({ payload: a }) => { aloud.tick(); waiting.at(-1)?.heard(a.yes, a.text); });
  listen('lesson', ({ payload: { kind, text } }) => {
    hearing = false;
    why = kind === 'learned' ? (/^\d/.test(text) ? '' : text) : kind === 'never' ? '' : kind;
    look().then(() => {
      if (!me?.knows || me.done || kind !== 'learned') return;
      redo = false;
      menu().refresh();
      speech.say(line('whoKnown'));
    });
  });

  return aloud;
}
