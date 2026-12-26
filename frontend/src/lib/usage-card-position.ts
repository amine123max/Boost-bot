export const usageCardSize = { width: 248, height: 138 };
type Bounds = Pick<DOMRect, "left" | "right" | "top" | "bottom">;

// Prefer the opposite side of the visible heatmap. When the viewport cannot
// accommodate that side, flip before clamping so the pointer stays reachable.
export function usageCardPosition(
  pointer: { x: number; y: number },
  cell: Bounds,
  viewport: { width: number; height: number },
  midpoint: number,
  rowStep: number,
  selected: Bounds = cell,
) {
  const { width, height } = usageCardSize;
  const margin = 8;
  const { x, y } = pointer;
  // Leave the adjacent week reachable when moving diagonally across a
  // Sunday/Monday boundary. Relax this only in a constrained viewport.
  const sideFor = (bounds: Bounds, clearance: number) => {
    const right = Math.max(
      x + clearance + 14,
      cell.right + clearance + 4,
      bounds.right + margin,
    );
    const left =
      Math.min(
        x - clearance - 14,
        cell.left - clearance - 4,
        bounds.left - margin,
      ) - width;
    const fitsRight = right + width + margin <= viewport.width;
    const fitsLeft = left >= margin;
    if (fitsRight && fitsLeft) return x < midpoint ? right : left;
    return fitsRight ? right : fitsLeft ? left : null;
  };
  const clamp = (n: number, max: number) =>
    Math.max(margin, Math.min(n, max - margin));
  let top = clamp(y + 4 * rowStep - height / 2, viewport.height - height);
  // A very long range may reach both edges. Keep following the pointer
  // beside the current cell instead of pinning the card to the window edge.
  const side =
    sideFor(selected, rowStep) ??
    sideFor(selected, 0) ??
    sideFor(cell, rowStep) ??
    sideFor(cell, 0) ??
    clamp(
      x < viewport.width / 2 ? x + 14 : x - 14 - width,
      viewport.width - width,
    );
  // A phone can be narrower than two cards. Keep the active cell clickable.
  if (
    side < cell.right + 3 &&
    side + width > cell.left - 3 &&
    top < cell.bottom + 3 &&
    top + height > cell.top - 3
  ) {
    top = clamp(
      cell.bottom + margin + height + margin <= viewport.height
        ? cell.bottom + margin
        : cell.top - height - margin,
      viewport.height - height,
    );
  }
  return { left: side, top };
}
