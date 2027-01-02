// Whether the work sections' list is folded (One layout, P1 and P11,
// Arugula #2467): one state for the window, never a setting and never kept.
// Folded, the list is a strip beside the thing; a click on the strip or Esc
// opens it again. What folds it is someone else's: `↵` on a row (zoom,
// #2468) and a window too narrow for all four parts (#2469) call
// `foldList`, each with its reason, so one can undo its own fold and leave
// the other's. Under 1200 px the width folds it (./width): at mid widths a
// frame whose agent column is ✦'s draws it open all the same (✦ folds
// instead), and under 900 it's the first of the one part at a time.
//
// No Preact here, so the node tests read it; ./work-list has the hook.

import { foldNow, onFold } from "./width.ts";

/** Why the list is folded: a zoom into the thing, or the window's width. */
export type FoldReason = "zoom" | "width";

let folded: FoldReason | null = null;
const listeners = new Set<() => void>();

const set = (to: FoldReason | null) => {
  if (to === folded) return;
  folded = to;
  listeners.forEach((fn) => fn());
};

/** Why the list is folded now, or null while it shows. */
export const listFolded = (): FoldReason | null => folded;

/** Fold the list to its strip. A zoom's fold stays when the width's lifts. */
export const foldList = (reason: FoldReason = "zoom") => set(folded === "zoom" ? "zoom" : reason);

/** Open it: the strip's click, Esc, or the reason that folded it gone (only
 * that one's fold, when `reason` is given). */
export const openList = (reason?: FoldReason) => {
  if (!reason || folded === reason) set(null);
};

/** Call `fn` whenever it folds or opens; the answer stops that. */
export function onListFold(fn: () => void): () => void {
  listeners.add(fn);
  return () => void listeners.delete(fn);
}

// The width's fold follows the window: folded under 1200 px, open from it.
// Each change of fold folds it again, so the one part at a time starts on
// the thing whatever the list was at mid widths.
if (typeof matchMedia === "function") {
  const follow = () => (foldNow() === "four" ? openList("width") : foldList("width"));
  follow();
  onFold(follow);
}

// For the e2e specs: a fold of their own, as a zoom's.
if (typeof window !== "undefined") (window as unknown as { __arugulaListFold: unknown }).__arugulaListFold = { fold: foldList, open: openList, folded: listFolded };
