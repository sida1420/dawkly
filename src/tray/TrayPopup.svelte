<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { DAY, dateLabel, localDay, timeLabel } from '../calendar';
  import {
    getTraySnapshot, layoutTray, runTrayAction, watchTrayPresentation, watchTraySchedule,
    type TrayAction, type TrayPresentation, type TraySchedule,
  } from './desktop';
  import { trayStatus } from './status';

  const hoverDelay = 180;
  const flyoutId = $props.id();
  let snapshot = $state.raw<TrayPresentation['snapshot']>(null);
  let presentationId = $state(-1);
  let liveSchedule = $state.raw<TraySchedule>();
  let surface: HTMLElement;
  let panelHeight = $state(0);
  let now = $state(new Date());
  let muteOptions = $state(false);
  let muteButton = $state<HTMLButtonElement>();
  let muteFlyout = $state<HTMLDivElement>();
  let flyoutTop = $state(0);
  let hoverTimer: number | undefined;
  let error = $state('');
  let minute = $derived(localDay(now) * DAY + now.getHours() * 60 + now.getMinutes() + now.getSeconds() / 60);
  let schedule = $derived(liveSchedule ?? snapshot);
  let status = $derived(trayStatus(schedule?.blocks ?? [], minute));
  let muted = $derived(snapshot?.muted && (snapshot.muteUntil === null || snapshot.muteUntil > now.getTime()));

  onMount(() => {
    let disposed = false;
    const unlisten: (() => void)[] = [];
    const resize = () => {
      if (!snapshot) return;
      panelHeight = Math.ceil(surface.getBoundingClientRect().height);
      if (muteOptions) measureFlyout();
    };
    const observer = new ResizeObserver(resize);
    observer.observe(surface);
    async function present(value: TrayPresentation) {
      if (disposed || value.id <= presentationId) return;
      presentationId = value.id;
      closeFlyout();
      error = '';
      liveSchedule = undefined;
      panelHeight = 0;
      now = new Date();
      snapshot = value.snapshot;
      await tick();
      if (!disposed && value.id === presentationId) resize();
    }
    async function subscribe(listener: Promise<() => void>) {
      const stop = await listener;
      if (disposed) stop();
      else unlisten.push(stop);
    }
    async function load() {
      await Promise.all([
        subscribe(watchTraySchedule(value => { if (snapshot) liveSchedule = value; })),
        subscribe(watchTrayPresentation(value => { void present(value); })),
      ]);
      if (!disposed) await present(await getTraySnapshot());
    }
    void load().catch(() => { if (!disposed) void act('close'); });
    return () => {
      disposed = true;
      for (const stop of unlisten) stop();
      observer.disconnect();
      cancelHover();
    };
  });

  $effect(() => {
    if (!snapshot) return;
    const timer = window.setInterval(() => now = new Date(), 1000);
    return () => window.clearInterval(timer);
  });

  $effect(() => {
    if (snapshot && panelHeight) {
      const id = presentationId;
      void layoutTray(id, panelHeight, muteOptions)
        .catch(() => { if (id === presentationId) error = 'Could not resize the tray popup.'; });
    }
  });

  async function act(action: TrayAction) {
    cancelHover();
    error = '';
    const id = presentationId;
    try {
      const update = await runTrayAction(action);
      if (id !== presentationId) return;
      if (update && snapshot) snapshot = { ...snapshot, ...update };
      muteOptions = false;
      if (update) {
        await tick();
        muteButton?.focus({ preventScroll: true });
      }
    } catch {
      if (id === presentationId) error = 'Could not complete that action.';
    }
  }

  function cancelHover() {
    window.clearTimeout(hoverTimer);
  }

  function measureFlyout() {
    if (muteButton) flyoutTop = muteButton.getBoundingClientRect().top - surface.getBoundingClientRect().top - 4;
  }

  function hoverMute(event: PointerEvent) {
    if (event.pointerType === 'touch') return;
    cancelHover();
    if (!muteOptions) hoverTimer = window.setTimeout(openFlyout, hoverDelay);
  }

  function leaveMute(event: PointerEvent) {
    if (event.pointerType === 'touch') return;
    cancelHover();
    const target = event.relatedTarget;
    if (!muteOptions || (target instanceof Node && (muteButton?.contains(target) || muteFlyout?.contains(target)))) return;
    hoverTimer = window.setTimeout(closeFlyout, hoverDelay);
  }

  function openFlyout() {
    cancelHover();
    measureFlyout();
    muteOptions = true;
  }

  async function activateFlyout() {
    openFlyout();
    await tick();
    muteFlyout?.querySelector('button')?.focus({ preventScroll: true });
  }

  function closeFlyout() {
    cancelHover();
    muteOptions = false;
  }

  function keydown(event: KeyboardEvent) {
    const inFlyout = event.target instanceof Node && muteFlyout?.contains(event.target);
    if (event.key === 'Escape' || (inFlyout && event.key === 'ArrowLeft')) {
      event.preventDefault();
      if (muteOptions) {
        closeFlyout();
        muteButton?.focus();
      } else void act('close');
    } else if (event.target === muteButton && !muted && (event.key === 'ArrowRight' || event.key === 'ArrowDown')) {
      event.preventDefault();
      void activateFlyout();
    } else if (inFlyout && (event.key === 'ArrowDown' || event.key === 'ArrowUp')) {
      event.preventDefault();
      const options = [...(muteFlyout?.querySelectorAll('button') ?? [])];
      const index = options.findIndex(button => button === event.target);
      const step = event.key === 'ArrowDown' ? 1 : -1;
      options[(index + step + options.length) % options.length]?.focus();
    }
  }

  function nextTime(start: number) {
    const day = Math.floor(start / DAY);
    const clock = timeLabel(start, schedule?.clock);
    const today = localDay(now);
    if (day === today) return clock;
    return `${day === today + 1 ? 'Tomorrow' : dateLabel(day, { weekday: 'short', month: 'short', day: 'numeric' })} · ${clock}`;
  }
</script>

<svelte:window onkeydown={keydown} />

<main bind:this={surface} data-theme={schedule?.theme ?? 'system'} class:flyout-left={snapshot?.flyoutLeft}
  style:--panel-width={`${snapshot?.panelWidth ?? 264}px`} style:--shadow-space={`${snapshot?.shadowSpace ?? 10}px`}
  style:--flyout-offset={`${snapshot?.flyoutOffset ?? 148}px`} aria-label="Dawkly tray">
  {#if status.current || status.next}
  <section class="status" aria-label="Timetable status">
    {#if status.current}
      <p class="quiet">Current task</p>
      <div class="task">
        <strong><span class="dot" style:--activity-color={status.current.color} aria-hidden="true"></span>{status.current.name}</strong>
        <span class="quiet">{status.minutesLeft} min left</span>
      </div>
      <progress value={status.progress} max="1" aria-label="Task progress" style:--activity-color={status.current.color}></progress>
      {#if status.additional}<p class="quiet additional">+{status.additional} running</p>{/if}
    {/if}
    {#if status.next}
      <p class="next" style:--activity-color={status.next.color}><span class="next-label">Next</span> {status.next.name}{#if status.nextAdditional} +{status.nextAdditional} more{/if} · {nextTime(status.next.start)}</p>
    {/if}
  </section>
  {/if}
  <div class="actions">
    <button type="button" onclick={() => act('open')}>Open timetable</button>
    {#if muted}
      <button type="button" bind:this={muteButton} onclick={() => act('resume')}>Resume notifications</button>
    {:else}
      <button type="button" bind:this={muteButton} aria-haspopup="true" aria-expanded={muteOptions}
        aria-controls={muteOptions ? flyoutId : undefined} onpointerenter={hoverMute}
        onpointerleave={leaveMute} onclick={activateFlyout}>
        Mute notifications <span aria-hidden="true">›</span>
      </button>
      {#if muteOptions}
        <div class="mute-options" id={flyoutId} aria-label="Mute duration" role="group"
          style:--flyout-top={`${flyoutTop}px`} bind:this={muteFlyout} onpointerenter={cancelHover} onpointerleave={leaveMute}>
          <button type="button" onclick={() => act('hour')}>1 hour</button>
          <button type="button" onclick={() => act('tomorrow')}>Until tomorrow</button>
          <button type="button" onclick={() => act('untilResumed')}>Until resumed</button>
        </div>
      {/if}
    {/if}
  </div>
  <div class="quit"><button type="button" onclick={() => act('quit')}>Quit</button></div>
  {#if error}<p class="quiet error" role="alert">{error}</p>{/if}
</main>

<style>
  :global(body) { margin: 0; overflow: hidden; background: transparent; }
  main {
    color-scheme: light;
    --surface: light-dark(#f8f9f9, #171717);
    --text: light-dark(#1e2e31, #efefef);
    --quiet: light-dark(#536569, #c2c2c2);
    --line: light-dark(#dce4e3, #383838);
    --hover: light-dark(#e7ecec, #2a2a2a);
    --shadow: 0 3px 8px 1px #0004;
    position: relative;
    box-sizing: border-box;
    width: var(--panel-width);
    margin: var(--shadow-space);
    padding: 10px 7px 5px;
    border-radius: 8px;
    box-shadow: var(--shadow);
    background: var(--surface);
    color: var(--text);
    font: 13px/1.35 'Segoe UI', system-ui, sans-serif;
  }
  @media (min-width: 400px) {
    main.flyout-left { margin-left: calc(var(--shadow-space) + var(--flyout-offset)); }
  }
  main[data-theme='dark'] { color-scheme: dark; }
  @media (prefers-color-scheme: dark) {
    main[data-theme='system'] { color-scheme: dark; }
  }
  p { margin: 0; overflow-wrap: anywhere; }
  .quiet { color: var(--quiet); font-size: 12px; }
  .status { padding: 0 6px 9px; }
  .task { display: flex; align-items: baseline; justify-content: space-between; gap: 7px; margin-top: 3px; }
  .task strong { font-size: 14px; overflow-wrap: anywhere; }
  .task .quiet { flex-shrink: 0; }
  .dot { display: inline-block; width: 7px; height: 7px; margin-right: 5px; border-radius: 50%; background: var(--activity-color); }
  progress { display: block; width: 100%; height: 4px; margin-top: 8px; border: 0; border-radius: 2px; appearance: none; background: var(--hover); }
  progress::-webkit-progress-bar { background: var(--hover); border-radius: 2px; }
  progress::-webkit-progress-value { background: var(--activity-color); border-radius: 2px; }
  .additional, .status p:not(:first-child).next { margin-top: 6px; }
  .next-label { margin-right: 3px; color: color-mix(in srgb, var(--activity-color) 55%, var(--text)); }
  .actions, .quit { border-top: 1px solid var(--line); padding-top: 3px; }
  .actions:first-child { border-top: 0; padding-top: 0; }
  .quit { margin-top: 3px; }
  button {
    display: flex; align-items: center; justify-content: space-between; width: 100%; min-height: 29px;
    padding: 4px 6px; border: 0; border-radius: 4px; color: inherit; background: transparent;
    font: inherit; text-align: left;
  }
  button:hover, button:focus-visible, button[aria-expanded='true'] { background: var(--hover); }
  button:focus-visible { outline-offset: -2px; }
  .flyout-left button span { transform: rotate(180deg); }
  .mute-options {
    position: absolute;
    z-index: 1;
    top: clamp(0px, var(--flyout-top), calc(100% - 95px));
    left: calc(100% - 4px);
    box-sizing: border-box;
    width: calc(var(--flyout-offset) + 4px);
    padding: 4px;
    border-radius: 7px;
    box-shadow: var(--shadow);
    background: var(--surface);
  }
  .flyout-left .mute-options { left: calc(-1 * var(--flyout-offset)); }
  .error { margin: 4px 6px; }
</style>
