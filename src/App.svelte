<script lang="ts">
  import { onMount, tick } from 'svelte';
  import WeekGrid from './WeekGrid.svelte';
  import TaskPicker, { pickerHeight, pickerWidth } from './TaskPicker.svelte';
  import Settings from './Settings.svelte';
  import Dialog from './Dialog.svelte';
  import AlertFields from './AlertFields.svelte';
  import {
    DAY, blockForActivity, builtInSounds, copyWeek, dateLabel, defaultAlerts, editBlockDetails, editClockRange,
    intervalLabel, localDay, nameKey, plannedTimeByActivity, removeSavedActivity, timeLabel, weekLabel, weekOf,
    type Activity, type Alerts, type Block, type Interval, type PickerOption, type ReminderSound, type Schedule, type SoundOption,
  } from './calendar';
  import { defaultPreferences, optionalBlockActions, type OptionalBlockAction } from './preferences';
  import { exampleSchedule, palette } from './fixtures';

  type Point = { x: number; y: number };
  type MenuAction = { label: string; shortcut?: string; run: () => void; danger?: boolean; disabled?: boolean };
  type BlockEditor = 'details' | 'time' | 'color' | 'notifications';
  type Modal = BlockEditor | 'activity' | 'delete-activity' | 'duplicate' | 'copy';
  type HistoryScope = 'timetable' | 'saved-activities';
  type HistoryEntry = { schedule: Schedule; label: string; scope: HistoryScope };

  const firstWeek = weekOf(localDay());
  const plannedPopoverWidth = 344;
  const zoomLevels = [1, 1.25, 1.5, 2, 2.5, 3];
  let today = $state(localDay());
  let now = $state(0);
  let week = $state(firstWeek);
  let schedule = $state.raw<Schedule>(exampleSchedule(firstWeek));
  let undoStack = $state.raw<HistoryEntry[]>([]);
  let redoStack = $state.raw<HistoryEntry[]>([]);
  let preferences = $state({ ...defaultPreferences });
  let settings = $state(false);
  let zoomIndex = $state(0);
  let zoom = $derived(zoomLevels[zoomIndex]);
  let selected = $state<string | null>(null);
  let pasteTarget = $state<number | null>(null);
  let clipboard = $state.raw<Block>();
  let draft = $state<Interval>();
  let pickerPoint = $state<Point>();
  let menu = $state.raw<{ point: Point; width: number; actions: MenuAction[]; trigger?: HTMLButtonElement }>();
  let menuIndex = $state(0);
  let plannedTimePoint = $state<Point>();
  let modal = $state<Modal>();
  let planning = $state(false);
  let announcement = $state('');
  let grid: ReturnType<typeof WeekGrid>;
  let settingsReturnMinute = DAY / 2;
  let previousWeekButton = $state<HTMLButtonElement>();
  let settingsButton: HTMLButtonElement;
  let plannedTimeButton = $state<HTMLButtonElement>();
  let audio: AudioContext | undefined;
  let audioPreview: GainNode | undefined;
  let importedSounds = $state.raw<(SoundOption & { buffer: AudioBuffer })[]>([]);
  let sounds = $derived([...builtInSounds, ...importedSounds]);
  let idCounter = 0;

  let editBlock = $state.raw<Block>();
  let editActivity = $state.raw<Activity>();
  let deleteTrigger: HTMLButtonElement | undefined;
  let formStart = $state('');
  let formEnd = $state('');
  let formName = $state('');
  let formDescription = $state('');
  let descriptionWasEdited = $state(false);
  let formActivity = $state.raw<Activity>();
  let activityChoicePending = $state(false);
  let formColor = $state(palette[0]);
  let formAlerts = $state<Alerts>({ ...defaultAlerts });
  let formError = $state('');
  let remember = $state(true);
  let applyWeek = $state(false);
  let checkedDays = $state<number[]>([]);
  let checkedActivities = $state<string[]>([]);
  let plannedTime = $derived(Array.from(plannedTimeByActivity(schedule.blocks, week), ([activityId, minutes]) => {
    const activity = schedule.activities.find(item => item.id === activityId);
    return { activityId, name: activity?.name ?? 'Activity', color: activity?.color ?? 'var(--secondary)', minutes };
  }).sort((a, b) => a.name.localeCompare(b.name) || a.activityId.localeCompare(b.activityId)));
  let plannedTotal = $derived(plannedTime.reduce((sum, entry) => sum + entry.minutes, 0));
  let plannedScale = $derived(Math.ceil(Math.max(480, ...plannedTime.map(entry => entry.minutes)) / 240) * 240);
  let currentWeek = $derived(weekOf(today, preferences.firstDay));
  let copyActivities = $derived(schedule.activities.filter(activity => schedule.blocks.some(block => block.activityId === activity.id && block.start >= (week - 7) * DAY && block.start < week * DAY)));
  let copyPreview = $derived(modal === 'copy' ? copyWeek(schedule.blocks, week, new Set(checkedActivities)) : undefined);
  let referencedActivities = $derived(new Set(schedule.blocks.map(block => block.activityId)));
  let savedActivities = $derived(schedule.activities.filter(activity => !activity.removedFromLibrary));
  let canRememberBlockDefaults = $derived(savedActivities.some(activity => activity.id === editBlock?.activityId));
  let timePreview = $derived(modal === 'time' && editBlock ? editClockRange(editBlock, formStart, formEnd) : null);

  function updateClock() {
    const date = new Date();
    today = localDay(date);
    now = date.getHours() * 60 + date.getMinutes() + date.getSeconds() / 60;
  }

  onMount(() => {
    updateClock();
    const timer = window.setInterval(updateClock, 30_000);
    return () => { window.clearInterval(timer); void audio?.close(); };
  });

  function activityName(id: string) {
    return schedule.activities.find(activity => activity.id === id)?.name ?? 'Activity';
  }

  function id() { return `new-${++idCounter}`; }

  function commit(nextSchedule: Schedule, label: string, scope: HistoryScope = 'timetable') {
    undoStack = [...undoStack.slice(-49), { schedule, label, scope }];
    redoStack = [];
    schedule = nextSchedule;
    announcement = label;
  }

  function undo(scope?: HistoryScope) {
    const entry = undoStack.at(-1);
    if (!entry || (scope && entry.scope !== scope)) return;
    undoStack = undoStack.slice(0, -1);
    redoStack = [...redoStack, { ...entry, schedule }];
    schedule = entry.schedule;
    announcement = `Undid: ${entry.label}`;
  }

  function redo(scope?: HistoryScope) {
    const entry = redoStack.at(-1);
    if (!entry || (scope && entry.scope !== scope)) return;
    redoStack = redoStack.slice(0, -1);
    undoStack = [...undoStack, { ...entry, schedule }];
    schedule = entry.schedule;
    announcement = `Redid: ${entry.label}`;
  }

  function closePopup(restoreFocus = false) {
    const wasPlannedTime = !!plannedTimePoint;
    const trigger = menu?.trigger;
    plannedTimePoint = undefined;
    menu = undefined;
    pickerPoint = undefined;
    draft = undefined;
    if (restoreFocus) {
      if (wasPlannedTime) plannedTimeButton?.focus({ preventScroll: true });
      else if (trigger) trigger.focus({ preventScroll: true });
      else grid?.focusBlock(selected);
    }
  }

  function navigate(target: number) {
    closePopup();
    week = weekOf(target, preferences.firstDay);
    announcement = weekLabel(week);
    selected = null;
    pasteTarget = null;
    planning = false;
  }

  async function setZoom(index: number, anchor = 0.5) {
    if (index === zoomIndex) return;
    const minute = grid.minuteAtViewportFraction(anchor);
    closePopup();
    zoomIndex = index;
    await tick();
    grid.scrollToMinute(minute, anchor);
  }

  function stepZoom(step: number, anchor: number) {
    if (settings || modal || draft) return;
    void setZoom(Math.max(0, Math.min(zoomLevels.length - 1, zoomIndex + step)), anchor);
  }

  async function returnToToday() {
    navigate(today);
    await tick();
    previousWeekButton?.focus({ preventScroll: true });
  }

  function clamped(point: Point, width: number, height: number) {
    const x = Math.max(8, Math.min(point.x, window.innerWidth - width - 8));
    return { x, y: Math.max(8, Math.min(point.y, window.innerHeight - height - 8)) };
  }

  function openPicker(range: Interval, point: Point) {
    closePopup();
    selectBlock(null, range.start);
    draft = range;
    pickerPoint = clamped(point, pickerWidth, pickerHeight);
  }

  function activityForChoice(option: PickerOption): Activity {
    if (option.activity) return option.kind === 'restore' ? { ...option.activity, archived: false } : option.activity;
    return { id: id(), name: option.name, color: palette[savedActivities.length % palette.length] };
  }

  async function chooseActivity(option: PickerOption) {
    const interval = draft;
    if (!interval) return;
    const activity = activityForChoice(option);
    const block = blockForActivity(id(), activity, interval);
    commit({ activities: [activity, ...schedule.activities.filter(item => item.id !== activity.id)], blocks: [...schedule.blocks, block] }, `Scheduled ${activity.name}`);
    closePopup();
    selected = block.id;
    await tick();
    grid.focusBlock(block.id);
  }

  function selectBlock(block: Block | null, time?: number) {
    selected = block?.id ?? null;
    pasteTarget = time ?? null;
  }

  function moveBlock(block: Block, range: Interval) {
    if (range.end <= range.start || (block.start === range.start && block.end === range.end)) return;
    const updated = { ...block, start: range.start, end: range.end };
    commit({ ...schedule, blocks: schedule.blocks.map(item => item.id === block.id ? updated : item) }, `Updated ${activityName(block.activityId)}`);
  }

  function deleteBlock(block: Block) {
    commit({ ...schedule, blocks: schedule.blocks.filter(item => item.id !== block.id) }, `Deleted ${activityName(block.activityId)}`);
    selected = null;
    grid.focusBlock(null);
  }

  function copyBlock(block: Block) {
    clipboard = block;
    announcement = `Copied ${activityName(block.activityId)}`;
  }

  async function pasteBlock(time: number) {
    if (!clipboard) return;
    const block = { ...clipboard, id: id(), start: time, end: time + clipboard.end - clipboard.start };
    commit({ ...schedule, blocks: [...schedule.blocks, block] }, `Pasted ${activityName(block.activityId)}`);
    selectBlock(block);
    await tick();
    grid.focusBlock(block.id);
  }

  async function openMenu(point: Point, actions: MenuAction[], trigger?: HTMLButtonElement) {
    closePopup();
    const width = trigger ? 176 : 238;
    menu = { point: clamped(point, width, actions.length * 39 + 16), width, actions, trigger };
    menuIndex = 0;
    await tick();
    focusMenu();
  }

  function focusMenu() {
    document.querySelector<HTMLButtonElement>(`[data-menu-index="${menuIndex}"]`)?.focus({ preventScroll: true });
  }

  function runMenuAction(action: MenuAction) {
    if (action.disabled) return;
    closePopup(true);
    action.run();
  }

  function openEditMenu(event: MouseEvent) {
    const trigger = event.currentTarget as HTMLButtonElement;
    if (menu?.trigger === trigger) { closePopup(true); return; }
    const bounds = trigger.getBoundingClientRect();
    void openMenu({ x: bounds.left, y: bounds.bottom + 4 }, [
      { label: 'Undo', shortcut: 'Ctrl+Z', run: undo, disabled: !undoStack.length },
      { label: 'Redo', shortcut: 'Ctrl+Y', run: redo, disabled: !redoStack.length },
      { label: planning ? 'Exit planning mode' : 'Planning mode', run: () => planning = !planning },
    ], trigger);
  }

  function blockMenu(block: Block | null, time: number, point: Point) {
    selectBlock(block, block ? undefined : time);
    void openMenu(point, block ? blockActions(block, point) : [
      { label: 'Add activity here', run: () => {
        const end = (Math.floor(time / DAY) + 1) * DAY;
        openPicker({ start: time, end: Math.min(end, time + 60) }, point);
      } },
      ...(clipboard ? [{ label: 'Paste block here', shortcut: 'Ctrl+V', run: () => void pasteBlock(time) }] : []),
    ]);
  }

  function blockActions(block: Block, point: Point): MenuAction[] {
    const handlers: Record<OptionalBlockAction, () => void> = {
      time: () => openBlockEditor('time', block),
      color: () => openBlockEditor('color', block),
      notifications: () => openBlockEditor('notifications', block),
      duplicate: () => openDuplicate(block),
    };
    const optional = optionalBlockActions.map(({ id, label }) => ({
      id, label, shortcut: id === 'duplicate' ? 'Ctrl+D' : undefined, run: handlers[id],
    }));
    const hidden = optional.filter(action => preferences.hiddenBlockActions.includes(action.id));
    const visible = optional.filter(action => !preferences.hiddenBlockActions.includes(action.id));
    return [
      { label: 'Edit block', shortcut: 'Enter', run: () => openBlockEditor('details', block) },
      ...visible,
      ...(hidden.length ? [{
        label: 'More actions',
        run: () => void openMenu(point, [...hidden, { label: 'Back', run: () => void openMenu(point, blockActions(block, point)) }]),
      }] : []),
      { label: 'Delete block', shortcut: 'Del', run: () => deleteBlock(block), danger: true },
    ];
  }

  async function openPlannedTime(event: MouseEvent) {
    if (plannedTimePoint) { closePopup(true); return; }
    closePopup();
    const bounds = (event.currentTarget as HTMLButtonElement).getBoundingClientRect();
    plannedTimePoint = clamped({ x: bounds.right - plannedPopoverWidth, y: bounds.bottom + 4 }, plannedPopoverWidth, 80);
    await tick();
    document.querySelector<HTMLElement>('.planned-time-popover')?.focus({ preventScroll: true });
  }

  function duration(minutes: number) {
    return `${Math.floor(minutes / 60)}:${String(minutes % 60).padStart(2, '0')}`;
  }

  function openBlockEditor(kind: BlockEditor, block: Block) {
    closePopup();
    selected = block.id;
    editBlock = block;
    formStart = timeLabel(block.start);
    formEnd = timeLabel(block.end);
    formActivity = schedule.activities.find(item => item.id === block.activityId);
    activityChoicePending = false;
    formColor = block.color;
    formDescription = block.description ?? '';
    descriptionWasEdited = false;
    formAlerts = { ...(block.alerts ?? defaultAlerts) };
    formError = '';
    remember = true;
    applyWeek = false;
    modal = kind;
  }

  function changeBlockActivity(option: PickerOption) {
    if (!editBlock) return;
    const activity = activityForChoice(option);
    formActivity = activity;
    if (!descriptionWasEdited) formDescription = editBlockDetails(editBlock, activity).description ?? '';
  }

  function saveBlock(event: SubmitEvent) {
    event.preventDefault();
    const block = editBlock;
    if (!block) return;
    if (modal === 'time') {
      if (!timePreview) { formError = 'Enter two different times.'; return; }
      moveBlock(block, timePreview);
    } else if (modal === 'details') {
      const activity = formActivity;
      if (!activity || activityChoicePending) return;
      const updated = editBlockDetails(block, activity, descriptionWasEdited ? formDescription.trim() : undefined);
      const changedActivity = updated.activityId !== block.activityId || activity !== schedule.activities.find(item => item.id === activity.id);
      if (changedActivity || updated.description !== (block.description ?? '') || (descriptionWasEdited && !block.descriptionOverride)) {
        const activities = changedActivity ? [activity, ...schedule.activities.filter(item => item.id !== activity.id)] : schedule.activities;
        const blocks = schedule.blocks.map(item => item.id === block.id ? updated : item);
        commit({ activities, blocks }, 'Updated block details');
      }
    } else if (modal === 'color' && formColor !== block.color) {
      saveBlockPreference(block, () => ({ color: formColor }), 'Updated block color');
    } else if (modal === 'notifications') {
      const startingAlerts = block.alerts ?? defaultAlerts;
      const changes = Object.fromEntries(Object.entries(formAlerts).filter(([key, value]) => startingAlerts[key as keyof Alerts] !== value));
      if (Object.keys(changes).length) saveBlockPreference(block, item => ({ alerts: { ...(item.alerts ?? defaultAlerts), ...changes } }), 'Updated block notifications');
    }
    closeDialog();
  }

  function saveBlockPreference(block: Block, patch: (item: Block | Activity) => Partial<Pick<Block, 'color' | 'alerts'>>, label: string) {
    commit({
      activities: schedule.activities.map(item => item.id === block.activityId && remember && !item.removedFromLibrary ? { ...item, ...patch(item) } : item),
      blocks: schedule.blocks.map(item => {
        const inScope = item.id === block.id || (applyWeek && item.activityId === block.activityId && item.start < (week + 7) * DAY && item.end > week * DAY);
        return inScope ? { ...item, ...patch(item) } : item;
      }),
    }, label);
  }

  function openActivity(activity?: Activity) {
    editActivity = activity;
    formName = activity?.name ?? '';
    formDescription = activity?.description ?? '';
    formColor = activity?.color ?? palette[schedule.activities.length % palette.length];
    formAlerts = { ...(activity?.alerts ?? defaultAlerts) };
    formError = '';
    modal = 'activity';
  }

  function saveActivity(event: SubmitEvent) {
    event.preventDefault();
    const name = formName.trim();
    if (!name || savedActivities.some(activity => activity.id !== editActivity?.id && nameKey(activity.name) === nameKey(name))) {
      formError = name ? 'An activity already uses this name. Check archived activities too.' : 'Enter an activity name.';
      return;
    }
    const record = { id: editActivity?.id ?? id(), archived: editActivity?.archived, name, color: formColor, description: formDescription.trim(), alerts: { ...formAlerts } };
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
    deleteTrigger = trigger;
    modal = 'delete-activity';
  }

  function deleteActivity() {
    const activity = editActivity;
    if (!activity) return;
    if (clipboard?.activityId === activity.id && !referencedActivities.has(activity.id)) clipboard = undefined;
    commit(removeSavedActivity(schedule, activity.id), `Removed ${activity.name} from saved activities`, 'saved-activities');
    void closeDialog();
  }

  function openDuplicate(block: Block) {
    editBlock = block;
    checkedDays = [];
    modal = 'duplicate';
  }

  function duplicate() {
    const block = editBlock;
    if (!block || !checkedDays.length) return;
    const additions = checkedDays.map(day => {
      const offset = (day - Math.floor(block.start / DAY)) * DAY;
      return { ...block, id: id(), start: block.start + offset, end: block.end + offset };
    });
    commit({ ...schedule, blocks: [...schedule.blocks, ...additions] }, `Duplicated ${activityName(block.activityId)} to ${additions.length} days`);
    closeDialog();
  }

  function openCopy() {
    checkedActivities = copyActivities.map(activity => activity.id);
    modal = 'copy';
  }

  function confirmCopy() {
    if (!copyPreview?.additions.length) return;
    const additions = copyPreview.additions.map(block => ({ ...block, id: id() }));
    commit({ ...schedule, blocks: [...schedule.blocks, ...additions] }, `Copied ${additions.length} ${additions.length === 1 ? 'block' : 'blocks'}`);
    closeDialog();
  }

  async function closeDialog() {
    const trigger = deleteTrigger;
    deleteTrigger = undefined;
    modal = undefined;
    formError = '';
    await tick();
    if (!settings) grid?.focusBlock(selected);
    else if (trigger?.isConnected) trigger.focus({ preventScroll: true });
    else if (trigger) document.getElementById('add-activity')?.focus({ preventScroll: true });
  }

  function openSettings() {
    settingsReturnMinute = grid.minuteAtViewportFraction();
    closePopup();
    settings = true;
  }

  async function leaveSettings() {
    settings = false;
    const aligned = weekOf(week + 3, preferences.firstDay);
    if (aligned !== week) navigate(aligned);
    await tick();
    grid.scrollToMinute(settingsReturnMinute);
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
    let buffer: AudioBuffer;
    try {
      audio ??= new AudioContext();
      buffer = await audio.decodeAudioData(bytes);
    } catch {
      throw new Error('This WAV file could not be read.');
    }
    if (buffer.duration > 10) throw new Error('Choose a sound that is 10 seconds or shorter.');
    const name = file.name.replace(/\.wav$/i, '') || 'Imported sound';
    importedSounds = [...importedSounds, { id: `custom:${importedSounds.length + 1}`, name, buffer }];
    return name;
  }

  async function previewSound(sound: ReminderSound) {
    if (sound === 'silent') return;
    try {
      audio ??= new AudioContext();
      await audio.resume();
      const imported = importedSounds.find(item => item.id === sound);
      if (sound.startsWith('custom:') && !imported) return;
      audioPreview?.disconnect();
      const output = audio.createGain();
      audioPreview = output;
      output.connect(audio.destination);
      const start = audio.currentTime;
      const disconnect = () => {
        if (audioPreview !== output) return;
        output.disconnect();
        audioPreview = undefined;
      };
      if (imported) {
        const player = audio.createBufferSource();
        player.buffer = imported.buffer;
        output.gain.value = 0.6;
        player.connect(output);
        player.onended = disconnect;
        player.start();
        return;
      }
      const frequencies = sound === 'Chime' ? [660, 880] : [440, 660];
      for (const [index, frequency] of frequencies.entries()) {
        const tone = audio.createOscillator();
        const envelope = audio.createGain();
        const onset = start + index * 0.12;
        tone.frequency.value = frequency;
        envelope.gain.setValueAtTime(0, onset);
        envelope.gain.linearRampToValueAtTime(0.072, onset + 0.025);
        envelope.gain.linearRampToValueAtTime(0, onset + 0.55);
        tone.connect(envelope).connect(output);
        tone.start(onset);
        tone.stop(onset + 0.56);
        if (index === frequencies.length - 1) tone.onended = disconnect;
      }
    } catch {
      announcement = 'Sound preview is unavailable in this browser.';
    }
  }

  function keyboard(event: KeyboardEvent) {
    if (modal || event.defaultPrevented || event.isComposing) return;
    if (event.key === 'Escape') {
      if (CSS.supports('selector(select:open)') && document.querySelector('select:open')) return;
      if (settings) void leaveSettings();
      else if (menu || draft || plannedTimePoint) closePopup(true);
      else grid?.cancelGesture();
      return;
    }
    if (menu) {
      if (event.key === 'ArrowUp' || event.key === 'ArrowDown') {
        event.preventDefault();
        const offset = event.key === 'ArrowDown' ? 1 : -1;
        menuIndex = (menuIndex + offset + menu.actions.length) % menu.actions.length;
        focusMenu();
      }
      return;
    }
    if (draft || (event.target as HTMLElement | null)?.closest('input, select, textarea, [contenteditable]')) return;
    const command = (event.ctrlKey || event.metaKey) && event.key.toLowerCase();
    if (command === 'z' || command === 'y') {
      event.preventDefault();
      const scope = settings ? 'saved-activities' : undefined;
      if (command === 'y' || event.shiftKey) redo(scope); else undo(scope);
      return;
    }
    if (settings || plannedTimePoint) return;
    const block = schedule.blocks.find(item => item.id === selected);
    if (command === 'c' && block) {
      event.preventDefault(); copyBlock(block);
    } else if (command === 'v' && pasteTarget !== null && clipboard) {
      event.preventDefault(); void pasteBlock(pasteTarget);
    } else if (command === 'd' && block) {
      event.preventDefault(); openDuplicate(block);
    } else if (event.key === 'Delete' && block) {
      event.preventDefault(); deleteBlock(block);
    }
  }
</script>

<svelte:window onkeydown={keyboard} onresize={() => closePopup()} onpointerdown={(event) => {
  if ((menu || draft || plannedTimePoint) && !(event.target as HTMLElement).closest('[data-popup], [data-popup-trigger]')) closePopup();
}} />

{#snippet colorOptions()}
  <div class="color-options" role="group" aria-label="Colors">
    {#each palette as color (color)}
      <button class="color-choice" type="button" style:background={color} aria-label="Color {color}" aria-pressed={formColor === color}
        data-initial-focus={formColor === color ? '' : undefined} onclick={() => formColor = color}></button>
    {/each}
    <label class="custom-color">Custom <input type="color" bind:value={formColor} /></label>
  </div>
{/snippet}

<div class="app-shell" data-theme={preferences.theme}>
  <header class="app-bar" class:settings-open={settings} aria-label="Timetable controls">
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
        <button type="button" class="menu-bar-button" disabled>Help</button>
      </div>
    {/if}
    <div class="toolbar-group toolbar-right" role="group" aria-label="Timetable and window controls">
      <button type="button" class="menu-bar-button" aria-label="Planned time" title="Planned time" aria-haspopup="dialog" aria-expanded={!!plannedTimePoint} disabled={settings} data-popup-trigger bind:this={plannedTimeButton} onclick={openPlannedTime}><span class="stats-glyph" aria-hidden="true"><i></i><i></i><i></i></span></button>
      <button type="button" class="menu-bar-button settings-button" aria-label="Settings" title="Settings" aria-pressed={settings} bind:this={settingsButton} onclick={() => settings ? leaveSettings() : openSettings()}>⚙</button>
      <button type="button" class="menu-bar-button" aria-label="Minimize" title="Minimize · desktop only" disabled><span class="window-minimize" aria-hidden="true"></span></button>
      <button type="button" class="menu-bar-button" aria-label="Maximize" title="Maximize · desktop only" disabled><span class="window-maximize" aria-hidden="true"></span></button>
      <button type="button" class="menu-bar-button window-close" aria-label="Exit" title="Exit · desktop only" disabled><span aria-hidden="true">×</span></button>
    </div>
  </header>

  <main class="workspace" aria-label="Timetable" hidden={settings}>
    {#if planning}
      <div class="planning-toolbar" role="group" aria-label="Planning mode">
        <span>Planning mode</span>
        <button class="button" type="button" onclick={openCopy}>Copy previous week</button>
        <button class="button" type="button" onclick={() => planning = false}>Done</button>
      </div>
    {/if}

    <div class="grid-frame">
      <WeekGrid bind:this={grid} {week} {today} {now} blocks={schedule.blocks} activities={schedule.activities}
        {selected} {draft} {pasteTarget} {zoom} onZoom={stepZoom} onFit={() => setZoom(0)}
        snap={preferences.snap} clock={preferences.clock}
        hoverEnabled={!settings && !modal && !menu && !draft && !plannedTimePoint} showTimes={preferences.blockTimes}
        onSelect={selectBlock} onDraft={openPicker} onMove={moveBlock} onEdit={(block) => openBlockEditor('details', block)} onMenu={blockMenu} />
    </div>
  </main>

  {#if settings}
    <Settings bind:preferences activities={savedActivities} {referencedActivities} {sounds} edit={openActivity}
      canUndo={undoStack.at(-1)?.scope === 'saved-activities'} canRedo={redoStack.at(-1)?.scope === 'saved-activities'}
      undo={() => undo('saved-activities')} redo={() => redo('saved-activities')}
      {archive} requestDelete={requestActivityDeletion} {importSound} preview={previewSound} back={leaveSettings} />
  {/if}

  {#if draft && pickerPoint}
    {@const day = Math.floor(draft.start / DAY)}
    <TaskPicker activities={schedule.activities} caption={`${dateLabel(day, { weekday: 'short', month: 'short', day: 'numeric' })} · ${intervalLabel(draft.start - day * DAY, draft.end - day * DAY, preferences.clock)}`}
      x={pickerPoint.x} y={pickerPoint.y} choose={chooseActivity} cancel={() => closePopup(true)} />
  {/if}

  {#if menu}
    <div class="popover context-menu" role="menu" aria-label={menu.trigger ? 'Edit' : 'Timetable actions'} data-popup style:left="{menu.point.x}px" style:top="{menu.point.y}px" style:width="min({menu.width}px, calc(100vw - 16px))">
      {#each menu.actions as action, index (action.label)}
        <button type="button" role="menuitem" aria-disabled={action.disabled || undefined} tabindex={menuIndex === index ? 0 : -1} data-menu-index={index} class:danger={action.danger} onclick={() => runMenuAction(action)}>
          {action.label}{#if action.shortcut}<kbd>{action.shortcut}</kbd>{/if}
        </button>
      {/each}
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
      <form onsubmit={modal === 'activity' ? saveActivity : saveBlock}>
        {#if modal === 'time'}
          <div class="form-grid">
            <label class="field">Start time <input type="time" bind:value={formStart} required /></label>
            <label class="field">End time <input type="time" bind:value={formEnd} required /></label>
          </div>
          {#if timePreview && Math.floor(timePreview.start / DAY) !== Math.floor(timePreview.end / DAY)}
            <p class="muted">Ends {dateLabel(Math.floor(timePreview.end / DAY), { weekday: 'long', month: 'short', day: 'numeric' })}.</p>
          {/if}
        {:else if modal === 'color'}
          {@render colorOptions()}
        {:else if modal === 'notifications'}
          <AlertFields bind:alerts={formAlerts} {sounds} defaultSound={preferences.reminderDefaults.start.sound} preview={previewSound} />
        {:else if modal === 'details'}
          <TaskPicker activities={schedule.activities} selectedName={formActivity?.name ?? ''} choose={changeBlockActivity} bind:pending={activityChoicePending} />
          <label class="field">Description <textarea bind:value={formDescription} oninput={() => descriptionWasEdited = true} rows="4" maxlength="500"></textarea></label>
        {:else}
          <label class="field">Name <input bind:value={formName} required maxlength="60" /></label>
          <label class="field">Default description <textarea bind:value={formDescription} rows="3" maxlength="500"></textarea></label>
          {@render colorOptions()}
          <details>
            <summary>Default notifications</summary>
            <AlertFields bind:alerts={formAlerts} {sounds} defaultSound={preferences.reminderDefaults.start.sound} preview={previewSound} />
          </details>
        {/if}
        {#if modal === 'color' || modal === 'notifications'}
          <div class="scope-choices">
            {#if canRememberBlockDefaults}<label><input type="checkbox" bind:checked={remember} /> Use for new blocks of this activity</label>{/if}
            <label><input type="checkbox" bind:checked={applyWeek} /> Apply to this activity’s blocks this week</label>
          </div>
        {/if}
        {#if formError}<p class="field-error" role="alert">{formError}</p>{/if}
        <div class="dialog-actions"><button class="button" type="button" onclick={closeDialog}>Cancel</button><button class="button primary" type="submit" disabled={modal === 'details' && activityChoicePending}>Save</button></div>
      </form>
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
  {:else if modal === 'duplicate' && editBlock}
    <Dialog title="Duplicate to days" close={closeDialog}>
      <p class="muted">{activityName(editBlock.activityId)}</p>
      <div class="checklist">
        {#each Array.from({ length: 7 }, (_, offset) => week + offset).filter(day => day !== Math.floor((editBlock?.start ?? 0) / DAY)) as day (day)}
          <label><input type="checkbox" value={day} bind:group={checkedDays} /> {dateLabel(day, { weekday: 'long', month: 'short', day: 'numeric' })}</label>
        {/each}
      </div>
      <div class="dialog-actions"><button class="button" type="button" onclick={closeDialog}>Cancel</button><button class="button primary" type="button" disabled={!checkedDays.length} onclick={duplicate}>Duplicate</button></div>
    </Dialog>
  {:else if modal === 'copy'}
    <Dialog title="Copy previous week" close={closeDialog}>
      <dl class="copy-dates"><dt>From</dt><dd>{weekLabel(week - 7)}</dd><dt>To</dt><dd>{weekLabel(week)}</dd></dl>
      <p class="muted">Includes blocks that start in the source week. Existing blocks are kept.</p>
      <div class="checklist">
        {#each copyActivities as activity (activity.id)}
          <label><input type="checkbox" value={activity.id} bind:group={checkedActivities} /><span class="swatch" style:background={activity.color}></span>{activity.name}</label>
        {:else}<p class="muted">There are no blocks to copy.</p>{/each}
      </div>
      <p class="copy-summary" aria-live="polite">{copyPreview?.additions.length ?? 0} to add · {copyPreview?.skipped ?? 0} exact duplicates skipped</p>
      <div class="dialog-actions"><button class="button" type="button" onclick={closeDialog}>Cancel</button><button class="button primary" type="button" disabled={!copyPreview?.additions.length} onclick={confirmCopy}>Copy blocks</button></div>
    </Dialog>
  {/if}

  <div class="sr-only" role="status">{announcement}</div>
</div>
