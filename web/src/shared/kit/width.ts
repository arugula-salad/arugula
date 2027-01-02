// How a work section folds by the window's width (One layout, P11, Arugula
// #2469; Doc pdc_890db0d03e973e15d14c5cde9f33fa4e). From 1200 px all four
// parts show (the rail, the list, the thing and its agent). From 900 to
// 1200 one column folds to a strip: ✦ when it's the one in the agent column
// (nobody else in charge), the list when anyone else is. Under 900 it's one
// part at a time, in the ladder's order: the list, the thing, the agent. The
// order is the rule: nothing reorders, it only folds. Never a setting.
//
// A phone keeps its own (Arugula #2480, until #2477's): the frame draws no
// fold there. The CSS reads the frame's `data-fold`, not these queries.
// No Preact here, so the node tests read it; ./frame-fold has the hooks.

import { PHONE } from "../ui/phone.ts";

/** How the window folds a work section: all four parts, one column folded, or one part at a time. */
export type Fold = "four" | "mid" | "one";

/** Under 1200 px, one column folds. */
export const MID_FOLD = "(max-width: 1199.98px)";
/** Under 900 px, one part at a time. */
export const ONE_PART = "(max-width: 899.98px)";

/** The window's fold now; null on a phone, or where there's no window. */
export function foldNow(): Fold | null {
  if (typeof matchMedia !== "function" || matchMedia(PHONE).matches) return null;
  return matchMedia(ONE_PART).matches ? "one" : matchMedia(MID_FOLD).matches ? "mid" : "four";
}

/** Call `fn` when the fold may have changed; the answer stops that. */
export function onFold(fn: () => void): () => void {
  if (typeof matchMedia !== "function") return () => {};
  const all = [PHONE, MID_FOLD, ONE_PART].map((q) => matchMedia(q));
  all.forEach((m) => m.addEventListener?.("change", fn));
  return () => all.forEach((m) => m.removeEventListener?.("change", fn));
}

/** Whether the agent column folds to its strip: at mid widths when ✦ fills it, and under 900 always. */
export const agentFolds = (fold: Fold | null, chiefFills: boolean): boolean => fold === "one" || (fold === "mid" && chiefFills);

/** Whether the window's width folds the list: under 900 always, at mid widths unless ✦ is the one in the column (or there's no column). */
export const widthFoldsList = (fold: Fold | null, column: "none" | "chief" | "other"): boolean => fold === "one" || (fold === "mid" && column === "other");

// The folded agent column opened over the thing: one for the window, as the
// list's fold is (./list-fold). Its strip, `↵` to the agent and `s` open it;
// Esc back to the thing, a click outside it and the width unfolding shut it.
let flown = false;
const flyers = new Set<() => void>();
const fly = (to: boolean) => {
  if (to === flown) return;
  flown = to;
  flyers.forEach((fn) => fn());
};

/** Whether the folded column is open over the thing. */
export const agentFlown = () => flown;
export const openAgent = () => fly(true);
export const shutAgent = () => fly(false);
/** Call `fn` whenever it opens or shuts; the answer stops that. */
export function onAgentFly(fn: () => void): () => void {
  flyers.add(fn);
  return () => void flyers.delete(fn);
}
