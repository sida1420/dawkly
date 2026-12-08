<script lang="ts">
  import { alertModes, type Alerts, type ReminderSound, type SoundOption } from '../calendar';
  let { alerts = $bindable(), sounds, defaultSound, preview, desktop }: {
    alerts: Alerts; sounds: SoundOption[]; defaultSound: ReminderSound; preview: (sound: ReminderSound) => void; desktop: boolean;
  } = $props();
  let previewChoice = $derived(alerts.sound === 'default' ? defaultSound : alerts.sound);
</script>

{#snippet delivery(field: 'before' | 'start' | 'end', label: string)}
  <label class="field">{label}
    <select aria-label={label} bind:value={alerts[field]}>
      <option value="default">Use app default</option>
      {#each alertModes as mode (mode.id)}<option value={mode.id}>{mode.name}</option>{/each}
    </select>
  </label>
{/snippet}

{@render delivery('start', 'Start reminder')}
<div class="sound-row">
  <label class="field">Alert sound
    <select bind:value={alerts.sound}>
      <option value="default">Use app default</option>
      {#each sounds as sound (sound.id)}<option value={sound.id}>{sound.name}</option>{/each}
    </select>
  </label>
  <button class="button" type="button" disabled={previewChoice === 'silent' || (!desktop && previewChoice === 'windows-default')}
    onclick={() => preview(previewChoice)}>Play</button>
</div>
<details open={alerts.before !== 'default' || alerts.end !== 'default'}>
  <summary>Other reminders</summary>
  <div class="additional-reminders">
    {@render delivery('before', 'Before the block')}
    {@render delivery('end', 'When the block ends')}
  </div>
</details>
