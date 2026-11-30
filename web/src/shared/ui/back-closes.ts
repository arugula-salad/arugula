// Back shuts what is open over the page (Arugula #1549, #1609): a phone's
// back gesture, or the browser's Back, closes the sheet, menu, Go to… or
// thread on top, as a native one does, and leaves the page under it where it
// was. Only then does Back leave the page.
//
// While one is open, the page has an entry of its own on top: the same
// address and state (chat's marks, chat-nav.ts) with a token. Back pops it
// and shuts the one it was for; neither the router nor the page hears that
// Back. Shut any other way, its entry is popped if it's still on top (after
// the task that shut it, so one opened in its place takes the entry over).
// If something went somewhere first (an item that opens a thread), the entry
// stays under it, spent, and a Back that lands on it passes on over it.
//
// What opens one stacks: a menu over a sheet has an entry over the sheet's,
// and each Back shuts one. The address put right while one is open (Running
// taking `?running` off it) is kept when its entry is popped.

import { useLayoutEffect, useRef } from "preact/hooks";

const KEY = "arugula.sheet";
/** Tokens of this page load: a reload's old entries are never ours. */
const boot = `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;
let tokens = 0;
/** Our entries, bottom first, by token: open, or shut by hand and not yet popped. */
let entries: string[] = [];
/** What each open one's Back calls. */
const live = new Map<string, () => void>();
/** Backs that only pop our own entries: their popstate is no one else's. */
let ours = 0;
/** The address while our entries were on top, for the entry they uncover. */
let keep: string | null = null;
/** The address when one was last shut by hand, before its entry is popped. */
let shutAt: string | null = null;
const here = () => location.pathname + location.search + location.hash;
/** Our entries under this index are under a page gone to since: Back to a
 * page's own entry shuts only those over it. */
let floor = 0;

const tokenOf = (s: unknown) => (s && typeof s === "object" ? ((s as Record<string, unknown>)[KEY] as string | undefined) : undefined);
const onTop = () => {
  const t = tokenOf(history.state);
  return t !== undefined && t === entries.at(-1) ? t : undefined;
};

// A route put right while one is open (a replace) keeps its token, so its
// entry is still known as ours. A step to a new place from one takes its
// entry; any other puts ours under it.
const replace = history.replaceState.bind(history);
const push = history.pushState.bind(history);
history.pushState = (data: unknown, unused: string, url?: string | URL | null) => {
  const t = tokenOf(data) === undefined ? onTop() : undefined;
  if (t !== undefined) {
    // Going somewhere from what's open (a row of Go to…, Open anything):
    // the new page takes its entry, so it's never popped (that would undo
    // the step) and Back goes to the page it was opened over.
    entries.pop();
    live.delete(t);
    floor = entries.length;
    replace(data, unused, url);
    return;
  }
  if (tokenOf(data) === undefined) floor = entries.length;
  push(data, unused, url);
};
history.replaceState = (data: unknown, unused: string, url?: string | URL | null) => {
  const t = onTop();
  const kept = t !== undefined && tokenOf(data) === undefined ? { ...(data && typeof data === "object" ? data : {}), [KEY]: t } : data;
  replace(kept, unused, url);
};

// A link to `#…` on this page (`/#developer`) is a step to a new entry
// that fires popstate too: not a Back. The Navigation API says which.
let stepped = false;
(globalThis as { navigation?: EventTarget }).navigation?.addEventListener("navigate", (e) => {
  const n = e as Event & { navigationType?: string; destination?: { sameDocument?: boolean } };
  stepped = n.navigationType !== "traverse";
  if (n.destination?.sameDocument === false) leaving = true;
});

// Leaving the page (Arugula #1638): another one is on its way (a link, the
// address bar, a reload). A Back sent now isn't applied until it has come,
// so it would abort it or take the new page back: none is sent. What was
// shut stays under the page left, spent. A page put back (Back to it from
// the next, or a leaving that was called off and Back pressed) is here.
let leaving = false;
addEventListener("beforeunload", () => (leaving = true));
addEventListener("pagehide", () => (leaving = true));
addEventListener("pageshow", () => (leaving = false));

// Capture, at the window: before the router's own listener.
addEventListener(
  "popstate",
  (e) => {
    // A Back on this page: it's still here (a leaving called off). A Back
    // passed on below is sent in answer to it, so no load is under way.
    leaving = false;
    if (stepped) {
      // Ours are under it now, as under any step to a new place.
      stepped = false;
      floor = entries.length;
      return;
    }
    if (ours) {
      ours--;
      e.stopImmediatePropagation();
      if (keep !== null && keep !== here()) replace(history.state, "", keep);
      keep = null;
      if (!ours) {
        for (const tok of waiting.splice(0)) if (live.has(tok)) enter(tok);
        if (again) ((again = false), flush());
      }
      return;
    }
    const t = tokenOf(history.state);
    const mine = t === undefined ? -1 : entries.indexOf(t);
    const at = mine === -1 ? floor - 1 : mine;
    const over = entries.splice(at + 1);
    floor = Math.min(floor, entries.length);
    let shut = false;
    for (const tok of over.reverse()) {
      const fn = live.get(tok);
      live.delete(tok);
      if (fn) (fn(), (shut = true));
    }
    // A spent one, or one shut by hand: on to the entry under it, which the router hears.
    if (t !== undefined && !live.has(t)) {
      if (mine !== -1) entries.splice(mine);
      floor = Math.min(floor, entries.length);
      e.stopImmediatePropagation();
      history.back();
      return;
    }
    if (!over.length) return;
    e.stopImmediatePropagation();
    if (shut) return;
    // A Back before the ones shut by hand were popped: they go, the address
    // they had stays, and the Back goes on to the page.
    if (shutAt !== null && shutAt !== here()) replace(history.state, "", shutAt);
    history.back();
  },
  true,
);

let flushing = false;
/** One shut while a pop was on its way: popped once that lands. */
let again = false;
/** Ones opened while a pop was on its way: their entries go on once it lands. */
const waiting: string[] = [];
/** Pop the entries on top that were shut by hand. */
function flush() {
  // The address is the one being left until the pop lands: wait for it.
  if (ours) return void (again = true);
  if (flushing) return;
  flushing = true;
  // Straight after the render that shut it (one opened in the same render
  // has taken its entry over by then), before a reload or a step from
  // outside the page can start: a pop still on its way would abort it.
  queueMicrotask(() => {
    flushing = false;
    if (ours) return void (again = true);
    // Gone somewhere since, or going: what's under it stays, spent.
    if (leaving || onTop() === undefined) return;
    let n = 0;
    while (entries.length && !live.has(entries.at(-1)!)) (entries.pop(), n++);
    if (!n) return;
    ours++;
    keep = here();
    history.go(-n);
  });
}

/** Put `token`'s entry on top: over the page, or in place of one shut by
 * hand that hasn't been popped yet. */
function enter(token: string) {
  const state = history.state && typeof history.state === "object" ? history.state : {};
  const top = onTop();
  if (top !== undefined && !live.has(top)) {
    entries.pop();
    replace({ ...state, [KEY]: token }, "");
  } else push({ ...state, [KEY]: token }, "");
  entries.push(token);
}

/** While `on`, Back calls `close` instead of leaving the page. */
export function useBackCloses(on: boolean, close: () => void) {
  const closer = useRef(close);
  closer.current = close;
  useLayoutEffect(() => {
    if (!on) return;
    const token = `${boot}.${++tokens}`;
    live.set(token, () => closer.current());
    // Its entry goes on once it's drawn, a frame after it opens (Arugula
    // #1638): what shuts sooner (a menu reshaped as a window turns into a
    // phone's) puts none on, so has none to pop. A pop sent then is still on
    // its way a moment later, and a page gone to in that moment came back.
    let frame = requestAnimationFrame(() => {
      frame = 0;
      if (!live.has(token) || leaving) return;
      // A pop on its way would take a new entry instead of its own: wait for it.
      if (ours) waiting.push(token);
      else enter(token);
    });
    return () => {
      if (frame) return void (cancelAnimationFrame(frame), live.delete(token));
      if (!live.delete(token)) return; // Back shut it: its entry is gone already.
      // Not on yet (a pop was on its way): nothing to pop.
      if (!entries.includes(token)) return;
      shutAt = here();
      flush();
    };
  }, [on]);
}
