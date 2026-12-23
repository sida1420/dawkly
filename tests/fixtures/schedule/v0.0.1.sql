-- Frozen synthetic v0.0.1 schema (DB v2: nullable blocks.activity_id). Only synthetic data.
BEGIN;
CREATE TABLE activities (
   id TEXT PRIMARY KEY, ordinal INTEGER NOT NULL, name TEXT NOT NULL,
   color TEXT NOT NULL, profile TEXT NOT NULL
);
CREATE TABLE blocks (
   id TEXT PRIMARY KEY, ordinal INTEGER NOT NULL,
   activity_id TEXT REFERENCES activities(id),
   start INTEGER NOT NULL, end INTEGER NOT NULL CHECK(end > start),
   color TEXT NOT NULL, profile TEXT NOT NULL
);
CREATE TABLE metadata (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE receipts (key TEXT PRIMARY KEY, handled INTEGER NOT NULL);
CREATE TABLE sounds (id INTEGER PRIMARY KEY, name TEXT NOT NULL, wav BLOB NOT NULL);
PRAGMA user_version = 2;
COMMIT;
INSERT INTO activities VALUES ('study',0,'Study','#347660','{"icon":"📚","alerts":{"before":"off","start":"sound","end":"off","sound":"custom:1"}}');
INSERT INTO blocks VALUES ('b1',0,'study',540,600,'#347660','{"note":"Ch. 1","reaction":"👍"}');
INSERT INTO blocks VALUES ('b2',1,NULL,720,765,'#428fdf','{"title":"Errand","icon":"🌍"}');
INSERT INTO metadata VALUES ('series','[{"id":"r1","firstDay":1,"template":{"id":"b1","activityId":"study","start":57600000,"end":57600060,"color":"#347660"},"periods":[{"unit":"days","interval":2,"weekdays":[],"anchorDay":40000,"fromDay":40000,"untilDay":40010,"minute":540,"duration":60}],"deletedDays":[]}]');
INSERT INTO metadata VALUES ('preferences','{"clock":"24","planningAction":"off"}');
INSERT INTO sounds VALUES (1,'Chime tone',X'52494646C400000057415645666D74201000000001000100401F0000803E00000200100064617461A000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000');
