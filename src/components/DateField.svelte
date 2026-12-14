<script lang="ts">
  import { untrack, tick } from 'svelte';
  import { dateAt, dateLabel, localDay, weekOf } from '../calendar';
  import { dateInput, dayNumber } from '../range';

  let { value = $bindable(), label, firstDay = 1 }: {value: string; label: string; firstDay?: number} = $props();
  const date = () => Number.isFinite(dayNumber(value)) ? dayNumber(value) : localDay();
  let cursor = $state(untrack(date));
  let month = $derived(cursor - dateAt(cursor).getUTCDate() + 1);
  let start = $derived(weekOf(month, firstDay));
  let picker: HTMLDivElement;
  let button: HTMLButtonElement;
  let left = $state(0), top = $state(0);

  async function show() {
    const bounds = button.getBoundingClientRect();
    left = Math.max(6, Math.min(bounds.right - 252, innerWidth - 258));
    top = Math.max(6, Math.min(bounds.bottom + 4, innerHeight - 274));
    cursor = date();
    picker.showPopover();
    await focusDay();
  }
  async function focusDay() {
    await tick();
    picker.querySelector<HTMLButtonElement>('[tabindex="0"]')?.focus({ preventScroll: true });
  }
  function choose(day: number) {
    value = dateInput(day);
    picker.hidePopover();
    button.focus();
  }
  function step(event: KeyboardEvent) {
    const delta = {ArrowLeft:-1,ArrowRight:1,ArrowDown:7,ArrowUp:-7}[event.key];
    if (!delta) return;
    event.preventDefault();
    cursor += delta;
    void focusDay();
  }
</script>

<div class="date-field">
  <span>{label}</span>
  <button class="button" type="button" aria-label={label} bind:this={button} onclick={show}>
    {value ? dateLabel(date(), { day: 'numeric', month: 'short', year: 'numeric' }) : 'Choose date'} ▾
  </button>
  <div popover="auto" class="calendar" bind:this={picker} style:left="{left}px" style:top="{top}px">
    <header>
      <button type="button" aria-label="Previous month" onclick={() => cursor = month - 1}>‹</button>
      {dateLabel(month, {month:'long',year:'numeric'})}
      <button type="button" aria-label="Next month" onclick={() => cursor = month + 31}>›</button>
    </header>
    <div class="dates">
      {#each Array(7) as _, index}
        <span>{dateLabel(start + index, {weekday:'short'})}</span>
      {/each}
      {#each Array(42) as _, index}
        {@const day = start + index}
        <button type="button" class:muted={dateAt(month).getUTCMonth() !== dateAt(day).getUTCMonth()}
          tabindex={cursor === day ? 0 : -1} aria-label={dateInput(day)} aria-pressed={value === dateInput(day)}
          onkeydown={step} onclick={() => choose(day)}>{dateAt(day).getUTCDate()}</button>
      {/each}
    </div>
  </div>
</div>

<style>
  .date-field, header { display:flex; align-items:center; justify-content:space-between; gap:8px; margin-block:5px; }
  .calendar { position:fixed; inset:auto; margin:0; width:252px; border:1px solid var(--line); padding:10px; background:var(--surface); color:var(--text); border-radius:12px; box-shadow:var(--shadow); }
  .dates { display:grid; grid-template-columns:repeat(7,1fr); text-align:center; gap:2px; }
  .dates span { font-size:11px; line-height:22px; color:var(--secondary); }
  .calendar button { height:28px; min-width:26px; border:none; border-radius:6px; font-size:13px; background:transparent; }
  .calendar button:hover, .calendar button[aria-pressed=true] { background:var(--accent-soft); color:var(--accent-ink); }
  header button { font-size:18px; }
</style>
