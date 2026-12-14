<script lang="ts">
  import { untrack } from 'svelte';
  import type { Schedule } from '../calendar';
  import { rankedReactions } from '../annotations';

  let { schedule, current, choose, more }: {
    schedule: Schedule; current?: string; choose: (emoji: string) => void; more: (point: { x: number; y: number }) => void;
  } = $props();
  const options = untrack(() => rankedReactions(schedule));
  let index = $state(Math.max(0, options.findIndex(([icon]) => icon === untrack(() => current))));
  let buttons = $state<HTMLButtonElement[]>([]);
  export function focus() { buttons[index]?.focus(); }

  function step(event: KeyboardEvent) {
    if (event.key !== 'ArrowRight' && event.key !== 'ArrowLeft') return;
    event.preventDefault();
    index = (index + (event.key === 'ArrowRight' ? 1 : -1) + options.length) % options.length;
    focus();
  }
</script>
<div class="reactions" role="group" aria-label="Reactions">
  {#each options as [emoji, label], i (emoji)}
    <button type="button" bind:this={buttons[i]} tabindex={index === i ? 0 : -1}
      aria-label={label} aria-pressed={current === emoji} title={label}
      onkeydown={step} onclick={() => choose(emoji)}>{emoji}</button>
  {/each}
  <button type="button" aria-label="More reactions" onclick={event => {
    const rect = event.currentTarget.getBoundingClientRect();
    more({ x: rect.right, y: rect.bottom });
  }}>+</button>
</div>
<style>
  .reactions { display: flex; margin-top: 4px; padding-top: 5px; border-top: 1px solid var(--grid-line); }
  .reactions button { flex: 1; min-width: 0; padding: 3px; justify-content: center; font-size: 16px; }
  .reactions button[aria-pressed=true] { background: var(--accent-soft); box-shadow: inset 0 0 0 1px var(--accent); }
</style>
