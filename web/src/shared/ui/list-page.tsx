// A list page (Arugula #587): one row for every list, the same tools, and a
// live preview in the room beside it. Its rules:
//
// - Quiet by default. Rows have no box; a bar or a color only where a row
//   differs from its neighbours (open, failed, unread).
// - It never repeats the filter: in an Open list, nothing says "Open".
// - Accent means live.
// - One primary button, in the preview. The row itself is the target, and
//   what's destructive is behind ⋯ there.
// - The counts are the filters, `/` searches, ↑↓ and j/k move, Enter opens.
// - A list can opt in to `selectable` (Arugula #818): a box on each row, for
//   acting on several at once. Its own bar (`selection`) says what to do. A
//   finger has no hover to show the box: a long press ticks a row, and
//   while any is ticked a tap ticks or unticks (Arugula #864).
// - What must be answered without selecting anything (a request waiting for
//   you) has buttons of its own, so it isn't a row of the list: it's a
//   section above it. Sections below it hold what's beside the list's point.
//
// The split goes by the room the page has (container queries, ./list-page.css),
// never the window's width: a page can be narrow on a wide screen. Too narrow
// for both, the list stands alone and a row opens its preview in its place,
// and the sort is a menu rather than a select beside the search.
//
// The list folds to a strip (Arugula #1126): `‹` in its header, and the
// strip opens it again (no key by default: `[` is the panel's, #1534).
// Each page remembers it, as it does the split; ↑↓ still move the rows
// while it's folded. Where the list stands
// alone it doesn't fold. A preview's aside goes under its words when the
// preview has under ~900px (Arugula #1127).

import { Card } from "./card";
import type { ComponentChildren } from "preact";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import { Bar } from "./bar";
import { ChevronIcon, IconButton } from "./icons";
import { escapeTaken, menuBelow, openMenu } from "./menu";
import { SearchField } from "./search-field";
import "./list-page.css";

/** Under this, the list stands alone (as in ./list-page.css). */
const NARROW = 760;
const LIST_MIN = 340;
const PREVIEW_MIN = 380;
/** A row under the pointer this long is the one previewed, so that crossing rows doesn't flicker. */
const HOVER_MS = 140;
/** Rows moved by the keyboard pass under a still pointer: that's not hovering. */
const KEYS_HOLD_MS = 400;
/** A finger held on a row this long ticks it. */
const LONG_PRESS_MS = 500;
/** A finger that moves this far is scrolling, not pressing. */
const PRESS_SLOP = 10;

export type ListTone = "live" | "bad" | "warn";

/** The card tone a row's takes. */
const ROW_TONES = { live: "accent", bad: "danger", warn: "warn" } as const;

/** One count over the list. With `key`, it's a filter. */
export interface ListCount {
  key?: string;
  n: ComponentChildren;
  label: string;
  tone?: ListTone;
}

export function ListCounts({ counts, on, pick }: { counts: ListCount[]; on: string; pick: (key: string) => void }) {
  return (
    <div class="list-counts" role="group" aria-label="Filter">
      {counts.map((c) =>
        c.key ? (
          <button key={c.key} type="button" class={c.tone ? `list-count ${c.tone}` : "list-count"} aria-pressed={on === c.key} data-list-count={c.key} onClick={() => pick(c.key!)}>
            <b>{c.n}</b>
            {c.label}
          </button>
        ) : (
          <span key={c.label} class="list-count still">
            <b>{c.n}</b>
            {c.label}
          </span>
        ),
      )}
    </div>
  );
}

/** What a row says, in the places every list's row says it. */
export interface ListRowParts {
  tone?: ListTone;
  /** One line, as a Doc's row is: a small box with no second line. */
  dense?: boolean;
  title: ComponentChildren;
  /** Beside the title: only what's unusual about it. */
  tags?: ComponentChildren;
  age?: ComponentChildren;
  /** What its box says it's for, when the list is `selectable`: "Select Plan". */
  name?: string;
  /** The dim line under it. */
  detail?: ComponentChildren;
  /** The row's picture of its data, at the right of that line. */
  mark?: ComponentChildren;
  /** At the row's end: a ⋯ button, say. It's the row's own to press: a click
   * or double click on it must not select or open the row (`stopPropagation`).
   * A row is one option, so it holds no button: make it a mouse target with
   * `data-row-more` (and `aria-hidden`), which the ContextMenu key (or
   * Shift+F10) on the selected row and a right click on a row press. The row
   * says so itself: `aria-haspopup="menu"` and `aria-keyshortcuts`. */
  actions?: ComponentChildren;
  /** At the row's end, a ▸ that folds rows open under it (an initiative's,
   * Arugula #2292): the row's own to press (`stopPropagation`), and not a
   * menu, so the row doesn't say it has one. Its own class places it. */
  fold?: ComponentChildren;
  /** Its `data-*` hooks. */
  attrs?: Record<string, string>;
}

export interface ListGroup<T> {
  title?: string;
  /** Beside the title, in its own case: a path, or a machine's state. */
  detail?: ComponentChildren;
  /** The title is someone's words (a machine's, a project's): it keeps its case. */
  named?: boolean;
  /** When two groups can have one title. */
  key?: string;
  items: T[];
  /** Its `data-*` hooks. */
  attrs?: Record<string, string>;
  /** Folded under its heading, which unfolds it: a group seldom wanted (a
   * Docs list's Deleted). Folded, the keys skip its rows. */
  fold?: { open: boolean; toggle: () => void };
  /** Its count, when that isn't how many rows it has. */
  n?: number;
}

/** One way a list can be ordered. */
export interface ListSortOption<K extends string = string> {
  key: K;
  label: string;
}

/** What a list offers to sort by: the options, the one in force, and what
 * choosing another does. The page sorts its own rows; the list draws the
 * control and, with `useListSort`, remembers the choice. */
export interface ListSort<K extends string = string> {
  options: ListSortOption<K>[];
  value: K;
  onSort(key: K): void;
}

/** The sort a list of things with a time they were changed and one they were
 * made offers (Docs, Boards): Updated, the default, or Created, newest first. */
export type TimeSort = "updated" | "created";

export const TIME_SORTS: ListSortOption<TimeSort>[] = [
  { key: "updated", label: "Updated" },
  { key: "created", label: "Created" },
];

/** A list's sort, kept in this browser under `storeKey`: the first option
 * until someone chooses. */
export function useListSort<K extends string>(storeKey: string, options: ListSortOption<K>[]): [K, (key: K) => void] {
  const [key, setKey] = useState<K>(() => {
    try {
      const was = localStorage.getItem(storeKey);
      return options.find((o) => o.key === was)?.key ?? options[0].key;
    } catch {
      return options[0].key;
    }
  });
  const pick = (next: K) => {
    setKey(next);
    try {
      localStorage.setItem(storeKey, next);
    } catch {
      /* It's only remembered while storage works. */
    }
  };
  return [key, pick];
}

export interface ListPageProps<T> {
  /** What the list is, for the back link and for assistive tech: "Docs". */
  label: string;
  /** The page's header and its counts. */
  header: ComponentChildren;
  /** Its search box's words. */
  searchLabel: string;
  query: string;
  setQuery: (q: string) => void;
  /** A control beside the search to order the rows; none, and the page's
   * order is all there is. */
  sort?: ListSort;
  groups: ListGroup<T>[];
  keyOf: (item: T) => string;
  row: (item: T) => ListRowParts;
  preview: (item: T) => ComponentChildren;
  /** What shows a row's preview: the pointer resting on it (the default), or
   * only a click, for a preview that's costly to draw (a Doc). The keys move
   * the selection either way. */
  previewOn?: "hover" | "click";
  /** Enter, or a double click. */
  onOpen: (item: T) => void;
  /** Where the divider's position is kept, and whether the list is folded. */
  splitKey: string;
  /** Under the search: what went wrong. */
  notice?: ComponentChildren;
  /** In the list's place when it has nothing: loading, none yet, none match. */
  status?: ComponentChildren;
  /** Over the search, always in view: `ListSection`s to answer at a glance. */
  above?: ComponentChildren;
  /** After the rows, scrolling with them: more `ListSection`s. */
  below?: ComponentChildren;
  /** In the preview's place whatever's selected, and in the list's when
   * they don't fit: a form. It says how to leave. */
  pane?: ComponentChildren;
  /** The row to select, when the page knows better: one just saved. */
  select?: string | null;
  /** That row came by its own address (a board's link): where the list stands
   * alone, it opens in the list's place. */
  opened?: boolean;
  /** A click or the keys picked a row: the page's address can follow it. */
  onSelect?: (item: T) => void;
  /** A box on each row (on hover, and always once one is ticked), for
   * acting on several. The box is a mark for the mouse (a control in an
   * option fails `nested-interactive`): the option says `aria-checked`, and
   * Space ticks it. Shift-click ticks the range between two, in the order
   * on the screen after search and grouping; a group's box ticks its group;
   * Space ticks the row the keys are on, Ctrl/Cmd+A ticks every row shown
   * (again, with all ticked, it clears), and Esc clears. Turned off, it
   * forgets what was ticked, and so does a row that a search hides. */
  selectable?: boolean;
  /** Under the search while `selectable`, even with nothing ticked (its own
   * results stay): the bar that acts on `items`, in the order shown. */
  selection?: (ticked: ListTicked<T>) => ComponentChildren;
}

/** What a `selectable` list has ticked. */
export interface ListTicked<T> {
  items: T[];
  clear: () => void;
}

const inField = (t: EventTarget | null) => !!(t as Element | null)?.closest?.("input, textarea, select, [contenteditable]");
/** A dialog or a menu is over the page: its keys are its own. */
const covered = () => !!document.querySelector('[role="dialog"], [role="alertdialog"], [role="menu"]');

function stored(key: string): number | null {
  try {
    const n = Number(localStorage.getItem(key));
    return n > 0 ? n : null;
  } catch {
    return null;
  }
}

function store(key: string, px: number | null) {
  try {
    if (px === null) localStorage.removeItem(key);
    else localStorage.setItem(key, String(px));
  } catch {
    /* It's only remembered while storage works. */
  }
}

export function ListPage<T>({ label, header, searchLabel, query, setQuery, sort, groups, keyOf, row, preview, previewOn = "hover", onOpen, splitKey, notice, status, above, below, pane, select, opened, onSelect, selectable, selection }: ListPageProps<T>) {
  const root = useRef<HTMLDivElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const box = useRef<HTMLInputElement>(null);
  const [picked, setPicked] = useState<string | null>(null);
  const [detail, setDetail] = useState(false);
  const [narrow, setNarrow] = useState(false);
  const storeKey = `arugula-list-split:${splitKey}`;
  const [width, setWidth] = useState<number | null>(() => stored(storeKey));
  const foldKey = `arugula-list-fold:${splitKey}`;
  const [folded, setFolded] = useState(() => stored(foldKey) === 1);
  // Where the list stands alone, it's the page: it doesn't fold.
  const shut = folded && !narrow;
  /** Folded or opened by a hand, not on load: the focus goes with it. */
  const foldedBy = useRef(false);
  const unfold = useRef<HTMLButtonElement>(null);
  const fold = (on: boolean) => {
    foldedBy.current = true;
    setFolded(on);
    store(foldKey, on ? 1 : null);
  };
  const scrollTo = useRef(false);
  const keyed = useRef(0);
  const hover = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  useEffect(() => () => clearTimeout(hover.current), []);
  const [ticked, setTicked] = useState<ReadonlySet<string>>(new Set());
  /** The box a shift-click's range starts from. */
  const anchor = useRef<string | null>(null);
  /** A finger on a row, until it's held long enough to tick it. */
  const press = useRef<{ timer: ReturnType<typeof setTimeout>; x: number; y: number } | null>(null);
  /** A long press just ticked a row: the click (or context menu) the same finger ends in is its own. */
  const pressed = useRef(-Infinity);
  /** What the last press on a row was: a click from a finger ticks while ticking. */
  const by = useRef("mouse");
  const unpress = () => {
    if (press.current) clearTimeout(press.current.timer);
    press.current = null;
  };
  useEffect(() => unpress, []);

  const flat = groups.flatMap((g) => (g.fold && !g.fold.open ? [] : g.items));
  // Only what's on the screen stays ticked: a hidden row can't be acted on.
  const shownKeys = flat.map(keyOf).join("\n");
  useEffect(() => {
    if (ticked.size === 0) return;
    const shown = new Set(flat.map(keyOf));
    const kept = selectable ? [...ticked].filter((k) => shown.has(k)) : [];
    if (kept.length !== ticked.size) setTicked(new Set(kept));
    if (kept.length === 0) anchor.current = null;
  }, [selectable, shownKeys]);
  const clearTicks = () => {
    setTicked(new Set());
    anchor.current = null;
  };
  /** Tick or untick `keys`, all together. */
  const tick = (keys: string[], on: boolean) =>
    setTicked((was) => {
      const next = new Set(was);
      for (const k of keys) on ? next.add(k) : next.delete(k);
      return next;
    });
  /** A box was clicked: alone, or with shift, the range from the last one. */
  const tickAt = (key: string, on: boolean, range: boolean) => {
    const keys = flat.map(keyOf);
    const from = anchor.current === null ? -1 : keys.indexOf(anchor.current);
    const to = keys.indexOf(key);
    tick(range && from >= 0 && to >= 0 ? keys.slice(Math.min(from, to), Math.max(from, to) + 1) : [key], on);
    anchor.current = key;
  };
  const selected = flat.find((i) => keyOf(i) === picked) ?? flat[0];
  const selectedKey = selected === undefined ? null : keyOf(selected);
  // An id can't hold a space, and a key can (a path).
  const rowId = (key: string) => `list-row-${encodeURIComponent(key)}`;

  useEffect(() => {
    const el = root.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const seen = new ResizeObserver(() => setNarrow(el.clientWidth < NARROW));
    seen.observe(el);
    return () => seen.disconnect();
  }, []);
  // Wider again, or the Doc gone: back to the list.
  useEffect(() => {
    if (detail && (!narrow || selected === undefined)) setDetail(false);
  }, [detail, narrow, selected === undefined]);
  // The keyboard's arrows work as soon as the page is up. Not on a touch
  // screen: it has no arrows, and it would show the focus ring on the first row.
  useEffect(() => {
    if (matchMedia("(pointer: fine)").matches && !inField(document.activeElement)) list.current?.focus({ preventScroll: true });
  }, [list.current === null]);
  useEffect(() => {
    if (select) {
      scrollTo.current = true;
      setPicked(select);
    }
  }, [select]);
  // Once its row is there: the list may still be loading.
  useEffect(() => {
    if (opened && select && narrow && selectedKey === select) setDetail(true);
  }, [opened, select, narrow, selectedKey === select]);
  useLayoutEffect(() => {
    if (!foldedBy.current) return;
    foldedBy.current = false;
    if (shut) unfold.current?.focus({ preventScroll: true });
    else list.current?.focus({ preventScroll: true });
  }, [shut]);
  useLayoutEffect(() => {
    if (scrollTo.current && selectedKey !== null) document.getElementById(rowId(selectedKey))?.scrollIntoView({ block: "nearest" });
    scrollTo.current = false;
  }, [selectedKey]);

  const live = useRef({ flat, selected, selectedKey, narrow, detail, onOpen, onSelect, keyOf, query, setQuery, selectable, ticked, tickAt, clearTicks, tickAll: (keys: string[]) => tick(keys, true), shut, fold });
  live.current = { flat, selected, selectedKey, narrow, detail, onOpen, onSelect, keyOf, query, setQuery, selectable, ticked, tickAt, clearTicks, tickAll: (keys: string[]) => tick(keys, true), shut, fold };
  useEffect(() => {
    const keys = (e: KeyboardEvent) => {
      // Ctrl/Cmd+A in the list ticks every row shown; again, with all ticked, it clears.
      if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === "a" && !e.defaultPrevented && !covered() && live.current.selectable && live.current.flat.length > 0 && list.current?.contains(e.target as Node) && !inField(e.target)) {
        e.preventDefault();
        const s = live.current;
        const keys = s.flat.map(s.keyOf);
        if (keys.every((k) => s.ticked.has(k))) s.clearTicks();
        else s.tickAll(keys);
        return;
      }
      if (e.ctrlKey || e.metaKey || e.altKey || e.defaultPrevented || covered()) return;
      const s = live.current;
      const searching = e.target === box.current;
      if (e.key === "Escape") {
        // A menu's Escape closed the menu (Arugula #1160): the row stays open.
        if (escapeTaken(e)) return;
        if (!searching && s.selectable && s.ticked.size > 0) {
          e.preventDefault();
          s.clearTicks();
        } else if (s.detail) {
          e.preventDefault();
          setDetail(false);
        }
        return;
      }
      if (inField(e.target) && !searching) return;
      // A button's Space is its own.
      if (e.key === " " && !searching && s.selectable && s.selectedKey !== null && !(e.target as Element | null)?.closest?.("button, a, [role='separator']")) {
        e.preventDefault();
        s.tickAt(s.selectedKey, !s.ticked.has(s.selectedKey), false);
        return;
      }
      if ((e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey)) && s.selectedKey !== null) {
        const more = document.getElementById(rowId(s.selectedKey))?.querySelector<HTMLElement>("[data-row-more]");
        if (more) {
          e.preventDefault();
          more.click();
        }
        return;
      }
      const arrow = e.key === "ArrowDown" || e.key === "ArrowUp";
      const letter = !searching && (e.key === "j" || e.key === "k");
      if ((arrow || letter) && s.flat.length) {
        e.preventDefault();
        const at = s.flat.findIndex((i) => s.keyOf(i) === s.selectedKey);
        const to = Math.max(0, Math.min(s.flat.length - 1, at + (e.key === "ArrowDown" || e.key === "j" ? 1 : -1)));
        keyed.current = performance.now();
        scrollTo.current = true;
        setPicked(s.keyOf(s.flat[to]));
        if (to !== at) s.onSelect?.(s.flat[to]);
        return;
      }
      // A button's Enter is its own.
      if (e.key === "Enter" && s.selected !== undefined && !(e.target as Element | null)?.closest?.("button, a, [role='separator']")) {
        e.preventDefault();
        if (s.narrow) setDetail(true);
        else s.onOpen(s.selected);
      }
    };
    window.addEventListener("keydown", keys);
    return () => window.removeEventListener("keydown", keys);
  }, []);

  const clamp = (px: number) => {
    const w = root.current?.clientWidth ?? 0;
    return Math.round(Math.max(LIST_MIN, Math.min(w - PREVIEW_MIN, px)));
  };
  const resize = (px: number) => {
    const v = clamp(px);
    setWidth(v);
    store(storeKey, v);
  };
  const drag = (e: PointerEvent) => {
    e.preventDefault();
    const handle = e.currentTarget as HTMLElement;
    const left = root.current?.getBoundingClientRect().left ?? 0;
    handle.setPointerCapture(e.pointerId);
    handle.classList.add("dragging");
    const move = (m: PointerEvent) => resize(m.clientX - left);
    const up = () => {
      handle.classList.remove("dragging");
      handle.removeEventListener("pointermove", move);
      handle.removeEventListener("pointerup", up);
      handle.removeEventListener("pointercancel", up);
    };
    handle.addEventListener("pointermove", move);
    handle.addEventListener("pointerup", up);
    handle.addEventListener("pointercancel", up);
  };
  const paneWidth = () => list.current?.parentElement?.offsetWidth ?? 0;
  const total = root.current?.clientWidth ?? 0;
  const pct = total && width ? Math.round((clamp(width) / total) * 100) : 44;

  const hovered = (key: string, e: PointerEvent) => {
    // A form in the preview's place stays, so what's under the pointer can't show.
    if (previewOn === "click" || e.pointerType !== "mouse" || narrow || pane || key === selectedKey) return;
    clearTimeout(hover.current);
    hover.current = setTimeout(() => {
      if (performance.now() - keyed.current > KEYS_HOLD_MS) setPicked(key);
    }, HOVER_MS);
  };

  const draw = (item: T) => {
    const key = keyOf(item);
    const r = row(item);
    return (
      <Card
        key={key}
        id={rowId(key)}
        role="option"
        aria-selected={key === selectedKey}
        // Ticked is not current (`aria-selected` follows the keys' row), so it's
        // `aria-checked`, which an option takes. The box below is only its mark.
        aria-checked={selectable ? ticked.has(key) : undefined}
        aria-haspopup={r.actions ? "menu" : undefined}
        aria-keyshortcuts={r.actions ? "Shift+F10 ContextMenu" : undefined}
        class="list-row"
        tone={r.tone && ROW_TONES[r.tone]}
        dense={r.dense}
        {...r.attrs}
        onClick={() => {
          if (performance.now() - pressed.current < 800) return;
          // Ticking with a finger: a tap ticks, as the box would.
          if (selectable && ticked.size > 0 && by.current !== "mouse") return tickAt(key, !ticked.has(key), false);
          setPicked(key);
          onSelect?.(item);
          if (narrow) setDetail(true);
        }}
        onDblClick={() => !narrow && onOpen(item)}
        onContextMenu={(e) => {
          if (performance.now() - pressed.current < 800) return e.preventDefault();
          const more = (e.currentTarget as HTMLElement).querySelector<HTMLElement>("[data-row-more]");
          if (!more) return;
          e.preventDefault();
          more.click();
        }}
        onPointerDown={(e) => {
          by.current = e.pointerType;
          if (!selectable || e.pointerType === "mouse") return;
          unpress();
          const timer = setTimeout(() => {
            press.current = null;
            pressed.current = performance.now();
            tickAt(key, true, false);
          }, LONG_PRESS_MS);
          press.current = { timer, x: e.clientX, y: e.clientY };
        }}
        onPointerUp={unpress}
        onPointerCancel={unpress}
        onPointerMove={(e) => {
          const p = press.current;
          if (p && Math.hypot(e.clientX - p.x, e.clientY - p.y) > PRESS_SLOP) unpress();
          hovered(key, e);
        }}
        onPointerLeave={() => {
          clearTimeout(hover.current);
          unpress();
        }}
      >
        {selectable && (
          <span
            class="list-row-check"
            aria-hidden="true"
            data-on={String(ticked.has(key))}
            data-list-check
            onClick={(e) => {
              e.stopPropagation();
              tickAt(key, !ticked.has(key), e.shiftKey);
            }}
            onDblClick={(e) => e.stopPropagation()}
          />
        )}
        <div class="list-row-top">
          <span class="list-row-title">{r.title}</span>
          {r.tags}
        </div>
        <span class="list-row-age">{r.age}</span>
        <div class="list-row-detail">{r.detail}</div>
        <span class="list-row-mark">{r.mark}</span>
        {r.actions && <span class="list-row-actions">{r.actions}</span>}
        {r.fold}
      </Card>
    );
  };

  const tickedItems = flat.filter((i) => ticked.has(keyOf(i)));
  const style = width ? ({ "--list-w": `${width}px` } as Record<string, string>) : undefined;
  return (
    <div ref={root} class={`list-page${detail || pane ? " detail" : ""}${shut ? " folded" : ""}`} style={style} data-list-page data-list-folded={String(shut)}>
      <div class="list-split">
        {shut && (
          <button ref={unfold} type="button" class="list-strip" aria-label={`Show ${label}`} title={`Show ${label}`} aria-expanded="false" data-list-unfold onClick={() => fold(false)}>
            <ChevronIcon dir="right" />
            <span class="list-strip-name">{label}</span>
          </button>
        )}
        <section class="list-pane" aria-label={label} hidden={shut}>
          <div class="list-head">
            <div class="list-head-main">{header}</div>
            {!narrow && (
              <IconButton label={`Hide ${label}`} title={`Hide ${label}`} class="secondary small list-fold" aria-expanded="true" data-list-fold onClick={() => fold(true)}>
                <ChevronIcon dir="left" />
              </IconButton>
            )}
          </div>
          {above && <div class="list-above">{above}</div>}
          <div class="list-tools">
            <SearchField
              class="list-search"
              inputRef={box}
              label={searchLabel}
              value={query}
              slash
              data-list-search
              onValue={(v) => {
                setQuery(v);
                setPicked(null);
              }}
              onKeyDown={(e) => {
                // Esc clears it and goes back to the rows.
                if (e.key !== "Escape") return;
                e.preventDefault();
                setQuery("");
                list.current?.focus({ preventScroll: true });
              }}
            />
            {sort && narrow && (
              <button
                type="button"
                class="secondary small"
                aria-haspopup="menu"
                data-list-sort-menu={sort.value}
                onClick={(e) => {
                  const from = e.currentTarget as HTMLElement;
                  openMenu(menuBelow(from, true), sort.options.map((o) => ({ label: o.label, checked: o.key === sort.value, run: () => sort.onSort(o.key) })), { from, end: true, label: "Sort by" });
                }}
              >
                {sort.options.find((o) => o.key === sort.value)?.label ?? "Sort"}
              </button>
            )}
            {sort && !narrow && (
              <select class="list-sort" aria-label="Sort by" value={sort.value} data-list-sort onChange={(e) => sort.onSort(e.currentTarget.value)}>
                {sort.options.map((o) => (
                  <option key={o.key} value={o.key}>
                    {o.label}
                  </option>
                ))}
              </select>
            )}
          </div>
          {notice}
          {selectable && selection && <div class="list-selection" role="status" data-list-selection>{selection({ items: tickedItems, clear: clearTicks })}</div>}
          <div class="list-scroll">
            {status ?? null}
            {groups.some((g) => g.items.length > 0) && (
              <div ref={list} class={ticked.size > 0 ? "list-rows ticking" : "list-rows"} role="listbox" aria-multiselectable={selectable ? true : undefined} tabIndex={0} aria-label={label} aria-activedescendant={selectedKey === null ? undefined : rowId(selectedKey)} data-list-rows>
                {groups.map((g, i) =>
                  g.items.length === 0 ? null : g.title ? (
                    <div key={g.key ?? g.title} role="group" aria-labelledby={`list-group-${i}`} {...g.attrs}>
                      <div class="list-group" id={`list-group-${i}`}>
                        {selectable && !g.fold && <GroupCheck items={g.items.map(keyOf)} ticked={ticked} tick={tick} />}
                        {g.fold ? (
                          <button type="button" class="list-group-title list-group-fold" aria-expanded={g.fold.open} data-list-group-fold onClick={g.fold.toggle}>
                            <ChevronIcon open={g.fold.open} />
                            {g.title}
                            {g.detail && <small>{g.detail}</small>}
                          </button>
                        ) : (
                          <span class={g.named ? "list-group-title named" : "list-group-title"}>
                            {g.title}
                            {g.detail && <small>{g.detail}</small>}
                          </span>
                        )}
                        <span class="list-group-n">{g.n ?? g.items.length}</span>
                      </div>
                      {(!g.fold || g.fold.open) && g.items.map(draw)}
                    </div>
                  ) : (
                    g.items.map(draw)
                  ),
                )}
              </div>
            )}
            {below}
          </div>
        </section>
        {(selected !== undefined || pane) && (
          <>
            <aside class="list-preview" aria-label={pane ? "Form" : "Preview"} data-list-preview>
              {detail && !pane && (
                <button type="button" class="link list-back" data-list-back onClick={() => setDetail(false)}>
                  <ChevronIcon dir="left" />{" "}
                  {label}
                </button>
              )}
              {pane ?? preview(selected as T)}
            </aside>
            {!shut && (
              <div
                class="list-handle"
                role="separator"
                aria-orientation="vertical"
                aria-label="Resize the list and the preview"
                aria-valuemin={0}
                aria-valuemax={100}
                aria-valuenow={pct}
                tabIndex={0}
                title="Drag to resize. Double-click to reset."
                onPointerDown={drag}
                onDblClick={() => {
                  setWidth(null);
                  store(storeKey, null);
                }}
                onKeyDown={(e) => {
                  if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
                  e.preventDefault();
                  e.stopPropagation();
                  resize((width ?? paneWidth()) + (e.key === "ArrowLeft" ? -24 : 24));
                }}
              />
            )}
          </>
        )}
      </div>
    </div>
  );
}

/** A group's box: ticks the group, and is half-ticked when some of it is. Like
 * a row's, it's a mark for the mouse: the group holds rows, and the keys tick those. */
function GroupCheck({ items, ticked, tick }: { items: string[]; ticked: ReadonlySet<string>; tick: (keys: string[], on: boolean) => void }) {
  const n = items.filter((k) => ticked.has(k)).length;
  return (
    <span
      class="list-row-check list-group-check"
      aria-hidden="true"
      data-on={n === items.length ? "true" : n > 0 ? "mixed" : "false"}
      data-list-group-check
      onClick={(e) => {
        e.stopPropagation();
        tick(items, n !== items.length);
      }}
    />
  );
}

/** A preview's top and body: the name, its facts, its buttons, its words, and what's beside them.
 *
 * With a `title`, the head is the list's own: the name large, then the facts and
 * the buttons under it. Without one, the preview's words carry the name
 * themselves (a Doc's own head is the title), and the head is a column bar
 * (Arugula #659): the facts at the left (`factsTip` says the rest on hover),
 * then the hint, the one primary and the icon buttons at the right, ⋯ last. */
export function ListPreview({ title, facts, factsTip, hint, actions, children, aside, ...attrs }: { title?: ComponentChildren; facts?: ComponentChildren; factsTip?: string; hint?: ComponentChildren; actions?: ComponentChildren; children?: ComponentChildren; aside?: ComponentChildren; [hook: `data-${string}`]: string | undefined }) {
  return (
    <>
      {title === undefined ? (
        <Bar
          class="list-preview-bar"
          {...attrs}
          actions={
            <>
              {hint}
              {actions}
            </>
          }
        >
          {facts && (
            <span class="list-preview-bar-facts" title={factsTip}>
              {facts}
            </span>
          )}
        </Bar>
      ) : (
        <header class="list-preview-head" {...attrs}>
          <h2>{title}</h2>
          {facts && <div class="list-preview-facts">{facts}</div>}
          {actions && <div class="list-preview-actions">{actions}</div>}
        </header>
      )}
      <div class={aside ? "list-preview-body" : "list-preview-body solo"}>
        <div class="list-preview-words">{children}</div>
        {aside && <div class="list-preview-aside">{aside}</div>}
      </div>
    </>
  );
}

/** A titled section beside the list, with no selection of its own. */
export function ListSection({ title, n, children, ...attrs }: { title: string; n?: number; children: ComponentChildren; [hook: `data-${string}`]: string | undefined }) {
  return (
    <section class="list-section" aria-label={title} {...attrs}>
      <div class="list-group">
        <span class="list-group-title">{title}</span>
        {n !== undefined && <span class="list-group-n">{n}</span>}
      </div>
      {children}
    </section>
  );
}

/** A row of a `ListSection`: a card like the list's, and it isn't a target,
 * so it can hold buttons. */
export function ListItem({ tone, title, detail, actions, children, ...attrs }: { tone?: ListTone; title: ComponentChildren; detail?: ComponentChildren; actions?: ComponentChildren; children?: ComponentChildren; [hook: `data-${string}`]: string | undefined }) {
  return (
    <Card class="list-item" tone={tone && ROW_TONES[tone]} {...attrs}>
      <div class="list-item-text">
        <div class="list-item-title">{title}</div>
        {detail && <div class="list-item-detail">{detail}</div>}
        {children}
      </div>
      {actions && <div class="list-item-actions">{actions}</div>}
    </Card>
  );
}
