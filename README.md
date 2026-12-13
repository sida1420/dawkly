# Dawkly

Dawkly is a local-first weekly planner for Windows. Drag activities onto your timetable, see where you’ve allocated your time, and get reminders while the window is closed to the system tray. Your schedule stays on your PC.

![Dawkly’s seven-day timetable with color-coded activity blocks in dark mode](docs/images/weekly-timetable.png)

## Install on Windows

Look for the x64 setup executable (`Dawkly_<version>_x64-setup.exe`) on the [Releases page](https://github.com/sida1420/dawly/releases). It installs for your Windows account. If an installer is unavailable, follow [Build from source](#build-from-source). Windows may show a SmartScreen warning for an unsigned installer.

## Get started

- **Schedule an activity.** Drag across the timetable, then choose a saved activity or type a new one. Double-click a block or press Enter to edit its activity and description. Right-click for exact time, color, and reminder options.
- **Move or delete several blocks.** Right-drag to select a group, then drag a selected block to move them together. Right-click the group to delete it. Use **Edit → Undo** to reverse the last change.
- **Review the week.** Open **Planned time** to see the total and the time allocated to each activity. In **Settings → Weekly planning**, choose when Dawkly prompts you to plan the next week. Planning mode can copy activities from the previous week.
- **Run in the background.** Close the window to leave Dawkly in the tray. Left-click the tray icon to reopen the timetable. Right-click for current and upcoming activities, mute options, or **Quit**. Use **Settings → Startup** to configure launch at sign-in.

## Back up your timetable

In **Settings → Data**, choose **Export backup** to save your activities, blocks, preferences, and imported sounds in one `.dawkly` file. **Restore backup** previews the file before replacing your timetable. Dawkly saves a recovery copy before replacing a readable workspace and keeps up to seven automatic daily backups on days when data changes. Use **Open data folder** to find them.

## Build from source

Use Node.js 22.12 or newer, Rust with the Windows MSVC toolchain, Visual Studio C++ Build Tools, and WebView2. [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/)

```powershell
npm ci
npm run tauri -- dev
```

To package the Windows installer, quit any running Dawkly instance, including its tray process, then run `npm run tauri -- build --bundles nsis`. The installer is under `src-tauri/target/release/bundle/nsis/`. For a browser-only preview with sample data, run `npm run dev`.

See the [Windows acceptance guide](tests/acceptance/README.md) for automated checks and desktop verification.

## Project layout

| Path | Responsibility |
| --- | --- |
| `src/` | Svelte interface and scheduling interactions |
| `src/timetable/` | Grid, overlap placement, and block selection |
| `src/tray/` | Tray popup |
| `src-tauri/` | Windows integration, SQLite, reminders, backup, and packaging |
| `tests/` | Frontend tests and Windows acceptance tools |
