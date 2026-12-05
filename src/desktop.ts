import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { Preferences } from './preferences';

type Presentation = { id: number; active: boolean; native_caption_height: number | null };
type WindowAction = 'quit' | 'systemMenu';

export const isDesktop = isTauri();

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

export function timetableSuspended(id: number, clockTicks: number) {
  return invoke<void>('timetable_suspended', { id, clockTicks });
}
