import assert from 'node:assert/strict';
import * as calendar from '../src/calendar.ts';
import { test } from 'node:test';
import {
  blockForActivity, copyWeek, DAY, dayLayout, dragRange, editBlockDetails, editClockRange,
  headerDate, moveRange, pickerSuggestions, plannedTimeByActivity, removeSavedActivity, saveBlockDetails,
} from '../src/calendar.ts';

const block = (id, start, end, activityId = 'study') => ({ id, start, end, activityId, color: '#387e6e' });
const pickerOptions = (activities, query) => pickerSuggestions(activities, query).options;
const layout = (blocks, day = 0) => dayLayout(blocks, day).map(({ id, lane, lanes, start, end }) =>
  [id, lane, lanes, start, end]);

test('the active range uses only the current and previous calendar weeks and counts overlap once', () => {
  const current = 14;
  const daytime = [7, 8, 14, 15].map(date => block(`shift-${date}`, date * DAY + 540, date * DAY + 1020));
  const midnight = block('midnight', 16 * DAY, 16 * DAY + 120);
  const overlaps = Array.from({ length: 8 }, (_, index) => ({ ...midnight, id: `overlap-${index}` }));
  const irrelevant = [block('older', 2 * DAY, 3 * DAY), block('future', 21 * DAY, 22 * DAY)];
  assert.deepEqual(calendar.timetableActiveRange([...daytime, ...overlaps, ...irrelevant], current), { start: 540, end: 1020 });
  assert.equal(calendar.timetableActiveRange(irrelevant, current), undefined);
});

test('a short schedule gets an eight-hour range centered on its activity, capped at midnight', () => {
  assert.deepEqual(calendar.timetableActiveRange([block('midday', 600, 660)], 0), { start: 360, end: 840 });
  assert.deepEqual(calendar.timetableActiveRange([block('late', 1380, 1440)], 0), { start: 960, end: 1440 });
  assert.deepEqual(calendar.timetableActiveRange([block('all-day', 0, DAY)], 0), { start: 0, end: DAY });
});

test('an active scale tapers around a constant-height range and maps pixels back to the same time', () => {
  const linear = calendar.timetableScale();
  for (const range of [undefined, { start: 0, end: 480 }, { start: 540, end: 1020 }, { start: 960, end: DAY }]) {
    const scale = calendar.timetableScale(range, 1.5);
    assert.equal(scale.fractionAt(0), 0);
    assert.equal(scale.fractionAt(DAY), 1);
    for (let minute = 0; minute <= DAY; minute += 2.5) {
      assert.ok(Math.abs(scale.minuteAt(scale.fractionAt(minute)) - minute) < 1e-8);
    }
  }
  const adaptive = calendar.timetableScale({ start: 540, end: 1020 }, 1.5);
  const hour = (scale, start) => scale.fractionAt(start + 60) - scale.fractionAt(start);
  assert.ok(hour(adaptive, 540) > hour(linear, 540));
  assert.ok(Math.abs(hour(adaptive, 540) - hour(adaptive, 960)) < 1e-8);
  assert.ok(hour(adaptive, 480) < hour(adaptive, 540));
  assert.ok(hour(adaptive, 480) > hour(adaptive, 360));
  assert.equal(adaptive.minuteAt(-1), 0);
  assert.equal(adaptive.minuteAt(2), DAY);
});

test('the transition eases across several rows on both sides of the active range', () => {
  const scale = calendar.timetableScale({ start: 8 * 60, end: 16 * 60 }, 2);
  const heights = Array.from({ length: 24 }, (_, hour) => scale.fractionAt((hour + 1) * 60) - scale.fractionAt(hour * 60));
  const fullChange = heights[8] - heights[0];

  for (const edge of [heights.slice(3, 9), heights.slice(15, 21).reverse()]) {
    const steps = edge.slice(1).map((height, index) => height - edge[index]);
    assert.ok(steps.every(step => step > 0 && step < fullChange * 0.4));
    assert.ok(steps[0] < steps[1] && steps.at(-1) < steps.at(-2));
  }
});

test('larger Active range settings grow active rows while keeping the edge transition', () => {
  const range = { start: 0, end: 23 * 60 };
  let previousHeight = 1 / 24;
  for (const ratio of [1.25, 1.5, 1.75, 2]) {
    const scale = calendar.timetableScale(range, ratio);
    const active = scale.fractionAt(60);
    const outside = 1 - scale.fractionAt(range.end);
    assert.ok(active > previousHeight);
    assert.ok(active > outside);
    assert.ok(active / outside < ratio - 0.05);
    assert.equal(scale.fractionAt(DAY), 1);
    previousHeight = active;
  }
  for (const range of [undefined, { start: 0, end: DAY }]) {
    assert.equal(calendar.timetableScale(range, 2).fractionAt(720), 0.5);
  }
});

test('quick add keeps the chosen duration across midnight and preserves an explicit drag range', () => {
  assert.deepEqual(calendar.activityDraft(1410), { start: 1410, end: 1470 });
  assert.deepEqual(calendar.activityDraft(540, { defaultDuration: 25, lastDuration: 90 }), { start: 540, end: 565 });
  assert.deepEqual(calendar.activityDraft(540, { lastDuration: 90 }), { start: 540, end: 630 });
  const dragged = { start: 540, end: 580 };
  assert.equal(calendar.activityDraft(dragged, { defaultDuration: 25 }), dragged);
});

test('quick add clips a remembered resize to the next block while keeping the 60-minute clipping floor', () => {
  const original = block('study-block', 180, 240);
  const schedule = { activities: [{ id: 'study', name: 'Study', color: '#387e6e' }], blocks: [original] };
  const activity = calendar.editBlockTime(schedule, original, { start: 180, end: 300 }).activities[0];
  const meetings = [block('later', 660, 720), block('next', 630, 650), block('ends-at-start', 500, 540)];
  assert.deepEqual(calendar.activityDraft(540, activity, meetings), { start: 540, end: 630 });
  assert.deepEqual(calendar.activityDraft(590, activity, meetings), { start: 590, end: 650 });
  assert.deepEqual(calendar.activityDraft(640, activity, meetings), { start: 640, end: 700 });
  assert.deepEqual(calendar.activityDraft(540, { ...activity, defaultDuration: 120 }, meetings), { start: 540, end: 660 });
  const drawn = { start: 540, end: 660 };
  assert.equal(calendar.activityDraft(drawn, activity, meetings), drawn);
});

test('remembering a deliberate duration affects only the chosen activity and keeps its saved default', () => {
  const study = { id: 'study', name: 'Study', color: '#387e6e', defaultDuration: 25 };
  const lunch = { id: 'lunch', name: 'Lunch', color: '#387e6e' };
  const activities = calendar.rememberActivityDuration([study, lunch], 'study', 40);
  assert.deepEqual(activities, [{ ...study, lastDuration: 40 }, lunch]);
  assert.equal(activities[1], lunch);
  assert.deepEqual(calendar.activityDraft(540, activities[0]), { start: 540, end: 565 });
  assert.deepEqual(calendar.activityDraft(540, { ...activities[0], defaultDuration: undefined }), { start: 540, end: 580 });
});

test('the Edit time checkbox can save a default or keep the change on this block alone', () => {
  const study = { id: 'study', name: 'Study', color: '#387e6e', defaultDuration: 25, lastDuration: 35 };
  const original = block('study-block', 480, 540);
  const schedule = { activities: [study], blocks: [original, block('other-block', 600, 630)] };
  const range = { start: 480, end: 520 };
  const blockOnly = calendar.editBlockTime(schedule, original, range, 'block');
  assert.equal(blockOnly.blocks[0].end, 520);
  assert.equal(blockOnly.blocks[1], schedule.blocks[1]);
  assert.equal(blockOnly.activities, schedule.activities);
  const remembered = calendar.editBlockTime(schedule, original, range, 'default');
  assert.deepEqual(calendar.activityDraft(540, remembered.activities[0]), { start: 540, end: 580 });
  const sameTime = calendar.editBlockTime(schedule, original, original, 'default');
  assert.equal(sameTime.blocks, schedule.blocks);
  assert.equal(sameTime.activities[0].defaultDuration, 60);
  assert.equal(calendar.editBlockTime(schedule, original, original, 'block'), schedule);
});

test('overlap lanes stay independent and adjacent clusters regain full width', () => {
  assert.deepEqual(layout([
    block('b', 600, 660), block('a', 600, 720), block('c', 615, 675),
    block('d', 690, 720), block('e', 720, 735),
  ]), [
    ['a', 0, 3, 600, 720], ['b', 1, 3, 600, 660], ['c', 2, 3, 615, 675],
    ['d', 1, 3, 690, 720], ['e', 0, 1, 720, 735],
  ]);
});

test('overnight blocks are clipped to each day without adding a midnight block', () => {
  const blocks = [block('overnight', 1410, 1500), block('ends', 1390, 1440)];
  assert.deepEqual(layout(blocks), [['ends', 0, 2, 1390, 1440], ['overnight', 1, 2, 1410, 1440]]);
  assert.deepEqual(layout(blocks, 1), [['overnight', 0, 1, 0, 60]]);
});

test('selection snaps symmetrically and a zero-length selection has no draft', () => {
  assert.deepEqual(dragRange(1, 645, 1, 601, 15), { start: 2040, end: 2085 });
  assert.deepEqual(dragRange(1, 601, 1, 645, 15), { start: 2040, end: 2085 });
  assert.equal(dragRange(1, 601, 1, 605, 15), null);
});

test('dragging across day columns makes one snapped interval in either direction', () => {
  const expected = { start: DAY + 18 * 60, end: 3 * DAY + 9 * 60 };
  assert.deepEqual(dragRange(1, 1083, 3, 544, 15), expected);
  assert.deepEqual(dragRange(3, 544, 1, 1083, 15), expected);
  assert.deepEqual(dragRange(1, 540, 2, 540, 15), { start: DAY + 540, end: 2 * DAY + 540 });
  assert.equal(dragRange(1, DAY - 1, 2, 1, 15), null);
});

test('moving an exact-time block by whole snap steps preserves its minutes and duration', () => {
  const interval = block('study', 542, 578);
  assert.deepEqual(moveRange(interval, 545, 2002, 15), { start: 1997, end: 2033 });
});

test('matching ignores case and outer spaces and favors an exact saved activity', () => {
  const activities = [
    { id: 'abroad', name: 'Study abroad', color: '#387e6e' },
    { id: 'study', name: 'Study', color: '#387e6e' },
    { id: 'archive', name: 'Studio', color: '#387e6e', archived: true },
  ];
  assert.deepEqual(pickerOptions(activities, '  STUDY ').map(({ kind, name }) => [kind, name]), [
    ['select', 'Study'], ['select', 'Study abroad'],
  ]);
  assert.deepEqual(pickerOptions(activities, 'Studio').map(({ kind, name }) => [kind, name]), [['restore', 'Studio']]);
  assert.deepEqual(pickerOptions(activities, 'Stu').map(({ kind, name }) => [kind, name]), [
    ['select', 'Study abroad'], ['select', 'Study'], ['create', 'Stu'],
  ]);
});

test('removing a saved activity preserves its scheduled identity without reserving the name', () => {
  const study = { id: 'study', name: 'Study', color: '#387e6e', description: 'Old notes' };
  const unused = { id: 'unused', name: 'Unused', color: '#387e6e' };
  const blocks = [blockForActivity('existing', study, { start: 480, end: 540 })];
  const schedule = { activities: [study, unused], blocks };
  const updated = removeSavedActivity(schedule, study.id);
  assert.equal(updated.blocks, blocks);
  assert.deepEqual(updated.activities[0], { ...study, removedFromLibrary: true });
  assert.deepEqual(pickerOptions(updated.activities, 'Study'), [{ kind: 'create', name: 'Study' }]);
  const replacement = { ...study, id: 'replacement' };
  assert.equal(pickerOptions([...updated.activities, replacement], 'Study')[0].activity, replacement);
  assert.deepEqual(removeSavedActivity(updated, unused.id).activities, [updated.activities[0]]);
});

test('week copy skips matching schedules but keeps overlaps and overnight duration', () => {
  const source = [block('prior', -20, 10), block('a', 60, 100), block('b', 10050, 10100, 'coding')];
  const target = [block('exact', 10140, 10180), block('overlap', 20125, 20140)];
  const result = copyWeek([...source, ...target], 7, new Set(['study', 'coding']));
  assert.equal(result.skipped, 1);
  assert.deepEqual(result.additions.map(({ start, end, activityId }) => [start, end, activityId]), [[20130, 20180, 'coding']]);
});

test('the visible week includes blocks crossing either edge but excludes blocks that only touch it', () => {
  const end = 7 * DAY;
  const blocks = [
    block('ends at start', -60, 0), block('crosses start', -30, 30),
    block('starts at start', 0, 60), block('crosses end', end - 30, end + 30), block('starts at end', end, end + 60),
  ];
  assert.deepEqual(calendar.blocksInWeek(blocks, 0), blocks.slice(1, 4));
  assert.deepEqual(calendar.blocksInWeek(blocks, 7), blocks.slice(3));
});

test('weekday headers repeat the month only at the beginning of the week or month', () => {
  const monday = Date.UTC(2026, 10, 30) / 86_400_000;
  assert.deepEqual([0, 1, 2, 3].map(offset => headerDate(monday + offset, monday)), ['Nov 30', 'Dec 1', '2', '3']);
});

test('fit clips intervals at the configured hours without assigning lanes for hidden overlaps', () => {
  const blocks = [block('early', 300, 420), block('spanning', 390, 450), block('late', 1190, 1250)];
  assert.deepEqual(dayLayout(blocks, 0, 420, 1200).map(({ id, start, end, lanes }) => [id, start, end, lanes]), [
    ['spanning', 420, 450, 1], ['late', 1190, 1200, 1],
  ]);
});

test('planned time groups by activity and counts every allocation even during overlaps', () => {
  const blocks = [
    block('previous', -15, 30), block('overlap', 15, 60), block('parallel', 45, 90, 'coding'),
    block('boundary', 7 * DAY - 10, 7 * DAY + 20, 'coding'), block('next', 7 * DAY, 7 * DAY + 30),
  ];
  assert.deepEqual(plannedTimeByActivity(blocks, 0), new Map([['study', 75], ['coding', 55]]));
  assert.deepEqual(plannedTimeByActivity(blocks, 7), new Map([['coding', 20], ['study', 30]]));
});

test('clock-only edits keep exact minutes and allow an overnight end', () => {
  assert.deepEqual(editClockRange(block('night', 1410, 1470), '23:37', '00:18'), { start: 1417, end: 1458 });
  assert.deepEqual(editClockRange(block('day', 510, 600), '08:32', '10:07'), { start: 512, end: 607 });
  assert.equal(editClockRange(block('day', 510, 600), '08:32', '08:32'), null);
});

test('typed clock times support both display formats without rounding or accepting invalid hours', () => {
  assert.equal(calendar.clockMinutes('8:37'), 517);
  assert.equal(calendar.clockMinutes('8:37pm'), 1237);
  assert.equal(calendar.clockMinutes('12:00 AM'), 0);
  assert.equal(calendar.clockMinutes('12:00 PM'), 720);
  for (const invalid of ['24:00', '08:60', '0:12 AM', '13:30 PM', '8:3', '']) {
    assert.equal(calendar.clockMinutes(invalid), null);
  }
  assert.deepEqual(editClockRange(block('night', 1410, 1470), '11:37 PM', '12:18 AM'), { start: 1417, end: 1458 });
});

test('blocks inherit the current activity description and keep independent descriptions', () => {
  const activity = { id: 'study', name: 'Study', color: '#347660', description: 'Start with chapter 3.' };
  const first = blockForActivity('first', activity, { start: 480, end: 540 });
  const sibling = blockForActivity('sibling', activity, { start: 600, end: 660 });
  const edited = editBlockDetails(first, activity, 'Review notes.');
  const copy = copyWeek([edited, sibling], 7, new Set(['study']));
  assert.equal(first.description, 'Start with chapter 3.');
  assert.equal(sibling.description, 'Start with chapter 3.');
  assert.equal(activity.description, 'Start with chapter 3.');
  assert.deepEqual(copy.additions.map(item => item.description), ['Review notes.', 'Start with chapter 3.']);
  assert.deepEqual(copy.additions.map(item => item.descriptionOverride), [true, false]);
});

test('saving a block description as default changes future blocks and preserves existing siblings', () => {
  const activity = { id: 'study', name: 'Study', color: '#347660', description: 'Old description' };
  const current = blockForActivity('current', activity, { start: 480, end: 540 });
  const sibling = blockForActivity('sibling', activity, { start: 600, end: 660 });
  const schedule = { activities: [activity], blocks: [current, sibling] };
  const localEdit = saveBlockDetails(schedule, current, activity, 'New description');
  assert.equal(localEdit.activities, schedule.activities);
  const saved = saveBlockDetails(localEdit, localEdit.blocks[0], activity, undefined, true);
  assert.equal(saved.blocks, localEdit.blocks);
  assert.equal(saved.blocks[1], sibling);
  assert.equal(blockForActivity('next', saved.activities[0], current).description, 'New description');
  assert.equal(activity.description, 'Old description');

  const cleared = saveBlockDetails(saved, saved.blocks[0], saved.activities[0], '', true);
  assert.equal(cleared.activities[0].description, '');
  assert.equal(cleared.blocks[0].description, '');
  assert.equal(cleared.blocks[1].description, 'Old description');
});

test('changing activity replaces inherited text but keeps custom and intentionally blank descriptions', () => {
  const study = { id: 'study', name: 'Practice', color: '#347660', description: 'Read a chapter.' };
  const coding = { id: 'coding', name: 'Practice', color: '#385ea1', description: 'Check the failing test.' };
  const inherited = blockForActivity('first', study, { start: 480, end: 540 });
  const reassigned = editBlockDetails(inherited, coding);
  const custom = editBlockDetails(inherited, study, 'Bring notes.');
  const blank = editBlockDetails(inherited, study, '');
  assert.deepEqual([reassigned.activityId, reassigned.description, reassigned.descriptionOverride], ['coding', 'Check the failing test.', false]);
  assert.equal(reassigned.color, inherited.color);
  assert.equal(editBlockDetails(custom, coding).description, 'Bring notes.');
  assert.equal(editBlockDetails(blank, coding).description, '');
  assert.equal(editBlockDetails(blank, coding).descriptionOverride, true);
  assert.equal(study.description, 'Read a chapter.');
  assert.equal(coding.description, 'Check the failing test.');
});
