<script module lang="ts">
  export const pickerWidth = 248;
  export const pickerHeight = 204;
</script>

<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { pickerSuggestions, type Activity, type PickerOption } from '../calendar';
  let { activities, activityScores, caption, x, y, selectedName, pending = $bindable(false), onHighlight, choose, cancel }: {
    activities: Activity[]; activityScores?: ReadonlyMap<string, number>; caption?: string; x?: number; y?: number;
    selectedName?: string; pending?: boolean;
    onHighlight?: (activity: Activity | undefined) => void;
    choose: (option: PickerOption) => void; cancel?: () => void;
  } = $props();
  const pickerId = $props.id();
  let input: HTMLInputElement;
  let query = $state('');
  let open = $state(false);
  let activeIndex = $state<number>();
  let inline = $derived(selectedName !== undefined);
  let expanded = $derived(!inline || open);
  let suggestions = $derived(pickerSuggestions(activities, inline && !pending ? '' : query, activityScores));
  let options = $derived(suggestions.options);
  let active = $derived(activeIndex ?? suggestions.defaultIndex);

  $effect(() => onHighlight?.(options[active]?.activity));

  onMount(() => {
    if (!inline) input.focus({ preventScroll: true });
  });

  function openResults() {
    if (!inline || open) return;
    query = selectedName ?? '';
    activeIndex = undefined;
    open = true;
    input.select();
  }

  function updateQuery(event: Event) {
    query = (event.currentTarget as HTMLInputElement).value;
    if (inline) {
      open = true;
      pending = true;
    }
    activeIndex = undefined;
  }

  function selectOption(option: PickerOption) {
    if (inline) {
      open = false;
      pending = false;
    }
    choose(option);
  }

  async function keyboard(event: KeyboardEvent) {
    if (event.isComposing) return;
    const tabThroughOptions = event.key === 'Tab' && expanded && options.length > 0
      && !event.ctrlKey && !event.metaKey && !event.altKey;
    if (event.key === 'Escape' && expanded) {
      event.preventDefault();
      if (inline) {
        open = false;
        pending = false;
      } else cancel?.();
    } else if (event.key === 'Enter' && expanded) {
      event.preventDefault();
      if (options[active]) selectOption(options[active]);
    } else if (event.key === 'ArrowDown' || event.key === 'ArrowUp' || tabThroughOptions) {
      event.preventDefault();
      const backwards = event.key === 'ArrowUp' || (tabThroughOptions && event.shiftKey);
      if (!expanded) {
        openResults();
        activeIndex = backwards ? Math.max(0, options.length - 1) : 0;
      } else if (options.length) {
        const offset = backwards ? -1 : 1;
        activeIndex = active < 0 ? (backwards ? options.length - 1 : 0) : (active + offset + options.length) % options.length;
      }
      await tick();
      document.getElementById(`${pickerId}-result-${active}`)?.scrollIntoView({ block: 'nearest' });
    }
  }
</script>

{#snippet field()}
  <input id={pickerId} bind:this={input} value={expanded ? query : selectedName} oninput={updateQuery}
    onclick={openResults} onfocus={() => { if (inline) input.select(); }}
    onblur={() => {
      if (inline && (!pending || !options.length)) {
        open = false;
        pending = false;
      }
    }}
    onkeydown={keyboard} maxlength="60"
    placeholder="Search or create an activity" aria-label={inline ? undefined : 'Search or create an activity'} role="combobox" aria-autocomplete="list"
    aria-expanded={expanded} aria-controls={expanded ? `${pickerId}-results` : undefined}
    aria-activedescendant={expanded && options[active] ? `${pickerId}-result-${active}` : undefined} />
  {#if expanded}
    {#if !pending && !query.trim() && options.length}<div class="picker-heading">{activityScores?.size ? 'Suggested activities' : 'Recently used'}</div>{/if}
    <div class="picker-results" id="{pickerId}-results" role="listbox" aria-label="Activities">
      {#each options as option, index (`${option.kind}-${option.activity?.id ?? option.name}`)}
        <button type="button" role="option" id="{pickerId}-result-{index}" tabindex="-1" aria-selected={index === active} class:active={index === active}
          onpointerenter={() => activeIndex = index} onpointerdown={(event) => event.preventDefault()} onclick={() => selectOption(option)}>
          {#if option.activity}<span class="swatch" style:background={option.activity.color}></span>{:else}<span class="add-sign" aria-hidden="true">+</span>{/if}
          <span>{option.kind === 'create' ? `Create “${option.name}”` : option.kind === 'restore' ? `Restore “${option.name}”` : option.name}</span>
        </button>
      {:else}
        <p class="muted">Type a name to create an activity.</p>
      {/each}
    </div>
  {/if}
{/snippet}

{#if inline}
  <div class="field inline-picker">
    <label for={pickerId}>Activity</label>
    {@render field()}
  </div>
{:else}
  <div class="popover picker" data-popup role="dialog" aria-label="Choose an activity" style:left="{x}px" style:top="{y}px"
    style:--picker-width="{pickerWidth}px" style:--picker-height="{pickerHeight}px">
    <div class="picker-caption"><span>{caption}</span><button class="icon-button close-button" type="button" aria-label="Cancel activity picker" onclick={cancel}>×</button></div>
    {@render field()}
  </div>
{/if}
