<script lang="ts">
  import { onMount, tick } from 'svelte';
  import WeekGrid from './timetable/WeekGrid.svelte';
  import TaskPicker, { pickerHeight, pickerWidth } from './components/TaskPicker.svelte';
  import Description from './components/Description.svelte';
  import ReactionStrip from './components/ReactionStrip.svelte';
  import RepeatEditor from './components/RepeatEditor.svelte';
  import Analyze from './components/Analyze.svelte';
  import Shortcuts from './components/Shortcuts.svelte';
  import CopyPrevious from './components/CopyPrevious.svelte';
  import MoveOrCopy from './components/MoveOrCopy.svelte';
  import RangeTransfer from './components/RangeTransfer.svelte';
  import { access, bindings, commandFor } from './commands';
  import { firstLink, icons, react } from './annotations';
  import { breakRepeat, localNowMinute, materializeHistory, replaceOccurrences, resolveWindow } from './recurrence';
  import type { TransferPlan } from './timetable/transfer';
  import Settings from './Settings.svelte';
  import Dialog from './components/Dialog.svelte';
  import AlertFields from './components/AlertFields.svelte';
  import ColorPicker from './components/ColorPicker.svelte';
  import TimeFields from './components/TimeFields.svelte';
  import {
    DAY, activityDraft, blockForActivity, independentBlock, builtInSounds, clockMinutes, copyWeek, dateLabel, defaultAlerts, editBlockDetails, editBlockTime, editClockRange,
    intervalLabel, localDay, nameKey, plannedTimeByActivity, removeSavedActivity, saveBlockDetails, timeLabel, timetableActiveRange, weekLabel, weekOf,
    type Activity, type Alerts, type Block, type Interval, type PickerOption, type ReminderSound, type Schedule, type SoundOption,
  } from './calendar';
  import { defaultPreferences, optionalBlockActions, zoomLevels, type OptionalBlockAction } from './preferences';
  import { exampleSchedule, palette } from './fixtures';
  import { activityChoiceLimit, activityPopularity, type ActivityChoice } from './activityLearning';
  import { loadActivityChoices, loadTimelineView, storeActivityChoices, storeTimelineView, type TimelineView } from './browserStorage';
  import {
    openExternalLink, cancelRestore, exportBackup, finishPlanningPrompt, getStartupRegistration, isDesktop, listReminderSounds, loadWorkspace, pendingPlan, previewBackup, restoreBackup,
    previewReminderSound, saveReminderSound, saveWorkspace, syncView, setCaptionAppearance, setStartupRegistration, timetableReady,
    timetableSuspended, watchPlanningPrompt, watchPresentation, windowAction, type BackupPreview, type PlanningPrompt,
  } from './desktop';

  type Point = { x: number; y: number };
  type MenuCommand = { key?: keyof typeof access; label: string; shortcut?: string; run: () => void; danger?: boolean; disabled?: boolean };
  type MenuAction = MenuCommand | { label: string; items: MenuCommand[] };
  type BlockEditor = 'details' | 'time' | 'color' | 'notifications';
  type Modal = 'repeat' | 'analyze' | 'transfer' | 'shortcuts' | 'export' | 'import' | BlockEditor | 'activity' | 'delete-activity' | 'copy' | 'reset-preferences' | 'restore-backup';
  type HistoryScope = 'timetable' | 'saved-activities';
  type HistoryEntry = { schedule: Schedule; label: string; scope: HistoryScope; activityChoice?: ActivityChoice };

  const adaptiveSuggestions = import.meta.env.DEV || import.meta.env.MODE === 'picker-study';
  const firstWeek = weekOf(localDay());
  const plannedPopoverWidth = 344;
  const submenuWidth = 188;
  const submenuOverlap = 4;
  const submenuHoverDelay = 180;
  const submenuId = $props.id();
  const initialView = loadTimelineView();
  let today = $state(localDay());
  let now = $state(0);
  let week = $state(firstWeek);
  let schedule = $state.raw<Schedule>(isDesktop ? { activities: [], blocks: [] } : exampleSchedule(firstWeek));
  let undoStack = $state.raw<HistoryEntry[]>([]);
  let redoStack = $state.raw<HistoryEntry[]>([]);
  let activityChoices = $state.raw<ActivityChoice[]>([]);
  let activityScores = $derived(adaptiveSuggestions ? activityPopularity(activityChoices).scores : undefined);
  let preferences = $state({ ...defaultPreferences, activeRange: initialView.activeRange });
  let workspaceReady = $state(!isDesktop);
  let storageError = $state('');
  let lastQueuedWorkspace = '';
  let pendingSave = Promise.resolve();
  let saveRetry = $state(0);
  let startupEnabled = $state<boolean | null>(null);
  let startupPending = $state(false);
  let startupError = $state('');
  let expandedHours = $state.raw<Interval>();
  let rangeWeek: number | undefined;
  let settings = $state(false);
  let nativeCaptionHeight = $state<number | null>(null);
  let nativeCaption = $derived(nativeCaptionHeight !== null);
  let shell: HTMLDivElement;
  let zoomIndex = $state(zoomLevels.indexOf(initialView.zoom));
  let zoom = $derived(zoomLevels[zoomIndex]);
  let lastSavedView: TimelineView | undefined;
  let viewSaveTimer: number | undefined;
  let selectedIds = $state.raw<ReadonlySet<string>>(new Set());
  let selectionFocus = $derived(selectedIds.values().next().value ?? null);
  let pasteTarget = $state<number | null>(null);
  let clipboard = $state.raw<Block>();
  let draftRequest = $state<Interval | number>();
  let draftActivity = $state.raw<Activity>();
  function resolve(start: number, end: number) { return resolveWindow(schedule, start, end); }
  function draftFor(request: Interval | number, activity?: Activity) {
    return activityDraft(request, activity, typeof request === 'number' ? resolve(request, request + DAY) : []);
  }
  let draft = $derived(draftRequest === undefined ? undefined : draftFor(draftRequest, draftActivity));
  let pickerPoint = $state<Point>();
  let reactions = $state<ReturnType<typeof ReactionStrip>>();
  let menu = $state.raw<{ picker?: boolean; block?: Block; point: Point; width: number; actions: MenuAction[]; compact: boolean; trigger?: HTMLButtonElement }>();
  let submenu = $state.raw<{ point: Point; actions: MenuCommand[]; trigger: HTMLButtonElement; parentIndex: number; active: boolean }>();
  let submenuHoverTimer: number | undefined;
  let menuElement = $state<HTMLDivElement>();
  let submenuElement = $state<HTMLDivElement>();
  let menuIndex = $state(0);
  let plannedTimePoint = $state<Point>();
  let modal = $state<Modal>();
  let planning = $state(false);
  let planningPrompt = $state.raw<PlanningPrompt>();
  let planningError = $state('');
  let announcement = $state('');
  let grid: ReturnType<typeof WeekGrid>;
  let settingsReturnMinute = DAY / 2;
  let settingsReturnLeft = 0;
  let previousWeekButton = $state<HTMLButtonElement>();
  let settingsButton: HTMLButtonElement;
  let plannedTimeButton = $state<HTMLButtonElement>();
  let audio: AudioContext | undefined;
  let audioPreview: GainNode | undefined;
  let importedSounds = $state.raw<(SoundOption & { buffer?: AudioBuffer })[]>([]);
  let sounds = $derived([...builtInSounds, ...importedSounds]);
  let idCounter = 0;

  let editBlock = $state.raw<Block>();
  let editActivity = $state.raw<Activity>();
  let dialogTrigger: HTMLButtonElement | undefined;
  let resettingPreferences = $state(false);
  let backupBusy = $state<'export' | 'choose' | 'restore'>();
  let backupPreview = $state.raw<BackupPreview>();
  let backupNotice = $state('');
  let backupError = $state('');
  let formStart = $state('');
  let formEnd = $state('');
  let formName = $state('');
  let formDuration = $state<number>();
  let formDescription = $state('');
  let descriptionWasEdited = $state(false);
  let formActivity = $state.raw<Activity>();
  let activityChoicePending = $state(false);
  let formColor = $state(palette[0]);
  let colorInvalid = $state(false);
  let formAlerts = $state<Alerts>({ ...defaultAlerts });
  let formError = $state('');
  let remember = $state(true);
  let applyWeek = $state(false);
  let transferPreview = $state.raw<TransferPlan | null>(null);
  let copyPreview = $state.raw<Omit<Block, 'id'>[]>([]);
  let suggestionDays = $state<number>();
  let analyzed = $state(false);
  let transferSources = $state.raw<Block[]>([]);
  let copyHover = $state(false);
  let copyFocus = $state(false);
  let shift = $state(false);
  let showingGhosts = $derived(planning && (copyHover || (shift && copyFocus)) && !modal && !menu && !draft && !plannedTimePoint && !settings);
  let activitiesById = $derived(new Map(schedule.activities.map(activity => [activity.id, activity])));
  let weekBlocks = $derived(resolve(week * DAY, (week + 7) * DAY));
  let selection = $derived(weekBlocks.filter(item => selectedIds.has(item.id)));
  function inScope(item: Block, target: Block) {
    return item.id === target.id || (applyWeek && item.activityId === target.activityId);
  }
  let shownWeek = $derived(modal === 'transfer' && transferPreview
    ? weekOf(Math.floor(transferPreview.blocks[0].start / DAY), preferences.firstDay) : week);
  let displayBlocks = $derived.by(() => {
    if (modal === 'transfer' && transferPreview) {
      const originals = transferPreview.mode === 'move' ? new Set(transferSources.map(item => item.id)) : new Set();
      return resolve(shownWeek * DAY, (shownWeek + 7) * DAY).filter(item => !originals.has(item.id));
    }
    const block = editBlock;
    if (!block) return weekBlocks;
    if (modal === 'color') return weekBlocks.map(item => inScope(item, block) ? { ...item, color: formColor } : item);
    if (modal === 'details') return weekBlocks.map(item => item.id === block.id ? { ...item, description: formDescription } : item);
    return weekBlocks;
  });
  let plannedTime = $derived(Array.from(plannedTimeByActivity(weekBlocks, week), ([activityId, minutes]) => {
    const activity = activitiesById.get(activityId);
    return { activityId, name: activity?.name ?? 'Activity', color: activity?.color ?? 'var(--secondary)', minutes };
  }).sort((a, b) => a.name.localeCompare(b.name) || a.activityId.localeCompare(b.activityId)));
  let plannedTotal = $derived(plannedTime.reduce((sum, entry) => sum + entry.minutes, 0));
  let plannedScale = $derived(Math.ceil(plannedTime.reduce((max, entry) => Math.max(max, entry.minutes), 480) / 240) * 240);
  let currentWeek = $derived(weekOf(today, preferences.firstDay));
  let copyWindow = $derived.by(() => {
    const start = (week - 7) * DAY;
    const end = (week + 7) * DAY;
    return resolve(start, end).filter(block => block.start >= start && block.start < end)
      .sort((a, b) => a.start - b.start);
  });
  let copyActivities = $derived.by(() => {
    const targetStart = week * DAY;
    const ids = new Set<string>();
    for (const block of copyWindow) {
      if (block.start < targetStart && (!block.seriesId || block.start !== block.originalStart)) ids.add(block.activityId);
    }
    return schedule.activities.filter(activity => ids.has(activity.id));
  });
  function previousWeek(activities = copyActivities.map(item => item.id), days?: number[]) {
    return copyWeek(copyWindow, week, new Set(activities), days && new Set(days));
  }
  let ghosts = $derived.by(() => {
    const additions = modal === 'transfer' ? transferPreview?.blocks ?? []
      : modal === 'copy' ? copyPreview : showingGhosts ? previousWeek().additions : [];
    return additions.map((block, index) => ({ ...block, id: 'ghost-' + index }));
  });
  let referencedActivities = $derived(new Set([
    ...schedule.blocks.map(block => block.activityId), ...(schedule.series ?? []).map(rule => rule.template.activityId),
  ]));
  let savedActivities = $derived(schedule.activities.filter(activity => !activity.removedFromLibrary));
  let editBlockActivity = $derived(editBlock && activitiesById.get(editBlock.activityId));
  let canRememberBlockDefaults = $derived(!!editBlockActivity && !editBlockActivity.removedFromLibrary);
  let timePreview = $derived(modal === 'time' && editBlock ? editClockRange(editBlock, formStart, formEnd) : null);

  function updateClock() {
    const date = new Date();
    today = localDay(date);
    if (workspaceReady && schedule.series?.length) schedule = materializeHistory(schedule, localNowMinute(date));
    now = date.getHours() * 60 + date.getMinutes() + date.getSeconds() / 60;
  }

  $effect(() => {
    if (!isDesktop || !workspaceReady) return;
    void saveRetry;
    queueWorkspaceSave();
  });

  function queueWorkspaceSave() {
    if (!workspaceReady || backupBusy === 'restore') return;
    const encoded = JSON.stringify({ schedule, preferences: {
      ...preferences,
      advanceMinutes: Math.round(Math.max(1, Math.min(120, preferences.advanceMinutes ?? defaultPreferences.advanceMinutes))),
    } });
    if (encoded === lastQueuedWorkspace) return;
    lastQueuedWorkspace = encoded;
    pendingSave = pendingSave.catch(() => {}).then(async () => {
      try {
        await saveWorkspace(JSON.parse(encoded));
        storageError = '';
      } catch (error) {
        console.error(error);
        storageError = 'Could not save your timetable. Retry before closing Dawkly.';
        throw error;
      }
    });
    void pendingSave.catch(() => {});
  }

  function useWorkspace(saved: Awaited<ReturnType<typeof loadWorkspace>>) {
    schedule = materializeHistory(saved.schedule, localNowMinute());
    preferences = { ...defaultPreferences, activeRange: initialView.activeRange, ...saved.preferences,
      reminderDefaults: { ...defaultPreferences.reminderDefaults, ...saved.preferences.reminderDefaults },
    };
    week = weekOf(today, preferences.firstDay);
    lastQueuedWorkspace = JSON.stringify({ schedule, preferences });
    refreshActiveRange();
    storageError = '';
    workspaceReady = true;
  }

  function traySession() {
    // The current schedule is always reloaded from native storage.
    return { undoStack, redoStack, week, planning, clipboard, selected: [...selectedIds], settings,
      minute: settings ? settingsReturnMinute : grid.minuteAtViewportFraction(),
      left: settings ? settingsReturnLeft : grid.horizontalScroll() };
  }

  async function suspend(id: number, clockTicks: number) {
    cancelSubmenuHover();
    saveTimelineView();
    queueWorkspaceSave();
    let session: string | null = null;
    try {
      await pendingSave;
      // Keep the live editor when an operation or draft cannot be restored.
      if (workspaceReady && !storageError && !backupBusy && !modal && !draft &&
          !grid?.hasActiveGesture() && !document.querySelector('.note-anchor textarea')) {
        session = JSON.stringify(traySession());
      }
    } catch (error) {
      console.error(error);
    }
    await timetableSuspended(id, clockTicks, session);
  }

  async function restoreWorkspace() {
    try {
      const saved = await loadWorkspace();
      useWorkspace(saved);
      syncView(loadTimelineView(), loadActivityChoices(), true);
      if (saved.session) {
        const state: ReturnType<typeof traySession> = JSON.parse(saved.session);
        undoStack = state.undoStack;
        redoStack = state.redoStack;
        week = state.week;
        planning = state.planning;
        clipboard = state.clipboard;
        selectedIds = new Set(state.selected);
        settings = state.settings;
        settingsReturnLeft = state.left;
        settingsReturnMinute = state.minute;
        if (!settings) await grid.restoreViewport(state.minute, state.left);
      }
      return true;
    } catch (error) {
      console.error(error);
      storageError = typeof error === 'string' ? error : 'Could not open your saved timetable.';
      return false;
    }
  }

  async function toggleStartup(enabled: boolean) {
    startupPending = true;
    startupError = '';
    try { startupEnabled = await setStartupRegistration(enabled); }
    catch (error) { startupError = String(error); }
    finally { startupPending = false; }
  }

  function showPlanningPrompt(prompt: PlanningPrompt) {
    if (planningPrompt?.target === prompt.target && planningPrompt.can_snooze === prompt.can_snooze
      && (!prompt.open || planningPrompt.open)) return;
    planningPrompt = prompt;
    planningError = '';
    if (prompt.open && workspaceReady && !settings && !modal && !draft && !menu && !grid?.hasActiveGesture()) {
      openScheduledPlanning();
    }
  }

  function openScheduledPlanning() {
    if (!planningPrompt) return;
    navigate(planningPrompt.target);
    planning = true;
  }

  async function handlePlanningPrompt(snooze: boolean) {
    if (!planningPrompt) { planning = false; return; }
    try {
      await finishPlanningPrompt(planningPrompt.target, snooze);
      planningPrompt = undefined;
      planningError = '';
      planning = false;
    } catch (error) {
      planningError = String(error);
    }
  }

  $effect(() => {
    if (!nativeCaption) return;
    const theme = preferences.theme;
    const systemDark = window.matchMedia('(prefers-color-scheme: dark)');
    const syncCaption = () => {
      void setCaptionAppearance(shell, theme)?.catch(console.error);
    };
    syncCaption();
    if (theme === 'system') systemDark.addEventListener('change', syncCaption);
    return () => systemDark.removeEventListener('change', syncCaption);
  });

  const loadEmojiPicker = () => import('./components/EmojiPicker.svelte');

  onMount(() => {
    const idle = window.requestIdleCallback(() => { void loadEmojiPicker().catch(console.error); });
    return () => window.cancelIdleCallback(idle);
  });

  onMount(() => {
    if (adaptiveSuggestions) activityChoices = loadActivityChoices();
    updateClock();
    refreshActiveRange();
    let timer: number | undefined;
    let readyFrame: number | undefined;
    let clockTicks = 0;
    let presentationId = 0;
    const unlisten: (() => void)[] = [];
    let disposed = false;

    function startClock() {
      updateClock();
      timer ??= window.setInterval(() => {
        clockTicks++;
        updateClock();
      }, 30_000);
    }

    function stopVisualCallbacks() {
      window.clearInterval(timer);
      timer = undefined;
      if (readyFrame !== undefined) window.cancelAnimationFrame(readyFrame);
      readyFrame = undefined;
    }

    if (isDesktop) {
      const keepListener = (cleanup: () => void) => {
        if (disposed) cleanup(); else unlisten.push(cleanup);
      };
      const loaded = restoreWorkspace();
      void loaded.then(() => watchPlanningPrompt(showPlanningPrompt)).then(async cleanup => {
        keepListener(cleanup);
        const prompt = await pendingPlan();
        if (!disposed && prompt) showPlanningPrompt(prompt);
      }).catch(console.error);
      void getStartupRegistration().then(value => startupEnabled = value).catch(error => startupError = String(error));
      void listReminderSounds().then(value => importedSounds = value).catch(console.error);
      void loaded.then(() => watchPresentation(({ id, active, native_caption_height }) => {
        if (disposed || id < presentationId) return;
        nativeCaptionHeight = native_caption_height;
        if (id === presentationId) return;
        presentationId = id;
        stopVisualCallbacks();
        if (!active) {
          void suspend(id, clockTicks).catch(console.error);
          return;
        }

        startClock();
        void pendingPlan().then(prompt => {
          if (!disposed && prompt) showPlanningPrompt(prompt);
        }).catch(console.error);
        void tick().then(() => {
          if (disposed || id !== presentationId) return;
          // Give initial layout, scroll restoration and the current-time marker time to paint.
          readyFrame = requestAnimationFrame(() => {
            readyFrame = requestAnimationFrame(() => {
              readyFrame = undefined;
              const region = document.querySelector(settings ? '.settings-view' : '.calendar-scroll');
              if (!workspaceReady || !region?.getBoundingClientRect().height || document.hidden) return;
              if (!settings && (!region.querySelector('.day-target') || (weekBlocks.length && !region.querySelector('[data-block-id]')))) return;
              void timetableReady(id, clockTicks, settings).catch(console.error);
            });
          });
        });
      })).then(keepListener).catch(console.error);
    } else {
      startClock();
    }

    return () => {
      disposed = true;
      stopVisualCallbacks();
      for (const cleanup of unlisten) cleanup();
      window.clearTimeout(viewSaveTimer);
      cancelSubmenuHover();
      void audio?.close();
    };
  });

  function desktopContextMenu(event: MouseEvent) {
    if (!isDesktop || event.defaultPrevented) return;
    const target = event.target;
    if (!(target instanceof Element) || target.closest('textarea, input:not([type]), input:is([type="text"], [type="search"], [type="number"]), [contenteditable="true"]')) return;
    event.preventDefault();
    if (nativeCaption && target.closest('.app-bar') && !target.closest('button')) {
      void windowAction('systemMenu').catch(console.error);
    }
  }

  function activityName(id: string) {
    return activitiesById.get(id)?.name ?? 'Activity';
  }

  function id() { return isDesktop ? crypto.randomUUID() : `new-${++idCounter}`; }

  function updateActivityChoices(choice: ActivityChoice | undefined, undone = false) {
    if (!adaptiveSuggestions || !choice) return;
    activityChoices = undone ? activityChoices.filter(item => item !== choice)
      : [...activityChoices, choice].slice(-activityChoiceLimit);
    if (storeActivityChoices(activityChoices)) syncView(null, activityChoices);
  }

  function commit(nextSchedule: Schedule, label: string, scope: HistoryScope = 'timetable', activity?: Activity) {
    const activityChoice = adaptiveSuggestions && activity ? { name: nameKey(activity.name), at: Date.now() } : undefined;
    undoStack = [...undoStack.slice(-49), { schedule, label, scope, activityChoice }];
    redoStack = [];
    schedule = materializeHistory(nextSchedule, localNowMinute());
    updateActivityChoices(activityChoice);
    announcement = label;
  }

  function undo(scope?: HistoryScope) {
    const entry = undoStack.at(-1);
    if (!entry || (scope && entry.scope !== scope)) return;
    undoStack = undoStack.slice(0, -1);
    redoStack = [...redoStack, { ...entry, schedule }];
    schedule = materializeHistory(entry.schedule, localNowMinute());
    pruneSelection();
    updateActivityChoices(entry.activityChoice, true);
    announcement = `Undid: ${entry.label}`;
  }

  function redo(scope?: HistoryScope) {
    const entry = redoStack.at(-1);
    if (!entry || (scope && entry.scope !== scope)) return;
    redoStack = redoStack.slice(0, -1);
    undoStack = [...undoStack, { ...entry, schedule }];
    schedule = materializeHistory(entry.schedule, localNowMinute());
    pruneSelection();
    updateActivityChoices(entry.activityChoice);
    announcement = `Redid: ${entry.label}`;
  }

  function closePopup(restoreFocus = false) {
    const wasPlannedTime = !!plannedTimePoint;
    const trigger = menu?.trigger;
    cancelSubmenuHover();
    plannedTimePoint = undefined;
    menu = undefined;
    submenu = undefined;
    pickerPoint = undefined;
    draftRequest = undefined;
    draftActivity = undefined;
    if (restoreFocus) {
      if (wasPlannedTime) plannedTimeButton?.focus({ preventScroll: true });
      else if (trigger) trigger.focus({ preventScroll: true });
      else grid?.focusBlock(selectionFocus);
    }
  }

  function navigate(target: number) {
    grid?.cancelGesture();
    shift = copyHover = copyFocus = false;
    closePopup();
    if (!settings && rangeWeek !== currentWeek) refreshActiveRange();
    week = weekOf(target, preferences.firstDay);
    announcement = weekLabel(week);
    selectBlock(null);
    planning = false;
  }

  function refreshActiveRange() {
    rangeWeek = currentWeek;
    // Refresh at view boundaries so an edit cannot move the rows under the pointer.
    expandedHours = preferences.activeRange > 1 ? timetableActiveRange(resolve((currentWeek - 7) * DAY, (currentWeek + 7) * DAY), currentWeek) : undefined;
  }

  function queueTimelineSave() {
    if (settings) return;
    window.clearTimeout(viewSaveTimer);
    viewSaveTimer = window.setTimeout(saveTimelineView, 150);
  }

  function saveTimelineView() {
    window.clearTimeout(viewSaveTimer);
    if (!grid) return;
    const minute = Math.round(settings ? settingsReturnMinute : grid.minuteAtViewportFraction());
    const view = { zoom, minute, activeRange: preferences.activeRange };
    if (view.zoom === lastSavedView?.zoom && view.minute === lastSavedView.minute && view.activeRange === lastSavedView.activeRange) return;
    if (storeTimelineView(view)) {
      lastSavedView = view;
      syncView(view, null);
    }
  }

  async function setZoom(index: number, anchor = 0.5) {
    if (index === zoomIndex) return;
    const minute = grid.minuteAtViewportFraction(anchor);
    closePopup();
    zoomIndex = index;
    await tick();
    if (zoomIndex !== index) return;
    grid.scrollToMinute(minute, anchor);
    saveTimelineView();
  }

  function stepZoom(step: number, anchor: number) {
    if (settings || modal || draft) return;
    void setZoom(Math.max(0, Math.min(zoomLevels.length - 1, zoomIndex + step)), anchor);
  }

  async function returnToToday() {
    navigate(today);
    await tick();
    grid.cueNow();
    previousWeekButton?.focus({ preventScroll: true });
  }

  async function keyboardWeek(target: number, cue = false) {
    navigate(target);
    await tick();
    grid.focusBlock(null);
    if (cue) grid.cueNow();
  }

  function clamped(point: Point, width: number, height: number) {
    const x = Math.max(8, Math.min(point.x, window.innerWidth - width - 8));
    return { x, y: Math.max(8, Math.min(point.y, window.innerHeight - height - 8)) };
  }

  function openPicker(request: Interval | number, point: Point) {
    closePopup();
    selectBlock(null, typeof request === 'number' ? request : request.start);
    draftRequest = request;
    pickerPoint = clamped(point, pickerWidth, pickerHeight);
  }

  function activityForChoice(option: PickerOption): Activity {
    if (option.activity) return option.kind === 'restore' ? { ...option.activity, archived: false } : option.activity;
    return { id: id(), name: option.name, color: palette[savedActivities.length % palette.length] };
  }

  async function chooseActivity(option: PickerOption) {
    if (draftRequest === undefined) return;
    const interval = draftFor(draftRequest, option.activity);
    const selectedActivity = activityForChoice(option);
    const activity = typeof draftRequest === 'number' ? selectedActivity
      : { ...selectedActivity, lastDuration: interval.end - interval.start };
    const block = blockForActivity(id(), activity, interval);
    commit({ ...schedule, activities: [activity, ...schedule.activities.filter(item => item.id !== activity.id)], blocks: [...schedule.blocks, block] },
      `Scheduled ${activity.name}`, 'timetable', activity);
    closePopup();
    selectBlock(block);
    await tick();
    grid.focusBlock(block.id);
  }

  function selectBlock(block: Block | null, time?: number) {
    selectedIds = new Set(block ? [block.id] : []);
    pasteTarget = time ?? null;
  }

  function selectBlockGroup(ids: Set<string>) {
    closePopup();
    selectedIds = ids;
    pasteTarget = null;
    announcement = ids.size ? `Selected ${ids.size} ${ids.size === 1 ? 'block' : 'blocks'}` : 'Selection cleared';
  }

  function pruneSelection() {
    if (!selectedIds.size) return;
    selectedIds = new Set(selection.map(block => block.id));
  }

  // Edit a generated and a saved occurrence through the same single-block helpers.
  function editOccurrence(block: Block, update: (single: Schedule) => Schedule) {
    const single = { ...schedule, blocks: [block] };
    const next = update(single);
    if (next === single) return schedule;
    if (single.blocks === next.blocks) return { ...schedule, activities: next.activities };
    return replaceOccurrences({ ...schedule, activities: next.activities }, [block], next.blocks);
  }

  function moveBlock(block: Block, range: Interval) {
    const updated = editOccurrence(block, single => editBlockTime(single, block, range));
    if (updated !== schedule) commit(updated, 'Updated ' + activityName(block.activityId));
  }

  function openTransfer(anchor: Block) {
    transferSources = [anchor, ...selection.filter(item => item.id !== anchor.id)];
    modal = 'transfer';
  }

  function transfer({ mode, sources, blocks }: TransferPlan) {
    const copies = mode === 'copy';
    const result = copies ? blocks.map(item => independentBlock(item, id())) : blocks;
    // A push can also move generated neighbors. Their original identities travel with them.
    const next = copies ? { ...schedule, blocks: [...schedule.blocks, ...result] }
      : replaceOccurrences(schedule, sources, result);
    commit(next, (copies ? 'Copied ' : 'Moved ') + result.length + (result.length === 1 ? ' block' : ' blocks'));
    if (modal === 'transfer') navigate(Math.floor(result[0].start / DAY));
    selectedIds = new Set(result.slice(0, sources.length).map(item => item.id));
    pasteTarget = null;
    if (modal === 'transfer') void closeDialog();
  }

  function deleteBlocks(blocks: Block[]) {
    if (!blocks.length) return;
    commit(replaceOccurrences(schedule, blocks, []), 'Deleted ' + (blocks.length === 1 ? activityName(blocks[0].activityId) : blocks.length + ' blocks'));
    selectBlock(null);
    grid.focusBlock(null);
  }

  function copyBlock(block: Block) {
    clipboard = block;
    announcement = `Copied ${activityName(block.activityId)}`;
  }

  async function pasteBlock(time: number) {
    if (!clipboard) return;
    const block = { ...independentBlock(clipboard, id()), start: time, end: time + clipboard.end - clipboard.start };
    commit({ ...schedule, blocks: [...schedule.blocks, block] }, `Pasted ${activityName(block.activityId)}`);
    selectBlock(block);
    await tick();
    grid.focusBlock(block.id);
  }

  async function openMenu(point: Point, actions: MenuAction[], { trigger, compact = false, block }: { trigger?: HTMLButtonElement; compact?: boolean; block?: Block } = {}) {
    closePopup();
    const width = compact ? (actions.length === 1 ? 136 : 172) : (trigger ? 234 : 248);
    const height = compact ? actions.length * 28 + 10 : actions.length * 35 + 20 + (block ? 145 : 0);
    menu = { point: clamped(point, width, height), width, actions, trigger, compact, block };
    menuIndex = 0;
    await tick();
    focusMenu();
  }

  function focusMenu() {
    const panel = submenu?.active ? submenuElement : menuElement;
    panel?.querySelector<HTMLButtonElement>(`[data-menu-index="${menuIndex}"]`)?.focus();
  }

  function cancelSubmenuHover() {
    window.clearTimeout(submenuHoverTimer);
  }

  function hoverSubmenu(trigger: HTMLButtonElement, parentIndex: number, actions: MenuCommand[]) {
    cancelSubmenuHover();
    if (submenu) return;
    submenuHoverTimer = window.setTimeout(() => void openSubmenu(trigger, parentIndex, actions, false), submenuHoverDelay);
  }

  function leaveSubmenu(event: PointerEvent) {
    if (event.pointerType === 'touch') return;
    cancelSubmenuHover();
    if (!submenu) return;
    const next = event.relatedTarget;
    if (next instanceof Node && (submenu.trigger.contains(next) || submenuElement?.contains(next))) return;
    // Give the pointer time to reach the submenu on a diagonal.
    submenuHoverTimer = window.setTimeout(closeSubmenu, submenuHoverDelay);
  }

  async function openSubmenu(trigger: HTMLButtonElement, parentIndex: number, actions: MenuCommand[], activate = true) {
    cancelSubmenuHover();
    if (!menuElement) return;
    if (!submenu) {
      const parent = menuElement.getBoundingClientRect();
      const height = actions.length * 35 + 16;
      const right = parent.right - submenuOverlap;
      const left = parent.left - submenuWidth + submenuOverlap;
      const below = parent.bottom - submenuOverlap;
      let x = parent.left;
      let y = trigger.getBoundingClientRect().top - 7;
      if (right + submenuWidth <= window.innerWidth - 8) x = right;
      else if (left >= 8) x = left;
      else y = below + height <= window.innerHeight - 8 ? below : parent.top - height + submenuOverlap;
      submenu = { point: clamped({ x, y }, submenuWidth, height), actions, trigger, parentIndex, active: false };
    }
    if (!activate) return;
    if (submenu.active) { closeSubmenu(); return; }
    submenu = { ...submenu, active: true };
    menuIndex = 0;
    await tick();
    if (submenu?.trigger === trigger) focusMenu();
  }

  function closeSubmenu() {
    cancelSubmenuHover();
    if (!submenu) return;
    const { parentIndex, trigger, active } = submenu;
    submenu = undefined;
    if (!active) return;
    menuIndex = parentIndex;
    trigger.focus({ preventScroll: true });
  }

  function runMenuAction(action: MenuCommand) {
    if (action.disabled) return;
    closePopup(true);
    action.run();
  }

  function openEditMenu(event: MouseEvent) {
    const trigger = event.currentTarget as HTMLButtonElement;
    if (menu?.trigger === trigger) { closePopup(true); return; }
    const bounds = trigger.getBoundingClientRect();
    void openMenu({ x: bounds.left, y: bounds.bottom + 4 }, [
      { label: 'Undo', shortcut: bindings.undo[0], run: undo, disabled: !undoStack.length },
      { label: 'Redo', shortcut: bindings.redo[0], run: redo, disabled: !redoStack.length },
      { label: planning ? 'Exit planning mode' : 'Planning mode', run: () => planning = !planning },
      { label: 'Analyze', shortcut: bindings.analyze[0], run: () => modal = 'analyze' },
    ], { trigger });
  }

  function blockMenu(block: Block | null, time: number, point: Point) {
    if (block && selectedIds.size > 1 && selectedIds.has(block.id)) {
      const group = selection;
      void openMenu(point, [
        { label: 'Move or copy…', key: 'transfer', shortcut: bindings.transfer[0], run: () => openTransfer(block) },
        { label: 'Delete selected blocks (' + group.length + ')', shortcut: bindings.remove[0], run: () => deleteBlocks(group), danger: true },
      ]);
      return;
    }
    selectBlock(block, block ? undefined : time);
    void openMenu(point, block ? blockActions(block) : [
      { label: 'Add activity here', run: () => openPicker(time, point) },
      ...(clipboard ? [{ label: 'Paste block here', shortcut: bindings.paste[0], run: () => void pasteBlock(time) }] : []),
    ], { compact: !block, block: block ?? undefined });
  }

  function openLink(url: string) {
    closePopup(true);
    void openExternalLink(url).catch(() => announcement = 'Could not open link.');
  }

  function saveNote(block: Block, value: string) {
    if ((block.note ?? '') !== value) {
      commit(replaceOccurrences(schedule, [block], [{ ...block, note: value || undefined }]), value ? 'Saved note' : 'Removed note');
    }
  }

  function openReactions(block: Block, point: Point) {
    selectBlock(block);
    closePopup();
    const width = 276;
    const height = 220;
    const y = point.y + 5 + height <= window.innerHeight - 8 ? point.y + 5 : point.y - height - 32;
    menu = { picker: true, block, point: clamped({ x: point.x - width, y }, width, height), width, compact: false, actions: [] };
  }

  function chooseReaction(block: Block, emoji: string) {
    commit(react(schedule, block, emoji), block.reaction === emoji ? 'Removed reaction' : 'Updated reaction');
    closePopup(true);
  }

  function openRepeat(block: Block, suggestion = false, days?: number) {
    suggestionDays = days;
    editBlock = block;
    analyzed = suggestion;
    modal = 'repeat';
  }

  function endSeries(seriesId: string) {
    commit(breakRepeat(schedule, seriesId, localNowMinute()), 'Ended repeat');
    pruneSelection();
    void closeDialog();
  }

  function blockActions(block: Block): MenuAction[] {
    const link = firstLink(block.description);
    const handlers: Record<OptionalBlockAction, () => void> = {
      time: () => openBlockEditor('time', block),
      color: () => openBlockEditor('color', block),
      notifications: () => openBlockEditor('notifications', block),
      duplicate: () => duplicate([block]),
    };
    const visible: MenuCommand[] = [];
    const hidden: MenuCommand[] = [];
    for (const { id, label } of optionalBlockActions) {
      const group = preferences.hiddenBlockActions.includes(id) ? hidden : visible;
      group.push({ key: id, label, run: handlers[id] });
    }
    if (link) visible.push({ label: 'Open first link', key: 'link', run: () => openLink(link) });
    visible.push(
      { label: block.seriesId ? 'Edit repeat…' : 'Repeat…', key: 'repeat', run: () => openRepeat(block) },
    );
    return [
      { label: 'Edit block', key: 'details', run: () => openBlockEditor('details', block) },
      ...visible,
      { label: 'Move or copy…', key: 'transfer', run: () => openTransfer(block) },
      { label: 'Delete block', shortcut: bindings.remove[0], run: () => deleteBlocks([block]), danger: true },
      ...(hidden.length ? [{ label: 'More actions', items: hidden }] : []),
    ];
  }

  async function openPlannedTime() {
    if (plannedTimePoint) { closePopup(true); return; }
    closePopup();
    const bounds = plannedTimeButton!.getBoundingClientRect();
    plannedTimePoint = clamped({ x: bounds.right - plannedPopoverWidth, y: bounds.bottom + 4 }, plannedPopoverWidth, 80);
    await tick();
    document.querySelector<HTMLElement>('.planned-time-popover')?.focus({ preventScroll: true });
  }

  function duration(minutes: number) {
    return `${Math.floor(minutes / 60)}:${String(minutes % 60).padStart(2, '0')}`;
  }

  function durationLabel(minutes: number) {
    const hours = Math.floor(minutes / 60);
    const remainder = minutes % 60;
    if (!hours) return `${remainder} min`;
    return remainder ? `${hours}h ${remainder} min` : `${hours}h`;
  }

  function openBlockEditor(kind: BlockEditor, block: Block, description = false) {
    closePopup();
    selectBlock(block);
    editBlock = block;
    formStart = timeLabel(block.start, preferences.clock);
    formEnd = timeLabel(block.end, preferences.clock);
    formActivity = activitiesById.get(block.activityId);
    activityChoicePending = false;
    formColor = block.color;
    colorInvalid = false;
    formDescription = block.description ?? '';
    descriptionWasEdited = false;
    formAlerts = { ...(block.alerts ?? defaultAlerts) };
    formError = '';
    remember = kind !== 'details';
    applyWeek = false;
    modal = kind;
    if (description) void tick().then(() => document.querySelector<HTMLTextAreaElement>('#block-description')?.focus());
  }

  function changeBlockActivity(option: PickerOption) {
    if (!editBlock) return;
    const activity = activityForChoice(option);
    formActivity = activity;
    if (!descriptionWasEdited) formDescription = editBlockDetails(editBlock, activity).description ?? '';
  }

  function saveEditor(event: SubmitEvent) {
    event.preventDefault();
    if ((modal === 'activity' || modal === 'color') && colorInvalid) {
      formError = 'Enter a 3- or 6-digit hex color.';
      return;
    }
    if (modal === 'activity') saveActivity();
    else saveBlock();
  }

  function clearFormError() {
    formError = '';
  }

  function saveBlock() {
    const block = editBlock;
    if (!block) return;
    if (modal === 'time') {
      if (!timePreview) {
        const example = preferences.clock === '12' ? '8:35 AM' : '08:35';
        formError = clockMinutes(formStart) === null || clockMinutes(formEnd) === null
          ? `Enter a time like ${example}.` : 'Enter two different times.';
        return;
      }
      const updated = editOccurrence(block, single => editBlockTime(single, block, timePreview!, remember && canRememberBlockDefaults ? 'default' : 'block'));
      if (updated !== schedule) commit(updated, `Updated ${activityName(block.activityId)}`);
    } else if (modal === 'details') {
      const activity = formActivity;
      if (!activity || activityChoicePending) return;
      const description = descriptionWasEdited ? formDescription.trim() : undefined;
      const updated = editOccurrence(block, single => saveBlockDetails(single, block, activity, description, remember));
      const changedActivity = activity.id !== block.activityId || !schedule.activities.includes(activity);
      if (updated !== schedule) commit(updated, 'Updated block details', 'timetable', changedActivity ? activity : undefined);
    } else if (modal === 'color' && (formColor !== block.color || applyWeek || (remember && formColor !== editBlockActivity?.color))) {
      saveBlockPreference(block, () => ({ color: formColor }), 'Updated block color');
    } else if (modal === 'notifications') {
      const startingAlerts = block.alerts ?? defaultAlerts;
      const changes = Object.fromEntries(Object.entries(formAlerts).filter(([key, value]) => startingAlerts[key as keyof Alerts] !== value));
      if (Object.keys(changes).length) saveBlockPreference(block, item => ({ alerts: { ...(item.alerts ?? defaultAlerts), ...changes } }), 'Updated block notifications');
    }
    closeDialog();
  }

  function saveBlockPreference(block: Block, patch: (item: Block | Activity) => Partial<Pick<Block, 'color' | 'alerts'>>, label: string) {
    const targets = weekBlocks.filter(item => inScope(item, block));
    const activities = remember ? schedule.activities.map(item =>
      item.id === block.activityId && !item.removedFromLibrary ? { ...item, ...patch(item) } : item) : schedule.activities;
    commit(replaceOccurrences({ ...schedule, activities }, targets, targets.map(item => ({ ...item, ...patch(item) }))), label);
  }

  function openActivity(activity?: Activity) {
    editActivity = activity;
    formName = activity?.name ?? '';
    formDuration = activity?.defaultDuration;
    formDescription = activity?.description ?? '';
    formColor = activity?.color ?? palette[schedule.activities.length % palette.length];
    colorInvalid = false;
    formAlerts = { ...(activity?.alerts ?? defaultAlerts) };
    formError = '';
    modal = 'activity';
  }

  function saveActivity() {
    const name = formName.trim();
    const key = nameKey(name);
    if (!key || savedActivities.some(activity => activity.id !== editActivity?.id && nameKey(activity.name) === key)) {
      formError = name ? 'An activity already uses this name. Check archived activities too.' : 'Enter an activity name.';
      return;
    }
    const defaultDuration = formDuration ?? undefined;
    if (defaultDuration !== undefined && (!Number.isInteger(defaultDuration) || defaultDuration < 1 || defaultDuration > DAY)) {
      formError = 'Enter a duration from 1 to 1440 minutes, or leave it blank.';
      return;
    }
    const record = {
      ...editActivity, id: editActivity?.id ?? id(), name, color: formColor,
      description: formDescription.trim(), alerts: { ...formAlerts }, defaultDuration,
    };
    const activities = editActivity ? schedule.activities.map(activity => activity.id === record.id ? record : activity) : [...schedule.activities, record];
    commit({ ...schedule, activities }, editActivity ? `Updated ${name}` : `Created ${name}`, 'saved-activities');
    closeDialog();
  }

  function archive(activity: Activity) {
    const activities = schedule.activities.map(item => item.id === activity.id ? { ...item, archived: !item.archived } : item);
    commit({ ...schedule, activities }, `${activity.archived ? 'Restored' : 'Archived'} ${activity.name}`, 'saved-activities');
  }

  function requestActivityDeletion(activity: Activity, trigger: HTMLButtonElement) {
    editActivity = activity;
    dialogTrigger = trigger;
    modal = 'delete-activity';
  }

  function deleteActivity() {
    const activity = editActivity;
    if (!activity) return;
    if (clipboard?.activityId === activity.id && !referencedActivities.has(activity.id)) clipboard = undefined;
    commit(removeSavedActivity(schedule, activity.id), `Removed ${activity.name} from saved activities`, 'saved-activities');
    void closeDialog();
  }

  async function duplicate(items: Block[]) {
    if (!items.length) return;
    const additions = items.map(item => independentBlock(item, id()));
    commit({ ...schedule, blocks: [...schedule.blocks, ...additions] }, 'Duplicated ' + items.length + (items.length === 1 ? ' block' : ' blocks'));
    selectedIds = new Set(additions.map(item => item.id));
    pasteTarget = null;
    await tick();
    grid.focusBlock(selectionFocus);
  }

  function confirmCopy(activities?: string[], days?: number[]) {
    shift = false;
    const { additions, skipped } = previousWeek(activities, days);
    const message = 'Copied ' + additions.length + (additions.length === 1 ? ' block' : ' blocks') + (skipped ? ' · ' + skipped + ' duplicates skipped' : '');
    if (additions.length) {
      const blocks = schedule.blocks.concat(additions.map(item => ({ ...item, id: id() })));
      commit({ ...schedule, blocks }, message);
    } else announcement = message;
    if (modal === 'copy') void closeDialog();
  }

  function showExtra(kind: 'shortcuts' | 'import' | 'export', trigger: HTMLButtonElement) {
    dialogTrigger = trigger;
    if (kind !== 'shortcuts') backupNotice = backupError = '';
    modal = kind;
  }

  function completeRange(message: string, next?: Schedule) {
    if (next) commit(next, message, 'saved-activities');
    backupNotice = message;
    void closeDialog();
  }

  async function closeDialog() {
    if (resettingPreferences || backupBusy === 'restore') return;
    if (modal === 'restore-backup') {
      backupPreview = undefined;
      void cancelRestore().catch(console.error);
    }
    const trigger = dialogTrigger;
    dialogTrigger = undefined;
    modal = undefined;
    transferPreview = null;
    copyPreview = [];
    formError = '';
    await tick();
    if (!settings) grid?.focusBlock(selectionFocus);
    else if (trigger?.isConnected) trigger.focus({ preventScroll: true });
    else if (trigger) document.getElementById('add-activity')?.focus({ preventScroll: true });
  }

  async function saveBackupFile() {
    backupNotice = backupError = '';
    backupBusy = 'export';
    try {
      queueWorkspaceSave();
      await pendingSave;
      if (await exportBackup()) backupNotice = 'Backup exported.';
    } catch (error) {
      backupError = `Could not export the backup. ${String(error)}`;
    } finally {
      backupBusy = undefined;
    }
  }

  async function chooseBackupFile(trigger: HTMLButtonElement) {
    backupNotice = backupError = '';
    backupBusy = 'choose';
    try {
      const selected = await previewBackup();
      if (!selected) return;
      backupPreview = selected;
      formError = '';
      dialogTrigger = trigger;
      modal = 'restore-backup';
    } catch (error) {
      backupError = `Could not open the backup. ${String(error)}`;
    } finally {
      backupBusy = undefined;
    }
  }

  async function replaceFromBackup() {
    queueWorkspaceSave();
    backupBusy = 'restore';
    formError = '';
    try {
      await pendingSave;
      const restored = await restoreBackup();
      useWorkspace(restored.workspace);
      importedSounds = restored.sounds;
      undoStack = [];
      redoStack = [];
      clipboard = undefined;
      selectBlock(null);
      planning = false;
      planningPrompt = undefined;
      planningError = '';
      activityChoices = [];
      if (adaptiveSuggestions && storeActivityChoices(activityChoices)) syncView(null, activityChoices);
      saveTimelineView();
      backupNotice = restored.recoveryFile
        ? `Backup restored. Recovery copy saved in Backups → Recovery as ${restored.recoveryFile}.`
        : 'Backup restored. The original database is preserved in the data folder.';
    } catch (error) {
      formError = `Could not restore the backup. ${String(error)}`;
      return;
    } finally {
      backupBusy = undefined;
    }
    await closeDialog();
  }

  function requestPreferencesReset(trigger: HTMLButtonElement) {
    dialogTrigger = trigger;
    formError = '';
    modal = 'reset-preferences';
  }

  async function resetPreferences() {
    const previous = $state.snapshot(preferences);
    resettingPreferences = true;
    formError = '';
    preferences = structuredClone(defaultPreferences);
    try {
      if (isDesktop) {
        queueWorkspaceSave();
        await pendingSave;
      }
    } catch {
      preferences = previous;
      formError = 'Could not save the default preferences. Try again.';
      return;
    } finally {
      resettingPreferences = false;
    }
    saveTimelineView();
    await closeDialog();
    announcement = 'Preferences reset.';
  }

  function openSettings() {
    settingsReturnMinute = grid.minuteAtViewportFraction();
    settingsReturnLeft = grid.horizontalScroll();
    saveTimelineView();
    closePopup();
    settings = true;
  }

  async function leaveSettings() {
    refreshActiveRange();
    settings = false;
    const aligned = weekOf(week + 3, preferences.firstDay);
    if (aligned !== week) navigate(aligned);
    await grid.restoreViewport(settingsReturnMinute, settingsReturnLeft);
    saveTimelineView();
    settingsButton.focus({ preventScroll: true });
  }

  async function importSound(file: File) {
    const sizeLimit = 5 * 1024 * 1024;
    if (file.size < 12 || file.size > sizeLimit) throw new Error('Choose a WAV file under 5 MB.');
    const bytes = await file.arrayBuffer();
    const header = new DataView(bytes);
    if (header.getUint32(0) !== 0x52494646 || header.getUint32(8) !== 0x57415645) {
      throw new Error('Choose a WAV file.');
    }
    const name = file.name.replace(/\.wav$/i, '') || 'Imported sound';
    if (isDesktop) {
      try {
        const soundId = await saveReminderSound(name, bytes);
        importedSounds = [...importedSounds, { id: soundId, name }];
        return name;
      } catch (error) { throw new Error(String(error)); }
    }
    let buffer: AudioBuffer;
    try {
      audio ??= new AudioContext();
      buffer = await audio.decodeAudioData(bytes);
    } catch {
      throw new Error('This WAV file could not be read.');
    }
    if (buffer.duration > 10) throw new Error('Choose a sound that is 10 seconds or shorter.');
    importedSounds = [...importedSounds, { id: `custom:${importedSounds.length + 1}`, name, buffer }];
    return name;
  }

  async function previewSound(sound: ReminderSound) {
    if (sound === 'silent') return;
    try {
      if (isDesktop) {
        await previewReminderSound(sound, preferences.reminderVolume);
        return;
      }
      const imported = importedSounds.find(item => item.id === sound);
      if (!imported?.buffer) return;
      audio ??= new AudioContext();
      await audio.resume();
      audioPreview?.disconnect();
      const output = audio.createGain();
      audioPreview = output;
      output.connect(audio.destination);
      const player = audio.createBufferSource();
      player.buffer = imported.buffer;
      output.gain.value = preferences.reminderVolume / 100;
      player.connect(output);
      player.onended = () => {
        if (audioPreview !== output) return;
        output.disconnect();
        audioPreview = undefined;
      };
      player.start();
    } catch {
      announcement = 'Sound preview is unavailable.';
    }
  }

  function keyboard(event: KeyboardEvent) {
    if (event.defaultPrevented || event.isComposing) return;
    if (modal) {
      if (event.ctrlKey && event.key === 'Enter') {
        const form = document.querySelector<HTMLFormElement>('dialog[open] form');
        if (form && !form.querySelector('button[type="submit"]:disabled')) {
          event.preventDefault();
          form.requestSubmit();
        }
      }
      return;
    }
    if (grid?.hasActiveGesture()) return;
    if (event.key === 'Shift') shift = true;
    if (event.key === 'Escape') {
      if (CSS.supports('selector(select:open)') && document.querySelector('select:open')) return;
      if (showingGhosts) shift = copyHover = false;
      else if (settings) void leaveSettings();
      else if (submenu) closeSubmenu();
      else if (menu || draft || plannedTimePoint) closePopup(true);
      else {
        grid?.cancelGesture();
        if (selectedIds.size) {
          selectBlock(null);
          announcement = 'Selection cleared';
        }
      }
      return;
    }
    if (menu) {
      if (menu.picker) return;
      if ((event.target as HTMLElement)?.closest('input, select, textarea, [contenteditable]')) return;
      if (!event.ctrlKey && !event.metaKey && !event.altKey && event.key.length === 1) {
        const key = event.key.toUpperCase();
        const item = menu.actions.flatMap(action => 'items' in action ? action.items : [action])
          .find(action => action.key && access[action.key][0] === key);
        if (item) { event.preventDefault(); runMenuAction(item); return; }
        if (key === access.reactions[0] && menu.block) {
          event.preventDefault();
          closeSubmenu();
          reactions?.focus();
          return;
        }
      }
      const actions = submenu?.active ? submenu.actions : menu.actions;
      if (!actions.length) return;
      const action = actions[menuIndex];
      if (event.key === 'ArrowUp' || event.key === 'ArrowDown') {
        event.preventDefault();
        const offset = event.key === 'ArrowDown' ? 1 : -1;
        menuIndex = (menuIndex + offset + actions.length) % actions.length;
        focusMenu();
      } else if (event.key === 'ArrowRight' && action && 'items' in action && event.target instanceof HTMLButtonElement) {
        event.preventDefault();
        void openSubmenu(event.target, menuIndex, action.items);
      } else if (event.key === 'ArrowLeft' && submenu) {
        event.preventDefault();
        closeSubmenu();
      }
      return;
    }
    if (draft || (event.target as HTMLElement | null)?.closest('input, select, textarea, [contenteditable]')) return;
    const command = commandFor(event);
    if (command === 'undo' || command === 'redo' || command === 'redoAlt') {
      event.preventDefault();
      const scope = settings ? 'saved-activities' : undefined;
      if (command === 'undo') undo(scope); else redo(scope);
      return;
    }
    if (settings || plannedTimePoint || !workspaceReady) return;
    const block = selection.length === 1 ? selection[0] : undefined;
    switch (command) {
      case 'previousWeek':
      case 'previous': void keyboardWeek(week - 7); break;
      case 'nextWeek':
      case 'next': void keyboardWeek(week + 7); break;
      case 'currentWeek':
      case 'today': void keyboardWeek(today, true); break;
      case 'settings': openSettings(); break;
      case 'analyze': modal = 'analyze'; break;
      case 'shortcuts': modal = 'shortcuts'; break;
      case 'planned': void openPlannedTime(); break;
      case 'remove': deleteBlocks(selection); break;
      case 'copy': if (block) copyBlock(block); break;
      case 'paste': if (pasteTarget !== null && clipboard) void pasteBlock(pasteTarget); break;
      case 'duplicate': void duplicate(selection); break;
      case 'transfer': if (selection.length) openTransfer(selection.find(item => item.id === selectionFocus) ?? selection[0]); break;
      case 'time': if (block) openBlockEditor('time', block); break;
      default: return;
    }
    event.preventDefault();
  }
</script>

<svelte:window oncontextmenu={desktopContextMenu} onkeydown={(event) => {
  if (isDesktop && commandFor(event) === 'quit') {
    event.preventDefault();
    saveTimelineView();
    void windowAction('quit').catch(console.error);
  } else keyboard(event);
}} onkeyup={event => { if (event.key === 'Shift') shift = false; }} onresize={() => closePopup()} onpagehide={saveTimelineView} onblur={() => { shift = false; if (menu) closePopup(); }} onpointerdown={(event) => {
  if ((menu || draft || plannedTimePoint) && !(event.target as HTMLElement).closest('[data-popup], [data-popup-trigger]')) closePopup();
}} />

{#snippet menuItems(actions: MenuAction[], active: boolean)}
  {#each actions as action, index (action.label)}
    {@const tabIndex = active && menuIndex === index ? 0 : -1}
    {#if 'items' in action}
      <button type="button" role="menuitem" class="more-menu-trigger" aria-haspopup="menu" aria-expanded={!!submenu}
        aria-controls={submenu ? submenuId : undefined} tabindex={tabIndex} data-menu-index={index}
        onpointerenter={(event) => { if (event.pointerType !== 'touch') hoverSubmenu(event.currentTarget, index, action.items); }}
        onpointerleave={leaveSubmenu}
        onclick={(event) => openSubmenu(event.currentTarget, index, action.items)}>
        {action.label}<span aria-hidden="true">›</span>
      </button>
    {:else}
      <button type="button" role="menuitem" aria-disabled={action.disabled || undefined} tabindex={tabIndex} data-menu-index={index}
        class:danger={action.danger} onclick={() => runMenuAction(action)}>
        {action.label}{#if action.key}<kbd>{access[action.key][0]}</kbd>{:else if action.shortcut}<kbd>{action.shortcut}</kbd>{/if}
      </button>
    {/if}
  {/each}
{/snippet}

<div class="app-shell" data-theme={preferences.theme} bind:this={shell}>
  <header class="app-bar" class:settings-open={settings} class:native-caption={nativeCaption} aria-label="Timetable controls"
    style:--native-caption-height={nativeCaptionHeight === null ? undefined : `${nativeCaptionHeight}px`}
    data-tauri-drag-region={nativeCaption ? '' : undefined}>
    {#if !settings}
      <div class="toolbar-group toolbar-left" role="group" aria-label="Calendar menu">
        <button type="button" class="menu-bar-button" aria-label="Previous week" title="Previous week" bind:this={previousWeekButton} onclick={() => navigate(week - 7)}><span class="week-chevron" aria-hidden="true"></span></button>
        <button type="button" class="menu-bar-button" aria-label="Next week" title="Next week" onclick={() => navigate(week + 7)}><span class="week-chevron week-chevron-next" aria-hidden="true"></span></button>
        <div class="return-slot">
          {#if week !== currentWeek}
            <button type="button" class="menu-bar-button return-week" aria-label="Return to today" title="Return to today" onclick={returnToToday}>↩</button>
          {/if}
        </div>
        <button type="button" class="menu-bar-button" aria-haspopup="menu" aria-expanded={!!menu?.trigger} data-popup-trigger onclick={openEditMenu}>Edit</button>
        <button type="button" class="menu-bar-button" title="Keyboard shortcuts" onclick={() => { closePopup(); modal = 'shortcuts'; }}>Help</button>
      </div>
    {/if}
    <div class="toolbar-group toolbar-right" role="group" aria-label="Timetable options">
      <button type="button" class="menu-bar-button" aria-label="Planned time" title="Planned time" aria-haspopup="dialog" aria-expanded={!!plannedTimePoint} disabled={settings} data-popup-trigger bind:this={plannedTimeButton} onclick={openPlannedTime}><span class="stats-glyph" aria-hidden="true"><i></i><i></i><i></i></span></button>
      <button type="button" class="menu-bar-button settings-button" aria-label="Settings" title="Settings" aria-pressed={settings} bind:this={settingsButton} onclick={() => settings ? leaveSettings() : openSettings()}>⚙</button>
    </div>
  </header>

  <main class="workspace" aria-label="Timetable" hidden={settings}>
    {#if storageError}
      <div class="planning-toolbar" role="alert">
        <span>{storageError}</span>
        <button class="button" type="button" onclick={() => {
          if (workspaceReady) { lastQueuedWorkspace = ''; saveRetry++; }
          else void restoreWorkspace();
        }}>Retry</button>
      </div>
    {/if}
    {#if planningPrompt && !planning}
      <div class="planning-toolbar" role="group" aria-label="Weekly planning reminder" inert={!!(modal || draft)}>
        <span>Plan {weekLabel(planningPrompt.target)}</span>
        <button class="button" type="button" onclick={openScheduledPlanning}>Open week</button>
        {#if planningPrompt.can_snooze}
          <button class="button" type="button" onclick={() => handlePlanningPrompt(true)}>Remind in 1 hour</button>
        {/if}
        <button class="button" type="button" onclick={() => handlePlanningPrompt(false)}>Dismiss</button>
      </div>
    {/if}
    {#if planning}
      <div class="planning-toolbar" role="group" aria-label="Planning mode">
        <span>{planningPrompt?.target === week ? `Plan ${weekLabel(week)}` : 'Planning mode'}</span>
        <button class="button" type="button"
          onpointerenter={event => { copyHover = true; shift = event.shiftKey; }} onpointerleave={() => copyHover = false}
          onfocus={() => copyFocus = true} onblur={() => copyFocus = false}
          onkeydown={event => { if (event.key === 'Enter' && event.shiftKey) { event.preventDefault(); confirmCopy(); } }}
          onclick={event => { if (event.shiftKey) confirmCopy(); else modal = 'copy'; }}>Copy previous week</button>
        {#if planningPrompt?.target === week && planningPrompt.can_snooze}
          <button class="button" type="button" onclick={() => handlePlanningPrompt(true)}>Remind in 1 hour</button>
        {/if}
        <button class="button" type="button" onclick={() => {
          if (planningPrompt?.target === week) void handlePlanningPrompt(false); else planning = false;
        }}>Done</button>
      </div>
    {/if}
    {#if planningError}<p class="field-error" role="alert">{planningError}</p>{/if}

    <div class="grid-frame" inert={!workspaceReady}>
      <WeekGrid bind:this={grid} week={shownWeek} onReaction={openReactions} {today} {now} weekBlocks={displayBlocks} {activitiesById}
        {ghosts} {resolve} descriptionDisplay={preferences.descriptionDisplay} wiggle={preferences.wiggle}
        onTransfer={transfer} onTurnWeek={target => week = target} onLink={openLink} onNote={saveNote}
        {selectedIds} {draft} {pasteTarget} {zoom} {expandedHours} activeRangeRatio={preferences.activeRange}
        initialMinute={initialView.minute} onScroll={queueTimelineSave}
        onZoom={stepZoom} onFit={() => setZoom(0)}
        snap={preferences.snap} clock={preferences.clock}
        hoverEnabled={!settings && !modal && !menu && !draft && !plannedTimePoint} showTimes={preferences.blockTimes}
        onSelect={selectBlock} onSelectGroup={selectBlockGroup} onDraft={openPicker} onMove={moveBlock}
        onEdit={(block, field) => openBlockEditor(field === 'time' ? 'time' : 'details', block, field === 'description')} onMenu={blockMenu} />
    </div>
  </main>

  {#if settings}
    <Settings {showExtra} bind:preferences activities={savedActivities} {activityScores} {referencedActivities} {sounds} edit={openActivity}
      canUndo={undoStack.at(-1)?.scope === 'saved-activities'} canRedo={redoStack.at(-1)?.scope === 'saved-activities'}
      undo={() => undo('saved-activities')} redo={() => redo('saved-activities')}
      {archive} requestDelete={requestActivityDeletion} {importSound} preview={previewSound} back={leaveSettings}
      desktop={isDesktop} {startupEnabled} {startupPending} {startupError} {toggleStartup}
      canReset={workspaceReady} requestReset={requestPreferencesReset} {backupBusy} {backupNotice} {backupError}
      exportBackup={saveBackupFile} chooseBackup={chooseBackupFile} />
  {/if}

  {#if draft && pickerPoint}
    {@const startDay = Math.floor(draft.start / DAY)}
    {@const endDay = Math.floor(draft.end / DAY)}
    {@const dateOptions = { weekday: 'short', month: 'short', day: 'numeric' } as const}
    {@const startDate = dateLabel(startDay, dateOptions)}
    {@const caption = draft.end <= (startDay + 1) * DAY
      ? `${startDate} · ${intervalLabel(draft.start - startDay * DAY, draft.end - startDay * DAY, preferences.clock)}`
      : `${startDate} · ${timeLabel(draft.start, preferences.clock)} – ${dateLabel(endDay, dateOptions)} · ${timeLabel(draft.end, preferences.clock)}`}
    <TaskPicker activities={schedule.activities} {activityScores} {caption}
      x={pickerPoint.x} y={pickerPoint.y} onHighlight={typeof draftRequest === 'number' ? (activity) => draftActivity = activity : undefined}
      choose={chooseActivity} cancel={() => closePopup(true)} />
  {/if}

  {#if menu?.picker && menu.block}
    {@const block = menu.block}
    <div class="popover" role="dialog" aria-label="Choose emote" data-popup
      style:left="{menu.point.x}px" style:top="{menu.point.y}px" style:width="{menu.width}px">
      {#await loadEmojiPicker() then picker}
        <picker.default {schedule} current={block.reaction}
          choose={emoji => chooseReaction(block, emoji)} close={() => closePopup(true)} />
      {/await}
    </div>
  {:else if menu}
    <div class="context-menu-layer">
      <div class="popover context-menu" class:compact-menu={menu.compact} role="menu" aria-label={menu.trigger ? 'Edit' : menu.block ? 'Block actions' : 'Timetable actions'} data-popup
        bind:this={menuElement} style:left="{menu.point.x}px" style:top="{menu.point.y}px" style:width="min({menu.width}px, calc(100vw - 16px))">
        {#if menu.block?.description && preferences.descriptionDisplay === 'menu'}
          <div class="menu-description"><Description text={menu.block.description} open={openLink} /></div>
        {/if}
        {@render menuItems(menu.actions, !submenu?.active)}
        {#if menu.block}
          {@const block = menu.block}
          <ReactionStrip bind:this={reactions} {schedule} current={block.reaction}
            more={point => openReactions(block, point)} choose={emoji => chooseReaction(block, emoji)} />
        {/if}
      </div>

      {#if submenu}
        <div class="popover context-menu" id={submenuId} role="menu" aria-label="More actions" tabindex="-1" data-popup
          onpointerenter={cancelSubmenuHover} onpointerleave={leaveSubmenu} bind:this={submenuElement}
          style:left="{submenu.point.x}px" style:top="{submenu.point.y}px" style:width="min({submenuWidth}px, calc(100vw - 16px))">
          {@render menuItems(submenu.actions, submenu.active)}
        </div>
      {/if}
    </div>
  {/if}

  {#if plannedTimePoint}
    <div class="popover planned-time-popover" role="dialog" tabindex="-1" aria-labelledby="planned-time-title" data-popup style:left="{plannedTimePoint.x}px" style:top="{plannedTimePoint.y}px" style:width="min({plannedPopoverWidth}px, calc(100vw - 16px))">
      <div class="planned-time-heading"><h2 id="planned-time-title">Planned time</h2><button class="icon-button close-button" type="button" aria-label="Close planned time" title="Close" onclick={() => closePopup(true)}>×</button></div>
      {#if plannedTime.length}
        <dl class="planned-time-list">
          {#each plannedTime as entry (entry.activityId)}
            <dt>{entry.name}</dt>
            <dd><span class="planned-time-track" aria-hidden="true"><span style:width="{100 * entry.minutes / plannedScale}%" style:background={entry.color}></span></span><span>{duration(entry.minutes)}</span></dd>
          {/each}
        </dl>
        <div class="planned-time-total"><span>Total</span><span>{duration(plannedTotal)}</span></div>
      {:else}
        <p class="muted">No activities scheduled this week.</p>
      {/if}
    </div>
  {/if}

  {#if modal === 'details' || modal === 'time' || modal === 'color' || modal === 'notifications' || modal === 'activity'}
    {@const title = { details: 'Edit block', time: 'Edit time', color: 'Edit color', notifications: 'Notifications', activity: editActivity ? 'Edit activity' : 'Add activity' }[modal]}
    <Dialog {title} close={closeDialog}>
      <form onsubmit={saveEditor} oninput={clearFormError}>
        {#if modal === 'time'}
          <TimeFields bind:start={formStart} bind:end={formEnd} clock={preferences.clock} />
          {#if timePreview && Math.floor(timePreview.start / DAY) !== Math.floor(timePreview.end / DAY)}
            <p class="muted">Ends {dateLabel(Math.floor(timePreview.end / DAY), { weekday: 'long', month: 'short', day: 'numeric' })}.</p>
          {/if}
        {:else if modal === 'color'}
          <ColorPicker presets={palette} bind:value={formColor} bind:invalid={colorInvalid} onEdit={clearFormError} />
        {:else if modal === 'notifications'}
          <AlertFields bind:alerts={formAlerts} {sounds} defaultSound={preferences.reminderDefaults.start.sound} preview={previewSound} desktop={isDesktop} />
        {:else if modal === 'details'}
          <TaskPicker activities={schedule.activities} {activityScores} selectedName={formActivity?.name ?? ''} choose={changeBlockActivity} bind:pending={activityChoicePending} />
          {#if formActivity}
            <label class="field">Icon
              <select value={formActivity.icon ?? ''} onchange={event => {
                if (formActivity) formActivity = { ...formActivity, icon: event.currentTarget.value || undefined };
              }}>
                {#each icons as [icon, label]}<option value={icon}>{icon} {label}</option>{/each}
              </select>
            </label>
          {/if}
          <label class="field">Description <textarea id="block-description" bind:value={formDescription} oninput={() => descriptionWasEdited = true} rows="4" maxlength="500"></textarea></label>
          {#if formActivity && !formActivity.removedFromLibrary}
            <div class="scope-choices">
              <label><input type="checkbox" bind:checked={remember} /><span>Save description as default</span></label>
            </div>
          {/if}
        {:else}
          <label class="field">Name <input bind:value={formName} required maxlength="60" /></label>
          <label class="field">Default duration (minutes) <input type="number" min="1" max={DAY} step="1" bind:value={formDuration} placeholder="Automatic" /></label>
          <label class="field">Default description <textarea bind:value={formDescription} rows="3" maxlength="500"></textarea></label>
          <ColorPicker presets={palette} bind:value={formColor} bind:invalid={colorInvalid} onEdit={clearFormError} />
          <details>
            <summary>Default notifications</summary>
            <AlertFields bind:alerts={formAlerts} {sounds} defaultSound={preferences.reminderDefaults.start.sound} preview={previewSound} desktop={isDesktop} />
          </details>
        {/if}
        {#if (modal === 'time' && canRememberBlockDefaults) || modal === 'color' || modal === 'notifications'}
          <div class="scope-choices">
            {#if canRememberBlockDefaults}
              <label>
                <input type="checkbox" bind:checked={remember} disabled={modal === 'time' && !timePreview} />
                <span>
                  {#if modal === 'time'}
                    {#if timePreview}Set {durationLabel(timePreview.end - timePreview.start)} as the default for this activity
                    {:else}Set the default duration for this activity{/if}
                  {:else if modal === 'color'}Set this color as the default for this activity
                  {:else}Set these notifications as the default for this activity{/if}
                </span>
              </label>
            {/if}
            {#if modal !== 'time'}
              <label><input type="checkbox" bind:checked={applyWeek} /><span>Apply to this activity’s blocks this week</span></label>
            {/if}
          </div>
        {/if}
        {#if formError}<p class="field-error" role="alert">{formError}</p>{/if}
        <div class="dialog-actions">
          <button class="button" type="button" onclick={closeDialog}>Cancel</button>
          <button class="button primary" type="submit" disabled={modal === 'details' && activityChoicePending}>Save</button>
        </div>
      </form>
    </Dialog>
  {:else if modal === 'restore-backup' && backupPreview}
    <Dialog title="Restore backup" close={closeDialog}>
      <p><strong>{backupPreview.fileName}</strong></p>
      <p>{backupPreview.activities} saved {backupPreview.activities === 1 ? 'activity' : 'activities'} · {backupPreview.blocks} {backupPreview.blocks === 1 ? 'block' : 'blocks'} · {backupPreview.sounds} imported {backupPreview.sounds === 1 ? 'sound' : 'sounds'}</p>
      <p>This replaces your timetable, app preferences, and imported sounds. {workspaceReady
        ? 'Dawkly saves a recovery copy in your data folder first.'
        : 'Dawkly preserves the unreadable database and restores the backup into a new one.'}</p>
      {#if formError}<p class="field-error" role="alert">{formError}</p>{/if}
      <div class="dialog-actions">
        <button class="button" type="button" data-initial-focus disabled={backupBusy === 'restore'} onclick={closeDialog}>Cancel</button>
        <button class="button primary" type="button" disabled={backupBusy === 'restore'} onclick={replaceFromBackup}>
          {backupBusy === 'restore' ? 'Restoring…' : 'Restore backup'}
        </button>
      </div>
    </Dialog>
  {:else if modal === 'reset-preferences'}
    <Dialog title="Reset preferences" close={closeDialog}>
      <p>Restore the default timetable, reminder, startup mode, and menu settings. Your timetable, saved activities, and imported sounds will stay.</p>
      {#if formError}<p class="field-error" role="alert">{formError}</p>{/if}
      <div class="dialog-actions">
        <button class="button" type="button" data-initial-focus disabled={resettingPreferences} onclick={closeDialog}>Cancel</button>
        <button class="button primary" type="button" disabled={resettingPreferences} onclick={resetPreferences}>Reset preferences</button>
      </div>
    </Dialog>
  {:else if modal === 'delete-activity' && editActivity}
    {@const activity = editActivity}
    {@const isScheduled = referencedActivities.has(activity.id)}
    <Dialog title="Delete saved activity" close={closeDialog}>
      <p>Delete {activity.name} from saved activities?</p>
      {#if isScheduled}
        <p class="muted">Its scheduled blocks will stay on the timetable.</p>
      {/if}
      <div class="dialog-actions">
        <button class="button" type="button" data-initial-focus onclick={closeDialog}>Cancel</button>
        <button class="button" type="button" onclick={deleteActivity}>Delete</button>
      </div>
    </Dialog>
  {:else if modal === 'copy'}
    <CopyPrevious bind:preview={copyPreview} {week} blocks={copyWindow} activities={copyActivities} save={confirmCopy} close={closeDialog} />
  {:else if modal === 'transfer'}
    <MoveOrCopy firstDay={preferences.firstDay} bind:preview={transferPreview} sources={transferSources} name={activityName(transferSources[0].activityId)} clock={preferences.clock} {resolve} save={transfer} close={closeDialog} />
  {:else if modal === 'shortcuts'}
    <Shortcuts close={closeDialog} />
  {:else if modal === 'repeat' && editBlock}
    <RepeatEditor {suggestionDays} onBreak={endSeries} {schedule} block={editBlock} {analyzed} firstDay={preferences.firstDay} clock={preferences.clock}
      onSave={next => { commit(next, 'Saved repeat'); pruneSelection(); void closeDialog(); }} onCancel={closeDialog} />
  {:else if modal === 'analyze'}
    <Analyze {schedule} clock={preferences.clock} onRepeat={(block, days) => openRepeat(block, true, days)} onBreak={endSeries} onCancel={closeDialog} />
  {:else if modal === 'import' || modal === 'export'}
    <RangeTransfer mode={modal} {schedule} {week} {id} complete={completeRange} close={closeDialog} />
  {/if}

  <div class="sr-only" role="status">{announcement}</div>
</div>
