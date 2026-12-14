import assert from 'node:assert/strict';
import { test } from 'node:test';
import { DAY, localDay } from '../src/calendar.ts';
import { trayStatus } from '../src/tray/status.ts';

const day = localDay(new Date(2026, 11, 5)) * DAY;
const minute = day + 1108;
const block = (name, start, end) => ({ name, color: '#669c8a', start: day + start, end: day + end });

test('tray shows the ongoing task, elapsed fraction, and next activity', () => {
  const status = trayStatus([block('Exercise', 1140, 1200), block('Coding', 1020, 1140)], minute);
  assert.equal(status.current.name, 'Coding');
  assert.equal(status.minutesLeft, 32);
  assert.equal(status.progress, 88 / 120);
  assert.equal(status.next.name, 'Exercise');
});

test('ended blocks are excluded and next-day work remains visible', () => {
  const status = trayStatus([block('Coding', 1020, 1108), block('Tomorrow', DAY + 540, DAY + 600)], minute);
  assert.equal(status.current, undefined);
  assert.equal(status.next.name, 'Tomorrow');
});

test('tray prefers the current block that started first and counts overlaps', () => {
  const status = trayStatus([block('Later', 1090, 1120), block('Earlier', 1080, 1130)], minute);
  assert.equal(status.current.name, 'Earlier');
  assert.equal(status.additional, 1);
  assert.equal(status.next, undefined);
});

test('current ties use the earlier end and next ties use the longer duration', () => {
  const status = trayStatus([
    block('Longer', 1080, 1140), block('Shorter', 1080, 1130),
    block('Second next', 1200, 1240), block('First next', 1200, 1260),
  ], minute);
  assert.equal(status.current.name, 'Shorter');
  assert.equal(status.next.name, 'First next');
});

test('next counts only the earliest future group and preserves order for equal durations', () => {
  const blocks = [
    block('Late', 1215, 1300), block('Also late', 1215, 1250),
    block('Brief', 1200, 1220), block('Long', 1200, 1250), block('Equal', 1200, 1250),
  ];
  const before = trayStatus(blocks, day + 1199.99);
  assert.equal(before.next.name, 'Long');
  assert.equal(before.nextAdditional, 2);
  const atStart = trayStatus(blocks, day + 1200);
  assert.equal(atStart.additional, 2);
  assert.equal(atStart.next.name, 'Late');
  assert.equal(atStart.nextAdditional, 1);
  assert.equal(trayStatus(blocks, day + 1215).next, undefined);
});

test('equal next ranges follow calendar ID order across generated and saved blocks', () => {
  const status = trayStatus([
    { ...block('One-off', 1200, 1250), id: 'z' },
    { ...block('Repeat', 1200, 1250), id: 'repeat:a:20' },
  ], minute);
  assert.equal(status.next.name, 'Repeat');
  assert.equal(status.nextAdditional, 1);
});
