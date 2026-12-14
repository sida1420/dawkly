import { test } from 'node:test';
import assert from 'node:assert/strict';
import { DAY, copyWeek, independentBlock } from '../src/calendar.ts';
import { descriptionParts, firstLink, react, rankedReactions } from '../src/annotations.ts';
import { exportRange, planImport, parseRange } from '../src/range.ts';
import { emojiGroups } from '../src/emoji.ts';
import { commandFor } from '../src/commands.ts';

const activity = { id: '1', name: 'Studio', color: '#112233', description: 'New' };
const block = { id: 'b', activityId: '1', start: DAY - 30, end: DAY + 45, color: '#445566', note: 'Private', reaction: '👍', description: '' };
const schedule = { activities: [activity], blocks: [block] };

test('link parsing is lossless and opens web URLs only', () => {
  const text = 'javascript:note (https://a.example/a(b)). https://b.example! <script>';
  assert.equal(firstLink(text), 'https://a.example/a(b)');
  assert.equal(descriptionParts(text).map(p=>p.text).join(''),text);
  assert.deepEqual(descriptionParts(text).filter(p=>p.url).map(p=>p.url),['https://a.example/a(b)','https://b.example']);
  assert.equal(firstLink('file:///x http://%'),undefined);
});

test('reaction ranking counts choices, not clears, without changing old history', () => {
  const updated = react(schedule,block,'😴');
  assert.equal(rankedReactions(updated)[0][0],'😴');
  const cleared = react(updated,updated.blocks[0],'😴');
  assert.equal(cleared.blocks[0].reaction, undefined);
  assert.equal(cleared.reactionChoices.length,1);
  assert.equal(schedule.blocks[0].reaction,'👍');
});

test('copy filters original starts, skips normal repeats and copies moved overrides independently', () => {
  const repeat = {...block, seriesId:'r', originalDay:0, originalStart:block.start};
  const moved = {...repeat, start:block.start+DAY,end:block.end+DAY};
  assert.equal(copyWeek([repeat,moved],7,new Set(['1']),new Set([0])).additions.length,0);
  const result = copyWeek([repeat,moved],7,new Set(['1']),new Set([1]));
  assert.deepEqual(result.additions.map(b=>[b.start,b.end,b.seriesId,b.note,b.reaction]),[[moved.start+7*DAY,moved.end+7*DAY,undefined,undefined,undefined]]);
  assert.equal(independentBlock(moved,'i').seriesId,undefined);
});

test('local range covers overnight boundaries, omits private fields and validates the whole file', () => {
  const file = exportRange(schedule,1,1,false);
  assert.equal(file.blocks[0].start,'1970-01-01T23:30');
  assert.equal(file.blocks[0].note,undefined);
  assert.equal(file.blocks[0].reaction,undefined);
  assert.equal(exportRange(schedule,0,0,true).blocks[0].note,'Private');
  const json = JSON.stringify(file);
  assert.deepEqual(parseRange(json),file);
  for(const bad of [{version:2},{blocks:[...file.blocks,{...file.blocks[0],start:'2025-02-29T00:00'}]},{blocks:[{...file.blocks[0],color:'invalid'}]}])
    assert.throws(()=>parseRange(JSON.stringify({...file,...bad})));
});

test('import respects normalized names, first color, precise duplicates and activity defaults', () => {
  const file = exportRange(schedule,0,1,true);
  file.blocks.push({...file.blocks[0],color:'#ABCDEF',activity:' STUDIO '});
  let n=0;
  const ids=()=>String(++n);
  const imported=planImport(file,{activities:[],blocks:[]},ids);
  assert.equal(imported.skipped,1);
  assert.equal(imported.schedule.activities[0].color,block.color);
  assert.equal(imported.schedule.blocks[0].note,'Private');
  assert.equal(planImport(file,imported.schedule,ids).skipped,2);
  const merged=planImport(file,{...schedule,blocks:[]},ids);
  assert.deepEqual(merged.schedule.activities,[activity]);
  assert.equal(merged.schedule.blocks[0].descriptionOverride,true);
  assert.equal(planImport(file,{...schedule,activities:[{...activity,name:'Renamed'}]},ids).added,1);
});

test('direct bindings match exact modifiers', () => {
  assert.equal(commandFor({key:'M',ctrlKey:true,shiftKey:true}),'transfer');
  assert.equal(commandFor({key:'M',ctrlKey:true}),undefined);
  assert.equal(commandFor({key:'PageDown',altKey:true}),'next');
  assert.equal(commandFor({key:'d',ctrlKey:true}),'duplicate');
  assert.equal(commandFor({key:'ArrowRight',ctrlKey:true}),'nextWeek');
  assert.equal(commandFor({key:'Home',ctrlKey:true}),'currentWeek');
  assert.equal(commandFor({key:'Insert'}),undefined);
});

test('picker ranks exact matches first and includes country flags', () => {
  const search = query => emojiGroups([], 0, query)[0].items;
  assert.equal(search('rocket')[0].icon, '🚀');
  assert.equal(search('Vietnam')[0].icon, '🇻🇳');
  assert.equal(search('🇻🇳')[0].name, 'Vietnam Flag');
  assert.deepEqual(search('unmatched-example-query'), []);
});

test('recent emotes use latest choice order without duplicates or changing ranked picks', () => {
  const history = ['😴', '🍀', '😴'].map((name, at) => ({ name, at }));
  const groups = emojiGroups(history, 0, '');
  assert.deepEqual(groups[0].items.map(item => item.icon), ['😴', '🍀']);
  assert.ok(!groups[1].items.some(item => item.icon === '😴'));
  assert.equal(rankedReactions({ ...schedule, reactionChoices: history }).length, 6);
  assert.equal(emojiGroups([], 0, '')[0].label, 'Smileys & people');
});
