// What today looks like, in one bubble: the weather, what you wanted to be reminded of, and the battery. No brain
// needed. He says it once a day, when you are there for the first time, and whenever you ask.
import { report } from './weather.js';

const DAY = 86_400_000;
const start = (now) => new Date(now).setHours(0, 0, 0, 0);
const at = (t) => new Date(t).toLocaleTimeString('en-US', { hour: 'numeric', minute: '2-digit' }).toLowerCase().replace(':00', '');

/** `reminders` are { at, text }. */
export function brief({ now = Date.now(), sky = null, city = '', fahrenheit = false, reminders = [], health = null }) {
  const parts = [], hour = new Date(now).getHours();
  parts.push(hour < 5 ? 'it\'s still night. but ok.' : hour < 12 ? 'good morning.' : hour < 18 ? 'ok, today.' : 'what\'s left of today.');
  if (sky && city) parts.push(report(sky, city, fahrenheit));
  const due = reminders.filter((r) => r.at > now && r.at < start(now) + DAY).sort((a, b) => a.at - b.at);
  if (due.length) parts.push(`${due.slice(0, 3).map((r) => `${at(r.at)}: ${r.text || 'timer'}`).join(', ')}${due.length > 3 ? ` and ${due.length - 3} more` : ''}.`);
  else {
    const next = reminders.filter((r) => r.at >= start(now) + DAY && r.at < start(now) + 2 * DAY).sort((a, b) => a.at - b.at)[0];
    parts.push(next ? `nothing today, but tomorrow at ${at(next.at)}: ${next.text || 'timer'}.` : 'no reminders. the day is yours.');
  }
  if (health?.battery != null && health.battery < 30 && !health.plugged) parts.push(`battery is at ${health.battery}%.`);
  return parts.join(' ');
}

/** Asked for in words. */
export const wantsBrief = (text) => /^(?:(?:give me |tell me )?(?:my |the |a )?(?:daily |morning )?brief(?:ing)?|brief me|what(?:'?s| is) (?:up )?(?:today|my day(?: like)?|on (?:for )?today|happening today)|good morning(?: lwk| buddy)?|how does my day look)$/.test(text.trim().toLowerCase().replace(/[?.!]+$/, ''));

/** The first time you are there today, but not in the middle of the night. */
export const isDue = (last, now = Date.now()) => new Date(now).getHours() >= 5 && last !== new Date(now).toLocaleDateString('en-CA');
