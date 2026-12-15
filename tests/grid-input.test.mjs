import assert from 'node:assert/strict';
import { test } from 'node:test';
import { DAY, daySegments } from '../src/calendar.ts';
import { dragMode, planTransfer } from '../src/timetable/transfer.ts';
import { countdown, dragInterval, durationText, fineAnchor, navigateSegments, noteExcerpt, wiggleDetector } from '../src/timetable/gridInput.ts';

const block = (id, start, end, extra = {}) => ({ id, start, end, activityId: 'a', color: '#123456', ...extra });
const resolve = blocks => (start, end) => blocks.filter(item => item.start < end && item.end > start);
const push = (source, target, ...neighbors) =>
  planTransfer([source], target, 'push', resolve([source, ...neighbors]))?.blocks.map(({ id, start, end }) => [id, start, end]);

test('move and copy use the grabbed member and keep exact group offsets across midnight', () => {
  const anchor = block('a', 99, 138, { note: 'here', description: 'Doc', reaction: '👍', seriesId: 'series', originalDay: 0, originalStart: 99 });
  const member = block('b', -38, 14);
  const sources = [anchor, member];
  const destination = 7 * DAY + 99;
  const moved = planTransfer(sources, destination, 'move', resolve([]));
  assert.deepEqual(moved.blocks[0], { ...anchor, start: destination, end: destination + 39 });
  assert.equal(moved.blocks[1].start, 7 * DAY - 38);
  const copy = planTransfer(sources, destination, 'copy', resolve([]));
  assert.deepEqual(copy.blocks[0], block('a', destination, destination + 39, { description: 'Doc' }));
  assert.equal(copy.blocks[1].end, 7 * DAY + 14);
  assert.equal(planTransfer(sources, anchor.start, 'copy', resolve([])), null);
  assert.equal(planTransfer(sources, destination, 'push', resolve([])), null);
  assert.equal(anchor.note, 'here');
  assert.deepEqual([dragMode(false,false), dragMode(true,false), dragMode(false,true), dragMode(true,true)], ['move', 'copy', 'push', 'move']);
});

test('push consumes gaps and moves overlapping neighbors independently in timetable order', () => {
  const a = block('a', 400, 440);
  const neighbors = [block('short', 540, 565), block('long', 540, 580), block('c', 630, 650), block('d', 665, 695)];
  assert.deepEqual(push(a, 520, ...neighbors), [['a',520,560], ['long',560,600], ['short',560,585]]);
  assert.deepEqual(push(a, 530, ...neighbors), [['a',530,570], ['long',570,610], ['short',570,595]]);
  assert.deepEqual(push(a, 520, block('long',540,600),block('untouched',570,620),block('later',610,640)),
    [['a',520,560], ['long',560,620], ['later',620,650]]);
  assert.deepEqual(push(a, 500, ...neighbors), [['a',500,540]]);
  const nested = [block('outer',540,630), block('inner',580,595)];
  assert.deepEqual(push(a,530,...nested), [['a',530,570],['outer',570,660]]);
  assert.deepEqual(push(a,550,...nested), [['a',550,590],['outer',590,680],['inner',590,605]]);
  assert.deepEqual(push(block('a', 980, 1020), 600, ...neighbors),
    [['a',600,640], ['c',580,600]]);
  assert.deepEqual(push(block('a', 980, 1020), 560, ...neighbors),
    [['a',560,600], ['short',535,560], ['long',520,560]]);
  assert.deepEqual(push(block('a', 980, 1020), 560, block('outer',420,580), block('nested',510,530)),
    [['a',560,600], ['outer',400,560]]);
});

test('push backtracks to the final feasible minute at a boundary and never moves an overnight block', () => {
  const a = block('a', 500, 550);
  assert.deepEqual(push(a, 1410, block('late',1390,1430)), [['a',1350,1400], ['late',1400,1440]]);
  assert.deepEqual(push(a, 1350, block('late',1320,1370), block('fixed',1381,1500)),
    [['a',1281,1331], ['late',1331,1381]]);
  assert.deepEqual(push(a, 31, block('early',42,82), block('fixed',-35,31)), [['a',71,121], ['early',31,71]]);
  assert.deepEqual(push(a, DAY + 500, block('newDay',DAY + 500,DAY + 590)),
    [['a',DAY + 500,DAY + 550], ['newDay',DAY + 550,DAY + 640]]);
  assert.equal(push(block('fixed',-20,45),60), undefined);
  assert.equal(push(a, 1400, block('fixed',540,1590)), undefined);
});

test('Shift anchors a visible endpoint at any scale and normal snapping resumes on release', () => {
  const source = { day: 0, minute: 527 };
  const pointer = { day: 0, minute: 602, y: 148 };
  const first = dragInterval(source, pointer, 15, 0);
  assert.deepEqual(first, { start: 525, end: 600 });
  const fine = fineAnchor(source, pointer, 148, 15, first);
  const next = { day: 0, minute: 625, y: 154 };
  assert.deepEqual(dragInterval(source, next, 15, 0, fine), { start: 525, end: 606 });
  assert.deepEqual(dragInterval(source, next, 15, 0), { start: 525, end: 630 });
  assert.deepEqual(dragInterval(source, next, 15, 0, fineAnchor(source, source, 134, 15)), { start:525,end:545 });
  const overnight = { ...source, minute: 125, block: block('night', -47, 125), edge: 'end' };
  const precise = fineAnchor(overnight, overnight, 120, 15);
  assert.deepEqual(dragInterval(overnight, {day: 1, minute: 173, y: 130}, 15, 0, precise), { start:-47,end:135 });
  assert.deepEqual(dragInterval(overnight, {day: 0, minute: 0, y: -100}, 15, 0, precise), { start:-47,end:0 });
  const moving = { ...overnight, edge: undefined };
  assert.deepEqual(dragInterval(moving, {day: 8, minute: 173, y: 130}, 15, 7, fineAnchor(moving,moving,120,15)),
    { start:8*DAY-37,end:8*DAY+135 });
  assert.deepEqual([45,60,75].map(durationText), ['45 min','1h','1h 15 min']);
});

test('arrows skip empty days, distinguish equal starts, and use the focused overnight segment', () => {
  const blocks = [block('x',500,560), block('long',DAY * 2 + 500,DAY * 2 + 620),
    block('short',DAY * 2 + 500,DAY * 2 + 590), block('edge',DAY * 2 + 400,DAY * 2 + 500), block('night',DAY * 3 - 45,DAY * 3 + 10)];
  const days = [0,1,2,3].map(day => daySegments(blocks, day));
  const go = (day,key,id) => navigateSegments(days,day,'Arrow' + key,id,0)?.segment.id;
  assert.equal(go(0,'Right','x'),'long');
  assert.equal(go(2,'Down','long'),'short');
  assert.equal(go(2,'Up','short'),'long');
  assert.equal(go(0,'Down','x'),'edge');
  assert.equal(go(2,'Up','edge'),'x');
  assert.equal(navigateSegments(days,2,'Home','short',0).segment.id,'x');
  assert.equal(navigateSegments(days,2,'End','short',0).segment.id,'night');
  assert.equal(go(3,'Left','night'),'edge');
  assert.equal(go(2,'Right','night'),'night');
  assert.equal(go(0,'Up','x'),undefined);
  assert.equal(go(3,'Right','night'),undefined);
});

test('note limits use graphemes, countdown uses whole minutes, and wiggle needs deliberate reversals', () => {
  const text = '👨‍👩‍👧‍👧'.repeat(39) + 'e\u0301';
  assert.equal(noteExcerpt(text), text);
  assert.equal(noteExcerpt(text + 'z'), text + '…');
  assert.equal(countdown(0.5), 'Starts in <1 min');
  assert.equal(countdown(2.75), 'Starts in 2 min');
  const detector = wiggleDetector();
  for (const [i, x] of [0, 11, 0].entries()) {
    assert.equal(detector.sample({x, y: 0}, 100*i), false);
  }
  assert.equal(detector.sample({x: 11, y: 0}, 300), true);
  const sample = (time, y = 0) => [0,11,0,11].some((x,i) => detector.sample({x,y:y*i},time+150*i));
  assert.equal(sample(1500,30),false);
  assert.equal(sample(2600,3),true);
  assert.equal(sample(3300),false);
  assert.equal(sample(5000),true);
});

test('resizing either edge keeps one snap interval, even with Shift', () => {
  const target = block('off-grid', 483, 577);
  for (const snap of [5, 10, 15, 30, 60]) {
    for (const edge of ['start', 'end']) {
      const source = { day: 0, minute: target[edge], block: target, edge };
      const point = { day: 0, minute: edge === 'start' ? 660 : 420, y: edge === 'start' ? 200 : -200 };
      const expected = edge === 'start' ? { start: 577 - snap, end: 577 } : { start: 483, end: 483 + snap };
      assert.deepEqual(dragInterval(source, point, snap, 0), expected);
      assert.deepEqual(dragInterval(source, point, snap, 0, fineAnchor(source, source, 0, snap)), expected);
    }
  }
});

test('resizing respects midnight when a saved block is shorter than the new snap', () => {
  const source = { day: 0, minute: 0, block: block('early', 0, 10), edge: 'start' };
  const point = { day: 0, minute: 30, y: 30 };
  assert.equal(dragInterval(source, point, 15, 0), null);
  assert.deepEqual(dragInterval({ ...source, edge: 'end', minute: 10 }, point, 15, 0), { start: 0, end: 25 });
});
