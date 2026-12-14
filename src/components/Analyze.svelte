<script lang="ts">
  import { DAY, dateLabel, timeLabel, type Block, type Schedule } from '../calendar';
  import { analyze, localNowMinute } from '../recurrence';
  import Dialog from './Dialog.svelte';

  let { schedule, clock, onRepeat, onBreak, onCancel }: {
    schedule: Schedule; clock: '12' | '24'; onRepeat: (block: Block, days?: number) => void;
    onBreak: (seriesId: string) => void; onCancel: () => void;
  } = $props();

  const now = localNowMinute();
  let suggestions = $derived(analyze(schedule, now));

  function stamp(value: number) {
    const date = dateLabel(Math.floor(value / DAY), { weekday: 'short', month: 'short', day: 'numeric' });
    return `${date} · ${timeLabel(value, clock)}`;
  }
</script>

<Dialog title="Analyze" close={onCancel}>
  {#each suggestions as suggestion}
    {@const latest = suggestion.evidence[1]}
    {@const name = schedule.activities.find(activity => activity.id === suggestion.activityId)?.name}
    <section>
      <div class="section-heading">
        <strong>{name}</strong>
        {#if suggestion.kind === 'break' && latest.seriesId}
          <button class="button" type="button" onclick={() => onBreak(latest.seriesId!)}>Break repeat</button>
        {:else}
          <button class="button" type="button" onclick={() => onRepeat(latest, suggestion.days)}>{suggestion.days === 1 ? 'Daily' : suggestion.days === 2 ? 'Every 2 days' : 'Weekly'}…</button>
        {/if}
      </div>
      {#each suggestion.evidence as block}
        <div class="muted">
          {#if suggestion.kind === 'break' && block.originalStart !== undefined}{stamp(block.originalStart)} → {/if}{stamp(block.start)}
        </div>
      {/each}
    </section>
  {:else}
    <div class="muted">No repeat suggestions right now.</div>
  {/each}
  <div class="dialog-actions">
    <button type="button" class="button" data-initial-focus onclick={onCancel}>Close</button>
  </div>
</Dialog>

<style>
  section + section { border-top: 1px solid var(--line); padding-top: 10px; margin-top: 10px; }
  .section-heading { margin-bottom: 5px; }
  strong { overflow-wrap: anywhere; }
  button { flex: none; }
  .muted { font-variant-numeric: tabular-nums; }
</style>
