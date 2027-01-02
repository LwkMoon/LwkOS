// What is on which page. A test checks that every switch of the desktop is here once.

import { OTHERS } from './licenses.js';

const on = (name, more = '') => ({ kind: 'switch', name, more });
const one = (key, label, options, more = '') => ({ kind: 'one', key, label, options, more });
const act = (label, word, what, more = '') => ({ kind: 'open', label, word, what, more });
const own = (kind, label, more = '') => ({ kind, label, more });

/** The pages in four groups. Only the one you are in is open. */
export const SETS = [
  ['Look', 'Wallpaper, dock, notch', ['look', 'dock', 'bar', 'notch', 'desk', 'windows']],
  ['This PC', 'Screen, sound, battery', ['screen', 'phone', 'sound', 'power', 'keys', 'print', 'tools']],
  ['You', 'Lwk, launcher, privacy', ['buddy', 'find', 'time', 'private', 'drive']],
  ['Safe and fresh', 'Updates, backups, disk', ['updates', 'backups', 'space', 'about', 'licenses']],
];

export const PLACES = [
  { id: 'look', name: 'Wallpaper and color', icon: 'M12 3a9 9 0 109 9 7 7 0 01-9-9z', about: 'The picture behind everything, and the glass in front of it.', groups: [
    // The small desktop on top of the page has these two beside it.
    ['Color', [
      own('color', 'Color', 'accent theme gold blue red pink purple silver maker'),
      one('icons', 'App icons', [['original', 'Original'], ['theme', 'In the theme']], 'As their makers drew them, or as lines and signs in the color you picked.'),
    ], 'above'],
    ['Wallpaper', [own('walls', 'Wallpaper', 'background picture photo video')]],
    ['', [
      on('live', 'The eclipse breathes, its stars twinkle, and now and then one falls. Over a picture gold dust drifts, and a video plays. It stands still on battery and behind a window that fills the screen.'),
      one('glass', 'Glass', [['bend', 'Bends'], ['frost', 'Frosted'], ['solid', 'Solid']], 'Bending looks best. Solid costs the least battery.'),
      on('halo', 'A soft light around the dock, the notch and windows.'),
      on('cursor_light', 'It follows the cursor over the glass.'),
      on('stars', 'Only with the eclipse as the wallpaper.'),
    ]],
    ['Your own', [own('shade', 'A color of your own', 'theme accent rainbow code'), own('looks', 'Your looks', 'theme maker save preset color glass wallpaper')]],
  ] },
  { id: 'dock', name: 'Dock', icon: 'M3 15h18v5H3zM7 17.5h.01M12 17.5h.01M17 17.5h.01', about: 'Right click an app in the dock to keep it there.', groups: [
    ['', [on('aside', 'A window that fills the screen gets all of it. The dock comes back at the lower edge.'), on('over_full', 'Videos and apps in full screen too. Never in games.'), on('peek', 'Rest the cursor on an app that is open. Pick one of its windows there, or close it.'), on('swell', 'They grow under the cursor.'), on('labels'), on('dots'), on('clock'), on('downloads', 'A folder at the end of the dock that opens over it.')]],
  ] },
  { id: 'bar', name: 'Menu bar', icon: 'M3 5h18v14H3zM3 9h18', about: '', groups: [
    ['', [on('top_bar'), on('title', 'The name of the window in front, instead of only the app.'), on('tray', 'Discord, Steam and others put one there.')]],
    ['Clock and battery', [on('date'), on('seconds'), on('twelve', '7:30 PM instead of 19:30.'), on('percent')]],
  ] },
  { id: 'notch', name: 'Notch', icon: 'M3 5h4c1 0 2 1 2 3s1 3 3 3 3-1 3-3 1-3 2-3h4', about: 'Move the cursor to it, and it opens.', groups: [
    ['', [on('notch'), on('auto_hide', 'It comes back when you touch the edge of the screen.')]],
    ['What it shows', [
      on('wave', 'While something plays.'),
      on('covers', 'Only for players that give an address and no picture.'),
      on('pops', 'The usual ones, drawn in the notch.'),
      on('notices'),
      on('quiet', 'Nothing pops up. It is all in the list later.'),
    ]],
    ['In games', [
      on('pads', 'Plug one in, or connect it with Bluetooth, and the notch says which one it is.'),
      on('gaming', 'While a game fills the screen, notifications wait, the screen stays on, and the PC gives everything it has. Afterwards all is as before.'),
      on('fps', 'How many pictures a second a game really shows, over games that fill the screen. Nothing is put into the game.'),
      one('fps_style', 'What it shows', [['number', 'The number'], ['line', 'With a line'], ['all', 'Everything']], 'The line dips when a game stutters. Everything adds the processor and the memory.'),
    ]],
    ['What it keeps', [on('clipboard', 'The last things you copied. Passwords from a vault are left out.'), on('offer', 'Copy the link of a video, a file or a torrent, and the notch asks whether LwkGet should have it.'), on('files', 'Drop files on the notch, and drag them out somewhere else.')]],
    ['Weather and GitHub', [
      on('today'),
      own('city', 'City for the weather', 'Asks open-meteo.com for it. Without a city nothing is asked.'),
      on('fahrenheit'),
      own('github', 'GitHub name', 'Shows your year in the color you picked. Only what is public.'),
      on('builds', 'When one is through, the notch says whether it passed. A click opens it.'),
    ]],
  ] },
  { id: 'desk', name: 'Desktop', icon: 'M3 4h18v12H3zM9 20h6M12 16v4', about: 'Cards that lie on the wallpaper, under all windows.', groups: [
    ['', [on('day'), on('calendar'), on('music'), on('battery'), on('cards_right')]],
  ] },
  { id: 'windows', name: 'Windows', icon: 'M4 5h12v10H4zM8 19h12V9', about: '', groups: [
    ['', [
      on('buttons_left', 'Like on a Mac.'),
      on('snap', 'Half of the screen at a side, all of it at the top.'),
      on('corners', 'Left shows all windows, right those of one app.'),
      on('stage', 'One app in the middle, the others small on the left.'),
      on('ring', 'Hold Control while you drag files: a ring opens at the cursor, and you let go on what they should be.'),
      on('pip', 'Picture in picture stays over everything.'),
      on('again', 'The ones that were open when the PC turned off.'),
    ]],
  ] },
  { id: 'keys', name: 'Keys and trackpad', icon: 'M3 7h18v10H3zM7 10h.01M11 10h.01M15 10h.01M8 14h8', about: '', groups: [
    ['Keyboard', [on('mac_keys', 'The Windows key does what Command does on a Mac.'), own('layouts', 'Languages', 'keyboard layout input urdu hindi arabic english')]],
    ['Trackpad', [own('touchpad', 'Trackpad', 'touchpad scrolling tap click speed natural')]],
    ['Mouse', [own('mouse', 'Mouse', 'scrolling speed left handed natural')]],
  ] },
  { id: 'screen', name: 'Screen and night light', icon: 'M3 4h18v12H3zM9 20h6', about: '', groups: [
    ['Screens', [act('A second screen or a TV', 'Choose', 'screens', 'Beside this one, the same picture, or only one of them.')]],
    ['Easier to see', [
      own('size', 'Size of everything', 'scale larger text bigger font zoom resolution small'),
      on('calm', 'Nothing glides or hops. What opens is there at once.'),
      { kind: 'fact', label: 'Magnifier', more: 'Control, Windows and plus makes everything larger around the cursor. Minus and zero go back.' },
      { kind: 'fact', label: 'Read aloud', more: 'Mark some text, then press Windows, Shift and 0. The same keys stop it. The voice sounds like a robot, and nothing leaves this PC.' },
    ]],
    ['Night light', [
      one('night', 'Warmer colors', [['off', 'Off'], ['evening', 'In the evening'], ['always', 'Always']], 'Less blue light, easier on the eyes.'),
      own('hours', 'Evening', 'night light from until hours time'),
      own('warmth', 'How warm', 'night light temperature color'),
    ]],
  ] },
  { id: 'phone', name: 'Phone', icon: 'M8 3h8a1 1 0 011 1v16a1 1 0 01-1 1H8a1 1 0 01-1-1V4a1 1 0 011-1zM11 18h2', about: 'An Android phone in the same Wi-Fi. Nothing goes over the internet.', groups: [
    ['', [on('phone', 'Messages, files and its battery in the notch. Switched off, nothing looks for a phone.'), own('phones', 'Your phone', 'link pair android kde connect ring find lost unlink')]],
    ['What they share', [
      { ...on('phone_notes', 'They drop from the notch, and you can answer there. Which apps, you pick in KDE Connect on the phone.'), label: 'Notifications and calls' },
      { ...on('phone_clip', 'What you copy here is on the phone at once. From the phone it takes one tap.'), label: 'Copy and paste' },
      { ...on('phone_files', 'They land in Downloads.'), label: 'Files' },
      { ...on('phone_pause', 'And go on afterwards.'), label: 'Pause the music when it rings' },
      { ...on('phone_pad', 'In KDE Connect on the phone, under Remote input. Off, so that nobody does it by accident.'), label: 'Use the phone as touchpad and keyboard' },
    ]],
    ['Its screen in a window', [
      own('mirror', 'Its screen', 'mirror mirroring cast scrcpy control mouse keyboard usb debugging developer wireless cable'),
      { ...on('phone_sound', 'Android 11 and newer.'), label: 'Its sound comes along' },
      { ...on('phone_dark', 'It saves battery, and nobody looks over your shoulder.'), label: 'The phone itself goes dark meanwhile' },
      { kind: 'fact', label: 'In the window', more: 'Click, swipe and scroll with the mouse or trackpad, and type with the keyboard. The right button goes back, the middle one goes home. What you copy on one side is there on the other.' },
      { kind: 'fact', label: 'What stays black', more: 'Banking apps and films hide themselves from every screen recording, so they are black here too.' },
    ]],
  ] },
  { id: 'power', name: 'Battery and lock', icon: 'M4 8h13v8H4zM20 11v2M8 11v2', about: '', groups: [
    ['Power', [one('power', 'Mode', [['quiet', 'Quiet'], ['normal', 'Normal'], ['fast', 'Fast']], 'Quiet makes the battery last. Fast is for games and big jobs.'), on('full', 'While it is plugged in nothing is held back, whatever the mode says. It gets warmer and the fan is louder. On battery the mode counts again.')]],
    ['Battery', [own('charge', 'Charge up to', 'battery health care limit stop charging last longer'), own('slept', 'The last sleep', 'sleep standby battery used'), on('history', 'The last month in LwkMonitor, under History. It stays on this PC. Switched off, it is deleted.')]],
    ['When you are away', [
      one('rest', 'Screen goes dark after', [['2', '2'], ['5', '5'], ['10', '10'], ['20', '20'], ['30', '30 min'], ['0', 'Never']], 'Never during a video. After twice that long it sleeps, but only on battery.'),
      on('lock', 'Asks for it when you come back.'),
      act('Lock it now', 'Lock', 'lock', 'Or press Control, Windows and Q.'),
    ]],
  ] },
  { id: 'sound', name: 'Sound and pictures', icon: 'M4 9h4l5-4v14l-5-4H4zM17 9a4 4 0 010 6', about: 'How loud, which speaker and which microphone is in the menu bar.', groups: [
    ['', [on('sounds', 'When something is plugged in, saved or done.')]],
    ['Screenshots and recordings', [
      on('shot_copy', 'They are always saved in Pictures, Screenshots.'),
      { ...on('record_sound'), label: 'Record what the PC plays' },
      { ...on('record_mic'), label: 'Record the microphone too' },
    ]],
  ] },
  { id: 'print', name: 'Printers', icon: 'M7 9V4h10v5M5 9h14v8h-3M8 17H5V9M8 14h8v6H8z', about: 'Printers in your network or on the cable are found by themselves.', groups: [
    ['', [own('printers', 'Printers', 'printer paper test page')]],
  ] },
  { id: 'tools', name: 'Downloads, files and games', icon: 'M4 7h7v7H4zM14 4h6v6h-6zM14 14h6v6h-6z', about: 'The apps that came with LwkOS. Each one has its own settings inside.', groups: [
    ['', [
      act('LwkGet', 'Open', 'lwkget', 'Downloads: how fast, where to, the button for your browser, and files from others in this Wi-Fi.'),
      act('LwkTurn', 'Open', 'lwkturn', 'Turns files into other files. Its own presets, and folders it watches.'),
      act('LwkPaper', 'Open', 'lwkpaper', 'Reads and changes PDFs, and signs them.'),
      act('LwkPlay', 'Open', 'lwkplay', 'All your games on one shelf.'),
    ]]] },
  { id: 'find', name: 'Launcher', icon: 'M11 5a6 6 0 100 12 6 6 0 000-12zM16 16l4 4', about: 'It finds apps, projects and settings, and it can calculate.', groups: [
    ['', [on('find_projects'), own('projects', 'Where your projects are', 'folders code github')]],
  ] },
  { id: 'buddy', name: 'Lwk, the buddy', icon: 'M12 4a7 7 0 00-7 7v7h14v-7a7 7 0 00-7-7zM9 13h.01M15 13h.01', about: 'He has settings of his own, for how often he talks and what he may see.', groups: [
    ['', [
      on('buddy'),
      act('His brain', 'Choose', 'mind', 'Gemini for free, or your own Claude Code.'),
      act('His ears', 'Open', 'voice', 'Talking to him, and the words that wake him.'),
      act('Outfits and pets', 'Open', 'outfits'),
      act('Shortcuts', 'Open', 'shortcuts', 'One word, many things at once.'),
      act('Everything else', 'Open', 'settings'),
      act('The tour', 'Start', 'tour', 'He shows you around once more.'),
    ]],
  ] },
  { id: 'private', name: 'Privacy', icon: 'M12 3l8 3v6c0 5-3.5 8-8 9-4.5-1-8-4-8-9V6z', about: 'LwkOS has no account, and nothing is counted or sent home.', groups: [
    ['', [on('watch', 'Gold in the menu bar, with the name of the app.')]],
    ['What apps may do', [
      own('allowed', 'App permissions', 'camera microphone internet files sandbox allow block flatpak'),
      { kind: 'fact', label: 'When it counts', more: 'An app that is open follows the next time you start it. Gold is allowed. A file you pick yourself in its window always opens.' },
      { kind: 'fact', label: 'Android apps', more: 'Android asks you itself, the first time an app wants something. Hold the app there to change it.' },
    ]],
    ['What goes to the internet, and when', [
      { kind: 'fact', label: 'The weather', more: 'The place you typed, to open-meteo.com. Nothing until there is one.' },
      { kind: 'fact', label: 'Your year on GitHub and your builds', more: 'The name you typed, to github.com and api.github.com. Nothing until there is one.' },
      { kind: 'fact', label: 'Album covers', more: 'Fetched from the address the player gives. The switch is on the page of the notch.' },
      { kind: 'fact', label: 'Google Drive', more: 'Only if you connect it. This PC talks to Google directly, with a key that is yours.' },
      { kind: 'fact', label: 'Updates', more: 'Once a day the lists of Debian are fetched. The switch is on the page of the updates.' },
      { kind: 'fact', label: 'LwkStore', more: 'Fetches the list of all apps. Searching stays on this PC.' },
      { kind: 'fact', label: 'Windows and Android apps', more: 'What runs them is fetched when you open the first one: Wine from Flathub, Waydroid from Debian, and its Android from the makers of Waydroid.' },
      { kind: 'fact', label: 'The buddy', more: 'What you write to him goes to the brain you picked. Without a brain nothing goes anywhere. What you say out loud is turned into words on this PC.' },
    ]],
    ['Firewall', [{ kind: 'fact', label: 'Always on', more: 'Nobody from outside gets in unless this PC asked first.' }]],
  ] },
  { id: 'time', name: 'Time', icon: 'M12 4a8 8 0 100 16 8 8 0 000-16zM12 8v4l3 2', about: '', groups: [
    ['', [own('now', 'Right now', 'date day clock'), own('zone', 'Time zone', 'clock city region')]],
  ] },
  { id: 'updates', name: 'Updates', icon: 'M20 11a8 8 0 10-2.3 6.3M20 5v6h-6', about: 'Before each update LwkOS keeps a copy of the system, so that you can go back.', groups: [
    ['', [own('news', 'Updates of the system', 'update upgrade debian security new version')]],
    ['As it was before', [own('older', 'Older copies', 'undo an update go back snapshot restore roll back')]],
    ['', [
      act('Updates of your apps', 'Open', 'lwkstore', 'What came from LwkStore is updated there.'),
      { kind: 'fact', label: 'If LwkOS ever does not start', more: 'Hold Escape while the PC turns on, and pick Repair LwkOS.' },
      { kind: 'fact', label: 'LwkOS itself', more: 'These updates come from Debian. New versions of LwkOS are not offered here yet.' },
    ]],
  ] },
  { id: 'backups', name: 'Backups', icon: 'M4 6h16v5H4zM4 13h16v5H4zM7 8.5h.01M7 15.5h.01', about: 'A second copy of your files, on a disk you can unplug.', groups: [
    ['', [own('backup', 'Copies of your files', 'backup time machine save external drive usb how often every day week')]],
    ['Getting something back', [own('copies', 'Look into the copies', 'restore older version deleted file')]],
    ['Older versions of your files', [own('versions', 'Keep one every', 'file history versions deleted undo snapshot hourly how often')]],
    ['', [
      { kind: 'fact', label: 'What is copied', more: 'Everything in your home folder, also settings. Not the trash, and not apps from LwkStore, which can be fetched again.' },
      { kind: 'fact', label: 'Not locked', more: 'Whoever has the disk can read the copies, so keep it somewhere safe.' },
    ]],
  ] },
  { id: 'drive', name: 'Google Drive', icon: 'M7 18a4 4 0 01-.6-7.9A6 6 0 0118 9a4.5 4.5 0 01-.5 9z', about: 'Your Drive as a folder, like every other one.', groups: [
    ['', [own('drive', 'Google Drive', 'cloud online storage sync account gmail docs')]],
    ['How it works', [
      { kind: 'fact', label: 'Files come when you open them', more: 'So it takes no room for what you never use. What you opened lately stays here, up to 2 GB, and is quick the next time.' },
      { kind: 'fact', label: 'Google Docs', more: 'Open in the browser, because they only exist there.' },
      { kind: 'fact', label: 'Without the internet', more: 'The folder is away until you are online again. What you saved shortly before is sent then.' },
    ]],
  ] },
  { id: 'space', name: 'Room on the disk', icon: 'M4 7c0-1.7 3.6-3 8-3s8 1.3 8 3v10c0 1.7-3.6 3-8 3s-8-1.3-8-3zM4 7c0 1.7 3.6 3 8 3s8-1.3 8-3M4 12c0 1.7 3.6 3 8 3s8-1.3 8-3', about: 'What takes it up, and what of it can go. Nothing goes before you say so.', groups: [
    ['', [own('used', 'What takes it up', 'storage space disk full size folders')]],
    ['What can go', [own('tidy', 'Clean up', 'trash junk cache thumbnails old installers free up space')]],
    ['The largest files', [own('large', 'Large files', 'big videos biggest')]],
  ] },
  { id: 'about', name: 'About', icon: 'M12 4a8 8 0 100 16 8 8 0 000-16zM12 11v5M12 8h.01', about: '', groups: [
    ['', [own('about', 'About this PC', 'version processor memory disk graphics kernel')]],
    ['', [
      act('What is running', 'Open', 'lwkmonitor', 'LwkMonitor shows it live.'),
      act('Test drive', 'Start', 'drive', 'Moves everything for ten seconds and measures how smooth it is.'),
      { kind: 'reset', label: 'Start over', more: 'All switches as they were on the first day. Your files, apps and the buddy stay.' },
    ]],
  ] },
  { id: 'licenses', name: 'Licenses', icon: 'M6 3h9l4 4v14H6zM14 3v5h5M9 12h7M9 16h5', about: 'LwkOS is free and open source, and so is what it stands on.', groups: [
    ['', [
      { kind: 'credit', label: 'LwkOS', more: 'Made by LwkMoon. MIT, LwkGlass is under the GPL 2 or later.', text: 'lwkshell', home: 'https://github.com/LwkMoon/LwkOS' },
      { kind: 'credit', label: 'Small pieces in the Lwk apps', more: 'Libraries for Rust, with the terms of each one.', text: 'parts', home: '' },
      { kind: 'credit', label: 'Everything that is installed', more: 'The terms of every single package, in a folder each.', text: 'all', home: '' },
    ]],
    ...OTHERS.map(([name, list]) => [name, list.map(([label, what, terms, text, home]) => ({ kind: 'credit', label, more: `${what}. ${terms}.`, text, home }))]),
    ['', [{ kind: 'fact', label: 'The source code', more: 'That of LwkOS is on GitHub. That of every Debian package is at sources.debian.org, and apt source gets it too.' }]],
  ] },
];

/** `2027-01-03_14-05` for people. */
export function day(id) {
  const [, y, m, d, h, min] = /^(\d{4})-(\d\d)-(\d\d)_(\d\d)-(\d\d)/.exec(id) ?? [];
  if (!y) return id;
  return `${Number(d)} ${['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'][m - 1]}, ${h}:${min}`;
}

/** Colors to start from. The first is the one LwkOS comes with. */
export const INKS = [['Gold Moon', ''], ['Harvest moon', '#f0803c'], ['Blood moon', '#e8594f'], ['Rose moon', '#f08bb4'], ['Violet hour', '#a98bff'], ['Blue hour', '#6fa8ff'], ['Silver', '#c9cdd6']];

/** A color of the rainbow that looks good on black: 0 and 360 are red. */
export function rainbow(turn) {
  const h = ((turn % 360) + 360) % 360, s = 0.86, l = 0.68, a = s * Math.min(l, 1 - l);
  const part = (n) => { const k = (n + h / 30) % 12; return Math.round(255 * (l - a * Math.max(-1, Math.min(k - 3, 9 - k, 1)))).toString(16).padStart(2, '0'); };
  return `#${part(0)}${part(8)}${part(4)}`;
}

/** Where a color lies in the rainbow, or null for a gray one. */
export function turnOf(hex) {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255), most = Math.max(r, g, b), d = most - Math.min(r, g, b);
  if (!(d > 0.02)) return null;
  const h = most === r ? ((g - b) / d) % 6 : most === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return Math.round((h * 60 + 360) % 360);
}

/** What an app may do, in a sentence. Files are named, the rest speaks for itself. */
export function told(app, names) {
  const on = app.may.filter((m) => m.on), off = app.may.filter((m) => !m.on);
  const list = (all) => all.map((m) => (m.what === 'files' && m.more ? m.more : names[m.what].toLowerCase())).join(', ');
  if (!on.length) return 'All of it is switched off.';
  return `May use: ${list(on)}.${off.length ? ` Not: ${list(off)}.` : ''}`;
}

/** How long ago something was, from seconds. */
export const ago = (then, now) => now - then < 90 ? 'just now' : `${long(now - then).split(',')[0]} ago`;

/** Every row, with the page it is on. */
export const rows = () => PLACES.flatMap((p) => p.groups.flatMap(([group, list]) => list.map((row) => ({ ...row, place: p, group }))));

/** Rows that have all the words in their name, explanation, group or page. The name counts most. */
export function find(text, label) {
  const words = text.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return [];
  const rated = rows().map((row) => {
    const name = (label(row) ?? '').toLowerCase();
    const rest = `${row.more} ${row.group} ${row.place.name} ${(row.options ?? []).map((o) => o[1]).join(' ')}`.toLowerCase();
    let points = 0;
    for (const w of words) {
      if (name.split(/[\s,]+/).some((n) => n.startsWith(w))) points += 3;
      else if (name.includes(w)) points += 2;
      else if (rest.includes(w)) points += 1;
      else return null;
    }
    return { row, points };
  });
  return rated.filter(Boolean).sort((a, b) => b.points - a.points).map((r) => r.row);
}

/** 16 GB, 238 GB. Memory counts in 1024, disks in 1000, like on their boxes. */
export function room(bytes, step = 1000) {
  if (!bytes) return '';
  const gb = bytes / step ** 3;
  return gb < 1 ? `${Math.round(bytes / step ** 2)} MB` : `${gb < 10 ? gb.toFixed(1).replace('.0', '') : Math.round(gb)} GB`;
}

/** "2 days, 3 hours", "12 minutes". */
export function long(seconds) {
  const say = (n, word) => (n ? `${n} ${word}${n === 1 ? '' : 's'}` : '');
  const d = Math.floor(seconds / 86400), h = Math.floor(seconds / 3600) % 24, m = Math.floor(seconds / 60) % 60;
  return [say(d, 'day'), say(h, 'hour'), d ? '' : say(m, 'minute')].filter(Boolean).slice(0, 2).join(', ') || 'a moment';
}

/** 7:30, 0730 and 19.30 are fine too. Null when it is no time. */
export function hour(text) {
  const m = text.trim().match(/^(\d{1,2})[:.]?(\d{2})?$/) ?? text.trim().match(/^(\d{2})(\d{2})$/);
  if (!m || +m[1] > 23 || +(m[2] ?? 0) > 59) return null;
  return `${m[1].padStart(2, '0')}:${m[2] ?? '00'}`;
}
