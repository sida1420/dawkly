<script lang="ts">
  import { untrack } from 'svelte';
  import { DAY, clockMinutes, editClockRange, dateLabel, timeLabel, type Block, type Schedule } from '../calendar';
  import { dateInput, dayNumber } from '../range';
  import { localNowMinute, planRepeat, repeatSettings, saveRepeat } from '../recurrence';
  import DateField from './DateField.svelte';
  import Dialog from './Dialog.svelte';
  import TimeFields from './TimeFields.svelte';

  let { schedule, block, firstDay, clock, analyzed = false, suggestionDays, onBreak, onSave, onCancel }: {
    schedule: Schedule; block: Block; firstDay: number; clock: '12' | '24'; analyzed?: boolean;
    suggestionDays?: number; onBreak: (id: string) => void;
    onSave: (value: Schedule) => void; onCancel: () => void;
  } = $props();

  const dayNames = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];
  const defaults = untrack(() => {
    const base = repeatSettings(schedule, block);
    return suggestionDays ? { ...base, unit: 'days' as const, interval: suggestionDays } : base;
  });
  let unit = $state(defaults.unit);
  let interval = $state(defaults.interval);
  let selected = $state(defaults.weekdays);
  let end = $state(untrack(() => timeLabel(defaults.minute + defaults.duration, clock)));
  let duration = $derived.by(() => {
    const range = editClockRange({start: defaults.minute, end: defaults.minute + defaults.duration}, start, end);
    return range ? range.end - range.start : 0;
  });
  let start = $state(untrack(() => timeLabel(defaults.minute, clock)));
  let useEnd = $state(defaults.untilDay !== undefined);
  let until = $state(defaults.untilDay === undefined ? '' : dateInput(defaults.untilDay));
  let now = $state(localNowMinute());

  let weekdays = $derived(Array.from({ length: 7 }, (_, i) => (firstDay + i) % 7));
  let settings = $derived({
    unit, interval, weekdays: selected, minute: clockMinutes(start) ?? -1, duration,
    untilDay: useEnd ? dayNumber(until) : undefined,
  });
  let preview = $derived(planRepeat(schedule, block, settings, firstDay, now, analyzed));
  let activityId = $derived(schedule.series?.find(rule => rule.id === block.seriesId)?.template.activityId ?? block.activityId);
  let name = $derived(schedule.activities.find(item => item.id === activityId)?.name);

  function submit(event: SubmitEvent) {
    event.preventDefault();
    now = localNowMinute();
    if (preview) onSave(saveRepeat(schedule, block, settings, firstDay, now, analyzed));
  }
</script>

<Dialog title={block.seriesId ? 'Edit repeat' : 'Repeat'} close={onCancel}>
  <form onsubmit={submit}>
    <div class="context muted">
      {name}{#if block.originalDay !== undefined} · From {dateLabel(block.originalDay, { month: 'short', day: 'numeric', year: 'numeric' })} onward{/if}
    </div>
    <div class="cadence">
      <label for="repeat-interval">Repeat every</label>
      <input id="repeat-interval" type="number" required min="1" step="1" bind:value={interval} />
      <select aria-label="Repeat unit" bind:value={unit}>
        <option value="days">Days</option>
        <option value="weeks">Weeks</option>
      </select>
    </div>
    {#if unit === 'weeks'}
      <div class="weekdays" role="group" aria-label="Repeat on">
        {#each weekdays as day (day)}
          <button type="button" class="button" aria-label={dayNames[day]}
            aria-pressed={selected.includes(day)}
            onclick={() => selected = selected.includes(day) ? selected.filter(item => item !== day) : [...selected, day]}>
            {dayNames[day].slice(0, 3)}
          </button>
        {/each}
      </div>
    {/if}
    <TimeFields bind:start bind:end {clock} />
    <label class="row">Ends
      <select bind:value={useEnd} onchange={event => {
        if (event.currentTarget.selectedIndex === 1 && !until) until = dateInput(Math.floor(Math.max(now, block.start) / DAY) + 28);
      }}>
        <option value={false}>Never</option>
        <option value={true}>On date</option>
      </select>
    </label>
    {#if useEnd}
      <DateField label="End date" bind:value={until} {firstDay} />
    {/if}
    <div class="preview" aria-live="polite">
      {#if preview}
        <span>Next starts</span>
        <div>
          {#each preview.starts as minute}
            <div>{dateLabel(Math.floor(minute / DAY), { weekday: 'short', month: 'short', day: 'numeric', year: 'numeric' })} · {timeLabel(minute, clock)}</div>
          {/each}
        </div>
      {:else}
        <span class="field-error">
          {#if unit === 'weeks' && !selected.length}Select at least one weekday.
          {:else if settings.minute < 0}Enter a valid start time.
          {:else if !Number.isInteger(interval) || interval < 1 || !Number.isInteger(duration) || duration < 1}Use positive whole numbers for the interval and duration.
          {:else}Choose a pattern and end date with a future start.{/if}
        </span>
      {/if}
    </div>
    <div class="dialog-actions">
      {#if block.seriesId}
        <button type="button" class="button danger" style="margin-right:auto" onclick={() => onBreak(block.seriesId!)}>Break repeat</button>
      {/if}
      <button type="button" class="button" onclick={onCancel}>Cancel</button>
      <button type="submit" class="button primary" disabled={!preview}>Save</button>
    </div>
  </form>
</Dialog>

<style>
  form { font-size: 13px; }
  .context { overflow-wrap: anywhere; margin-bottom: 8px; }
  .cadence { display: grid; grid-template-columns: 1fr 72px 132px; align-items: center; gap: 6px; }
  input, select { padding: 4px 7px; min-width: 0; min-height: 30px; }
  .weekdays { display: grid; grid-template-columns: repeat(7, 1fr); gap: 4px; margin: 8px 0 4px; }
  .weekdays button { padding: 4px 0; min-height: 30px; font-size: 12px; }
  .weekdays button[aria-pressed='true'] { background: var(--accent-soft); border-color: var(--accent); color: var(--accent-ink); }
  .row, form :global(.setting-row) { display: flex; align-items: center; justify-content: space-between; min-height: 36px; padding: 3px 0; }
  .row > * { width: 132px; }
  .preview { display: flex; justify-content: space-between; background: var(--surface-quiet); border-radius: 6px; padding: 7px; margin-top: 8px; line-height: 1.5; font-variant-numeric: tabular-nums; }
  .preview > div { text-align: right; }
  .dialog-actions { margin-top: 12px; }
</style>
