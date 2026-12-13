import assert from 'node:assert/strict';
import test from 'node:test';
import { createOverlapPlacer, DAWKLY_CARD_STYLE } from '../src/timetable/overlapLayout.ts';

// Metrics from the original layout fixtures, retained for those regression cases.
const fixtureCardStyle = {
  paddingLeft: 9, paddingRight: 6, shadow: 0.85, borderRadius: 4,
  titleFontSize: 14, titleBaseline: 20, timeFontSize: 11, timeBaseline: 36,
  minGripHeight: 18, gripHeight: 6,
};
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
  const placer = createOverlapPlacer(fixtureCardStyle);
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
  const placer = createOverlapPlacer(fixtureCardStyle);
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

test('default card styling handles realistic desktop widths and enforces positive overlap separation', () => {
  const placer = createOverlapPlacer();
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

test('compact title exposure can favor a short card without forcing its paint order', () => {
  const place = createOverlapPlacer(DAWKLY_CARD_STYLE);
  const events = [
    { id: 'study', title: 'Deep study', top: 0, bottom: 40.3333, time: '08:30 - 10:30', showTime: true },
    { id: 'project', title: 'Side project', top: 15.125, bottom: 50.4167, time: '09:15 - 11:00', showTime: true },
    { id: 'reading', title: 'Reading', top: 20.1667, bottom: 30.25, time: '', showTime: false, titleOffset: -3 },
  ];

  const [, narrowProject, narrowReading] = boxesOf(place, events, 82);
  assert.ok(narrowReading.order > narrowProject.order, 'reading needs foreground room at the narrow width');
  assert.ok(narrowReading.left > narrowProject.left, 'foreground card keeps its indent');

  const [, wideProject, wideReading] = boxesOf(place, events, 135);
  assert.ok(wideReading.order < wideProject.order);
  assert.ok(wideProject.left - wideReading.left > 40, 'leave room for the reading title while it is behind');
});

test('cached placements account for the title position within a card', () => {
  const cached = createOverlapPlacer(DAWKLY_CARD_STYLE);
  const fresh = createOverlapPlacer({ ...DAWKLY_CARD_STYLE, clusterCacheSize: 0 });
  // Card b starts at y=13: overlaps card a's normal title (y=6..15) at titleOffset=0,
  // but clears a's compact title (y=3..12) at titleOffset=-3.
  const normal = [
    { id: 'a', title: 'Deep study', top: 0, bottom: 26, time: '', showTime: false, titleOffset: 0 },
    { id: 'b', title: 'Side project', top: 13, bottom: 45, time: '', showTime: false, titleOffset: 0 },
  ];
  const compact = [
    { ...normal[0], titleOffset: -3 },
    normal[1],
  ];
  const first = boxesOf(cached, normal, 120);
  const second = boxesOf(cached, compact, 120);
  assert.notDeepEqual(second, first);
  assert.deepEqual(second, boxesOf(fresh, compact, 120));
});

test('very short vertically-clipped cards keep readable width instead of being buried as a sliver', () => {
  const place = createOverlapPlacer(DAWKLY_CARD_STYLE);

  // Busy-week Friday morning cluster (Side project 08:45–10:15, University 09:05–10:10, Reading 09:15–09:30)
  // across realistic desktop heights/widths including Tauri default (1040x720) and narrow/wide views.
  const fri = [
    { id: 'sp', title: 'Side project', s: 525, e: 615, time: '08:45 - 10:15' },
    { id: 'un', title: 'University', s: 545, e: 610, time: '09:05 - 10:10' },
    { id: 'rd', title: 'Reading', s: 555, e: 570, time: '09:15 - 09:30' },
  ];
  for (const [bodyH, W] of [[484, 83], [484, 137], [624, 128], [624, 133], [704, 163], [804, 190]]) {
    const events = fri.map(b => {
      const top = (b.s / 1440) * bodyH, bottom = (b.e / 1440) * bodyH, h = bottom - top;
      return { id: b.id, title: b.title, top, bottom, time: b.time, showTime: h >= 34, titleOffset: h < 19 ? -3 : 0 };
    });
    const [sp, un, rd] = boxesOf(place, events, W);
    const rdRight = [sp, un].filter(o => o.order > rd.order).reduce((cut, o) => Math.min(cut, o.left), W);
    const visW = rdRight - rd.left;
    assert.ok(visW >= 42, `H=${bodyH} W=${W}: Friday Reading should keep >=42px exposed width, got ${visW.toFixed(1)}px`);
    assert.ok(rd.order > un.order, `H=${bodyH} W=${W}: clipped Friday Reading should come in front of University`);
  }

  // 15m+ edge cases: 4-card nested stack (Case 7), short 15m opener before taller cards (Case 8),
  // and 15m nested inside two staggered 60m blocks with 26px flexible time rows (Case 17).
  const flex = (id, title, s, e, H) => {
    const top = (s / 1440) * H, bottom = (e / 1440) * H, h = bottom - top;
    const showTime = h >= 26;
    const padTop = showTime ? Math.max(0, Math.min(4, h - 27)) : Math.max(0, Math.min(1, (h - 14) / 5)) + Math.max(0, Math.min(3, h - 19));
    const gap = showTime ? Math.max(0, Math.min(1, h - 26)) : 1;
    return { id, title, top, bottom, time: '09:00 - 10:00', showTime, titleOffset: padTop - 4, timeOffset: padTop - 4 + (gap - 1) };
  };

  const stack4 = [
    flex('d', 'Deep study', 510, 630, 484),
    flex('u', 'University', 540, 600, 484),
    flex('s', 'Side project', 555, 585, 484),
    flex('r', 'Reading', 560, 575, 484),
  ];
  const [, u4, s4, r4] = boxesOf(place, stack4, 83);
  assert.ok(r4.order > u4.order && r4.order > s4.order, '15m card in 4-card stack should sit in front');
  assert.ok(83 - r4.left >= 38, `15m card in 4-card stack should keep readable width, got ${(83 - r4.left).toFixed(1)}px`);

  const shortOpener = [
    flex('st', 'Standup', 540, 555, 484),
    flex('d', 'Deep study', 545, 635, 484),
    flex('u', 'University', 550, 620, 484),
  ];
  const [st8, d8, u8] = boxesOf(place, shortOpener, 83);
  assert.ok(st8.order > d8.order && st8.order > u8.order, '15m opener should step forward instead of being pinned at z=0');

  const two60 = [
    flex('d', 'Deep study', 540, 600, 624),
    flex('u', 'University', 565, 625, 624),
    flex('r', 'Reading', 575, 590, 624),
  ];
  const [, u17, r17] = boxesOf(place, two60, 128);
  assert.ok(r17.order > u17.order, '15m block inside staggered 60m blocks should sit in front of University');
  assert.ok(128 - r17.left >= 42, `Reading should keep readable width, got ${(128 - r17.left).toFixed(1)}px`);
});

test('15-minute blocks retain more than a handle in dense overlaps', () => {
  const place = createOverlapPlacer(DAWKLY_CARD_STYLE);
  const cases = [
    {
      width: 82, dayHeight: 484, items: [
        ['Reading', 570, 585], ['Side project', 570, 585], ['Side project', 570, 585],
        ['Side project', 575, 635], ['QA', 575, 635], ['QA', 580, 595], ['Side project', 575, 650],
      ],
    },
    {
      width: 137, dayHeight: 704, items: [
        ['Quick email', 585, 600], ['Deep study', 590, 605], ['Weekly review', 560, 635],
        ['University', 590, 695], ['QA', 580, 625], ['Side project', 570, 585],
        ['Coursework', 585, 630], ['Side project', 575, 590],
      ],
    },
  ];
  for (const { width, dayHeight, items } of cases) {
    const events = items.map(([title, start, end], id) => {
      const top = start / 1440 * dayHeight, bottom = end / 1440 * dayHeight;
      return {
        id: String(id), title, top, bottom,
        time: clock(start - 540) + ' - ' + clock(end - 540),
        showTime: bottom - top >= 34,
        titleOffset: bottom - top < 19 ? -3 : 0,
      };
    });
    const [target, ...others] = boxesOf(place, events, width);
    const center = (events[0].top + events[0].bottom) / 2;
    const edge = others.reduce((right, box, i) => {
      const event = events[i + 1];
      return box.order > target.order && event.top <= center && center < event.bottom ? Math.min(right, box.left) : right;
    }, target.right);
    assert.ok(edge - target.left >= 11, 'leave space beyond the accent and padding on the short block');
    assert.ok(others.every(box => box.right === width));
  }
});
