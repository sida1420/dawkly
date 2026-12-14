import type { Interval } from '../calendar';

export type TrayBlock = Interval & { id: string; name: string; color: string };

export function nextStart<T extends Interval & { id?: string }>(blocks: readonly T[], minute: number) {
  let next: T | undefined;
  let nextAdditional = 0;
  for (const block of blocks) {
    if (block.start <= minute) continue;
    if (!next || block.start < next.start) {
      next = block;
      nextAdditional = 0;
    } else if (block.start === next.start) {
      nextAdditional++;
      // Mirror daySegments for identical ranges, preserving input order without IDs.
      if (block.end > next.end || (block.end === next.end && block.id && next.id && block.id.localeCompare(next.id) < 0)) {
        next = block;
      }
    }
  }
  return { next, nextAdditional };
}

export function trayStatus(blocks: readonly TrayBlock[], minute: number) {
  let current: TrayBlock | undefined;
  let activeCount = 0;
  for (const block of blocks) {
    if (block.start <= minute && minute < block.end) {
      activeCount++;
      if (!current || block.start < current.start || (block.start === current.start && block.end < current.end)) {
        current = block;
      }
    }
  }
  return {
    current,
    ...nextStart(blocks, minute),
    additional: current ? activeCount - 1 : 0,
    minutesLeft: current ? Math.ceil(current.end - minute) : 0,
    progress: current ? (minute - current.start) / (current.end - current.start) : 0,
  };
}
