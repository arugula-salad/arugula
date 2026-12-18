// A place's layout (design lift §3.12, Arugula #1497; the record is
// #1496's, control-wire's `layout`): the tabs and panes the person and their
// agents arranged on a board (and, in Lift 9, the Overview), read from
// `/api/layouts/{place}` and kept live by the stream's `layout` event.
//
// - The record has no current tab: which tab shows is this page's, so an
//   agent's tab never becomes current and its pane never takes the keys.
// - Busy: if the person typed, scrolled, clicked or switched a tab in the
//   last 4 seconds, a pane an agent opens arrives without motion and with a
//   dot (`quiet`), until they look at it.
// - Else a pane or tab an agent opens plays the kit's news once (`arrive`,
//   Arugula #1882): the pane, where it's drawn, and the new tab's chip, or
//   the chip of the tab it went into if that tab isn't the one shown. Never
//   one the person opened, and not with Motion off (./kit/news.ts).
// - A link names a tab with `#tab=` (a Needs you row's for its `for_you`
//   tab): the page shows it once the record is read, its first pane
//   focused (`useNamedTab`).
// - A terminal pane and its shell go together (Arugula #1863), as a tab
//   and its panes do in Machines: the shell gone from its machine closes
//   its pane, and closing the pane (or its tab) ends a shell the place
//   started on your own machine and shows nowhere else. Any other shell
//   (one picked from your machines, open in Machines or another place)
//   only loses this view of it. A close control refuses is said once and
//   not sent again until the record changes (Arugula #2111).

import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import type { LayoutChange, LayoutChanged, LayoutPane, PlaceLayout } from "./proto";
import { chat } from "./chat-store";
import { platformFetch, refusalOf } from "./maintenance";
import { usePlatformApi } from "./platform-api";
import { arrangeNew, placeIn, settle, withWeights } from "./place-tree";
import { play } from "./kit/news";
import { RefusedCloses } from "./refused-closes";

/** The place's own tab, always first (`HOME_TAB`). */
export const HOME = "home";
/** How recently the person did something for an agent's pane to arrive quietly, in ms. */
export const BUSY_MS = 4_000;

/** How long after a terminal pane opens its shell may be missing from
 * its machine's panes before the pane closes for it, in ms: a new
 * shell's pane is in the record before its machine says it has it. */
export const SHELL_GRACE_MS = 60_000;

/** A place's record before anyone changed it: its default, `rev` 0. */
export const blank = (place: string): PlaceLayout => ({ place, rev: 0, tabs: [{ id: HOME, title: "", opened_by: { account: "", machine: null }, opened_at: 0, for_you: false, panes: [] }], closed_defaults: [], default_sizes: {}, closed: [], changed: null });

async function call<T>(method: string, place: string, body?: unknown): Promise<T> {
  const res = await platformFetch(`/api/layouts/${encodeURIComponent(place)}`, {
    method,
    headers: body === undefined ? {} : { "Content-Type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
    credentials: "same-origin",
  });
  const j = (await res.json().catch(() => ({}))) as T & { error?: string };
  if (!res.ok) throw new LayoutError(res.status, refusalOf(res.status, j, `HTTP ${res.status}`));
  return j;
}

class LayoutError extends Error {
  constructor(
    readonly status: number,
    message: string,
  ) {
    super(message);
  }
}

/** A change made in the page alone, while the platform has no layouts (a
 * hub before #1496's server release): the person's own changes hold until
 * the page goes, and none is kept. */
export function applyHere(was: PlaceLayout, c: LayoutChange, now = Date.now()): LayoutChanged {
  const l: PlaceLayout = structuredClone(was);
  const you = { account: "", machine: null };
  const id = (p: string) => `${p}_here${l.rev + 1}`;
  const find = (pane: string) => l.tabs.flatMap((t) => t.panes.map((p) => [t, p] as const)).find(([, p]) => p.id === pane);
  const home = () => (l.changed = { by: you, at: now });
  const out: LayoutChanged = { layout: l, pane: null, tab: null, closed: [] };
  switch (c.op) {
    case "show": {
      const p: LayoutPane = { id: id("pan"), kind: c.pane.kind, ref: c.pane.ref, title: c.pane.title, machine: c.pane.machine, state: c.pane.state, opened_by: you, opened_at: now, touched: false, in_place_of: c.in_place_of, size: null, offline: false };
      const t = l.tabs.find((x) => x.id === c.tab) ?? l.tabs[0]!;
      t.panes.push(p);
      arrangeNew(l, t.id, p.id, { agent: false, beside: c.in_place_of ?? c.beside, edge: c.in_place_of ? "bottom" : c.edge });
      if (t.id === HOME) home();
      Object.assign(out, { pane: p.id, tab: t.id });
      break;
    }
    case "move": {
      const w = find(c.pane);
      if (!w) break;
      w[0].panes = w[0].panes.filter((p) => p !== w[1]);
      w[1].touched = true;
      let t = l.tabs.find((x) => x.id === c.tab);
      if (!t) l.tabs.push((t = { id: id("tab"), title: w[1].title, opened_by: you, opened_at: now, for_you: false, panes: [] }));
      t.panes.splice(c.index ?? t.panes.length, 0, w[1]);
      if (w[0].id === HOME) home();
      Object.assign(out, { pane: w[1].id, tab: t.id });
      break;
    }
    case "resize":
    case "maximise": {
      const w = find(c.pane);
      if (w) (w[1].touched = true), c.op === "resize" && (w[1].size = c.size);
      else if (c.op === "resize") l.default_sizes[c.pane] = c.size;
      home();
      break;
    }
    case "close": {
      const w = find(c.pane);
      if (w) (w[0].panes = w[0].panes.filter((p) => p !== w[1])), l.closed.unshift(w[1]);
      else l.closed_defaults.push(c.pane);
      if (!w || w[0].id === HOME) home();
      break;
    }
    case "seen": {
      const t = l.tabs.find((x) => x.id === c.tab);
      if (t) t.for_you = false;
      break;
    }
    case "close_tab": {
      const t = l.tabs.find((x) => x.id === c.tab && x.id !== HOME);
      if (t) (l.tabs = l.tabs.filter((x) => x !== t)), l.closed.unshift(...t.panes);
      break;
    }
    case "reopen": {
      const p = l.closed.find((x) => x.id === c.pane);
      if (p) (l.closed = l.closed.filter((x) => x !== p)), l.tabs[0]!.panes.push(p), home();
      break;
    }
    case "place":
      if (placeIn(l, c.pane, c.target, c.edge)) home();
      Object.assign(out, { pane: c.pane });
      break;
    case "weights": {
      const t = l.tabs.find((x) => x.id === c.tab);
      const r = t?.root && withWeights(t.root, c.panes, c.weights);
      if (t && r) (t.root = r), t.id === HOME && home();
      break;
    }
    case "rename_tab": {
      const t = l.tabs.find((x) => x.id === c.tab && x.id !== HOME);
      if (t) t.title = c.title.trim() || t.title;
      break;
    }
    case "move_tab": {
      const i = l.tabs.findIndex((x) => x.id === c.tab && x.id !== HOME);
      if (i > 0) l.tabs.splice(Math.max(1, Math.min(c.index, l.tabs.length - 1)), 0, ...l.tabs.splice(i, 1));
      break;
    }
    case "retarget": {
      const w = find(c.pane);
      if (w && !w[0].panes.some((p) => p !== w[1] && p.kind === w[1].kind && p.ref === c.target)) {
        w[1].ref = c.target;
        if (w[0].id === HOME) home();
      }
      break;
    }
    case "reset":
      l.closed.unshift(...l.tabs[0]!.panes);
      l.tabs[0]!.panes = [];
      l.tabs[0]!.root = undefined;
      l.closed_defaults = [];
      l.default_sizes = {};
      l.changed = null;
      break;
    case "pin": {
      // Pins aren't the home tab's panes: `changed` stays.
      const pins = (l.pinned ?? []).filter((b) => b !== c.board);
      l.pinned = c.on ? [...pins, c.board] : pins;
      break;
    }
  }
  l.closed = l.closed.slice(0, 20);
  l.rev++;
  out.layout = settle(l);
  return out;
}

export const placeLayouts = {
  read: (place: string) => call<PlaceLayout>("GET", place),
  change: (place: string, c: LayoutChange) => call<LayoutChanged>("POST", place, c),
};

/** The boards the person pinned on a project's Overview (Arugula #1607), for
 * another page to show and change (the Boards list, Arugula #2389): the same
 * record, so a pin made on either is the one pin. Only `pinned` is read and
 * only `pin` sent; the record's panes stay the Overview's own. Undefined
 * until it's read, and where the platform can't keep pins. */
export function useBoardPins(project: string, refused: (why: string) => void): { pinned: string[] | undefined; pin: (board: string, on: boolean) => void } {
  const place = `overview:${project}`;
  const [pinned, setPinned] = useState<string[] | undefined>(undefined);
  const rev = useRef(-1);
  const take = (l: PlaceLayout) => {
    if (l.rev < rev.current) return;
    rev.current = l.rev;
    setPinned(l.pinned);
  };
  useEffect(() => {
    let live = true;
    rev.current = -1;
    setPinned(undefined);
    const read = () =>
      placeLayouts.read(place).then(
        (l) => live && take(l),
        () => {},
      );
    void read();
    const off = chat.onObject(place, () => void read());
    return () => {
      live = false;
      off();
    };
  }, [place]);
  const pin = (board: string, on: boolean) => {
    if (!pinned) return;
    // Shown at once, as the Overview shows its own; the platform's answer replaces it.
    const was = pinned.filter((b) => b !== board);
    setPinned(on ? [...was, board] : was);
    placeLayouts.change(place, { op: "pin", board, on }).then(
      (r) => take(r.layout),
      (e: Error) => {
        refused(e.message);
        rev.current = -1;
        void placeLayouts.read(place).then(take, () => {});
      },
    );
  };
  return { pinned, pin };
}

/** The person looked at a tab that waited on them (Arugula #1680): its
 * Doc, its Needs you row's Open, or the tab itself. It waits no more, so
 * its Needs you item goes everywhere; the tab stays. A platform before
 * `seen` refuses it, and the tab waits until it closes, as it did. */
export const seenTab = (place: string, tab: string): Promise<boolean> =>
  placeLayouts.change(place, { op: "seen", tab }).then(
    () => true,
    () => false,
  );

/** When the person last did something on the page (a key, the wheel, a click, a tab). */
let lastBusy = 0;
export const busyNow = () => (lastBusy = Date.now());
export const busy = (now = Date.now()) => now - lastBusy < BUSY_MS;
if (typeof window !== "undefined") for (const k of ["keydown", "wheel", "pointerdown"]) window.addEventListener(k, busyNow, { capture: true, passive: true });

/** Each of the layout's panes, with its tab. */
export const panesOf = (l: PlaceLayout): { pane: LayoutPane; tab: string }[] => l.tabs.flatMap((t) => t.panes.map((pane) => ({ pane, tab: t.id })));

/** A terminal pane's shell, its machine's `%N`; null for any other pane. */
export const shellOf = (p: LayoutPane): { machine: string; pane: number } | null => (p.kind === "terminal" && p.machine && /^%\d+$/.test(p.ref) ? { machine: p.machine, pane: Number(p.ref.slice(1)) } : null);
const shellKey = (s: { machine: string; pane: number }) => `${s.machine} %${s.pane}`;

/** The shells `c` closes the last pane of in `was`: closed, they're shown nowhere in `after`. */
export function shellsClosed(was: PlaceLayout, c: LayoutChange, after: PlaceLayout): { machine: string; pane: number }[] {
  const closed = c.op === "close" ? panesOf(was).filter((p) => p.pane.id === c.pane) : c.op === "close_tab" && c.tab !== HOME ? panesOf(was).filter((p) => p.tab === c.tab) : [];
  const shown = new Set(panesOf(after).flatMap((p) => (shellOf(p.pane) ? [shellKey(shellOf(p.pane)!)] : [])));
  const out = new Map<string, { machine: string; pane: number }>();
  for (const { pane } of closed) {
    const s = shellOf(pane);
    if (s && !shown.has(shellKey(s))) out.set(shellKey(s), s);
  }
  return [...out.values()];
}

export interface Arranged {
  /** The record; the place's default (rev 0) until it's read, or when it can't be. */
  layout: PlaceLayout;
  /** Read from the platform at least once. */
  read: boolean;
  /** Panes an agent opened since the page read the record while the person was busy: their dot, until looked at. */
  quiet: ReadonlySet<string>;
  /** Look at a pane: its dot goes. */
  seen: (pane: string) => void;
  /** Send a change; the record it answers replaces this one. Null on a refusal, said by `refused`. */
  change: (c: LayoutChange) => Promise<LayoutChanged | null>;
}

/** `place`'s layout, read again on its `layout` event (unless the page has that rev) and when the stream comes back. */
export function usePlaceLayout(place: string | null, refused: (why: string) => void): Arranged {
  const [layout, setLayout] = useState<PlaceLayout | null>(null);
  const [quiet, setQuiet] = useState<ReadonlySet<string>>(new Set());
  const known = useRef<{ panes: Set<string>; tabs: Set<string> } | null>(null);
  /** What an agent opened in the record just taken, to play once it's drawn. */
  const news = useRef<{ panes: { id: string; tab: string }[]; tabs: string[] }>({ panes: [], tabs: [] });
  const rev = useRef(-1);
  /** The platform has no layouts yet (404): changes are this page's alone. */
  const here = useRef(false);
  /** Closes for a gone shell that control refused (Arugula #2111). */
  const refusedCloses = useRef(new RefusedCloses());
  const now = useRef<PlaceLayout | null>(null);
  now.current = layout;
  const machines = usePlatformApi().machinePanes;
  const take = (l: PlaceLayout, mine = false) => {
    if (l.rev < rev.current) return;
    rev.current = l.rev;
    const all = panesOf(l);
    // New panes and tabs an agent opened (not this page's own change): quiet if the person is busy, else they play.
    if (known.current && !mine) {
      const was = known.current;
      const fresh = all.filter((p) => !was.panes.has(p.pane.id) && p.pane.opened_by.machine);
      const tabs = l.tabs.filter((t) => !was.tabs.has(t.id) && t.opened_by.machine).map((t) => t.id);
      if (busy()) fresh.length && setQuiet((s) => new Set([...s, ...fresh.map((p) => p.pane.id)]));
      else news.current = { panes: [...news.current.panes, ...fresh.map((p) => ({ id: p.pane.id, tab: p.tab }))], tabs: [...news.current.tabs, ...tabs] };
    }
    known.current = { panes: new Set(all.map((p) => p.pane.id)), tabs: new Set(l.tabs.map((t) => t.id)) };
    now.current = l;
    setLayout(l);
  };
  useEffect(() => {
    if (!place) return;
    let live = true;
    rev.current = -1;
    known.current = null;
    here.current = false;
    refusedCloses.current.clear();
    setLayout(null);
    const read = () =>
      here.current
        ? Promise.resolve()
        : placeLayouts.read(place).then(
            (l) => live && take(l),
            (e: LayoutError) => {
              if (!live) return;
              if (e.status === 404) here.current = true;
              if (rev.current < 0) take(blank(place));
            },
          );
    void read();
    const off = chat.onObject(place, () => void read());
    return () => {
      live = false;
      off();
    };
  }, [place]);
  /** Send `c`; a refusal goes to `no`, said to the person unless given. */
  const send = async (c: LayoutChange, no: (why: string) => void = refused): Promise<LayoutChanged | null> => {
    if (!place) return null;
    if (here.current) {
      const r = applyHere(now.current ?? blank(place), c);
      take(r.layout, true);
      return r;
    }
    // What the person drags (a pane to an edge, a divider, a tab) shows at once; the platform's answer replaces it.
    if (c.op === "place" || c.op === "weights" || c.op === "rename_tab" || c.op === "move_tab" || c.op === "pin") take(applyHere(now.current ?? blank(place), c).layout, true);
    try {
      const r = await placeLayouts.change(place, c);
      take(r.layout, true);
      return r;
    } catch (e) {
      no((e as Error).message);
      // A drag shown at once and refused: the platform's record again.
      rev.current = -1;
      void placeLayouts.read(place).then(take, () => {});
      return null;
    }
  };
  // A shell gone from its machine closes its panes (Arugula #1863): one
  // seen there and now gone, or one missing a while after its pane opened.
  const had = useRef(new Set<string>());
  const closing = useRef(new Set<string>());
  const look = useRef(() => {});
  look.current = () => {
    const l = now.current;
    if (!machines?.here || !l || !place) return;
    for (const { pane } of panesOf(l)) {
      const s = shellOf(pane);
      const has = s && machines.here(s.machine, s.pane);
      if (!s || has === null || closing.current.has(pane.id)) continue;
      if (has) {
        had.current.add(shellKey(s));
        refusedCloses.current.forget(pane.id);
      } else if (refusedCloses.current.has(pane.id) || had.current.delete(shellKey(s)) || Date.now() - pane.opened_at > SHELL_GRACE_MS) {
        // Refused, and still here in the record read since (not one another page closed first): say why, once.
        const why = rev.current >= 0 ? refusedCloses.current.toSay(pane.id) : null;
        if (why) refused(why);
        if (!refusedCloses.current.may(pane.id, l.rev)) continue;
        closing.current.add(pane.id);
        const at = l.rev;
        void send({ op: "close", pane: pane.id }, (why) => refusedCloses.current.refused(pane.id, at, why)).finally(() => closing.current.delete(pane.id));
      }
    }
  };
  useEffect(() => machines?.watch(() => look.current()), [machines]);
  // What an agent opened, drawn now: its news, once.
  useLayoutEffect(() => {
    const { panes, tabs } = news.current;
    if (!panes.length && !tabs.length) return;
    news.current = { panes: [], tabs: [] };
    const chips = new Set(tabs);
    for (const p of panes) {
      const el = document.querySelector(`[data-place-pane="${CSS.escape(p.id)}"]`);
      if (el) play(el, "arrive");
      else chips.add(p.tab);
    }
    for (const t of chips) play(document.querySelector(`[data-place-tabs] [data-tab="${CSS.escape(t)}"]`), "arrive");
  }, [layout]);
  useEffect(() => look.current(), [layout]);
  return {
    layout: layout ?? blank(place ?? ""),
    read: layout !== null,
    quiet,
    seen: (pane) => quiet.has(pane) && setQuiet((s) => new Set([...s].filter((p) => p !== pane))),
    change: async (c) => {
      const was = now.current;
      const r = await send(c);
      // Closing the last pane here of a shell the place started ends it, as closing its tab in Machines does.
      if (r && was && place && machines?.end) for (const s of shellsClosed(was, c, r.layout)) void machines.end(s.machine, s.pane, place).catch(() => {});
      return r;
    },
  };
}

/** The tab a link names (`#tab=tab_…`, a Needs you row's), or null. */
export const tabInHash = (hash: string): string | null => hash.match(/^#tab=([A-Za-z0-9_-]+)/)?.[1] ?? null;

/** `url` (a place's page) at its tab `tab`. */
export const atTab = (url: string, tab: string) => `${url.split("#")[0]}#tab=${encodeURIComponent(tab)}`;

/** The tab this page's link named (`#tab=`, Arugula #1882), shown once
 * the record is read and has it: `show` is given it and its first pane,
 * to focus. Read as the page opens, and taken off the address after. */
export function useNamedTab(arranged: Arranged, show: (tab: string, pane: string | null) => void) {
  const [named] = useState(() => (typeof location === "undefined" ? null : tabInHash(location.hash)));
  const done = useRef(false);
  useEffect(() => {
    if (!named || done.current || !arranged.read) return;
    done.current = true;
    if (tabInHash(location.hash) === named) history.replaceState(history.state, "", location.pathname + location.search);
    const t = arranged.layout.tabs.find((x) => x.id === named);
    if (!t) return;
    const pane = t.panes[0]?.id ?? null;
    show(t.id, pane);
    if (pane) requestAnimationFrame(() => document.querySelector(`[data-place-pane="${CSS.escape(pane)}"]`)?.scrollIntoView({ block: "nearest" }));
  }, [arranged.read, arranged.layout]);
}
