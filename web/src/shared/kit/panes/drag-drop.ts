// What every pane and tab drag shares, Machines' (src/shell/ui/drag.ts)
// and a place's (./place-drag.ts) alike (Arugula #1897): a press becomes a
// drag after a few pixels, else it's a click; Escape drops nothing; over a
// pane, the edge nearest the pointer within 30% of it is the target, else
// its middle; over a tab, before or after it, by which half; resting on a
// tab while dragging a pane shows it. Each says what its targets are by its
// own data attributes and turns the drop into its own change.

import type { LayoutEdge } from "../../proto";

const THRESHOLD = 5;
/** Within this fraction of a pane's edge, the drop goes to that edge. */
const EDGE_ZONE = 0.3;
/** How long a pane dragged over a tab rests there before the tab shows, in ms. */
const REST_MS = 500;

/** The edge of `el` nearest (x, y), or its middle. */
export function edgeAt(el: Element, x: number, y: number): LayoutEdge {
  const r = el.getBoundingClientRect();
  const fx = (x - r.left) / r.width;
  const fy = (y - r.top) / r.height;
  const edges: [LayoutEdge, number][] = [
    ["left", fx],
    ["right", 1 - fx],
    ["top", fy],
    ["bottom", 1 - fy],
  ];
  const [edge, dist] = edges.reduce((a, b) => (b[1] < a[1] ? b : a));
  return dist < EDGE_ZONE ? edge : "center";
}

/** Where a drop on tab `el`, the `i`th, lands in its strip: before it or after it. */
export const indexAt = (el: Element, i: number, x: number): number => {
  const r = el.getBoundingClientRect();
  return x < r.left + r.width / 2 ? i : i + 1;
};

/** Track a press that may become a drag: `move` with each pointer move once
 * it's a drag, `drop` where it's let go, `click` if it never moved, `end`
 * whichever way it ends (Escape and a cancel too). Listens on the window:
 * what was grabbed can go mid-drag (its tab switched away from). */
export function trackDrag(e: PointerEvent, on: { move: (x: number, y: number) => void; drop: (x: number, y: number) => void; click?: () => void; end: () => void }) {
  const sx = e.clientX;
  const sy = e.clientY;
  let dragging = false;
  const move = (ev: PointerEvent) => {
    if (!dragging && Math.hypot(ev.clientX - sx, ev.clientY - sy) < THRESHOLD) return;
    if (!dragging) {
      dragging = true;
      document.body.classList.add("dragging");
    }
    on.move(ev.clientX, ev.clientY);
  };
  const finish = () => {
    window.removeEventListener("pointermove", move, true);
    window.removeEventListener("pointerup", up, true);
    window.removeEventListener("pointercancel", finish, true);
    window.removeEventListener("keydown", esc, true);
    document.body.classList.remove("dragging");
    on.end();
  };
  const up = (ev: PointerEvent) => {
    const was = dragging;
    finish();
    if (was) on.drop(ev.clientX, ev.clientY);
    else on.click?.();
  };
  const esc = (ev: KeyboardEvent) => {
    if (ev.key !== "Escape" || !dragging) return;
    ev.preventDefault();
    finish();
  };
  window.addEventListener("pointermove", move, true);
  window.addEventListener("pointerup", up, true);
  window.addEventListener("pointercancel", finish, true);
  window.addEventListener("keydown", esc, true);
}

/** While a pane is dragged (`pane()` gives the pointer), resting on a tab
 * (the element with `attr`, its value the tab) for half a second picks it,
 * so the pane can be dropped into that tab's panes. The unsubscribe. */
export function restToPick(subscribe: (fn: () => void) => () => void, pane: () => { x: number; y: number } | null, attr: string, pick: (tab: string) => void): () => void {
  let timer: number | undefined;
  let over: string | null = null;
  const off = subscribe(() => {
    const at = pane();
    const id = (at && document.elementFromPoint(at.x, at.y)?.closest<HTMLElement>(`[${attr}]`)?.getAttribute(attr)) ?? null;
    if (id === over) return;
    over = id;
    clearTimeout(timer);
    if (id !== null) timer = window.setTimeout(() => pick(id), REST_MS);
  });
  return () => (clearTimeout(timer), off());
}
