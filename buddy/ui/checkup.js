// "why is my laptop so slow?" He looks at what usually is the reason, says it in normal words, and offers what
// helps. He never changes anything by himself.
import { invoke } from './host.js';
import { line } from './lines.js';

const NAMES = { 'Web Content': 'a website', 'Isolated Web Co': 'a website', WebKitWebProces: 'me', kwin_wayland: 'the windows', lwkshell: 'the desktop', opera: 'opera', chrome: 'chrome', chromium: 'chromium', java: 'minecraft, or something else in java', Xwayland: 'an older app', node: 'node', cargo: 'cargo', rustc: 'the rust compiler' };
const called = (name) => NAMES[name] ?? name;

/** What is wrong, the worst first: { text, more, fix }. `fix` is what a click on it does. */
export function diagnose(c, health = {}) {
  const all = [], add = (weight, text, more, fix = null) => all.push({ weight, text, more, fix });
  if (c.net === 'none') add(90, 'no internet', 'the pc is not connected to anything. click the right side of the menu bar and pick your wi-fi.');
  else if (c.net === 'limited') add(85, 'wi-fi without internet', 'you are connected, but nothing comes through. turning the router off and on helps more often than it should.');
  else if (c.net === 'portal') add(85, 'the wi-fi wants you to sign in', 'open any website and its page should come up.');
  const { all: total = 0, free = 0 } = c.memory ?? {};
  if (total && free / total < 0.1) add(95, 'memory is almost full', c.eater ? `the most goes to ${called(c.eater.name)}, ${(c.eater.mb / 1024).toFixed(1)} gb. closing it helps right away.` : 'closing a few apps helps right away.');
  if (c.busy > 75) add(80, 'the processor is working hard', c.hog && c.hog.percent > 20 ? `mostly because of ${called(c.hog.name)}. ${c.hog.percent}% of everything.` : 'many things at once, no single one is to blame.');
  if (c.heat >= 90) add(88, `it's hot, ${c.heat}\u00b0`, 'it slows down so it does not get hotter. give it air, and maybe clean the fan.');
  if (health.total_gb && health.free_gb < 5) add(75, `only ${health.free_gb} gb left`, 'a full disk makes everything slow, and updates fail.', 'disk');
  if (health.battery !== null && health.battery < 15 && !health.plugged) add(92, `battery at ${health.battery}%`, 'plug me in. i mean us.');
  if (c.wear && c.wear < 65) add(30, `the battery holds ${c.wear}% of what it could when it was new`, 'that is age, not a mistake. a new battery fixes it.');
  for (const name of c.crashed ?? []) add(50, `${called(name)} crashed today`, 'once is bad luck. if it keeps happening, update it or tell moon.');
  const parts = c.failed ?? [];
  if (parts.length) add(45, parts.length > 1 ? `${parts.length} parts of the system did not start` : 'a part of the system did not start', parts.slice(0, 4).join(', '));
  return all.sort((a, b) => b.weight - a.weight);
}

/** Asked for in words. 'slow' also gets the tip about the glass. */
export function asked(text) {
  const t = text.trim().toLowerCase().replace(/[?.!]+$/, '');
  if (/^(?:why (?:is|are) (?:my |this |the )?(?:pc|computer|laptop|everything|it)(?: being)? (?:so |this )?(?:slow|laggy|loud|hot)|what makes my (?:pc|computer|laptop) (?:so )?slow|my (?:pc|computer|laptop) is (?:so |too )?(?:slow|laggy|loud|hot))(?: today| now| right now)?$/.test(t)) return 'slow';
  if (/^(?:fix|check|look at) (?:my |the )?(?:pc|computer|laptop|internet|wi-?fi)$|^(?:what(?:'?s| is) wrong(?: with (?:my |the )?(?:pc|computer|laptop))?|is (?:everything|my pc|my laptop) ok(?:ay)?|pc check|check ?up)$|^why (?:is|does) (?:my |the )?(?:internet|wi-?fi) (?:not work(?:ing)?|down|slow)$/.test(t)) return 'check';
  return null;
}

/** The others are functions, because they are all made at the same time. */
export function createCheckup({ buddy, speech, talk, settings, menu, hands, choose }) {
  let found = null, how = 'check', looking = false;

  async function look() {
    looking = true;
    buddy.settle();
    buddy.sleuth = true;
    try {
      const [c, health] = await Promise.all([invoke('checkup'), invoke('health')]);
      found = diagnose(c, health);
      const first = found[0], open = () => { talk.end(); menu().open('checkup'); };
      hands().show({ ring: true, pose: first ? { lid: 0.1, mouth: 'flat', tilt: 0.06 } : { eyes: 'happy', mouth: 'cat', lhx: -20, lhy: -46 },
        text: first ? `${first.text}. ${first.more}${found.length > 1 || how === 'slow' ? `\n(poke me${found.length > 1 ? ` for ${found.length - 1} more` : ''})` : ''}` : `${line('checkFine')}${how === 'slow' ? '\n(poke me for a tip)' : ''}`, done: found.length || how === 'slow' ? open : () => {} });
    } catch (e) { console.error(e); speech.say(line('checkFail'), talk.open); }
    buddy.sleuth = false; looking = false;
  }

  return {
    local(text) {
      const kind = asked(text);
      if (!kind || looking) return kind && line('checkGo');
      how = kind;
      look();
      setTimeout(() => { if (looking && !talk.waiting) talk.end(); }, 4000);
      return line('checkGo');
    },
    chose(kind) { if (kind !== 'checkup') return false; if (!looking) { how = 'slow'; speech.say(line('checkGo')); look(); } return true; },

    pages: {
      checkup: (s, _, { el, row, group, note, act }) => ['How is the PC?', [
        ...(found?.length ? found : [{ text: 'Nothing is wrong', more: 'Memory, processor, heat, disk, battery and the internet all look fine.' }]).map((f) => el('div', { className: 'group' }, el('b', { className: 'found', textContent: f.text }), el('p', { textContent: f.more }), f.fix === 'disk' ? row('disk', 'Find what is eating it', act('disk')) : '')),
        group(row('spark', 'Make the glass solid', act('desk:glass solid'), { side: 'lighter' }), row('go', 'Look again', act('checkup'))),
        // Only with a brain that may look around, and only on your click.
        s.mind === 'claude' && s.claude && settings.access && settings.access !== 'none' && found?.length ? group(row('talk', 'Let his brain work on it', () => {
          menu().close(true);
          talk.show('(asked you to fix the pc)', `your check of their pc found this: ${found.map((f) => `${f.text} (${f.more})`).join(' ; ')}. find out more if you are allowed to, say in plain words what the reason is, and offer the smallest fix. change nothing before they said yes.`, []);
        })) : null,
        note('Nothing was changed. It only looked.')]],
    },
  };
}
