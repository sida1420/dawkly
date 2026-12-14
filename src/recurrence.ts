import { DAY, dateAt, firstMinute, lastMinute, independentBlock, localDay, overlapsWindow, weekOf, type Block, type Schedule } from './calendar.ts';

export type RepeatSettings = {
  unit: 'days' | 'weeks';
  interval: number;
  weekdays: number[];
  minute: number;
  duration: number;
  untilDay?: number;
};

// A change from a date onward closes the previous period. Its cadence and
// original times still identify history, deletions and previously moved slots.
export type RepeatPeriod = RepeatSettings & { anchorDay: number; fromDay: number };
export type RepeatRule = {
  id: string;
  firstDay: number;
  template: Block;
  periods: RepeatPeriod[];
  deletedDays: number[];
};

const dayOf = (minute: number) => Math.floor(minute / DAY);
const weekday = (day: number) => dateAt(day).getUTCDay();

export function localNowMinute(date = new Date()) {
  return localDay(date) * DAY + date.getHours() * 60 + date.getMinutes();
}

// Seek to the first relevant interval rather than stepping from creation
// through every intervening day or imposing a horizon for sparse repeats.
function* slots(period: RepeatPeriod, firstDay: number, from: number, through = Infinity) {
  const { interval, minute, duration, anchorDay } = period;
  const lower = Math.max(from, period.fromDay, Math.ceil((firstMinute - minute) / DAY));
  const upper = Math.min(through, period.untilDay ?? Infinity, dayOf(lastMinute - minute - duration));
  if (lower > upper || interval < 1) return;
  if (period.unit === 'days') {
    const start = anchorDay + Math.ceil((lower - anchorDay) / interval) * interval;
    for (let day = start; day <= upper; day += interval) yield day;
    return;
  }
  const offsets = period.weekdays.map(day => (day - firstDay + 7) % 7).sort((a, b) => a - b);
  const stride = interval * 7;
  const origin = weekOf(anchorDay, firstDay);
  const start = origin + Math.floor((lower - origin) / stride) * stride;
  for (let week = start; week <= upper; week += stride) {
    for (const offset of offsets) {
      const day = week + offset;
      if (day >= lower && day <= upper) yield day;
    }
  }
}

function matches(period: RepeatPeriod, firstDay: number, day: number) {
  return slots(period, firstDay, day, day).next().value === day;
}

function periodAt(rule: RepeatRule, day: number) {
  return rule.periods.find(period => day >= period.fromDay && day <= (period.untilDay ?? Infinity));
}

function occurrence(rule: RepeatRule, period: RepeatPeriod, day: number): Block {
  const start = day * DAY + period.minute;
  return {
    ...rule.template, id: `repeat:${rule.id}:${day}`, seriesId: rule.id, originalDay: day,
    originalStart: start, start, end: start + period.duration,
  };
}

// A saved occurrence owns the whole slot, even if moved outside the requested
// window. Filter its actual range independently of the original day.
function* generated(schedule: Schedule, from: number, end: number, nextOnly = false) {
  if (!schedule.series?.length) return;
  const reserved = new Map(schedule.series.map(rule => [rule.id, new Set(rule.deletedDays)]));
  for (const block of schedule.blocks) {
    if (block.seriesId && block.originalDay !== undefined) reserved.get(block.seriesId)?.add(block.originalDay);
  }
  rules: for (const rule of schedule.series) {
    const saved = reserved.get(rule.id)!;
    for (const period of rule.periods) {
      const lower = dayOf(from - period.minute - (nextOnly ? 0 : period.duration)) + 1;
      const upper = Math.ceil((end - period.minute) / DAY) - 1;
      for (const day of slots(period, rule.firstDay, lower, upper)) {
        if (saved.has(day)) continue;
        yield occurrence(rule, period, day);
        if (nextOnly) continue rules;
      }
    }
  }
}

export function resolveWindow(schedule: Schedule, start: number, end: number): Block[] {
  if (end <= start) return [];
  const saved = schedule.blocks.filter(block => overlapsWindow(block, start, end));
  return saved.concat([...generated(schedule, start, end)]);
}

export function nextOccurrences(schedule: Schedule, now: number): Block[] {
  let earliest = Infinity;
  const tied: Block[] = [];
  function consider(block: Block) {
    if (block.start <= now || block.start > earliest) return;
    if (block.start < earliest) {
      tied.length = 0;
      earliest = block.start;
    }
    tied.push(block);
  }
  schedule.blocks.forEach(consider);
  for (const block of generated(schedule, now, Infinity, true)) consider(block);
  return tied.sort((a, b) => b.end - a.end || a.id.localeCompare(b.id));
}

export function materializeHistory(schedule: Schedule, now: number): Schedule {
  const additions = [];
  for (const block of generated(schedule, firstMinute, now)) {
    if (block.end <= now) additions.push(block);
  }
  return additions.length ? { ...schedule, blocks: schedule.blocks.concat(additions) } : schedule;
}

export function replaceOccurrences(schedule: Schedule, previous: readonly Block[], replacements: readonly Block[]): Schedule {
  const updates = new Map(replacements.map(block => [block.id, block]));
  const removed = new Set<string>();
  let series = schedule.series;
  for (const block of previous) {
    const update = updates.get(block.id);
    if (update) {
      if (block.seriesId) updates.set(block.id, { ...update, seriesId: block.seriesId,
        originalDay: block.originalDay, originalStart: block.originalStart });
    } else {
      removed.add(block.id);
      if (block.seriesId && block.originalDay !== undefined) {
        const day = block.originalDay;
        series = series?.map(rule => rule.id === block.seriesId && !rule.deletedDays.includes(day)
          ? { ...rule, deletedDays: [...rule.deletedDays, day] } : rule);
      }
    }
  }
  const blocks: Block[] = [];
  for (const saved of schedule.blocks) {
    if (removed.has(saved.id)) continue;
    blocks.push(updates.get(saved.id) ?? saved);
    updates.delete(saved.id);
  }
  blocks.push(...updates.values());
  return { ...schedule, blocks, series };
}

function detach({ seriesId, originalDay, originalStart, ...block }: Block): Block {
  return block;
}

function wasEdited(block: Block, rule: RepeatRule) {
  const period = periodAt(rule, block.originalDay!);
  const original = rule.template;
  const alerts = block.alerts;
  return !period || block.start !== block.originalStart || block.end - block.start !== period.duration
    || block.activityId !== original.activityId || block.color !== original.color
    || block.description !== original.description || block.descriptionOverride !== original.descriptionOverride
    || alerts?.before !== original.alerts?.before || alerts?.start !== original.alerts?.start
    || alerts?.end !== original.alerts?.end || alerts?.sound !== original.alerts?.sound
    || !!block.note || !!block.reaction;
}

export function breakRepeat(schedule: Schedule, seriesId: string, now: number): Schedule {
  const rule = schedule.series?.find(item => item.id === seriesId);
  if (!rule) return schedule;
  const current = materializeHistory(schedule, now);
  const blocks: Block[] = [];
  for (const block of current.blocks) {
    if (block.seriesId !== seriesId) blocks.push(block);
    else if (block.start <= now || wasEdited(block, rule)) blocks.push(detach(block));
  }
  // Running blocks have not been materialized yet.
  for (const block of generated(current, now, now + 1)) {
    if (block.seriesId === seriesId && block.start <= now) blocks.push(detach(block));
  }
  return { ...current, blocks, series: current.series!.filter(item => item.id !== seriesId) };
}

export function repeatSettings(schedule: Schedule, source: Block): RepeatSettings {
  const rule = schedule.series?.find(item => item.id === source.seriesId);
  const current = rule && periodAt(rule, source.originalDay!);
  if (current) {
    const { unit, interval, weekdays, minute, duration, untilDay } = current;
    return { unit, interval, weekdays: [...weekdays], minute, duration, untilDay };
  }
  const day = dayOf(source.start);
  return {
    unit: 'weeks', interval: 1, weekdays: [weekday(day)], minute: source.start - day * DAY,
    duration: source.end - source.start,
  };
}

function sameCadence(previous: RepeatPeriod, settings: RepeatSettings) {
  return previous.unit === settings.unit && previous.interval === settings.interval
    && (settings.unit === 'days' || (previous.weekdays.length === settings.weekdays.length
      && previous.weekdays.every(day => settings.weekdays.includes(day))));
}

function applyTiming(block: Block, rule: RepeatRule, newPeriod: RepeatPeriod, now: number) {
  if (block.start <= now) return block;
  const old = periodAt(rule, block.originalDay!)!;
  const start = block.originalDay! * DAY + newPeriod.minute;
  // The whole range is one override. Color, description, activity and alerts
  // are independent and follow the saved snapshot, not activity defaults.
  const overridden = block.start !== block.originalStart || block.end - block.start !== old.duration;
  return overridden ? { ...block, originalStart: start }
    : { ...block, originalStart: start, start, end: start + newPeriod.duration };
}

export function planRepeat(schedule: Schedule, source: Block, settings: RepeatSettings, firstDay: number, now: number, analyzed = false) {
  const { minute, duration, interval, weekdays, unit, untilDay } = settings;
  if (!Number.isInteger(interval) || interval < 1 || interval > 2_147_483_647 ||
      !Number.isInteger(minute) || minute < 0 || minute >= DAY ||
      !Number.isInteger(duration) || duration < 1 ||
      (unit === 'weeks' && (!weekdays.length || new Set(weekdays).size !== weekdays.length ||
        weekdays.some(day => !Number.isInteger(day) || day < 0 || day > 6))) ||
      (untilDay !== undefined && (!Number.isInteger(untilDay) || untilDay > dayOf(lastMinute)))) return;

  const rule = !analyzed ? schedule.series?.find(item => item.id === source.seriesId) : undefined;
  const selectedDay = rule ? source.originalDay! : dayOf(source.start);
  const selected = rule && periodAt(rule, selectedDay);
  const anchorDay = selected && sameCadence(selected, settings) ? selected.anchorDay : selectedDay;
  const today = dayOf(now);
  const todayPeriod = rule && periodAt(rule, today);
  // Keep earlier periods through today's slot if that start has passed.
  const alreadyStarted = todayPeriod && matches(todayPeriod, rule!.firstDay, today)
    && today * DAY + todayPeriod.minute <= now;
  const cutoff = Math.max(selectedDay, today + (alreadyStarted ? 1 : 0));
  const skipSource = !rule && (analyzed || source.start <= now);
  const fromDay = Math.max(cutoff, selectedDay + (skipSource ? 1 : 0), dayOf(now - minute) + 1);
  const period: RepeatPeriod = { unit, interval, weekdays: unit === 'weeks' ? [...weekdays] : [],
    minute, duration, untilDay, anchorDay, fromDay };

  const starts: number[] = [];
  const reserved = new Set(rule?.deletedDays);
  // A moved slot can precede or follow any number of ordinary starts. Merge
  // its effective range with the first three unreserved starts for preview.
  if (rule) {
    for (const block of schedule.blocks) {
      if (block.seriesId !== rule.id) continue;
      const day = block.originalDay!;
      reserved.add(day);
      if (block.start > now && matches(period, rule.firstDay, day)) {
        starts.push(applyTiming(block, rule, period, now).start);
      }
    }
  }
  let ordinary = 0;
  for (const day of slots(period, rule?.firstDay ?? firstDay, fromDay)) {
    if (reserved.has(day)) continue;
    starts.push(day * DAY + minute);
    if (++ordinary === 3) break;
  }
  if (starts.length) return { period, cutoff, starts: starts.sort((a, b) => a - b).slice(0, 3), rule };
}

export function saveRepeat(schedule: Schedule, source: Block, settings: RepeatSettings, firstDay: number,
  now: number, analyzed = false): Schedule {
  const plan = planRepeat(schedule, source, settings, firstDay, now, analyzed);
  if (!plan) return schedule;
  const { period, cutoff, rule } = plan;
  if (!rule) {
    const template = independentBlock(source, source.id);
    const created: RepeatRule = {
      id: crypto.randomUUID(), firstDay, template, periods: [period], deletedDays: [],
    };
    const day = dayOf(source.start);
    let blocks = schedule.blocks;
    if (!analyzed && source.start > now && matches(period, firstDay, day)) {
      const slot = occurrence(created, period, day);
      blocks = blocks.map(block => block.id === source.id
        ? { ...slot, id: source.id, note: source.note, reaction: source.reaction } : block);
    }
    return { ...schedule, blocks, series: [...schedule.series ?? [], created] };
  }

  const current = materializeHistory(schedule, now);
  const periods = rule.periods.filter(item => item.fromDay < cutoff).map(item =>
    (item.untilDay ?? Infinity) < cutoff ? item : { ...item, untilDay: cutoff - 1 });
  const retained = (day: number) => matches(period, rule.firstDay, day);
  const deletedDays = rule.deletedDays.filter(day => day < cutoff || retained(day));
  const updated = { ...rule, periods: [...periods, period], deletedDays };
  const blocks: Block[] = [];
  for (const block of current.blocks) {
    if (block.seriesId !== rule.id || block.originalDay! < cutoff) {
      blocks.push(block);
    } else if (retained(block.originalDay!)) {
      blocks.push(applyTiming(block, rule, period, now));
    } else if (block.start <= now || wasEdited(block, rule)) {
      // A later edit can bring this slot back, so free its generated ID.
      const detached = detach(block);
      if (block.id.startsWith(`repeat:${rule.id}:`)) detached.id = crypto.randomUUID();
      blocks.push(detached);
    }
  }
  return { ...current, blocks, series: current.series!.map(item => item.id === rule.id ? updated : item) };
}

export type RepeatSuggestion = {
  kind: 'repeat' | 'break';
  days?: number;
  evidence: [Block, Block];
  activityId: string;
};

function weeklyEvidence(schedule: Schedule, rule: RepeatRule, now: number): [Block, Block] | undefined {
  const current = rule.periods.at(-1);
  if (!current || current.unit !== 'weeks' || current.interval !== 1 || current.weekdays.length !== 1) return;
  // Only recommend ending an active rule. A missing or deleted slot must
  // interrupt the streak, so first identify the slots without their overrides.
  const outstanding = dayOf(now - current.minute) + 1;
  if (slots(current, rule.firstDay, outstanding).next().done) return;
  const recent: number[] = [];
  for (let i = rule.periods.length - 1; i >= 0 && recent.length < 2; i--) {
    const period = rule.periods[i];
    if (!sameCadence(period, current)) return;
    const until = Math.min(period.untilDay ?? Infinity, dayOf(now - period.minute - period.duration));
    const last = until - (weekday(until) - period.weekdays[0] + 7) % 7;
    for (let day = last; day >= period.fromDay && recent.length < 2; day -= 7) recent.push(day);
  }
  if (recent.length !== 2) return;
  const [latest, previous] = recent.map(day =>
    schedule.blocks.find(block => block.seriesId === rule.id && block.originalDay === day));
  if (previous && latest && previous.end <= now && latest.end <= now &&
      previous.start !== previous.originalStart && latest.start !== latest.originalStart) return [previous, latest];
}

function coveredByRule(rule: RepeatRule, block: Block, now: number) {
  if (rule.template.activityId !== block.activityId) return false;
  const day = dayOf(block.start);
  const minute = block.start - day * DAY;
  const from = dayOf(now - minute) + 1;
  // The weekday sequence of either cadence cycles after at most seven slots.
  for (const period of rule.periods) {
    if (period.minute !== minute) continue;
    let checked = 0;
    for (const slot of slots(period, rule.firstDay, from)) {
      if ((slot - day) % 7 === 0) return true;
      if (++checked === 7) break;
    }
  }
  return false;
}

export function analyze(schedule: Schedule, now: number): RepeatSuggestion[] {
  const suggestions: RepeatSuggestion[] = [];
  for (const rule of schedule.series ?? []) {
    const evidence = weeklyEvidence(schedule, rule, now);
    if (evidence && evidence[0].originalStart! >= now - 14 * DAY) suggestions.push({ kind: 'break', activityId: rule.template.activityId, evidence });
  }

  const key = (activity: string, start: number) => activity + ':' + start;
  const elapsed = new Map<string, Block>();
  for (const block of schedule.blocks) {
    if (block.start >= now - 14 * DAY && block.end <= now && !block.seriesId)
      elapsed.set(key(block.activityId, block.start), block);
  }
  const suggested = new Set<string>();
  for (const latest of [...elapsed.values()].sort((a, b) => b.start - a.start)) {
    const slot = key(latest.activityId, latest.start % DAY);
    if (suggested.has(slot)) continue;
    for (const days of [1, 2, 7]) {
      const gap = days * DAY;
      if (latest.end + gap <= now) continue;
      const previous = elapsed.get(key(latest.activityId, latest.start - gap));
      if (!previous) continue;
      if (schedule.series?.some(rule => coveredByRule(rule, latest, now))) break;
      suggestions.push({ kind: 'repeat', activityId: latest.activityId, evidence: [previous, latest],
        ...(days === 7 ? {} : { days }) });
      suggested.add(slot);
      break;
    }
  }
  return suggestions;
}
