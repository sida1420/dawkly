# Dawkly repository instructions

## Product direction

- If the local handoff `weekly-timetable-handoff-v2.md` is available, read it before changing behavior or architecture. Use the project guidance here and the task requirements in public checkouts. Treat confirmed decisions as requirements and provisional defaults as starting points for review.
- Keep the weekly timetable central to the interface and preserve the established activity and block editing workflows.
- Check Windows tray and window lifecycle, reminder delivery, and resource use when changing the desktop runtime.

## Code ownership

- `src/` owns the Svelte and TypeScript interface, including pointer and keyboard interactions, temporary editing state, and calendar geometry. Keep time geometry and overlap layout independent of rendered components so they can be checked directly.
- `src-tauri/` owns Tauri configuration and packaging. `src-tauri/src/` owns committed schedule state, SQLite persistence, scheduling, and platform integration. When the frontend connects to Rust, use typed Tauri commands for ordinary operations. Keep the reminder scheduler independent of the window lifecycle.
- Add modules as their responsibilities emerge. Keep Windows integration behind the desktop boundary so the same model and scheduler can later support Linux.

## Working in this repo

- Investigate the relevant files and prior decisions first. Use reasonable, reversible defaults and surface assumptions that materially affect behavior.
- Before adding or changing build configuration or repository structure, check the relevant upstream conventions. See the [project layout](README.md#project-layout) for the starting points.
- Give each rule and piece of state a clear owner. Keep changeable inputs separate from the logic that uses them.
- Verify the behavior affected by each change. Check timetable interactions at realistic desktop sizes and verify desktop lifecycle claims on the relevant platform. Report any material gaps.

## Shared behavior across Dawkly

- When a defect appears in one place, look for every place that implements the same behavior. Fix the shared owner and migrate duplicate implementations that follow the same rule. Preserve intentional differences and unrelated working behavior.
- Keep common appearance, spacing, interaction, focus, dismissal and validation rules in reusable components or functions. Callers supply content, data and the actions specific to their task. Use the established behavior unless a newer user decision changes it.
- A child picker opens over its parent without replacing or reflowing it. Preserve the draft and scroll position. Escape or an outside click dismisses the topmost picker without activating the control beneath it. Keep controls reachable at window edges.
- Reproduce the reported case and verify the shared fix from more than one entry point. For visual or input bugs, exercise the rebuilt app using the reported interaction, including mouse drag and release when relevant. Check both selection and cancellation and report any untested cases.
