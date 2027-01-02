// What's over the agent panel (the Overview's Needs you; Arugula #2384) is at
// most a share of the column, which the divider under it sets: from
// ABOVE_MIN to ABOVE_MAX, so the chat under it keeps its room. Kept per
// person in the account's prefs (ABOVE_PREF), which what's over the panel
// reads for its own max-height (Needs you's); none kept, half (kit.css).
// The panel's own width is never dragged (One layout, Arugula #2465).
// Run with `node --experimental-strip-types`.
export const ABOVE_PREF = "panel.above";
export const ABOVE_MIN = 0.12;
export const ABOVE_MAX = 0.8;
/** An arrow key on the divider moves it this share of the column. */
export const ABOVE_STEP = 0.05;

export const clampAbove = (f: number) => Math.round(Math.max(ABOVE_MIN, Math.min(ABOVE_MAX, f)) * 1000) / 1000;

/** A kept share, if it is one. */
export const aboveOf = (v: unknown): number | null => (typeof v === "number" && Number.isFinite(v) ? clampAbove(v) : null);

/** A share as a max-height. */
export const abovePct = (f: number) => `${Math.round(f * 1000) / 10}%`;
