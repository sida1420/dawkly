import { test } from 'node:test';
import assert from 'node:assert/strict';
import { DAY, plannedTimeByActivity, weekOf } from '../src/calendar.ts';
import {
  analyze, breakRepeat, materializeHistory, nextOccurrences, planRepeat, repeatSettings,
  replaceOccurrences, resolveWindow, saveRepeat,
} from '../src/recurrence.ts';

const tue = Date.UTC(2026, 11, 8) / 86_400_000;
const nine = 9 * 60;
const at = (offset, minute = nine) => (tue + offset) * DAY + minute;
const activity = { id: 'reading', name: 'Reading', color: '#fe357a' };
const source = { id: 'source', activityId: activity.id, start: at(0), end: at(0, 600),
  color: activity.color, description: 'Novel', alerts: { before: 'off', start: 'sound', end: 'off', sound: 'default' } };
const workspace = (...blocks) => ({ activities: [activity], blocks });
const save = (changes = {}, block = source, now = at(-1)) => {
  const s = workspace(block);
  return saveRepeat(s, block, { ...repeatSettings(s, block), ...changes }, 1, now);
};
const days = (schedule, from = 0, until = 28) =>
  resolveWindow(schedule, at(from, 0), at(until, 0)).sort((a, b) => a.start - b.start);
const move = (block, minutes) => ({ ...block, start: block.start + minutes, end: block.end + minutes });
const roundTrip = data => JSON.parse(JSON.stringify(data));

test('conversion preserves source identity, inherits only scheduled fields, and anchors the original week start', () => {
  const block = { ...source, note: 'Borrow book', reaction: '👍' };
  const s = roundTrip(save({ interval: 2, weekdays: [0, 2, 4], minute: 547, duration: 40 }, block));
  assert.equal(s.blocks.length, 1);
  assert.equal(s.series[0].firstDay, 1);
  const resolved = days(s, -3, 21);
  assert.deepEqual(resolved.map(b => b.start), [0, 2, 5, 14, 16, 19].map(day => at(day, 547)));
  const [first, second] = resolved;
  assert.equal(first.id, block.id);
  assert.equal(first.end, at(0, 587));
  assert.equal(first.note, block.note);
  assert.equal(first.reaction, block.reaction);
  assert.equal(second.note, undefined);
  assert.equal(second.reaction, undefined);
  assert.deepEqual(second.alerts, source.alerts);
  assert.equal(second.description, source.description);
  assert.equal(second.originalStart, second.start);
  assert.equal(second.originalDay, tue + 2);
  assert.deepEqual(days(s, weekOf(tue, 0) - tue, weekOf(tue, 0) - tue + 7), resolved.slice(0, 2));
});

test('create is strictly after Save, even for a started source or excluded date', () => {
  const past = save({ minute: 600 }, source, at(0, 541));
  assert.deepEqual(past.blocks, [source]);
  assert.deepEqual(days(past, 0, 8).map(b => b.start), [at(0), at(7, 600)]);
  const excluded = save({ weekdays: [4] });
  assert.deepEqual(excluded.blocks, [source]);
  assert.deepEqual(days(excluded, 0, 10).map(b => b.start), [at(0), at(2), at(9)]);
  const earlier = save({ minute: 480 }, source, at(0, 480));
  assert.deepEqual(earlier.blocks, [source]);
  assert.equal(nextOccurrences(earlier, at(0))[0].start, at(7, 480));
});

test('preview rejects invalid settings, shows up to three starts, and keeps the inclusive overnight endpoint', () => {
  const s = workspace(source);
  const defaults = repeatSettings(s, source);
  const preview = changes => planRepeat(s, source, { ...defaults, ...changes }, 1, at(-1));
  for (const invalid of [{ weekdays: [] }, { interval: 0 }, { interval: 1.5 }, { duration: 0 },
    { minute: -1 }, { minute: DAY }, { untilDay: tue - 1 }]) assert.equal(preview(invalid), undefined);
  assert.deepEqual(preview({}).starts, [at(0), at(7), at(14)]);
  const settings = { interval: 2, unit: 'days', minute: 1410, untilDay: tue + 2 };
  assert.deepEqual(preview(settings).starts, [at(0, 1410), at(2, 1410)]);
  const saved = save(settings);
  const [tail] = days(saved, 3, 4);
  assert.equal(tail.end, at(3, 30));
  assert.equal(resolveWindow(saved, tail.end, at(7)).length, 0);
  assert.equal(resolveWindow(saved, at(2), tail.start).length, 0);
  assert.equal(plannedTimeByActivity(days(saved), tue + 3).get(activity.id), 30);
});

test('a group move and delete reserve original slots through restart, undo and a series time change', () => {
  const before = save();
  const [first, second, third] = days(before);
  const moved = move(second, DAY);
  const changed = roundTrip(replaceOccurrences(before, [second, third], [moved]));
  assert.deepEqual(days(changed).map(b => b.start), [first.start, moved.start, at(21)]);
  assert.deepEqual(days(before).map(b => b.start), [at(0), at(7), at(14), at(21)]);
  assert.deepEqual(days(changed, 8, 9), [moved]);
  const updated = saveRepeat(changed, moved, { ...repeatSettings(changed, moved), minute: 600, duration: 40 }, 0, at(4));
  assert.deepEqual(days(updated).map(b => b.start), [at(0), at(8), at(21, 600)]);
  const [history, override, ordinary] = days(updated);
  assert.equal(history.end, first.end);
  assert.equal(override.end, moved.end);
  assert.equal(override.originalDay, tue + 7);
  assert.equal(ordinary.end - ordinary.start, 40);
  assert.deepEqual(updated.series[0].deletedDays, [tue + 14]);
  assert.equal(updated.series[0].periods[1].anchorDay, tue);
  assert.equal(updated.series[0].firstDay, 1);
});

test('new cadence uses the scheduled cutoff, keeps matching overrides, detaches removed edits and discards removed deletions', () => {
  const s = save();
  const [, second, third, fourth, fifth] = days(s, 0, 35);
  const revised = replaceOccurrences(s, [second, third, fourth, fifth],
    [move(second, DAY), { ...third, note: 'detached' }, { ...fourth, color: '#443322' }]);
  const updated = saveRepeat(revised, second, { ...repeatSettings(s, second), interval: 2, minute: 600 }, 0, at(2));
  assert.equal(updated.series[0].periods[1].anchorDay, tue + 7);
  assert.deepEqual(updated.series[0].deletedDays, []);
  const blocks = days(updated, 7, 35);
  assert.deepEqual(blocks.map(b => b.start), [at(8), at(14), at(21, 600)]);
  assert.equal(blocks[1].seriesId, undefined);
  assert.equal(blocks[1].note, 'detached');
  assert.equal(blocks[2].color, '#443322');
  const restored = saveRepeat(updated, blocks[0], { ...repeatSettings(updated, blocks[0]), interval: 1 }, 1, at(2));
  const all = days(restored, 7, 35);
  assert.equal(all.length, 5);
  assert.equal(new Set(all.map(block => block.id)).size, all.length);
});

test('break keeps history, running, and edited future occurrences only, leaving the previous schedule undoable', () => {
  const s = save();
  const [, running, edited, ordinary] = days(s);
  const changed = replaceOccurrences(s, [edited], [{ ...edited, reaction: '😴' }]);
  const broken = breakRepeat(changed, running.seriesId, running.start);
  assert.deepEqual(days(broken).map(b => b.start), [at(0), running.start, edited.start]);
  assert.ok(broken.blocks.every(b => !b.seriesId && b.originalDay === undefined && b.originalStart === undefined));
  assert.ok(broken.blocks.some(b => b.reaction === '😴'));
  assert.equal(days(changed).at(-1).id, ordinary.id);
  assert.deepEqual(breakRepeat(s, running.seriesId, at(-1)).blocks, []);
});

test('catch up adds elapsed starts exactly once on repeated launch and does not expand future history', () => {
  const saved = save();
  const after = materializeHistory(saved, at(21, 541));
  assert.deepEqual(after.blocks.map(b => b.start), [at(0), at(7), at(14)]);
  const reopened = roundTrip(after);
  assert.equal(materializeHistory(reopened, at(21, 541)), reopened);
  assert.equal(days(reopened).length, 4);
  const later = materializeHistory(reopened, at(21, 600));
  assert.equal(later.blocks.length, 4);
  assert.equal(materializeHistory(later, at(21, 600)), later);
});

test('next starts include sparser rules beyond the current week, deleted slots, moves, and longest ties', () => {
  const s = save({ interval: 20 });
  const [, b, c] = days(s, 0, 300);
  const changed = replaceOccurrences(s, [b, c], [move(c, DAY)]);
  const tied = { ...source, id: 'long', start: at(420), end: at(420) + 120 };
  changed.blocks.push(tied);
  assert.deepEqual(nextOccurrences(changed, source.start).map(b => b.start), [at(281)]);
  assert.deepEqual(nextOccurrences(changed, at(281)).map(b => b.end), [at(420) + 120, at(420) + 60]);
});

test('Analyze recognizes recent daily and alternate-day patterns and ignores stale pairs', () => {
  for (const interval of [1, 2]) {
    const second = { ...move(source, DAY * interval), id: 'second' };
    const matches = analyze(workspace(source, second), second.end);
    assert.equal(matches.length, 1);
    assert.equal(matches[0].days, interval);
    assert.deepEqual(analyze(workspace(source, second), at(18)), []);
  }
});

test('Analyze suggests only exact recent weekly matches, preserves evidence and suppresses covered slots', () => {
  const later = { ...move(source, DAY * 7), id: 'later', end: at(7, 620), description: 'Updated' };
  const s = workspace(source, later);
  const now = at(7, 620);
  assert.deepEqual(analyze(s, now), [{ kind: 'repeat', activityId: activity.id, evidence: [source, later] }]);
  assert.deepEqual(analyze(workspace(source, move(later, 1)), now + 1), []);
  assert.deepEqual(analyze(s, now - 1), []);
  assert.deepEqual(analyze(s, now + DAY * 7), []);
  const accepted = saveRepeat(s, later, repeatSettings(s, later), 1, now, true);
  assert.deepEqual(accepted.blocks, [source, later]);
  assert.deepEqual(analyze(accepted, now), []);
  const [next] = nextOccurrences(accepted, now);
  assert.equal(next.start, at(14));
  assert.equal(next.end, at(14, 620));
  assert.equal(next.description, 'Updated');
});

test('Analyze uses only the two latest originally elapsed single-weekly slots and requires both moves to have ended', () => {
  const s = save();
  const [, a, b, c] = days(s);
  const moved = replaceOccurrences(s, [a, b], [move(a, 60), move(b, DAY)]);
  const now = at(16);
  assert.deepEqual(analyze(moved, at(15)), []);
  assert.deepEqual(analyze(moved, now).map(item => item.kind), ['break']);
  assert.deepEqual(analyze(moved, at(22)), []);
  for (const update of [[], [{ ...c, end: c.end + 40 }], [{ ...c, note: 'Same start', reaction: '👍' }]]) {
    assert.deepEqual(analyze(replaceOccurrences(moved, [c], update), at(22)), []);
  }
  for (const settings of [{ unit: 'days' }, { weekdays: [2, 4] }, { interval: 2 }]) {
    const other = save(settings);
    const blocks = days(other, 0, 31);
    const changed = replaceOccurrences(other, blocks, blocks.map(block => move(block, 5)));
    assert.deepEqual(analyze(changed, at(30, 610)), []);
  }
});

test('editing after a running occurrence preserves it, excludes elapsed starts, and keeps only eligible edited future links', () => {
  const s = save();
  const [, current, future, later] = days(s);
  const moved = move(future, 12 * DAY);
  const changed = replaceOccurrences(s, [future, later], [moved, { ...later, description: 'Separate' }]);
  const next = saveRepeat(changed, current, { ...repeatSettings(s, current), untilDay: tue + 14, minute: 588 }, 1, at(7, 552));
  assert.deepEqual(days(next, 7, 8), [current]);
  assert.deepEqual(days(next, 14, 15), []);
  const [retained] = days(next, 26, 27);
  assert.equal(retained.seriesId, future.seriesId);
  assert.equal(retained.originalDay, tue + 14);
  assert.equal(retained.start, moved.start);
  const [detached] = days(next, 21, 22);
  assert.equal(detached.seriesId, undefined);
  assert.equal(detached.description, 'Separate');
});

test('an ended original slot moved into a future week stays absent during history catch-up', () => {
  const s = save();
  const [, second, third] = days(s);
  const changed = replaceOccurrences(s, [second, third], [move(second, 22 * DAY)]);
  const caughtUp = materializeHistory(roundTrip(changed), at(22));
  assert.deepEqual(days(caughtUp, 0, 30).map(b => b.start), [at(0), at(21), at(29), at(28)].sort((a, b) => a - b));
  assert.equal(caughtUp.blocks.filter(b => b.originalDay === tue + 7).length, 1);
  assert.equal(caughtUp.blocks.filter(b => b.originalDay === tue + 14).length, 0);
});

test('a daily cadence on a different weekday does not suppress a real weekly suggestion', () => {
  const latest = { ...move(source, 7 * DAY), id: 'latest' };
  const elsewhere = { ...move(source, 8 * DAY), id: 'elsewhere' };
  const s = save({ unit: 'days', interval: 7 }, elsewhere);
  s.blocks.push(source, latest);
  assert.deepEqual(analyze(s, at(7, 605)).map(item => item.kind), ['repeat']);
});
