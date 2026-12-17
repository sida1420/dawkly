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

## Try the native Windows preview

The Iced preview runs separately from the Tauri release. With the Rust MSVC toolchain and C++ Build Tools installed, run this from the repository root.

```powershell
cargo run --locked --release -p dawkly-desktop -- --demo
```

Use `--dense` for a busier sample week. Both sample modes create temporary workspaces and disable scheduled reminders. Omit the flag to keep a separate timetable in `%LOCALAPPDATA%\Dawkly-Iced`. Close the window to use the tray. Shift-click Close or choose **Quit** to exit.

In a block description or note, paste a website or an absolute Windows file or folder path such as `C:\Work\brief.pdf`. Put paths with spaces on their own line or in double quotes. Dawkly also recognizes `file:///` URLs and UNC paths. An underlined block name marks a description link. Ctrl+click the block or click its current or next name in the tray to open the first description link. To open a note link, hover over the bubble and click the underlined text directly. Relative paths stay plain text. Folders open in File Explorer. Network locations and unfamiliar file types ask for confirmation before opening.

The preview has its own Windows identity, tray process, startup setting and workspace. To try your timetable, export a backup from the release app and restore that copy in the preview. The two copies do not sync. Undo history lasts for the current session.

To build an independent per-user preview installer with NSIS 3 on your PATH, run these commands from the repository root.

```powershell
cargo build --release --locked -p dawkly-desktop
makensis packaging/windows/preview.nsi
```

The installer is `target/release/Dawkly-Iced-Preview-Setup.exe`. It targets `%LOCALAPPDATA%\Programs\Dawkly Iced Preview`. Quit the preview before updating it. The uninstaller leaves the timetable and backups in place. Installed upgrade and rollback testing is still required before the native app can replace the release.

Run `cargo test --workspace --locked` for the native tests. On a Windows desktop, `pwsh -File tests/acceptance/iced-preview.ps1` exercises the release build’s caption controls in a disposable sample window. The [migration fixtures](tests/fixtures/migration/) compare the Rust implementation with the existing scheduling and placement rules. To regenerate them after an intentional change to those rules, run these commands from the root and review the resulting differences.

```powershell
node --experimental-strip-types tests/fixtures/migration/reference.mjs
node --experimental-strip-types tests/fixtures/migration/timetable.mjs
```

## Project layout

| Path | Responsibility |
| --- | --- |
| `src/` | Svelte interface and scheduling interactions |
| `src/timetable/` | Grid, overlap placement, and block selection |
| `src/tray/` | Tray popup |
| `src-tauri/` | Windows integration, Tauri commands, and release packaging |
| `crates/dawkly-core/` | Timetable rules, SQLite, backups, and reminder scheduling |
| `crates/dawkly-audio/` | Shared reminder sound playback |
| `crates/dawkly-startup/` | Windows login registration shared by both desktop apps |
| `crates/dawkly-frame/` | Shared Windows caption, window placement and accessibility controls |
| `packaging/windows/` | Standalone Iced preview installer |
| `crates/dawkly-desktop/` | Native Iced preview, timetable rendering, and Windows host |
| `tests/` | Frontend tests, migration fixtures, and Windows acceptance tools |
