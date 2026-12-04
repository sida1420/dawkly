import type { AlertMode, ReminderEvent, ReminderSound } from './calendar';

export const optionalBlockActions = [
  { id: 'time', label: 'Edit time' },
  { id: 'color', label: 'Edit color' },
  { id: 'notifications', label: 'Notifications' },
  { id: 'duplicate', label: 'Duplicate to days' },
] as const;

export type OptionalBlockAction = typeof optionalBlockActions[number]['id'];

export const activeRangeRatios = [1, 1.25, 1.5, 1.75, 2] as const;
export const zoomLevels: readonly number[] = [1, 1.25, 1.5, 2, 2.5, 3];

export type Preferences = {
  theme: 'system' | 'light' | 'dark';
  firstDay: number;
  clock: '24' | '12';
  snap: number;
  blockTimes: boolean;
  activeRange: typeof activeRangeRatios[number];
  notifications: boolean;
  advanceMinutes: number;
  reminderDefaults: Record<ReminderEvent, { mode: Exclude<AlertMode, 'default'>; sound: ReminderSound }>;
  hiddenBlockActions: OptionalBlockAction[];
};

export const defaultPreferences: Preferences = {
  theme: 'system', firstDay: 1, clock: '24', snap: 15,
  blockTimes: true, activeRange: 1, notifications: true, advanceMinutes: 5,
  hiddenBlockActions: [],
  reminderDefaults: {
    before: { mode: 'off', sound: 'Chime' },
    start: { mode: 'both', sound: 'Chime' },
    end: { mode: 'off', sound: 'Soft bell' },
  },
};
