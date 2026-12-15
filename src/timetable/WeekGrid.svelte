<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { pickerWidth } from '../components/TaskPicker.svelte';
  import NoteEditor from '../components/NoteEditor.svelte';
  import Description from '../components/Description.svelte';
  import { firstLink } from '../annotations';
  import { zoomLevels } from '../preferences';
  import { nextStart } from '../tray/status';
  import {
    DAY, dateAt, dateLabel, daySegments, dayTimeLabel, headerDate, intervalLabel, snapMinute, timetableScale,
    type Activity, type Block, type Interval, type Segment,
  } from '../calendar';
  import { createOverlapPlacer, type BlockPlacement } from './overlapLayout';
  import { intersectingBlockIds, selectionRect, type Point, type SelectionRect, type SelectionTarget } from './selection';
  import { dragMode, planTransfer, type TransferMode, type TransferPlan } from './transfer';
  import { countdown, dragInterval, durationText, fineAnchor, navigateSegments, wiggleDetector, type Drag, type FineAnchor } from './gridInput';
  import './weekGrid.css';

  type Gesture = {
    pointerId: number; origin: Point; pointer: Point; dragging: boolean;
    scroll: Point; week: number;
  } & (
    | (Drag & { button: 0; fine?: FineAnchor; mode?: TransferMode; ctrl: boolean; target: HTMLElement })
    | (Drag & { button: 2; gridOrigin: Point; targets?: SelectionTarget[] })
    | { button: 'ruler'; initialIndex: number; anchor: number; anchorMinute: number }
  );
  type EditGesture = Extract<Gesture, { button: 0 }>;
  let {
    week, today, now, weekBlocks, activitiesById, selectedIds, draft, pasteTarget, snap, clock, zoom, initialMinute, expandedHours, activeRangeRatio,
    hoverEnabled, showTimes, descriptionDisplay, wiggle, ghosts, resolve, onTurnWeek, onTransfer, onLink, onNote, onReaction,
    onSelect, onSelectGroup, onDraft, onMove, onEdit, onMenu, onZoom, onFit, onScroll,
  }: {
    week: number; today: number; now: number; weekBlocks: Block[]; activitiesById: ReadonlyMap<string, Activity>;
    selectedIds: ReadonlySet<string>; draft?: Interval; pasteTarget: number | null; snap: number;
    clock: '24' | '12'; zoom: number; initialMinute: number; expandedHours?: Interval; activeRangeRatio: number; hoverEnabled: boolean;
    showTimes: boolean; descriptionDisplay: 'none' | 'block' | 'menu'; wiggle: boolean; ghosts: Block[];
    resolve: (start: number, end: number) => Block[];
    onTurnWeek: (week: number) => void;
    onTransfer: (plan: TransferPlan) => void;
    onLink: (url: string) => void;
    onNote: (block: Block, value: string) => void;
    onReaction: (block: Block, point: Point) => void;
    onSelect: (block: Block | null, time?: number) => void;
    onSelectGroup: (ids: Set<string>) => void;
    onDraft: (request: Interval | number, point: Point) => void;
    onMove: (block: Block, range: Interval) => void;
    onEdit: (block: Block, field: 'activity' | 'description' | 'time') => void;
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
  let transfer = $state.raw<TransferPlan>();
  let guide = $state.raw<{ left: number; top: number; bottom: number; labelTop: number; labelLeft: number; duration: string }>();
  let ruler: HTMLButtonElement;
  let previewZoom = $state<number>();
  let currentZoom = $derived(previewZoom ?? zoom);
  let focused = $state.raw<{ day: number; id?: string }>();
  let cue = $state(false);
  let cueTimer: number | undefined;
  let tooltip = $state.raw<{ block: Block; point: Point }>();
  let edgeTimer: number | undefined;
  let edgeZone = 0;
  let turned = false;
  let autoFrame: number | undefined;
  let suppressClick = false;
  const wiggles = wiggleDetector();
  let currentWeek = $derived(today >= week && today < week + 7);
  let instant = $derived(today * DAY + now);
  let upcoming = $derived(nextStart(weekBlocks, instant).next?.start);
  let cueCenter = $derived.by(() => {
    const y = yAt(now);
    if (!cue || !currentWeek) return y;
    let top = y, bottom = y;
    for (const block of weekBlocks) {
      if (block.start <= instant && instant < block.end) {
        top = Math.min(top, yAt(Math.max(0, block.start - today * DAY)));
        bottom = Math.max(bottom, yAt(Math.min(DAY, block.end - today * DAY)));
      }
    }
    return (top + bottom) / 2;
  });
  let ghostIds = $derived(new Set(ghosts.map(block => block.id)));
  let previewBlocks = $derived(transfer?.blocks.map(block => transfer?.mode === 'copy'
    ? { ...block, id: 'preview:' + block.id } : block) ?? []);
  let movingIds = $derived(new Set(previewBlocks.map(block => block.id)));
  let marquee = $state.raw<{ bounds: SelectionRect; ids: Set<string> }>();
  let highlightedIds = $derived(marquee?.ids ?? selectedIds);
  let activeDraft = $derived(dragPreview?.blockId === undefined ? dragPreview?.range ?? draft : draft);
  let days = $derived(Array.from({ length: 7 }, (_, offset) => {
    const day = week + offset;
    const weekday = dateAt(day).getUTCDay();
    return { day, weekend: weekday === 0 || weekday === 6, label: dateLabel(day, { weekday: 'long', month: 'short', day: 'numeric' }) };
  }));
  let layoutBlocks = $derived.by(() => {
    if (transfer) return [...weekBlocks.filter(block => !movingIds.has(block.id)), ...previewBlocks];
    const preview = dragPreview;
    if (preview?.blockId) return weekBlocks.map(block => block.id === preview.blockId ? { ...block, ...preview.range } : block);
    return ghosts.length ? [...weekBlocks, ...ghosts] : weekBlocks;
  });
  let bodyHeight = $derived(Math.max(1, viewHeight - headerHeight) * currentZoom);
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
  const placeBlocks = createOverlapPlacer();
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
      const segments = daySegments(layoutBlocks, info.day);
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

  let tabStop = $derived.by(() => {
    const id = focused?.id;
    if (focused && focused.day >= week && focused.day < week + 7 &&
      (id ? weekBlocks.some(block => block.id === id && block.start < (focused!.day + 1) * DAY && block.end > focused!.day * DAY)
        : !selectedIds.size)) return focused;
    const selected = weekBlocks.find(block => selectedIds.has(block.id));
    if (selected) return { day: Math.max(week, Math.floor(selected.start / DAY)), id: selected.id };
    return { day: pasteTarget !== null ? Math.floor(pasteTarget / DAY) : currentWeek ? today : week, id: undefined };
  });

  function handleResize() {
    pixelRatio = globalThis.devicePixelRatio || 1;
    if (gesture?.dragging) cancelGesture();
    clearHover();
  }

  onMount(() => {
    const scrollRegion = viewport;
    scrollRegion.addEventListener('wheel', zoomWheel, { passive: false });
    scrollRegion.addEventListener('keydown', zoomKey);
    window.addEventListener('keydown', captureKey, true);
    window.addEventListener('keyup', shiftKey, true);
    window.addEventListener('pointerdown', resetClick, true);
    return () => {
      scrollRegion.removeEventListener('wheel', zoomWheel);
      scrollRegion.removeEventListener('keydown', zoomKey);
      window.removeEventListener('keydown', captureKey, true);
      window.removeEventListener('keyup', shiftKey, true);
      window.removeEventListener('pointerdown', resetClick, true);
      window.clearTimeout(cueTimer);
      cancelGesture();
    };
  });
  $effect(() => {
    if (!hoverEnabled) {
      clearHover();
      wiggles.reset();
    }
  });
  $effect(() => {
    if (tooltip && tooltip.block.start !== upcoming) dismissTip();
  });
  $effect(() => {
    void week;
    clearHover();
    cue = false;
  });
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
    if (gesture?.button === 'ruler') return;
    if (gesture?.dragging) updatePreview(gesture);
    if (initialPositionApplied) onScroll();
  }

  function focusTarget(day: number, id?: string, reveal = false) {
    const column = surface.children[day - week];
    const target = id
      ? Array.from(column?.querySelectorAll<HTMLButtonElement>('[data-block-id]') ?? []).find(item => item.dataset.blockId === id)
      : column?.querySelector<HTMLButtonElement>('.day-target');
    (target ?? viewport).focus({ preventScroll: true });
    if (!target || !reveal) return;
    const rect = target.getBoundingClientRect();
    const view = gridBounds();
    viewport.scrollLeft += rect.left < view.left ? rect.left - view.left : Math.max(0, rect.right - view.right);
    if (id) viewport.scrollTop += rect.top < view.top || rect.height > view.bottom - view.top
      ? rect.top - view.top : Math.max(0, rect.bottom - view.bottom);
  }

  export function focusBlock(id: string | null) {
    const block = weekBlocks.find(block => block.id === id);
    let day = tabStop.day;
    if (block && (block.start >= (day + 1) * DAY || block.end <= day * DAY)) day = Math.max(week, Math.floor(block.start / DAY));
    focusTarget(day, block?.id);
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
    if (!hoverEnabled || !event.ctrlKey || !event.deltaY) return;
    event.preventDefault();
    if (gesture) return;
    const top = dayHeading.getBoundingClientRect().bottom;
    const visibleHeight = Math.max(1, viewport.clientHeight - dayHeading.offsetHeight);
    const anchor = Math.max(0, Math.min(1, (event.clientY - top) / visibleHeight));
    onZoom(event.deltaY < 0 ? 1 : -1, anchor);
  }

  function zoomKey(event: KeyboardEvent) {
    if (!hoverEnabled || !event.ctrlKey || event.altKey || event.defaultPrevented || gesture) return;
    if (!['=', '+', '-', '0'].includes(event.key)) return;
    event.preventDefault();
    if (event.key === '0') onFit();
    else onZoom(event.key === '-' ? -1 : 1, 0.5);
  }

  function zoomAnchor(y: number) {
    const bounds = gridBounds();
    return Math.min(1, Math.max(0, (y - bounds.top) / Math.max(1, bounds.bottom - bounds.top)));
  }

  function gridBounds() {
    const view = viewport.getBoundingClientRect();
    return {
      left: ruler.getBoundingClientRect().right,
      right: view.left + viewport.clientWidth,
      top: dayHeading.getBoundingClientRect().bottom,
      bottom: view.top + viewport.clientHeight,
    };
  }

  function beginRuler(event: PointerEvent) {
    if (event.button !== 0 || !event.isPrimary || gesture || !hoverEnabled) return;
    clearHover();
    const anchor = zoomAnchor(event.clientY);
    gesture = { ...pointerBase(event), button: 'ruler', anchor, anchorMinute: minuteAtViewportFraction(anchor), initialIndex: zoomLevels.indexOf(zoom) };
  }

  function stretch(active: Extract<Gesture, { button: 'ruler' }>) {
    const step = Math.trunc((active.pointer.y - active.origin.y) / 40);
    const index = Math.max(0, Math.min(zoomLevels.length - 1, active.initialIndex + step));
    if (zoomLevels[index] === currentZoom) return;
    previewZoom = zoomLevels[index];
    void tick().then(() => {
      if (gesture === active) scrollToMinute(active.anchorMinute, active.anchor);
    });
  }

  function resetClick() { suppressClick = false; }

  function captureKey(event: KeyboardEvent) {
    if (event.key === 'Escape' && (gesture || tooltip)) {
      event.preventDefault();
      if (gesture) cancelGesture();
      else dismissTip();
    } else shiftKey(event);
  }

  function shiftKey(event: KeyboardEvent) {
    const active = gesture;
    if (event.key !== 'Shift' || event.repeat || active?.button !== 0) return;
    setFine(active, event.type === 'keydown');
    if (active.dragging) updatePreview(active);
  }

  function setFine(active: EditGesture, shift: boolean) {
    if (shift === Boolean(active.fine)) return;
    const point = coordinates(active.pointer.x, active.pointer.y);
    active.fine = shift
      ? fineAnchor(active, point, active.pointer.y, snap, transfer?.blocks[0] ?? dragPreview?.range)
      : undefined;
  }

  function coordinates(x: number, y: number) {
    const rect = surface.getBoundingClientRect();
    const column = Math.max(0, Math.min(6, Math.floor((x - rect.left) / (rect.width / 7))));
    const minute = minuteAt(y - rect.top);
    return { day: week + column, minute };
  }

  function pointerBase(event: PointerEvent) {
    const origin = { x: event.clientX, y: event.clientY };
    return { pointerId: event.pointerId, origin, pointer: origin, dragging: false,
      week, scroll: { x: viewport.scrollLeft, y: viewport.scrollTop } };
  }

  function begin(event: PointerEvent, day: number, segment?: Segment) {
    if ((event.button !== 0 && event.button !== 2) || !event.isPrimary || gesture || !hoverEnabled) return;
    clearHover();
    cue = false;
    wiggles.reset();
    const { minute } = coordinates(event.clientX, event.clientY);
    const block = segment?.block;
    const base = { ...pointerBase(event), day, minute, block };
    if (event.button === 2) {
      event.preventDefault();
      viewport.focus({ preventScroll: true });
      gesture = { ...base, button: 2, gridOrigin: pointOnSurface(base.origin) };
      return;
    }
    const group = block && selectedIds.has(block.id) && selectedIds.size > 1
      ? [block, ...weekBlocks.filter(item => item.id !== block.id && selectedIds.has(item.id))] : undefined;
    const edge = group ? undefined : (event.target as HTMLElement).dataset.edge as EditGesture['edge'];
    gesture = { ...base, button: 0, edge, group, ctrl: event.ctrlKey, target: event.currentTarget as HTMLElement };
    if (event.shiftKey) setFine(gesture, true);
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
    dismissTip();
  }

  function dismissTip() {
    tooltip = undefined;
  }

  function tip(owner: HTMLElement, block: Block) {
    if (!hoverEnabled || gesture || block.start !== upcoming || block.start >= (today + 1) * DAY) return;
    const rect = owner.getBoundingClientRect();
    const x = Math.max(4, Math.min(window.innerWidth - 150, rect.left));
    const y = rect.top > window.innerHeight / 2 ? rect.top : rect.bottom;
    tooltip = { block, point: { x, y } };
  }

  function hoverBlock(event: PointerEvent, block: Block) {
    if (event.pointerType === 'touch') return;
    tip(event.currentTarget as HTMLElement, block);
  }

  function focusCard(event: FocusEvent, day: number, block: Block) {
    focused = { day, id: block.id };
    const owner = event.currentTarget as HTMLElement;
    if (owner.matches(':focus-visible')) tip(owner, block);
  }

  export function cueNow() {
    if (!currentWeek) return;
    cue = true;
    window.clearTimeout(cueTimer);
    cueTimer = window.setTimeout(() => cue = false, 740);
  }

  function move(event: PointerEvent) {
    const active = gesture;
    const { clientX: x, clientY: y } = event;
    if (!active) {
      if (wiggle && currentWeek && hoverEnabled && event.pointerType === 'mouse' && !event.buttons &&
          document.hasFocus() && viewport.contains(event.target as Node)) {
        if (wiggles.sample({ x, y }, event.timeStamp)) cueNow();
      } else wiggles.reset();
      return;
    }
    if (event.pointerId !== active.pointerId) return;
    if (active.button === 0) setFine(active, event.shiftKey);
    if (!active.dragging) {
      if (Math.hypot(x - active.origin.x, y - active.origin.y) < 5) return;
      active.dragging = true;
      suppressClick = true;
      if (active.button === 0 && active.block && !active.edge) {
        active.mode = dragMode(event.ctrlKey, event.altKey);
        if (active.mode === 'push') active.group = undefined;
      }
      viewport.setPointerCapture(event.pointerId);
    }
    active.pointer = { x, y };
    updatePreview(active);
    if (active.button === 0) watchEdges(active);
  }

  function watchEdges(active: EditGesture) {
    const view = gridBounds();
    const { x, y } = active.pointer;
    const inside = x >= view.left && x < view.right && y >= view.top && y < view.bottom;
    const zone = !inside ? 0 : x < view.left + 20 ? -1 : x >= view.right - 20 ? 1 : 0;
    if (zone !== edgeZone) {
      window.clearTimeout(edgeTimer);
      edgeTimer = undefined;
      turned = false;
      edgeZone = zone;
    }
    const horizontal = active.edge ? 0 : zone;
    const vertical = !inside || active.fine ? 0 : y < view.top + 20 ? -1 : y >= view.bottom - 20 ? 1 : 0;
    const canScroll = horizontal < 0 ? viewport.scrollLeft > 0
      : horizontal > 0 && viewport.scrollLeft + viewport.clientWidth < viewport.scrollWidth - 0.5;
    const canPan = vertical < 0 ? viewport.scrollTop > 0
      : vertical > 0 && viewport.scrollTop + viewport.clientHeight < viewport.scrollHeight - 0.5;
    if (autoFrame !== undefined) cancelAnimationFrame(autoFrame);
    if (canScroll || canPan) {
      autoFrame = requestAnimationFrame(() => {
        autoFrame = undefined;
        if (gesture !== active) return;
        viewport.scrollBy(canScroll ? horizontal * 6 : 0, canPan ? vertical * 5 : 0);
        watchEdges(active);
      });
    }
    if (!active.mode || !horizontal || canScroll || turned || edgeTimer !== undefined) return;
    edgeTimer = window.setTimeout(async () => {
      if (gesture !== active) return;
      turned = true;
      onTurnWeek(week + horizontal * 7);
      await tick();
      if (gesture === active) updatePreview(active);
    }, 500);
  }

  function updateGuide(active: EditGesture, range: Interval, day: number) {
    day = Math.max(Math.floor(range.start / DAY), Math.min(day, Math.floor((range.end - 1) / DAY)));
    const view = gridBounds();
    const rect = surface.getBoundingClientRect();
    const item = active.block && dayColumns[day - week]?.placed.find(item => item.segment.id === active.block?.id);
    const right = rect.left + (day - week + 1) * rect.width / 7 - (item?.placement.endInset ?? 0) * dayTrackWidth - 4;
    const top = rect.top + yAt(Math.max(0, range.start - day * DAY));
    const bottom = rect.top + yAt(Math.min(DAY, range.end - day * DAY));
    const left = Math.min(view.right - 2, Math.max(view.left + 2, right));
    guide = { left, labelLeft: Math.max(view.left + 94, left),
      top: Math.max(view.top, top), bottom: Math.min(view.bottom, bottom),
      labelTop: Math.max(view.top + 2, Math.min(view.bottom - 22, top - 22)), duration: durationText(range.end - range.start) };
  }

  function updatePreview(active: Gesture) {
    if (active.button === 'ruler') return stretch(active);
    if (active.button === 2) {
      const bounds = selectionRect(active.gridOrigin, pointOnSurface(active.pointer));
      active.targets ??= selectionTargets();
      marquee = { bounds, ids: intersectingBlockIds(bounds, active.targets) };
      return;
    }
    const point = coordinates(active.pointer.x, active.pointer.y);
    const range = dragInterval(active, { ...point, y: active.pointer.y }, snap, week, active.fine);
    if (active.mode && active.block && range) {
      if (transfer?.mode === active.mode && transfer.blocks[0].start === range.start) return;
      transfer = planTransfer(active.group ?? [active.block], range.start, active.mode, resolve) ?? undefined;
      return;
    }
    if (range?.start !== dragPreview?.range.start || range?.end !== dragPreview?.range.end) {
      dragPreview = range ? { range, blockId: active.block?.id } : undefined;
    }
    if (range) updateGuide(active, range, active.edge ? active.day : point.day);
    else guide = undefined;
  }

  function release(event: PointerEvent) {
    const active = gesture;
    if (!active || event.pointerId !== active.pointerId || event.button !== (active.button === 'ruler' ? 0 : active.button)) return;
    active.pointer = { x: event.clientX, y: event.clientY };
    if (active.dragging) {
      if (active.button === 0) {
        const view = gridBounds();
        const { x, y } = active.pointer;
        if (x < view.left || x >= view.right || y < view.top || y >= view.bottom) return cancelGesture();
        setFine(active, event.shiftKey);
      }
      updatePreview(active);
    }
    const selectedByMarquee = marquee?.ids;
    const moved = transfer;
    const range = dragPreview?.range;
    if (active.button === 0 && active.dragging && !moved && !range) return cancelGesture();
    clearGesture();

    if (active.button === 'ruler') {
      if (!active.dragging) return; // The ordinary button click handles Fit.
      const step = zoomLevels.indexOf(currentZoom) - active.initialIndex;
      if (step) onZoom(step, active.anchor);
      previewZoom = undefined;
      void tick().then(() => {
        scrollToMinute(active.anchorMinute, active.anchor);
        viewport.scrollLeft = active.scroll.x;
      });
      return;
    }
    if (active.button === 2) {
      if (selectedByMarquee) {
        onSelectGroup(selectedByMarquee);
        const id = selectedByMarquee.values().next().value;
        if (id) void tick().then(() => focusBlock(id));
      }
      else onMenu(active.block ?? null, active.day * DAY + Math.min(DAY - snap, snapMinute(active.minute, snap)), active.pointer);
      return;
    }
    if (moved) {
      onTransfer(moved);
      void tick().then(() => focusBlock(selectedIds.values().next().value ?? moved.blocks[0].id));
      return;
    }
    if (range && active.block) {
      onSelect(active.block);
      onMove(active.block, range);
      void tick().then(() => focusTarget(active.day, active.block?.id));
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
    } else if (!active.block) {
      onSelect(null, active.day * DAY + Math.min(DAY - snap, snapMinute(active.minute, snap)));
    } else if (active.target.contains(document.elementFromPoint(event.clientX, event.clientY))) {
      const url = active.ctrl && event.ctrlKey && firstLink(active.block.description);
      if (url) onLink(url);
      else if (!active.group) onSelect(active.block);
    }
  }

  export function hasActiveGesture() {
    return gesture !== undefined;
  }

  function clearGesture() {
    const previous = gesture;
    gesture = undefined;
    if (previous && viewport?.hasPointerCapture(previous.pointerId)) viewport.releasePointerCapture(previous.pointerId);
    clearHover();
    window.clearTimeout(edgeTimer);
    edgeTimer = undefined;
    edgeZone = 0;
    turned = false;
    if (autoFrame !== undefined) cancelAnimationFrame(autoFrame);
    autoFrame = undefined;
    dragPreview = undefined;
    guide = undefined;
    transfer = undefined;
    marquee = undefined;
  }

  export function cancelGesture() {
    const previous = gesture;
    clearGesture();
    previewZoom = undefined;
    if (!previous) return;
    suppressClick = true;
    if (week !== previous.week) onTurnWeek(previous.week);
    void tick().then(() => {
      if (!viewport?.isConnected || gesture) return;
      viewport.scrollTo(previous.scroll.x, previous.scroll.y);
      if (previous.button === 'ruler') ruler.focus({ preventScroll: true });
      else focusTarget(previous.day, previous.block?.id);
    });
  }

  function suppressContextMenu(event: MouseEvent) {
    event.preventDefault();
    event.stopPropagation();
  }

  function creationSlot(day: number) {
    if (pasteTarget !== null && Math.floor(pasteTarget / DAY) === day) return pasteTarget;
    const firstVisible = Math.ceil(minuteAt(viewport.scrollTop) / snap) * snap;
    return day * DAY + (zoom === 1 ? 8 * 60 : Math.min(DAY - snap, firstVisible));
  }

  function openAt(time: number, menu = false) {
    const bounds = surface.getBoundingClientRect();
    const day = Math.floor(time / DAY);
    const point = {
      x: bounds.left + (day - week) * bounds.width / 7,
      y: Math.max(dayHeading.getBoundingClientRect().bottom, bounds.top + yAt(time - day * DAY)),
    };
    if (menu) onMenu(null, time, point);
    else onDraft(time, point);
  }

  function gridKey(event: KeyboardEvent, day: number, segment?: Segment) {
    if (gesture || !hoverEnabled || event.defaultPrevented) return;
    const block = segment?.block;
    if (event.ctrlKey && ['ArrowLeft','ArrowRight','Home'].includes(event.key)) return;
    const tabbing = event.key === 'Tab' && !event.ctrlKey && !event.altKey;
    if (tabbing || (!event.altKey && !event.shiftKey && ['Home','End','ArrowLeft','ArrowRight','ArrowUp','ArrowDown'].includes(event.key))) {
      const columns = dayColumns.map(column => column.placed.filter(item => !ghostIds.has(item.segment.id)).map(item => item.segment));
      const direction = tabbing ? (event.shiftKey ? 'ArrowUp' : 'ArrowDown') : event.key;
      const next = navigateSegments(columns, day - week, direction, block?.id, creationSlot(day) - day * DAY);
      if (!next && tabbing) return;
      event.preventDefault();
      if (next) {
        if (!event.ctrlKey) onSelect(next.segment.block);
        focusTarget(week + next.index, next.segment.id, true);
      }
      return;
    }
    if (event.key === 'ContextMenu' || (event.shiftKey && event.key === 'F10')) {
      event.preventDefault();
      if (!segment) return openAt(creationSlot(day), true);
      const bounds = (event.currentTarget as HTMLElement).getBoundingClientRect();
      onMenu(segment.block, day * DAY + segment.start, { x: bounds.left, y: bounds.bottom });
      return;
    }
    if (event.key !== 'Enter' && event.key !== ' ') return;
    event.preventDefault();
    if (event.ctrlKey && event.key === ' ' && block) {
      const ids = new Set(selectedIds);
      if (!ids.delete(block.id)) ids.add(block.id);
      onSelectGroup(ids);
    } else if (!event.ctrlKey && !event.altKey && !event.shiftKey) {
      if (!block) openAt(creationSlot(day));
      else if (event.key === 'Enter') onEdit(block, 'activity');
      else onSelect(block);
    }
  }

  function editFromPointer(event: MouseEvent, block: Block) {
    if (suppressClick || event.ctrlKey) return;
    const target = event.target as HTMLElement;
    onEdit(block, target.closest('.block-time') ? 'time' : target.closest('.description-hit') ? 'description' : 'activity');
  }

  function decorations(item: PlacedSegment, placed: PlacedSegment[]) {
    const { block } = item.segment;
    const height = item.height;
    const withTime = showTimes && height >= 26;
    const bodyTop = withTime ? 33 : 20;
    const icon = activitiesById.get(block.activityId)?.icon;
    const titleWidth = Array.from(item.name).reduce((n, c) => n + (/[il .]/.test(c) ? 4 : /[a-z0-9]/.test(c) ? 8 : 13), 0);
    const placement = item.placement;
    // Reserve the title first. Metadata never changes a lane or takes width
    // from the ordinary time line. Covered corners use the menu instead.
    const room = (from: number, to: number) => {
      let end = 1 - placement.endInset;
      for (const neighbor of placed) {
        if (neighbor.placement.order <= placement.order || neighbor.top >= item.top + to ||
            neighbor.top + neighbor.height <= item.top + from) continue;
        end = Math.min(end, neighbor.placement.startInset);
      }
      return (end - placement.startInset) * dayTrackWidth - 14;
    };
    const full = (1 - placement.startInset - placement.endInset) * dayTrackWidth - 14;
    const titleRoom = room(0, 18);
    let spare = titleRoom - titleWidth;
    const corner = Math.max(0, full - titleRoom);
    // Leave at least 24px of title when both controls share the top row.
    const shortReaction = !!block.reaction && height < 40;
    const sharedCorner = shortReaction && (spare >= 38 || titleRoom >= 38 + 24);
    const labelEnd = block.note || shortReaction ? 17 : 0;
    spare -= (block.note ? 18 : 0) + (sharedCorner ? 20 : 0);
    const repeat = block.seriesId && spare >= 14 && height >= 14;
    if (repeat) spare -= 14;
    const reaction = block.reaction;
    const bodyEnd = height - (reaction ? 18 : 6);
    const description = descriptionDisplay === 'block' && block.description?.trim() &&
      bodyEnd >= bodyTop + 13 && room(bodyTop, bodyTop + 13) >= 38 ? block.description : '';
    const showIcon = height >= 14 && spare >= 18 && icon;
    const free = titleRoom - titleWidth - (repeat ? 14 : 0) - (showIcon ? 18 : 0);
    const noteWidth = Math.min(free, withTime ? titleRoom - item.times.length * 5.5 : free);
    const noteHeight = description ? bodyTop : height - (reaction && !sharedCorner ? 19 : 0);
    return { corner, sharedCorner, labelEnd, repeat, icon: showIcon, description, bodyTop, noteWidth, noteHeight };
  }
</script>

<svelte:window onpointermove={move} onpointerup={release} onpointercancel={cancelGesture} onblur={cancelGesture} onresize={handleResize} />

<div class="calendar-scroll" class:clock-12={clock === '12'} class:zoomed={currentZoom > 1} bind:this={viewport} bind:clientHeight={viewHeight} tabindex="-1" role="region" aria-label="Weekly timetable" oncontextmenu={suppressContextMenu}
  onlostpointercapture={(event) => { if (gesture?.pointerId === event.pointerId) cancelGesture(); }} onscroll={handleScroll}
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
      <div class="time-gutter">
        {#each hours as hour (hour)}
          {#if hour % (hourHeight < 28 ? 2 : 1) === 0}
            <span aria-hidden="true" style:--tick-y="{yAt(hour * 60)}px">{dayTimeLabel(hour * 60, clock)}</span>
          {/if}
        {/each}
        <button class="ruler-fit" bind:this={ruler} type="button"
          aria-label={zoom === 1 ? 'Time ruler' : 'Fit full day'}
          onpointerdown={beginRuler} oncontextmenu={event => event.preventDefault()}
          onclick={(event) => {
            if (event.detail && suppressClick) return;
            if (zoom > 1) onFit();
          }}></button>
      </div>
      <div class="days-surface" bind:this={surface} bind:clientWidth={surfaceWidth}>
        {#each dayColumns as { day, weekend, label: dayLabel, placed } (day)}
          <div class="day-column" class:weekend={weekend}>
            <button class="day-target" type="button" aria-label="Add a block, {dayLabel}"
              tabindex={tabStop.day === day && tabStop.id === undefined ? 0 : -1}
              onfocus={() => focused = { day }}
              onpointerenter={hover} onpointermove={hover} onpointerleave={clearHover}
              onpointerdown={(event) => begin(event, day)} onkeydown={(event) => gridKey(event, day)}></button>
            {#if pasteTarget !== null && Math.floor(pasteTarget / DAY) === day && !activeDraft}
              <span class="paste-marker" style:top="{yAt(pasteTarget - day * DAY)}px" aria-hidden="true"></span>
            {/if}
            {#each placed as item (item.segment.id)}
              {@const { segment, name, times, top: blockTop, height: blockHeight, placement } = item}
              {@const block = segment.block}
              {@const label = name + ', ' + dayLabel + ', ' + times + (block.seriesId ? ', Repeating' : '')}
              {@const ghost = ghostIds.has(block.id)}
              {@const highlighted = !ghost && highlightedIds.has(block.id)}
              {@const grouped = highlighted && highlightedIds.size > 1}
              {@const displayTime = showTimes && blockHeight >= 26}
              {@const moving = dragPreview?.blockId === block.id || movingIds.has(block.id)}
              {@const extra = decorations(item, placed)}
              {@const tab = tabStop.day === day && tabStop.id === block.id && !ghost}
              <div class="card-frame" class:ghost class:raising={moving} inert={ghost}
                class:now-cue={cue && !ghost && day === today && block.start <= instant && instant < block.end}
                style:--pivot-x="{surfaceWidth / 14 - placement.startInset * dayTrackWidth}px"
                style:--pivot-y="{cueCenter - blockTop}px"
                style:--block-color={block.color}
                style:--block-height="{blockHeight}px"
                style:--start-inset={placement.startInset}
                style:--end-inset={placement.endInset}
                style:--block-order={placement.order}
                style:top="{blockTop}px">
                <button class="time-block" class:with-time={displayTime} class:selected={highlighted} class:grouped class:moving
                  class:elapsed={currentWeek && block.end <= instant}
                  type="button" data-block-id={ghost ? undefined : block.id} tabindex={tab ? 0 : -1}
                  aria-label={label} aria-pressed={highlighted}
                  onpointerdown={(event) => begin(event, day, segment)}
                  onpointerenter={(event) => hoverBlock(event, block)} onpointerleave={dismissTip}
                  onfocus={(event) => focusCard(event, day, block)} onblur={dismissTip}
                  onclick={(event) => { if (!event.detail && !grouped) onSelect(block); }}
                  ondblclick={(event) => editFromPointer(event, block)} onkeydown={(event) => gridKey(event, day, segment)}>
                  {#if !grouped && blockHeight >= 18 && block.start === day * DAY + segment.start}<span data-edge="start" class="resize-grip start" aria-hidden="true"></span>{/if}
                  <span class="block-label" style:--label-end="{extra.labelEnd}px">{#if extra.icon}<span aria-hidden="true">{extra.icon} </span>{/if}{name}{#if extra.repeat}<span aria-hidden="true"> ↻</span>{/if}</span>
                  {#if displayTime}
                    <span class="block-time">{times}</span>
                  {/if}
                  {#if extra.description}
                    <span class="description-hit" style:top="{extra.bodyTop}px" aria-hidden="true"></span>
                  {/if}
                  {#if !grouped && blockHeight >= 18 && block.end === day * DAY + segment.end}
                    <span data-edge="end" class="resize-grip end" style:--grip-offset="{endGripOffset(blockHeight)}px" aria-hidden="true"></span>
                  {/if}
                </button>
                {#if extra.description}
                  <div class="card-description" style:top="{extra.bodyTop}px" inert={ghost}>
                    <Description text={extra.description} open={onLink} tabbable={tab} />
                  </div>
                {/if}
                {#if !ghost}
                  <NoteEditor {block} {name} {tab} enabled={hoverEnabled}
                    layout={extra} save={value => onNote(block, value)} changeReaction={point => onReaction(block, point)} />
                {/if}
              </div>
            {/each}
            {#if activeDraft && activeDraft.start < (day + 1) * DAY && activeDraft.end > day * DAY}
              {@const start = Math.max(0, activeDraft.start - day * DAY)}
              {@const end = Math.min(DAY, activeDraft.end - day * DAY)}
              <div class="draft-block" style:top="{yAt(start)}px" style:--draft-height="{yAt(end) - yAt(start)}px">
                {intervalLabel(start, end, clock)}
              </div>
            {/if}
            {#if day === today}
              <div class="now-line" class:now-cue={cue} style:--pivot-y="{cueCenter - yAt(now)}px" style:top="{yAt(now)}px" title="Current time" aria-hidden="true"></div>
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
        {#if !layoutBlocks.length && !activeDraft}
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
{#if guide}
  <span class="duration-guide" aria-hidden="true" style:left="{guide.left}px" style:top="{guide.top}px"
    style:height="{Math.max(0, guide.bottom - guide.top)}px"></span>
  <span class="duration-label" style:left="{guide.labelLeft}px" style:top="{guide.labelTop}px">{guide.duration}</span>
{/if}
{#if tooltip && hoverEnabled}
  {@const info = tooltip}
  <div class="grid-tip" role="tooltip" style:left="{info.point.x}px" style:top="{info.point.y}px"
      class:above={info.point.y > window.innerHeight / 2}>{countdown(info.block.start - instant)}</div>
{/if}
