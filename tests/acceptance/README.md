# Windows acceptance checks

Build with `cargo build --release --locked`. Run each script in a fresh PowerShell 7 process from the repository root on an interactive Windows desktop. They use disposable workspaces. They do not register startup or install Dawkly.

```powershell
pwsh -File tests/acceptance/caption.ps1
pwsh -File tests/acceptance/startup.ps1
pwsh -File tests/acceptance/reopen.ps1
```

- **Caption** uses Windows UI Automation to invoke Maximize, Restore, Minimize and Close without a tray.
- **Startup** closes a fresh workspace to the tray and simulates a same-day sign-in. It checks single-instance activation and fallback when the tray is disabled. Add `-IdleSeconds 60` to collect resource samples using `observe.ps1`.
- **Reopen** measures 30 reopen cycles through the tray callback, checks for a painted timetable and sends keyboard input. It does not exercise the physical tray icon.

Run the drag benchmark separately with other builds stopped.

```powershell
cargo test --release --locked drag_render_cost -- --ignored --test-threads=1 --nocapture
```

## Manual release checks

1. Run `.\target\release\dawkly.exe --demo`. Drag across midnight, move a selection and undo. Check links, notes, repeats and Settings at narrow and maximized sizes.
2. Close to the tray, reopen with the left mouse button, then right-click the actual tray icon. Check the mute submenu. With the timetable visible, hold and release **Quit**. Watch for a native title bar flashing during exit.
3. On an isolated Windows account, install `target\release\Dawkly-Setup.exe`. Check sign-in behavior, tray-only reminder delivery, notification activation and sound with Windows notifications enabled.
4. Export a backup, change the sample timetable, restore it and confirm activities, reminders and sounds. Verify an invalid backup leaves the workspace intact.
5. Quit, update in place and confirm data and startup settings survive. Uninstall and check that the shortcut and the app’s own registration are gone while the workspace remains.

The files in `tests/fixtures/schedule/` are fixed regression inputs. Review changes to expected values independently from changes to scheduling or placement.
