// What an app may reach, in plain words, from what flatpak knows about it.
const FOLDERS = {
  host: 'all your files', home: 'everything in your home folder', 'host-etc': 'the settings of the system', 'host-os': 'the programs of the system',
  'xdg-download': 'your downloads', 'xdg-documents': 'your documents', 'xdg-pictures': 'your pictures', 'xdg-music': 'your music', 'xdg-videos': 'your videos', 'xdg-desktop': 'your desktop',
};

function parts(text) {
  const all = {};
  let section = '';
  for (const line of String(text ?? '').split('\n').map((l) => l.trim())) {
    if (/^\[.+\]$/.test(line)) section = line.slice(1, -1);
    else if (line.includes('=')) all[`${section}/${line.slice(0, line.indexOf('='))}`] = line.slice(line.indexOf('=') + 1).split(';').filter(Boolean);
  }
  return all;
}

/** A list of { text, wide }. Wide is what deserves a second thought. */
export function reach(text) {
  // From the maker, and not in a box.
  if (text === null) return [{ text: 'Not in a box: it can reach what you can reach', wide: true }, { text: 'Comes straight from its maker', wide: false }];
  // It says so itself.
  if (Array.isArray(text)) return text.map((t) => ({ text: t, wide: false }));
  const all = parts(text), has = (key, word) => (all[`Context/${key}`] ?? []).includes(word), list = [];
  const files = (all['Context/filesystems'] ?? []).filter((f) => !f.startsWith('!'));
  for (const file of files) {
    const [place, how] = file.split(':'), name = FOLDERS[place];
    if (name) list.push({ text: `${how === 'ro' ? 'Can read' : 'Can read and change'} ${name}`, wide: ['host', 'home'].includes(place) });
    else if (/^(~|\/|xdg-(?!run|config|cache|data))/.test(place)) list.push({ text: `${how === 'ro' ? 'Can read' : 'Can read and change'} ${place.replace(/^xdg-/, '')}`, wide: false });
  }
  if (!list.length) list.push({ text: 'Only gets files that you pick', wide: false });
  list.push(has('shared', 'network') ? { text: 'Uses the internet', wide: false } : { text: 'Has no internet', wide: false });
  if (has('devices', 'all')) list.push({ text: 'Can use the camera, controllers and other devices', wide: true });
  else if (has('devices', 'input')) list.push({ text: 'Can use controllers', wide: false });
  if (has('sockets', 'pulseaudio')) list.push({ text: 'Plays sound, and could listen to the microphone', wide: false });
  if (has('sockets', 'x11') && !has('sockets', 'wayland') && !has('sockets', 'fallback-x11')) list.push({ text: 'Older kind of app, could see what is typed into others like it', wide: true });
  if (has('sockets', 'system-bus') || has('sockets', 'session-bus')) list.push({ text: 'Can talk to every other app', wide: true });
  if ((all['Session Bus Policy/org.freedesktop.Flatpak'] ?? []).includes('talk')) list.push({ text: 'Can leave its box and run any program', wide: true });
  return list;
}
