import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  blockForActivity, copyWeek, DAY, dayLayout, dragRange, editBlockDetails, editClockRange,
  headerDate, moveRange, pickerOptions, plannedTimeByActivity, removeSavedActivity,
} from '../src/calendar.ts';

const block = (id, start, end, activityId = 'study') => ({ id, start, end, activityId, color: '#387e6e' });
const layout = (blocks, day = 0) => dayLayout(blocks, day).map(({ id, lane, lanes, start, end }) =>
  [id, lane, lanes, start, end]);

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
  assert.deepEqual(dragRange(1, 645, 601, 15), { start: 2040, end: 2085 });
  assert.deepEqual(dragRange(1, 601, 645, 15), { start: 2040, end: 2085 });
  assert.equal(dragRange(1, 601, 605, 15), null);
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
