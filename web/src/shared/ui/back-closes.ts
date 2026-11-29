// Back shuts what is open over the page (Arugula #1549): a phone's back
// gesture on a message's sheet closes the sheet, as a native one does, and
// leaves the room under it where it was.
//
// While it's open, the page has an entry of its own on top: the same address
// and state (chat's marks, chat-nav.ts) with a token. Back pops it and shuts
// the sheet; neither the router nor chat hears that Back. Shut any other way,
// the entry is popped if it's still on top. If something went somewhere first
// (an item that opens a thread), the entry stays under it, spent, and a Back
// that lands on it passes on over it.

import { useEffect, useRef } from "preact/hooks";

const KEY = "arugula.sheet";
let open: { token: number; shut: () => void } | null = null;
let tokens = 0;
/** Backs that only pop the sheet's own entry: their popstate is no one else's. */
let ours = 0;

const tokenOf = (s: unknown) => (s && typeof s === "object" ? (s as Record<string, unknown>)[KEY] : undefined);

// Capture, at the window: before the router's own listener.
addEventListener(
  "popstate",
  (e) => {
    if (ours) {
      ours--;
      e.stopImmediatePropagation();
      return;
    }
    if (open && tokenOf(history.state) !== open.token) {
      const was = open;
      open = null;
      e.stopImmediatePropagation();
      was.shut();
      return;
    }
    // A spent one: on to the entry under it, which the router hears.
    if (tokenOf(history.state) !== undefined && tokenOf(history.state) !== open?.token) {
      e.stopImmediatePropagation();
      history.back();
    }
  },
  true,
);

function back() {
  ours++;
  history.back();
}

/** While `on`, Back calls `close` instead of leaving the page. */
export function useBackCloses(on: boolean, close: () => void) {
  const closer = useRef(close);
  closer.current = close;
  useEffect(() => {
    if (!on) return;
    const token = ++tokens;
    const state = history.state && typeof history.state === "object" ? history.state : {};
    history.pushState({ ...state, [KEY]: token }, "");
    const me = { token, shut: () => closer.current() };
    open = me;
    return () => {
      if (open !== me) return; // Back shut it: its entry is gone already.
      open = null;
      if (tokenOf(history.state) === token) back();
    };
  }, [on]);
}
