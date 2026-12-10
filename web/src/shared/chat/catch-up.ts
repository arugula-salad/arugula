// When a page catches up with what its live stream may have missed
// (Arugula #2109): a `resync`, or a stream that started over with no
// `Last-Event-ID`. One catch-up runs at once; one that follows within a
// minute of the last waits, twice as long each time, so a stream that keeps
// lagging doesn't re-read the page over and over. What's open on the page
// is then re-read a few at a time, not all at once.

/** Catch-ups this soon after the last one wait. */
export const QUIET_MS = 60_000;
/** The first wait, then twice that each time, up to `MOST_MS`. */
export const FIRST_WAIT_MS = 5_000;
export const MOST_MS = 30_000;
/** The page's objects are re-read over about this long. */
export const SPREAD_MS = 3_000;
/** And at least this far apart, at most this far. */
const LEAST_GAP_MS = 50;
const MOST_GAP_MS = 500;

/** The last catch-up: when it ran, and how long it waited. */
export interface Ran {
  at: number;
  wait: number;
}

/** When a catch-up asked for at `now` runs, after `last`: at once after a
 * quiet minute, else `wait` after the last one ran, that wait twice the
 * last's (at least `FIRST_WAIT_MS`, at most `MOST_MS`). */
export function plan(now: number, last: Ran | null): Ran {
  if (!last || now - last.at >= QUIET_MS) return { at: now, wait: 0 };
  const wait = Math.min(MOST_MS, Math.max(FIRST_WAIT_MS, last.wait * 2));
  return { at: Math.max(now, last.at + wait), wait };
}

/** The time between two of `n` objects' re-reads. */
export function gapOf(n: number): number {
  return Math.min(MOST_GAP_MS, Math.max(LEAST_GAP_MS, Math.floor(SPREAD_MS / Math.max(1, n))));
}
