// Run with node --experimental-strip-types from the repository root.
import { readFileSync, writeFileSync } from 'node:fs';
import { stripTypeScriptTypes } from 'node:module';
import { createOverlapPlacer } from '../../src/timetable/overlapLayout.ts';
const js = stripTypeScriptTypes(readFileSync('src/fixtures.ts', 'utf8'))
  .replace("'./calendar'", JSON.stringify(new URL('../../src/calendar.ts', import.meta.url).href));
const { exampleSchedule } = await import('data:text/javascript,' + encodeURIComponent(js));
const { activities, blocks } = exampleSchedule(0);
const place = createOverlapPlacer();
const clock = m => new Date(m * 60000).toISOString().slice(11,16);
const cards = blocks.map(b => {
  const {name, color} = activities.find(a => a.id === b.activityId);
  return {id:b.id, title:name, color, start:b.start, end:b.end};
});
const placements = [];
for (let day = -7; day < 14; ++day) {
  const start = day * 1440;
  const visible = cards.filter(b => b.start < start+1440 && b.end > start);
  for (const [width, height] of [[84,480],[140,665],[200,810]]) {
    const boxes = place(visible, width, b => ({
      title:b.title, time:clock(b.start)+' - '+clock(b.end), showTime:true,
      top:Math.max(0,b.start-start)*height/1440, bottom:Math.min(1440,b.end-start)*height/1440
    }));
    for (const [id, box] of boxes) placements.push({id, day, width, ...box});
  }
}
writeFileSync(new URL('fixture.json', import.meta.url), JSON.stringify({cards,placements}, null, 1)+'\n');
console.log(cards.length, placements.length);

