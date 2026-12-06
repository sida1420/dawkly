# Dawkly

Dawkly is a Windows-first, local-first weekly timetable for planning reusable activities. The timetable uses sample schedules and in-memory edits. The Tauri desktop spike shares that timetable and adds a Windows tray and a one-shot test reminder.

## Run the prototype

From the project directory with Node.js 22.12 or newer:

```sh
npm ci
npm run dev
```

Open the local URL printed by Vite. The timetable fits the full day by default. Hold Ctrl and scroll over the timetable to zoom. Click the time ruler on the left to fit the full day again.

Drag a range to choose an activity. Double-click a block or press Enter on it to edit its activity and description. Right-click for exact time, color, and notification edits. The **Planned time** icon lists the displayed week's allocated time by activity.

Right-drag across blocks to select them. Left-drag any selected block to move the group, or right-click one and choose **Delete selected blocks**. Each group move or delete takes one Undo step. Press Escape or click empty time to clear the selection.

Run `npm test` for the calendar behavior tests, `npm run check` for Svelte and TypeScript, and `npm run build` for a production frontend build. Refreshing the prototype restores the sample data.

## Run the Windows desktop spike

Use Node.js, Rust for `x86_64-pc-windows-msvc`, Visual Studio C++ Build Tools, and WebView2. Run these from a Developer PowerShell in the project directory. [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/)

```powershell
npm ci
npm run tauri -- build --no-bundle
& .\src-tauri\target\release\dawkly.exe
```

The Dawkly installer uses a new Windows install entry. It can coexist with an older Dawly installation. Both builds use the same profile for saved zoom and activity suggestions.

Drag the empty space in the title bar to move the window. Use the Windows **Close** button or **Alt+F4** to close to the tray. Left-click the tray icon to open the timetable. Right-click it for the current and next activities, notification mute options, and **Quit**. Switch to another window, right-click the tray icon again, or press **Escape** in the popup to dismiss it. Hold **Shift** while clicking **Close**, use **Ctrl+Shift+Q**, or choose **Quit** to end the process. Quit one run before starting another, since a second launch opens the existing instance with its original mode. **Hide** is the default for this spike. To compare the experimental **Destroy** mode or simulate startup without a tray, use:

```powershell
& .\src-tauri\target\release\dawkly.exe --destroy-on-close
& .\src-tauri\target\release\dawkly.exe --no-tray
& .\src-tauri\target\release\dawkly.exe --destroy-on-close --no-tray
```

Destroy restores the fixture on reopen. Hide keeps in-memory edits. Both modes use the existing saved zoom. Native Close minimizes to the taskbar when the tray is unavailable at startup.

### Windows acceptance

1. In each mode, edit and zoom the timetable, close it with the Windows **Close** button, and left-click the tray icon to reopen it. Check the expected edit and zoom behavior. Right-click the icon and check the activity summary, mute and resume, and **Open timetable**. Check that Shift-clicking **Close** removes the icon and ends the process. Try reopening through a second executable launch and check that the original process opens one window. Check the Windows **Minimize** and **Maximize** buttons and the **Alt+Space** system menu. Repeat **Close** and taskbar restore with `--no-tray`, then quit with **Ctrl+Shift+Q**.
2. For Windows notification evidence, build the per-user installer with `npm run tauri -- build --bundles nsis`. The installer is under `src-tauri/target/release/bundle/nsis/`. Install it in a test account. In each policy, start a fresh instance with `--test-reminder`, close the window within ten seconds, and observe one banner and one WAV without the window opening. Record the banner, sound, and Do Not Disturb settings. Use `--test-toast` and `--test-chime` to identify each sound. If Windows adds a toast tone, record it and repeat with Dawkly’s toast sound off and its banners still enabled in the test account. Repeat with notifications muted to verify suppression, and with **Quit** before the deadline to verify cancellation. Mute applies to the native test reminder and resets when the process exits.
3. For Hide, use `--spike-log` to compare `clock_ticks` at `suspended` and at the next `ready` after at least 90 seconds in the tray. Check that the current-time marker refreshes on reopen. Change **Time format** and repeat. Use a separate WebView renderer trace with a visible control sample to confirm whether layout and paint stop while hidden.
4. In a dedicated Windows test session, separately test Explorer recovery and sign-out for both policies. Restart Explorer after closing Dawkly to the tray. If the icon is temporarily missing, use a second launch to recover the window. Then start a fresh run, close Dawkly to the tray, and manually select **Sign out**. Check that the timetable never reopens and Dawkly never appears as a sign-out blocker.

### Compare Hide and Destroy

Use the same Windows release, machine, fixture, and notification state in both runs. The optional spike log records process ID, Windows performance-counter ticks, presentation attempts and acknowledgments, and close and reminder outcomes. Keep the logs local.

```powershell
New-Item -ItemType Directory -Force .\runtime-spike.local | Out-Null
$exe = (Resolve-Path .\src-tauri\target\release\dawkly.exe).Path
$log = Join-Path $PWD 'runtime-spike.local\hide.log'
$arguments = @('--spike-log', ('"{0}"' -f $log))
$launchTick = [Diagnostics.Stopwatch]::GetTimestamp()
$process = Start-Process -FilePath $exe -ArgumentList $arguments -PassThru
```

For Destroy, use a separate log and add `--destroy-on-close` to `$arguments`. For startup, use `$launchTick` as the start. For tray reopen, left-click the icon and use `open_request origin=tray-left` as the start. Match `presentation_start` to `ready` by PID and ID. Compute milliseconds as `(endTick - startTick) * 1000 / [Diagnostics.Stopwatch]::Frequency`. Time the timetable view (`settings=false`) and check that the grid responds by moving a week and returning. Record failed attempts, including attempts with no `ready` within five seconds. Begin with five attempts per mode and report a median and range. Record first launch separately.

For each mode, let the closed window settle for one minute with no pending reminder. Record the process tree’s private bytes and working set at intervals for ten minutes. Count only Dawkly and WebView2 children attributable to its data directory. Use the total CPU-seconds delta over the interval divided by elapsed seconds and logical core count for whole-machine idle CPU. Repeat a measurement when it is noisy or close to a target. A preliminary comparison leaves the default on Hide.

## Project layout

```text
├── AGENTS.md      # Repository instructions
├── src/
│   ├── App.svelte # Main window and schedule state
│   ├── components/ # Shared controls and editors
│   ├── timetable/  # Grid, overlap layout and selection
│   └── tray/       # Tray popup frontend
├── src-tauri/      # Rust desktop application
└── tests/         # Frontend and schedule tests
```

## Layout for the prototype and desktop spike

The timetable prototype runs independently in a browser. The Tauri 2 spike uses the same frontend to measure the desktop lifecycle and tray resource use.

| Area | Files and responsibilities |
| --- | --- |
| Frontend build | Keep `package.json`, `index.html`, `tray.html`, Vite and TypeScript configuration, and the package manager lockfile at the root. Vite builds both frontend entries to `dist/`. |
| Timetable frontend | Start with `src/main.ts` and `src/App.svelte`. The grid and its placement and selection logic live in `src/timetable/`. Reusable controls and editors live in `src/components/`. |
| Tray frontend | `src/tray/` contains the popup, its desktop bridge, and the calculation for current and upcoming activities. |
| Desktop build | Put `Cargo.toml`, `Cargo.lock`, `build.rs`, and `tauri.conf.json` in `src-tauri/`. Point `frontendDist` to `../dist` when wiring the desktop build. Put desktop icons and capability files under `src-tauri/icons/` and `src-tauri/capabilities/` when needed. |
| Rust runtime | `src-tauri/src/lib.rs` wires Tauri together. `desktop/` owns window lifecycle, the Windows caption and tray integration. `reminder.rs` owns test reminder delivery and mute state. |

The upstream Tauri Svelte template uses SvelteKit. For the handoff’s provisional plain Svelte and TypeScript stack, use Vite’s Svelte template as the frontend reference and Tauri’s project structure and Vite guide as the desktop references. A single application with one frontend package and one Rust crate fits the current scope and lets the browser prototype and desktop spike share the frontend entry point. [Vite Svelte + TypeScript template](https://github.com/vitejs/vite/tree/main/packages/create-vite/template-svelte-ts) · [Tauri Svelte template](https://github.com/tauri-apps/create-tauri-app/tree/dev/templates/template-svelte-ts) · [Tauri project structure](https://v2.tauri.app/start/project-structure/) · [Tauri Vite integration](https://v2.tauri.app/start/frontend/vite/)
