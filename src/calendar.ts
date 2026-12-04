export const DAY = 24 * 60;
const DAY_MS = 86_400_000;

export type Interval = { start: number; end: number };
export type AlertMode = 'default' | 'popup' | 'sound' | 'both' | 'off';
export type ReminderEvent = 'before' | 'start' | 'end';
export type ReminderSound = 'Chime' | 'Soft bell' | 'silent' | `custom:${number}`;
export type SoundOption = { id: ReminderSound; name: string };
export type Alerts = Record<ReminderEvent, AlertMode> & { sound: ReminderSound | 'default' };
export type Activity = { id: string; name: string; color: string; description?: string; archived?: boolean; removedFromLibrary?: boolean; alerts?: Alerts };
export type Block = Interval & { id: string; activityId: string; color: string; description?: string; descriptionOverride?: boolean; alerts?: Alerts };
export type Schedule = { activities: Activity[]; blocks: Block[] };
export type Segment = Interval & { id: string; block: Block; lane: number; lanes: number };
export type PickerOption = { kind: 'select' | 'create' | 'restore'; name: string; activity?: Activity };

export const defaultAlerts: Alerts = { before: 'default', start: 'default', end: 'default', sound: 'default' };
export const alertModes = [
  { id: 'off', name: 'Off' },
  { id: 'popup', name: 'Popup only' },
  { id: 'sound', name: 'Sound only' },
  { id: 'both', name: 'Popup and sound' },
] as const;
export const builtInSounds: SoundOption[] = [
  { id: 'Chime', name: 'Chime' },
  { id: 'Soft bell', name: 'Soft bell' },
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

export function intervalLabel(start: number, end: number, clock: '24' | '12' = '24') {
  const endLabel = end === DAY && clock === '24' ? '24:00' : timeLabel(end, clock);
  return `${timeLabel(start, clock)} - ${endLabel}`;
}

export function editClockRange(interval: Interval, startTime: string, endTime: string): Interval | null {
  function minute(time: string) {
    if (!/^(?:[01]\d|2[0-3]):[0-5]\d$/.test(time)) return NaN;
    const [hour, minute] = time.split(':').map(Number);
    return hour * 60 + minute;
  }

  const start = minute(startTime);
  const end = minute(endTime);
  const completeDays = Math.floor((interval.end - interval.start) / DAY);
  const endOffset = (completeDays + (end < start ? 1 : 0)) * DAY;
  if (!Number.isFinite(start) || !Number.isFinite(end) || end + endOffset <= start) return null;
  const origin = Math.floor(interval.start / DAY) * DAY;
  return { start: origin + start, end: origin + endOffset + end };
}

export function snapMinute(value: number, snap: number) {
  return Math.max(0, Math.min(DAY, Math.round(value / snap) * snap));
}

export function dragRange(day: number, origin: number, pointer: number, snap: number): Interval | null {
  const first = day * DAY + snapMinute(origin, snap);
  const last = day * DAY + snapMinute(pointer, snap);
  return first === last ? null : { start: Math.min(first, last), end: Math.max(first, last) };
}

export function moveRange(interval: Interval, origin: number, pointer: number, snap: number): Interval {
  const delta = Math.round((pointer - origin) / snap) * snap;
  return { start: interval.start + delta, end: interval.end + delta };
}

export function dayLayout(blocks: Block[], day: number, from = 0, to = DAY): Segment[] {
  const origin = day * DAY;
  const segments = blocks
    .filter(block => block.start < origin + to && block.end > origin + from)
    .map(block => ({
      id: block.id, block, start: Math.max(from, block.start - origin),
      end: Math.min(to, block.end - origin), lane: 0, lanes: 1,
    }))
    .sort((a, b) => a.start - b.start || b.end - a.end || a.id.localeCompare(b.id));

  let cluster: Segment[] = [];
  let laneEnds: number[] = [];
  let clusterEnd = 0;
  function finishCluster() {
    for (const segment of cluster) segment.lanes = laneEnds.length;
    cluster = [];
    laneEnds = [];
  }

  for (const segment of segments) {
    if (segment.start >= clusterEnd) finishCluster();
    const lane = laneEnds.findIndex(end => end <= segment.start);
    segment.lane = lane === -1 ? laneEnds.length : lane;
    laneEnds[segment.lane] = segment.end;
    cluster.push(segment);
    clusterEnd = Math.max(clusterEnd, segment.end);
  }
  finishCluster();
  return segments;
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
  const hasScheduledBlocks = schedule.blocks.some(block => block.activityId === id);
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

export function nameKey(name: string) {
  return name.trim().normalize('NFKC').toLowerCase();
}

export function pickerOptions(activities: Activity[], query: string): PickerOption[] {
  const key = nameKey(query);
  const savedActivities = activities.filter(activity => !activity.removedFromLibrary);
  const exact = savedActivities.find(activity => nameKey(activity.name) === key);
  const matches: PickerOption[] = savedActivities
    .filter(activity => !activity.archived && activity.id !== exact?.id && nameKey(activity.name).includes(key))
    .map(activity => ({ kind: 'select', name: activity.name, activity }));

  if (exact) {
    return [{ kind: exact.archived ? 'restore' : 'select', name: exact.name, activity: exact }, ...matches];
  }
  if (key) matches.push({ kind: 'create', name: query.trim() });
  return matches;
}

export function copyWeek(blocks: Block[], targetWeek: number, activities: Set<string>) {
  const targetStart = targetWeek * DAY;
  const offset = 7 * DAY;
  const key = (block: Pick<Block, 'activityId' | 'start' | 'end'>) => JSON.stringify([block.activityId, block.start, block.end]);
  const existing = new Set(blocks.map(key));
  const additions: Omit<Block, 'id'>[] = [];
  let skipped = 0;

  for (const block of blocks) {
    if (block.start < targetStart - offset || block.start >= targetStart || !activities.has(block.activityId)) continue;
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
