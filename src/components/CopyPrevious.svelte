<script lang="ts">
  import { untrack } from 'svelte';
  import Dialog from './Dialog.svelte';
  import { copyWeek, dateLabel, weekLabel, type Activity, type Block } from '../calendar';
  let { week, blocks, activities, preview = $bindable(), save, close }: {
    week: number; blocks: Block[]; activities: Activity[];
    preview: Omit<Block, 'id'>[];
    save: (activities: string[], days: number[]) => void; close: () => void;
  } = $props();
  const days = untrack(() => Array.from({ length: 7 }, (_, i) => week - 7 + i));
  let selected = $state(untrack(() => activities.map(item => item.id)));
  let checked = $state([...days]);
  let plan = $derived(copyWeek(blocks, week, new Set(selected), new Set(checked)));
  $effect(() => { preview = plan.additions; });
</script>

<Dialog title="Copy previous week" floating {close}>
  <dl class="copy-dates"><dt>From</dt><dd>{weekLabel(week - 7)}</dd><dt>To</dt><dd>{weekLabel(week)}</dd></dl>
  <div class="days" role="group" aria-label="Source days">
    {#each days as day}
      <label><input type="checkbox" value={day} bind:group={checked} /> {dateLabel(day, {weekday: 'short'})}</label>
    {/each}
  </div>
  <div class="checklist" role="group" aria-label="Activities">
    {#each activities as activity (activity.id)}
      <label><input type="checkbox" value={activity.id} bind:group={selected} /><span class="swatch" style:background={activity.color}></span>{activity.name}</label>
    {:else}<p class="muted">There are no blocks to copy.</p>{/each}
  </div>
  <p class="copy-summary" aria-live="polite">{plan.additions.length} to add · {plan.skipped} exact duplicates skipped</p>
  <div class="dialog-actions">
    <button class="button" type="button" onclick={close}>Cancel</button>
    <button class="button primary" type="button" disabled={!plan.additions.length} onclick={() => save(selected, checked)}>Copy blocks</button>
  </div>
</Dialog>
<style>
  .days { display: flex; justify-content: space-between; font-size: 12px; }
  .days label { display: grid; justify-items: center; gap: 4px; }
  .checklist { grid-template-columns: 1fr 1fr; overflow-wrap: anywhere; max-height: min(30dvh, calc(100dvh - 330px)); overflow-y: auto; }
</style>
