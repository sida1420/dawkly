import assert from 'node:assert/strict';
import { test } from 'node:test';
import * as calendar from '../src/calendar.ts';
import * as selection from '../src/timetable/selection.ts';

const { DAY } = calendar;
const rect = (left, top, right, bottom) => ({ left, top, right, bottom });

test('a rectangle selects visible lanes and deduplicates segments of the same block', () => {
  const bounds = selection.selectionRect({ x: 190, y: 84 }, { x: 125, y: 30 });
  assert.deepEqual(bounds, rect(125, 30, 190, 84));
  assert.deepEqual([...selection.intersectingBlockIds(bounds, [
    { id: 'left lane', bounds: rect(100, 40, 121, 85) },
    { id: 'overnight', bounds: rect(124, 40, 148, 85) },
    { id: 'overnight', bounds: rect(150, 30, 174, 48) },
    { id: 'other', bounds: rect(174, 57, 198, 72) },
  ])], ['overnight', 'other']);
});

test('a group receives one snapped shift across days, preserving exact offsets', () => {
  const blocks = [{ start: DAY + 487, end: DAY + 533 }, { start: 2 * DAY + 712, end: 2 * DAY + 795 }];
  assert.equal(calendar.groupMoveDelta(blocks, 0, DAY + 487, 2 * DAY + 514, 15), DAY + 30);
  assert.equal(calendar.groupMoveDelta(blocks, 0, 2 * DAY + 514, DAY + 487, 15), -DAY - 30);
});

test('a group stops at the week edges on a snap step and can already straddle an edge', () => {
  const blocks = [{ start: 20, end: 63 }, { start: 6 * DAY + 1362, end: 7 * DAY - 19 }];
  assert.equal(calendar.groupMoveDelta(blocks, 0, 90, 0, 15), -15);
  assert.equal(calendar.groupMoveDelta(blocks, 0, 90, 150, 15), 15);
  const overnight = [{ start: -22, end: 27 }, blocks[0]];
  assert.equal(calendar.groupMoveDelta(overnight, 0, 90, 0, 15), 0);
  assert.equal(calendar.groupMoveDelta(overnight, 0, 90, 150, 15), 60);
});
