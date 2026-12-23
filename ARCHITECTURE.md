# Dawkly architecture

Dawkly runs as a Rust desktop application on Windows. A [background process](src/main.rs) owns the application session and can outlive its windows. [Session](src/session.rs) opens the local SQLite workspace under `%LOCALAPPDATA%\Dawkly` by default. Demo sessions use temporary storage and skip the reminder loop.

## Code map

| To change | Start here | Owns | Verify with |
| --- | --- | --- | --- |
| Input and editing | [Update](src/update.rs), [actions](src/actions.rs), [editors](src/editor/) | Message routing, selection, drafts and commands | [Workflow tests](src/workflows.rs) |
| Timetable | [Grid](src/timetable.rs), [layout](src/timetable/layout.rs), [overlap](src/timetable/overlap.rs) | Time coordinates, card placement, hit testing and previews | [Grid tests](src/timetable/tests.rs) and a dense sample week |
| Schedule and storage | [Workspace](crates/dawkly-core/src/workspace.rs), [recurrence](crates/dawkly-core/src/workspace/recurrence.rs), [backup](crates/dawkly-core/src/workspace/backup.rs) | Persistent data, repeat rules and restore validation | [Backup tests](crates/dawkly-core/src/workspace/backup/tests.rs) and [fixed fixtures](tests/fixtures/schedule/) |
| Undo and redo | [Session](src/session.rs), [history](crates/dawkly-core/src/history.rs) | Write ordering, history entries and undo scope | History tests and library undo workflows |
| Reminders | [Scheduler](crates/dawkly-core/src/scheduler.rs), [runtime](src/runtime.rs), [audio](crates/dawkly-audio/) | Due events, wakeups and delivery | Scheduler tests and installed tray-only delivery |
| Window and tray | [Windows integration](src/platform/), [tray menu](src/tray_menu.rs), [frame](crates/dawkly-frame/) | Startup, single instance, tray actions and accessible window controls | Caption, startup and reopen scripts |
| Distribution | [Assets](assets/), [build script](build.rs), [Windows packaging](packaging/windows/) | Bundled resources and per-user installer | Install, upgrade and uninstall on Windows |

See [build and test commands](README.md#checks) and [Windows acceptance checks](tests/acceptance/README.md) for the procedures.

## State boundaries

- **Editing.** Keep drafts in the UI. `Session::commit` submits one edit at a time. On a successful `Message::Saved`, `Session::accept` advances history. A failed write must leave undo entries and suggestion scores intact.
- **Layout.** Keep time conversion and overlap placement independently testable. Drawing and pointer handling must agree on the same card bounds, including during previews.
- **Reminders.** Keep scheduling rules in the core crate and platform calls in the desktop layer. The runtime reconciles the committed store on wake or deadline. Release the store lock before playback so a sound cannot block edits. Keep this loop independent of the timetable window.
