import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { Preferences } from './preferences';
import type { ReminderSound, Schedule, SoundOption } from './calendar';

type Presentation = { id: number; active: boolean; native_caption_height: number | null };
type WindowAction = 'quit' | 'systemMenu';

export const isDesktop = isTauri();

export function openExternalLink(url: string) {
  if (isDesktop) return invoke<void>('open_external_link', { url });
  window.open(url, '_blank', 'noopener,noreferrer');
  return Promise.resolve();
}

export const exportRangeFile = (json: string) => invoke<boolean>('export_range', { json });
export const importRangeFile = () => invoke<string | null>('import_range');

export function windowAction(action: WindowAction) {
  return invoke<void>('window_action', { action });
}

export function setCaptionAppearance(shell: HTMLElement, theme: Preferences['theme']) {
  const style = getComputedStyle(shell);
  const color = /^rgb\((\d+),\s*(\d+),\s*(\d+)\)$/.exec(style.backgroundColor);
  if (!color) return;
  return invoke<void>('window_caption_appearance', {
    color: color.slice(1).map(Number),
    dark: style.colorScheme === 'dark',
    theme: theme === 'system' ? null : theme,
  });
}

export async function watchPresentation(apply: (presentation: Presentation) => void) {
  const unlisten = await listen<Presentation>('dawkly://presentation-changed', ({ payload }) => apply(payload));
  try {
    apply(await invoke<Presentation>('presentation'));
    return unlisten;
  } catch (error) {
    unlisten();
    throw error;
  }
}

export function timetableReady(id: number, clockTicks: number, settings: boolean) {
  return invoke<void>('timetable_ready', { id, clockTicks, settings });
}

export function timetableSuspended(id: number, clockTicks: number, session: string | null) {
  return invoke<void>('timetable_suspended', { id, clockTicks, session });
}

export type PlanningPrompt = { target: number; can_snooze: boolean; open: boolean };
type Workspace = { schedule: Schedule; preferences: Partial<Preferences> };
export type BackupPreview = { fileName: string; activities: number; blocks: number; sounds: number };

export function loadWorkspace() {
  return invoke<Workspace & { session?: string | null }>('load_workspace');
}

export function openDataFolder() {
  return invoke<void>('open_data_folder');
}

export function exportBackup() {
  return invoke<boolean>('export_backup');
}

export function previewBackup() {
  return invoke<BackupPreview | null>('preview_backup');
}

export function cancelRestore() {
  return invoke<void>('cancel_restore');
}

export function restoreBackup() {
  return invoke<{ workspace: Workspace; sounds: SoundOption[]; recoveryFile: string | null }>('restore_backup');
}

export function saveWorkspace(data: { schedule: Schedule; preferences: Preferences }) {
  return invoke<void>('save_workspace', { data });
}

let viewWrites = Promise.resolve();
export function syncView(view: import('./browserStorage').TimelineView | null, choices: readonly import('./activityLearning').ActivityChoice[] | null, initial = false) {
  if (!isDesktop) return;
  // Keep the next successful update usable after a failed write.
  viewWrites = viewWrites.then(() => invoke<void>('sync_view', { view, choices, initial }))
    .catch(error => console.warn('Could not save the native view state', error));
}

export function getStartupRegistration() {
  return invoke<boolean | null>('startup_registration');
}

export function setStartupRegistration(enabled: boolean) {
  return invoke<boolean>('set_startup_registration', { enabled });
}

export function listReminderSounds() {
  return invoke<SoundOption[]>('list_sounds');
}

export function saveReminderSound(name: string, bytes: ArrayBuffer) {
  return invoke<ReminderSound>('import_reminder_sound', { name, wav: Array.from(new Uint8Array(bytes)) });
}

export function previewReminderSound(sound: ReminderSound, volume: number) {
  return invoke<void>('preview_reminder_sound', { sound, volume });
}

export function pendingPlan() {
  return invoke<PlanningPrompt | null>('pending_plan');
}

export function watchPlanningPrompt(show: (prompt: PlanningPrompt) => void) {
  return listen<PlanningPrompt>('dawkly://planning-reminder', ({ payload }) => show(payload));
}

export function finishPlanningPrompt(target: number, snooze: boolean) {
  return invoke<void>('finish_plan', { target, snooze });
}
