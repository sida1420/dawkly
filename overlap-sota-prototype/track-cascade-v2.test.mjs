import test from 'node:test';
import assert from 'node:assert/strict';
import { createTrackCascadeV2Placer } from './trackCascadeV2.ts';
import { createScorerV2 } from './scorerV2.ts';

const PX = 1.4;
const clock = m => String(9 + Math.floor(m / 60)).padStart(2, '0') + ':' + String(m % 60).padStart(2, '0');
const makeCards = specs => specs.map(([title, start, end], i) => ({
  id: String(i),
  title,
  top: start * PX,
  bottom: end * PX,
  time: `${clock(start)}–${clock(end)}`,
  showTime: (end - start) * PX >= 36,
}));

function assertInvariants(cards, map, W, minIndent = 5.9) {
  assert.equal(map.size, cards.length);
  const placed = cards.map(c => {
    const b = map.get(c.id);
    assert.ok(b, `missing placement for ${c.id}`);
    const L = b.startInset * W;
    const R = (1 - b.endInset) * W;
    assert.ok(L >= -1e-5 && R <= W + 1e-5 && R > L + 1e-5, `bounds violation [${L}, ${R}] in ${W}`);
    return { ...c, L, R, order: b.order };
  });
  for (const back of placed) {
    for (const front of placed) {
      if (front.order <= back.order) continue;
      if (front.top >= back.bottom || front.bottom <= back.top) continue;
      if (front.L >= back.R - 1e-5 || front.R <= back.L + 1e-5) continue;
      assert.ok(
        front.L >= back.L + minIndent,
        `indent violation: front ${front.id} (${front.L.toFixed(1)}) on top of back ${back.id} (${back.L.toFixed(1)})`,
      );
    }
  }
}

test('solo and clean stagger take early-exit optimal placement (0px and 14px)', () => {
  const place = createTrackCascadeV2Placer();
  const cards = makeCards([['Plan the week', 10, 75], ['Review notes', 48, 112], ['Inbox', 133, 163]]);
  const W = 165;
  const map = place(cards, W, x => x);
  assertInvariants(cards, map, W);
  assert.equal(map.get('0').startInset, 0);
  assert.equal(Math.round(map.get('1').startInset * W), 14);
  assert.equal(map.get('2').startInset, 0);
});

test('identical simultaneous blocks snap to exact equal 50/50 split when both read cleanly', () => {
  const place = createTrackCascadeV2Placer();
  const cards = makeCards([['Design spec', 0, 90], ['Design plan', 0, 90]]);
  const W = 180;
  const map = place(cards, W, x => x);
  assertInvariants(cards, map, W);
  assert.equal(map.get('0').startInset, 0);
  assert.ok(Math.abs(map.get('1').startInset - 0.5) < 0.02, `expected equal 50/50, got ${map.get('1').startInset}`);
});

test('three start together recovers covered-card padding and achieves >= 17 title ink credit at 165px', () => {
  const place = createTrackCascadeV2Placer();
  const scorer = createScorerV2();
  const cards = makeCards([['Standup', 0, 60], ['Quarterly planning review', 0, 90], ['1:1', 0, 45]]);
  const W = 165;
  const map = place(cards, W, x => x);
  assertInvariants(cards, map, W);
  const boxes = cards.map(c => ({ left: map.get(c.id).startInset * W, right: W, order: map.get(c.id).order }));
  const rep = scorer.score(cards, boxes, W);
  const titleCred = rep.rows.reduce((s, r) => s + r.title, 0);
  assert.ok(titleCred >= 17.0, `expected >= 17.0 title ink credit, got ${titleCred.toFixed(2)}`);
});

test('eight-card burst at narrow 110px has zero bounds and indent violations', () => {
  const place = createTrackCascadeV2Placer();
  const cards = makeCards([
    ['Plan the week', 0, 91], ['Recruiting', 5, 81], ['QA', 9, 80], ['Read', 13, 88],
    ['Roadmap', 15, 75], ['Code review', 16, 92], ['Lunch', 20, 90], ['Travel', 27, 65],
  ]);
  const W = 110;
  const map = place(cards, W, x => x);
  assertInvariants(cards, map, W, 5.9);
});

test('long low-concurrency chain stays bounded in left edges and readable', () => {
  const place = createTrackCascadeV2Placer();
  const cards = makeCards(
    Array.from({ length: 10 }, (_, i) => [`Session ${i + 1} review`, i * 42, i * 42 + 65]),
  );
  const W = 150;
  const map = place(cards, W, x => x);
  assertInvariants(cards, map, W);
  const lefts = new Set([...map.values()].map(b => Math.round(b.startInset * W)));
  assert.ok(lefts.size <= 4, `expected <= 4 distinct left edges, got ${lefts.size}`);
});

test('dense 11px stagger keeps zero 0-char cards at 140px', () => {
  const place = createTrackCascadeV2Placer();
  const scorer = createScorerV2();
  const cards = makeCards([
    ['Review code', 0, 120], ['Review code', 8, 50], ['Pick up equipment', 16, 100],
    ['Rà soát hợp đồng', 24, 150], ['Review code', 32, 145], ['Review code', 40, 95],
  ]);
  const W = 140;
  const map = place(cards, W, x => x);
  assertInvariants(cards, map, W);
  const boxes = cards.map(c => ({ left: map.get(c.id).startInset * W, right: W, order: map.get(c.id).order }));
  const rep = scorer.score(cards, boxes, W);
  for (const r of rep.rows) {
    assert.ok(r.title >= 2.0, `expected >= 2 visible title credit, got ${r.title.toFixed(2)}`);
  }
});
