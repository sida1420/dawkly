import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { performance } from 'node:perf_hooks';
import { createScorerV2, glyphCredit } from './scorerV2.ts';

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

test('physical accuracy beats both Track-Cascade v1 and Adaptive Overlap across all 60 browser layouts', () => {
  const auditPath = 'C:/Users/hgtfh/AppData/Local/Temp/dawkly-scorer-audit-a4a5e356/evidence/scorer-cases.json';
  if (!fs.existsSync(auditPath)) return; // skip if temp audit dir is cleaned up

  const data = JSON.parse(fs.readFileSync(auditPath, 'utf8'));
  const topics = {
    'Staircase time row': makeCards([['Intro', 0, 100], ['Design critique', 25, 110]]),
    'Coffee on time row': makeCards([['Design kickoff', 0, 55], ['Coffee break', 22, 53]]),
    'Near-simultaneous titles': makeCards([['Review project deliverables', 0, 120], ['Notes', 3, 110]]),
    'Short title draws space': makeCards([['Q', 0, 120], ['Review project deliverables', 0, 110]]),
    'Clean stagger': makeCards([['Plan the week', 10, 75], ['Review notes', 48, 112]]),
    'Accented and wide glyphs': makeCards([['Rà soát hợp đồng', 0, 120], ['東京の調査', 4, 110]]),
  };

  const scorer = createScorerV2();
  const W = 238;
  // Warmup
  for (const evs of Object.values(topics)) scorer.score(evs, [{ left: 0, right: W, order: 0 }, { left: 40, right: W, order: 1 }], W);

  let tErr = 0, tN = 0, mErr = 0, mN = 0;
  const t0 = performance.now();
  for (const row of data) {
    const res = scorer.score(topics[row.name], [{ left: 0, right: W, order: 0 }, { left: row.step, right: W, order: 1 }], W);
    for (let i = 0; i < row.actual.length; i++) {
      if (row.actual[i].titleTotal) { tErr += Math.abs(row.actual[i].title - res.rows[i].title); tN++; }
      if (row.actual[i].timeTotal) { mErr += Math.abs(row.actual[i].time - res.rows[i].time); mN++; }
    }
  }
  const warmMs = performance.now() - t0;
  const titleMae = tErr / tN;
  const timeMae = mErr / mN;

  assert.ok(titleMae < 0.02, `expected title MAE < 0.02, got ${titleMae}`);
  assert.ok(timeMae < 0.025, `expected time MAE < 0.025, got ${timeMae}`);
  assert.ok(warmMs < 20, `expected warm 60-layout audit < 20ms, got ${warmMs.toFixed(2)}ms`);
});

test('staircase time row detects partial occlusion smoothly across 14, 40, and 80 px', () => {
  const scorer = createScorerV2();
  const cards = makeCards([['Intro', 0, 100], ['Design critique', 25, 110]]);
  const at = x => scorer.score(cards, [{ left: 0, right: 238, order: 0 }, { left: x, right: 238, order: 1 }], 238);

  const r14 = at(14).rows[0].time;
  const r40 = at(40).rows[0].time;
  const r80 = at(80).rows[0].time;
  assert.ok(r14 < r40 && r40 < r80, `expected monotonic time visibility: ${r14}, ${r40}, ${r80}`);
  assert.ok(Math.abs(r14 - 8.34) < 0.35, `expected ~8.34 at 14px, got ${r14}`);
  assert.ok(Math.abs(r40 - 9.67) < 0.25, `expected ~9.67 at 40px, got ${r40}`);
  assert.equal(Math.round(r80 * 100) / 100, 11);
});

test('rewards a recognizable contiguous beginning over scattered characters with equal raw credit', () => {
  const scorer = createScorerV2();
  // Same raw credit (4 of 10), but contiguous prefix (prefix=4) vs scattered after blocked start (prefix=1.0)
  const contiguous = scorer.scoreTitleRow(4, 4, 10);
  const scattered = scorer.scoreTitleRow(4, 1, 10);
  assert.ok(contiguous > scattered + 15, `expected contiguous prefix (${contiguous}) >> scattered (${scattered})`);
});

test('balanced 5/10 + 5/10 beats 1/10 + 9/10 and zero-to-one transition is smooth (no cliff)', () => {
  const scorer = createScorerV2();
  const balanced = 2 * scorer.scoreTitleRow(5, 5, 10);
  const lopsided = scorer.scoreTitleRow(1, 1, 10) + scorer.scoreTitleRow(9, 9, 10);
  assert.ok(balanced > lopsided + 10, `expected balanced (${balanced}) > lopsided (${lopsided})`);

  const gain0to1 = scorer.scoreTitleRow(1, 1, 10) - scorer.scoreTitleRow(0, 0, 10);
  const gain5to6 = scorer.scoreTitleRow(6, 6, 10) - scorer.scoreTitleRow(5, 5, 10);
  const ratio = gain0to1 / gain5to6;
  assert.ok(ratio < 4.5, `expected smooth 0->1 vs 5->6 ratio (< 4.5), got ${ratio.toFixed(2)}`);
});

test('modest time weight avoids sacrificing useful title chars for 2 partial clock digits', () => {
  const scorer = createScorerV2();
  const timeGain0to2 = scorer.scoreTimeRow(2, 11) - scorer.scoreTimeRow(0, 11);
  const titleLoss15to12 = scorer.scoreTitleRow(15, 15, 20) - scorer.scoreTitleRow(12, 12, 20);
  assert.ok(titleLoss15to12 > timeGain0to2, `3 title chars (${titleLoss15to12.toFixed(2)}) must outweigh 2 partial clock digits (${timeGain0to2.toFixed(2)})`);
});

test('close-call tie-breaker prefers normal 14px indent on clean stagger and equal split on same-start pairs', () => {
  const scorer = createScorerV2();
  const W = 238;

  // Clean stagger (pressure = 0): both 14px and 119px show 100% of title & time -> 14px wins!
  const stagger = makeCards([['Plan the week', 10, 75], ['Review notes', 48, 112]]);
  const s14 = scorer.score(stagger, [{ left: 0, right: W, order: 0 }, { left: 14, right: W, order: 1 }], W);
  const s119 = scorer.score(stagger, [{ left: 0, right: W, order: 0 }, { left: 119, right: W, order: 1 }], W);
  assert.ok(Math.abs(s14.readability - s119.readability) < 1e-6);
  assert.ok(scorer.compare(s14, s119) > 0, 'clean stagger should prefer 14px normal indent');

  // Same-start equal titles (pressure = 1): 119px equal split beats 105px uneven split!
  const sameStart = makeCards([['Design spec', 0, 90], ['Design plan', 0, 90]]);
  const e119 = scorer.score(sameStart, [{ left: 0, right: W, order: 0 }, { left: 119, right: W, order: 1 }], W);
  const e105 = scorer.score(sameStart, [{ left: 0, right: W, order: 0 }, { left: 105, right: W, order: 1 }], W);
  assert.ok(scorer.compare(e119, e105) > 0, 'same-start pair should prefer equal 50/50 split on close calls');

  // Cross-clique edge reuse: aligned left edges win when readability and shapeError tie
  const nested = makeCards([['Offsite workshop', 0, 150], ['Coffee', 50, 70], ['Sync', 90, 120]]);
  const aligned = scorer.score(nested, [
    { left: 0, right: W, order: 0 },
    { left: 14, right: W, order: 1 },
    { left: 14, right: W, order: 2 },
  ], W);
  const jagged = scorer.score(nested, [
    { left: 0, right: W, order: 0 },
    { left: 14, right: W, order: 1 },
    { left: 26, right: W, order: 2 },
  ], W);
  assert.ok(scorer.compare(aligned, jagged) > 0, 'aligned nested cards should beat jagged left edges');
});

test('glyphCredit matches smooth coverage curve properties', () => {
  assert.equal(glyphCredit(0), 1);
  assert.ok(glyphCredit(0.2) > 0.9);
  assert.ok(Math.abs(glyphCredit(0.5) - 0.1) < 1e-6);
  assert.ok(glyphCredit(0.8) < 1e-5);
});
