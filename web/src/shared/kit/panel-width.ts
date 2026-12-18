// The agent panel's width (./panel.tsx; Arugula #2383): as wide as its
// reader drags its left edge, from PANEL_MIN to PANEL_MAX. Dragged on past
// the least by PANEL_SNAP it folds to its strip; back again, without
// letting go, it opens at the least and follows the pointer from there.
// `[` and `]` step between the widths it had before (320, 420, 600).
// Kept per person: the account's prefs (`panel`, shared/seen.ts, so it
// follows them across devices), and this browser's copy for the first
// paint. Run with `node --experimental-strip-types`.

export const PANEL_MIN = 320;
export const PANEL_W = 420;
export const PANEL_MAX = 760;
/** How far past the least a drag goes before the panel folds, in px. */
export const PANEL_SNAP = 120;
/** What a drag leaves the page beside the panel, at least. */
export const PAGE_MIN = 480;
/** The stops `[` and `]` step between. */
export const STOPS = [320, 420, 600] as const;
/** An arrow key on the edge's handle moves it this far. */
export const ARROW_STEP = 24;

export interface PanelSize {
  w: number;
  shut: boolean;
}

/** The widest the panel may be in a window `win` wide. */
export const widest = (win = Infinity) => Math.max(PANEL_MIN, Math.min(PANEL_MAX, win - PAGE_MIN));

export const clampWidth = (w: number, win = Infinity) => Math.round(Math.max(PANEL_MIN, Math.min(widest(win), w)));

/** A kept size, if it is one: the default otherwise. */
export function sizeOf(v: unknown): PanelSize | null {
  const s = v as Partial<PanelSize> | null;
  if (!s || typeof s !== "object" || typeof s.w !== "number" || !Number.isFinite(s.w)) return null;
  return { w: clampWidth(s.w), shut: !!s.shut };
}

/** Where a drag that began at width `w0` puts the panel once the pointer
 * has moved `dx` px (left is negative, and widens it). */
export function dragged(w0: number, dx: number, win = Infinity): PanelSize {
  const raw = w0 - dx;
  if (raw < PANEL_MIN - PANEL_SNAP) return { w: PANEL_MIN, shut: true };
  return { w: clampWidth(raw, win), shut: false };
}

/** `[` (-1) or `]` (+1) from width `w`: the next stop that way. */
export function stepped(w: number, by: 1 | -1): number {
  const next = by > 0 ? STOPS.find((s) => s > w) : [...STOPS].reverse().find((s) => s < w);
  return next ?? (by > 0 ? Math.max(w, STOPS[STOPS.length - 1]!) : STOPS[0]);
}

// What's over the panel (the Overview's Needs you; Arugula #2384) is at
// most a share of the column, which the divider under it sets: from
// ABOVE_MIN to ABOVE_MAX, so the chat under it keeps its room. Kept per
// person in the account's prefs (ABOVE_PREF), which what's over the panel
// reads for its own max-height (Needs you's); none kept, half (kit.css).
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
