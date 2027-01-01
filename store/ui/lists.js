// What is on the front page, and what the kinds of apps are called.
export const PICKS = [
  ['Start here', ['lwk.maker.opera-gx-stable', 'com.discordapp.Discord', 'com.spotify.Client', 'lwk.maker.claude-desktop', 'lwk.maker.code', 'org.mozilla.firefox', 'com.google.Chrome', 'org.videolan.VLC', 'org.localsend.localsend_app']],
  ['Play', ['com.valvesoftware.Steam', 'org.prismlauncher.PrismLauncher', 'com.heroicgameslauncher.hgl', 'net.lutris.Lutris', 'org.vinegarhq.Sober', 'com.usebottles.bottles']],
  ['Talk', ['org.telegram.desktop', 'org.signal.Signal', 'us.zoom.Zoom', 'com.slack.Slack', 'com.rtosta.zapzap', 'org.mozilla.Thunderbird']],
  ['Make', ['com.obsproject.Studio', 'org.kde.kdenlive', 'org.blender.Blender', 'org.gimp.GIMP', 'org.kde.krita', 'org.inkscape.Inkscape', 'org.audacityteam.Audacity', 'org.godotengine.Godot']],
  ['Write software', ['lwk.maker.build-essential', 'com.jetbrains.IntelliJ-IDEA-Community', 'com.google.AndroidStudio', 'io.github.shiftey.Desktop', 'com.getpostman.Postman', 'org.sqlitebrowser.sqlitebrowser']],
  ['Study and work', ['org.libreoffice.LibreOffice', 'org.onlyoffice.desktopeditors', 'md.obsidian.Obsidian', 'net.ankiweb.Anki', 'org.kde.okular', 'com.bitwarden.desktop']],
];
export const LIKED = PICKS.flatMap((p) => p[1]);

export const KINDS = [
  ['Game', 'Games'], ['AudioVideo', 'Music and video'], ['Graphics', 'Pictures and design'], ['Network', 'Internet'],
  ['Office', 'Office'], ['Education', 'Learning'], ['Development', 'Making software'], ['Science', 'Science'], ['Utility', 'Handy things'], ['System', 'System'],
];

/** 1536 becomes "1.5 kB". */
export function size(bytes) {
  if (bytes == null) return '';
  const names = ['B', 'kB', 'MB', 'GB', 'TB'];
  let i = 0, n = bytes;
  while (n >= 999.5 && i < 4) { n /= 1000; i++; }
  return `${n >= 100 || i === 0 ? Math.round(n) : n.toFixed(1)} ${names[i]}`;
}

/** "598.8 MB" becomes a number. What flatpak says is meant for people. */
export function bytes(said) {
  const m = String(said).match(/([\d.,]+)\s*(bytes|[kMGT]?i?B)/i);
  if (!m) return null;
  const up = { k: 1, m: 2, g: 3, t: 4 }[m[2][0].toLowerCase()] ?? 0;
  return Number(m[1].replace(',', '.')) * (m[2].includes('i') ? 1024 : 1000) ** (m[2].toLowerCase() === 'bytes' ? 0 : up);
}

/** What the button of an app says, and whether it can be pressed. */
export function button(id, has, news, job) {
  if (job && (job.state === 'waits' || job.state === 'runs')) {
    // Others work for the whole PC and cannot be stopped halfway.
    if (id.startsWith('lwk.maker.') && job.state === 'runs') return { word: job.what === 'remove' ? 'Removing' : `${Math.floor(job.percent)}%`, does: null, part: job.percent };
    if (job.what === 'remove') return { word: 'Removing', does: null };
    const word = job.state === 'waits' ? 'Waits' : job.percent >= 100 ? 'Almost' : `${Math.floor(job.percent)}%`;
    return { word, does: 'stop', part: job.percent };
  }
  if (!has) return { word: 'Get', does: 'get' };
  return news ? { word: 'Update', does: 'update' } : { word: 'Open', does: 'open' };
}
