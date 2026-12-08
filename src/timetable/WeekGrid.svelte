<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { pickerWidth } from '../components/TaskPicker.svelte';
  import {
    DAY, dateAt, dateLabel, dayLayout, dayTimeLabel, dragRange, groupMoveDelta, headerDate, intervalLabel, moveRange, snapMinute, timetableScale,
    type Activity, type Block, type Interval, type Segment,
  } from '../calendar';
  import { createOverlapPlacer, DAWKLY_CARD_STYLE, type BlockPlacement } from './overlapLayout';
  import { intersectingBlockIds, selectionRect, type Point, type SelectionRect, type SelectionTarget } from './selection';

  type Gesture = {
    pointerId: number; origin: Point; pointer: Point; day: number; minute: number;
    block?: Block; dragging: boolean;
  } & (
    | { button: 0; edge?: 'start' | 'end'; group?: Block[] }
    | { button: 2; gridOrigin: Point; targets?: SelectionTarget[] }
  );
  type EditGesture = Extract<Gesture, { button: 0 }>;
  let {
    week, today, now, weekBlocks, activitiesById, selectedIds, draft, pasteTarget, snap, clock, zoom, initialMinute, expandedHours, activeRangeRatio,
    hoverEnabled, showTimes, onSelect, onSelectGroup, onDraft, onMove, onMoveGroup, onEdit, onMenu, onZoom, onFit, onScroll,
  }: {
    week: number; today: number; now: number; weekBlocks: Block[]; activitiesById: ReadonlyMap<string, Activity>;
    selectedIds: ReadonlySet<string>; draft?: Interval; pasteTarget: number | null; snap: number;
    clock: '24' | '12'; zoom: number; initialMinute: number; expandedHours?: Interval; activeRangeRatio: number; hoverEnabled: boolean;
    showTimes: boolean;
    onSelect: (block: Block | null, time?: number) => void;
    onSelectGroup: (ids: Set<string>) => void;
    onDraft: (request: Interval | number, point: Point) => void;
    onMove: (block: Block, range: Interval) => void;
    onMoveGroup: (ids: ReadonlySet<string>, delta: number) => void;
    onEdit: (block: Block) => void;
    onMenu: (block: Block | null, time: number, point: Point) => void;
    onZoom: (step: number, anchor: number) => void;
    onFit: () => void;
    onScroll: () => void;
  } = $props();

  let viewport: HTMLDivElement;
  let surface: HTMLDivElement;
  let dayHeading: HTMLDivElement;
  let viewHeight = $state(0);
  let headerHeight = $state(0);
  let surfaceWidth = $state(0);
  let initialPositionApplied = false;
  let gesture: Gesture | undefined;
  let hoverPointer = $state<Point & { label: string }>();
  let dragPreview = $state.raw<{ range: Interval; blockId?: string }>();
  let groupMove = $state.raw<{ ids: ReadonlySet<string>; delta: number }>();
  let marquee = $state.raw<{ bounds: SelectionRect; ids: Set<string> }>();
  let highlightedIds = $derived(marquee?.ids ?? selectedIds);
  let activeDraft = $derived(dragPreview?.blockId === undefined ? dragPreview?.range ?? draft : draft);
  let days = $derived(Array.from({ length: 7 }, (_, offset) => {
    const day = week + offset;
    const weekday = dateAt(day).getUTCDay();
    return { day, weekend: weekday === 0 || weekday === 6, label: dateLabel(day, { weekday: 'long', month: 'short', day: 'numeric' }) };
  }));
  let layoutBlocks = $derived.by(() => {
    if (groupMove) {
      const { ids, delta } = groupMove;
      return weekBlocks.map(block => ids.has(block.id) ? { ...block, start: block.start + delta, end: block.end + delta } : block);
    }
    const preview = dragPreview;
    if (preview?.blockId === undefined) return weekBlocks;
    return weekBlocks.map(block => block.id === preview.blockId ? { ...block, ...preview.range } : block);
  });
  let bodyHeight = $derived(Math.max(1, viewHeight - headerHeight) * zoom);
  let hourHeight = $derived(bodyHeight / 24);
  let scale = $derived(timetableScale(expandedHours, activeRangeRatio));
  let pixelRatio = $state(globalThis.devicePixelRatio || 1);
  const hours = Array.from({ length: 25 }, (_, hour) => hour);
  const interiorHours = hours.slice(1, -1);
  const resizeGripHeight = 6;
  const blockEndGap = 8;
  const blockLabelMetrics = (height: number, withTime: boolean) => {
    const padTop = withTime
      ? Math.max(0, Math.min(4, height - 27))
      : Math.max(0, Math.min(1, (height - 14) / 5)) + Math.max(0, Math.min(3, height - 19));
    const gap = withTime ? Math.max(0, Math.min(1, height - 26)) : 1;
    return { titleOffset: padTop - 4, timeOffset: padTop - 4 + (gap - 1) };
  };
  const placeBlocks = createOverlapPlacer(DAWKLY_CARD_STYLE);
  const yAt = (minute: number) => scale.fractionAt(minute) * bodyHeight;
  const minuteAt = (y: number) => scale.minuteAt(y / bodyHeight);

  // Quantize to integer track pixels so subpixel resize jitter stays inside the cluster LRU cache.
  let dayTrackWidth = $derived(surfaceWidth > 0 ? Math.max(20, Math.round(surfaceWidth / 7) - blockEndGap) : 140);

  // Memoized per-week layout: untouched by hover, selection, marquee, or now-line updates;
  // during single-block drags, placeBlocks hits its per-cluster LRU cache for every untouched day & cluster.
  type PlacedSegment = {
    segment: Segment;
    name: string;
    times: string;
    top: number;
    height: number;
    placement: BlockPlacement;
  };
  let dayColumns = $derived.by(() =>
    days.map(info => {
      const segments = dayLayout(layoutBlocks, info.day);
      const items = segments.map(segment => {
        const name = activitiesById.get(segment.block.activityId)?.name ?? 'Activity';
        const times = intervalLabel(segment.start, segment.end, clock);
        const top = yAt(segment.start);
        const bottom = yAt(segment.end);
        const height = bottom - top;
        return { id: segment.id, segment, name, times, top, bottom, height };
      });
      const placements = placeBlocks(items, dayTrackWidth, item => {
        const displayTime = showTimes && item.height >= 26;
        const { titleOffset, timeOffset } = blockLabelMetrics(item.height, displayTime);
        return {
          top: item.top,
          bottom: item.bottom,
          title: item.name,
          time: item.times,
          showTime: displayTime,
          titleOffset,
          timeOffset,
        };
      });
      const placed: PlacedSegment[] = items.map(item => ({
        segment: item.segment,
        name: item.name,
        times: item.times,
        top: item.top,
        height: item.height,
        placement: placements.get(item.segment.id) ?? { startInset: 0, endInset: 0, order: 0 },
      }));
      return { ...info, placed };
    }),
  );

  function endGripOffset(blockHeight: number) {
    // Give both marks the same device-pixel alignment without shifting their hit areas.
    const distance = blockHeight - resizeGripHeight;
    return Math.round(distance * pixelRatio) / pixelRatio - distance;
  }

  function handleResize() {
    pixelRatio = globalThis.devicePixelRatio || 1;
    if (gesture?.dragging && (gesture.button === 2 || gesture.group)) cancelGesture();
    clearHover();
  }

  onMount(() => {
    const scrollRegion = viewport;
    scrollRegion.addEventListener('wheel', zoomWheel, { passive: false });
    scrollRegion.addEventListener('keydown', zoomKey);
    return () => {
      scrollRegion.removeEventListener('wheel', zoomWheel);
      scrollRegion.removeEventListener('keydown', zoomKey);
      cancelGesture();
    };
  });
  $effect(() => { if (!hoverEnabled) clearHover(); });
  $effect(() => {
    if (initialPositionApplied || !headerHeight || viewHeight <= headerHeight) return;
    void tick().then(() => {
      if (initialPositionApplied || !viewport?.isConnected || viewport.clientHeight <= dayHeading.offsetHeight) return;
      scrollToMinute(initialMinute);
      initialPositionApplied = true;
    });
  });

  function handleScroll() {
    clearHover();
    if (gesture?.dragging && (gesture.button === 2 || gesture.group)) updatePreview(gesture);
    if (initialPositionApplied) onScroll();
  }

  export function focusBlock(id: string | null) {
    const buttons = Array.from(viewport.querySelectorAll<HTMLButtonElement>('[data-block-id]'));
    const button = buttons.find(item => item.dataset.blockId === id);
    (button ?? viewport).focus({ preventScroll: true });
  }

  export function minuteAtViewportFraction(fraction = 0.5) {
    const visibleHeight = viewport.clientHeight - dayHeading.offsetHeight;
    return visibleHeight > 0 ? minuteAt(viewport.scrollTop + fraction * visibleHeight) : DAY / 2;
  }

  export function scrollToMinute(minute: number, fraction = 0.5) {
    const visibleHeight = viewport.clientHeight - dayHeading.offsetHeight;
    viewport.scrollTop = yAt(minute) - fraction * visibleHeight;
    clearHover();
  }

  export function horizontalScroll() {
    return viewport.scrollLeft;
  }

  export async function restoreViewport(minute: number, left: number) {
    // Wait for the grid to be shown, then measure before using its time scale.
    // The client-size bindings may still reflect the hidden grid at this point.
    await tick();
    viewHeight = viewport.clientHeight;
    headerHeight = dayHeading.offsetHeight;
    surfaceWidth = surface.clientWidth;
    await tick();
    scrollToMinute(minute);
    viewport.scrollLeft = left;
  }

  function zoomWheel(event: WheelEvent) {
    if (!event.ctrlKey || !event.deltaY) return;
    event.preventDefault();
    if (gesture) return;
    const top = dayHeading.getBoundingClientRect().bottom;
    const visibleHeight = Math.max(1, viewport.clientHeight - dayHeading.offsetHeight);
    const anchor = Math.max(0, Math.min(1, (event.clientY - top) / visibleHeight));
    onZoom(event.deltaY < 0 ? 1 : -1, anchor);
  }

  function zoomKey(event: KeyboardEvent) {
    if (!event.ctrlKey || event.altKey || event.defaultPrevented || gesture) return;
    if (!['=', '+', '-', '0'].includes(event.key)) return;
    event.preventDefault();
    if (event.key === '0') onFit();
    else onZoom(event.key === '-' ? -1 : 1, 0.5);
  }

  function fitFromRuler() {
    viewport.focus({ preventScroll: true });
    onFit();
  }

  function coordinates(x: number, y: number) {
    const rect = surface.getBoundingClientRect();
    const column = Math.max(0, Math.min(6, Math.floor((x - rect.left) / (rect.width / 7))));
    const minute = minuteAt(y - rect.top);
    return { day: week + column, minute };
  }

  function begin(event: PointerEvent, day: number, segment?: Segment) {
    if ((event.button !== 0 && event.button !== 2) || !event.isPrimary || gesture) return;
    clearHover();
    const origin = { x: event.clientX, y: event.clientY };
    const { minute } = coordinates(origin.x, origin.y);
    const block = segment?.block;
    const base = { pointerId: event.pointerId, origin, pointer: origin, day, minute, block, dragging: false };
    if (event.button === 2) {
      event.preventDefault();
      viewport.focus({ preventScroll: true });
      gesture = { ...base, button: 2, gridOrigin: pointOnSurface(origin) };
      return;
    }
    const group = block && selectedIds.has(block.id) && selectedIds.size > 1
      ? weekBlocks.filter(item => selectedIds.has(item.id)) : undefined;
    const edge = group ? undefined : (event.target as HTMLElement).dataset.edge as EditGesture['edge'];
    gesture = { ...base, button: 0, edge, group };
    if (block && !group) onSelect(block);
  }

  function gestureRange(active: EditGesture) {
    const { day, minute } = coordinates(active.pointer.x, active.pointer.y);
    const { block, edge } = active;
    if (!block) return dragRange(active.day, active.minute, day, minute, snap);

    const origin = active.day * DAY + active.minute;
    const pointer = (edge ? active.day : day) * DAY + minute;
    const shifted = moveRange(block, origin, pointer, snap);
    if (edge === 'start') {
      return { start: Math.max(active.day * DAY, Math.min(block.end - 1, shifted.start)), end: block.end };
    }
    if (edge === 'end') {
      return { start: block.start, end: Math.min((active.day + 1) * DAY, Math.max(block.start + 1, shifted.end)) };
    }
    return shifted;
  }

  function pointOnSurface(point: Point): Point {
    const rect = surface.getBoundingClientRect();
    const visibleLeft = viewport.getBoundingClientRect().left;
    const rulerWidth = dayHeading.firstElementChild?.getBoundingClientRect().width ?? 0;
    const x = Math.min(visibleLeft + viewport.clientWidth, Math.max(visibleLeft + rulerWidth, point.x));
    const top = dayHeading.getBoundingClientRect().bottom;
    const y = Math.min(viewport.getBoundingClientRect().top + viewport.clientHeight, Math.max(top, point.y));
    return {
      x: Math.max(0, Math.min(rect.width, x - rect.left)),
      y: Math.max(0, Math.min(rect.height, y - rect.top)),
    };
  }

  function selectionTargets() {
    const { left: x, top: y } = surface.getBoundingClientRect();
    return Array.from(surface.querySelectorAll<HTMLElement>('[data-block-id]'), element => {
      const { left, top, right, bottom } = element.getBoundingClientRect();
      return { id: element.dataset.blockId!, bounds: { left: left - x, top: top - y, right: right - x, bottom: bottom - y } };
    });
  }

  function hover(event: PointerEvent) {
    if (!hoverEnabled || gesture || event.pointerType === 'touch') return;
    const { clientX: x, clientY: y } = event;
    const minute = snapMinute(coordinates(x, y).minute, snap);
    const label = dayTimeLabel(minute, clock).replace(/^0/, '');
    hoverPointer = { x, y, label };
  }

  function clearHover() {
    hoverPointer = undefined;
  }

  function move(event: PointerEvent) {
    const active = gesture;
    if (!active || event.pointerId !== active.pointerId) return;
    const { clientX: x, clientY: y } = event;
    if (!active.dragging) {
      if (Math.hypot(x - active.origin.x, y - active.origin.y) < 5) return;
      active.dragging = true;
      viewport.setPointerCapture(event.pointerId);
    }
    active.pointer = { x, y };
    updatePreview(active);
  }

  function updatePreview(active: Gesture) {
    if (active.button === 2) {
      const bounds = selectionRect(active.gridOrigin, pointOnSurface(active.pointer));
      active.targets ??= selectionTargets();
      marquee = { bounds, ids: intersectingBlockIds(bounds, active.targets) };
      return;
    }
    if (active.group) {
      const { day, minute } = coordinates(active.pointer.x, active.pointer.y);
      const delta = groupMoveDelta(active.group, week, active.day * DAY + active.minute, day * DAY + minute, snap);
      if (delta !== groupMove?.delta) groupMove = { ids: groupMove?.ids ?? new Set(active.group.map(block => block.id)), delta };
      return;
    }
    const range = gestureRange(active);
    if (range?.start === dragPreview?.range.start && range?.end === dragPreview?.range.end) return;
    dragPreview = range ? { range, blockId: active.block?.id } : undefined;
  }

  function release(event: PointerEvent) {
    const active = gesture;
    if (!active || event.pointerId !== active.pointerId || event.button !== active.button) return;
    active.pointer = { x: event.clientX, y: event.clientY };
    if (active.dragging) updatePreview(active);
    const selectedByMarquee = marquee?.ids;
    const moved = groupMove;
    const range = dragPreview?.range;
    cancelGesture();

    if (active.button === 2) {
      if (selectedByMarquee) onSelectGroup(selectedByMarquee);
      else onMenu(active.block ?? null, active.day * DAY + Math.min(DAY - snap, snapMinute(active.minute, snap)), active.pointer);
      return;
    }
    if (moved && active.block) {
      const anchorId = active.block.id;
      if (moved.delta) onMoveGroup(moved.ids, moved.delta);
      void tick().then(() => focusBlock(anchorId));
      return;
    }
    if (range && active.block) {
      onMove(active.block, range);
      focusBlock(active.block.id);
    } else if (range) {
      const rect = surface.getBoundingClientRect();
      const columnWidth = rect.width / 7;
      const startDay = Math.floor(range.start / DAY);
      const left = rect.left + (startDay - week) * columnWidth;
      const view = viewport.getBoundingClientRect();
      const right = left + columnWidth + 6;
      const x = right + pickerWidth <= window.innerWidth - 8 ? right : left - pickerWidth - 6;
      const y = rect.top + yAt(range.start - startDay * DAY);
      onDraft(range, { x, y: Math.max(dayHeading.getBoundingClientRect().bottom + 6, Math.min(view.bottom - 14, y)) });
    } else if (!active.dragging && !active.block) {
      onSelect(null, active.day * DAY + Math.min(DAY - snap, snapMinute(active.minute, snap)));
    }
  }

  export function hasActiveGesture() {
    return gesture !== undefined;
  }

  export function cancelGesture() {
    const previous = gesture;
    gesture = undefined;
    if (previous && viewport?.hasPointerCapture(previous.pointerId)) viewport.releasePointerCapture(previous.pointerId);
    clearHover();
    dragPreview = undefined;
    groupMove = undefined;
    marquee = undefined;
  }

  function suppressContextMenu(event: MouseEvent) {
    event.preventDefault();
    event.stopPropagation();
  }

  function blockKey(event: KeyboardEvent, day: number, segment: Segment) {
    if (event.key !== 'ContextMenu' && !(event.shiftKey && event.key === 'F10')) return;
    event.preventDefault();
    const bounds = (event.currentTarget as HTMLElement).getBoundingClientRect();
    onMenu(segment.block, day * DAY + segment.start, { x: bounds.left, y: bounds.bottom });
  }

  function gridKey(event: KeyboardEvent, day: number) {
    const create = event.key === 'Enter' || event.key === ' ';
    if (!create && event.key !== 'ContextMenu' && !(event.shiftKey && event.key === 'F10')) return;
    event.preventDefault();
    const bounds = (event.currentTarget as HTMLElement).getBoundingClientRect();
    const firstVisibleMinute = Math.ceil(minuteAt(viewport.scrollTop) / snap) * snap;
    const defaultMinute = zoom === 1 ? 8 * 60 : Math.min(DAY - snap, firstVisibleMinute);
    const time = pasteTarget !== null && Math.floor(pasteTarget / DAY) === day ? pasteTarget : day * DAY + defaultMinute;
    const point = { x: bounds.left, y: Math.max(dayHeading.getBoundingClientRect().bottom, bounds.top + yAt(time % DAY)) };
    if (create) onDraft(time, point);
    else onMenu(null, time, point);
  }
</script>

<svelte:window onpointermove={move} onpointerup={release} onpointercancel={cancelGesture} onblur={cancelGesture} onresize={handleResize} />

<div class="calendar-scroll" class:clock-12={clock === '12'} class:zoomed={zoom > 1} bind:this={viewport} bind:clientHeight={viewHeight} tabindex="-1" role="region" aria-label="Weekly timetable" oncontextmenu={suppressContextMenu} onlostpointercapture={cancelGesture} onscroll={handleScroll}
  style:--day-height="{bodyHeight}px" style:--resize-grip-height="{resizeGripHeight}px">
  <div class="calendar-sheet">
    <div class="day-head" bind:this={dayHeading} bind:offsetHeight={headerHeight}>
      <div class="gutter-head" aria-hidden="true"></div>
      {#each days as { day, weekend } (day)}
        <div class:today={day === today} class:weekend={weekend} class="day-heading" role="group"
          aria-label={dateLabel(day, { weekday: 'long', month: 'long', day: 'numeric', year: 'numeric' })} aria-current={day === today ? 'date' : undefined}>
          <span class="weekday" aria-hidden="true">{dateLabel(day, { weekday: 'short' })}</span>
          <span class="day-number" aria-hidden="true">{headerDate(day, week)}</span>
        </div>
      {/each}
    </div>
    <div class="calendar-body">
      <div class="time-gutter" title={zoom === 1 ? 'Ctrl + scroll to zoom the timeline' : undefined}>
        {#each hours as hour (hour)}
          {#if hour % (hourHeight < 28 ? 2 : 1) === 0}
            <span aria-hidden="true" style:--tick-y="{yAt(hour * 60)}px">{dayTimeLabel(hour * 60, clock)}</span>
          {/if}
        {/each}
        {#if zoom > 1}<button class="ruler-fit" aria-label="Fit full day" title="Fit full day" type="button" onclick={fitFromRuler}></button>{/if}
      </div>
      <div class="days-surface" bind:this={surface} bind:clientWidth={surfaceWidth}>
        {#each dayColumns as { day, weekend, label: dayLabel, placed } (day)}
          <div class="day-column" class:weekend={weekend}>
            <button class="day-target" type="button" aria-label="Add a block, {dayLabel}"
              onpointerenter={hover} onpointermove={hover} onpointerleave={clearHover}
              onpointerdown={(event) => begin(event, day)} onkeydown={(event) => gridKey(event, day)}></button>
            {#if pasteTarget !== null && Math.floor(pasteTarget / DAY) === day && !activeDraft}
              <span class="paste-marker" style:top="{yAt(pasteTarget % DAY)}px" aria-hidden="true"></span>
            {/if}
            {#each placed as { segment, name, times, top: blockTop, height: blockHeight, placement } (segment.id)}
              {@const block = segment.block}
              {@const label = `${name}, ${dayLabel}, ${times}`}
              {@const highlighted = highlightedIds.has(block.id)}
              {@const grouped = highlighted && highlightedIds.size > 1}
              {@const displayTime = showTimes && blockHeight >= 26}
              <button class="time-block" class:with-time={displayTime} class:selected={highlighted} class:grouped class:moving={dragPreview?.blockId === block.id || groupMove?.ids.has(block.id)}
                type="button" data-block-id={block.id} title={block.description ? `${label}\n${block.description}` : label} aria-label={label} aria-pressed={highlighted}
                style:--block-color={block.color}
                style:--block-height="{blockHeight}px"
                style:--start-inset={placement.startInset}
                style:--end-inset={placement.endInset}
                style:--block-order={placement.order}
                style:top="{blockTop}px" style:height="var(--block-height)"
                onpointerdown={(event) => begin(event, day, segment)} onclick={() => { if (!grouped) onSelect(block); }}
                ondblclick={() => onEdit(block)} onkeydown={(event) => { if (event.key === 'Enter') { event.preventDefault(); onEdit(block); } else blockKey(event, day, segment); }}>
                {#if !grouped && blockHeight >= 18 && block.start === day * DAY + segment.start}<span data-edge="start" class="resize-grip start" aria-hidden="true"></span>{/if}
                <span class="block-label">{name}</span>
                {#if displayTime}
                  <span class="block-time">{times}</span>
                {/if}
                {#if !grouped && blockHeight >= 18 && block.end === day * DAY + segment.end}
                  <span data-edge="end" class="resize-grip end" style:--grip-offset="{endGripOffset(blockHeight)}px" aria-hidden="true"></span>
                {/if}
              </button>
            {/each}
            {#if activeDraft && activeDraft.start < (day + 1) * DAY && activeDraft.end > day * DAY}
              {@const start = Math.max(0, activeDraft.start - day * DAY)}
              {@const end = Math.min(DAY, activeDraft.end - day * DAY)}
              <div class="draft-block" style:top="{yAt(start)}px" style:--draft-height="{yAt(end) - yAt(start)}px">
                {intervalLabel(start, end, clock)}
              </div>
            {/if}
            {#if day === today}
              <div class="now-line" style:top="{yAt(now)}px" title="Current time" aria-hidden="true"></div>
            {/if}
          </div>
        {/each}
        {#if marquee}
          {@const { left, top, right, bottom } = marquee.bounds}
          <div class="block-selection" aria-hidden="true" style:left="{left}px" style:top="{top}px"
            style:width="{right - left}px" style:height="{bottom - top}px"></div>
        {/if}
        <svg class="hour-lines" aria-hidden="true" shape-rendering="crispEdges" stroke-width={1 / pixelRatio}>
          {#each interiorHours as hour (hour)}
            {@const y = yAt(hour * 60)}
            <line x1="0" x2="100%" y1={y} y2={y} />
          {/each}
        </svg>
        {#if !weekBlocks.length && !activeDraft}
          <div class="empty-hint" style:top="{yAt(9 * 60)}px">
            <strong>Your week is open</strong><span>Drag on a day to schedule an activity.</span>
          </div>
        {/if}
      </div>
    </div>
  </div>
</div>

{#if hoverEnabled && hoverPointer}
  <div class="slot-time-label" style:left="{hoverPointer.x}px" style:top="{hoverPointer.y}px" aria-hidden="true">
    {hoverPointer.label}
  </div>
{/if}
