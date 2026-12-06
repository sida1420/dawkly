import assert from 'node:assert/strict';
import test from 'node:test';
import { createTrackCascadeV3Placer } from './trackCascadeV3.ts';
import { createScorerV2 } from './scorerV2.ts';

const PX = 1.4;
const clock = m => String(9 + Math.floor(m / 60)).padStart(2, '0') + ':' + String(m % 60).padStart(2, '0');
const mk = list =>
  list.map(([title, start, end], i) => ({
    id: String(i),
    title,
    top: start * PX,
    bottom: end * PX,
    time: `${clock(start)}–${clock(end)}`,
    showTime: (end - start) * PX >= 36,
  }));

const place = createTrackCascadeV3Placer();
const scorer = createScorerV2();

function toBoxes(events, W) {
  const map = place(events, W, e => e);
  return events.map(e => {
    const b = map.get(e.id);
    assert.ok(b, `missing placement for ${e.id}`);
    return { left: b.startInset * W, right: (1 - b.endInset) * W, order: b.order };
  });
}

test('Narrow rows with international names indents Review interview notes normally across all widths', () => {
  const events = mk([
    ['Réunion de préparation', 0, 73],
    ['Ăn trưa', 5, 61],
    ['1:1', 35, 67],
    ['Review interview notes', 59, 116],
  ]);

  for (const W of [140, 165, 220, 320, 390]) {
    const boxes = toBoxes(events, W);
    const reviewLeft = boxes[3].left;
    const reunionLeft = boxes[0].left;
    assert.ok(reunionLeft <= 0.5, `W=${W}: Réunion should anchor at 0, got ${reunionLeft}`);
    assert.ok(
      reviewLeft >= 10 && reviewLeft <= 18,
      `W=${W}: Review interview notes should indent Réunion normally (10..18px), got ${reviewLeft.toFixed(1)}px`,
    );
    if (W >= 320) {
      assert.ok(
        Math.abs(reviewLeft - 14) <= 1.5,
        `W=${W}: Review interview notes should sit right at ~14px normal indent, got ${reviewLeft.toFixed(1)}px`,
      );
      const rep = scorer.score(events, boxes, W);
      assert.ok(rep.rows.every(r => r.title >= r.titleTotal - 0.1), `W=${W}: all titles should be fully readable`);
    }
  }
});

test('Long 8-card chain uses clean alternating 2 rails at standard desktop widths', () => {
  const events = mk([
    ['Call', 0, 80],
    ['Call', 42, 114],
    ['Coffee', 84, 152],
    ['Coffee', 126, 194],
    ['東京の調査', 168, 240],
    ['Call', 210, 290],
    ['東京の調査', 252, 332],
    ['Call', 294, 374],
  ]);

  for (const W of [165, 220, 390]) {
    const boxes = toBoxes(events, W);
    const uniqueLefts = [...new Set(boxes.map(b => Math.round(b.left)))].sort((a, b) => a - b);
    assert.equal(uniqueLefts.length, 2, `W=${W}: expected 2 alternating rails, got ${uniqueLefts}`);
    assert.equal(uniqueLefts[0], 0);
    assert.ok(Math.abs(uniqueLefts[1] - W / 2) <= 2, `W=${W}: second rail should be ~${W / 2}, got ${uniqueLefts[1]}`);
  }
});

test('Staggered pair + solo uses clean normal 14px indent and anchors solo at 0', () => {
  const events = mk([
    ['Plan the week', 10, 75],
    ['Review notes', 48, 112],
    ['Inbox', 133, 163],
  ]);

  for (const W of [165, 220, 390]) {
    const boxes = toBoxes(events, W);
    assert.equal(Math.round(boxes[0].left), 0);
    assert.ok(Math.abs(boxes[1].left - 14) <= 1.5, `W=${W}: staggered pair should indent ~14px, got ${boxes[1].left}`);
    assert.equal(Math.round(boxes[2].left), 0);
  }
});

test('Three start together preserves longest-to-shortest order and strong title visibility', () => {
  const events = mk([
    ['Standup', 0, 60],
    ['Quarterly planning review', 0, 90],
    ['1:1', 0, 45],
  ]);

  const boxes = toBoxes(events, 165);
  assert.ok(boxes[1].order < boxes[0].order && boxes[0].order < boxes[2].order, 'simultaneous openers must stay longest-to-shortest');
  const rep = scorer.score(events, boxes, 165);
  const titleChars = rep.rows.reduce((s, r) => s + r.title, 0);
  assert.ok(titleChars >= 17.5, `expected >= 17.5 visible title chars at 165px, got ${titleChars.toFixed(2)}`);
});

test('Same-start pair splits cleanly 50/50 when headers collide', () => {
  const events = mk([
    ['Design review', 0, 90],
    ['Client sync', 0, 75],
  ]);

  const boxes = toBoxes(events, 220);
  assert.equal(Math.round(boxes[0].left), 0);
  assert.ok(Math.abs(boxes[1].left - 110) <= 2, `expected 50/50 split (~110px), got ${boxes[1].left}`);
});

test('Eight-card burst at tight widths maintains 0 close pairs and 100% reachable bodies', () => {
  const events = mk([
    ['Plan the week', 0, 91],
    ['Recruiting', 5, 81],
    ['QA', 9, 80],
    ['Read', 13, 88],
    ['Roadmap', 15, 75],
    ['Code review', 16, 92],
    ['Lunch', 20, 90],
    ['Travel', 27, 65],
  ]);

  for (const W of [94, 110, 140]) {
    const boxes = toBoxes(events, W);
    for (let i = 0; i < events.length; i++) {
      const ci = events[i];
      const bi = boxes[i];
      assert.ok(bi.left >= -1e-4 && bi.right <= W + 1e-4 && bi.right > bi.left, `bounds violated on card ${i}`);
      for (let j = 0; j < events.length; j++) {
        if (i === j || boxes[j].order <= bi.order) continue;
        const cj = events[j];
        const bj = boxes[j];
        if (cj.top < ci.bottom && cj.bottom > ci.top && bj.left < bi.right && bj.right > bi.left) {
          assert.ok(bj.left >= bi.left + 5.9, `W=${W}: close pair (${i},${j}) gap=${(bj.left - bi.left).toFixed(2)}`);
        }
      }
    }
  }
});

test('Handles empty, single, and non-overlapping inputs cleanly and deterministically', () => {
  assert.equal(place([], 200, e => e).size, 0);
  const single = mk([['Solo', 0, 60]]);
  const b1 = toBoxes(single, 200);
  assert.deepEqual(b1, [{ left: 0, right: 200, order: 0 }]);

  const disjoint = mk([
    ['Morning', 0, 60],
    ['Afternoon', 120, 180],
  ]);
  const b2 = toBoxes(disjoint, 200);
  assert.equal(b2[0].left, 0);
  assert.equal(b2[1].left, 0);
});
