// Rebuild with node --experimental-strip-types tests/fixtures/migration/reference.mjs.
import { writeFileSync } from 'node:fs';
import { DAY, pickerSuggestions, copyWeek } from '../../../src/calendar.ts';
import { saveRepeat, repeatSettings, planRepeat, resolveWindow, replaceOccurrences, analyze, breakRepeat } from '../../../src/recurrence.ts';
import { exportRange, planImport } from '../../../src/range.ts';

const day = 20795;
const at = (offset, minute = 540) => (day + offset) * DAY + minute;
const activity = { id: 'a', name: 'Reading', color: '#645a91', description: 'Default' };
const source = { id: 'b', activityId: 'a', color: activity.color, start: at(0), end: at(0,600),
  description: 'Novel', descriptionOverride:true, note: '📖', reaction: '👍' };
const original = { activities: [activity], blocks: [source] };
const base = repeatSettings(original, source);
const examples=[];
function record(schedule, block, change, now, analyzed=false) {
  const settings = { ...repeatSettings(schedule, block), ...change };
  const starts = planRepeat(schedule, block, settings, 1, now, analyzed)?.starts;
  const seed=serial;
  const result = saveRepeat(schedule, block, settings, 1, now, analyzed);
  examples.push({ seed, schedule, block, settings, now, analyzed, starts:starts ?? [], result });
  return result;
}
// Freeze generated identifiers for stable Rust comparisons. The app's generator stays untouched.
let serial=0;
Object.defineProperty(globalThis, 'crypto', { value:{randomUUID:()=> 'id-'+(++serial)} });
record(original,source,{unit:'days',interval:2,minute:1410,untilDay:day+2},at(-1));
record(original,source,{unit:'days',minute:600},at(2));
record(original,source,{minute:480},at(0,480));
record(original,source,{weekdays:[(base.weekdays[0]+1)%7]},at(-1));
record(original,source,{interval:0},at(-1));
record(original,source,{},at(-1),true);
const weekly=record(original,source,{},at(-1));
const [,second,third,fourth,fifth]=resolveWindow(weekly,at(0,0),at(35,0)).sort((a,b)=>a.start-b.start);
const moved={...second,start:second.start+DAY,end:second.end+DAY};
const overrides=replaceOccurrences(weekly,[second,third,fourth,fifth],[moved,{...third,note:'keep'},{...fourth,color:'#334455'}]);
const edited=record(overrides,moved,{interval:2,minute:600},at(2));
record(edited,edited.blocks.find(b=>b.id===moved.id),{interval:1},at(2));
record(overrides,moved,{minute:600,duration:40},at(7,552));
const observed=[1,2,7].map(gap=>{
 const data={activities:[activity],blocks:[source,{...source,id:'next',start:at(gap),end:at(gap,600)}]};
 return {data,now:at(gap,620),suggestions:analyze(data,at(gap,620))};
});
const names=['Study group','Weekly study','Studies','Sturdy','Study','Deep study session','Read','Lunch','Ｌａｂ'];
const library=names.map((name,i)=>({...activity,name,id:String(i),...(i===4?{archived:true}:{})}));
const searches=['','stud','study','stduy','ＬＡＢ','ead','Stu','read','Grou','xxx'].map(query=>({
 query, ...pickerSuggestions(library,query)
}));
const range=exportRange(overrides,day,day+30,true);
let next=0;
const imported=planImport(range,original,()=>String(++next));
const copied=copyWeek(resolveWindow(overrides,at(7,0),at(21,0)),day+14,new Set(['a']));
writeFileSync(new URL('reference.json',import.meta.url),JSON.stringify({
 examples, observed, library, searches, range, imported, copied, original, overrides, day,
 broken:breakRepeat(overrides,second.seriesId,at(7)), breakAt:at(7)
},null,2)+'\n');
