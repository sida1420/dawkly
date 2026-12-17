# Dawkly

Dawkly is a weekly planner for Windows. See all seven days at once, drag to block out time, and check how much of the week you’ve set aside for each activity.

**The code was written by AI.**

![Dawkly weekly timetable in dark mode](docs/images/weekly-timetable.png)

## Why use Dawkly?

- **Make the timetable yours.** Choose your first day of the week, time format, snapping interval and activity colors. Decide which actions appear on right-click and whether blocks show icons, notes or reactions.
- **Spend less time rebuilding your week.** Copy selected days from last week, set up repeats, or move several blocks together when plans change.
- **Keep reminders close.** Check what’s happening now and what’s next from the Windows tray, even with the timetable closed.
- **Keep your data local.** Your schedule stays on your PC. Export a backup from Settings to take your activities, blocks, preferences and imported sounds with you.
- **Lightweight.** the Windows release used **<40 MB with the timetable open** and **<30 MB in the tray**.

## Install

Download `Dawkly-Setup.exe` from [Releases](https://github.com/sida1420/dawly/releases) when available, or build it below. The installer runs for the current Windows user. Quit Dawkly from the tray before updating.

## Using the timetable

- Drag across one or more days to create a block. Choose a saved activity or enter a standalone title. Double-click a block to edit it.
- Right-drag to select multiple blocks, then drag the selection to move them together. Use **Ctrl+Z** to undo.
- Open **Planned time** for totals by activity. Overlapping blocks each contribute their scheduled duration.
- Paste websites or absolute Windows paths into descriptions or notes. Put a path with spaces on its own line or in double quotes. Relative paths stay plain text.
- An underlined block name marks a description link. **Ctrl+click** the block or click its name in the tray to open the first link. In a note, click the underlined link directly.
- Close the window to keep reminders running in the tray. Left-click the tray icon to reopen. Right-click for current and upcoming blocks, notification controls and **Quit**. **Shift+Close** exits the app.

## Build on Windows

Use a current stable Rust MSVC toolchain, Visual Studio C++ Build Tools and the Windows SDK. Run these commands in PowerShell from the repository root.

```powershell
cargo build --release --locked
.\target\release\dawkly.exe --demo
```

The demo uses a temporary timetable. Run `cargo run --release --locked` to open your own workspace. Use `--dense` for a busier sample week.

To build the per-user installer, install NSIS 3 and run the following after the release build.

```powershell
makensis packaging\windows\installer.nsi
```

The installer is written to `target\release\Dawkly-Setup.exe`. Only installed copies can configure launch at sign-in.

## Checks

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --release --locked
```

See the [Windows acceptance guide](tests/acceptance/README.md) for tray, notification and window checks.

## Project layout

| Path | Responsibility |
| --- | --- |
| `src/` | Iced application, session state, input and rendering |
| `src/timetable/` | Grid geometry, overlap placement, drawing and hit testing |
| `src/editor/` | Settings, block editors, pickers and planning |
| `src/platform/` | Windows tray, reminders, startup, files and single-instance handling |
| `crates/dawkly-core/` | Scheduling, history, SQLite, backups and recurrence |
| `crates/dawkly-frame/` | Window frame, placement and accessible caption buttons |
| `crates/dawkly-audio/` | Reminder sound playback |
| `assets/` | App icons, sample timetable, emoji data, fonts and licenses |
| `packaging/windows/` | Executable resources, manifest and installer |
| `tests/` | Frozen schedule fixtures and Windows acceptance scripts |
