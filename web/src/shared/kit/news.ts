// News (Joy, #1690): what changed, said with a little motion, never a win.
// An ask or a post arrives (it slides in, an ask's tick pulses), a count goes
// up (it bumps), a done count goes up (the number rolls in), a run fails (its
// mark nudges). Each is one CSS animation of transform and opacity under
// 0.5s, keyed by an attribute put on for a moment: data-arrive, data-bump,
// data-roll, data-nudge (kit.css). Unlike a win, news plays at once while
// you type, and nothing plays on a page's first draw or with Motion off.

import { useEffect, useLayoutEffect, useRef } from "preact/hooks";

export type News = "arrive" | "bump" | "roll" | "nudge";

/** How long its attribute stays: past the longest (an ask's three pulses). */
const ON_MS = 600;

/** Motion off (./win.ts's data-motion), read here so the Doc renderer's
 * counts don't bring win.ts and the keys with them. */
const still = () => typeof document === "undefined" || document.documentElement.dataset.motion === "off";

const timers = new WeakMap<Element, ReturnType<typeof setTimeout>>();

/** A count went up since its last read: never on its first. */
export const wentUp = (before: number | undefined, now: number) => before !== undefined && now > before;

/** Plays `news` on `el` once, from the start if it's already playing. */
export function play(el: Element | null | undefined, news: News) {
  if (!el || still()) return;
  const attr = `data-${news}`;
  el.removeAttribute(attr);
  void (el as HTMLElement).offsetWidth;
  el.setAttribute(attr, "");
  clearTimeout(timers.get(el));
  timers.set(
    el,
    setTimeout(() => el.removeAttribute(attr), ON_MS),
  );
}

/** A ref for what shows `n`: it plays `news` (a bump) when `n` goes up. */
export function useBump<T extends Element>(n: number, news: News = "bump") {
  const ref = useRef<T>(null);
  const was = useRef<number | undefined>(undefined);
  useEffect(() => {
    if (wentUp(was.current, n)) play(ref.current, news);
    was.current = n;
  }, [n]);
  return ref;
}

/** A list (`ref`): each child matching `items` (by its `key` attribute)
 * that wasn't there at its last draw arrives. The first draw only looks,
 * and so does the first after `scope` changes (another room); until it's
 * `ready` (read), nothing counts. `newer`: only keys above every one seen
 * (a post, not older ones read in above). */
export function useArrivals(ref: { current: Element | null }, items: string, key: string, { scope, ready = true, newer = false }: { scope?: string; ready?: boolean; newer?: boolean } = {}) {
  const seen = useRef<{ scope?: string; ids: Set<string>; top: number } | null>(null);
  useLayoutEffect(() => {
    if (!ready) return void (seen.current = null);
    const els = [...(ref.current?.querySelectorAll(items) ?? [])];
    const keyOf = (e: Element) => e.getAttribute(key) ?? "";
    const ids = new Set(els.map(keyOf));
    const top = Math.max(-Infinity, ...els.map((e) => Number(keyOf(e)) || -Infinity));
    const was = seen.current?.scope === scope ? seen.current : null;
    if (was) for (const e of els) if (!was.ids.has(keyOf(e)) && (!newer || Number(keyOf(e)) > was.top)) play(e, "arrive");
    seen.current = { scope, ids, top };
  });
}

/** A ref for a state's mark: it nudges when the state turns failing. */
export function useNudge<T extends Element>(state: string) {
  const ref = useRef<T>(null);
  const was = useRef<string | null>(null);
  useEffect(() => {
    if (was.current !== null && was.current !== state && state === "failing") play(ref.current, "nudge");
    was.current = state;
  }, [state]);
  return ref;
}
