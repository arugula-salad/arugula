// The board, arranged (Lift 5b, design lift §3.12; Arugula #1497): what the
// lead and you open beside the board's lanes, from the board's place-layout
// record (../place-layout.ts) and drawn with the kit's Tabs and panes
// (../kit/panes/). The board's default panes are its lane groups; opened
// panes are Docs, PRs, previews, runs, cards, terminals and prompts (a
// blocked agent's permission or question, answered in place). A review
// waits in a tab of its own, with a Needs-you row pointing at it. Nothing
// here switches you to a tab or moves the keys.

import type { ComponentChildren } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import type { BoardRow, BoardView, InboxItem, LayoutEdge, LayoutNewPane, LayoutNode, LayoutPane, LayoutTab, PlaceLayout } from "../proto";
import type { Where } from "./add-pane";
import { usePlatformApi } from "../platform-api";
import { HOME, type Arranged } from "../place-layout";
import { dockPlaces, treeOf } from "../place-tree";
import { restToPick } from "../kit/panes/drag-drop";
import { placeDrag, startPlaceDrag, type PlaceDragged, type PlaceTarget } from "../kit/panes/place-drag";
import { useSubscribe } from "../ui/hooks";
import { RoomPane, isRoomPane } from "../chat/room-pane";
import { machineName } from "../chat/room";
import { BellIcon, BoardsIcon, ChatIcon, DocsIcon, IssueIcon, PaneTypeIcon, PrIcon, PulseIcon, ExternalIcon } from "../ui/icons";
import type { MenuItem } from "../ui/menu";
import type { PaneItem } from "../kit/panes/tree";
import { Tabs } from "../kit/tabs";
import type { OpenPr } from "./text";
import { BoardPanel } from "./view";
import { IssuePane, issueRef } from "./issue-pane";
import { PrPane } from "./pr-pane";

/** The board's place: its layout record's key. */
export const boardPlace = (id: string) => `board:${id}`;

/** A board's default panes' names: each group's id (`zon_…`), and `none` for its rows in no group; `lanes` for a board with no groups. */
export const LANES = "lanes";

/** Who opened a pane or changed the layout, as its title row says it: the place's agent (the board's lead, the Overview's chief of staff), or you. */
export const byWord = (by: { machine?: string | null }, agent = "lead") => (by.machine ? agent : "you");

/** A pane's title row's words after its title: who opened it, and what it stands in place of. */
export function paneMeta(p: LayoutPane, defaultTitle: (name: string) => string, agent?: string): string {
  return [p.in_place_of ? `in place of ${defaultTitle(p.in_place_of)}` : null, byWord(p.opened_by, agent), p.offline && p.machine ? `${p.machine} offline` : null].filter(Boolean).join(" · ");
}

export function paneIcon(kind: LayoutPane["kind"]): ComponentChildren {
  switch (kind) {
    case "room":
      return <ChatIcon />;
    case "doc":
      return <DocsIcon />;
    case "pr":
      return <PrIcon size="sm" />;
    case "card":
    case "issue":
      return <IssueIcon size="sm" />;
    case "board":
      return <BoardsIcon />;
    case "inbox":
      return <BellIcon />;
    case "run":
      return <PulseIcon size="sm" />;
    case "preview":
      return <ExternalIcon size="sm" />;
    // A machine's block (#1799): its kind is its machine's to say; a block's mark until then.
    case "block":
      return <PaneTypeIcon type="app" />;
    default:
      return <PaneTypeIcon type="terminal" />;
  }
}

/** The PR a pane's `ref` names (`owner/repo#N`, `#N` or its `fi_…`), among the board's open ones. */
export const prOf = (ref: string, prs: OpenPr[]) => prs.find((p) => p.id === ref || (p.live.number !== undefined && ref.endsWith(`#${p.live.number}`)));

/** The row a card pane's `ref` (`iss_…`) is. */
export const rowOf = (ref: string, view: BoardView): BoardRow | undefined => view.zones.flatMap((z) => z.rows).find((r) => "id" in r.pointer && r.pointer.id === ref);

/** A Doc kept on a machine (`machine` set), where the page reaches that machine: its title and Open, which opens the Doc there (`PlatformApi.machineDocs.open`). Elsewhere it says where the Doc is. Its machine away is `PaneBody`'s saved state. */
function MachineDocPane({ p }: { p: LayoutPane }) {
  const api = usePlatformApi();
  const docs = api.machineDocs;
  const [, tick] = useState(0);
  const [why, setWhy] = useState<string | null>(null);
  useEffect(() => docs?.watch(() => tick((n) => n + 1)), []);
  const here = !!docs?.here(p.machine!);
  return (
    <div class="board-pane-note" data-pane-machine-doc={p.ref}>
      {p.state && <p class="m-meta">{p.state}</p>}
      {here ? (
        <button type="button" class="k-button is-plain" data-pane-open onClick={() => void docs!.open(p.machine!, p.ref).then(setWhy)}>
          Open {p.title}
        </button>
      ) : (
        <p class="m-meta">{p.title} is kept on {machineName(api, p.machine, "its machine")}: open it there.</p>
      )}
      {why && <p class="m-meta" data-pane-machine-doc-why>{why}</p>}
    </div>
  );
}

/** A pane whose machine is away: the state it was last shown with. */
const Away = ({ p }: { p: LayoutPane }) => (
  <p class="m-meta board-pane-note" data-pane-offline>
    {p.state || "Nothing to show"} · {p.machine ? `${p.machine} is offline` : "no machine"}
  </p>
);

/** The pane kinds whose `ref` is a pane on its machine, `%N`
 * (`PaneKind::is_machine_pane` in control-wire's layout). */
const ON_MACHINE: readonly LayoutPane["kind"][] = ["terminal", "prompt", "block"];

/** A pane on a machine (a terminal, a prompt, a block: Arugula #1799),
 * drawn by its kind's own view from the block registry, the one its
 * machine draws, over the place's live connection to that machine. A
 * prompt's question is over it (`PromptAsk`, the pane's `above`). */
function MachinePane({ p }: { p: LayoutPane }) {
  const api = usePlatformApi();
  if (p.offline || !p.machine) return <Away p={p} />;
  const pane = p.ref.replace(/^%/, "");
  if (api.LiveWork) return <api.LiveWork machine={p.machine} pane={pane} />;
  if (p.kind === "prompt" && api.LiveAsk) return <api.LiveAsk machine={p.machine} pane={pane} />;
  return (
    <p class="m-meta board-pane-note" data-pane-elsewhere>
      {p.title} is on {p.machine}: open it there.
    </p>
  );
}

/** What an opened pane shows, by its kind. A pane on a machine is its
 * block's own view first; the place's own kinds (a Doc's, a PR's or a
 * card's drawer) come from `own`, and the rest below. */
export function PaneBody({ p, project, platform, own, retarget }: { p: LayoutPane; project: string; platform: (path: string) => string | undefined; own: (p: LayoutPane) => ComponentChildren | null; /** An Inbox pane's filter changed: its `ref` now (#1648). */ retarget?: (p: LayoutPane, ref: string) => void }) {
  const api = usePlatformApi();
  if (ON_MACHINE.includes(p.kind)) return <MachinePane p={p} />;
  const mine = own(p);
  if (mine) return <>{mine}</>;
  // #agents or a board's channel (Arugula #1522): Chat's room, pinned.
  if (isRoomPane(p)) return <RoomPane room={p.ref} />;
  if (p.offline) return <Away p={p} />;
  // A Doc kept on its machine (Arugula #1649): opened there, as a board's machine_doc pointer is.
  if (p.kind === "doc" && p.machine) return <MachineDocPane p={p} />;
  // The Inbox, filtered (#1648): its rows, the app's; its chips change this pane's `ref`.
  if (p.kind === "inbox" && api.InboxPane) return <api.InboxPane filter={p.ref} setFilter={(ref) => retarget?.(p, ref)} />;
  // A board is drawn in the pane (#1613): its lanes, compact, with ⤢ to its page.
  if (p.kind === "board" && p.ref.startsWith("brd_"))
    return (
      <div class="board-in-pane">
        <BoardPanel id={p.ref} platform={platform} placement="pane" />
      </div>
    );
  // A mirrored issue is GitHub's (#1602), as a PR pane's way out is; it's read into the pane (#1613).
  const issue = p.kind === "issue" ? issueRef(p.ref) : null;
  const gh = issue && `https://github.com/${issue.repo}/issues/${issue.number}`;
  if (gh) return <IssuePane project={project} item={p.ref} title={p.title} href={gh} />;
  // A PR is the item block, read from the mirror (Arugula #1629): the same on the Overview, a board and a machine.
  if (p.kind === "pr" && (issueRef(p.ref) || p.ref.startsWith("fi_"))) return <PrPane project={project} item={p.ref} title={p.title} />;
  const href = p.kind === "run" ? platform(`/p/${project}/runs/${p.ref}`) : p.kind === "card" ? platform(`/p/${project}/issues/${p.ref}`) : p.kind === "doc" ? platform(`/p/${project}/docs/${p.ref}`) : p.kind === "board" ? platform(`/p/${project}/boards/${p.ref}`) : /^https?:\/\//.test(p.ref) ? p.ref : undefined;
  return (
    <div class="board-pane-note">
      {p.state && <p class="m-meta">{p.state}</p>}
      {href ? (
        <a class="k-button is-plain" href={href} target={href.startsWith("http") ? "_blank" : undefined} rel="noreferrer" data-pane-open>
          Open {p.title}
        </a>
      ) : (
        <p class="m-meta">{p.ref}</p>
      )}
    </div>
  );
}

/** A prompt pane's question, answered in place over its terminal (the kit pane's `above`, #1483); nothing while its machine is away. */
export function PromptAsk({ p }: { p: LayoutPane }) {
  const api = usePlatformApi();
  if (p.kind !== "prompt" || p.offline || !p.machine || !api.LiveAsk || !api.LiveWork) return null;
  return <api.LiveAsk machine={p.machine} pane={p.ref.replace(/^%/, "")} />;
}

/** "2:24 PM". */
const timeOfDay = (at: number) => new Date(at).toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });

/** "changed by lead · 2:24 PM · Reset", while the home tab differs from the place's default. */
export function ChangedLine({ layout, reset, agent }: { layout: PlaceLayout; reset: () => void; agent?: string }) {
  const c = layout.changed;
  if (!c) return null;
  return (
    <span class="m-meta board-changed" data-board-changed={byWord(c.by, agent)}>
      changed by {byWord(c.by, agent)} · {timeOfDay(c.at)} ·{" "}
      <button type="button" class="link" data-board-reset onClick={reset}>
        Reset
      </button>
    </span>
  );
}

/** The ⋯'s layout items: Reset while changed, and the closed list to reopen from. */
export function layoutItems(layout: PlaceLayout, reset: () => void, reopen: (pane: string) => void): MenuItem[] {
  const closed = layout.closed.slice(0, 8);
  return [
    ...(layout.changed ? [{ label: "Reset the layout", run: reset, attrs: { "data-board-reset-menu": "" } }] : []),
    ...(closed.length ? ["separator" as const, ...closed.map((p) => ({ label: `Reopen ${p.title}`, run: () => reopen(p.id), attrs: { "data-board-reopen": p.id } }))] : []),
  ];
}

/** A tab's title: the place's for the home tab. */
export const tabTitle = (t: LayoutTab, place: string) => (t.id === HOME ? place : t.title || t.panes[0]?.title || "Tab");

/** A place's `for_you` items: what an agent put in a tab for you, waiting, by its tab. */
export function forYou(items: InboxItem[], place: string): InboxItem[] {
  return items.filter((i) => i.subject.place === place && i.subject.tab && !i.done_at);
}

/** A pane as the kit draws it, from the record. */
export function paneItem(p: LayoutPane, o: { body: ComponentChildren; above?: ComponentChildren; meta: string; dot: boolean; arriving: boolean; mine: boolean; agent?: string; move?: () => void; max: () => void; close: () => void; restore?: { name: string; run: () => void } }): PaneItem {
  return {
    id: p.id,
    title: p.title,
    icon: paneIcon(p.kind),
    meta: o.meta,
    state: p.kind === "prompt" && !p.offline ? { state: "asks", word: "asks you" } : undefined,
    dot: o.dot,
    arriving: o.arriving,
    dim: p.offline,
    size: p.size ?? undefined,
    move: o.move,
    // A board pane's ⤢ is its page's, in its head (#1613).
    max: p.kind === "board" ? undefined : o.max,
    close: o.close,
    extra: o.restore ? (
      <button type="button" class="link m-meta" data-pane-restore={p.in_place_of ?? ""} onClick={o.restore.run}>
        ↺ {o.restore.name}
      </button>
    ) : undefined,
    body: o.body,
    above: o.above,
    data: { "data-layout-pane": p.id, "data-pane-kind": p.kind, "data-pane-by": byWord(p.opened_by, o.agent), "data-pane-touched": p.touched ? "" : undefined },
  };
}

/** A place's tabs and panes, worked as Machines' are (Arugula #1589,
 * #1897): the tree its tab draws; a pane dropped on an edge or its middle,
 * or on the tab strip (a tab of its own, where it's dropped); a tab
 * dropped on another tab's pane's edge (its panes join that tab there) or
 * along the strip (into order); a divider let go; its tabs renamed
 * (double-click or F2). Resting on a tab while dragging a pane shows that
 * tab. */
export function usePlaceDesk(arranged: Arranged, tab: LayoutTab, o: { defaults: string[]; title: (t: LayoutTab) => string; setTab: (id: string) => void }) {
  const [renaming, setRenaming] = useState<string | null>(null);
  const change = arranged.change;
  const tabs = arranged.layout.tabs;
  /** Tab `id` to `index` on the strip (as Machines': the place it's dropped, past itself); home stays first. */
  const order = (id: string, index: number) => {
    const from = tabs.findIndex((x) => x.id === id);
    let to = Math.min(index, tabs.length);
    if (from !== -1 && to > from) to -= 1;
    to = Math.max(1, to);
    if (from > 0 && to !== from) void change({ op: "move_tab", tab: id, index: to });
  };
  /** Tab `id`'s panes at `edge` of `target`, sitting as they did: one `place` each (the record has no op for a whole tab); the tab goes with its last pane. */
  const dock = async (id: string, target: string, edge: LayoutEdge) => {
    const t = tabs.find((x) => x.id === id);
    const root = t && treeOf(t.root, [], t.panes.map((p) => p.id));
    if (!root || edge === "center") return;
    for (const c of dockPlaces(root, target, edge)) if (!(await change({ op: "place", ...c }))) return;
  };
  /** Pane `pane` in a tab of its own, at `index` on the strip, as Machines' pane dropped there. */
  const breakOut = async (pane: string, index: number) => {
    const from = tabs.find((x) => x.panes.some((p) => p.id === pane));
    if (!from || o.defaults.includes(pane)) return;
    // Alone in its tab already: it's that tab that moves.
    if (from.id !== HOME && from.panes.length === 1) return order(from.id, index);
    const before = tabs[Math.max(1, index)]?.id;
    const r = await change({ op: "move", pane, tab: null, index: null });
    if (!r || !before) return;
    const now = r.layout.tabs;
    const at = now.findIndex((x) => x.panes.some((p) => p.id === pane));
    const to = now.findIndex((x) => x.id === before);
    if (at > 0 && to > 0 && to < at) void change({ op: "move_tab", tab: now[at]!.id, index: to });
  };
  const onDrop = (what: PlaceDragged, t: Exclude<PlaceTarget, null>) => {
    if (what.kind === "tab") void (t.kind === "pane" ? dock(what.tab, t.pane, t.edge) : order(what.tab, t.index));
    else if (t.kind === "pane") void change({ op: "place", pane: what.pane, target: t.pane, edge: t.edge });
    else void breakOut(what.pane, t.index);
  };
  const onWeights = (panes: string[], weights: number[]) => void change({ op: "weights", tab: tab.id, panes, weights });
  // While a pane is dragged, resting on a tab for half a second shows it, so it can be dropped there.
  const setTab = useRef(o.setTab);
  setTab.current = o.setTab;
  useEffect(() => restToPick(placeDrag.subscribe, () => (placeDrag.current?.what.kind === "pane" ? placeDrag.current : null), "data-place-tab", (t) => setTab.current(t)), []);
  const tabExtra = (t: LayoutTab) => ({
    rename: t.id === HOME ? undefined : () => setRenaming(t.id),
    renaming:
      renaming === t.id
        ? {
            value: o.title(t),
            done: (name: string | null) => {
              setRenaming(null);
              if (name && name !== o.title(t)) void change({ op: "rename_tab", tab: t.id, title: name });
            },
          }
        : undefined,
    attrs: {
      "data-place-tab": t.id,
      "data-place-tab-index": tabs.indexOf(t),
      ...(t.id === HOME
        ? {}
        : {
            onPointerDown: (e: PointerEvent) => startPlaceDrag(e, { kind: "tab", tab: t.id, panes: t.panes.map((p) => p.id) }, o.title(t), { handle: true, drop: (to) => onDrop({ kind: "tab", tab: t.id, panes: t.panes.map((p) => p.id) }, to) }),
            onDblClick: () => setRenaming(t.id),
          }),
    },
  });
  const root: LayoutNode | null = treeOf(tab.root, tab.id === HOME ? o.defaults.filter((d) => !arranged.layout.closed_defaults.includes(d)) : [], tab.panes.map((p) => p.id));
  return { root, onDrop, onWeights, tabExtra };
}

/** A place's tab strip: the kit's Tabs, with Machines' marker where a drop on it would land (after home, which stays first). */
export function PlaceTabs(props: Omit<Parameters<typeof Tabs>[0], "marker">) {
  useSubscribe(placeDrag.subscribe);
  const t = placeDrag.current?.target;
  return <Tabs {...props} marker={t?.kind === "tabbar" ? Math.max(1, Math.min(t.index, props.tabs.length)) : null} />;
}

/** Midnight today, here. */
const today = () => new Date(new Date().setHours(0, 0, 0, 0)).getTime();

/** The next-morning tidy (§3.12, #1498; boards too since #1589): your first
 * look at a place on a new day sends what its agent opened before today,
 * and you haven't touched, to the closed list: its panes in the home tab,
 * and its tabs that no longer wait on you (a prompt's tab waits until it's
 * answered). `overnight` is what went, for "↺ N closed overnight". */
export function useNextMorningTidy(arranged: Arranged, place: string, items: InboxItem[] | null, on: boolean, again?: unknown) {
  const [overnight, setOvernight] = useState<LayoutPane[]>([]);
  const tidiedOn = useRef(0);
  const layout = arranged.layout;
  useEffect(() => {
    if (!on || !arranged.read || !items) return;
    const since = today();
    if (tidiedOn.current >= since) return;
    tidiedOn.current = since;
    const key = place.startsWith("overview:") ? `arugula.ov-tidied:${place.slice(9)}` : `arugula.tidied:${place}`;
    try {
      if (Number(localStorage.getItem(key)) >= since) return;
      localStorage.setItem(key, String(since));
    } catch {
      // Not kept: once a day while the page is up.
    }
    const old = (x: { opened_by: { machine?: string | null }; opened_at: number }) => !!x.opened_by.machine && x.opened_at < since;
    const waiting = new Set(forYou(items, place).map((i) => i.subject.tab));
    const panes = layout.tabs[0]!.panes.filter((x) => old(x) && !x.touched);
    const tabs = layout.tabs.slice(1).filter((t) => old(t) && t.panes.every((x) => !x.touched) && !waiting.has(t.id) && !t.panes.some((x) => x.kind === "prompt"));
    if (!panes.length && !tabs.length) return;
    setOvernight([...panes, ...tabs.flatMap((t) => t.panes)]);
    void (async () => {
      for (const x of panes) await arranged.change({ op: "close", pane: x.id });
      for (const t of tabs) await arranged.change({ op: "close_tab", tab: t.id });
    })();
  }, [on, arranged.read, !!items, place, again]);
  const reopen = (pane: string) => (setOvernight((xs) => xs.filter((x) => x.id !== pane)), void arranged.change({ op: "reopen", pane }));
  return { overnight, reopen };
}

/** + Pane's pick (#1589): beside the pane it names at its edge, or in a tab of its own. The pane opened, or null. */
export async function addPane(arranged: Arranged, tab: LayoutTab, pane: LayoutNewPane, where: Where): Promise<string | null> {
  const beside = "tab" in where ? {} : { beside: where.beside ?? undefined, edge: where.edge };
  const r = await arranged.change({ op: "show", pane, intent: "beside", tab: tab.id, in_place_of: null, ...beside });
  if (r?.pane && "tab" in where) await arranged.change({ op: "move", pane: r.pane, tab: null, index: null });
  return r?.pane ?? null;
}

/** A pane shown with another `ref`, in its place: same id, tab, position and size (an Inbox pane's filter, #1648). */
export const retargetPane = (arranged: Arranged, p: LayoutPane, ref: string) => arranged.change({ op: "retarget", pane: p.id, target: ref });
