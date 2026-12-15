import { decodeActivityChoices, type ActivityChoice } from './activityLearning';
import { DAY } from './calendar';
import { activeRangeRatios, defaultPreferences, zoomLevels, type Preferences } from './preferences';

// Keep the original keys so the Dawkly rename preserves saved state.
const timelineKey = 'dawly.timeline-view.v1';
const choicesKey = 'dawly.activity-choices.v1';

export type TimelineView = { zoom: number; minute: number; activeRange: Preferences['activeRange'] };
const defaultView: TimelineView = { zoom: zoomLevels[0], minute: DAY / 2, activeRange: defaultPreferences.activeRange };

function read(key: string) {
  try { return localStorage.getItem(key); }
  catch { return null; }
}

function write(key: string, value: unknown) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
    return true;
  } catch {
    return false;
  }
}

export function loadTimelineView(): TimelineView {
  const value = read(timelineKey);
  if (value === null) return defaultView;
  try {
    const saved = JSON.parse(value) as Partial<Record<keyof TimelineView, unknown>> | null;
    if (!saved) return defaultView;
    const activeRange = saved.activeRange === true ? 1.75
      : activeRangeRatios.find(ratio => ratio === saved.activeRange) ?? defaultView.activeRange;
    const { zoom, minute } = saved;
    if (typeof zoom === 'number' && zoomLevels.includes(zoom) && typeof minute === 'number' && minute >= 0 && minute <= DAY) {
      return { zoom, minute, activeRange };
    }
    return { ...defaultView, activeRange };
  } catch {
    return defaultView;
  }
}

export function storeTimelineView(view: TimelineView) {
  return write(timelineKey, view);
}

export function loadActivityChoices() {
  return decodeActivityChoices(read(choicesKey));
}

export function storeActivityChoices(choices: readonly ActivityChoice[]) {
  return write(choicesKey, choices);
}
