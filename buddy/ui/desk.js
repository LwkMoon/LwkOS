// The words that turn something on or off in LwkOS itself. No brain needed, and nothing is clicked: he tells the
// desktop, which is fast and always hits.

/** Every switch, and what people call it. tests/tour.test.js knows if one is missing. */
export const NAMES = {
  cursor_light: ['light under the cursor', 'cursor light', 'light under the mouse'],
  halo: ['halo', 'gold halo'],
  stars: ['stars', 'stars around the eclipse'],
  live: ['living wallpaper', 'live wallpaper', 'moving wallpaper'],
  calm: ['less motion', 'reduce motion', 'calm mode'],
  again: ['open apps again', 'reopening', 'open my apps after a restart'],
  mac_keys: ['mac keys', 'keys like on a mac', 'command keys'],
  buttons_left: ['buttons on the left', 'window buttons on the left'],
  corners: ['hot corners', 'lower corners', 'corners'],
  aside: ['dock out of the way', 'hide the dock', 'dock hiding', 'hiding dock'],
  swell: ['swelling icons', 'magnification', 'swelling'],
  labels: ['names over the icons', 'icon names', 'labels'],
  dots: ['dots', 'dots under open apps', 'dots under apps'],
  clock: ['clock in the dock', 'dock clock'],
  downloads: ['downloads in the dock', 'downloads stack', 'downloads'],
  top_bar: ['menu bar', 'top bar', 'bar at the top'],
  title: ['window title', 'title'],
  date: ['date'],
  percent: ['battery percentage', 'battery percent', 'percentage'],
  seconds: ['seconds'],
  twelve: ['am and pm', 'am pm', '12 hour clock', 'twelve hour clock'],
  tray: ['app icons', 'icons of apps', 'tray'],
  watch: ['camera light', 'microphone light', 'light for camera and microphone'],
  notch: ['notch'],
  wave: ['moving bars', 'music bars', 'wave'],
  covers: ['album covers', 'covers'],
  clipboard: ['clipboard history', 'clipboard'],
  ring: ['converter ring', 'file ring', 'ring for files'],
  offer: ['download offers', 'download offer', 'clipboard watcher'],
  files: ['shelf', 'file shelf', 'shelf for files'],
  today: ['weather and github', 'weather in the notch', 'github in the notch', 'contribution graph', 'contributions'],
  builds: ['build notifications', 'build pop-ups', 'build popups', 'github builds', 'builds on github', 'tell me about builds'],
  over_full: ['dock in full screen', 'dock over full screen', 'dock in fullscreen', 'dock over videos'],
  peek: ['windows on hover', 'open windows on hover', 'window list in the dock', 'hover card', 'window previews'],
  fahrenheit: ['fahrenheit'],
  pops: ['volume pop-ups', 'sound pop-ups', 'pop-ups'],
  notices: ['notification pop-ups', 'notifications pop-ups', 'notifications'],
  quiet: ['do not disturb', 'dnd', 'don\'t disturb'],
  auto_hide: ['hide the notch behind windows', 'notch hiding', 'auto hide'],
  buddy: ['buddy', 'yourself'],
  day: ['clock on the desktop', 'weather on the desktop', 'desktop clock'],
  calendar: ['calendar on the desktop', 'calendar card', 'desktop calendar'],
  music: ['music on the desktop', 'music card'],
  battery: ['battery on the desktop', 'battery card'],
  cards_right: ['cards on the right', 'widgets on the right'],
  lock: ['password after a break', 'automatic locking'],
  sounds: ['sounds', 'system sounds', 'sound effects'],
  full: ['full power on the charger', 'full power when plugged in', 'full performance when plugged in'],
  history: ['history of battery and internet', 'battery history', 'internet history'],
  find_projects: ['projects in the launcher', 'projects'],
  snap: ['snapping', 'snap windows', 'window snapping'],
  stage: ['stage manager', 'stage'],
  phone: ['phone', 'phone link', 'link to my phone'],
  pads: ['controllers', 'controller', 'gamepad', 'joystick'],
  gaming: ['game mode', 'gaming mode'],
  fps: ['fps', 'fps counter', 'fps in games', 'frame counter', 'frames per second'],
  pip: ['small videos in the corner', 'automatic picture in picture', 'picture in picture'],
  shot_copy: ['copy screenshots', 'copying screenshots'],
};
const SWITCH = new Map(Object.entries(NAMES).flatMap(([id, names]) => names.map((n) => [n, id])));

const SIDES = { 'side by side': 'beside', beside: 'beside', extend: 'beside', 'the same': 'same', same: 'same', mirror: 'same', duplicate: 'same' };
// The same colors as in LwkSettings.
const COLORS = { gold: 'moon', orange: '#f0803c', red: '#e8594f', pink: '#f08bb4', rose: '#f08bb4', purple: '#a98bff', violet: '#a98bff', blue: '#6fa8ff', silver: '#c9cdd6', grey: '#c9cdd6', gray: '#c9cdd6' };
const act = (say, ...words) => ({ type: 'desk', words, say });

/** What you want from the desktop: { words: for `lwk`, say, name }, or null. Gets it lowercase and without an end. */
export function deskWant(t) {
  let m;
  if ((m = t.match(/^(?:turn|switch) (on|off) (?:the |my )?(?:auto(?:matic)? )?night ?(?:light|mode|shift)$/) ?? t.match(/^(?:turn|switch) (?:the |my )?night ?(?:light|mode|shift) (on|off)$/) ?? t.match(/^night ?(?:light|mode|shift) (on|off)$/))) return act(m[1] === 'on' ? 'nightOn' : 'nightOff', 'night', m[1] === 'on' ? 'always' : 'off');
  if (/^(?:turn on |set )?(?:the )?night ?(?:light|mode|shift) (?:in the evening|at night|every evening|automatic(?:ally)?)$/.test(t)) return act('nightEvening', 'night', 'evening');
  if ((m = t.match(/^(?:turn|switch) (on|off) (?:the |my )?(.+)$/) ?? t.match(/^(enable|disable) (?:the |my )?(.+)$/)) || (m = t.match(/^(?:turn|switch) (?:the |my )?(.+) (on|off)$/))) {
    const [state, name] = /^(?:on|off|enable|disable)$/.test(m[1]) ? [m[1], m[2]] : [m[2], m[1]];
    // His ears lose the last letter now and then: "turn on second".
    const id = SWITCH.get(name) ?? SWITCH.get(`${name}s`), on = state === 'on' || state === 'enable';
    return id ? { ...act(on ? 'switchOn' : 'switchOff', on ? 'on' : 'off', id), name } : null;
  }
  if (/^(?:open |show )?(?:the )?(?:lwk|app) ?store$/.test(t)) return act('done', 'store', '');
  if ((m = t.match(/^(?:install|download) (?:the )?(?:app )?(.{2,40}?)(?: app| for me)?$/)) && !/\b(?:file|video|song|movie|update|updates)\b/.test(m[1])) return act('store', 'store', m[1]);
  if (/^(?:open |show )(?:me )?(?:the |my |all )*(?:lwk ?play|games?|game library|game shelf)$|^what games do i have$/.test(t)) return act('done', 'play');
  if (/^(?:open |show )(?:me )?(?:the |my |a )?(?:lwk ?turn|(?:file )?converter)$|^(?:convert|turn) (?:a|some|my) (?:file|files|picture|pictures|video|song)(?: into something else)?$/.test(t)) return act('done', 'turn');
  if (/^(?:open |show )(?:me )?(?:the |my |a )?(?:lwk ?paper|pdf (?:editor|reader))$|^(?:edit|sign|fill in|fill out|merge|split|open) (?:a|my|some|this) pdfs?$/.test(t)) return act('done', 'paper');
  if (/^(?:open |show )(?:me )?(?:the |my )?(?:lwk ?get|downloader|download manager)$/.test(t)) return act('done', 'get');
  if (/^lock(?: (?:the |my |this )?(?:pc|computer|laptop|screen))?$/.test(t)) return act('done', 'lock');
  if (/^(?:turn on |start )?(?:the )?(?:battery saver|power saver|power saving|low power)(?: mode)?(?: on)?$|^save (?:my |the )?(?:battery|power)$/.test(t)) return act('powerQuiet', 'power', 'quiet');
  if (/^(?:turn on |start )?(?:the )?(?:performance|full power|high performance)(?: mode)?(?: on)?$|^full power$/.test(t)) return act('powerFast', 'power', 'fast');
  if (/^(?:turn off (?:the )?(?:battery saver|power saver|performance)(?: mode)?|normal power(?: mode)?)$/.test(t)) return act('powerNormal', 'power', 'normal');
  if (/^(?:do not|don't) disturb(?: me)?$/.test(t)) return { ...act('switchOn', 'on', 'quiet'), name: 'do not disturb' };
  if ((m = t.match(/^(?:make |set )?(?:the )?(?:screen |brightness )?(brighter|darker|dimmer)$/) ?? t.match(/^(?:turn )?(?:the )?brightness (up|down)$/))) return act('lit', /brighter|up/.test(m[1]) ? 'brighter' : 'darker');
  // The phone. "Find my phone" is for when it lies under the sofa.
  if (/^(?:ring|find|call|locate)(?: my| the)? phone$|^where(?:'s| is) my phone$|^make my phone ring$/.test(t)) return act('phoneRings', 'phone', 'ring');
  if (/^(?:mirror|show|open|control|cast)(?: me)? (?:my|the) phone(?:'?s)?(?: screen)?(?: here| on (?:the|my|this) (?:desktop|pc|computer|laptop|screen))?$|^(?:phone|screen) mirroring$/.test(t)) return act('phoneScreen', 'phone', 'screen');
  if (/^(?:send|paste|copy) (?:this|that|it|what i copied) to my phone$|^paste to (?:my )?phone$/.test(t)) return act('phonePaste', 'phone', 'paste');
  if (/^(?:send|share)(?: a| some| my)? files?(?: to| with) my phone$/.test(t)) return act('done', 'phone', 'files');
  if (/^(?:link|connect|pair)(?: to| with)? my phone$/.test(t)) return act('phoneLink', 'settings', 'phone');
  if (/^(?:record|film)(?: my| the)? screen$|^(?:start a |start )?(?:screen )?recording$/.test(t)) return act('deskRecord', 'record');
  if (/^stop (?:the )?recording$/.test(t)) return act('done', 'record');
  if (/^(?:pick|get|copy) (?:a|the|me a) colou?r(?: from (?:the|my) screen)?$|^colou?r picker$/.test(t)) return act('deskColor', 'color');
  if (/^(?:copy|read|get|grab) (?:the |some )?text (?:from|on|off) (?:the|my|this) (?:screen|picture|image|video)$/.test(t)) return act('deskText', 'text');
  if (/^(?:open |show )?(?:the )?emojis?(?: picker)?$/.test(t)) return act('done', 'emoji');
  if (/^(?:open |show )(?:me )?(?:the )?(?:all )?switches$/.test(t)) return act('done', 'switches');
  if (/^(?:(?:open |show )(?:me )?(?:the )?(?:all )?(?:lwk ?|pc |system )?settings|lwk ?settings)$/.test(t)) return act('done', 'settings');
  if (/^(?:change |set )(?:my |the )?(?:keyboard(?: language| layout)?|time ?zone|trackpad|touchpad)$/.test(t)) return act('done', 'settings');
  if (/^(?:open |show )(?:the )?launcher$/.test(t)) return act('done', 'launcher');
  if (/^mute (?:my |the )?mic(?:rophone)?$/.test(t)) return act('done', 'mic');
  if ((m = t.match(/^(?:make |set )?(?:the )?glass(?: to)? (bend(?:ing|y)?|frost(?:ed|y)?|solid)$/))) return act('done', 'glass', m[1].startsWith('b') ? 'bend' : m[1].startsWith('f') ? 'frost' : 'solid');
  if ((m = t.match(/^(?:make |turn |set |change )(?:lwkos|everything|the (?:theme|color|colour|accent)|my (?:theme|color|colour))(?: to)? (gold|orange|red|pink|rose|purple|violet|blue|silver|grey|gray)$/))) return act('done', 'color', COLORS[m[1]]);
  if (/^(?:use |show |give me )?(?:the )?(?:gold(?:en)?|themed?|matching) (?:app )?icons$/.test(t)) return act('done', 'icons', 'theme');
  if (/^(?:use |show |give me )?(?:the )?(?:original|normal) (?:app )?icons(?: back)?$/.test(t)) return act('done', 'icons', 'original');
  if ((m = t.match(/^(?:set |change )?(?:my |the )?(?:weather )?(?:city|weather)(?: to| for| is) ([a-z\u00c0-\u024f' -]{2,40})$/))) return { ...act('deskCity', 'weather', m[1]), name: m[1] };
  if ((m = t.match(/^(?:make |put |show )?(?:the |my )?(?:second screen|screens|tv|other screen)(?: show)? (side by side|beside|extend|the same|same|mirror|duplicate)$/) ?? t.match(/^(mirror|extend|duplicate) (?:my|the) screens?$/))) return act('done', 'screens', SIDES[m[1]]);
  return null;
}

/** His brain may ask for these, but turning off what protects you takes your own words. */
export const allowed = (w) => !(w.words[0] === 'off' && ['watch', 'buddy'].includes(w.words[1]));
