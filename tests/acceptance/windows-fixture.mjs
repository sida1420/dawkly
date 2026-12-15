import { mkdtempSync, mkdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';

const root = mkdtempSync(join(tmpdir(), 'dawkly-acceptance-'));
const workspace = join(root, 'Workspace');
const damagedWorkspace = join(root, 'Damaged');
mkdirSync(workspace);
mkdirSync(damagedWorkspace);
writeFileSync(join(damagedWorkspace, 'timetable.sqlite3'), 'Unreadable acceptance fixture');

const date = new Date();
const localDay = Date.UTC(date.getFullYear(), date.getMonth(), date.getDate()) / 86_400_000;
const monday = (localDay - (date.getDay() + 6) % 7) * 1440;
const activities = [
  { id: 'writing', name: 'Project writing', color: '#4b68b8' },
  { id: 'review', name: 'Review project deliverables', color: '#8c4f91' },
  { id: 'meeting', name: 'Team sync', color: '#2b8c76' },
];
const alerts = { before: 'off', start: 'off', end: 'off', sound: 'custom:1' };
const blocks = [
  ['writing', 0, 570, 720], ['review', 0, 600, 750], ['meeting', 0, 645, 765],
  ['writing', 2, 495, 550], ['review', 3, 840, 960], ['meeting', 3, 905, 950],
].map(([activityId, day, from, to], index) => ({
  id: 'acceptance-' + index,
  activityId,
  color: activities.find(activity => activity.id === activityId).color,
  start: monday + day * 1440 + from,
  end: monday + day * 1440 + to,
  alerts,
}));
const preferences = { theme: 'dark', planningAction: 'off', notifications: false };
if (process.argv.includes('--tray')) preferences.startupMode = 'tray';
const wav = Buffer.alloc(44 + 1600);
wav.write('RIFF', 0);
wav.writeUInt32LE(wav.length - 8, 4);
wav.write('WAVEfmt ', 8);
wav.writeUInt32LE(16, 16);
wav.writeUInt16LE(1, 20);
wav.writeUInt16LE(1, 22);
wav.writeUInt32LE(8000, 24);
wav.writeUInt32LE(16000, 28);
wav.writeUInt16LE(2, 32);
wav.writeUInt16LE(16, 34);
wav.write('data', 36);
wav.writeUInt32LE(1600, 40);

const db = new DatabaseSync(join(workspace, 'timetable.sqlite3'));
db.exec(`BEGIN;
  CREATE TABLE activities (id TEXT PRIMARY KEY, ordinal INTEGER NOT NULL, name TEXT NOT NULL, color TEXT NOT NULL, profile TEXT NOT NULL);
  CREATE TABLE blocks (id TEXT PRIMARY KEY, ordinal INTEGER NOT NULL, activity_id TEXT NOT NULL REFERENCES activities(id), start INTEGER NOT NULL, end INTEGER NOT NULL CHECK(end > start), color TEXT NOT NULL, profile TEXT NOT NULL);
  CREATE TABLE metadata (key TEXT PRIMARY KEY, value TEXT NOT NULL);
  CREATE TABLE receipts (key TEXT PRIMARY KEY, handled INTEGER NOT NULL);
  CREATE TABLE sounds (id INTEGER PRIMARY KEY, name TEXT NOT NULL, wav BLOB NOT NULL);
  PRAGMA user_version = 1;`);
const insertActivity = db.prepare('INSERT INTO activities VALUES (?, ?, ?, ?, ?)');
for (const [index, entry] of activities.entries()) insertActivity.run(entry.id, index, entry.name, entry.color, '{}');
const insertBlock = db.prepare('INSERT INTO blocks VALUES (?, ?, ?, ?, ?, ?, ?)');
for (const [index, block] of blocks.entries()) {
  insertBlock.run(block.id, index, block.activityId, block.start, block.end, block.color, JSON.stringify({ alerts }));
}
db.prepare('INSERT INTO metadata VALUES (?, ?)').run('preferences', JSON.stringify(preferences));
db.prepare('INSERT INTO sounds VALUES (?, ?, ?)').run(1, 'Acceptance WAV', wav);
db.exec('COMMIT');
db.close();

const importFile = join(root, 'Expanded fixture.dawkly');
const invalidFile = join(root, 'Invalid fixture.dawkly');
const exportFile = join(root, 'Exported fixture.dawkly');
const extraActivity = { id: 'restored', name: 'Restored checkpoint', color: '#246d91' };
writeFileSync(importFile, JSON.stringify({
  format: 'dawkly-backup', version: 1,
  workspace: {
    schedule: {
      activities: [...activities, extraActivity],
      blocks: [...blocks, { id: 'restored-block', activityId: extraActivity.id, color: extraActivity.color, start: monday + 1440 + 720, end: monday + 1440 + 780 }],
    },
    preferences,
  },
  sounds: [{ id: 1, name: 'Acceptance WAV', wav: wav.toString('base64') }],
}));
writeFileSync(invalidFile, '{ invalid fixture');
console.log(JSON.stringify({ root, workspace, damagedWorkspace, importFile, invalidFile, exportFile }));
