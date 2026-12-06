import assert from 'node:assert/strict';
import test from 'node:test';
import { createOverlapPlacer, DAWKLY_CARD_STYLE, FIXTURE_CARD_STYLE } from './overlapLayout.ts';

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

const fixturePlacer = createOverlapPlacer(FIXTURE_CARD_STYLE);
const dawklyPlacer = createOverlapPlacer(DAWKLY_CARD_STYLE);

function boxesOf(placer, events, W) {
  const map = placer(events, W, e => e);
  assert.equal(map.size, events.length);
  return events.map(e => {
    const p = map.get(e.id);
    assert.ok(p, `missing ${e.id}`);
    assert.ok(Number.isFinite(p.startInset) && p.startInset >= -1e-6 && p.startInset < 1, `bad startInset ${p.startInset}`);
    assert.ok(Number.isFinite(p.endInset) && p.endInset >= 0 && p.startInset + p.endInset < 1 + 1e-6, `bad endInset ${p.endInset}`);
    return { left: p.startInset * W, right: (1 - p.endInset) * W, order: p.order };
  });
}

test('Narrow rows with international names indents Review interview notes cleanly at 12..14px', () => {
  const events = mk([
    ['Réunion de préparation', 0, 73],
    ['Ăn trưa', 5, 61],
    ['1:1', 35, 67],
    ['Review interview notes', 59, 116],
  ]);
  for (const W of [140, 165, 220, 320, 390]) {
    const boxes = boxesOf(fixturePlacer, events, W);
    assert.ok(boxes[0].left <= 0.5);
    assert.ok(boxes[3].left >= 11 && boxes[3].left <= 15, `W=${W}: Review left=${boxes[3].left}`);
    if (W >= 220) assert.ok(Math.abs(boxes[3].left - 14) <= 1.0, `W=${W}: Review left=${boxes[3].left}`);
  }
});

test('Long 8-card chain naturally emerges as clean 2-rail alternation without chain special-casing', () => {
  const events = mk([
    ['Call', 0, 80], ['Call', 42, 114], ['Coffee', 84, 152], ['Coffee', 126, 194],
    ['東京の調査', 168, 240], ['Call', 210, 290], ['東京の調査', 252, 332], ['Call', 294, 374],
  ]);
  for (const W of [165, 220, 390]) {
    const boxes = boxesOf(fixturePlacer, events, W);
    const lefts = [...new Set(boxes.map(b => Math.round(b.left)))].sort((a, b) => a - b);
    assert.equal(lefts.length, 2, `W=${W}: expected 2 rails, got ${lefts}`);
    assert.equal(lefts[0], 0);
    assert.ok(Math.abs(lefts[1] - W / 2) <= 2);
  }
});

test('Staggered pair + solo and same-start pair produce exact canonical arrangements', () => {
  const stagger = mk([['Plan the week', 10, 75], ['Review notes', 48, 112], ['Inbox', 133, 163]]);
  const sb = boxesOf(fixturePlacer, stagger, 220);
  assert.equal(Math.round(sb[0].left), 0);
  assert.ok(Math.abs(sb[1].left - 14) <= 1);
  assert.equal(Math.round(sb[2].left), 0);

  const pair = mk([['Design review', 0, 90], ['Client sync', 0, 75]]);
  const pb = boxesOf(fixturePlacer, pair, 220);
  assert.equal(Math.round(pb[0].left), 0);
  assert.ok(Math.abs(pb[1].left - 110) <= 2);
});

test('Dawkly real card style preset (12px/10px, pad 7/5, radius 5) works across desktop column widths', () => {
  const events = mk([
    ['Deep work', 0, 120],
    ['Interview: Priya', 15, 60],
    ['QA', 15, 45],
    ['Lunch with the whole team', 70, 130],
    ['Hi', 90, 115],
  ]);
  for (const W of [95, 145, 220]) {
    const boxes = boxesOf(dawklyPlacer, events, W);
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

test('Edge cases emerge cleanly without crashes, NaN, or out-of-bounds geometry', () => {
  assert.equal(dawklyPlacer([], 200, e => e).size, 0);
  assert.equal(dawklyPlacer(mk([['Solo', 0, 60]]), 0, e => e).size, 0);
  assert.equal(dawklyPlacer(mk([['Solo', 0, 60]]), -50, e => e).size, 0);

  // Zero-height, inverted-height, tiny (<18px), empty title, emoji, CJK, and very long text
  const weird = [
    { id: 'z', title: '', top: 10, bottom: 10, time: '09:00–09:00', showTime: false },
    { id: 'inv', title: '   ', top: 40, bottom: 20, time: '', showTime: true },
    { id: 'tiny', title: '🚀🔥', top: 10, bottom: 15, time: '09:00–09:05', showTime: true },
    { id: 'long', title: 'Long '.repeat(30) + 'Đọc tài liệu 東京の調査', top: 10, bottom: 90, time: '09:00–10:00', showTime: true },
  ];
  const wb = boxesOf(dawklyPlacer, weird, 120);
  assert.equal(wb.length, weird.length);

  // Extreme narrow width (35px) with 6 concurrent cards
  const tight = mk(Array.from({ length: 6 }, (_, i) => [`Task ${i}`, i * 2, 60 + i * 2]));
  const tb = boxesOf(dawklyPlacer, tight, 35);
  assert.ok(tb.every(b => b.left >= 0 && b.right <= 35 + 1e-4 && b.right > b.left));

  // Heavy concurrency (12 simultaneous starts)
  const twelve = mk(Array.from({ length: 12 }, (_, i) => [`Meeting ${i}`, 0, 120 - i * 5]));
  const b12 = boxesOf(dawklyPlacer, twelve, 140);
  assert.equal(b12.length, 12);
  // Simultaneous starts stay longest-to-shortest behind-to-front
  for (let i = 1; i < 12; i++) assert.ok(b12[i - 1].order < b12[i].order);
});
