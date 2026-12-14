<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import Dialog from './Dialog.svelte';
  import { dateInput, dayNumber, exportRange, parseRange, planImport, type RangeFile } from '../range';
  import type { Schedule } from '../calendar';
  import { exportRangeFile, importRangeFile } from '../desktop';

  let { mode, schedule, week, close, id, complete }: {
    mode: 'import' | 'export'; schedule: Schedule; week: number; close: () => void; id: () => string;
    complete: (message: string, next?: Schedule) => void;
  } = $props();
  let from = $state(untrack(() => dateInput(week)));
  let through = $state(untrack(() => dateInput(week + 6)));
  let notes = $state(false);
  let error = $state('');
  let busy = $state(false);
  let file = $state.raw<RangeFile>();
  let preview = $derived(file && planImport(file, schedule, id));
  let valid = $derived(dayNumber(from) <= dayNumber(through));

  async function choose() {
    busy = true;
    error = '';
    try {
      const json = await importRangeFile();
      if (json === null) { close(); return; }
      file = parseRange(json);
    } catch (e) { error = String(e); }
    finally { busy = false; }
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    if (mode === 'import') {
      if (preview?.added) complete('Imported ' + preview.added + ' blocks.', preview.schedule);
      return;
    }
    if (!valid) return;
    busy = true;
    try {
      const data = exportRange(schedule, dayNumber(from), dayNumber(through), notes);
      if (await exportRangeFile(JSON.stringify(data, null, 2))) complete('Date range exported.');
    } catch (e) { error = String(e); }
    finally { busy = false; }
  }

  onMount(() => { if (mode === 'import') void choose(); });
</script>
<Dialog title={mode === 'import' ? 'Import date range' : 'Export date range'} close={() => { if (!busy) close(); }}>
  <form onsubmit={submit}>
    {#if mode === 'export'}
      <div class="form-grid">
        <label class="field">From<input type="date" required bind:value={from} /></label>
        <label class="field">Through<input type="date" required min={from} bind:value={through} /></label>
      </div>
      <label><input type="checkbox" bind:checked={notes} /> Include Notes</label>
    {:else if file && preview}
      <p>{file.from} – {file.through}</p>
      <p aria-live="polite">{preview.added} to add · {preview.skipped} exact duplicates skipped</p>
    {:else if !busy}
      <button class="button" type="button" onclick={choose}>Choose file…</button>
    {/if}
    {#if error}<p role="alert" class="field-error">{error}</p>{/if}
    <div class="dialog-actions">
      <button type="button" class="button" disabled={busy} onclick={close}>Cancel</button>
      <button type="submit" class="button primary" disabled={busy || (mode === 'import' ? !preview?.added : !valid)}>
        {mode === 'import' ? 'Import blocks' : 'Export…'}
      </button>
    </div>
  </form>
</Dialog>
