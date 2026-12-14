<script lang="ts">
  import { tick } from 'svelte';
  import type { Block } from '../calendar';
  import { noteExcerpt } from '../timetable/gridInput';

  let { block, name, tab, enabled, layout, save, changeReaction }: {
    block: Block; name: string; tab: boolean; enabled: boolean;
    layout: { corner: number; sharedCorner: boolean; noteWidth: number; noteHeight: number };
    save: (text: string) => void;
    changeReaction: (point: { x: number; y: number }) => void;
  } = $props();

  let trigger: HTMLButtonElement;
  let field = $state<HTMLTextAreaElement>();
  let dismissed = false;
  let open = $state(false);
  let editing = $state(false);
  let value = $state('');
  const excerpt = $derived(noteExcerpt(block.note ?? '').replace(/\s+/gu, ' '));
  const available = $derived(layout.noteWidth - (layout.sharedCorner ? 20 : 0));
  const lines = $derived(Math.floor((layout.noteHeight - 9) / 14));
  const preview = $derived(excerpt && available >= 36 && lines > 0);

  $effect(() => { if (!enabled && open) finish(true); });

  function finish(commit = false) {
    const changed = editing && commit && value.trim() !== (block.note ?? '');
    dismissed = !!trigger.parentElement?.querySelector(':hover');
    editing = open = false;
    if (changed) save(value.trim());
  }

  async function edit() {
    if (!enabled || editing) return;
    value = block.note ?? '';
    editing = open = true;
    await tick();
    field?.focus({ preventScroll: true });
    field?.setSelectionRange(value.length, value.length);
  }

  function leave() {
    dismissed = false;
    if (!editing && document.activeElement !== trigger) open = false;
  }

  // The trigger stays in flow. Only its expanded surface enters the top layer.
  function overlay(node: HTMLElement) {
    const box = trigger.getBoundingClientRect();
    const anchor = trigger.parentElement!;
    const shared = layout.sharedCorner;
    // Grow into the block's free space first, then past its right edge.
    const room = Math.max(0, available - box.width);
    const minimum = Math.max(box.width, 84);
    const limit = window.innerWidth - 5;
    const left = Math.max(5, Math.min(box.left - room, limit - minimum));
    node.style.minWidth = (editing ? minimum : box.width) + 'px';
    node.style.minHeight = box.height + 3 + 'px';
    node.style.maxWidth = Math.min(Math.max(232, box.width), limit - left) + 'px';
    node.showPopover();
    function position() {
      const x = Math.max(left, box.right - node.getBoundingClientRect().width);
      node.style.left = x + 'px';
      if (shared) anchor.style.setProperty('--push', Math.min(room, box.left - x) + 'px');
      node.style.top = Math.max(5, Math.min(box.top, window.innerHeight - node.offsetHeight - 7)) + 'px';
    }
    position();
    const observer = new ResizeObserver(position);
    observer.observe(node);
    function escape(event: KeyboardEvent) {
      if (event.key !== 'Escape' || event.isComposing) return;
      event.preventDefault();
      event.stopPropagation();
      finish();
      trigger.blur();
    }
    function dismiss(event: Event) {
      if (event.target !== field && event.target !== node) finish(true);
    }
    function outside(event: PointerEvent) {
      if (!node.contains(event.target as Node)) finish(true);
    }
    window.addEventListener('pointerdown', outside, true);
    window.addEventListener('keydown', escape, true);
    window.addEventListener('resize', dismiss);
    window.addEventListener('scroll', dismiss, true);
    return { destroy() {
      anchor.style.removeProperty('--push');
      observer.disconnect();
      window.removeEventListener('pointerdown', outside, true);
      window.removeEventListener('keydown', escape, true);
      window.removeEventListener('resize', dismiss);
      window.removeEventListener('scroll', dismiss, true);
    } };
  }
</script>

<div class="note-anchor" class:shared={layout.sharedCorner} class:empty={!excerpt && !open}
  style:right="{layout.corner + 3}px" style:max-width="{preview ? available : 18}px"
  onpointerleave={leave} role="presentation">
  <button type="button" class="note-bubble" class:preview class:concealed={open}
    bind:this={trigger} data-note-id={block.id} tabindex={tab ? 0 : -1} aria-label={'Note for ' + name}
    onpointermove={event => { if (!dismissed && enabled && excerpt && !event.buttons && !(document.activeElement instanceof HTMLTextAreaElement)) open = true; }}
    onpointerdown={event => { if (event.pointerType === 'mouse') event.preventDefault(); }}
    onfocus={() => { if (enabled && excerpt) open = true; }}
    onblur={() => { if (!editing) open = false; }}
    onclick={event => { if (!event.detail || event instanceof PointerEvent && event.pointerType === 'touch') edit(); }}
    ondblclick={edit}>
    {#if preview}<span style:-webkit-line-clamp={lines}>{excerpt}</span>{/if}
  </button>
  {#if open && enabled}
    <div class="surface" popover="manual" use:overlay>
      {#if editing}
        <textarea bind:this={field} aria-label="Note" rows="1" bind:value
          onblur={() => finish(true)}
          onkeydown={event => {
            if (event.key === 'Enter' && !event.shiftKey && !event.isComposing) {
              event.preventDefault();
              finish(true);
            }
          }}></textarea>
      {:else}
        <button class="read" type="button" tabindex="-1" onpointerdown={event => event.preventDefault()}
          onclick={event => { if (event instanceof PointerEvent && event.pointerType === 'touch') edit(); }} ondblclick={edit}>{block.note}</button>
      {/if}
    </div>
  {/if}
  {#if block.reaction && layout.sharedCorner}
    {@render reaction()}
  {/if}
</div>
{#if block.reaction && !layout.sharedCorner}
  {@render reaction()}
{/if}

{#snippet reaction()}
  <button class="card-reaction" type="button" aria-label={'Change reaction ' + block.reaction}
    tabindex={tab ? 0 : -1} onclick={event => {
      if (event.detail === 1) return;
      const rect = event.currentTarget.getBoundingClientRect();
      changeReaction({ x: rect.right, y: rect.bottom });
    }}>{block.reaction}</button>
{/snippet}

<style>
  .note-anchor, .card-reaction {
    position: absolute; z-index: 3; pointer-events: auto;
    --inset: clamp(0px, (var(--block-height) - 20px) / 2, 3px);
  }
  .note-anchor { z-index: 4; top: var(--inset); width: max-content; }
  .card-reaction {
    display: grid; place-items: center; right: 3px; bottom: var(--inset);
    width: 17px; height: min(17px, var(--block-height)); padding: 0; border: 0;
    background: transparent; font-size: 13px; line-height: 1;
  }
  /* Center the reaction on the first line even when the note wraps. */
  .shared .card-reaction {
    top: 0; right: calc(100% + 3px + var(--push, 0px));
    height: 18px;
  }
  .shared:has(.surface) .card-reaction { height: 24px; }
  :global(.card-frame:not(:hover,:focus-within)) .empty .card-reaction { right: 0; }
  :global(.card-frame:not(:hover,:focus-within)) .empty { pointer-events: none; }
  :global(.card-frame:not(:hover,:focus-within)) .empty .note-bubble, .concealed { opacity: 0; }
  .surface, .note-bubble {
    --paper: color-mix(in srgb, var(--block-color) 19%, white);
    background: var(--paper); color: #152637; border: none; border-radius: 11px;
    margin: 0; padding: 0; text-align: left; cursor: default; overflow: visible;
    font: 12px/14px "Segoe UI", sans-serif;
  }
  .note-bubble { position: relative; display: block; width: 18px; height: 18px; }
  .note-bubble.preview { width: 100%; height: auto; padding: 2px 7px; }
  .preview span { display: -webkit-box; -webkit-box-orient: vertical; overflow: hidden; overflow-wrap: anywhere; }
  .surface::after, .note-bubble::after {
    content: ''; position: absolute; bottom: -2px; right: 2px; width: 7px; height: 6px;
    background: var(--paper); clip-path: polygon(0 40%, 75% 0, 100% 100%);
  }
  .surface {
    position: fixed; inset: auto; width: max-content; height: auto;
    box-shadow: 0 3px 12px #0003; pointer-events: auto;
  }
  .surface:popover-open { display: grid; grid-template-columns: minmax(0, 1fr); }
  .surface textarea:focus-visible { outline: none; }
  .read, textarea {
    padding: 5px 8px; min-width: 0; max-width: 100%; margin: 0; background: transparent;
    color: inherit; font: inherit; border: none; text-align: left; white-space: pre-wrap;
    overflow-wrap: anywhere; overflow: hidden; cursor: default;
  }
  textarea { field-sizing: content; min-width: min(84px, 100%); width: auto; resize: none; outline: none; cursor: text; user-select: text; }
</style>
