import assert from 'node:assert/strict';
import test from 'node:test';
import { createOverlapPlacer, DAWKLY_CARD_STYLE, FIXTURE_CARD_STYLE } from '../src/overlapLayout.ts';

const PX = 1.4;
const clock = m => String(9 + Math.floor(m / 60)).padStart(2, '0') + ':' + String(m % 60).padStart(2, '0');
const mk = list =>
  list.map(([title, start, end], i) => ({
    id: `b${i}`,
    title,
    top: start * PX,
    bottom: end * PX,
    time: `${clock(start)}–${clock(end)}`,
    showTime: (end - start) * PX >= 36,
  }));

function boxesOf(placer, events, W) {
  const map = placer(events, W, e => e);
  assert.equal(map.size, events.length);
  return events.map(e => {
    const p = map.get(e.id);
    assert.ok(p, `missing placement for ${e.id}`);
    assert.ok(Number.isFinite(p.startInset) && p.startInset >= 0 && p.startInset < 1);
    assert.ok(Number.isFinite(p.endInset) && p.endInset >= 0 && p.startInset + p.endInset < 1 + 1e-6);
    return { left: p.startInset * W, right: (1 - p.endInset) * W, order: p.order };
  });
}

test('narrow rows with international names indents late clean stagger normally across all widths', () => {
  const placer = createOverlapPlacer(FIXTURE_CARD_STYLE);
  const events = mk([
    ['Réunion de préparation', 0, 73],
    ['Ăn trưa', 5, 61],
    ['1:1', 35, 67],
    ['Review interview notes', 59, 116],
  ]);
  for (const W of [140, 165, 220, 320, 390]) {
    const boxes = boxesOf(placer, events, W);
    assert.ok(boxes[0].left <= 0.5);
    assert.ok(boxes[3].left >= 11 && boxes[3].left <= 15, `W=${W}: Review left=${boxes[3].left}`);
    if (W >= 220) assert.ok(Math.abs(boxes[3].left - 14) <= 1.0);
  }
});

test('long 8-card chain uses clean 2-rail alternation at standard widths', () => {
  const placer = createOverlapPlacer(FIXTURE_CARD_STYLE);
  const events = mk([
    ['Call', 0, 80], ['Call', 42, 114], ['Coffee', 84, 152], ['Coffee', 126, 194],
    ['東京の調査', 168, 240], ['Call', 210, 290], ['東京の調査', 252, 332], ['Call', 294, 374],
  ]);
  for (const W of [165, 220, 390]) {
    const boxes = boxesOf(placer, events, W);
    const lefts = [...new Set(boxes.map(b => Math.round(b.left)))].sort((a, b) => a - b);
    assert.equal(lefts.length, 2);
    assert.equal(lefts[0], 0);
    assert.ok(Math.abs(lefts[1] - W / 2) <= 2);
  }
});

test('dawkly card style preset handles realistic desktop widths and enforces positive overlap separation', () => {
  const placer = createOverlapPlacer(DAWKLY_CARD_STYLE);
  const events = mk([
    ['Deep work', 0, 120],
    ['Interview: Priya', 15, 60],
    ['QA', 15, 45],
    ['Lunch with the whole team', 70, 130],
    ['Hi', 90, 115],
  ]);
  for (const W of [95, 145, 220]) {
    const boxes = boxesOf(placer, events, W);
    assert.equal(Math.round(boxes[0].left), 0);
    for (let i = 0; i < events.length; i++) {
      for (let j = 0; j < events.length; j++) {
        if (i === j || boxes[j].order <= boxes[i].order) continue;
        if (events[j].top < events[i].bottom && events[j].bottom > events[i].top) {
          assert.ok(boxes[j].left >= boxes[i].left + 5.9, `W=${W}: close pair (${i},${j})`);
        }
      }
    }
  }
});

test('per-cluster LRU cache produces identical placements to uncached solves and isolates shifted times', () => {
  const cached = createOverlapPlacer({ ...DAWKLY_CARD_STYLE, clusterCacheSize: 64 });
  const uncached = createOverlapPlacer({ ...DAWKLY_CARD_STYLE, clusterCacheSize: 0 });
  const morning = mk([['Standup', 0, 60], ['Quarterly planning review', 0, 90], ['1:1', 0, 45]]);
  const afternoon = morning.map(e => ({ ...e, top: e.top + 300, bottom: e.bottom + 300 }));

  const first = boxesOf(cached, morning, 150);
  const second = boxesOf(cached, afternoon, 150);
  const ref = boxesOf(uncached, morning, 150);

  assert.deepEqual(first, ref);
  assert.deepEqual(second, ref);
});

test('degenerate inputs and extreme narrow/crowded clusters stay bounded and finite', () => {
  const placer = createOverlapPlacer(DAWKLY_CARD_STYLE);
  assert.equal(placer([], 150, e => e).size, 0);
  assert.equal(placer(mk([['Solo', 0, 60]]), 0, e => e).size, 0);

  const weird = [
    { id: 'z', title: '', top: 10, bottom: 10, time: '09:00–09:00', showTime: false },
    { id: 'inv', title: '   ', top: 40, bottom: 20, time: '', showTime: true },
    { id: 'tiny', title: '🚀🔥', top: 10, bottom: 15, time: '09:00–09:05', showTime: true },
    { id: 'long', title: 'Long '.repeat(25) + 'Đọc tài liệu 東京の調査', top: 10, bottom: 90, time: '09:00–10:00', showTime: true },
  ];
  boxesOf(placer, weird, 110);

  const tight = mk(Array.from({ length: 8 }, (_, i) => [`Task ${i}`, i * 2, 60 + i * 2]));
  boxesOf(placer, tight, 40);

  const twelve = mk(Array.from({ length: 12 }, (_, i) => [`Meeting ${i}`, 0, 120 - i * 5]));
  const b12 = boxesOf(placer, twelve, 140);
  for (let i = 1; i < 12; i++) assert.ok(b12[i - 1].order < b12[i].order);
});
