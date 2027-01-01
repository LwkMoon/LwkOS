// What is on the front page, and what the kinds of apps are called.
export const PICKS = [
  ['For playing', ['com.valvesoftware.Steam', 'org.prismlauncher.PrismLauncher', 'com.heroicgameslauncher.hgl', 'net.lutris.Lutris', 'org.vinegarhq.Sober', 'com.usebottles.bottles']],
  ['Start here', ['lwk.maker.opera-gx-stable', 'com.discordapp.Discord', 'com.spotify.Client', 'lwk.maker.claude-desktop', 'lwk.maker.code', 'org.mozilla.firefox', 'com.google.Chrome', 'org.videolan.VLC', 'org.localsend.localsend_app']],
  ['From Windows and Android', ['lwk.afar.notepadpp', 'lwk.afar.7zip', 'lwk.afar.winmerge', 'lwk.afar.putty', 'lwk.afar.fdroid', 'lwk.afar.newpipe']],
  ['Talk', ['org.telegram.desktop', 'org.signal.Signal', 'us.zoom.Zoom', 'com.slack.Slack', 'com.rtosta.zapzap', 'org.mozilla.Thunderbird']],
  ['Make', ['com.obsproject.Studio', 'org.kde.kdenlive', 'org.blender.Blender', 'org.gimp.GIMP', 'org.kde.krita', 'org.inkscape.Inkscape', 'org.audacityteam.Audacity', 'org.godotengine.Godot']],
  ['Write software', ['lwk.maker.build-essential', 'com.jetbrains.IntelliJ-IDEA-Community', 'com.google.AndroidStudio', 'io.github.shiftey.Desktop', 'com.getpostman.Postman', 'org.sqlitebrowser.sqlitebrowser']],
  ['Study and work', ['org.libreoffice.LibreOffice', 'org.onlyoffice.desktopeditors', 'md.obsidian.Obsidian', 'net.ankiweb.Anki', 'org.kde.okular', 'com.bitwarden.desktop']],
];
/** What the large picture on the front page shows, one after the other. */
export const STARS = [
  ['lwk.maker.opera-gx-stable', 'To start with', 'The browser for people who play. It keeps memory free for your games.', 'Straight from Opera'],
  ['com.discordapp.Discord', 'For you and your friends', 'Talk, play and hang out, with voice and video.', 'From Flathub'],
  ['com.spotify.Client', 'While you do other things', 'All your music and podcasts. What plays shows up in the notch.', 'From Flathub'],
  ['lwk.maker.code', 'For your next idea', 'Write code, with all the tools of this PC at hand.', 'Straight from Microsoft'],
  ['com.valvesoftware.Steam', 'For tonight', 'Your games, and many of them that were made for Windows.', 'From Flathub'],
];

/** They come with LwkOS. The signs are the ones of the dock. */
export const OWN = [
  ['lwk.own.lwkget', 'LwkGet', 'Files, videos and songs, fast', 'M5 4v2l7 4 7-4V4M12 4v11M8 11.5l4 4 4-4M5 20h14'],
  ['lwk.own.lwkpaper', 'LwkPaper', 'PDFs: change, sign, fill in', 'M14 3H6v18h12V7zM14 3v4h4M9 16c1.5-.5 2-4 3-4s0 3.5 1 3.5 1-1.5 2-1.5'],
  ['lwk.own.lwkturn', 'LwkTurn', 'Any file into another kind', 'M5 11a7 7 0 0 1 12.5-3.5L20 10M20 5v5h-5M19 13a7 7 0 0 1-12.5 3.5L4 14M4 19v-5h5'],
  ['lwk.own.lwkplay', 'LwkPlay', 'All your games on one shelf', 'M7 7h10a4 4 0 0 1 4 3.5l1 6c.3 2.5-2.5 3.5-4 1.5l-2-3H8l-2 3c-1.5 2-4.3 1-4-1.5l1-6A4 4 0 0 1 7 7zM8 9.5v3M6.5 11h3M15 12h.01M17 10h.01'],
  ['lwk.own.lwkvault', 'LwkVault', 'Your passwords, locked away', 'M15 9a4 4 0 1 1-3.5 5.9L5 21H3v-3l6.4-6.4A4 4 0 0 1 15 9zM16 12h.01'],
  ['lwk.own.lwkmonitor', 'LwkMonitor', 'What your PC is doing', 'M6 19v-6M12 19V6M18 19v-9'],
  ['lwk.own.lwkexplorer', 'LwkExplorer', 'Your files, in tabs', 'M3 6h6l2 2h10v11H3zM13 10l-3 4h4l-3 4'],
  ['lwk.own.lwksettings', 'LwkSettings', 'Every switch in one place', 'M4 7h10M18 7h2M4 12h3M11 12h9M4 17h9M17 17h3M16 5v4M9 10v4M15 15v4'],
];

/** Apps straight from their makers bring no pictures. This is what their page shows instead. */
export const GOOD = {
  'lwk.maker.opera-gx-stable': [['Limits', 'You say how much memory, processor and internet it may take.'], ['Your look', 'Its colors can be changed, and even its sounds.'], ['First hand', 'Its updates come straight from Opera.']],
  'lwk.maker.claude-desktop': [['Your account', 'You sign in with the one you have already.'], ['Chat and code', 'Ask something, or let it work on a project.'], ['Still young', 'The app for Linux is in beta.']],
  'lwk.maker.code': [['Finds your tools', 'It is not in a box, so it sees the compilers of this PC.'], ['Any language', 'Extensions add what you need.'], ['First hand', 'Its updates come straight from Microsoft.']],
};

/** A sign for who has no icon before it is here. */
export const SIGNS = {
  'lwk.maker.claude-desktop': ['#d97757', 'm4.7144 15.9555 4.7174-2.6471.079-.2307-.079-.1275h-.2307l-.7893-.0486-2.6956-.0729-2.3375-.0971-2.2646-.1214-.5707-.1215-.5343-.7042.0546-.3522.4797-.3218.686.0608 1.5179.1032 2.2767.1578 1.6514.0972 2.4468.255h.3886l.0546-.1579-.1336-.0971-.1032-.0972L6.973 9.8356l-2.55-1.6879-1.3356-.9714-.7225-.4918-.3643-.4614-.1578-1.0078.6557-.7225.8803.0607.2246.0607.8925.686 1.9064 1.4754 2.4893 1.8336.3643.3035.1457-.1032.0182-.0728-.164-.2733-1.3539-2.4467-1.445-2.4893-.6435-1.032-.17-.6194c-.0607-.255-.1032-.4674-.1032-.7285L6.287.1335 6.6997 0l.9957.1336.419.3642.6192 1.4147 1.0018 2.2282 1.5543 3.0296.4553.8985.2429.8318.091.255h.1579v-.1457l.1275-1.706.2368-2.0947.2307-2.6957.0789-.7589.3764-.9107.7468-.4918.5828.2793.4797.686-.0668.4433-.2853 1.8517-.5586 2.9021-.3643 1.9429h.2125l.2429-.2429.9835-1.3053 1.6514-2.0643.7286-.8196.85-.9046.5464-.4311h1.0321l.759 1.1293-.34 1.1657-1.0625 1.3478-.8804 1.1414-1.2628 1.7-.7893 1.36.0729.1093.1882-.0183 2.8535-.607 1.5421-.2794 1.8396-.3157.8318.3886.091.3946-.3278.8075-1.967.4857-2.3072.4614-3.4364.8136-.0425.0304.0486.0607 1.5482.1457.6618.0364h1.621l3.0175.2247.7892.522.4736.6376-.079.4857-1.2142.6193-1.6393-.3886-3.825-.9107-1.3113-.3279h-.1822v.1093l1.0929 1.0686 2.0035 1.8092 2.5075 2.3314.1275.5768-.3218.4554-.34-.0486-2.2039-1.6575-.85-.7468-1.9246-1.621h-.1275v.17l.4432.6496 2.3436 3.5214.1214 1.0807-.17.3521-.6071.2125-.6679-.1214-1.3721-1.9246L14.38 17.959l-1.1414-1.9428-.1397.079-.674 7.2552-.3156.3703-.7286.2793-.6071-.4614-.3218-.7468.3218-1.4753.3886-1.9246.3157-1.53.2853-1.9004.17-.6314-.0121-.0425-.1397.0182-1.4328 1.9672-2.1796 2.9446-1.7243 1.8456-.4128.164-.7164-.3704.0667-.6618.4008-.5889 2.386-3.0357 1.4389-1.882.929-1.0868-.0062-.1579h-.0546l-6.3385 4.1164-1.1293.1457-.4857-.4554.0608-.7467.2307-.2429 1.9064-1.3114Z'],
};
export const LIKED = PICKS.flatMap((p) => p[1]);

export const KINDS = [
  ['Game', 'Games', 'M7 9h10a4 4 0 0 1 4 4c0 3-1 5-3 5-1.5 0-2-2-3.5-2h-5C8 16 7.5 18 6 18c-2 0-3-2-3-5a4 4 0 0 1 4-4zM8 11v3M6.5 12.5h3M16 12h.01M18 14h.01'],
  ['AudioVideo', 'Music and video', 'M9 18V6l10-2v12M9 18a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0zM19 16a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0z'],
  ['Graphics', 'Pictures and design', 'M4 5h16v14H4zM4 16l5-5 4 4 3-3 4 4M15.5 9h.01'],
  ['Network', 'Internet', 'M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16zM4 12h16M12 4c3 3 3 13 0 16M12 4c-3 3-3 13 0 16'],
  ['Office', 'Office', 'M6 3h8l4 4v14H6zM14 3v4h4M9 12h6M9 16h6'],
  ['Education', 'Learning', 'M3 9l9-4 9 4-9 4zM7 11v5c3 2 7 2 10 0v-5'],
  ['Development', 'Making software', 'M8 8l-4 4 4 4M16 8l4 4-4 4M13 6l-2 12'],
  ['Science', 'Science', 'M10 4v6l-5 9h14l-5-9V4M9 4h6'],
  ['Utility', 'Handy things', 'M14 6a4 4 0 0 1 5 5l-9 9-4-4 9-9zM6 16l2 2'],
  ['System', 'System', 'M4 5h16v11H4zM9 20h6'],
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
  if (id.startsWith('lwk.own.')) return { word: 'Open', does: 'open' };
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
