<script lang="ts">
  import { descriptionParts } from '../annotations';
  let { text, open, tabbable = true }: { text: string; open: (url: string) => void; tabbable?: boolean } = $props();
</script>

{#each descriptionParts(text) as part}
  {#if part.url}
    <a href={part.url} tabindex={tabbable ? 0 : -1} rel="noopener noreferrer" onclick={event => {
      event.preventDefault();
      if (event.detail < 2) open(part.url!);
    }}>{part.text}</a>
  {:else}{part.text}{/if}
{/each}

<style>
  a { color: inherit; text-decoration: underline; text-underline-offset: 2px; }
</style>
