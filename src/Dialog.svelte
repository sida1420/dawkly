<script lang="ts">
  import { onMount, type Snippet } from 'svelte';
  let { title, close, children }: { title: string; close: () => void; children: Snippet } = $props();
  let dialog: HTMLDialogElement;

  onMount(() => {
    dialog.showModal();
    dialog.querySelector<HTMLElement>('[data-initial-focus], input:not([type="checkbox"]), select, textarea')?.focus();
  });
</script>

<dialog bind:this={dialog} aria-labelledby="dialog-title" oncancel={(event) => { event.preventDefault(); close(); }}>
  <div class="dialog-heading">
    <h2 id="dialog-title">{title}</h2>
    <button class="icon-button close-button" type="button" aria-label="Close dialog" onclick={close}>×</button>
  </div>
  {@render children()}
</dialog>
