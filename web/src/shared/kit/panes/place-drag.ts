// Dragging a place's panes and tabs (Arugula #1589, #1897), as Machines'
// drag (src/shell/ui/drag.ts), on what both share (./drag-drop.ts): a
// press on a pane's title row, or on a tab, becomes a drag after a few
// pixels, else it's a click. While dragging, what's under the pointer is
// the target, as in Machines:
//
// - a pane (`data-place-pane`): the edge nearest the pointer within 30% of
//   it, else its middle (a swap; a tab has no middle);
// - a tab (`data-place-tab-index`): before or after it; the rest of the
//   strip (`data-place-tabs`): its end. A pane dropped there is a tab of its
//   own, a tab moves there.
//
// The page draws the target from `placeDrag.current` and turns the drop
// into a layout change.

import type { LayoutEdge } from "../../proto";
import { edgeAt, indexAt, trackDrag } from "./drag-drop";

/** A pane, or a tab with its panes (it never drops onto its own). */
export type PlaceDragged = { kind: "pane"; pane: string } | { kind: "tab"; tab: string; panes: string[] };

export type PlaceTarget = { kind: "pane"; pane: string; edge: LayoutEdge } | { kind: "tabbar"; index: number } | null;

export interface PlaceDrag {
  what: PlaceDragged;
  label: string;
  x: number;
  y: number;
  target: PlaceTarget;
}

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

export function placeTargetAt(x: number, y: number): PlaceTarget {
  const el = document.elementFromPoint(x, y);
  const pane = el?.closest<HTMLElement>("[data-place-pane]");
  if (pane) return { kind: "pane", pane: pane.dataset.placePane!, edge: edgeAt(pane, x, y) };
  const tab = el?.closest<HTMLElement>("[data-place-tab-index]");
  if (tab) return { kind: "tabbar", index: indexAt(tab, Number(tab.dataset.placeTabIndex), x) };
  if (el?.closest("[data-place-tabs]")) return { kind: "tabbar", index: Number.MAX_SAFE_INTEGER };
  return null;
}

/** Whether `what` may drop on `t`, as in Machines: a pane on any other
 * pane, a tab on another tab's pane's edge, either on the strip. */
export function placeDropAllowed(what: PlaceDragged, t: Exclude<PlaceTarget, null>): boolean {
  if (t.kind !== "pane") return true;
  if (what.kind === "pane") return what.pane !== t.pane;
  return t.edge !== "center" && !what.panes.includes(t.pane);
}

/** Start a possible drag of `what`: `drop` at the end of a real drag (with
 * a target it may drop on), `click` if it never moved. A press on a button
 * in a pane's title row is the button's, unless the button is what drags
 * (`handle`: a tab). */
export function startPlaceDrag(e: PointerEvent, what: PlaceDragged, label: string, on: { drop: (target: Exclude<PlaceTarget, null>) => void; click?: () => void; handle?: boolean }) {
  if (e.button !== 0 || (!on.handle && (e.target as HTMLElement).closest("button, a, input, select, textarea"))) return;
  trackDrag(e, {
    move: (x, y) => {
      current = { what, label, x, y, target: placeTargetAt(x, y) };
      changed();
    },
    drop: (x, y) => {
      const t = placeTargetAt(x, y);
      if (t && placeDropAllowed(what, t)) on.drop(t);
    },
    click: on.click,
    end: () => {
      current = null;
      changed();
    },
  });
}
