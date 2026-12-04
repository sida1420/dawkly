# Dawly

Dawly is a Windows-first, local-first weekly timetable for planning reusable activities. The current build is a browser-based interface prototype with sample schedules and in-memory edits.

## Run the prototype

From the project directory with Node.js 22.12 or newer:

```sh
npm ci
npm run dev
```

Open the local URL printed by Vite. The timetable fits the full day by default. Hold Ctrl and scroll over the timetable to zoom. Click the time ruler on the left to fit the full day again.

Drag a range to choose an activity. Double-click a block or press Enter on it to edit its activity and description. Right-click for exact time, color, and notification edits. The **Planned time** icon lists the displayed week's allocated time by activity.

Run `npm test` for the calendar behavior tests, `npm run check` for Svelte and TypeScript, and `npm run build` for a production frontend build. Refreshing the prototype restores the sample data.

## Project layout

```text
├── AGENTS.md      # Repository instructions
├── src/           # Svelte and TypeScript frontend
└── src-tauri/
    └── src/       # Rust desktop application
```

## Layout for the prototype and desktop spike

The timetable prototype runs independently in a browser. A separate Tauri 2 spike will measure the desktop lifecycle and tray resource use.

| Area | Files and responsibilities |
| --- | --- |
| Frontend build | Keep `package.json`, `index.html`, Vite and TypeScript configuration, and the package manager lockfile at the root. Vite builds static assets to `dist/`. |
| Timetable frontend | Start with `src/main.ts` and `src/App.svelte`. Keep calendar geometry and overlap calculations in plain TypeScript modules so the prototype can run and be checked in a browser independently of Tauri. |
| Desktop build | Put `Cargo.toml`, `Cargo.lock`, `build.rs`, and `tauri.conf.json` in `src-tauri/`. Point `frontendDist` to `../dist` when wiring the desktop build. Put desktop icons and capability files under `src-tauri/icons/` and `src-tauri/capabilities/` when needed. |
| Rust runtime | Use `src-tauri/src/main.rs` as the desktop entry point and `src-tauri/src/lib.rs` for Tauri setup. Add separate modules for scheduling, persistence, and platform integration as those responsibilities are implemented. |

The upstream Tauri Svelte template uses SvelteKit. For the handoff’s provisional plain Svelte and TypeScript stack, use Vite’s Svelte template as the frontend reference and Tauri’s project structure and Vite guide as the desktop references. A single application with one frontend package and one Rust crate fits the current scope and lets the browser prototype and desktop spike share the frontend entry point. [Vite Svelte + TypeScript template](https://github.com/vitejs/vite/tree/main/packages/create-vite/template-svelte-ts) · [Tauri Svelte template](https://github.com/tauri-apps/create-tauri-app/tree/dev/templates/template-svelte-ts) · [Tauri project structure](https://v2.tauri.app/start/project-structure/) · [Tauri Vite integration](https://v2.tauri.app/start/frontend/vite/)
