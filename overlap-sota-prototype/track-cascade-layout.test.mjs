import test from 'node:test';
import assert from 'node:assert/strict';
import { createTrackCascadePlacer } from './trackCascadeLayout.ts';

const approxWidth = (text, bold) => {
  let w = 0;
  for (const ch of text) {
    if (ch === ' ') w += bold ? 4 : 3;
    else if ('ilI1|.,:;\''.includes(ch)) w += bold ? 4.2 : 3.2;
    else if ('mwMW@'.includes(ch)) w += bold ? 11.5 : 9;
    else if (ch.codePointAt(0) > 127) w += bold ? 13 : 10.5;
    else w += bold ? 7.6 : 6;
  }
  return w;
};

const PX = 1.4;
const makeCards = (specs) => specs.map(([title, start, end], i) => ({
  id: String(i),
  top: start * PX,
  bottom: end * PX,
  title,
  time: `${String(9 + Math.floor(start / 60)).padStart(2, '0')}:${String(start % 60).padStart(2, '0')}–${String(9 + Math.floor(end / 60)).padStart(2, '0')}:${String(end % 60).padStart(2, '0')}`,
  showTime: (end - start) * PX >= 36,
}));

function assertInvariants(cards, boxes, W, minIndent = 5.9) {
  assert.equal(boxes.size, cards.length);
  const placed = cards.map(c => {
    const b = boxes.get(c.id);
    assert.ok(b, `missing placement for ${c.id}`);
    const L = b.startInset * W;
    const R = (1 - b.endInset) * W;
    assert.ok(L >= -1e-6 && R <= W + 1e-6 && R > L + 1e-6, `out of bounds: [${L}, ${R}] in ${W}`);
    return { ...c, L, R, order: b.order };
  });

  for (const back of placed) {
    for (const front of placed) {
      if (front.order <= back.order) continue;
      if (front.top >= back.bottom || front.bottom <= back.top) continue;
      if (front.L >= back.R - 1e-6 || front.R <= back.L + 1e-6) continue;
      assert.ok(
        front.L >= back.L + minIndent,
        `indent violation: front ${front.id} (L=${front.L}) on top of back ${back.id} (L=${back.L})`,
      );
    }
  }
}

function visibleTitleChars(card, placed, W) {
  const self = placed.find(p => p.id === card.id);
  let cut = self.R;
  for (const o of placed) {
    if (o.order <= self.order) continue;
    if (o.top >= Math.min(self.bottom, self.top + 19) || o.bottom <= self.top) continue;
    if (o.R <= self.L || o.L >= self.R) continue;
    cut = Math.min(cut, Math.max(self.L, o.L));
  }
  const avail = cut - self.L - 15;
  let k = 0;
  while (k < card.title.length && approxWidth(card.title.slice(0, k + 1), true) <= avail) k++;
  return k;
}

test('solo and empty days align cleanly at full width', () => {
  const place = createTrackCascadePlacer(approxWidth);
  assert.equal(place([], 165, x => x).size, 0);

  const solo = makeCards([['Deep work', 0, 90], ['Lunch', 120, 180]]);
  const boxes = place(solo, 165, x => x);
  assertInvariants(solo, boxes, 165);
  for (const c of solo) {
    assert.deepEqual(boxes.get(c.id), { startInset: 0, endInset: 0, order: boxes.get(c.id).order });
  }
});

test('prefers balanced equal split for identical simultaneous blocks', () => {
  const place = createTrackCascadePlacer(approxWidth);
  const cards = makeCards([
    ['Design spec', 0, 90],
    ['Design plan', 0, 90],
  ]);
  const W = 130;
  const boxes = place(cards, W, x => x);
  assertInvariants(cards, boxes, W);

  const b0 = boxes.get('0');
  const b1 = boxes.get('1');
  assert.equal(b0.startInset, 0);
  assert.ok(Math.abs(b1.startInset - 0.5) < 0.02, `expected equal 50/50 split, got ${b1.startInset}`);
});

test('adapts widths when simultaneous blocks have very different title lengths', () => {
  const place = createTrackCascadePlacer(approxWidth);
  const cards = makeCards([
    ['Quarterly planning review', 0, 90],
    ['Standup', 0, 60],
    ['1:1', 0, 45],
  ]);
  const W = 165;
  const boxes = place(cards, W, x => x);
  assertInvariants(cards, boxes, W);
  const placed = cards.map(c => ({ ...c, L: boxes.get(c.id).startInset * W, R: (1 - boxes.get(c.id).endInset) * W, order: boxes.get(c.id).order }));
  // All three should show meaningful text and '1:1' should stay compact on the right
  assert.equal(visibleTitleChars(cards[2], placed, W), 3);
  assert.ok(visibleTitleChars(cards[0], placed, W) >= 7);
});

test('staggered pair keeps both headers 100% readable with rightward indent', () => {
  const place = createTrackCascadePlacer(approxWidth);
  const cards = makeCards([
    ['Plan the week', 10, 75],
    ['Review notes', 48, 112],
    ['Inbox', 133, 163],
  ]);
  const W = 165;
  const boxes = place(cards, W, x => x);
  assertInvariants(cards, boxes, W);
  const placed = cards.map(c => ({ ...c, L: boxes.get(c.id).startInset * W, R: (1 - boxes.get(c.id).endInset) * W, order: boxes.get(c.id).order }));
  for (const c of cards) {
    assert.equal(visibleTitleChars(c, placed, W), c.title.length, `truncated ${c.title}`);
  }
  assert.equal(boxes.get('0').startInset, 0);
  assert.equal(boxes.get('2').startInset, 0);
  assert.ok(boxes.get('1').startInset * W >= 14);
});

test('long low-concurrency chain avoids unbounded rightward staircase drift', () => {
  const place = createTrackCascadePlacer(approxWidth);
  const cards = makeCards(
    Array.from({ length: 10 }, (_, i) => [`Session ${i + 1} review`, i * 42, i * 42 + 65]),
  );
  const W = 150;
  const boxes = place(cards, W, x => x);
  assertInvariants(cards, boxes, W);
  const lefts = new Set([...boxes.values()].map(b => Math.round(b.startInset * W)));
  assert.ok(lefts.size <= 4, `expected bounded left edges for 10-card chain, got ${lefts.size}`);
  // Every card should have substantial width (>= 55px), unlike a 10-step staircase
  for (const c of cards) {
    const b = boxes.get(c.id);
    assert.ok((1 - b.startInset - b.endInset) * W >= 55);
  }
});

test('dense 11px stagger keeps every card readable with zero 0-char cards', () => {
  const place = createTrackCascadePlacer(approxWidth);
  const cards = makeCards([
    ['Review code', 0, 120],
    ['Review code', 8, 50],
    ['Pick up equipment', 16, 100],
    ['Rà soát hợp đồng', 24, 150],
    ['Review code', 32, 145],
    ['Review code', 40, 95],
  ]);
  const W = 140;
  const boxes = place(cards, W, x => x);
  assertInvariants(cards, boxes, W);
  const placed = cards.map(c => ({ ...c, L: boxes.get(c.id).startInset * W, R: (1 - boxes.get(c.id).endInset) * W, order: boxes.get(c.id).order }));
  for (const c of cards) {
    const v = visibleTitleChars(c, placed, W);
    assert.ok(v >= 2, `card "${c.title}" had only ${v} visible chars`);
  }
});
