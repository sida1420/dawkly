import { dateAt, DAY, firstMinute, lastMinute, nameKey, overlapsWindow, timeLabel, type Schedule } from './calendar.ts';
import { resolveWindow } from './recurrence.ts';

type RangeBlock = { activity: string; color: string; description: string; start: string; end: string; note?: string };
export type RangeFile = { format: 'Dawkly range'; version: 1; from: string; through: string; blocks: RangeBlock[] };

export function dateInput(day: number) {
  return dateAt(day).toISOString().slice(0, 10);
}

export function dayNumber(value: string) {
  if (typeof value !== 'string' || !/^\d{4}-\d\d-\d\d$/.test(value) || value.startsWith('0000')) return NaN;
  const day = Date.parse(value) / 86400000;
  return Number.isInteger(day) && dateInput(day) === value ? day : NaN;
}

function localMinute(text: string) {
  if (typeof text !== 'string' || !/^\d{4}-\d\d-\d\dT(?:[01]\d|2[0-3]):[0-5]\d$/.test(text)) return NaN;
  return dayNumber(text.slice(0, 10)) * DAY + Number(text.slice(11, 13)) * 60 + Number(text.slice(-2));
}

function stamp(value: number) {
  return dateInput(Math.floor(value / DAY)) + 'T' + timeLabel(value);
}

export function exportRange(schedule: Schedule, from: number, through: number, notes: boolean): RangeFile {
  if (!(from <= through)) throw new Error('Choose a valid date range.');
  const names = new Map(schedule.activities.map(item => [item.id, item.name]));
  const blocks = resolveWindow(schedule, from * DAY, (through + 1) * DAY).map(block => ({
    activity: names.get(block.activityId)!, color: block.color, description: block.description ?? '',
    start: stamp(block.start), end: stamp(block.end), ...(notes && block.note ? { note: block.note } : {}),
  }));
  return { format: 'Dawkly range', version: 1, from: dateInput(from), through: dateInput(through), blocks };
}

export function parseRange(json: string): RangeFile {
  const file = JSON.parse(json);
  if (file?.format !== 'Dawkly range' || file.version !== 1 || !Array.isArray(file.blocks))
    throw new Error('Choose a Dawkly range file (version 1).');
  const from = dayNumber(file.from), through = dayNumber(file.through);
  if (!(from <= through)) throw new Error('Invalid date range.');
  for (const [index, entry] of file.blocks.entries()) {
    const start = localMinute(entry?.start), end = localMinute(entry?.end);
    if (!(start < end) || start < firstMinute || end > lastMinute || !overlapsWindow({ start, end }, from * DAY, (through + 1) * DAY)
        || typeof entry.activity !== 'string' || !nameKey(entry.activity) || entry.activity.trim().length > 60
        || typeof entry.color !== 'string' || !/^#[0-9a-f]{6}$/i.test(entry.color)
        || typeof entry.description !== 'string' || entry.description.length > 500
        || (entry.note !== undefined && typeof entry.note !== 'string')) {
      throw new Error('Invalid block ' + (index + 1) + '. No blocks imported.');
    }
  }
  return file;
}

export function planImport(file: RangeFile, schedule: Schedule, id: () => string) {
  const activities = [...schedule.activities];
  const named = new Map(activities.filter(item => !item.removedFromLibrary).map(item => [nameKey(item.name), item]));
  const blocks = [...schedule.blocks];
  const key = (name: string, start: number, end: number) => JSON.stringify([name, start, end]);
  const existing = new Set<string>();
  const names = new Map(activities.map(item => [item.id, nameKey(item.name)]));
  // Only resolve the incoming start dates. A sparse file can span many years.
  const days = new Set<number>();
  for (const item of file.blocks) days.add(Math.floor(localMinute(item.start) / DAY));
  for (const block of schedule.blocks) existing.add(key(names.get(block.activityId)!, block.start, block.end));
  if (schedule.series?.length) {
    for (const day of days) {
      for (const block of resolveWindow(schedule, day * DAY, (day + 1) * DAY))
        existing.add(key(names.get(block.activityId)!, block.start, block.end));
    }
  }
  let skipped = 0;
  for (const item of file.blocks) {
    const name = nameKey(item.activity);
    const start = localMinute(item.start), end = localMinute(item.end);
    const identity = key(name, start, end);
    if (existing.has(identity)) { skipped++; continue; }
    existing.add(identity);
    let activity = named.get(name);
    if (!activity) {
      activity = { id: id(), name: item.activity.trim(), color: item.color };
      activities.push(activity);
      named.set(name, activity);
    }
    blocks.push({
      id: id(), activityId: activity.id, start, end, color: item.color, description: item.description,
      descriptionOverride: item.description !== (activity.description ?? ''), note: item.note, alerts: activity.alerts,
    });
  }
  return { schedule: { ...schedule, activities, blocks }, added: file.blocks.length - skipped, skipped };
}
