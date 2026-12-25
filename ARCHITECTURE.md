# Dawkly architecture

Dawkly runs as a Rust desktop application on Windows. A [background process](src/lib.rs) (launched via [main](src/main.rs)) owns the application session and can outlive its windows. [Session](src/session.rs) opens the local SQLite workspace under `%LOCALAPPDATA%\Dawkly` by default. Demo sessions use temporary storage and skip the reminder loop.

## Code map

| To change | Start here | Owns | Verify with |
| --- | --- | --- | --- |
| Input and editing | [App](src/lib.rs), [update](src/update.rs) ([handlers](src/update/)), [actions](src/actions.rs), [keys](src/keys.rs) ([navigation](src/keys/navigation.rs)), [editors](src/editor.rs) ([panels & settings](src/editor/)), [text menu](src/text_menu.rs) | Message routing, keyboard navigation, selection, drafts, panels, settings and commands | [Workflow tests](src/workflows.rs) ([suite](src/workflows/)) |
| Timetable | [Grid](src/timetable.rs), [gesture](src/timetable/gesture.rs), [layout](src/timetable/layout.rs), [paint](src/timetable/paint.rs) ([layers](src/timetable/paint/)), [corner](src/timetable/corner.rs) ([overlays](src/timetable/corner/)), [overlap](src/timetable/overlap.rs) | Time coordinates, drag/resize gestures, card placement, hit testing, notes, painting and previews | [Grid tests](src/timetable/tests.rs) ([cases](src/timetable/tests/)) and a dense sample week |
| Schedule and storage | [Workspace](crates/dawkly-core/src/workspace.rs) ([storage modules](crates/dawkly-core/src/workspace/)), [recurrence](crates/dawkly-core/src/workspace/recurrence.rs) ([analyze](crates/dawkly-core/src/workspace/recurrence/analyze.rs)), [backup](crates/dawkly-core/src/workspace/backup.rs) | Persistent SQLite data, validation, custom sounds, repeat rules and restore validation | [Backup tests](crates/dawkly-core/src/workspace/backup/tests.rs), [core tests](crates/dawkly-core/tests/) and [fixed fixtures](tests/fixtures/schedule/) |
| Undo and redo | [Session](src/session.rs), [history](crates/dawkly-core/src/history.rs) | Write ordering, history entries and undo scope | History tests and library undo workflows |
| Reminders | [Scheduler](crates/dawkly-core/src/scheduler.rs) ([alerts & planning](crates/dawkly-core/src/scheduler/)), [runtime](src/runtime.rs), [audio](crates/dawkly-audio/) | Due events, weekly planning prompts, wakeups and delivery | Scheduler tests and installed tray-only delivery |
| Window and tray | [View](src/view.rs), [Windows integration](src/platform/) ([emoji](src/platform/emoji.rs), [links](src/platform/links.rs)), [tray menu](src/tray_menu.rs), [frame](crates/dawkly-frame/src/lib.rs) & [caption](crates/dawkly-frame/src/caption.rs) ([paint](crates/dawkly-frame/src/caption/paint.rs)) | Window shell, startup, single instance, DirectWrite color emoji rasterization, link parsing/launch, tray actions and accessible window controls | Caption, startup and reopen scripts |
| Distribution | [Assets](assets/), [build script](build.rs), [Windows packaging](packaging/windows/) | Bundled resources and per-user installer | Install, upgrade and uninstall on Windows |

See [build and test commands](README.md#checks) and [Windows acceptance checks](tests/acceptance/README.md) for the procedures.

## State boundaries

- **Editing.** Keep drafts in the UI. `Session::commit` submits one edit at a time. On a successful `Message::Saved`, `Session::accept` advances history. A failed write must leave undo entries and suggestion scores intact.
- **Layout.** Keep time conversion and overlap placement independently testable. Drawing and pointer handling must agree on the same card bounds, including during previews. Render order (bottom to top) is fixed in [corner.rs](src/timetable/corner.rs): grid -> cards & icons -> slot/hover handles -> clipped reactions & compact notes -> current-time line -> expanded note -> hover countdown -> drag/marquee gesture -> app popups & sub-pickers.
- **Reminders.** Keep scheduling rules in the core crate and platform calls in the desktop layer. The runtime reconciles the committed store on wake or deadline. Release the store lock before playback so a sound cannot block edits. Keep this loop independent of the timetable window.
