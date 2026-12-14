<script lang="ts">
  import { onMount, tick } from 'svelte';
  import type { Schedule } from '../calendar';
  import { emojiGroups, categories } from '../emoji';

  let { schedule, current, choose, close }: {
    schedule: Schedule; current?: string; choose: (value: string) => void; close: () => void;
  } = $props();
  let search: HTMLInputElement;
  let results: HTMLDivElement;
  let query = $state('');
  let category = $state(0);
  const columns = 8;
  const rowHeight = 30;
  const visibleRows = 5;
  const overscan = 2;
  let topRow = $state(0);

  function resetResults() {
    results.scrollTop = 0;
    topRow = 0;
  }

  function scrollResults() {
    topRow = Math.floor(results.scrollTop / rowHeight);
  }

  const groups = $derived(emojiGroups(schedule.reactionChoices ?? [], category, query));

  // The last group is the only long grid. Its heading and optional recent row
  // occupy up to three rows above it. Keep a small buffer on either side.
  const start = $derived(Math.max(0, topRow - overscan - (groups.length > 1 ? 3 : 1)));
  const end = $derived(topRow + visibleRows + overscan);

  onMount(() => search.focus({ preventScroll: true }));

  function navigate(event: KeyboardEvent) {
    if (event.isComposing) return;
    const buttons = [...results.querySelectorAll('button')];
    if (event.target === search) {
      if (event.key !== 'ArrowDown' && !(event.key === 'Enter' && query.trim())) return;
      resetResults();
      void tick().then(() => {
        const first = results?.querySelector('button');
        if (event.key === 'Enter') first?.click();
        else first?.focus();
      });
    } else {
      const index = buttons.findIndex(b => b === event.target);
      const step = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -columns, ArrowDown: columns }[event.key];
      if (!step || index < 0) return;
      if (index + step < 0) search.focus();
      else buttons[index + step]?.focus();
    }
    event.preventDefault();
  }
</script>

<div class="emote-search">
  <input type="search" placeholder="Search emoji" aria-label="Search emoji" bind:this={search}
    bind:value={query} oninput={resetResults} onkeydown={navigate} />
  {#if current}<button type="button" onclick={() => choose(current)}>Remove</button>{/if}
</div>
<div class="categories" role="group" aria-label="Categories">
  {#each categories as [label, icon], index}
    <button type="button" aria-label={label} title={label} aria-pressed={category === index && !query.trim()}
      onclick={() => { category = index; query = ''; resetResults(); }}>{icon}</button>
  {/each}
</div>
<div class="results" bind:this={results} onscroll={scrollResults} style:--row-height="{rowHeight}px" style:--columns={columns}>
  {#each groups as group, index}
    {@const offset = index === groups.length - 1 ? start : 0}
    <div class="heading">{group.label}</div>
    <div class="choices" style:padding-top="{offset * rowHeight}px" style:min-height="{Math.ceil(group.items.length / columns) * rowHeight}px">
      {#each group.items.slice(offset * columns, end * columns) as item (item.icon)}
        <button type="button" aria-label={item.name} title={item.name} aria-pressed={item.icon === current}
          onkeydown={navigate} onclick={() => item.icon === current ? close() : choose(item.icon)}>{item.icon}</button>
      {/each}
    </div>
  {/each}
</div>

<style>
  .emote-search { display: flex; gap: 5px; }
  input { flex: 1; min-width: 0; padding: 4px 8px; font-size: 13px; height: 29px; }
  button { color: inherit; background: transparent; border: 0; border-radius: 6px; padding: 0; min-width: 0; }
  button:hover, button[aria-pressed=true] { background: var(--accent-soft); }
  .emote-search button { padding-inline: 6px; font-size: 12px; }
  .categories, .choices { display: grid; }
  .choices { grid-template-columns: repeat(var(--columns), 1fr); align-content: start; }
  .categories { grid-template-columns: repeat(9, 1fr); margin: 5px 0; }
  .categories button { height: 27px; font-size: 14px; }
  .results { height: 136px; overflow-y: auto; scrollbar-width: thin; overscroll-behavior: contain; }
  .choices button { height: var(--row-height); font-size: 17px; }
  .heading { font-size: 12px; padding: 2px 5px 4px; color: var(--secondary); }
</style>
