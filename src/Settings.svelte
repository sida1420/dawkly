<script lang="ts">
  import { alertModes, type Activity, type ReminderEvent, type ReminderSound, type SoundOption } from './calendar';
  import { optionalBlockActions, type OptionalBlockAction, type Preferences } from './preferences';

  let {
    preferences = $bindable(), activities, referencedActivities, sounds, edit, archive, requestDelete,
    canUndo, canRedo, undo, redo, preview, importSound, back,
  }: {
    preferences: Preferences;
    activities: Activity[];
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
  } = $props();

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
  let activitiesShown = $derived(activities.filter(activity => (showArchived || !activity.archived) && activity.name.toLowerCase().includes(search.trim().toLowerCase())));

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
</script>

<main class="settings-view" aria-labelledby="settings-title">
  <header class="settings-header">
    <div class="settings-heading">
      <button class="icon-button" type="button" aria-label="Back to timetable" title="Back to timetable" onclick={back}>←</button>
      <h1 id="settings-title">Settings</h1>
    </div>
  </header>
  <div class="settings-inner">
    <section class="setting-section" aria-labelledby="timetable-title">
      <h2 id="timetable-title">Timetable</h2>
      <div class="settings-panel">
        <label class="setting-row">Theme <select bind:value={preferences.theme}><option value="system">System</option><option value="light">Light</option><option value="dark">Dark</option></select></label>
        <label class="setting-row">First day of the week <select bind:value={preferences.firstDay}><option value={1}>Monday</option><option value={0}>Sunday</option></select></label>
        <label class="setting-row">Time format <select bind:value={preferences.clock}><option value="24">24-hour</option><option value="12">12-hour</option></select></label>
        <label class="setting-row">Snap interval <select bind:value={preferences.snap}>{#each [5, 10, 15, 30, 60] as minutes (minutes)}<option value={minutes}>{minutes} minutes</option>{/each}</select></label>
        <label class="setting-row">Times on blocks <input class="switch" type="checkbox" bind:checked={preferences.blockTimes} /></label>
      </div>
    </section>

    <section class="setting-section" aria-labelledby="notifications-title">
      <h2 id="notifications-title">Reminders</h2>
      <div class="settings-panel">
        <label class="setting-row">Activity reminders <input class="switch" type="checkbox" bind:checked={preferences.notifications} /></label>
        {#if preferences.notifications}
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
                  disabled={!audible || config.sound === 'silent'} onclick={() => preview(config.sound)}>Play</button>
              </div>
            </div>
            {#if event.id === 'before' && config.mode !== 'off'}
              <label class="setting-row">Minutes before the block <input type="number" min="1" max="120" bind:value={preferences.advanceMinutes} /></label>
            {/if}
          {/each}
        {/if}
      </div>
    </section>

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
        {#each activitiesShown as activity (activity.id)}
          <div class="setting-row activity-row">
            <span class="swatch" style:background={activity.color} aria-hidden="true"></span>
            <div class="activity-name">
              <span>{activity.name}{activity.archived ? ' (archived)' : ''}</span>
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
