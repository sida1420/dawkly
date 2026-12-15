import { DAY, dragRange, groupMoveDelta, moveRange, snapMinute, type Block, type Interval, type Segment } from '../calendar.ts';
import type { Point } from './selection';

export type Slot = { day: number; minute: number };
export type Edge = 'start' | 'end';
export type Drag = Slot & { block?: Block; edge?: Edge; group?: Block[] };
export type FineAnchor = { day: number; y: number; value: number };

const clip = (minute: number, day: number) => Math.min((day + 1) * DAY, Math.max(day * DAY, minute));
const snappedSlot = ({ day, minute }: Slot, snap: number) => day * DAY + snapMinute(minute, snap);

export function fineAnchor(source: Drag, point: Slot, y: number, snap: number, preview?: Interval): FineAnchor {
  const initial = source.block;
  const fixed = snappedSlot(source, snap);
  const value = initial
    ? (preview ?? initial)[source.edge ?? 'start']
    : !preview ? fixed : preview.start === fixed ? preview.end : preview.start;
  return { day: point.day, y, value };
}

export function dragInterval(source: Drag, point: Slot & { y: number }, snap: number, week: number, fine?: FineAnchor): Interval | null {
  const { block, edge, day, group } = source;
  const exact = fine && fine.value + Math.round(point.y - fine.y) + (edge ? 0 : (point.day - fine.day) * DAY);
  if (!block) {
    if (exact === undefined) return dragRange(day, source.minute, point.day, point.minute, snap);
    const first = snappedSlot(source, snap);
    const last = clip(exact, point.day);
    return first === last ? null : { start: Math.min(first, last), end: Math.max(first, last) };
  }

  const origin = day * DAY + source.minute;
  const pointer = (edge ? day : point.day) * DAY + point.minute;
  const shifted = moveRange(block, origin, pointer, snap);
  if (edge === 'start') {
    const start = Math.min(block.end - snap, clip(exact ?? shifted.start, day));
    return start < day * DAY ? null : { start, end: block.end };
  }
  if (edge === 'end') {
    const end = Math.max(block.start + snap, clip(exact ?? shifted.end, day));
    return end > (day + 1) * DAY ? null : { start: block.start, end };
  }

  let delta = exact === undefined ? shifted.start - block.start : exact - block.start;
  if (group) {
    // Clamp the group as a whole in the destination week, keeping original offsets.
    const firstDay = day - ((day - week) % 7 + 7) % 7;
    const turn = (week - firstDay) * DAY;
    delta = turn + groupMoveDelta(group, firstDay, 0, delta - turn, fine ? 1 : snap);
  }
  return { start: block.start + delta, end: block.end + delta };
}

export function durationText(minutes: number) {
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  return [hours && hours + 'h', rest && rest + ' min'].filter(Boolean).join(' ');
}

export function countdown(minutes: number) {
  return minutes < 1 ? 'Starts in <1 min' : 'Starts in ' + Math.floor(minutes) + ' min';
}

export function navigateSegments(days: Segment[][], index: number, key: string, id: string | undefined, minute: number) {
  const here = days[index];
  const current = here.findIndex(segment => segment.id === id);
  const step = key === 'ArrowUp' || key === 'ArrowLeft' ? -1 : 1;
  if (key === 'Home' || key === 'End') {
    const order = key === 'Home' ? days : [...days].reverse();
    const column = order.find(day => day.length);
    if (!column) return;
    return { index: days.indexOf(column), segment: column[key === 'Home' ? 0 : column.length - 1] };
  }
  if (key === 'ArrowUp' || key === 'ArrowDown') {
    const target = current >= 0 ? current + step : step > 0 ? 0 : here.length - 1;
    if (here[target]) return { index, segment: here[target] };
    for (let next = index + step; days[next]; next += step) {
      const column = days[next];
      if (column.length) return { index: next, segment: column[step > 0 ? 0 : column.length - 1] };
    }
    return;
  }
  const time = here[current]?.start ?? minute;
  for (let next = index + step; days[next]; next += step) {
    let best: Segment | undefined;
    let distance = Infinity;
    for (const segment of days[next]) {
      const inside = segment.start <= time && time < segment.end;
      const gap = inside ? -1 : Math.min(Math.abs(segment.start - time), Math.abs(segment.end - time));
      if (gap < distance) { best = segment; distance = gap; }
    }
    if (best) return { index: next, segment: best };
  }
}

const characters = new Intl.Segmenter(undefined, { granularity: 'grapheme' });
export function noteExcerpt(text: string) {
  let count = 0;
  for (const part of characters.segment(text)) {
    if (++count > 40) return text.slice(0, part.index) + '…';
  }
  return text;
}

export function wiggleDetector() {
  let strokes: { time: number; travel: number }[] = [];
  let edge: (Point & { time: number }) | undefined;
  let direction = 0;
  let cooldown = 0;
  function reset() { strokes = []; edge = undefined; direction = 0; }
  function sample(point: Point, time: number) {
    if (time < cooldown) return false;
    if (!edge || time - edge.time > 360) {
      reset();
      edge = { ...point, time };
      return false;
    }
    const dx = point.x - edge.x;
    if (dx * direction > 0) {
      edge = { ...point, time };
      return false;
    }
    if (Math.abs(dx) < 9) return false;
    strokes = strokes.filter(s => time - s.time <= 650).slice(-2);
    strokes.push({ time: edge.time, travel: Math.abs(dx) - Math.abs(point.y - edge.y) });
    edge = { ...point, time };
    direction = Math.sign(dx);
    if (strokes.length !== 3 || strokes.reduce((sum, s) => sum + s.travel, 0) <= 0) return false;
    reset();
    cooldown = time + 1000;
    return true;
  }
  return { reset, sample };
}
