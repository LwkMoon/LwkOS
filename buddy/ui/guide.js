// What the welcome and the guide show. Nothing in here knows about the screen, so it can be tested.
import { CHAPTERS, STOPS } from './tour.js';

/** What each stop is called in the guide. */
export const NAMES = {
  welcome: 'This is LwkOS', moon: 'The moon: switch off, restart', stick: 'LwkOS on a stick', dock: 'Your apps', aside: 'Where the dock goes', pin: 'Keep an app in the dock',
  launcher: 'The launcher', hover: 'The windows of an app', downloads: 'Downloads in the dock', clock: 'A clock in the dock', bar: 'Wi-Fi, sound, light', apps: 'A volume for each app', shows: 'What the bar shows',
  watch: 'Who is watching', lock: 'Lock the PC', power: 'Quiet, normal, fast', care: 'A battery that lasts', night: 'Night light', screens: 'A second screen or a TV',
  notch: 'The notch', pads: 'Controllers', phone: 'Your phone', mirror: 'The screen of your phone', play: 'All your games', gaming: 'Game mode', fps: 'FPS in games', music: 'What is playing',
  notices: 'Notifications', timer: 'Calendar and timer', clips: 'Everything you copied', shelf: 'A shelf for files', today: 'Weather and GitHub', hidden: 'Hide the notch',
  command: 'The Windows key is Command', switching: 'From app to app', closing: 'Close, quit, hide', emoji: 'Emoji', glance: 'All windows at once', desktops: 'More than one desktop',
  corners: 'Hot corners', halves: 'Side by side', full: 'Fill the screen', pip: 'A small window in the corner', stage: 'Stage Manager', buttons: 'The three round buttons',
  shots: 'Screenshots', film: 'Record the screen', color: 'A color from the screen', text: 'Text from a picture', cards: 'Cards on the wallpaper', glass: 'Glass', wallpaper: 'Your wallpaper',
  alive: 'A wallpaper that lives', colors: 'Your color', icons: 'Icons that match', sounds: 'Little sounds', me: 'Me', brain: 'My brain', offline: 'Without internet', voice: 'Talk to me', live: 'Live mode',
  mine: 'I know your voice', aloud: 'My voice', hands: 'What I do without a brain', access: 'What I may do', grab: 'When I use your apps', asks: 'Yes or no', see: 'I can look at it',
  write: 'I write it for you', prompts: 'Prompts for Claude', web: 'I look it up', files: 'Your files', peek: 'A quick look at a file', inside: 'Find words inside files', store: 'Get apps',
  tools: 'Tools for writing software', monitor: 'What the PC is doing', past: 'Battery and internet over time', outfits: 'Dress me up', shortcuts: 'Shortcuts', translate: 'Translate',
  dictate: 'I type what you say', brief: 'What is today', checkup: 'When the PC is slow', extras: 'Reminders, focus, study', switches: 'Everything has a switch', settings: 'LwkSettings',
  easier: 'Magnifier and less motion', size: 'Larger, or read aloud', languages: 'Another language to type in', repair: 'When it does not start', updates: 'Updates',
  exe: 'Windows programs', printers: 'Printers', older: 'Older versions of a file', get: 'LwkGet, the downloader', offer: 'Catch copied links', near: 'Send files nearby', getbrowser: 'LwkGet in your browser',
  ring: 'Turn files with Control', turn: 'LwkTurn, the converter', paper: 'PDFs', vault: 'Passwords', drive: 'Google Drive', may: 'What apps may do', backups: 'Backups', apk: 'Android apps',
  space: 'When the disk is full', missing: 'What does not work', done: 'That is all of it',
};

const app = (name) => (s) => s.windows?.some((w) => w.app.includes(name) && w.front) ?? false;
const front = (s) => s.windows?.find((w) => w.front && !w.hidden) ?? null;

/**
 * What you try for real. `spot` is the lit part of the screen: [x, y, width, height], from how the desktop is. `did`
 * gets how it was, how it is, and a note it can keep. `when` leaves a stop out where it makes no sense.
 */
export const LIVE = [
  { id: 'dock', seen: ['dock', 'files'], at: 'The dock', head: 'Your apps live down here', text: 'click one to open it, click it again to put it away. the dot under it means it\'s open.',
    turn: 'open the folder with the lightning', spot: (s) => s.dock, did: (a, b) => app('lwkexplorer')(b), when: (s) => !!s.dock },
  { id: 'buttons', seen: ['buttons', 'closing'], at: 'Windows', head: 'Three round buttons', text: 'the first closes a window, the second puts it away, the third fills the screen. a double click on the top of the window does that too.',
    turn: 'press the third one', spot: (s) => { const w = front(s); return w && [w.x, w.y, 92, 36]; }, did: (a, b) => b.wide === true, when: (s) => !!front(s) && !s.wide },
  { id: 'aside', seen: ['aside'], at: 'Windows', head: 'And the dock?', text: 'a window that fills the screen gets all of it, so the dock steps aside.', turn: 'push the mouse against the lower edge',
    spot: (s) => { const [, , w, h] = s.screen; return [w / 2 - 260, h - 84, 520, 84]; }, did: (a, b) => b.up === true, when: (s) => s.wide === true },
  { id: 'launcher', seen: ['launcher'], at: 'Keys', head: 'The Windows key finds everything', text: 'tap it, start typing, press enter. it opens apps, does sums and knows your projects.', keys: ['Windows'],
    turn: 'tap the Windows key', did: (a, b) => b.open === 'launcher' },
  { id: 'notch', seen: ['notch', 'music', 'clips', 'shelf', 'timer'], at: 'The notch', head: 'My favorite spot', text: 'music, what you copied, files, a timer. and when i need a yes from you, it drops out of here.',
    turn: 'move the mouse onto it', spot: (s) => s.notch, did: (a, b) => (b.notch?.[3] ?? 0) > Math.max(60, (a.notch?.[3] ?? 32) * 1.6), when: (s) => !!s.notch },
  { id: 'bar', seen: ['bar', 'apps', 'night'], at: 'The menu bar', head: 'Wi-Fi, sound, battery', text: 'all of it in one place: bluetooth, brightness, night light, and a volume for every app.',
    turn: 'click the small arrow up there', spot: (s) => [s.screen[2] - 250, 0, 250, s.top], did: (a, b) => b.open === 'center', when: (s) => s.top > 0 },
  { id: 'glance', seen: ['glance'], at: 'Trackpad', head: 'Three fingers up', text: 'all your windows at once. three fingers down brings you back. without a trackpad: control and the arrow up.', fingers: 'up', views: true,
    turn: 'up, and down again', did: (a, b, note) => { if (b.views) note.up = true; return !!note.up && !b.views; } },
  { id: 'desktops', seen: ['desktops'], at: 'Trackpad', head: 'Three fingers sideways', text: 'there is a second desktop next to this one. games here, school over there. without a trackpad: control, windows key and an arrow.', fingers: 'side',
    turn: 'go over there and come back', did: (a, b, note) => { if (b.desk !== a.desk) note.over = true; return !!note.over && b.desk === a.desk; } },
  { id: 'switching', seen: ['switching', 'command'], at: 'Keys', head: 'From app to app', text: 'hold the windows key and tap tab. the windows key also copies with c, pastes with v, and closes with w.', keys: ['Windows', 'Tab'] },
  { id: 'shots', seen: ['shots', 'film', 'text', 'color'], at: 'Keys', head: 'Keep what you see', text: 'a picture, a film of the screen, a color, or the text inside a picture. escape leaves it.', keys: ['Windows', 'Shift', '5'],
    turn: 'press all three', did: (a, b, note) => { if (b.open === 'shot') note.open = true; return !!note.open && b.open !== 'shot'; } },
  { id: 'store', seen: ['store'], at: 'Apps', head: 'Get more', text: 'discord, spotify, steam, windows programs, android apps. one click gets one, one click takes it off again.',
    turn: 'open lwkstore, the bag in the dock', spot: (s) => s.dock, did: (a, b) => app('lwkstore')(b), when: (s) => !!s.dock || s.wide === true },
  { id: 'moon', seen: ['moon', 'switches'], at: 'The menu bar', head: 'Switch off, restart, settings', text: 'the moon up there is for the system itself. nearly everything i showed you has a switch in there.',
    turn: 'click the moon', spot: (s) => [0, 0, 44, s.top], did: (a, b) => b.open === 'moon', when: (s) => s.top > 0 },
];

/** While one of these is open, the card only waits at the side. The second kind covers the whole screen. */
export const calm = (s) => ['launcher', 'center', 'moon', 'menu'].includes(s.open);
export const gone = (s) => s.open === 'shot' || s.views === true;

const plain = (t) => t.toLowerCase().replace(/[^a-z0-9 ]+/g, ' ').replace(/\s+/g, ' ').trim();

/** All stops with every word in them, the ones with it in their name first. Nothing typed: all of a chapter. */
export function look(text, chapter) {
  const words = plain(text).split(' ').filter(Boolean);
  if (!words.length) return STOPS.filter((s) => s.chapter === chapter);
  const rate = (s) => {
    const name = plain(NAMES[s.id] ?? ''), about = plain(s.about.join(' ')), rest = plain(`${s.say} ${s.keys.join(' ')}`);
    let sum = 0;
    for (const w of words) { const n = name.includes(w) ? 9 : about.includes(w) ? 5 : rest.includes(w) ? 1 : 0; if (!n) return 0; sum += n; }
    return sum;
  };
  return STOPS.map((s) => [rate(s), s]).filter((r) => r[0]).sort((a, b) => b[0] - a[0]).map((r) => r[1]);
}

/** "Control + Windows + K" as single keys. */
export const keys = (stop) => (stop.keys[0] ?? '').split(' + ').filter(Boolean);
/** As it stands in the guide: without what only he would say. */
export const told = (stop) => stop.say.replace(/\npoke me.*$/, '');

/** Where the card goes: near the lit part, never over it, and never off the screen. */
export function beside(spot, [w, h], [W, H], room = 170) {
  if (!spot) return [Math.round((W - w) / 2 + room / 3), Math.round((H - h) / 2)];
  const [x, y, sw, sh] = spot, gap = 34;
  const left = Math.min(W - w - 16, Math.max(room, x + sw / 2 - w / 2));
  const below = y + sh + gap, above = y - gap - h;
  const top = below + h <= H - 16 && y < H / 2 ? below : above >= 16 ? above : Math.max(16, Math.min(H - h - 16, below));
  return [Math.round(left), Math.round(top)];
}

export { CHAPTERS, STOPS };
