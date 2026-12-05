# Dawkly repository instructions

## Product direction

- If the local handoff `weekly-timetable-handoff-v2.md` is available, read it before changing behavior or architecture. Use the project guidance here and the task requirements in public checkouts. Treat confirmed decisions as requirements and provisional defaults as starting points for review.
- Prioritize the interactive weekly timetable prototype. Compare the proposed visual variants with the same data and interactions, and review them with the user before locking the visual design.
- Keep the desktop runtime spike narrow. Verify tray and window lifecycle, reminder delivery, and release-build resource use as specified in the handoff.

## Code ownership

- `src/` owns the Svelte and TypeScript interface, including pointer and keyboard interactions, temporary editing state, and calendar geometry. Keep time geometry and overlap layout independent of rendered components so they can be checked directly.
- `src-tauri/` owns Tauri configuration and packaging. `src-tauri/src/` owns committed schedule state, SQLite persistence, scheduling, and platform integration. When the frontend connects to Rust, use typed Tauri commands for ordinary operations. Keep the reminder scheduler independent of the window lifecycle.
- Add modules as their responsibilities emerge. Keep Windows integration behind the desktop boundary so the same model and scheduler can later support Linux.

## Working in this repo

- Investigate the relevant files and prior decisions first. Use reasonable, reversible defaults and surface assumptions that materially affect behavior.
- Before adding or changing build configuration or repository structure, check the relevant upstream conventions. See the [README's layout references](README.md#layout-for-the-prototype-and-desktop-spike) for the starting points.
- Give each rule and piece of state a clear owner. Keep changeable inputs separate from the logic that uses them.
- Verify the behavior affected by each change. Check timetable interactions at realistic desktop sizes and verify desktop lifecycle claims on the relevant platform. Report any material gaps.
