# Dawkly Tracked Feature Specifications (`specs/`)

- **Baseline**: `ee5b816`
- **Status**: **35 `approved`, 0 `draft`** — all 35 specifications approved (`approved_by: "owner"`, `date: "2026-12-23"`). Tracked engineering defects and remaining test/manual gaps live in [oracle-gaps.md](oracle-gaps.md).
- **Source of truth**: Only the approved JSON specifications in this directory define required product behavior.

---

## Index of Specification Files

| File | Phase | Spec IDs | Count | Purpose |
| --- | --- | --- | --- | --- |
| [phase-1-data.json](phase-1-data.json) | 1 | `DATA-01` .. `DATA-08` | 8 | Data integrity, SQLite storage, edit pipeline, undo/redo, backups, range exchange, `v0.0.1` compatibility |
| [phase-2-scheduling.json](phase-2-scheduling.json) | 2 | `SCHED-01` .. `SCHED-08` | 8 | Calendar/DST arithmetic, day scaling, recurrence, pattern analysis, reminders, audio/toast delivery, planning prompt |
| [phase-3-timetable.json](phase-3-timetable.json) | 3 | `UI-01` .. `UI-09` | 9 | Timetable grid/zoom/overlap, block creation, direct manipulation, editors/clipboard, keyboard/focus, settings, notes/reactions/wiggle, links, planning UI |
| [phase-4-windows.json](phase-4-windows.json) | 4 | `WIN-01` .. `WIN-10` | 10 | Integrated caption/UIA, window placement, close-to-tray/quit, system tray, single-instance, startup, native dialogs, notifications, NSIS installer, desktop resource telemetry |
| [oracle-gaps.md](oracle-gaps.md) | S | All 35 specs | 35 | Engineering defects/mismatches/cleanup backlog, missing fixtures, test/oracle & Windows 10/11 gaps |

---

## `specs/phase-*.json` Schema

Each `specs/phase-{1..4}-*.json` file is UTF-8 JSON with top-level keys:

- `phase` (`1..=4` integer matching the file)
- `area` (non-empty string)
- `specs` (array of spec objects)

Each spec object contains:

| Field | Type / Rule |
| --- | --- |
| `id` | Unique non-empty identifier (`DATA-01..08`, `SCHED-01..08`, `UI-01..09`, `WIN-01..10`) |
| `name` | Plain user-facing feature name |
| `status` | One of `"draft"`, `"approved"`, `"cut"`, `"deferred"`, `"unspec'd"` |
| `approved_by` | `null` when `status` is `"draft"` or `"unspec'd"`; non-empty string when `"approved"`, `"cut"`, or `"deferred"` |
| `date` | `null` when `status` is `"draft"` or `"unspec'd"`; `YYYY-MM-DD` string when `"approved"`, `"cut"`, or `"deferred"` |
| `intent` | User trigger, inputs, and observable outcome |
| `invariants` | Non-empty array of falsifiable rules |
| `non_goals` | Non-empty array of explicit exclusions |
| `oracle` | Object with `"automated"` and `"windows_manual"` string arrays (at least one entry combined) |
| `phase` | Integer matching top-level `phase` (`1..=4`) |
| `code_owners` | Non-empty array of existing repo-relative file or directory paths |
| `existing_tests` | Array of existing repo script paths or canonical `<crate>::<module_or_file_path>::<fn_name>` Rust test symbols |
| `oracle_gaps` | Array of concrete test/oracle gaps, missing fixtures, and internal defects/mismatches |
| `decision_ids` | Array of related product decision IDs |

---

## Status Lifecycle & `unspec'd` Rule

1. **`draft`**: Candidate rule drafted from codebase discovery; awaiting Phase S owner decision. `approved_by` and `date` MUST be `null`.
2. **`approved`**: Explicitly ratified by owner (`approved_by` + `date` populated). Authorizes Oracle/Test and Implementer work against the spec's invariants.
3. **`change` -> updated `approved`**: When the owner picks `change` on a `DEC-*` item, the spec text is updated to match the owner's decision before marking `approved`.
4. **`cut`**: Explicitly removed from scope by owner (`approved_by` + `date` populated); supporting code/UI is scheduled for removal.
5. **`deferred`**: Explicitly deferred by owner + developer review (`approved_by` + `date` populated) with rationale and phase impact.
6. **`unspec'd`**: Any behavior present in the repository without an `approved` spec is tagged `unspec'd` (`approved_by: null`, `date: null`) and **cannot** be claimed as passing.

---

## Preserved Owner Decisions (2026-12-22)

1. **Windows 10 and 11 support**: Support both Windows 10 and Windows 11; capture independent evidence for each.
2. **Local agent notes**: Keep personal agent instructions local and gitignored; shared rules needed on a clean checkout belong in tracked project docs.
3. **Memory reporting**: Publish rounded memory observations with units, measurement, and conditions; they are not release limits.
4. **Coverage tooling**: Use stable line coverage and a decision checklist now; nightly branch instrumentation remains undecided.
5. **CI boundary**: Plan GitHub Actions for deterministic checks while keeping interactive Windows validation local (workflow creation is out of scope for Phase S scaffolding).
6. **`v0.0.1` compatibility**: Require compatibility with the latest released database and backup formats (`v0.0.1`: DB `user_version = 2`, archive `version = 1`), rechecking release identity before upgrade testing, while preserving older (`user_version = 1`) regression checks.
7. **Deferral sign-off**: Developer and owner review noncritical deferrals, recording approval per finding.
8. **No debug-only interface**: No development-only debugging interface is required.
