import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';

const [root, mode = 'restore'] = process.argv.slice(2);
if (!root || !['restore', 'recovery'].includes(mode)) {
  throw Error('Usage: node tests/acceptance/windows-readback.mjs <fixture root> [restore|recovery]');
}

const readArchive = path => JSON.parse(readFileSync(path, 'utf8'));
const exported = readArchive(join(root, 'Exported fixture.dawkly'));
assert.equal(exported.format, 'dawkly-backup');
assert.equal(exported.version, 1);
assert.equal(exported.workspace.schedule.blocks.length, 6);
assert.equal(exported.workspace.schedule.activities.length, 3);
assert.equal(exported.sounds.length, 1);
assert.equal(exported.sounds[0].id, 1);

let file;
if (mode === 'restore') {
  const recoveryDir = join(root, 'Workspace', 'Backups', 'Recovery');
  const files = readdirSync(recoveryDir).filter(name => /^before-restore-.*\.dawkly$/.test(name));
  assert.equal(files.length, 1);
  const previous = readArchive(join(recoveryDir, files[0]));
  assert.deepEqual(previous, exported);
  file = join(root, 'Workspace', 'timetable.sqlite3');
} else {
  const directory = join(root, 'Damaged');
  assert.equal(readFileSync(join(directory, 'timetable.sqlite3'), 'utf8'), 'Unreadable acceptance fixture');
  const active = readFileSync(join(directory, 'active-workspace'), 'utf8').trim();
  assert.match(active, /^timetable-recovered-[\d-]+\.sqlite3$/);
  file = join(directory, active);
}

const db = new DatabaseSync(file, { readOnly: true });
try {
  const sound = db.prepare('SELECT wav FROM sounds WHERE id = 1').get();
  assert.equal(Buffer.from(sound.wav).toString('base64'), exported.sounds[0].wav);
  const activities = db.prepare('SELECT count(*) AS count FROM activities').get().count;
  const blocks = db.prepare('SELECT count(*) AS count FROM blocks').get().count;
  if (mode === 'restore') {
    assert.ok(activities >= 4);
    assert.ok(blocks >= 7);
    assert.equal(db.prepare('SELECT count(*) AS count FROM blocks WHERE id = ?').get('restored-block').count, 1);
  } else {
    assert.equal(activities, 3);
    assert.equal(blocks, 6);
  }
  console.log(JSON.stringify({ mode, activities, blocks, wavBytes: sound.wav.length }));
} finally {
  db.close();
}
