// How things are said, and which wishes make sense for what.
export function size(n) {
  if (!(n > 0)) return '0 B';
  const step = Math.min(4, Math.floor(Math.log10(n) / 3));
  const v = n / 1000 ** step;
  return `${step && v < 99.95 ? v.toFixed(1).replace(/\.0$/, '') : Math.round(v)} ${['B', 'KB', 'MB', 'GB', 'TB'][step]}`;
}

/// "4.1 MB became 900 KB"
export function became(before, after) {
  if (!after) return 'Ready';
  if (!before) return size(after);
  return `${size(before)} became ${size(after)}`;
}

/// How much smaller it became, if that is worth a word.
export function less(before, after) {
  const n = before && after ? Math.round((1 - after / before) * 100) : 0;
  return n >= 3 ? `${n}% smaller` : '';
}

/// "holiday.final.mov" is "holiday.final" and "mov".
export function parts(file) {
  const name = file.split('/').pop(), at = name.lastIndexOf('.');
  return at > 0 && /^\w{1,5}$/.test(name.slice(at + 1)) ? [name.slice(0, at), name.slice(at + 1)] : [name, ''];
}

const SOUND = ['mp3', 'm4a', 'wav', 'flac', 'opus', 'ogg', 'aac', 'aiff', 'm4r', 'loud'];
const PLAIN = ['png', 'gif', 'bmp', 'ico', 'svg', 'txt', 'one', 'pdf', 'clean', 'srt', 'mkv'];

/// The wishes that change something for these files and this goal.
export function wishes(kinds, goal) {
  const all = new Set(kinds), only = (...k) => kinds.length > 0 && [...all].every((x) => k.includes(x));
  const out = [];
  if (only('Picture', 'Drawing')) {
    if (!PLAIN.includes(goal)) out.push('quality');
    if (!['ico', 'svg', 'txt', 'one', 'pdf'].includes(goal)) out.push('side', 'turn', 'grey');
    if (!['clean', 'small', 'txt', 'one', 'pdf', 'svg'].includes(goal)) out.push('clean');
  } else if (only('Video')) {
    if (goal === 'clean' || goal === 'srt') return ['part'];
    if (SOUND.includes(goal)) return ['part', ...(['wav', 'flac'].includes(goal) ? [] : ['rate'])];
    if (goal === 'jpg') return ['part', 'fps'];
    if (!['gif', 'mkv', 'avi'].includes(goal)) out.push('quality');
    out.push('side', 'fps', 'part', 'turn', 'grey');
    if (goal !== 'gif') out.push('mute', 'clean');
  } else if (only('Sound', 'Video')) {
    out.push('part');
    if (!['wav', 'flac', 'aiff', 'clean'].includes(goal)) out.push('rate');
    if (goal !== 'clean') out.push('clean');
  } else if (only('Pdf', 'Book')) {
    if (goal === 'jpg' || goal === 'png') out.push('dots');
    if (goal === 'jpg' || goal === 'small') out.push('quality');
    if (['jpg', 'png', 'txt', 'html', 'split'].includes(goal)) out.push('pages');
  }
  return out;
}

/// What is different from what nobody touched, for the program.
export function plain(wish) {
  return Object.fromEntries(Object.entries(wish).filter(([, v]) => v !== '' && v !== 0 && v !== false && v !== null));
}
