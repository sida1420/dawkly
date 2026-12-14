<script lang="ts">
  import { reference } from '../commands';
  import { tick } from 'svelte';
  const groups = Object.entries(reference);
  let active = $state(0);
  let tabs: HTMLButtonElement[] = [];
  import Dialog from './Dialog.svelte';
  let { close }: {close: () => void} = $props();
</script>
<Dialog title="Keyboard shortcuts" {close}>
  <div role="tablist" aria-label="Shortcut groups">
    {#each groups as [heading], i}
      <button type="button" role="tab" aria-selected={active === i} bind:this={tabs[i]} tabindex={active === i ? 0 : -1}
        onclick={() => active = i} onkeydown={event => {
          if (!['ArrowRight','ArrowLeft'].includes(event.key)) return;
          event.preventDefault();
          active = (active + (event.key === 'ArrowRight' ? 1 : -1) + groups.length) % groups.length;
          void tick().then(() => tabs[active].focus());
        }}>{heading}</button>
    {/each}
  </div>
  {#key active}
  <div role="tabpanel" aria-label={groups[active][0]} tabindex="0">
    {#each groups[active][1] as [keys, label]}
      <div class="shortcut"><span>{label}</span><kbd>{keys.replace('ArrowLeft','←').replace('ArrowRight','→')}</kbd></div>
    {/each}
  </div>
  {/key}
</Dialog>
<style>
  :global(dialog:has([aria-label="Shortcut groups"])) { width: min(570px, 94vw); }
  [role=tablist] { display: flex; gap: 4px; flex-wrap: wrap; margin-bottom: 8px; }
  button { padding: 6px 9px; border: 0; background: transparent; border-radius: 5px; font-size: 12px; color: var(--secondary); }
  button[aria-selected=true], button:hover { background: var(--accent-soft); color: var(--accent-ink); }
  [role=tabpanel] { height: min(400px, 59dvh); overflow: auto; }
  .shortcut { display: flex; justify-content: space-between; align-items: center; padding: 7px 9px; gap: 10px; font-size: 13px; }
  .shortcut:nth-child(odd) { background: var(--surface-quiet); border-radius: 6px; }
  kbd { border: 1px solid var(--line); padding: 2px 6px; border-radius: 5px; background: var(--surface); font: inherit; font-size: 12px; }
</style>
