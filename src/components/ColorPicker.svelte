<script lang="ts">
  import { tick } from 'svelte';
  import { hexToHsv, hsvToHex, parseHexColor, type HsvColor } from '../color';

  let { value = $bindable(), invalid = $bindable(false), presets, onEdit }: {
    value: string; invalid?: boolean; presets: readonly string[]; onEdit: () => void;
  } = $props();
  const id = $props.id();
  const hueTrack = 'linear-gradient(to right, #f00, #ff0, #0f0, #0ff, #00f, #f0f, #f00)';
  let expanded = $state(false);
  let hex = $state('');
  let hsv = $state<HsvColor>({ hue: 0, saturation: 0, brightness: 0 });
  let hexInput = $state<HTMLInputElement>();

  function rawHsv(color: string) {
    return hexToHsv(parseHexColor(color) ?? '#000000');
  }

  function selectPreset(color: string) {
    value = color;
    hex = color;
    hsv = rawHsv(color);
    invalid = false;
    onEdit();
  }

  async function toggle() {
    expanded = !expanded;
    if (!expanded) {
      if (invalid) onEdit();
      invalid = false;
      return;
    }
    hex = value;
    hsv = rawHsv(value);
    await tick();
    hexInput?.focus({ preventScroll: true });
  }

  function typeHex(text: string) {
    hex = text;
    const color = parseHexColor(text);
    invalid = color === null;
    if (color) {
      value = color;
      hsv = hexToHsv(color);
    }
  }

  function tune(channel: keyof HsvColor, amount: number) {
    hsv = { ...hsv, [channel]: amount };
    value = hsvToHex(hsv);
    hex = value;
    invalid = false;
  }
</script>

{#snippet slider(label: string, channel: keyof HsvColor, max: number, track: string)}
  <label class="color-channel">{label}
    <input type="range" min="0" {max} value={Math.round(hsv[channel])} style:--channel-track={track}
      oninput={(event) => tune(channel, event.currentTarget.valueAsNumber)} />
  </label>
{/snippet}

<div class="color-options" role="group" aria-label="Colors">
  {#each presets as color (color)}
    <button class="color-choice" type="button" style:background={color} aria-label="Color {color}" aria-pressed={value === color}
      data-initial-focus={value === color ? '' : undefined} onclick={() => selectPreset(color)}></button>
  {/each}
  <button class="button custom-color" type="button" aria-expanded={expanded} aria-controls={expanded ? id : undefined}
    data-initial-focus={!presets.includes(value) ? '' : undefined} onclick={toggle}>
    <span class="swatch" style:background={value} aria-hidden="true"></span> Custom
  </button>
</div>

{#if expanded}
  <div class="custom-color-panel" {id} role="group" aria-label="Custom color">
    <label class="color-channel hex-color">Hex
      <input bind:this={hexInput} value={hex} autocomplete="off" spellcheck={false} aria-invalid={invalid || undefined}
        oninput={(event) => typeHex(event.currentTarget.value)} />
    </label>
    {@render slider('Hue', 'hue', 360, hueTrack)}
    {@render slider('Saturation', 'saturation', 100,
      `linear-gradient(to right, ${hsvToHex({ ...hsv, saturation: 0 })}, ${hsvToHex({ ...hsv, saturation: 100 })})`)}
    {@render slider('Brightness', 'brightness', 100,
      `linear-gradient(to right, #000, ${hsvToHex({ ...hsv, brightness: 100 })})`)}
  </div>
{/if}
