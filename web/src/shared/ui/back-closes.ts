// Back shuts what is open over the page (Arugula #1549, #1609): a phone's
// back gesture, or the browser's Back, closes the sheet, menu, Go to… or
// thread on top, as a native one does, and leaves the page under it where it
// was. Only then does Back leave the page.
//
// While one is open, the page has an entry of its own on top: the same
// address and state (chat's marks, chat-nav.ts) with a token. Back pops it
// and shuts the one it was for; neither the router nor the page hears that
// Back. If something went somewhere first (an item that opens a thread), the
// new page takes the entry over.
//
// Shut any other way (its own action, ×, Escape, a tap outside), nothing is
// popped (Arugula #1640): a pop is a navigation on its way, and one still
// on its way when the page or a link goes somewhere aborts that load or
// takes the new page back (#1638). Its entry stays, spent: the same address
// with no token. The next one opened takes it over, and a Back off it goes on
// over the page's own entry under it, so one Back still leaves the page.
//
// What opens one stacks: a menu over a sheet has an entry over the sheet's,
// and each Back shuts one.

import { useLayoutEffect, useRef } from "preact/hooks";

const KEY = "arugula.sheet";
/** On an entry left by one shut by hand: the page's own, once more. */
const SPENT = "arugula.spent";
/** Tokens of this page load: a reload's old entries are never ours. */
const boot = `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;
let tokens = 0;
/** The entries of open ones, bottom first, by token. */
let entries: string[] = [];
/** What each open one's Back calls. */
const live = new Map<string, () => void>();
/** Our entries under this index are under a page gone to since: Back to a
 * page's own entry shuts only those over it. */
let floor = 0;
/** A Back off a spent entry, under way: the page's own entries it still
 * passes over before the one it stops at. */
let passing = -1;

type State = Record<string, unknown>;
const fields = (s: unknown): State => (s && typeof s === "object" ? (s as State) : {});
const tokenOf = (s: unknown) => fields(s)[KEY] as string | undefined;
/** Left by one shut by hand, or by one of another load: the page's own,
 * once more. */
const spent = (s: unknown) => !!fields(s)[SPENT] || (tokenOf(s) !== undefined && !live.has(tokenOf(s)!));
const onTop = () => {
  const t = tokenOf(history.state);
  return t !== undefined && t === entries.at(-1) ? t : undefined;
};
const without = (s: unknown): State => {
  const { [KEY]: _t, [SPENT]: _s, ...rest } = fields(s);
  return rest;
};

/** The state of the entry we're on, as we last saw it. */
let at: unknown = history.state;
/** Its index, where the Navigation API says it: a Forward is no Back. */
type Nav = EventTarget & { currentEntry?: { index: number } | null };
const nav = (globalThis as { navigation?: Nav }).navigation;
const index = () => nav?.currentEntry?.index ?? -1;
let atIndex = index();
const seen = () => ((at = history.state), (atIndex = index()));

// A route put right while one is open (a replace) keeps its token, so its
// entry is still known as ours; on a spent one, it stays spent. A step to a
// new place from one, or from a spent one, takes its entry; any other puts
// ours under it.
const replace = history.replaceState.bind(history);
const push = history.pushState.bind(history);
history.pushState = (data: unknown, unused: string, url?: string | URL | null) => {
  passing = -1;
  const t =tokenOf(data) === undefined ? onTop() : undefined;
  if (t !== undefined) {
    // Going somewhere from what's open (a row of Go to…, Open anything):
    // the new page takes its entry, so it's never popped (that would undo
    // the step) and Back goes to the page it was opened over.
    entries.pop();
    live.delete(t);
    floor = entries.length;
    replace(data, unused, url);
  } else if (tokenOf(data) === undefined && fields(history.state)[SPENT]) {
    // From a spent one: the page's own, once more, so the new page has it.
    floor = entries.length;
    replace(data, unused, url);
  } else {
    if (tokenOf(data) === undefined) floor = entries.length;
    push(data, unused, url);
  }
  seen();
};
history.replaceState = (data: unknown, unused: string, url?: string | URL | null) => {
  const now = fields(history.state);
  const t = onTop();
  let kept = data;
  if (tokenOf(data) === undefined && !fields(data)[SPENT]) {
    if (t !== undefined) kept = { ...fields(data), [KEY]: t };
    // Only on the same page: a redirect to another makes it that page's own.
    else if (now[SPENT] && (url == null || new URL(url, location.href).pathname === location.pathname)) kept = { ...fields(data), [SPENT]: now[SPENT] };
  }
  replace(kept, unused, url);
  seen();
};

// A link to `#…` on this page (`/#developer`) is a step to a new entry
// that fires popstate too: not a Back. The Navigation API says which.
let stepped = false;
nav?.addEventListener("navigate", (e) => {
  stepped = (e as Event & { navigationType?: string }).navigationType !== "traverse";
});

// Capture, at the window: before the router's own listener.
addEventListener(
  "popstate",
  (e) => {
    const from = at;
    const fromIndex = atIndex;
    seen();
    if (stepped) {
      // Ours are under it now, as under any step to a new place.
      stepped = false;
      passing = -1;
      floor = entries.length;
      return;
    }
    const state = history.state;
    const t = tokenOf(state);
    const mine = t === undefined ? -1 : entries.indexOf(t);
    const there = mine === -1 ? floor - 1 : mine;
    const over = entries.splice(there + 1);
    floor = Math.min(floor, entries.length);
    let shut = false;
    for (const tok of over.reverse()) {
      const fn = live.get(tok);
      live.delete(tok);
      if (fn) (fn(), (shut = true));
    }
    if (shut) {
      // It shut what was open: the page stays, where it was.
      passing = -1;
      e.stopImmediatePropagation();
      return;
    }
    // A Back off a spent entry: it was the page itself, so the Back goes on
    // over the page's own entry under it, and the router hears where it
    // stops. A Back off any other page stops at the first that isn't spent.
    const back = fromIndex === -1 || atIndex === -1 || atIndex < fromIndex;
    if (passing === -1 && back) passing = spent(from) ? 1 : 0;
    if (passing === -1) {
      // A Forward onto one: the page it's on, once more.
      return;
    }
    if (spent(state)) {
      e.stopImmediatePropagation();
      history.back();
      return;
    }
    if (passing > 0) {
      passing--;
      e.stopImmediatePropagation();
      history.back();
      return;
    }
    passing = -1;
  },
  true,
);

/** Put `token`'s entry on top: over the page, or in place of a spent one. */
function enter(token: string) {
  const state = without(history.state);
  if (fields(history.state)[SPENT]) replace({ ...state, [KEY]: token }, "");
  else push({ ...state, [KEY]: token }, "");
  entries.push(token);
  seen();
}

/** Shut by hand: its entry stays, spent, if it's still on top. One under a
 * page gone to, or under another still open, is passed over by a Back. */
function spend(token: string) {
  const i = entries.indexOf(token);
  if (i === -1) return;
  entries.splice(i, 1);
  floor = Math.min(floor, entries.length);
  if (tokenOf(history.state) !== token) return;
  replace({ ...without(history.state), [SPENT]: boot }, "");
  seen();
}

/** While `on`, Back calls `close` instead of leaving the page. */
export function useBackCloses(on: boolean, close: () => void) {
  const closer = useRef(close);
  closer.current = close;
  // At the commit, not after the paint: a Back the moment it shows is its.
  useLayoutEffect(() => {
    if (!on) return;
    const token = `${boot}.${++tokens}`;
    live.set(token, () => closer.current());
    enter(token);
    return () => {
      if (!live.delete(token)) return; // Back shut it: its entry is gone already.
      spend(token);
    };
  }, [on]);
}
