# Dawkly design

Dawkly helps people arrange a week around recurring activities and one-off commitments. Keep all seven days visible together so users can compare plans while editing. The [usage guide](README.md#using-the-timetable) covers gestures and shortcuts.

## Interaction decisions

| Situation | Expected behavior | Why it matters |
| --- | --- | --- |
| Adding a saved activity | A single start time uses the saved duration. A dragged range keeps its exact length, even across midnight. | A default fills in missing information. An explicit end time takes priority. |
| Editing a block | Keep standalone titles and color changes local to the block. Canceling the picker removes the preview without creating a block. Clock picker clicks apply immediately, and multiline fields support standard Windows word-delete (`Ctrl+Backspace`/`Ctrl+Delete`) and clipboard shortcuts. | Trying an edit should leave the activity library and other occurrences intact. |
| Moving a selection | Preserve relative spacing. Canceling a date transfer restores the group. A completed resize matches its preview. | Users can plan a move before committing it. |
| Reviewing overlaps | Keep overlapping cards individually selectable. Two fully overlapping one-hour blocks contribute two hours to planned time by default, with a Settings option to deduplicate overlapping wall time. | Totals measure scheduled activity duration unless deduplication is enabled. |
| Undoing changes | Library undo applies only when the latest edit belongs to the library. Restoring a backup clears history. | Undo must never skip an intervening timetable edit or bring back a previous workspace. |
| Closing the window | With a tray available, reminders continue after close. Without a tray, automatic startup shows the window. | Background operation must leave a way back to the timetable. |

Keep the schedule local and the idle app lightweight. Revisit background behavior when a feature adds recurring work or requires a window to stay open.
