// Panel (kit §4.1, 9): the agent panel on the right (Lift 4, #1480). A
// column: whatever a place puts over it (`above`: the Overview's Needs you),
// a divider that sets the most of the column it may take (Arugula #2384,
// kept per person in `panel.above`, which Needs you reads for its
// max-height; drawn in the column's gap, and none under a folded Needs
// you), then the panel, which takes the rest. The panel is its tabs, one style
// (the chief of staff first, a visitor in italics with its ×; Arugula
// #2387), the agent's row under them (Chat or Agent first, then the
// agent's mark, name, state, rung and machine, its buttons, its ⋯ and ⤢
// the floor), the body (a room, with a thread drawn over it while one is
// open, or the agent itself), and its foot (the composer, or why there is
// none).
//
// The frame owns its width (420 by default; its left edge dragged, from
// 320 to 760 and on past the least to fold it, ./panel-width.ts; `[` and
// `]` step between 320, 420 and 600, `\` a thin strip and back), kept per
// person in the account's prefs (a place that starts it `folded`, a Doc's
// page, keeps its own fold); the
// floor (`f`: its body, the room or the agent, over the whole page;
// ⤢ or Esc leaves it, and its tabs, head and composer stay where they were); and its keys,
// in the one key table: `l` focuses the panel, `s` flips to the chief of
// staff and back (#1534), `v` Chat or Agent. What a tab shows is the
// page's: `AgentPanel` (app/panel.tsx) draws agents, rooms and threads in
// it, and a place reaches that through `usePanel()`.

import { isValidElement, type ComponentChildren, type ComponentType, type VNode } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import { control } from "../controls";
import { useBindings, type Binding } from "../keys";
import type { ChiefLive } from "../chief-of-staff";
import { usePlatformApi } from "../platform-api";
import { pref, setPref, subscribeSeen } from "../seen";
import { dialogUp } from "../ui/modal";
import { ChevronIcon, ExpandIcon, IconButton, MoreIcon } from "../ui/icons";
import { escapeTaken, menuBelow, openMenu, type MenuItem } from "../ui/menu";
import { Avatar } from "./avatar";
import { Kbd } from "./kbd";
import { MARKS, StateMark, type State } from "./state-mark";
import { Surface } from "./surface";
import { Tabs, type TabItem } from "./tabs";
import { CHIEF_KEY, type PanelTarget } from "./panel-key";
import { ABOVE_MAX, ABOVE_MIN, ABOVE_PREF, ABOVE_STEP, abovePct, aboveOf, clampAbove, ARROW_STEP, clampWidth, dragged, PANEL_MAX, PANEL_MIN, PANEL_W, sizeOf, stepped, widest, type PanelSize } from "./panel-width";
import "./kit.css";

export { CHIEF_KEY, chiefTarget, panelKey, type AgentTarget, type PanelTarget } from "./panel-key";

export interface AgentPanelProps {
  /** The project's chief of staff is always the first tab, added by the panel. */
  project: string;
  /** Rows over the panel (Needs you); the panel takes the rest of the column. */
  above?: ComponentChildren;
  /** The other tabs, in order. */
  targets: PanelTarget[];
  /** panelKey of the tab in front; undefined: the chief of staff. */
  current?: string;
  /** This place starts the panel as a strip (`\` opens it), whatever the
   * reader's fold elsewhere, which it leaves as it was: a Doc's author. */
  folded?: boolean;
  /** A tab picked: its panelKey, or CHIEF_KEY for the chief of staff. */
  onPick?: (key: string) => void;
  /** A tab's ×; without it, a target's tab has no ×. */
  onClose?: (key: string) => void;
}

/** The page's agent panel, where it has one (the app's, over its machines). */
export function usePanel(): ComponentType<AgentPanelProps> | null {
  return usePlatformApi().AgentPanel ?? null;
}

/** Who the open tab is, for the head. */
export interface PanelHead {
  name: string;
  /** Its state as a mark and a word (`word` says it differently: "asleep"). */
  state?: State;
  word?: string;
  /** What the state means for a message, as its tooltip. */
  hint?: string;
  /** "chief of staff", "lead", "worker", "room". */
  rung: string;
  machine?: string;
  /** The head's state for a spec (`data-panel-state`). */
  status?: string;
  /** A person or a room, not an agent: no ✻. */
  person?: boolean;
  /** The chief of staff's, as it stands: its ✦, and the head lights up while it works (Arugula #1880). */
  chief?: ChiefLive;
}

/** What a tab's body shows (Arugula #2387): its room (Chat), or the agent
 * itself (Agent): an agent block as its block draws it, a terminal's
 * screen. */
export type PanelView = "chat" | "agent";

const VIEW_LABEL: Record<PanelView, string> = { chat: "Chat", agent: "Agent" };

const STORE = "arugula.panel";
/** The account's pref (shared/seen.ts): `{ w, shut }`. */
const PREF = "panel";
/** The strip's width, where a drag from it starts (kit.css' `.is-shut`). */
const STRIP_W = 36;

/** What this browser kept, for the first paint; the account's pref, once it's loaded, wins. */
function readWidth(): PanelSize {
  try {
    const v = sizeOf(pref(PREF)) ?? sizeOf(JSON.parse(localStorage.getItem(STORE) ?? "null"));
    if (v) return v;
  } catch {
    // Unreadable: the default.
  }
  return { w: PANEL_W, shut: false };
}

/** Message tools and pickers that take Escape themselves. */
const OWNS_ESCAPE = "[data-react-menu], [data-msg-menu], [data-emoji-picker], .mention-pick, .menu, .prompt, [role=menu]";

export function Panel({
  label,
  tabs,
  current,
  onPick,
  onClose,
  head,
  view,
  onView,
  views = ["chat", "agent"],
  more,
  tools,
  floors = true,
  back,
  above: overPanel,
  foot,
  lede,
  over,
  flush,
  folded,
  children,
}: {
  label: string;
  /** None: no tab strip (a place that shows one conversation). */
  tabs?: TabItem[];
  current?: string;
  onPick?: (id: string) => void;
  onClose?: (id: string) => void;
  /** Who it is; or the place's own head, drawn as it is. */
  head: PanelHead | VNode;
  /** Chat or Agent (`onView`), first in the agent's row. */
  view?: PanelView;
  onView?: (v: PanelView) => void;
  /** The views it flips between, in order (`v` goes to the next). */
  views?: readonly PanelView[];
  /** The head's ⋯: what else the tab does, out of the way. */
  more?: MenuItem[];
  /** The place's own buttons in the head, before its ⋯ (Restart, a room's call). */
  tools?: ComponentChildren;
  /** Whether it goes full screen (`f`). */
  floors?: boolean;
  /** Drilled into something (a thread, which draws its own row): Esc goes back. */
  back?: () => void;
  above?: ComponentChildren;
  foot?: ComponentChildren;
  /** Over the body, under the head: what the agent needs before you write to it (start it, restart it). */
  lede?: ComponentChildren;
  /** Drawn over the body, which stays as it was under it (a thread over its room). */
  over?: ComponentChildren;
  /** The body holds its own scroller (a room): no padding, no scroll of its own. */
  flush?: boolean;
  /** A strip at first, and its fold not kept: the place's own (AgentPanelProps'). */
  folded?: boolean;
  children: ComponentChildren;
}) {
  const [size, setSize] = useState(() => (folded === undefined ? readWidth() : { ...readWidth(), shut: folded }));
  const [floor, setFloor] = useState(false);
  const col = useRef<HTMLDivElement>(null);
  /** A drag under way: drawn, not kept until it's let go. */
  const dragging = useRef(false);
  /** The share of the column what's over the panel may take; null, the default (half). */
  const [above, setAbove] = useState(() => aboveOf(pref(ABOVE_PREF)));
  const put = (next: PanelSize, keep = true) => {
    setSize(next);
    if (!keep) return;
    const kept = folded === undefined ? next : { ...next, shut: readWidth().shut };
    try {
      localStorage.setItem(STORE, JSON.stringify(kept));
    } catch {
      // Not kept here: the account's pref still is.
    }
    const was = sizeOf(pref(PREF));
    if (!was || was.w !== kept.w || was.shut !== kept.shut) setPref(PREF, kept);
  };
  // The account's prefs load after the first paint, and may say otherwise
  // (another device's width): theirs wins, unless a drag is under way.
  useEffect(
    () =>
      subscribeSeen(() => {
        if (dragging.current) return;
        setAbove(aboveOf(pref(ABOVE_PREF)));
        const v = sizeOf(pref(PREF));
        if (!v) return;
        setSize((s) => {
          const next = { w: v.w, shut: folded === undefined ? v.shut : s.shut };
          return next.w === s.w && next.shut === s.shut ? s : next;
        });
      }),
    [folded],
  );
  const step = (by: 1 | -1) => put({ w: stepped(now.current.size.w, by), shut: false });
  /** The left edge's handle (Arugula #2383): drag it, or focus it and use
   * the arrows (Enter or Space folds it and back). On the strip too, so a
   * drag that folded the panel opens it again without letting go. */
  const edgeDown = (e: PointerEvent) => {
    if (e.button !== 0) return;
    e.preventDefault();
    const handle = e.currentTarget as HTMLElement;
    try {
      handle.setPointerCapture(e.pointerId);
    } catch {
      // A pointer the browser no longer has: the moves still come to the handle while it's over it.
    }
    handle.classList.add("dragging");
    const x0 = e.clientX;
    const s0 = now.current.size;
    const w0 = s0.shut ? STRIP_W : s0.w;
    let to = s0;
    dragging.current = true;
    setFloor(false);
    // A width is drawn straight onto the column while it moves; folding or
    // opening draws the panel again.
    const move = (m: PointerEvent) => {
      const next = dragged(w0, m.clientX - x0, window.innerWidth);
      if (next.shut ? to.shut : !to.shut && next.w === to.w) return;
      const flips = next.shut !== to.shut;
      to = next.shut ? { w: s0.w, shut: true } : next;
      if (flips) return put(to, false);
      col.current?.style.setProperty("--panel-w", `${to.w}px`);
      col.current?.setAttribute("data-panel-width", String(to.w));
    };
    const up = () => {
      dragging.current = false;
      handle.classList.remove("dragging");
      handle.removeEventListener("pointermove", move);
      handle.removeEventListener("pointerup", up);
      handle.removeEventListener("pointercancel", up);
      if (to !== s0) put(to);
    };
    handle.addEventListener("pointermove", move);
    handle.addEventListener("pointerup", up);
    handle.addEventListener("pointercancel", up);
  };
  const edgeKey = (e: KeyboardEvent) => {
    const s = now.current.size;
    let next: PanelSize | null = null;
    if (e.key === "Enter" || e.key === " ") next = { ...s, shut: !s.shut };
    else if (e.key === "ArrowLeft") next = s.shut ? { w: PANEL_MIN, shut: false } : { w: clampWidth(s.w + ARROW_STEP, window.innerWidth), shut: false };
    else if (e.key === "ArrowRight" && !s.shut) next = s.w <= PANEL_MIN ? { ...s, shut: true } : { w: clampWidth(s.w - ARROW_STEP), shut: false };
    else if (e.key === "Home" && !s.shut) next = { w: PANEL_MIN, shut: false };
    else if (e.key === "End") next = { w: widest(window.innerWidth), shut: false };
    if (!next) return;
    e.preventDefault();
    e.stopPropagation();
    put(next);
  };
  /** The divider between what's over the panel and the panel (Arugula
   * #2384): drag it, or focus it and use the arrows; a double-click puts
   * it back. It sets the most `above` may take: a short list stays short. */
  const putAbove = (f: number | null) => {
    setAbove(f);
    if (aboveOf(pref(ABOVE_PREF)) !== f) setPref(ABOVE_PREF, f);
  };
  const aboveNow = (bar: HTMLElement) => {
    const c = col.current?.getBoundingClientRect().height ?? 0;
    const rows = (bar.previousElementSibling as HTMLElement | null)?.getBoundingClientRect().height ?? 0;
    return c > 0 ? clampAbove(rows / c) : (above ?? 0.5);
  };
  const splitDown = (e: PointerEvent) => {
    const bar = e.currentTarget as HTMLElement;
    const h = col.current?.getBoundingClientRect().height ?? 0;
    if (e.button !== 0 || !h) return;
    e.preventDefault();
    try {
      bar.setPointerCapture(e.pointerId);
    } catch {
      // As the edge's.
    }
    bar.classList.add("dragging");
    const y0 = e.clientY;
    const f0 = aboveNow(bar);
    // Drawn straight onto it while it moves; it reads the kept share once it's let go.
    const rows = bar.previousElementSibling as HTMLElement | null;
    let to = f0;
    dragging.current = true;
    const move = (m: PointerEvent) => {
      to = clampAbove(f0 + (m.clientY - y0) / h);
      if (rows) rows.style.maxHeight = abovePct(to);
    };
    const up = () => {
      dragging.current = false;
      bar.classList.remove("dragging");
      bar.removeEventListener("pointermove", move);
      bar.removeEventListener("pointerup", up);
      bar.removeEventListener("pointercancel", up);
      if (to !== f0) putAbove(to);
    };
    bar.addEventListener("pointermove", move);
    bar.addEventListener("pointerup", up);
    bar.addEventListener("pointercancel", up);
  };
  const split = overPanel && (
    <div
      class="k-tree-divider"
      role="separator"
      aria-orientation="horizontal"
      aria-label="Resize Needs you against the panel"
      aria-valuemin={Math.round(ABOVE_MIN * 100)}
      aria-valuemax={Math.round(ABOVE_MAX * 100)}
      aria-valuenow={above === null ? undefined : Math.round(above * 100)}
      tabIndex={0}
      title="Drag to resize. Double-click to reset."
      data-panel-split
      onPointerDown={splitDown}
      onDblClick={() => putAbove(null)}
      onKeyDown={(e) => {
        if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return;
        e.preventDefault();
        e.stopPropagation();
        putAbove(clampAbove(aboveNow(e.currentTarget) + (e.key === "ArrowDown" ? ABOVE_STEP : -ABOVE_STEP)));
      }}
    />
  );
  const edge = (
    <div
      class="list-handle k-panel-edge"
      role="separator"
      aria-orientation="vertical"
      aria-label="Resize the agent panel"
      aria-valuemin={PANEL_MIN}
      aria-valuemax={PANEL_MAX}
      aria-valuenow={size.shut ? 0 : size.w}
      aria-valuetext={size.shut ? "Folded" : `${size.w} pixels`}
      tabIndex={0}
      title={size.shut ? "Drag left to open the panel. Enter opens it." : "Drag to resize the panel, or on past its least to fold it. Enter folds it."}
      data-panel-edge
      onPointerDown={edgeDown}
      onKeyDown={edgeKey}
    />
  );
  const focusPanel = () => requestAnimationFrame(() => col.current?.querySelector<HTMLElement>("[data-kit=panel]")?.focus());

  // The keys read the panel as it is now.
  const now = useRef({ size, floor, view, onView, views, back, floors, tabs, current, onPick });
  now.current = { size, floor, view, onView, views, back, floors, tabs, current, onPick };
  // The tab `s` came from, to flip back to.
  const before = useRef<string | null>(null);
  /** Where `s` goes: the chief of staff's tab, or from it back to the tab before. */
  const staffFlip = () => {
    const { current: at, tabs: all, onPick: pick } = now.current;
    const to = !at || at === CHIEF_KEY ? before.current : CHIEF_KEY;
    return pick && to && all?.some((t) => t.id === to) ? to : null;
  };
  const keys: Binding[] = [
    {
      ...control("panel-focus"),
      run: () => {
        if (now.current.size.shut) put({ ...now.current.size, shut: false });
        focusPanel();
      },
    },
    { ...control("panel-work"), run: () => (document.querySelector<HTMLElement>("[data-work]") ?? document.querySelector<HTMLElement>("main"))?.focus() },
    {
      ...control("panel-staff"),
      when: () => !!staffFlip(),
      run: () => {
        const to = staffFlip()!;
        const at = now.current.current;
        before.current = to === CHIEF_KEY ? at! : null;
        if (now.current.size.shut) put({ ...now.current.size, shut: false });
        now.current.onPick!(to);
      },
    },
    {
      ...control("panel-view"),
      when: () => !!now.current.onView && !now.current.size.shut,
      run: () => {
        const { views: all, view: at } = now.current;
        now.current.onView!(all[(all.indexOf(at!) + 1) % all.length]!);
      },
    },
    { ...control("panel-floor"), when: () => now.current.floors && !now.current.size.shut, run: () => setFloor((f) => !f) },
    { ...control("panel-narrow"), run: () => step(-1) },
    { ...control("panel-wide"), run: () => step(1) },
    {
      ...control("panel-collapse"),
      run: () => {
        setFloor(false);
        put({ ...now.current.size, shut: !now.current.size.shut });
      },
    },
    {
      ...control("panel-back"),
      when: (e) =>
        (now.current.floor || !!now.current.back) &&
        !e.ctrlKey &&
        !e.metaKey &&
        !e.altKey &&
        !dialogUp() &&
        !escapeTaken(e) &&
        !document.querySelector(OWNS_ESCAPE) &&
        !document.activeElement?.closest(".xterm, .msg-edit"),
      run: () => (now.current.floor ? setFloor(false) : now.current.back?.()),
    },
  ];
  useBindings(keys, []);

  if (size.shut)
    return (
      <div ref={col} class="k-panel-col is-shut" data-panel-col data-panel-shut="">
        {edge}
        <button type="button" class="k-panel-strip" aria-label="Open the agent panel" title="Open the agent panel" data-panel-open onClick={() => put({ ...size, shut: false })}>
          <ChevronIcon dir="left" size="sm" />
          <Kbd keys={"\\"} />
        </button>
      </div>
    );
  return (
    <div ref={col} class={floor ? "k-panel-col is-floor" : "k-panel-col"} style={{ "--panel-w": `${size.w}px` }} data-panel-col data-panel-width={size.w} data-panel-floor={floor ? "" : undefined}>
      {edge}
      {overPanel}
      {split}
      <Surface kind="section" as="aside" class="k-panel" aria-label={label} tabIndex={-1} data-kit="panel" data-panel={current}>
        <div class="k-panel-tabs">
          {tabs?.length ? <Tabs label={label} tabs={tabs} current={current ?? ""} onPick={onPick ?? (() => {})} onClose={onClose} /> : null}
          <IconButton class="k-panel-tool" label="Collapse the panel" title="Collapse the panel (\)" data-panel-collapse onClick={() => (setFloor(false), put({ ...size, shut: true }))}>
            <ChevronIcon dir="right" size="sm" />
          </IconButton>
        </div>
        {isValidElement(head) ? (
          <header class="k-panel-head">{head}</header>
        ) : (
        <header class="k-panel-head" data-panel-head={head.name} data-panel-state={head.status} data-chief-live={head.chief}>
          {onView && (
            <div class="k-panel-views" role="group" aria-label="Show">
              {views.map((v) => (
                <button key={v} type="button" aria-pressed={view === v} data-panel-view={v} onClick={() => onView(v)}>
                  {VIEW_LABEL[v]}
                </button>
              ))}
            </div>
          )}
          {!head.person && <Avatar name={head.name} agent mark={head.chief ? "✦" : undefined} />}
          <div class="k-panel-who">
            <b>{head.name}</b>
            <span class="k-panel-meta m-meta" title={[[head.state && (head.word ?? MARKS[head.state].word), head.rung, head.machine].filter(Boolean).join(" · "), head.hint].filter(Boolean).join("\n")}>
              {head.state && <StateMark state={head.state} word={head.word} />}
              {[head.rung, head.machine].filter(Boolean).map((x) => (
                <span key={x}>{x}</span>
              ))}
            </span>
          </div>
          {tools}
          {more?.length ? (
            <IconButton
              class="k-panel-tool"
              label="More"
              title="More"
              data-panel-head-more
              onClick={(e) => {
                const from = e.currentTarget;
                openMenu(menuBelow(from, true), more, { from, end: true, label: head.name });
              }}
            >
              <MoreIcon />
            </IconButton>
          ) : null}
          {floors && !floor && (
            <IconButton class="k-panel-tool" label="Full screen" title="Full screen (f)" aria-pressed={false} data-panel-floor-toggle onClick={() => setFloor(true)}>
              <ExpandIcon />
            </IconButton>
          )}
        </header>
        )}
        {lede && <div class="k-panel-lede">{lede}</div>}
        <div class={flush ? "k-panel-body is-flush" : "k-panel-body"} data-panel-body>
          {floor && (
            <IconButton class="k-panel-tool k-panel-unfloor" label="Leave full screen" title="Leave full screen (f, esc)" aria-pressed data-panel-floor-toggle onClick={() => setFloor(false)}>
              <ExpandIcon />
            </IconButton>
          )}
          {children}
          {over && <div class="k-panel-over">{over}</div>}
        </div>
        {foot && <div class="k-panel-foot">{foot}</div>}
      </Surface>
    </div>
  );
}

/** A line where the composer would be, or at a transcript's end: why there's nothing to write in. */
export function PanelNote({ children, end, ...data }: { children: ComponentChildren; end?: boolean } & { [d: `data-${string}`]: unknown }) {
  return (
    <p class={end ? "k-panel-note is-end m-meta" : "k-panel-note"} {...data}>
      {children}
    </p>
  );
}
