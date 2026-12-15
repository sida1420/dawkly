# Windows acceptance

Build the release executable and NSIS installer using the [project README](../../README.md). Use a disposable Windows profile for install, sign-out, and Explorer recovery checks.

## Native Iced preview

Run these checks from a clean PowerShell 7 session on an unobstructed Windows desktop after a release build.

```powershell
cargo test --release --workspace --locked
pwsh -File tests/acceptance/iced-preview.ps1
pwsh -File tests/acceptance/iced-startup.ps1
pwsh -File tests/acceptance/iced-reopen.ps1
```

For the drag benchmark, run `cargo test --release --locked -p dawkly-desktop drag_render_cost -- --ignored --test-threads=1 --nocapture` separately from other builds and tests.

To check note overlap with the mouse, add a two-line note to the Monday morning block in `--demo`. Ctrl-drag a copy down until the copy covers part of the note. Hold before releasing. The uncovered portion should stay visible during the drag and after release. Move the copy up past the bubble’s midpoint and check that the bubble shifts left. Press Escape to restore the original position. Click the covered area to verify the foreground block receives the click.

The caption test invokes the named Windows controls and checks that Close exits when the tray is disabled.

The startup test uses Node with `node:sqlite` to create an isolated workspace with the tray preference. It simulates sign-in with `--autostart`, verifies that duplicate automatic launches stay in the tray, then checks manual activation and the no-tray fallback. Pass `-IdleSeconds 600` to measure the resident process before the manual launch. It never changes Windows startup registration.

The reopen test uses the temporary demo. It sends 30 left-click callbacks to that process’s tray receiver and reads the Monday morning card from the window capture, using device pixels at the current DPI. It alternates Home and End and checks the exact new selection in the accessible window name. After timing, it checks F2, Enter and Escape against the same selection. A timeout fails the run. This measures the app from its tray callback onward and excludes the Shell’s mouse dispatch. The window name check alone cannot establish Narrator support for the timetable.

To observe a visible build with a real SQLite workspace and the scheduler active, start a fresh copy of the six-block fixture. Use the same Windows session for both builds. Keep the window open at the same size throughout each measurement.

```powershell
$fixture = node tests/acceptance/windows-fixture.mjs | ConvertFrom-Json
if (!$fixture.workspace) { throw 'Fixture creation failed' }
$exe = Resolve-Path target/release/dawkly-preview.exe
$preview = Start-Process $exe -ArgumentList '--workspace-dir', ('"' + $fixture.workspace + '"'), '--no-tray' -PassThru
try {
    Start-Sleep -Seconds 15
    if ($preview.HasExited) { throw 'Preview exited during startup' }
    $csv = Join-Path $fixture.root 'visible.csv'
    ./tests/acceptance/windows-observe.ps1 -RootPid $preview.Id -OutputCsv $csv -Seconds 600 -SampleEvery 1
} finally {
    if (!$preview.HasExited) { [void]$preview.CloseMainWindow() }
    $preview.Dispose()
}
```

For the Tauri comparison, quit any existing release instance, use a different fixture, and point `$env:WEBVIEW2_USER_DATA_FOLDER` to `Join-Path $fixture.root WebView` before launching `src-tauri/target/release/dawkly.exe` with the same arguments. Verify the WebView child belongs to that directory and match the window sizes before starting the observer. Quit the isolated instance when finished.

The observer follows the process tree. The CSV keeps private working set, private committed bytes and total working set separate. Use the median of three one-minute p95 private working sets for the visible target. Use the full ten-minute period for idle CPU. The output `averageMachineCpuPercent` is a percentage of total machine capacity. Inspect the CSV for missing samples or unexpected changes in process count.

For a release decision, use a disposable Windows account or VM.

1. Compare fresh installation, preview update, uninstall, reinstall and rollback. Verify that exiting the old tray is required before replacing a running binary. Check that the installed Tauri app and its workspace remain independent of this preview.
2. Try a copy of an existing backup, including imported sounds. Edit a generated repeat and an overnight block, export again, restore in a clean workspace and compare dates, notes, reminders and exceptions. Check the recovery path for a damaged archive.
3. Test manual launch, smart startup, tray-only startup, Windows startup approval, sign-out, Explorer recovery, notification clicks, mute and one audible alert. Check that each reminder has one receipt even after reopening.
4. At minimum size and mixed DPI, check keyboard focus, IME input, Narrator and clipping on short dense events. Exercise both resize handles, a group move, a repeat preview, copy previous week, cancel and Undo.
5. Measure idle CPU and private working set for ten minutes per fixture. Compare the same machine, data and sample interval with the Tauri build. Confirm actual tray clicks independently of the callback test.

The remaining sections refer to the Tauri release.

## Automated checks

From the repository root, run:

```powershell
npm test
npm run check
npm run build
cargo test --locked --release --lib --manifest-path src-tauri/Cargo.toml
```

Run `./tests/acceptance/windows-runtime.ps1 -Exe <release executable>` for isolated startup and reminder API checks. Observe audio and toast clicks separately in an installed test profile.

## Test modes

Close any existing Dawkly instance before switching modes. Hide is the default. Use `--destroy-on-close` to recreate the window on reopen, or `--no-tray` to exercise the startup fallback. Hide keeps the window and undo history in memory. Both modes reopen the saved timetable and zoom.

## Backup and restore

Run `node tests/acceptance/windows-fixture.mjs` to create disposable workspaces. Launch the release executable with `--workspace-dir` pointing to the fixture workspace. In Settings, export a backup, reject an invalid archive, cancel a valid preview, and restore the expanded fixture. Restart to confirm it loads. Run `node tests/acceptance/windows-readback.mjs <fixture root> restore` to check restored data and sound. Use the damaged workspace with the `recovery` readback mode for database recovery.

## Weekly planning

With a planning reminder pending, drag an empty range to open the activity picker. Check that the planning bar stays visible and the weekday headers and ruler stay in place. Cancel once, then repeat and save the block. Check that **Open week** still opens the target week.

## Desktop checks

1. In each mode, edit and zoom the timetable, close it with the Windows **Close** button, and left-click the tray icon to reopen it. Check the expected edit and zoom behavior. Right-click the icon and check the activity summary, mute and resume, and **Open timetable**. Check that Shift-clicking **Close** removes the icon and ends the process. Try reopening through a second executable launch and check that the original process opens one window. Check the Windows **Minimize** and **Maximize** buttons and the **Alt+Space** system menu. Repeat **Close** and taskbar restore with `--no-tray`, then quit with **Ctrl+Shift+Q**.
2. Install in a test account. In each policy, start a fresh instance with `--test-reminder`, close the window within ten seconds, and observe one banner with the Windows notification sound. Use `--test-toast` for a silent banner and `--test-sound` for the Windows sound by itself. Record the banner, sound, and Do Not Disturb settings. Repeat with notifications muted to verify suppression, and with **Quit** before the deadline to verify cancellation. Mute applies to the native test reminder and resets when the process exits.
3. For Hide, use `--spike-log` to compare `clock_ticks` at `suspended` and at the next `ready` after at least 90 seconds in the tray. Check that the current-time marker refreshes on reopen. Change **Time format** and repeat. Use a separate WebView renderer trace with a visible control sample to confirm whether layout and paint stop while hidden.
4. In a dedicated Windows test session, separately test Explorer recovery and sign-out for both policies. Restart Explorer after closing Dawkly to the tray. If the icon is temporarily missing, use a second launch to recover the window. Then start a fresh run, close Dawkly to the tray, and manually select **Sign out**. Check that the timetable never reopens and Dawkly never appears as a sign-out blocker.

## Compare Hide and Destroy

Use the same Windows release, machine, fixture, and notification state in both runs. The optional runtime log records process ID, Windows performance-counter ticks, presentation attempts and acknowledgments, and close and reminder outcomes. Keep the logs local.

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
