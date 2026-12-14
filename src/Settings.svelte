<script lang="ts">
  import { onMount } from 'svelte';
  import { alertModes, clockMinutes, rankActivityMatches, timeLabel, type Activity, type ReminderEvent, type ReminderSound, type SoundOption } from './calendar';
  import { activeRangeRatios, defaultPreferences, optionalBlockActions, type OptionalBlockAction, type Preferences } from './preferences';
  import { openDataFolder } from './desktop';
  import TimeFields from './components/TimeFields.svelte';

  let {
    preferences = $bindable(), activities, activityScores, referencedActivities, sounds, edit, archive, requestDelete,
    canUndo, canRedo, undo, redo, preview, importSound, back,
    desktop, startupEnabled, startupPending, startupError, toggleStartup, canReset, requestReset,
    showExtra, exportBackup, chooseBackup, backupBusy, backupNotice, backupError,
  }: {
    preferences: Preferences;
    activities: Activity[];
    activityScores?: ReadonlyMap<string, number>;
    referencedActivities: ReadonlySet<string>;
    sounds: SoundOption[];
    edit: (activity?: Activity) => void;
    archive: (activity: Activity) => void;
    requestDelete: (activity: Activity, trigger: HTMLButtonElement) => void;
    canUndo: boolean;
    canRedo: boolean;
    undo: () => void;
    redo: () => void;
    preview: (sound: ReminderSound) => void;
    importSound: (file: File) => Promise<string>;
    back: () => void;
    desktop: boolean;
    startupEnabled: boolean | null;
    startupPending: boolean;
    startupError: string;
    toggleStartup: (enabled: boolean) => void;
    canReset: boolean;
    requestReset: (trigger: HTMLButtonElement) => void;
    showExtra: (kind: 'import'|'export'|'shortcuts', trigger: HTMLButtonElement) => void;
    exportBackup: () => void;
    chooseBackup: (trigger: HTMLButtonElement) => void;
    backupBusy?: 'export' | 'choose' | 'restore';
    backupNotice: string;
    backupError: string;
  } = $props();

  const helpId = $props.id();
  let settingsView: HTMLElement;
  const reminderEvents: { id: ReminderEvent; title: string; short: string }[] = [
    { id: 'start', title: 'At the start', short: 'Start' },
    { id: 'before', title: 'Before the block', short: 'Before' },
    { id: 'end', title: 'At the end', short: 'End' },
  ];
  let search = $state('');
  let showArchived = $state(false);
  let soundPicker = $state<HTMLInputElement>();
  let importing = $state(false);
  let importStatus = $state('');
  let importError = $state('');
  let folderError = $state('');
  let planningTime = $derived(timeLabel(clockMinutes(preferences.planningTime) ?? clockMinutes(defaultPreferences.planningTime)!, preferences.clock));
  let activityMatches = $derived(
    rankActivityMatches(activities, search, activityScores, showArchived ? 'all' : 'hide')
      .sort((a, b) => Number(!!a.activity.archived) - Number(!!b.activity.archived)),
  );

  onMount(() => {
    // Dismiss help before Escape reaches the settings navigation shortcut.
    window.addEventListener('keydown', dismissHelp, true);
    return () => window.removeEventListener('keydown', dismissHelp, true);
  });

  function dismissHelp(event: KeyboardEvent) {
    if (event.key !== 'Escape') return;
    for (const tooltip of settingsView.querySelectorAll('.setting-tooltip')) {
      if (getComputedStyle(tooltip).visibility !== 'visible') continue;
      tooltip.parentElement?.setAttribute('data-help-dismissed', '');
      event.preventDefault();
    }
  }

  function resetHelp(event: PointerEvent | FocusEvent) {
    if (!(event.target instanceof Element)) return;
    const anchor = event.target.closest('[data-help-dismissed]');
    if (!anchor || (event.relatedTarget instanceof Node && anchor.contains(event.relatedTarget))) return;
    const stillEngaged = event.type === 'focusout' ? anchor.matches(':hover') : anchor.querySelector(':focus-visible');
    if (!stillEngaged) anchor.removeAttribute('data-help-dismissed');
  }

  async function chooseSound(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    input.value = '';
    importing = true;
    importStatus = '';
    importError = '';
    try {
      importStatus = `Added ${await importSound(file)}.`;
    } catch (error) {
      importError = error instanceof Error ? error.message : 'The sound could not be imported.';
    } finally {
      importing = false;
    }
  }

  function activityReminders(activity: Activity) {
    const { alerts } = activity;
    if (!alerts) return 'App defaults';
    const summary = reminderEvents.flatMap(({ id, short }) => {
      const mode = alertModes.find(option => option.id === alerts[id]);
      return mode ? [`${short}: ${mode.name.toLowerCase()}`] : [];
    });
    const sound = sounds.find(option => option.id === alerts.sound);
    if (sound) summary.push(sound.name);
    return summary.join(' · ') || 'App defaults';
  }

  function setMenuVisibility(id: OptionalBlockAction, visible: boolean) {
    const hidden = preferences.hiddenBlockActions;
    preferences.hiddenBlockActions = visible ? hidden.filter(action => action !== id) : [...hidden, id];
  }

  function setPlanningTime(text: string) {
    const minutes = clockMinutes(text);
    if (minutes !== null) preferences.planningTime = timeLabel(minutes);
  }

  async function showDataFolder() {
    folderError = '';
    try {
      await openDataFolder();
    } catch (error) {
      folderError = String(error);
    }
  }
</script>

<main class="settings-view" aria-labelledby="settings-title" bind:this={settingsView} onpointerout={resetHelp} onfocusout={resetHelp}>
  <header class="settings-header">
    <div class="settings-heading">
      <button class="icon-button" type="button" aria-label="Back to timetable" title="Back to timetable" onclick={back}>←</button>
      <h1 id="settings-title">Settings</h1>
    </div>
  </header>
  <div class="settings-inner">
    {#if desktop}
      <section class="setting-section" aria-labelledby="startup-title">
        <h2 id="startup-title">Startup</h2>
        <div class="settings-panel">
          <label class="setting-row">Start at Windows sign-in
            <input class="switch" type="checkbox" checked={startupEnabled ?? false}
              disabled={startupEnabled === null || startupPending}
              onchange={event => {
                const checked = event.currentTarget.checked;
                event.currentTarget.checked = startupEnabled ?? false;
                toggleStartup(checked);
              }} />
          </label>
          {#if startupError}<p class="field-error setting-feedback" role="alert">{startupError}</p>
          {:else if startupEnabled === null}<p class="muted setting-feedback">Available in the Windows installation.</p>{/if}
          <label class="setting-row">On automatic launch
            <select bind:value={preferences.startupMode}>
              <option value="smart">Smart daily</option><option value="open">Always open</option><option value="tray">Always tray</option>
            </select>
          </label>
        </div>
      </section>
    {/if}
    <section class="setting-section" aria-labelledby="timetable-title">
      <h2 id="timetable-title">Timetable</h2>
      <div class="settings-panel">
        <label class="setting-row">Theme <select bind:value={preferences.theme}><option value="system">System</option><option value="light">Light</option><option value="dark">Dark</option></select></label>
        <label class="setting-row">First day of the week <select bind:value={preferences.firstDay}><option value={1}>Monday</option><option value={0}>Sunday</option></select></label>
        <label class="setting-row">Time format <select bind:value={preferences.clock}><option value="24">24-hour</option><option value="12">12-hour</option></select></label>
        <label class="setting-row setting-help-anchor">
          <span id={`${helpId}-snap-label`}>Snap interval</span>
          <select bind:value={preferences.snap} aria-labelledby={`${helpId}-snap-label`} aria-describedby={`${helpId}-snap`}>
            {#each [5, 10, 15, 30, 60] as minutes (minutes)}<option value={minutes}>{minutes} minutes</option>{/each}
          </select>
          <span class="setting-tooltip" role="tooltip" id={`${helpId}-snap`}>Sets the step size when dragging or resizing blocks.</span>
        </label>
        <label class="setting-row">Description
          <select bind:value={preferences.descriptionDisplay}>
            <option value="none">None</option><option value="block">In block</option><option value="menu">Right-click menu</option>
          </select>
        </label>
        <label class="setting-row">Locate now with a mouse wiggle <input class="switch" type="checkbox" bind:checked={preferences.wiggle} /></label>
        <div class="setting-row">Keyboard shortcuts <button class="button" type="button" onclick={event => showExtra('shortcuts', event.currentTarget)}>View shortcuts</button></div>
        <label class="setting-row">Times on blocks <input class="switch" type="checkbox" bind:checked={preferences.blockTimes} /></label>
        <label class="setting-row setting-help-anchor">
          <span id={`${helpId}-range-label`}>Active range</span>
          <select bind:value={preferences.activeRange} aria-labelledby={`${helpId}-range-label`} aria-describedby={`${helpId}-range`}>
            {#each activeRangeRatios as ratio (ratio)}
              <option value={ratio}>{ratio === 1 ? 'Off' : `${ratio}×`}</option>
            {/each}
          </select>
          <span class="setting-tooltip" role="tooltip" id={`${helpId}-range`}>Makes rows for busier hours taller and rows for quieter hours shorter.</span>
        </label>
      </div>
    </section>

    <section class="setting-section" aria-labelledby="notifications-title">
      <h2 id="notifications-title">Reminders</h2>
      <div class="settings-panel">
        <label class="setting-row">Activity reminders <input class="switch" type="checkbox" bind:checked={preferences.notifications} /></label>
        {#if preferences.notifications}
          {#if sounds.some(sound => sound.id.startsWith('custom:'))}
            <label class="setting-row">Imported sound volume
              <input type="range" min="0" max="100" bind:value={preferences.reminderVolume} />
            </label>
          {/if}
          <div class="setting-row reminder-default-title">
            <h3>Default reminders</h3>
            <button class="button" type="button" title="WAV, up to 10 seconds" disabled={importing} onclick={() => soundPicker?.click()}>Import sound…</button>
            <input type="file" hidden accept=".wav,audio/wav,audio/x-wav" bind:this={soundPicker} onchange={chooseSound} aria-label="Import WAV sound" />
          </div>
          {#if importError}<p class="field-error setting-feedback" role="alert">{importError}</p>{/if}
          {#if importStatus}<p class="muted setting-feedback" role="status">{importStatus}</p>{/if}
          {#each reminderEvents as event (event.id)}
            {@const config = preferences.reminderDefaults[event.id]}
            {@const audible = config.mode === 'sound' || config.mode === 'both'}
            <div class="setting-row reminder-row">
              <span>{event.title}</span>
              <div class="reminder-controls">
                <select aria-label={`${event.short} reminder delivery`} bind:value={config.mode}>
                  {#each alertModes as mode (mode.id)}<option value={mode.id}>{mode.name}</option>{/each}
                </select>
                <select aria-label={`${event.short} reminder sound`} bind:value={config.sound} disabled={!audible}>
                  {#each sounds as sound (sound.id)}<option value={sound.id}>{sound.name}</option>{/each}
                </select>
                <button class="button" type="button" aria-label={`Play ${event.short.toLowerCase()} reminder sound`}
                  disabled={!audible || config.sound === 'silent' || (!desktop && config.sound === 'windows-default')}
                  onclick={() => preview(config.sound)}>Play</button>
              </div>
            </div>
            {#if event.id === 'before' && config.mode !== 'off'}
              <label class="setting-row">Minutes before the block <input type="number" min="1" max="120" bind:value={preferences.advanceMinutes} /></label>
            {/if}
          {/each}
        {/if}
      </div>
    </section>

    {#if desktop}
      <section class="setting-section" aria-labelledby="planning-title">
        <h2 id="planning-title">Weekly planning</h2>
        <div class="settings-panel">
          <label class="setting-row">Reminder action
            <select bind:value={preferences.planningAction}>
              <option value="open">Open timetable</option><option value="notification">Notification only</option><option value="off">Off</option>
            </select>
          </label>
          {#if preferences.planningAction !== 'off'}
            <label class="setting-row">Day
              <select bind:value={preferences.planningDay}>
                {#each ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'] as day, index (day)}
                  <option value={index}>{day}</option>
                {/each}
              </select>
            </label>
            <TimeFields start={planningTime} clock={preferences.clock} label="Time" onCommit={setPlanningTime} />
          {/if}
        </div>
      </section>
    {/if}

    <section class="setting-section" aria-labelledby="context-menu-title">
      <div class="section-heading">
        <h2 id="context-menu-title">Right-click menu</h2>
        <button class="button" type="button" aria-label="Reset right-click menu" disabled={!preferences.hiddenBlockActions.length}
          onclick={() => preferences.hiddenBlockActions = []}>Reset</button>
      </div>
      <div class="settings-panel context-menu-settings" role="group" aria-labelledby="context-menu-title">
        {#each optionalBlockActions as action (action.id)}
          <label>
            <input type="checkbox" checked={!preferences.hiddenBlockActions.includes(action.id)}
              onchange={(event) => setMenuVisibility(action.id, event.currentTarget.checked)} />
            {action.label}
          </label>
        {/each}
      </div>
    </section>

    <section class="setting-section" aria-labelledby="data-title">
      <h2 id="data-title">Data</h2>
      <div class="settings-panel">
        {#if desktop}
          <div class="setting-row"><span>Backup and restore</span>
            <div class="inline-actions">
              <button class="button" type="button" disabled={!canReset || !!backupBusy} onclick={exportBackup}>Export backup…</button>
              <button class="button" type="button" disabled={!!backupBusy} onclick={event => chooseBackup(event.currentTarget)}>Restore backup…</button>
            </div>
          </div>
          <div class="setting-row"><span>Date range</span>
            <div class="inline-actions">
              <button class="button" type="button" disabled={!canReset || !!backupBusy} onclick={event => showExtra('export', event.currentTarget)}>Export date range…</button>
              <button class="button" type="button" disabled={!canReset || !!backupBusy} onclick={event => showExtra('import', event.currentTarget)}>Import date range…</button>
            </div>
          </div>
          {#if backupError}<p class="field-error setting-feedback" role="alert">{backupError}</p>{/if}
          {#if backupNotice}<p class="muted setting-feedback" role="status">{backupNotice}</p>{/if}
          <div class="setting-row"><span>Data folder</span><button class="button" type="button" onclick={showDataFolder}>Open data folder</button></div>
          {#if folderError}<p class="field-error setting-feedback" role="alert">{folderError}</p>{/if}
        {/if}
        <div class="setting-row"><span>App preferences</span>
          <button class="button" type="button" disabled={!canReset} onclick={event => requestReset(event.currentTarget)}>Reset preferences</button>
        </div>
      </div>
    </section>

    <section class="setting-section activity-library" aria-labelledby="activity-title">
      <div class="section-heading">
        <h2 id="activity-title">Saved activities</h2>
        <div class="library-actions">
          <button class="button" type="button" disabled={!canUndo} aria-label="Undo saved activity change" title="Ctrl+Z" onclick={undo}>Undo</button>
          <button class="button" type="button" disabled={!canRedo} aria-label="Redo saved activity change" title="Ctrl+Y" onclick={redo}>Redo</button>
          <button id="add-activity" class="button" type="button" onclick={() => edit()}>Add activity</button>
        </div>
      </div>
      <div class="settings-panel">
        <div class="library-tools setting-row">
          <input type="search" placeholder="Search activities" aria-label="Search saved activities" bind:value={search} />
          <label><input type="checkbox" bind:checked={showArchived} /> Show archived</label>
        </div>
        {#each activityMatches as { activity } (activity.id)}
          <div class="setting-row activity-row" class:archived={activity.archived}>
            <span class="swatch" style:background={activity.color} aria-hidden="true"></span>
            <div class="activity-name">
              <span>{activity.name}</span>
              {#if activity.archived}<span class="sr-only">Archived</span>{/if}
              <small>{activityReminders(activity)}</small>
            </div>
            <button class="button" type="button" aria-label={`Edit ${activity.name}`} onclick={() => edit(activity)}>Edit</button>
            {#if activity.archived || referencedActivities.has(activity.id)}
              <button class="button" type="button" aria-label={`${activity.archived ? 'Restore' : 'Archive'} ${activity.name}`}
                onclick={() => archive(activity)}>{activity.archived ? 'Restore' : 'Archive'}</button>
            {/if}
            <button class="button" type="button" aria-label={`Delete ${activity.name}`}
              onclick={(event) => requestDelete(activity, event.currentTarget)}>Delete</button>
          </div>
        {:else}
          <p class="muted setting-feedback">No matching activities.</p>
        {/each}
      </div>
    </section>
  </div>
</main>
