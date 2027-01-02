// The zoom ladder (One layout, P7, Arugula #2468): in a work section the
// list, the thing, its agent and the agent's pane are one ladder. `↵` steps
// in (a row of the list opens in the thing and folds the list; a card's or
// a Doc's thing goes to its agent; `f` takes the agent full screen), Esc
// steps out one, and `[` `]` and `n` move along the list without leaving
// the thing. The list (./work-list) says here what its rows are; the frame
// (./work-frame) has the keys.
//
// No Preact here, so the node tests read it.

import type { Sibling } from "./siblings";
import { openAgent } from "./width.ts";

/** The step of the ladder focus is on: null outside a work section. */
export type Rung = "list" | "thing" | "agent";

interface Listed {
  /** In the list's order (the ones that want you first). */
  rows: Sibling[];
  /** The open one's key. */
  current?: string;
  open: (row: Sibling) => void;
}

let listed: Listed | null = null;

/** The list drawn now, its rows and how one opens: the last drawn wins. */
export function listRows(l: Listed): () => void {
  listed = l;
  return () => void (listed === l && (listed = null));
}

/** The sibling `by` rows from the open one (`[` -1, `]` +1), none past either end. */
export function stepOf(rows: readonly Sibling[], current: string | undefined, by: number): Sibling | undefined {
  const at = rows.findIndex((r) => r.key === current);
  if (at < 0) return by > 0 ? rows[0] : rows[rows.length - 1];
  return rows[at + by];
}

/** The next one that wants you after the open one, round to the first (`n`); never the open one. */
export function nextNeedOf(rows: readonly Sibling[], current: string | undefined): Sibling | undefined {
  const at = rows.findIndex((r) => r.key === current);
  const after = [...rows.slice(at + 1), ...rows.slice(0, Math.max(at, 0))];
  return after.find((r) => r.need && r.key !== current);
}

/** Open the sibling `by` rows along; whether there was one. */
export function step(by: number): boolean {
  const to = listed && stepOf(listed.rows, listed.current, by);
  if (!to || !listed) return false;
  listed.open(to);
  return true;
}

/** Open the next one that wants you; whether there was one. */
export function nextNeed(): boolean {
  const to = listed && nextNeedOf(listed.rows, listed.current);
  if (!to || !listed) return false;
  listed.open(to);
  return true;
}

/** Whether a list is drawn, and whether any of its others wants you. */
export const hasList = () => !!listed?.rows.length;
export const hasNeed = () => !!listed && !!nextNeedOf(listed.rows, listed.current);

/** Where focus goes once the page has drawn what a step opened. */
let pending: "list" | "thing" | null = null;
export const focusNext = (to: "list" | "thing" | null) => void (pending = to);
/** The pending focus, once: the list or the frame takes it as it draws. */
export function takeFocus(to: "list" | "thing"): boolean {
  if (pending !== to) return false;
  pending = null;
  return true;
}

/** The rung `el` (focus) is on; null outside a work frame. Focus on
 * nothing is the thing's. A board's agent column is inside its thing (the
 * desk's own), still the agent's rung. */
export function rungOf(el: Element | null): Rung | null {
  if (!el || el === document.body) return document.querySelector("[data-work-frame]") ? "thing" : null;
  if (!el.closest("[data-work-frame]")) return null;
  if (el.closest("[data-work-list]")) return "list";
  if (el.closest("[data-agent-column], [data-kit=panel]")) return "agent";
  return "thing";
}

/** The frame focus is in (the innermost: a Doc in a board's pane has its
 * own), else the page's. */
function frameAt(): Element | null {
  return document.activeElement?.closest?.("[data-work-frame]") ?? document.querySelector("[data-work-frame]");
}

/** The nearest frame out from focus that has a list: a Doc in a board's
 * pane has none, so its list is the board's. */
export function listFrame(): Element | null {
  for (let f = frameAt(); f; f = f.parentElement?.closest("[data-work-frame]") ?? null) if (f.querySelector(":scope > [data-work-list]")) return f;
  return null;
}

/** Focus the frame's thing (a board's, which keeps its own focus, for now). */
export function focusThing() {
  const thing = frameAt()?.querySelector<HTMLElement>(":scope > .k-work-thing");
  if (!thing) return;
  if (!thing.hasAttribute("tabindex")) {
    thing.tabIndex = -1;
    thing.addEventListener("blur", () => thing.removeAttribute("tabindex"), { once: true });
  }
  thing.focus({ preventScroll: true });
}

const LINES = ":scope > [data-work-list='open'] [data-work-row] > .k-row-line";
const lines = () => [...(listFrame()?.querySelectorAll<HTMLElement>(LINES) ?? [])];

/** Focus the list's open row, else its first. */
export function focusList(): boolean {
  const all = lines();
  const row = all.find((l) => l.hasAttribute("aria-current")) ?? all[0];
  row?.focus();
  return !!row;
}

/** Move focus `by` rows along the list (`j` `k`), none past either end. */
export function moveInList(by: number) {
  const all = lines();
  const at = all.indexOf(document.activeElement as HTMLElement);
  all[Math.max(0, Math.min(all.length - 1, at < 0 ? 0 : at + by))]?.focus();
}

/** The row focus is on in the list, by its key. */
export const focusedRow = (): string | undefined => (document.activeElement?.closest?.("[data-work-list] [data-work-row]") as HTMLElement | null)?.dataset.workRow;

/** Open the row `key` of the list (`↵`). */
export function openRow(key: string): boolean {
  const to = listed?.rows.find((r) => r.key === key);
  if (!to || !listed) return false;
  listed.open(to);
  return true;
}

const COLUMN = ":scope > [data-agent-column], :scope > .k-work-thing .board-desk-side > [data-agent-column]";

/** Focus the agent column's panel: the frame's, or a board desk's own. A
 * column folded by the width (./width) opens over the thing first. */
export function focusAgent(): boolean {
  const frame = frameAt();
  const col = frame?.querySelector<HTMLElement>(COLUMN);
  // It focuses its panel as it opens.
  if (col?.dataset.agentFold === "strip") return (openAgent(), true);
  const p = frame?.querySelector<HTMLElement>(":scope > [data-agent-column] [data-kit=panel], :scope > .k-work-thing .board-desk-side [data-kit=panel]");
  p?.focus();
  return !!p;
}
