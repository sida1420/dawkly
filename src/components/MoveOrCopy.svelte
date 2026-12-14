<script lang="ts">
  import { untrack } from 'svelte';
  import { DAY, clockMinutes, timeLabel, weekOf, type Block } from '../calendar';
  import { dateInput, dayNumber } from '../range';
  import { planTransfer, type TransferMode, type TransferPlan } from '../timetable/transfer';
  import DateField from './DateField.svelte';
  import Dialog from './Dialog.svelte';
  import TimeFields from './TimeFields.svelte';

  let { sources, name, clock, resolve, firstDay, preview = $bindable(), save, close }: {
    firstDay: number;
    sources: Block[]; name: string; clock: '12'|'24'; resolve: (start: number, end: number) => Block[];
    preview: TransferPlan | null;
    save: (plan: TransferPlan) => void; close: () => void;
  } = $props();
  let mode = $state<TransferMode>('move');
  let date = $state(untrack(() => dateInput(Math.floor(sources[0].start / DAY))));
  let time = $state(untrack(() => timeLabel(sources[0].start, clock)));
  let minute = $derived(clockMinutes(time));
  let plan = $derived(minute === null ? null : planTransfer(sources, dayNumber(date) * DAY + minute, mode, resolve));
  $effect(() => { preview = plan; });
</script>

<Dialog title="Move or copy" floating {close}>
  {@const day = dayNumber(date)}
  <form class:left={day - weekOf(day, firstDay) >= 4} onsubmit={event => { event.preventDefault(); if (plan) save(plan); }}>
    <p aria-live="polite">{sources.length === 1 ? name : sources.length + ' blocks'}
      {#if plan}
        → {dateInput(Math.floor(plan.blocks[0].start / DAY))} · {timeLabel(plan.blocks[0].start, clock)}
      {:else}<span class="muted"> · Choose another date or time.</span>{/if}
    </p>
    <div class="inline-actions">
      {#each ['Move','Copy'] as action}
        <label><input type="radio" bind:group={mode} value={action.toLowerCase()} /> {action}</label>
      {/each}
    </div>
    <DateField {firstDay} label="Destination date" bind:value={date} />
    <TimeFields bind:start={time} {clock} />
    <div class="dialog-actions">
      <button class="button" type="button" onclick={close}>Cancel</button>
      <button class="button primary" type="submit" disabled={!plan}>Save</button>
    </div>
  </form>
</Dialog>
<style>
  :global(dialog.floating):has(form.left) { left: 12px; right: auto; }
</style>
