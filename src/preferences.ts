import { windowsDefaultSound, type AlertMode, type ReminderEvent, type ReminderSound } from './calendar';

export const optionalBlockActions = [
  { id: 'time', label: 'Edit time' },
  { id: 'color', label: 'Edit color' },
  { id: 'notifications', label: 'Notifications' },
  { id: 'duplicate', label: 'Duplicate' },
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
  descriptionDisplay: 'none' | 'block' | 'menu';
  wiggle: boolean;
  activeRange: typeof activeRangeRatios[number];
  notifications: boolean;
  startupMode: 'smart' | 'open' | 'tray';
  planningAction: 'open' | 'notification' | 'off';
  planningDay: number;
  planningTime: string;
  reminderVolume: number;
  advanceMinutes: number;
  reminderDefaults: Record<ReminderEvent, { mode: Exclude<AlertMode, 'default'>; sound: ReminderSound }>;
  hiddenBlockActions: OptionalBlockAction[];
};

export const defaultPreferences: Preferences = {
  theme: 'system', firstDay: 1, clock: '24', snap: 15,
  descriptionDisplay: 'none', wiggle: false,
  blockTimes: true, activeRange: 1, notifications: true, advanceMinutes: 5,
  startupMode: 'smart', planningAction: 'open', planningDay: 0, planningTime: '18:00',
  reminderVolume: 60,
  hiddenBlockActions: [],
  reminderDefaults: {
    before: { mode: 'off', sound: windowsDefaultSound },
    start: { mode: 'both', sound: windowsDefaultSound },
    end: { mode: 'off', sound: windowsDefaultSound },
  },
};
