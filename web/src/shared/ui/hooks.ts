import { useEffect, useState } from "preact/hooks";
import { MID, PHONE, PHONE_LANDSCAPE } from "./phone";

// The phone queries live in `./phone`, which imports nothing, so a page
// without Preact (the terminal's share page, through `terminal-view`) can
// read them (Arugula #1620).
export { MID, PHONE, PHONE_LANDSCAPE, SHORT_TOUCH } from "./phone";

/** Re-render whenever a store announces a change. A store that arrives
 * after the first render (a fleet a boot resolves) goes in `deps`, or its
 * changes go unheard: the first render subscribed to nothing (Arugula #2017). */
export function useSubscribe(subscribe: (fn: () => void) => () => void, deps: unknown[] = []) {
  const [, setTick] = useState(0);
  useEffect(() => {
    const bump = () => setTick((t) => t + 1);
    const unsubscribe = subscribe(bump);
    // Changes between the first render and now went unheard (the daemon's
    // hello can beat this effect); catch up once.
    bump();
    return unsubscribe;
  }, deps);
}

/** True on a phone (`PHONE`), tracking window resizes and turns. */
export function usePhone(): boolean {
  return useMedia(PHONE);
}

/** True at `MID` or narrower, a phone too. */
export function useMid(): boolean {
  return useMedia(MID);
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
