// Panel (kit §4.1, 9): the agent panel on the right (Lift 4, #1480). A
// column: whatever a place puts over it (`above`: the Overview's Needs you),
// a divider that sets the most of the column it may take (Arugula #2384,
// kept per person in `panel.above`, which Needs you reads for its
// max-height; drawn in the column's gap, and none under a folded Needs
// you), then the panel, which takes the rest. The panel is its tabs, one style
// (the chief of staff first, a visitor in italics with its ×; Arugula
// #2387; in a work section's agent column the chief of staff is the strip
// over the panel instead, #2466), the agent's row under them (Chat or Agent first, then the
// agent's mark, name, state, rung and machine, its buttons, its ⋯ and ⤢
// the floor), the body (a room, with a thread drawn over it while one is
// open, or the agent itself), and its foot (the composer, or why there is
// none).
//
// Its width is its place's (a work section's agent column, ./work-frame.tsx;
// the Overview's own), never dragged (One layout, Arugula #2465). On a phone
// a work section's column folds to a bar at the foot (`onFold`, Arugula
// #2480) until the phone layout (#2477). The frame owns the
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
import { rungOf } from "./ladder";
import { MARKS, StateMark, type State } from "./state-mark";
import { Surface } from "./surface";
import { Tabs, type TabItem } from "./tabs";
import { CHIEF_KEY, type PanelTarget } from "./panel-key";
import { ABOVE_MAX, ABOVE_MIN, ABOVE_PREF, ABOVE_STEP, abovePct, aboveOf, clampAbove } from "./panel-above";
import "./kit.css";

export { CHIEF_KEY, chiefTarget, frontOf, panelKey, type AgentTarget, type PanelTarget } from "./panel-key";

export interface AgentPanelProps {
  /** The project's chief of staff is always the first tab, added by the panel (or its strip, `strip`). */
  project: string;
  /** The chief of staff is the strip over the panel (a work section's
   * agent column, Arugula #2466), not a tab: no ✦ tab, and CHIEF_KEY in
   * front is its conversation, reached from the strip. */
  strip?: boolean;
  /** Rows over the panel (Needs you); the panel takes the rest of the column. */
  above?: ComponentChildren;
  /** The other tabs, in order. */
  targets: PanelTarget[];
  /** panelKey of the tab in front; undefined: the chief of staff. */
  current?: string;
  /** A tab picked: its panelKey, or CHIEF_KEY for the chief of staff. */
  onPick?: (key: string) => void;
  /** A tab's ×; without it, a target's tab has no ×. */
  onClose?: (key: string) => void;
  /** Its collapse button: a phone's work section folds its column (AgentColumn, Arugula #2480). */
  onFold?: () => void;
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
  chief,
  back,
  above: overPanel,
  foot,
  lede,
  over,
  flush,
  onFold,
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
  /** The chief of staff is reached without a tab (its strip): `s` flips to it all the same. */
  chief?: boolean;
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
  /** Its collapse button, at the end of the tabs (AgentPanelProps'). */
  onFold?: () => void;
  children: ComponentChildren;
}) {
  const [floor, setFloor] = useState(false);
  const col = useRef<HTMLDivElement>(null);
  /** A drag of the divider under way: drawn, not kept until it's let go. */
  const dragging = useRef(false);
  /** The share of the column what's over the panel may take; null, the default (half). */
  const [above, setAbove] = useState(() => aboveOf(pref(ABOVE_PREF)));
  // The account's prefs load after the first paint, and may say otherwise
  // (another device's): theirs wins, unless a drag is under way.
  useEffect(
    () =>
      subscribeSeen(() => {
        if (!dragging.current) setAbove(aboveOf(pref(ABOVE_PREF)));
      }),
    [],
  );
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
      aria-valuenow={Math.round((above ?? 0.5) * 100)}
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
  const focusPanel = () => requestAnimationFrame(() => col.current?.querySelector<HTMLElement>("[data-kit=panel]")?.focus());

  // The keys read the panel as it is now.
  const now = useRef({ floor, view, onView, views, back, floors, tabs, current, onPick, chief });
  now.current = { floor, view, onView, views, back, floors, tabs, current, onPick, chief };
  // The tab `s` came from, to flip back to.
  const before = useRef<string | null>(null);
  /** Where `s` goes: the chief of staff's tab, or from it back to the tab before. */
  const staffFlip = () => {
    const { current: at, tabs: all, onPick: pick, chief: strip } = now.current;
    const to = !at || at === CHIEF_KEY ? before.current : CHIEF_KEY;
    return pick && to && ((strip && to === CHIEF_KEY) || all?.some((t) => t.id === to)) ? to : null;
  };
  const keys: Binding[] = [
    { ...control("panel-focus"), run: focusPanel },
    { ...control("panel-work"), run: () => (document.querySelector<HTMLElement>("[data-work]") ?? document.querySelector<HTMLElement>("main"))?.focus() },
    {
      ...control("panel-staff"),
      when: () => !!staffFlip(),
      run: () => {
        const to = staffFlip()!;
        const at = now.current.current;
        before.current = to === CHIEF_KEY ? at! : null;
        now.current.onPick!(to);
      },
    },
    {
      ...control("panel-view"),
      when: () => !!now.current.onView,
      run: () => {
        const { views: all, view: at } = now.current;
        now.current.onView!(all[(all.indexOf(at!) + 1) % all.length]!);
      },
    },
    // On a work section's keybar while focus is on its agent (the ladder, Arugula #2468).
    { ...control("panel-floor"), chip: "full screen", bar: () => now.current.floors && rungOf(document.activeElement) === "agent", when: () => now.current.floors, run: () => setFloor((f) => !f) },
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

  return (
    <div ref={col} class={floor ? "k-panel-col is-floor" : "k-panel-col"} data-panel-col data-panel-floor={floor ? "" : undefined}>
      {overPanel}
      {split}
      <Surface kind="section" as="aside" class="k-panel" aria-label={label} tabIndex={-1} data-kit="panel" data-panel={current}>
        <div class="k-panel-tabs">
          {tabs?.length ? <Tabs label={label} tabs={tabs} current={current ?? ""} onPick={onPick ?? (() => {})} onClose={onClose} /> : null}
          {onFold && (
            <IconButton class="k-panel-tool" label="Collapse the panel" title="Collapse the panel" data-panel-collapse onClick={() => (setFloor(false), onFold())}>
              <ChevronIcon dir="down" size="sm" />
            </IconButton>
          )}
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
