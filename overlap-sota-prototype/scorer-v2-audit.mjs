import fs from 'node:fs';
import { performance } from 'node:perf_hooks';
import { createScorerV2 } from './scorerV2.ts';

const PX = 1.4;
const clock = m => String(9 + Math.floor(m / 60)).padStart(2, '0') + ':' + String(m % 60).padStart(2, '0');
const T = (title, start, end) => ({ title, start, end });
const inputs = list => list.map((e, i) => ({
  id: String(i), title: e.title, top: e.start * PX, bottom: e.end * PX,
  time: clock(e.start) + '–' + clock(e.end), showTime: (e.end - e.start) * PX >= 36,
}));

const topicCases = {
  'Staircase time row': inputs([T('Intro', 0, 100), T('Design critique', 25, 110)]),
  'Coffee on time row': inputs([T('Design kickoff', 0, 55), T('Coffee break', 22, 53)]),
  'Near-simultaneous titles': inputs([T('Review project deliverables', 0, 120), T('Notes', 3, 110)]),
  'Short title draws space': inputs([T('Q', 0, 120), T('Review project deliverables', 0, 110)]),
  'Clean stagger': inputs([T('Plan the week', 10, 75), T('Review notes', 48, 112)]),
  'Accented and wide glyphs': inputs([T('Rà soát hợp đồng', 0, 120), T('東京の調査', 4, 110)]),
};

const auditData = JSON.parse(
  fs.readFileSync('C:/Users/hgtfh/AppData/Local/Temp/dawkly-scorer-audit-a4a5e356/evidence/scorer-cases.json', 'utf8'),
);

const scorer = createScorerV2();
const width = 238;

const mae = { track: { title: 0, time: 0, tc: 0, mc: 0 }, adaptive: { title: 0, time: 0, tc: 0, mc: 0 }, v2: { title: 0, time: 0, tc: 0, mc: 0 } };
const perTopic = {};

const t0 = performance.now();
for (const row of auditData) {
  const events = topicCases[row.name];
  const boxes = [0, row.step].map((left, order) => ({ left, right: width, order }));
  const v2Res = scorer.score(events, boxes, width);

  perTopic[row.name] ??= {
    track: { title: 0, time: 0, tc: 0, mc: 0 },
    adaptive: { title: 0, time: 0, tc: 0, mc: 0 },
    v2: { title: 0, time: 0, tc: 0, mc: 0 },
    samples: [],
  };
  perTopic[row.name].samples.push({ step: row.step, v2: v2Res, actual: row.actual, adaptive: row.adaptive });

  for (let i = 0; i < row.actual.length; i++) {
    const act = row.actual[i];
    const preds = {
      track: row.track.rows[i],
      adaptive: row.adaptive.rows[i],
      v2: v2Res.rows[i],
    };
    for (const key of ['track', 'adaptive', 'v2']) {
      if (act.titleTotal) {
        const err = Math.abs(act.title - preds[key].title);
        mae[key].title += err; mae[key].tc++;
        perTopic[row.name][key].title += err; perTopic[row.name][key].tc++;
      }
      if (act.timeTotal) {
        const err = Math.abs(act.time - preds[key].time);
        mae[key].time += err; mae[key].mc++;
        perTopic[row.name][key].time += err; perTopic[row.name][key].mc++;
      }
    }
  }
}
const elapsedMs = performance.now() - t0;

console.log('=== 60-LAYOUT MATCHED AUDIT (HEADLESS v2 SCORER vs TRACK v1 vs ADAPTIVE) ===');
console.log(`Runtime for 60 layouts: ${elapsedMs.toFixed(2)} ms (${(elapsedMs / 60 * 1000).toFixed(1)} µs/layout)\n`);
for (const key of ['track', 'adaptive', 'v2']) {
  console.log(
    `${key.padEnd(10)} Title MAE = ${(mae[key].title / mae[key].tc).toFixed(4)}   Time MAE = ${(mae[key].time / mae[key].mc).toFixed(4)}`,
  );
}

console.log('\n=== PER-TOPIC MAE BREAKDOWN ===');
for (const [name, d] of Object.entries(perTopic)) {
  const fmt = k => `T=${(d[k].title / d[k].tc).toFixed(3)} M=${(d[k].time / d[k].mc).toFixed(3)}`;
  console.log(`${name.padEnd(28)} | track: ${fmt('track')} | adapt: ${fmt('adaptive')} | v2: ${fmt('v2')}`);
}

console.log('\n=== STAIRCASE TIME ROW (Intro) ===');
for (const step of [14, 22, 30, 40, 50, 60, 70, 80]) {
  const s = perTopic['Staircase time row'].samples.find(x => x.step === step);
  console.log(
    `step=${String(step).padStart(3)} | browser=${s.actual[0].time.toFixed(2)} | adaptive=${s.adaptive.rows[0].time.toFixed(2)} | v2=${s.v2.rows[0].time.toFixed(2)}`,
  );
}

console.log('\n=== SHORT TITLE DRAWS SPACE (Q vs Review project deliverables) ===');
for (const bonus of [0, 2.0, 4.0]) {
  const sc = createScorerV2({ config: { completeTimeBonus: bonus } });
  const events = topicCases['Short title draws space'];
  let bestStep = -1, bestRead = -Infinity, bestVal = -Infinity, bestValStep = -1;
  for (const step of [14, 22, 30, 40, 50, 60, 70, 80, 100, 119]) {
    const r = sc.score(events, [{ left: 0, right: width, order: 0 }, { left: step, right: width, order: 1 }], width);
    if (r.readability > bestRead) { bestRead = r.readability; bestStep = step; }
    if (r.value > bestVal) { bestVal = r.value; bestValStep = step; }
  }
  console.log(`completeTimeBonus=${bonus.toFixed(1)} -> bestReadStep=${bestStep}px (${bestRead.toFixed(2)}), bestValueStep=${bestValStep}px (${bestVal.toFixed(2)})`);
}

console.log('\n=== CLEAN STAGGER vs EQUAL START ALIGNMENT CLOSE-CALL CHECK ===');
const cleanEvents = topicCases['Clean stagger'];
const clean14 = scorer.score(cleanEvents, [{ left: 0, right: width, order: 0 }, { left: 14, right: width, order: 1 }], width);
const clean119 = scorer.score(cleanEvents, [{ left: 0, right: width, order: 0 }, { left: 119, right: width, order: 1 }], width);
console.log(`Clean stagger: 14px shapeErr=${clean14.arrangement.shapeError.toFixed(4)} vs 119px shapeErr=${clean119.arrangement.shapeError.toFixed(4)} -> compare(14, 119)=${scorer.compare(clean14, clean119).toFixed(4)} (>0 means 14px wins!)`);

const eqEvents = inputs([T('Design spec', 0, 90), T('Design plan', 0, 90)]);
const eq119 = scorer.score(eqEvents, [{ left: 0, right: width, order: 0 }, { left: 119, right: width, order: 1 }], width);
const eq105 = scorer.score(eqEvents, [{ left: 0, right: width, order: 0 }, { left: 105, right: width, order: 1 }], width);
console.log(`Equal starts : 119px shapeErr=${eq119.arrangement.shapeError.toFixed(4)} vs 105px shapeErr=${eq105.arrangement.shapeError.toFixed(4)} -> compare(119, 105)=${scorer.compare(eq119, eq105).toFixed(4)} (>0 means 119px equal split wins!)`);
