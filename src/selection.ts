export type Point = { x: number; y: number };
export type SelectionRect = { left: number; top: number; right: number; bottom: number };
export type SelectionTarget = { id: string; bounds: SelectionRect };

export function selectionRect(origin: Point, pointer: Point): SelectionRect {
  return {
    left: Math.min(origin.x, pointer.x),
    top: Math.min(origin.y, pointer.y),
    right: Math.max(origin.x, pointer.x),
    bottom: Math.max(origin.y, pointer.y),
  };
}

export function intersectingBlockIds(rect: SelectionRect, targets: readonly SelectionTarget[]) {
  const ids = new Set<string>();
  for (const { id, bounds } of targets) {
    if (rect.left <= bounds.right && rect.right >= bounds.left &&
        rect.top <= bounds.bottom && rect.bottom >= bounds.top) ids.add(id);
  }
  return ids;
}
