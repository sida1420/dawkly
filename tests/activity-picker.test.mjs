import assert from 'node:assert/strict';
import { test } from 'node:test';
import { pickerSuggestions, rankActivityMatches } from '../src/calendar.ts';
import { activityPopularity, decodeActivityChoices } from '../src/activityLearning.ts';

const day = 86_400_000;
const activity = (name, extra = {}) => ({ id: name, name, color: '#446688', ...extra });
const library = ['Lunch break', 'Reading', 'Quiet reading', 'Deep study'].map(name => activity(name));
const shortlist = (query, scores) => pickerSuggestions(library, query, scores);
const names = result => result.options.map(({ name }) => name);

test('typed match quality outranks personal popularity and chooses a unique strongest prefix', () => {
  const scores = new Map([['lunch break', 100], ['quiet reading', 50]]);
  const result = shortlist('rea', scores);
  assert.deepEqual(names(result), ['Reading', 'Quiet reading', 'Lunch break', 'rea']);
  assert.equal(result.defaultIndex, 0);
  const exact = shortlist('  ＲＥＡＤＩＮＧ  ', scores);
  assert.deepEqual(names(exact), ['Reading', 'Quiet reading']);
  assert.equal(exact.defaultIndex, 0);
});

test('typos and ambiguous prefixes need a selection, while an unmatched name can be created', () => {
  const typo = shortlist('raeding', new Map([['quiet reading', 50]]));
  assert.deepEqual(typo.options.map(({ name, kind }) => [name, kind]), [
    ['Reading', 'select'], ['Quiet reading', 'select'], ['raeding', 'create'],
  ]);
  assert.equal(typo.defaultIndex, -1);
  assert.equal(pickerSuggestions([activity('Read'), activity('Reading')], 'rea').defaultIndex, -1);
  assert.equal(shortlist('brea').defaultIndex, 0);
  assert.equal(shortlist('rea').options[0].name, 'Reading');
  const missing = shortlist('Guitar');
  assert.deepEqual(missing.options, [{ name: 'Guitar', kind: 'create' }]);
  assert.equal(missing.defaultIndex, 0);
});

test('blank suggestions use personal popularity and archived activities require an exact restore choice', () => {
  const activities = [...library, activity('Writing', { archived: true }), activity('Drama', { removedFromLibrary: true })];
  const blank = pickerSuggestions(activities, '', new Map([['reading', 3], ['writing', 6]]));
  assert.deepEqual(names(blank), ['Reading', 'Lunch break', 'Quiet reading', 'Deep study']);
  assert.equal(blank.defaultIndex, -1);
  const archived = pickerSuggestions(activities, 'writing');
  assert.equal(archived.options[0].kind, 'restore');
  assert.equal(archived.defaultIndex, -1);
  assert.deepEqual(pickerSuggestions(activities, 'Drama').options, [{ name: 'Drama', kind: 'create' }]);
});

test('saved activity search shares picker ranking and honors its archived filter', () => {
  const activities = [
    ...library,
    activity('Reading journal', { archived: true }),
    activity('Reading archive', { removedFromLibrary: true }),
  ];
  const scores = new Map([['lunch break', 10], ['reading', 5]]);
  const search = (query, archived) => rankActivityMatches(activities, query, scores, archived).map(({ activity }) => activity.name);
  for (const query of ['', 'rea', 'raeding', '  ＲＥＡＤＩＮＧ  ', 'unmatched']) {
    assert.deepEqual(search(query, 'hide'), pickerSuggestions(activities, query, scores).options
      .filter(option => option.kind === 'select').map(option => option.name));
  }
  assert.deepEqual(search('reading j', 'hide'), []);
  assert.deepEqual(search('reading j', 'all'), ['Reading journal']);
  assert.deepEqual(search('Reading journal', 'hide'), []);
  assert.deepEqual(search('Reading archive', 'all'), []);
});

test('new usage can outweigh much older choices before the model has enough evidence to tune', () => {
  const choices = [
    ...Array.from({ length: 6 }, (_, index) => ({ name: 'lunch break', at: index * day })),
    { name: 'reading', at: 140 * day }, { name: 'reading', at: 141 * day },
  ];
  const profile = activityPopularity(choices);
  assert.equal(profile.halfLife, 28);
  assert.equal(names(shortlist('', profile.scores))[0], 'Reading');
});

test('the model learns a shorter half-life from a sustained change in choices', () => {
  const earlier = Array.from({ length: 22 }, (_, index) => ({ name: 'lunch break', at: index * day }));
  const later = Array.from({ length: 14 }, (_, index) => ({ name: 'reading', at: (50 + index) * day }));
  assert.equal(activityPopularity(earlier).halfLife, 28);
  const tuned = activityPopularity([...earlier, ...later]);
  assert.equal(tuned.halfLife, 14);
  assert.equal(names(shortlist('', tuned.scores))[0], 'Reading');
  assert.equal(names(shortlist('', activityPopularity(earlier).scores))[0], 'Lunch break');
});

test('invalid saved samples cannot influence the next session', () => {
  assert.deepEqual(decodeActivityChoices('invalid json'), []);
  assert.deepEqual(decodeActivityChoices(JSON.stringify([
    null, { name: '', at: 2 }, { name: 'invalid', at: -3 }, { name: 'invalid', at: '12' },
    { name: 'reading', at: 7 }, { name: 'lunch break', at: 3 },
  ])), [{ name: 'lunch break', at: 3 }, { name: 'reading', at: 7 }]);
});
