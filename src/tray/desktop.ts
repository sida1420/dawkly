import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { Preferences } from '../preferences';
import type { TrayBlock } from './status';

export type TraySchedule = {
  blocks: TrayBlock[];
  clock: Preferences['clock'];
  theme: Preferences['theme'];
};

type MuteStatus = {
  muted: boolean;
  muteUntil: number | null;
};

type TraySnapshot = TraySchedule & MuteStatus & {
  panelWidth: number;
  shadowSpace: number;
  flyoutOffset: number;
  flyoutLeft: boolean;
};

export type TrayAction = 'open' | 'close' | 'quit' | 'hour' | 'tomorrow' | 'untilResumed' | 'resume';

export function syncTraySchedule(schedule: TraySchedule) {
  return invoke<void>('sync_tray_schedule', schedule);
}

export function watchTraySchedule(update: (schedule: TraySchedule) => void) {
  return listen<TraySchedule>('dawkly://tray-schedule', ({ payload }) => update(payload), {
    target: { kind: 'WebviewWindow', label: 'tray-popup' },
  });
}

export function getTraySnapshot() {
  return invoke<TraySnapshot>('tray_snapshot');
}

export function layoutTray(height: number, flyout: boolean) {
  return invoke<void>('tray_layout', { height, flyout });
}

export function runTrayAction(action: TrayAction) {
  const midnight = new Date();
  midnight.setHours(24, 0, 0, 0);
  return invoke<MuteStatus | null>('tray_action', {
    action, until: action === 'tomorrow' ? midnight.getTime() : null,
  });
}
