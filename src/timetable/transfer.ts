import { DAY, firstMinute, lastMinute, type Block } from '../calendar.ts';

export type TransferMode = 'move' | 'copy' | 'push';
export type TransferPlan = { mode: TransferMode; sources: Block[]; blocks: Block[] };
type Resolve = (start: number, end: number) => Block[];

export function dragMode(ctrl: boolean, alt: boolean): TransferMode {
  return ctrl === alt ? 'move' : ctrl ? 'copy' : 'push';
}

const duration = (block: Block) => block.end - block.start;
const shiftTo = (block: Block, start: number): Block => ({ ...block, start, end: start + duration(block) });

function push(source: Block, target: number, resolve: Resolve): Block[] | null {
  const day = Math.floor(target / DAY) * DAY;
  const origin = Math.floor(source.start / DAY) * DAY;
  if (source.end > origin + DAY) return null; // Overnight blocks stay fixed in Push mode.
  const later = target - day >= source.start - origin;
  const neighbors: Block[] = [];
  let lower = day;
  let upper = day + DAY;
  for (const block of resolve(day, day + DAY)) {
    if (block.id === source.id) continue;
    if (block.start < day) lower = Math.max(lower, block.end);
    else if (block.end > day + DAY) upper = Math.min(upper, block.start);
    else neighbors.push(block);
  }
  const length = duration(source);
  if (upper - lower < length) return null;
  neighbors.sort((a, b) => a.start - b.start || b.end - a.end || a.id.localeCompare(b.id));
  if (!later) neighbors.reverse();

  let start = Math.min(upper - length, Math.max(lower, target));
  // Each retry backs out the excess. Another neighbor may now intersect the
  // opposite edge, so rebuild the chain from the original schedule every time.
  while (start >= lower && start + length <= upper) {
    if (origin === day && (later ? start <= source.start : start >= source.start)) return null;
    const moved = [shiftTo(source, start)];
    // Only the dragged card and previously disjoint neighbors impose constraints.
    // Sweep in travel order so each neighbor gets its own minimum displacement.
    const shifted: { original: Block; next: Block }[] = [];
    let excess = 0;
    for (const block of neighbors) {
      let position = block.start;
      const movePast = (edge: Block) => later
        ? Math.max(position, edge.end) : Math.min(position, edge.start - duration(block));
      if (block.start < start + length && block.end > start) position = movePast(moved[0]);
      for (const { original, next } of shifted) {
        if (later ? original.end <= block.start : original.start >= block.end) position = movePast(next);
      }
      if (position === block.start) continue;
      const next = shiftTo(block, position);
      shifted.push({ original: block, next });
      moved.push(next);
      excess = Math.max(excess, later ? next.end - upper : lower - next.start);
    }
    if (excess <= 0) return moved;
    start += later ? -excess : excess;
  }
  return null;
}

/** Preview and save use exactly these ranges. Copy IDs remain source IDs until commit. */
export function planTransfer(sources: Block[], targetStart: number, mode: TransferMode, resolve: Resolve): TransferPlan | null {
  const anchor = sources[0];
  if (!anchor || !Number.isSafeInteger(targetStart) || targetStart === anchor.start) return null;
  if (mode === 'push') {
    if (sources.length !== 1) return null;
    const blocks = push(anchor, targetStart, resolve);
    return blocks && blocks.every(inRange) ? { mode, sources, blocks } : null;
  }
  const delta = targetStart - anchor.start;
  const blocks = sources.map(source => {
    const block = shiftTo(source, source.start + delta);
    if (mode === 'copy') {
      delete block.note;
      delete block.reaction;
      delete block.seriesId;
      delete block.originalDay;
      delete block.originalStart;
    }
    return block;
  });
  return blocks.every(inRange) ? { mode, sources, blocks } : null;
}

function inRange(block: Block) {
  return block.start >= firstMinute && block.end <= lastMinute;
}
