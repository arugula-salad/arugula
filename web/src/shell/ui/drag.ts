// Dragging panes and tabs, as a place's drag (the kit's
// panes/drag-drop.ts, which both share). A drag starts on a pane's grip or
// a tab and becomes a real drag after a few pixels; until then it's a
// click. While dragging, the element under the pointer decides the drop
// target:
//
// - a pane (`data-pane`): the edge nearest the pointer, or the middle;
// - a tab in the tab bar (`data-tab-index`): before or after it;
// - the rest of the tab bar: the end.
//
// The UI draws the target from `drag.current` and turns the drop into an
// intent.

import type { Edge, PaneId, TabId } from "../../shared/proto";
import { edgeAt, indexAt, trackDrag } from "../../shared/kit/panes/drag-drop";

export type Dragged = { kind: "pane"; pane: PaneId } | { kind: "tab"; tab: TabId };

export type Target = { kind: "pane"; pane: PaneId; edge: Edge } | { kind: "tabbar"; index: number } | null;

export interface DragState {
  what: Dragged;
  label: string;
  x: number;
  y: number;
  target: Target;
}

let current: DragState | null = null;
const listeners = new Set<() => void>();
const changed = () => listeners.forEach((fn) => fn());

export const drag = {
  get current() {
    return current;
  },
  subscribe(fn: () => void) {
    listeners.add(fn);
    return () => listeners.delete(fn);
  },
};

export function targetAt(x: number, y: number): Target {
  const el = document.elementFromPoint(x, y);
  const pane = el?.closest<HTMLElement>("[data-pane]");
  if (pane) return { kind: "pane", pane: Number(pane.dataset.pane), edge: edgeAt(pane, x, y) };
  const tab = el?.closest<HTMLElement>("[data-tab-index]");
  if (tab) return { kind: "tabbar", index: indexAt(tab, Number(tab.dataset.tabIndex), x) };
  if (el?.closest("[data-tab-bar]")) {
    return { kind: "tabbar", index: Number.MAX_SAFE_INTEGER };
  }
  return null;
}

/** Start tracking a possible drag. `onClick` runs if the pointer is
 * released without moving; `onDrop` runs at the end of a real drag. */
export function startDrag(
  e: PointerEvent,
  what: Dragged,
  label: string,
  handlers: { onDrop: (what: Dragged, target: Target) => void; onClick?: () => void; onHover?: (t: Target) => void },
) {
  if (e.button !== 0) return;
  trackDrag(e, {
    move: (x, y) => {
      const target = targetAt(x, y);
      current = { what, label, x, y, target };
      handlers.onHover?.(target);
      changed();
    },
    drop: (x, y) => handlers.onDrop(what, targetAt(x, y)),
    click: handlers.onClick,
    end: () => {
      current = null;
      changed();
    },
  });
}
