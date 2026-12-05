import type { Interval } from '../calendar';

export type TrayBlock = Interval & { name: string; color: string };

export function trayStatus(blocks: readonly TrayBlock[], minute: number) {
  let current: TrayBlock | undefined;
  let next: TrayBlock | undefined;
  let activeCount = 0;
  for (const block of blocks) {
    if (block.start > minute) {
      if (!next || block.start < next.start) next = block;
    } else if (minute < block.end) {
      activeCount++;
      if (!current || block.start < current.start || (block.start === current.start && block.end < current.end)) {
        current = block;
      }
    }
  }
  return {
    current,
    next,
    additional: current ? activeCount - 1 : 0,
    minutesLeft: current ? Math.ceil(current.end - minute) : 0,
    progress: current ? (minute - current.start) / (current.end - current.start) : 0,
  };
}
