-- Original v1 schema, before the storage extraction. Only synthetic data.
BEGIN;
CREATE TABLE activities (
   id TEXT PRIMARY KEY, ordinal INTEGER NOT NULL, name TEXT NOT NULL,
   color TEXT NOT NULL, profile TEXT NOT NULL
);
CREATE TABLE blocks (
   id TEXT PRIMARY KEY, ordinal INTEGER NOT NULL,
   activity_id TEXT NOT NULL REFERENCES activities(id),
   start INTEGER NOT NULL, end INTEGER NOT NULL CHECK(end > start),
   color TEXT NOT NULL, profile TEXT NOT NULL
);
CREATE TABLE metadata (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE receipts (key TEXT PRIMARY KEY, handled INTEGER NOT NULL);
CREATE TABLE sounds (id INTEGER PRIMARY KEY, name TEXT NOT NULL, wav BLOB NOT NULL);
PRAGMA user_version = 1;
COMMIT;
INSERT INTO activities VALUES ('read',0,'Reading','#347660','{}');
INSERT INTO blocks VALUES ('one',0,'read',540,600,'#347660','{"reaction":"👍","descriptionOverride":true,"description":""}');
INSERT INTO metadata VALUES ('preferences','{"clock":"24","planningAction":"off"}');
