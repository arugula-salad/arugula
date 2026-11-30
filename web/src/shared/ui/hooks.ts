import { useEffect, useState } from "preact/hooks";

/** Re-render whenever a store announces a change. */
export function useSubscribe(subscribe: (fn: () => void) => () => void) {
  const [, setTick] = useState(0);
  useEffect(() => {
    const bump = () => setTick((t) => t + 1);
    const unsubscribe = subscribe(bump);
    // Changes between the first render and now went unheard (the daemon's
    // hello can beat this effect); catch up once.
    bump();
    return unsubscribe;
  }, []);
}

/** A phone, in either orientation (Arugula #1608): a window up to 700px
 * wide (a phone upright, or a narrow window on a computer, as before), or a
 * touch screen whose short side is under 500px (a phone on its side). A
 * tablet's short side is longer, and a mouse's window is a phone by its width
 * alone. The CSS's phone rules are this query, written out (CSS has no
 * variables in a media query): grep it to find them. */
export const PHONE = "(max-width: 700px), (pointer: coarse) and (max-height: 500px)";

/** A phone on its side by its short side, either way up: the part of
 * `PHONE` a narrower width rule (a menu's sheet, 600px) adds to its own. */
export const SHORT_TOUCH = "(pointer: coarse) and (max-height: 500px)";

/** A phone on its side (Arugula #1608): its places are a slim rail down
 * the left rather than the bar along the bottom. */
export const PHONE_LANDSCAPE = "(pointer: coarse) and (max-height: 500px) and (orientation: landscape)";

/** True on a phone (`PHONE`), tracking window resizes and turns. */
export function usePhone(): boolean {
  return useMedia(PHONE);
}

/** True on a phone on its side (`PHONE_LANDSCAPE`). */
export function usePhoneLandscape(): boolean {
  return useMedia(PHONE_LANDSCAPE);
}

/** Whether `query` matches, tracking window resizes. */
export function useMedia(query: string): boolean {
  const [on, setOn] = useState(() => matchMedia(query).matches);
  useEffect(() => {
    const m = matchMedia(query);
    const fn = () => setOn(m.matches);
    fn();
    m.addEventListener("change", fn);
    return () => m.removeEventListener("change", fn);
  }, [query]);
  return on;
}
