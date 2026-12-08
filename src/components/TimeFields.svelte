<script lang="ts">
  import { tick } from 'svelte';
  import { clockMinutes, timeLabel } from '../calendar';

  type Boundary = 'start' | 'end';
  let { start = $bindable(), end = $bindable(), clock, label = 'Start time', onCommit }: {
    start: string; end?: string; clock: '24' | '12'; label?: string; onCommit?: (value: string) => void;
  } = $props();

  const id = $props.id();
  const minutes = Array.from({ length: 60 }, (_, number) => number);
  const hours24 = minutes.slice(0, 24);
  const hours12 = minutes.slice(1, 13);
  const periods = [0, 12];
  const twoDigits = (value: number) => String(value).padStart(2, '0');
  let active = $state<Boundary>();
  let draft = $state<string>();
  let fields: HTMLDivElement;
  let choices = $state<HTMLDivElement>();
  let opener: HTMLButtonElement;
  let selected = $derived(clockMinutes(active === 'end' ? (end ?? start) : start) ?? 0);
  let hour = $derived(Math.floor(selected / 60));
  let minute = $derived(selected % 60);

  function write(boundary: Boundary, text: string) {
    if (boundary === 'start') start = text;
    else end = text;
  }

  function choose(hour: number, minute: number) {
    if (!active) return;
    const text = timeLabel(hour * 60 + minute, clock);
    if (onCommit) onCommit(text);
    else write(active, text);
  }

  function commitDraft() {
    if (draft === undefined) return;
    const text = draft;
    draft = undefined;
    onCommit?.(text);
  }

  function inputKey(event: KeyboardEvent) {
    if (draft === undefined) return;
    if (event.key === 'Enter') {
      event.preventDefault();
      commitDraft();
    } else if (event.key === 'Escape') {
      event.preventDefault();
      draft = undefined;
    }
  }

  function chooseHour(selectedHour: number) {
    const hourOfDay = clock === '12' ? selectedHour % 12 + (hour >= 12 ? 12 : 0) : selectedHour;
    choose(hourOfDay, minute);
  }

  async function toggle(boundary: Boundary, button: HTMLButtonElement) {
    if (active === boundary) { active = undefined; return; }
    opener = button;
    active = boundary;
    await tick();
    if (active !== boundary || !choices) return;
    const selectedOptions = choices.querySelectorAll<HTMLInputElement>('input:checked');
    for (const option of selectedOptions) option.parentElement?.scrollIntoView({ block: 'nearest' });
    selectedOptions[0]?.focus({ preventScroll: true });
  }

  function closeOnEscape(event: KeyboardEvent) {
    if (event.key !== 'Escape' || !active) return;
    event.preventDefault();
    active = undefined;
    opener.focus({ preventScroll: true });
  }

  function leave(event: FocusEvent) {
    // A radio label can briefly focus the dialog before the radio receives focus.
    const next = event.relatedTarget;
    if (next instanceof HTMLElement && next.tabIndex >= 0 && !fields.contains(next)) active = undefined;
  }

  function clickOutside(event: PointerEvent) {
    if (active && event.target instanceof Node && !fields.contains(event.target)) active = undefined;
  }
</script>

<svelte:window onpointerdown={clickOutside} />

{#snippet field(boundary: Boundary, fieldLabel: string, text: string)}
  {@const chooserLabel = end === undefined ? 'Choose time' : `Choose ${boundary} time`}
  <div class={end === undefined ? 'setting-row' : 'field'}>
    <label for={`${id}-${boundary}`}>{fieldLabel}</label>
    <div class="time-entry">
      <input id={`${id}-${boundary}`} value={draft ?? text} placeholder={clock === '12' ? '8:35 AM' : '08:35'}
        autocomplete="off" spellcheck={false} required onfocus={() => active = undefined}
        oninput={(event) => { if (onCommit) draft = event.currentTarget.value; else write(boundary, event.currentTarget.value); }}
        onblur={commitDraft} onkeydown={inputKey} />
      <button class="button time-chooser-toggle" type="button" aria-label={chooserLabel}
        aria-expanded={active === boundary} aria-controls={active === boundary ? `${id}-choices` : undefined}
        onclick={(event) => toggle(boundary, event.currentTarget)} onkeydown={closeOnEscape}>
        <span class="time-chooser-icon" aria-hidden="true"></span>
      </button>
    </div>
  </div>
{/snippet}

{#snippet options(name: string, label: string, values: number[], selectedValue: number,
  format: (value: number) => string | number, pick: (value: number) => void)}
  <div class="time-choice-column">
    <span id={`${id}-${name}-label`}>{label}</span>
    <div class="time-option-list" role="radiogroup" aria-labelledby={`${id}-${name}-label`}>
      {#each values as value (value)}
        <label class="time-option">
          <input class="sr-only" type="radio" name={`${id}-${name}`} {value} checked={value === selectedValue}
            onchange={(event) => {
              pick(value);
              event.currentTarget.parentElement?.scrollIntoView({ block: 'nearest' });
            }} onkeydown={closeOnEscape} />
          <span>{format(value)}</span>
        </label>
      {/each}
    </div>
  </div>
{/snippet}

<div class:setting-time={end === undefined} bind:this={fields} onfocusout={leave}>
  {#if end === undefined}
    {@render field('start', label, start)}
  {:else}
    <div class="form-grid">
      {@render field('start', label, start)}
      {@render field('end', 'End time', end)}
    </div>
  {/if}
  {#if active}
    <div id={`${id}-choices`} class="time-choices" role="group" aria-label={end === undefined ? 'Choose time' : `Choose ${active} time`} bind:this={choices}>
      {@render options('hour', 'Hour', clock === '12' ? hours12 : hours24,
        clock === '12' ? hour % 12 || 12 : hour, clock === '12' ? (value) => value : twoDigits, chooseHour)}
      {@render options('minute', 'Minute', minutes, minute, twoDigits, (value) => choose(hour, value))}
      {#if clock === '12'}
        {@render options('period', 'AM or PM', periods, hour >= 12 ? 12 : 0,
          (value) => value === 0 ? 'AM' : 'PM', (value) => choose(hour % 12 + value, minute))}
      {/if}
    </div>
  {/if}
</div>
