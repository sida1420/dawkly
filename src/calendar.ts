import type { RepeatRule } from './recurrence';

export const DAY = 24 * 60;
// Local calendar limits shared with the desktop workspace.
export const firstMinute = -10_000_000;
export const lastMinute = 100_000_000;
const DAY_MS = 86_400_000;

export type Interval = { start: number; end: number };
export type AlertMode = 'default' | 'popup' | 'sound' | 'both' | 'off';
export type ReminderEvent = 'before' | 'start' | 'end';
export const windowsDefaultSound = 'windows-default';
export type ReminderSound = typeof windowsDefaultSound | 'silent' | `custom:${number}`;
export type SoundOption = { id: ReminderSound; name: string };
export type Alerts = Record<ReminderEvent, AlertMode> & { sound: ReminderSound | 'default' };
export type Activity = {
  icon?: string;
  id: string; name: string; color: string; description?: string; archived?: boolean;
  removedFromLibrary?: boolean; alerts?: Alerts; defaultDuration?: number; lastDuration?: number;
};
export type Block = Interval & {
  id: string; activityId: string; color: string; description?: string; descriptionOverride?: boolean; alerts?: Alerts;
  note?: string; reaction?: string; seriesId?: string; originalDay?: number; originalStart?: number;
};
export type Schedule = {
  activities: Activity[]; blocks: Block[]; series?: RepeatRule[]; reactionChoices?: {name: string; at: number}[];
};
export type Segment = Interval & { id: string; block: Block };
export type PickerOption = { kind: 'select' | 'create' | 'restore'; name: string; activity?: Activity };

export const defaultAlerts: Alerts = { before: 'default', start: 'default', end: 'default', sound: 'default' };
export const alertModes = [
  { id: 'off', name: 'Off' },
  { id: 'popup', name: 'Popup only' },
  { id: 'sound', name: 'Sound only' },
  { id: 'both', name: 'Popup and sound' },
] as const;
export const builtInSounds: SoundOption[] = [
  { id: windowsDefaultSound, name: 'Windows default' },
  { id: 'silent', name: 'Silent' },
];

// Calendar dates use a day number and wall-clock minutes, independent of DST gaps.
export function localDay(date = new Date()) {
  return Date.UTC(date.getFullYear(), date.getMonth(), date.getDate()) / DAY_MS;
}

export function dateAt(day: number) {
  return new Date(day * DAY_MS);
}

export function weekOf(day: number, firstDay = 1) {
  return day - (dateAt(day).getUTCDay() - firstDay + 7) % 7;
}

export function overlapsWindow(interval: Interval, start: number, end: number) {
  return interval.start < end && interval.end > start;
}

export function blocksInWeek(blocks: readonly Block[], week: number) {
  const start = week * DAY;
  const end = start + 7 * DAY;
  return blocks.filter(block => overlapsWindow(block, start, end));
}

const hoursPerDay = 24;
const activeRangeCoverage = 0.85;
const minimumActiveHours = 8;

export function timetableActiveRange(blocks: readonly Interval[], currentWeek: number): Interval | undefined {
  const start = (currentWeek - 7) * DAY;
  const end = (currentWeek + 7) * DAY;
  const periods = blocks.filter(block => overlapsWindow(block, start, end)).sort((a, b) => a.start - b.start);
  const occupied = Array<number>(hoursPerDay).fill(0);
  let countedThrough = start;
  for (const block of periods) {
    let minute = Math.max(block.start, countedThrough);
    const stop = Math.min(block.end, end);
    // Count the union of occupied minutes before folding both weeks into one day.
    while (minute < stop) {
      const hour = Math.floor(minute / 60);
      const next = Math.min(stop, (hour + 1) * 60);
      occupied[(hour % hoursPerDay + hoursPerDay) % hoursPerDay] += next - minute;
      minute = next;
    }
    countedThrough = Math.max(countedThrough, stop);
  }

  const totals = [0];
  let weightedHour = 0;
  for (const [hour, minutes] of occupied.entries()) {
    totals.push(totals[hour] + minutes);
    weightedHour += (hour + 0.5) * minutes;
  }
  const total = totals[hoursPerDay];
  if (!total) return undefined;
  if (occupied.every(minutes => minutes === occupied[0])) return { start: 0, end: DAY };
  const center = weightedHour / total;
  const target = total * activeRangeCoverage;

  for (let length = minimumActiveHours; length <= hoursPerDay; length++) {
    let bestCoverage = totals[length];
    let bestStart = 0;
    const preferredStart = center - length / 2;
    for (let hour = 1; hour + length <= hoursPerDay; hour++) {
      const coverage = totals[hour + length] - totals[hour];
      if (coverage > bestCoverage || (coverage === bestCoverage &&
        Math.abs(hour - preferredStart) < Math.abs(bestStart - preferredStart))) {
        bestStart = hour;
        bestCoverage = coverage;
      }
    }
    if (bestCoverage >= target) return { start: bestStart * 60, end: (bestStart + length) * 60 };
  }
  return { start: 0, end: DAY };
}

const uniformScale = {
  fractionAt: (minute: number) => minute / DAY,
  minuteAt: (fraction: number) => Math.min(1, Math.max(0, fraction)) * DAY,
};
const taperMinutes = 4 * 60;

export function timetableScale(range?: Interval, ratio = 1) {
  if (!range || ratio === 1 || (range.start === 0 && range.end === DAY)) return uniformScale;

  const offsets = [0];
  for (let hour = 0; hour < hoursPerDay; hour++) {
    const middle = (hour + 0.5) * 60;
    const distance = Math.max(0, range.start - middle, middle - range.end);
    const blend = Math.max(0, 1 - distance / taperMinutes);
    // Ease into and out of the taper so neither end has an abrupt height change.
    const eased = blend * blend * (3 - 2 * blend);
    const weight = 1 + (ratio - 1) * eased;
    offsets.push(offsets[hour] + weight);
  }
  const total = offsets[hoursPerDay];
  const weightAt = (hour: number) => offsets[hour + 1] - offsets[hour];

  return {
    fractionAt(minute: number) {
      if (minute <= 0) return 0;
      if (minute >= DAY) return 1;
      const hour = Math.floor(minute / 60);
      return (offsets[hour] + (minute % 60) / 60 * weightAt(hour)) / total;
    },
    minuteAt(fraction: number) {
      if (fraction <= 0) return 0;
      if (fraction >= 1) return DAY;
      const position = fraction * total;
      const hour = offsets.findIndex(offset => offset >= position) - 1;
      return (hour + (position - offsets[hour]) / weightAt(hour)) * 60;
    },
  };
}

export function dateLabel(day: number, options: Intl.DateTimeFormatOptions) {
  return dateAt(day).toLocaleDateString('en-US', { ...options, timeZone: 'UTC' });
}

export function headerDate(day: number, week: number) {
  return dateLabel(day, { day: 'numeric', month: day === week || dateAt(day).getUTCDate() === 1 ? 'short' : undefined });
}

export function weekLabel(week: number) {
  const end = week + 6;
  const startDate = dateAt(week);
  const endDate = dateAt(end);
  const sameYear = startDate.getUTCFullYear() === endDate.getUTCFullYear();
  const sameMonth = sameYear && startDate.getUTCMonth() === endDate.getUTCMonth();
  const start = dateLabel(week, { month: 'long', day: 'numeric', ...(sameYear ? {} : { year: 'numeric' }) });
  const finish = sameMonth ? `${endDate.getUTCDate()}, ${endDate.getUTCFullYear()}` : dateLabel(end, { month: 'long', day: 'numeric', year: 'numeric' });
  return `${start} – ${finish}`;
}

export function timeLabel(value: number, clock: '24' | '12' = '24') {
  const minute = ((value % DAY) + DAY) % DAY;
  const hours = Math.floor(minute / 60);
  const minutes = String(minute % 60).padStart(2, '0');
  if (clock === '12') return `${hours % 12 || 12}:${minutes} ${hours < 12 ? 'AM' : 'PM'}`;
  return `${String(hours).padStart(2, '0')}:${minutes}`;
}

export function dayTimeLabel(minute: number, clock: '24' | '12') {
  return minute === DAY && clock === '24' ? '24:00' : timeLabel(minute, clock);
}

export function intervalLabel(start: number, end: number, clock: '24' | '12' = '24') {
  return `${timeLabel(start, clock)} - ${dayTimeLabel(end, clock)}`;
}

export function clockMinutes(time: string): number | null {
  const match = /^(\d{1,2}):([0-5]\d)(?:\s*(am|pm))?$/i.exec(time.trim());
  if (!match) return null;
  const [, hourText, minuteText, period] = match;
  let hour = Number(hourText);
  if (period) {
    if (hour < 1 || hour > 12) return null;
    hour = hour % 12 + (period.toLowerCase() === 'pm' ? 12 : 0);
  } else if (hour >= 24) {
    return null;
  }
  return hour * 60 + Number(minuteText);
}

export function editClockRange(interval: Interval, startTime: string, endTime: string): Interval | null {
  const start = clockMinutes(startTime);
  const end = clockMinutes(endTime);
  if (start === null || end === null) return null;
  const completeDays = Math.floor((interval.end - interval.start) / DAY);
  const endOffset = (completeDays + (end < start ? 1 : 0)) * DAY;
  if (end + endOffset <= start) return null;
  const origin = Math.floor(interval.start / DAY) * DAY;
  return { start: origin + start, end: origin + endOffset + end };
}

export function snapMinute(value: number, snap: number) {
  return Math.max(0, Math.min(DAY, Math.round(value / snap) * snap));
}

export function dragRange(originDay: number, originMinute: number, pointerDay: number, pointerMinute: number, snap: number): Interval | null {
  const first = originDay * DAY + snapMinute(originMinute, snap);
  const last = pointerDay * DAY + snapMinute(pointerMinute, snap);
  return first === last ? null : { start: Math.min(first, last), end: Math.max(first, last) };
}

export function activityDraft(
  request: Interval | number,
  activity?: Pick<Activity, 'defaultDuration' | 'lastDuration'>,
  blocks: readonly Interval[] = [],
): Interval {
  if (typeof request !== 'number') return request;
  const start = request;
  if (activity?.defaultDuration !== undefined) return { start, end: start + activity.defaultDuration };

  const fallback = 60;
  const suggested = activity?.lastDuration ?? fallback;
  let nextStart = Infinity;
  for (const block of blocks) {
    if (block.start <= start && start < block.end) return { start, end: start + fallback };
    if (block.start > start && block.start < nextStart) nextStart = block.start;
  }
  // Only clipping uses the floor. An already-short suggestion keeps its duration.
  return { start, end: start + Math.min(suggested, Math.max(fallback, nextStart - start)) };
}

export function rememberActivityDuration(activities: Activity[], activityId: string, duration: number) {
  return activities.map(activity => activity.id === activityId && !activity.removedFromLibrary
    ? { ...activity, lastDuration: duration } : activity);
}

export function editBlockTime(schedule: Schedule, block: Block, range: Interval, scope: 'last' | 'block' | 'default' = 'last'): Schedule {
  const duration = range.end - range.start;
  if (duration <= 0) return schedule;

  let activities = schedule.activities;
  if (scope === 'default') {
    const activity = activities.find(item => item.id === block.activityId && !item.removedFromLibrary);
    if (activity && (activity.defaultDuration !== duration || activity.lastDuration !== duration)) {
      activities = activities.map(item => item === activity ? { ...item, defaultDuration: duration, lastDuration: duration } : item);
    }
  } else if (scope === 'last' && duration !== block.end - block.start) {
    activities = rememberActivityDuration(activities, block.activityId, duration);
  }

  const blocks = range.start === block.start && range.end === block.end ? schedule.blocks
    : schedule.blocks.map(item => item.id === block.id ? { ...item, start: range.start, end: range.end } : item);
  return blocks === schedule.blocks && activities === schedule.activities ? schedule : { ...schedule, activities, blocks };
}

export function moveRange(interval: Interval, origin: number, pointer: number, snap: number): Interval {
  const delta = Math.round((pointer - origin) / snap) * snap;
  return { start: interval.start + delta, end: interval.end + delta };
}

export function groupMoveDelta(blocks: readonly Interval[], week: number, origin: number, pointer: number, snap: number) {
  if (!blocks.length) return 0;
  let start = Infinity;
  let end = -Infinity;
  for (const block of blocks) {
    start = Math.min(start, block.start);
    end = Math.max(end, block.end);
  }
  const weekStart = week * DAY;
  const weekEnd = weekStart + 7 * DAY;
  // Blocks that already cross a week edge can move inward without being clipped.
  const earliest = Math.min(0, Math.ceil((weekStart - start) / snap) * snap);
  const latest = Math.max(0, Math.floor((weekEnd - end) / snap) * snap);
  const shift = moveRange({ start, end }, origin, pointer, snap).start - start;
  return Math.max(earliest, Math.min(latest, shift));
}

export function daySegments(blocks: readonly Block[], day: number): Segment[] {
  const origin = day * DAY;
  return blocks
    .filter(block => overlapsWindow(block, origin, origin + DAY))
    .map(block => ({
      id: block.id, block, start: Math.max(0, block.start - origin),
      end: Math.min(DAY, block.end - origin),
    }))
    .sort((a, b) => a.start - b.start || b.end - a.end || a.id.localeCompare(b.id));
}

export function plannedTimeByActivity(blocks: Block[], week: number) {
  const start = week * DAY;
  const end = start + 7 * DAY;
  const totals = new Map<string, number>();
  for (const block of blocks) {
    const minutes = Math.min(end, block.end) - Math.max(start, block.start);
    if (minutes > 0) totals.set(block.activityId, (totals.get(block.activityId) ?? 0) + minutes);
  }
  return totals;
}

export function blockForActivity(id: string, activity: Activity, interval: Interval): Block {
  return {
    ...interval, id, activityId: activity.id, color: activity.color, description: activity.description ?? '', descriptionOverride: false,
    alerts: activity.alerts ? { ...activity.alerts } : undefined,
  };
}

export function removeSavedActivity(schedule: Schedule, id: string): Schedule {
  const hasScheduledBlocks = schedule.blocks.some(block => block.activityId === id)
    || schedule.series?.some(rule => rule.template.activityId === id);
  const activities = hasScheduledBlocks
    ? schedule.activities.map(activity => activity.id === id ? { ...activity, removedFromLibrary: true } : activity)
    : schedule.activities.filter(activity => activity.id !== id);
  return { ...schedule, activities };
}

export function editBlockDetails(block: Block, activity: Activity, writtenDescription?: string): Block {
  const previousOverride = block.descriptionOverride ?? (block.description !== undefined);
  const changingActivity = activity.id !== block.activityId;
  const inherited = changingActivity && !previousOverride ? activity.description : block.description;
  return {
    ...block,
    activityId: activity.id,
    description: writtenDescription ?? inherited ?? '',
    descriptionOverride: writtenDescription !== undefined || previousOverride,
  };
}

export function saveBlockDetails(schedule: Schedule, block: Block, activity: Activity, description?: string, rememberDescription = false): Schedule {
  const updated = editBlockDetails(block, activity, description);
  const activityChanged = activity.id !== block.activityId || !schedule.activities.includes(activity);
  const blockChanged = block.activityId !== updated.activityId || (block.description ?? '') !== updated.description
    || (description !== undefined && !block.descriptionOverride);
  const defaultDescription = updated.description ?? '';
  const defaultChanged = rememberDescription && !activity.removedFromLibrary && (activity.description ?? '') !== defaultDescription;
  if (!activityChanged && !blockChanged && !defaultChanged) return schedule;

  const savedActivity = defaultChanged ? { ...activity, description: defaultDescription } : activity;
  let activities = schedule.activities;
  if (activityChanged) {
    activities = [savedActivity, ...activities.filter(item => item.id !== activity.id)];
  } else if (defaultChanged) {
    activities = activities.map(item => item.id === activity.id ? savedActivity : item);
  }
  const blocks = blockChanged ? schedule.blocks.map(item => item.id === block.id ? updated : item) : schedule.blocks;
  return { ...schedule, activities, blocks };
}

export function nameKey(name: string) {
  return name.trim().normalize('NFKC').toLowerCase();
}

const match = { exact: 0, namePrefix: 1, wordPrefix: 2, anywhere: 3, nameTypo: 4, wordTypo: 5 };

function oneEditApart(left: string, right: string) {
  const a = Array.from(left);
  const b = Array.from(right);
  const [shorter, longer] = a.length <= b.length ? [a, b] : [b, a];
  const extra = longer.length - shorter.length;
  if (extra > 1) return false;

  let first = 0;
  while (first < shorter.length && shorter[first] === longer[first]) first++;
  if (first === shorter.length) return extra === 1;

  let last = shorter.length - 1;
  while (last >= first && shorter[last] === longer[last + extra]) last--;
  if (extra) return last < first;
  return first === last || (last === first + 1 && shorter[first] === longer[last] && shorter[last] === longer[first]);
}

function activityMatch(name: string, query: string, allowTypo: boolean) {
  if (name === query) return match.exact;
  if (name.startsWith(query)) return match.namePrefix;
  if (name.includes(query)) {
    for (const word of name.matchAll(/[\p{L}\p{M}\p{N}]+/gu)) {
      if (name.startsWith(query, word.index)) return match.wordPrefix;
    }
    return match.anywhere;
  }
  if (!allowTypo) return Infinity;
  if (oneEditApart(name, query)) return match.nameTypo;
  for (const [word] of name.matchAll(/[\p{L}\p{M}\p{N}]+/gu)) {
    if (oneEditApart(word, query)) return match.wordTypo;
  }
  return Infinity;
}

export function rankActivityMatches(
  activities: Activity[], query: string, scores: ReadonlyMap<string, number> | undefined,
  archived: 'all' | 'hide' | 'exact',
) {
  const key = nameKey(query);
  const allowTypo = Array.from(key).length >= 4;
  const matches: { activity: Activity; tier: number; popularity: number }[] = [];
  for (const activity of activities) {
    if (activity.removedFromLibrary) continue;
    const name = nameKey(activity.name);
    if (activity.archived && archived !== 'all' && !(archived === 'exact' && key && name === key)) continue;
    const tier = key ? activityMatch(name, key, allowTypo) : match.exact;
    if (!Number.isFinite(tier)) continue;
    matches.push({ activity, tier, popularity: scores?.get(name) ?? 0 });
  }
  return matches.sort((a, b) => a.tier - b.tier || b.popularity - a.popularity);
}

export function pickerSuggestions(activities: Activity[], query: string, scores?: ReadonlyMap<string, number>) {
  const matches = rankActivityMatches(activities, query, scores, 'exact');
  const options: PickerOption[] = matches.map(({ activity }) => ({
    kind: activity.archived ? 'restore' : 'select', name: activity.name, activity,
  }));
  const [best, next] = matches;
  const typedName = query.trim();
  if (typedName && best?.tier !== match.exact) options.push({ kind: 'create', name: typedName });

  // Enter can commit a missing name or a strong, unambiguous text match.
  const strongMatch = best && !best.activity.archived &&
    (best.tier === match.exact || (best.tier <= match.wordPrefix && best.tier !== next?.tier));
  return { options, defaultIndex: typedName && (!best || strongMatch) ? 0 : -1 };
}

export function independentBlock(block: Block, id: string): Block {
  const { note, reaction, seriesId, originalDay, originalStart, ...data } = block;
  return { ...data, id };
}

export function copyWeek(blocks: Block[], targetWeek: number, activities: Set<string>, days?: Set<number>) {
  const targetStart = targetWeek * DAY;
  const offset = 7 * DAY;
  const key = (block: Pick<Block, 'activityId' | 'start' | 'end'>) => JSON.stringify([block.activityId, block.start, block.end]);
  const existing = new Set<string>();
  for (const block of blocks) {
    if (block.start >= targetStart && block.start < targetStart + offset) existing.add(key(block));
  }
  const additions: Omit<Block, 'id'>[] = [];
  let skipped = 0;

  for (const block of blocks) {
    if (block.start < targetStart - offset || block.start >= targetStart || !activities.has(block.activityId)) continue;
    if (days && !days.has(Math.floor(block.start / DAY))) continue;
    if (block.seriesId && block.originalStart === block.start) continue;
    const { activityId, color, alerts, description, descriptionOverride } = block;
    const copy = { activityId, color, alerts, description, descriptionOverride, start: block.start + offset, end: block.end + offset };
    const identity = key(copy);
    if (existing.has(identity)) {
      skipped++;
    } else {
      additions.push(copy);
      existing.add(identity);
    }
  }
  return { additions, skipped };
}
