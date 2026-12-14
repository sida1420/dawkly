<script lang="ts">
  import { onMount, type Snippet } from 'svelte';
  let { title, close, children, floating = false }: { title: string; floating?: boolean; close: () => void; children: Snippet } = $props();
  let dialog: HTMLDialogElement;

  let offset = $state<{x: number; y: number}>();
  function drag(event: PointerEvent) {
    if (!floating || event.button || (event.target as Element).closest('button')) return;
    const rect = dialog.getBoundingClientRect();
    const x = event.clientX - rect.x, y = event.clientY - rect.y;
    const handle = event.currentTarget as HTMLElement;
    handle.setPointerCapture(event.pointerId);
    handle.onpointermove = move => {
      offset = { x: Math.max(0, Math.min(innerWidth - rect.width, move.clientX - x)),
        y: Math.max(0, Math.min(innerHeight - rect.height, move.clientY - y)) };
    };
    handle.onlostpointercapture = () => handle.onpointermove = null;
  }
  onMount(() => {
    dialog.showModal();
    dialog.querySelector<HTMLElement>('[data-initial-focus], input:not([type="checkbox"]), select, textarea')?.focus();
  });
</script>

<dialog bind:this={dialog} class:floating style:left={offset ? offset.x + 'px' : undefined} style:top={offset ? offset.y + 'px' : undefined} aria-labelledby="dialog-title" oncancel={(event) => { event.preventDefault(); close(); }}>
  <div class="dialog-heading" role="group" onpointerdown={drag}>
    <h2 id="dialog-title">{title}</h2>
    <button class="icon-button close-button" type="button" aria-label="Close dialog" onclick={close}>×</button>
  </div>
  {@render children()}
</dialog>
<style>
  .floating { margin: 0; left: auto; right: 12px; top: 45px; bottom: auto; max-height: calc(100dvh - 55px); }
  .floating::backdrop { background: transparent; }
  .floating .dialog-heading { cursor: move; touch-action: none; user-select: none; }
</style>
