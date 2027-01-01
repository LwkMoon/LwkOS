// How numbers and states are said.
export function size(n) {
  if (!(n > 0)) return '0 B';
  const step = Math.min(4, Math.floor(Math.log10(n) / 3));
  const v = n / 1000 ** step;
  return `${step && v < 99.95 ? v.toFixed(1).replace(/\.0$/, '') : Math.round(v)} ${['B', 'KB', 'MB', 'GB', 'TB'][step]}`;
}

export function time(s) {
  if (!Number.isFinite(s) || s < 0) return '';
  s = Math.ceil(s);
  if (s < 60) return `${s} s`;
  if (s < 3600) return `${Math.floor(s / 60)} min${s < 600 && s % 60 ? ` ${s % 60} s` : ''}`;
  if (s < 86400) return `${Math.floor(s / 3600)} h ${Math.floor((s % 3600) / 60)} min`;
  return 'more than a day';
}

/// How long a video is: 4:05, 1:02:30.
export function long(s) {
  s = Math.round(s || 0);
  const two = (n) => String(n).padStart(2, '0');
  const h = Math.floor(s / 3600), m = Math.floor(s / 60) % 60;
  return !s ? '' : h ? `${h}:${two(m)}:${two(s % 60)}` : `${m}:${two(s % 60)}`;
}

export function lines(n) {
  return { 4320: '8K', 2160: '4K', 1440: '1440p', 1080: '1080p', 720: '720p' }[n] ?? `${n}p`;
}

/// What stands below the name. The speed has its own place.
export function state(j) {
  const some = [];
  if (j.state === 'runs') {
    if (j.word) return [j.word, j.got ? size(j.got) : ''].filter(Boolean).join(', ');
    some.push(j.size ? `${size(j.got)} of ${size(j.size)}` : size(j.got));
    if (j.speed > 0 && j.size > j.got) some.push(`${time((j.size - j.got) / j.speed)} left`);
    if (j.wires > 0) some.push(j.kind === 'torrent' ? `from ${j.wires} people` : j.wires > 1 ? `${j.wires} connections` : '');
  } else if (j.state === 'waits') some.push(j.why || 'Waits for its turn');
  else if (j.state === 'paused') some.push('Paused', j.size ? `${size(j.got)} of ${size(j.size)}` : j.got ? size(j.got) : '');
  else if (j.state === 'failed') some.push(j.why || 'It did not work');
  else some.push(size(j.size), j.host);
  return some.filter(Boolean).join(', ');
}

export const TABS = [['now', 'Now', ['runs']], ['waits', 'Waiting', ['waits', 'paused']], ['done', 'Done', ['done']], ['failed', 'Failed', ['failed']]];

/// The pages of the list, and which one is open. Yours, as long as there is something on it.
export function tabs(jobs, mine) {
  const all = TABS.map(([id, name, states]) => ({ id, name, jobs: jobs.filter((j) => states.includes(j.state)) }));
  const open = all.find((t) => t.id === mine && t.jobs.length) ?? all.find((t) => t.jobs.length) ?? all[0];
  return { all: all.filter((t) => t.jobs.length || t === open), open: open.id };
}

/// The sentence below the speed: how many, and when it is all there.
export function brief(jobs) {
  const runs = jobs.filter((j) => j.state === 'runs'), waits = jobs.filter((j) => j.state === 'waits').length;
  const more = waits ? `, ${waits} more after that` : '';
  if (!runs.length) return waits ? `${waits} waiting for their turn` : jobs.some((j) => j.state === 'paused') ? 'Paused' : 'Everything is there';
  const speed = runs.reduce((a, j) => a + j.speed, 0), left = runs.reduce((a, j) => a + Math.max(0, j.size - j.got), 0);
  const word = runs.length === 1 ? 'One download' : `${runs.length} downloads`;
  return speed > 0 && left > 0 && runs.every((j) => j.size > 0) ? `${word}, all there in ${time(left / speed)}${more}` : word + more;
}

/// Running ones on top, then what waits in its order, then the rest, newest first.
export function order(jobs) {
  const rank = { runs: 0, waits: 1, paused: 2, failed: 3, done: 4 };
  return [...jobs].sort((a, b) => rank[a.state] - rank[b.state] || (a.state === 'done' || a.state === 'failed' ? b.ended - a.ended || b.id - a.id : 0));
}

/// Videos of a page that are only worth a few choices: the best of each, at most six.
export function choices(sizes) {
  const all = sizes.filter((s) => s.lines >= 240);
  return (all.length ? all : sizes).slice(0, 7);
}
