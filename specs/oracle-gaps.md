# Engineering Backlog, Defects & Spec-to-Oracle Gap Register (`specs/oracle-gaps.md`)

- **Rule**: Internal bugs, validation mismatches, dead code, missing regression fixtures, and test/Windows-verification gaps live here for engineering resolution.

---

## 1. Engineering Defects, Mismatches & Cleanup Status (Closed in M1–M4)

Items `#1`–`#22` from baseline `ee5b816` have been resolved and covered by automated regression tests:
- **Phase 1 (`#1`–`#7`)**: `#RGB`/`#RRGGBB` range parity, `Store::commit_edit` validation parity, `user_version > 2` error propagation without entering recovery mode, `Panel::Restore` keeping `self.archive` on error, trimming/rejecting blank sound names in `Store::import_sound`, upfront recovering guard in `App::pick_file`, and frozen `v0.0.1` DB (`user_version = 2`) and `.dawkly` (`version = 1`) fixtures in `tests/fixtures/schedule/`.
- **Phase 2 (`#8`–`#12`)**: Repeat UI supporting `>= 24h` / multi-day periods plus repeat-edit preview/metadata sync, exact local-midnight `"Until tomorrow"` mute (`MuteTomorrow`), reachable `"silent"` alert mode and clear volume UX, tray error banner rendering when closed to tray, and removal of undocumented `--test-reminder` / `DAWKLY_LOG` hooks.
- **Phase 3 (`#13`–`#16`)**: Spec-derived `DEC-UI-01` overlap/clickability/determinism tests, removing `cfg!(debug_assertions)` pixel skip and fixing Settings `Cancel` async `planningTime` validation/save, E2E expanded hover note link-click test, and dark-theme Win32 right-click text menu + dark popup styling (`src/text_menu.rs`).
- **Phase 4 (`#17`–`#22`)**: Dynamic `TOOLBAR_INSETS` across Timetable vs. Settings (`WIN-01`), dead `show_system_menu` removal (`WIN-01`), `StartupApproved` detection & non-snapping UI state (`WIN-06`), `FileDone(Ok(Cancel))` close abort (`WIN-03`), `0.0.1` version alignment across `Cargo.toml`/`app.rc`/`installer.nsi` (`WIN-09`), and `TaskbarCreated` tray recreation + `--demo` temp directory cleanup (`WIN-04`, `WIN-05`).

---

## 2. Spec-to-Oracle & Gap Matrix (All 35 Specs)

| Spec ID | Automated Coverage (M1–M4) | Remaining Windows 10/11 Manual Verification | Backlog / `DEC-*` |
| --- | --- | --- | --- |
| `DATA-01` | `v0_0_1_and_recovery::recovering_active_workspace_pointers_and_commit_validation_hold`, `workspace::tests::a_commit_survives_reload_and_invalid_edits_roll_back`, `storage::*`, `edits::*` | None beyond automated SQLite checks (`DATA-02`, `WIN-05`). | #1, #2 resolved |
| `DATA-02` | `recovering_active_workspace_pointers_and_commit_validation_hold`, `picker_oneoff_duration_clipboard_and_activity_deletion_follow_rules`, `session::tests::exclusive_workspace_and_restart` | Live `MessageBoxW` startup error & second-launch activation. | #3, #6 resolved |
| `DATA-03` | `error_recovery_and_restore::error_paths_deferred_close_and_restore_preserve_state`, `note_cancel_and_commit_preserve_the_reaction_and_support_undo` | Optional manual check on disk/permission write error. | #4 resolved |
| `DATA-04` | `recurrence_and_scale::history_evicts_past_50_and_clears_redo_on_new_edit`, `activity_and_history::*`, `error_recovery_and_restore`, `workflows::*` | Desktop `Ctrl+Z` / `Ctrl+Y` / `Ctrl+Shift+Z` check. | `DEC-DATA-01` |
| `DATA-05` | `automatic_backup_guards_retention_and_validation_bounds`, `error_recovery_and_restore`, `backup::tests::*` | Native Save/Open dialog restore on Win 10/11. | #1, #2, #4; `DEC-DATA-02` |
| `DATA-06` | `automatic_backup_guards_retention_and_validation_bounds`, `runtime::lifecycle_tests::runtime_start_demo_skips_loop_and_check_handles_recovery_and_play_errors` | None required beyond automated checks. | `DEC-DATA-03` |
| `DATA-07` | `recurrence_and_scale::range_import_validation_and_analyze_edge_cases`, `picker_oneoff_duration_clipboard_and_activity_deletion_follow_rules`, `parity::*` | Native Range Export/Import file dialogs on Win 10/11. | #1, #6 resolved |
| `DATA-08` | `v0_0_1_database_and_archive_fixtures_round_trip`, `sound_validation_reconcile_ticks_and_receipt_pruning`, `frame_tray_and_planning` | Installed `v0.0.1` in-place upgrade on Win 10/11. | #5, #7 resolved |
| `SCHED-01` | `clock_minutes_week_start_and_planned_time_boundaries`, `reconcile_grace_expiry_claim_failure_batching_and_sound_rules`, `calendar::tests::*` | Live OS timezone / DST transition while running. | `DEC-SCHED-01`, `DEC-UI-09` |
| `SCHED-02` | `scale::tests::*`, `recurrence_validation_sparse_lookahead_and_day_scale_ratios`, `midnight_active_range_scales_and_paints_zero_hour_proportionally` | Visual ruler & drag alignment under `activeRange` on Win 10/11. | #12 resolved |
| `SCHED-03` | `recurrence_validation_sparse_lookahead_and_day_scale_ratios`, `sound_validation_reconcile_ticks_and_receipt_pruning`, `parity::*`, `workflows::*` | Create/edit/break recurring series across weeks on Win 10/11. | #8; `DEC-SCHED-02` |
| `SCHED-04` | `analyze::tests::*`, `range_import_validation_and_analyze_edge_cases`, `parity::recent_patterns`, `workflows::*` | Inspect Analyze on `--demo` UI. | `DEC-SCHED-02` |
| `SCHED-05` | `reconcile_grace_expiry_claim_failure_batching_and_sound_rules`, `sound_validation_reconcile_ticks_and_receipt_pruning`, `scheduler::tests::*`, `storage::*` | Real Action Center toast batching & audio on Win 10/11. | #10; `DEC-SCHED-01/03/04` |
| `SCHED-06` | `runtime::lifecycle_tests::runtime_start_demo_skips_loop_and_check_handles_recovery_and_play_errors`, `frame_tray_and_planning`, `tray_mute_duration_is_a_dismissible_child` | Tray-closed reminder delivery & live mute menu on Win 10/11. | #9, #11, #12; `DEC-SCHED-03` |
| `SCHED-07` | `dawkly-audio::tests::play_sound_rejects_empty_and_non_wav_inputs`, `runtime::lifecycle_tests::*`, `notification::reminder_text_stays_literal_and_respects_sound_choice` | Installed `Show(&toast)`, `Activated`, & audio output on Win 10/11. | #10, #11; `DEC-SCHED-04` |
| `SCHED-08` | `planning_lifecycle_prepare_snooze_finish_and_expiry`, `frame_tray_and_planning`, `week_turn_cancel_restores_view_and_defers_planning` | Installed tray-closed planning prompt (`open`/`notification`). | `DEC-SCHED-05` |
| `UI-01` | `overlap_and_zoom::*`, `frame_tray_and_planning`, `layout::*`, `overlap::*`, `viewport::*`, `timetable::tests::*` | `1366x768 @ 100%` & `1920x1080 @ 125%/150%` visual check. | #13; `DEC-UI-01/02/08` |
| `UI-02` | `drag_and_resize::mid_drag_ctrl_alt_resize_grips_and_create_drag_follow_rules`, `picker_oneoff_duration_clipboard_and_activity_deletion_follow_rules`, `workflows::*` | Mouse backwards/cross-midnight drag-create & `Panel::Create`. | `DEC-UI-04` |
| `UI-03` | `drag_and_resize::mid_drag_ctrl_alt_resize_grips_and_create_drag_follow_rules`, `timetable::tests::*`, `workflows::*` | Live mouse marquee, edge auto-scroll, & DPI drag check. | `DEC-UI-03` |
| `UI-04` | `picker_clipboard_and_editors::*`, `workflows::*`, `editor::*` | Mouse editing across Clock/Calendar/HSV & anchor clamping. | `DEC-UI-04`, `DEC-UI-05` |
| `UI-05` | `text_menu::dark_menu_tests::dark_and_light_text_menu_colors_and_commands_work`, `editors_stats_shortcuts_compact_links_theme_and_captured_escape`, `keys::tests::*` | Live Win32 `TrackPopupMenu` dark rendering & UIA Narrator. | #16 resolved |
| `UI-06` | `editors_stats_shortcuts_compact_links_theme_and_captured_escape`, `panels_render_and_dismiss_in_compact_and_roomy_windows`, `sound_validation_reconcile_ticks_and_receipt_pruning` | `640x460`, `1366x768`, `1920x1080` Light/Dark/System inspect. | #14; `DEC-UI-05/08` |
| `UI-07` | `links_and_notes::expanded_hover_note_link_click_dispatches_message_link`, `timetable::tests::*`, `corner::*`, `wiggle::*` | Physical mouse wiggle cadence & hover interactions on Win 10/11. | #15; `DEC-UI-05/06` |
| `UI-08` | `links_and_notes::compact_links_wrap_placeholders_match_hits_and_underline_titles`, `expanded_hover_note_link_click_dispatches_message_link`, `links::*`, `paint::*` | `ShellExecuteW` & `MessageBoxW` safe synthetic target prompts. | #15; `DEC-UI-07` |
| `UI-09` | `picker_clipboard_and_editors::*`, `frame_tray_and_planning`, `workflows::*`, `editor::planning::*` | Native Range dialogs & visual Planned Time bars on Win 10/11. | `DEC-UI-09` |
| `WIN-01` | `dawkly-frame::tests::caption_drag_strip_respects_dynamic_insets`, `frame_tray_and_planning`, `tests/acceptance/caption.ps1` | Caption mouse hover, Snap Layouts, DWM sync, Win 10 MDL2. | #17, #18 resolved |
| `WIN-02` | `platform::host::show_and_placement_guards_respect_mode_recovery_and_bounds`, `frame_tray_and_planning`, `placement::*` | Maximized reopen & disconnected monitor clamping on Win 10/11. | `DEC-WIN-01` |
| `WIN-03` | `error_recovery_and_restore`, `frame_tray_and_planning`, `tests/acceptance/{caption,startup,reopen}.ps1` | Tray Quit flash check & OS sign-out behavior on Win 10/11. | #20; `DEC-WIN-01` |
| `WIN-04` | `platform::popup_position_clamps_and_flips_left_near_right_edge`, `frame_tray_and_planning`, `tray_menu::*`, `tests/acceptance/reopen.ps1` | Physical tray click, overflow, `TaskbarCreated`, & `SetWindowRgn`. | #22 resolved |
| `WIN-05` | `frame_tray_and_planning`, `session::tests::exclusive_workspace_and_restart`, `view_state::tests::*`, `tests/acceptance/startup.ps1` | Second-launch unminimize/focus & Win 10 run. | #22 resolved |
| `WIN-06` | `platform::startup::startup_approval_detects_windows_enabled_and_disabled_states`, `platform::host::show_and_placement_guards_respect_mode_recovery_and_bounds`, `startup.ps1` | Installed sign-out/sign-in & `StartupApproved` flow on Win 10/11. | #19; `DEC-WIN-01` |
| `WIN-07` | `platform::links::*`, `platform::links::file::*` | Native file dialog, `ShellExecuteW`, `MessageBoxW`, `explorer.exe`. | None |
| `WIN-08` | `platform::notification::reminder_text_stays_literal_and_respects_sound_choice` | Installed Action Center `Show(&toast)`, `Activated`, & sleep/resume. | #12 resolved |
| `WIN-09` | `frame_tray_and_planning` (version alignment across `Cargo.toml`/`app.rc`/`installer.nsi`) | `Dawkly-Setup.exe` install, `RequireClosed`, `v0.0.1` upgrade, uninstall. | #21 resolved |
| `WIN-10` | `frame_tray_and_planning` (tray-only idle subscription), `drag_render_cost`, `tests/acceptance/{reopen,startup,observe}.ps1` | Win 10 vs. Win 11 `600s` idle, dense reopen, & network/repaint checks. | `DEC-WIN-02` |
