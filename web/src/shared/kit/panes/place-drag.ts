// Dragging a place's pane (Arugula #1589), as Machines' panes drag
// (src/shell/ui/drag.ts): a press on its title row becomes a drag after a
// few pixels, else it's a click. While dragging, what's under the pointer
// is the target:
//
// - a pane (`data-place-pane`): the edge nearest the pointer within 30% of
//   it, else its middle (a swap);
// - a tab (`data-place-tab`): into that tab; the tab strip's end
//   (`data-place-tabs`): a tab of its own.
//
// The page draws the target from `placeDrag.current` and turns the drop
// into a layout change.

import type { LayoutEdge } from "../../proto";

export type PlaceTarget = { kind: "pane"; pane: string; edge: LayoutEdge } | { kind: "tab"; tab: string | null } | null;

export interface PlaceDrag {
  pane: string;
  label: string;
  x: number;
  y: number;
  target: PlaceTarget;
}

const THRESHOLD = 5;
const EDGE_ZONE = 0.3;

let current: PlaceDrag | null = null;
const listeners = new Set<() => void>();
const changed = () => listeners.forEach((fn) => fn());

export const placeDrag = {
  get current() {
    return current;
  },
  subscribe(fn: () => void) {
    listeners.add(fn);
    return () => void listeners.delete(fn);
  },
};

export function placeTargetAt(x: number, y: number, dragged: string): PlaceTarget {
  const el = document.elementFromPoint(x, y);
  const pane = el?.closest<HTMLElement>("[data-place-pane]");
  if (pane) {
    const id = pane.dataset.placePane!;
    if (id === dragged) return null;
    const r = pane.getBoundingClientRect();
    const fx = (x - r.left) / r.width;
    const fy = (y - r.top) / r.height;
    const edges: [LayoutEdge, number][] = [
      ["left", fx],
      ["right", 1 - fx],
      ["top", fy],
      ["bottom", 1 - fy],
    ];
    const [edge, dist] = edges.reduce((a, b) => (b[1] < a[1] ? b : a));
    return { kind: "pane", pane: id, edge: dist < EDGE_ZONE ? edge : "center" };
  }
  const tab = el?.closest<HTMLElement>("[data-place-tab]");
  if (tab) return { kind: "tab", tab: tab.dataset.placeTab! };
  if (el?.closest("[data-place-tabs]")) return { kind: "tab", tab: null };
  return null;
}

/** Start a possible drag of `pane` from its title row: `onDrop` at the end
 * of a real drag, `onClick` if it never moved. A press on a button in the
 * row is the button's, unless the button is what drags (`handle`: a tab). */
export function startPlaceDrag(e: PointerEvent, pane: string, label: string, on: { drop: (target: PlaceTarget) => void; click?: () => void; handle?: boolean }) {
  if (e.button !== 0 || (!on.handle && (e.target as HTMLElement).closest("button, a, input, select, textarea"))) return;
  const sx = e.clientX;
  const sy = e.clientY;
  let dragging = false;
  const move = (ev: PointerEvent) => {
    if (!dragging && Math.hypot(ev.clientX - sx, ev.clientY - sy) < THRESHOLD) return;
    if (!dragging) {
      dragging = true;
      document.body.classList.add("dragging");
    }
    current = { pane, label, x: ev.clientX, y: ev.clientY, target: placeTargetAt(ev.clientX, ev.clientY, pane) };
    changed();
  };
  const finish = () => {
    window.removeEventListener("pointermove", move, true);
    window.removeEventListener("pointerup", up, true);
    window.removeEventListener("pointercancel", finish, true);
    window.removeEventListener("keydown", esc, true);
    document.body.classList.remove("dragging");
    current = null;
    changed();
  };
  const up = (ev: PointerEvent) => {
    const was = dragging;
    finish();
    if (was) on.drop(placeTargetAt(ev.clientX, ev.clientY, pane));
    else on.click?.();
  };
  const esc = (ev: KeyboardEvent) => {
    if (ev.key !== "Escape") return;
    ev.preventDefault();
    finish();
  };
  window.addEventListener("pointermove", move, true);
  window.addEventListener("pointerup", up, true);
  window.addEventListener("pointercancel", finish, true);
  window.addEventListener("keydown", esc, true);
}
