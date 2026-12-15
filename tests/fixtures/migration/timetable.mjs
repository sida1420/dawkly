// Run with node --experimental-strip-types from the repository root.
import { readFileSync, writeFileSync } from 'node:fs';
import { stripTypeScriptTypes } from 'node:module';
import { createOverlapPlacer } from '../../../src/timetable/overlapLayout.ts';
const js = stripTypeScriptTypes(readFileSync('src/fixtures.ts', 'utf8'))
  .replace("'./calendar'", JSON.stringify(new URL('../../../src/calendar.ts', import.meta.url).href));
const { exampleSchedule } = await import('data:text/javascript,' + encodeURIComponent(js));
const { activities, blocks } = exampleSchedule(0);
const place = createOverlapPlacer();
const clock = m => new Date(m * 60000).toISOString().slice(11,16);

function metrics(top, bottom) {
  const h = bottom - top;
  const showTime = h >= 26;
  const pad = showTime ? Math.max(0,Math.min(4,h-27))
    : Math.max(0,Math.min(1,(h-14)/5))+Math.max(0,Math.min(3,h-19));
  const gap = showTime ? Math.max(0,Math.min(1,h-26)) : 1;
  return {top, bottom, showTime, titleOffset:pad-4, timeOffset:pad-4+gap-1};
}
const placements = [];
for (const week of [-7,0,7]) {
  for (const [width, height] of [[84,480],[140,665],[200,810]]) {
    const expected = [];
    for (let d=0; d<7; d++) {
      const start = (week+d)*1440;
      const visible = blocks.filter(b=>b.start<start+1440 && b.end>start).map(b=>{
        const a=Math.max(0,b.start-start), z=Math.min(1440,b.end-start);
        return { id:b.id, title:activities.find(a=>a.id===b.activityId).name,
          time:clock(a)+' - '+(z===1440?'24:00':clock(z)), ...metrics(a/1440*height,z/1440*height) };
      });
      const boxes = place(visible,width,item=>item);
      visible.sort((a,b)=>boxes.get(a.id).order-boxes.get(b.id).order);
      for (const b of visible) {
        expected.push([b.id,d,boxes.get(b.id).startInset*width,b.top,b.bottom]);
      }
    }
    placements.push([week,width,height,expected]);
  }
}
writeFileSync('crates/dawkly-desktop/demo.json',JSON.stringify({activities,blocks}, null, 1)+'\n');
writeFileSync(new URL('placements.json', import.meta.url),JSON.stringify(placements)+'\n');

// Exercise the nontrivial paint-order search, including the live adaptive padding.
const shapes = [
  [[0,95],[0,60],[0,30],[0,10]],
  [[0,140],[15,50],[15,65],[75,130],[75,95]],
  [[0,100],[15,40],[25,45],[35,55],[45,80]],
  [[0,130],[0,15],[5,12],[9,16],[12,35],[46,50],[46,82],[46,95]],
  Array.from({length:8},(_,i)=>[i*24,i*24+36]),
  [[0,110],[10,30],[20,55],[45,80],[50,110],[72,102],[75,82],[95,111]],
];
const names = ['Weekly review','Q','Review project deliverables','Lab','Team sync','Học bài','Notes','🎧 Music'];
const stress = [];
for (const shape of shapes) {
  for (const width of [74,94,140,242]) {
    for (const scale of [0.3,0.72,1.5]) {
      const items = shape.map(([a,b],i) => {
        return {id:String(i), title:names[i], time:clock(510+a)+' - '+clock(510+b),
          ...metrics(a*scale,b*scale)};
      }).sort((a,b)=>a.top-b.top || b.bottom-a.bottom);
      const boxes = place(items,width,item=>item);
      stress.push([width,items.map(c=>{
        const {startInset,order}=boxes.get(c.id);
        return [c.top,c.bottom,c.title,c.showTime?c.time:'',startInset*width,order];
      })]);
    }
  }
}
writeFileSync(new URL('overlap-cases.jsonl',import.meta.url), stress.map(s=>JSON.stringify(s)).join('\n')+'\n');
