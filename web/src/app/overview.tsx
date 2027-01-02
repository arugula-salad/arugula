// The project's Overview (Lift 4, #1480; Lift 9, #1498; One layout, P9,
// P10 and P12, Arugula #2475): the page the app opens on, and the chief of
// staff's canvas. It keeps a shape of its own, not a work section's frame:
// on the left the canvas, which the chief of staff arranges; on the right
// its conversation alone (the agent panel with no other tab, 420 px), where
// first run's conversation lands (../shared/first-run-move.ts).
// The canvas, top to bottom: the title line (the project, then how many
// sessions work, how many cards fail, how many cards were done today);
// Needs you, its first panel (./needs-list.tsx: the asks, the reviews, To
// do and a teammate's asks, the chief of staff's own among them); then tab
// 1's panes: Boards (a ledger row per board, #1607) and, on the reader's
// personal project, Your work (Arugula #1400, #2078: the Claude Code and
// Codex conversations on their own machines), with what the chief of staff
// and you open beside it (a Doc, a PR, a run, a blocked agent's prompt);
// then Running, a footer one line high (what runs in the project and its
// CI runs; it opens the Running drawer, #1626), and the keybar.
// `j` `k` go down Needs you and on into the boards; `↵` opens an ask where
// it lives and a board on its page, and Esc comes back (the back stack);
// `n` is the next ask. The pane tabs are gone (Arugula #2475): a tab the
// chief of staff placed (the layout record keeps them) is a view of the
// canvas, opened from its Needs-you row or the title's ⋯, with a way back
// and Esc.
// On a phone, one pane at a time, the whole screen, as a machine's panes
// are (#815; Arugula #1714): Home (./home.tsx, Arugula #1813), the chief of
// staff (the panel), Needs you, Boards (the title line, Boards and
// Running), then each tab placed here; Home's Show all opens New ideas'
// pane after Needs you while it's shown (Arugula #2115).
// A swipe sideways moves between them, and the row under the top bar says
// which, with the machine's dots; its name opens a menu of them all.
//
// Its old zoom addresses (`/p/:project/board/:board`, `…/card/:row`,
// `…/work/:session`, Arugula #1287) still land: a board on its board, a
// card in the board's drawer over this page, a session on its machine's
// page. A card the address names (`?board=&card=`) opens the board's
// drawer over the page, so the path and Esc climb back. The grouping is
// ../shell/fleet-overview.ts; the machines are the machine page's
// (./machine-page), booted once.

import "./overview.css";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import type { BoardRow, BoardView, InboxItem, LayoutNewPane, LayoutPane, ProjectBoard } from "../shared/proto";
import { boards, BoardError } from "../shared/boards/store";
import { Drawer } from "../shared/boards/card";
import { isCard, pointerLabel } from "../shared/boards/text";
import { chat } from "../shared/chat-store";
import { openRunning, usePlatformApi, type OverviewZoom } from "../shared/platform-api";
import { BY_CARD_EVERY_MS, sessionsByCard, type SessionsByCard } from "../shared/project-sessions";
import { Mark, type State } from "../shared/kit/state-mark";
import { Surface } from "../shared/kit/surface";
import { usePhone, useSubscribe } from "../shared/ui/hooks";
import { markSeen, seen, seenReady, subscribeSeen, tipsOn } from "../shared/seen";
import { ChevronIcon, CloseIcon, IconButton, MoreIcon } from "../shared/ui/icons";
import { escapeTaken, openMenu, type MenuItem } from "../shared/ui/menu";
import { dialogUp } from "../shared/ui/modal";
import { InViewsRow } from "../shared/kit/frame/views-row";
import { attachSwipe } from "../shared/ui/swipe";
import { PlaceDragGhost, TreePanes, type PaneItem } from "../shared/kit/panes/tree";
import { addPane, ChangedLine, layoutItems, PaneBody, paneItem, retargetPane, paneMeta, PromptAsk, tabTitle, useNextMorningTidy, usePlaceDesk } from "../shared/boards/arranged";
import { AddPaneSheet } from "../shared/boards/add-pane";
import { openOnChannel } from "../shared/boards/phone-channel";
import { EmptyLine, Shapes } from "../shared/ui/block-states";
import { roomChoices } from "../shared/chat/room-pane";
import { busyNow, HOME, seenTab, useNamedTab, usePlaceLayout } from "../shared/place-layout";
import { ReviewHere } from "../shared/review-open";
import { fillComposer } from "../shared/chat/room";
import { control } from "../shared/controls";
import { useBindings } from "../shared/keys";
import type { Fleet } from "../shell/fleet";
import { kindOf, live as livePane } from "../shell/fleet-model";
import { asksOf, boardSays, overviewOf, type OvBoard, type Standing } from "../shell/fleet-overview";
import { BoardsLedger, boardsBelow, CLOSED_FOR_MS, moving, type ClosedBoard } from "./overview-ledger";
import { NeedsYou } from "./needs-list";
import { needsCount } from "./needs";
import { AgentPanel, ovPane } from "./panel";
import { Ideas, PhoneHome, useIdeas } from "./home";
import { blockedBoards, type NeedKind } from "../shared/needs-kinds";
import { useProjectInbox } from "../platform/inbox";
import { names } from "../platform/links";
import { runs } from "../platform/runs";
import { mayWrite } from "../platform/pages/issues";
import { Faces } from "../platform/pages/project";
import { useBoards } from "../platform/pages/boards";
import { DocPage } from "../platform/pages/docs";
import { RunPage } from "../platform/pages/runs";
import { follow, go, pathOf } from "../platform/router";
import { session as platform } from "../platform/session";
import { PERSONAL, ownerKey } from "../platform/owners";
import { isStaffRoom } from "../shared/chat/agent-rooms";
import { where } from "../platform/where";
import { boot } from "./machine-page";
import { Keybar } from "../shared/kit/frame/footer";
import { YourWork } from "../shell/ui/conversations";
import { yourWorkHosts } from "./machine-list";
import type { AppSession } from "./session";

export function OverviewPlace({ project, board, card, zoom, session }: { project: string; board?: string; card?: string; zoom?: OverviewZoom; session: AppSession | null }) {
  const [b, setB] = useState<Awaited<ReturnType<typeof boot>> | null>(null);
  useEffect(() => {
    let live = true;
    void boot(session).then((x) => live && setB(x));
    return () => void (live = false);
  }, []);
  if (!b)
    return (
      <p class="dim" data-overview-loading>
        Reaching your machines…
      </p>
    );
  return <OverviewBody project={project} board={board} card={card} zoom={zoom} fleet={b.machines.fleet} session={session} />;
}

/** A card's words in a list and the path: `#983 · Its title`. */
function cardWords(r: BoardRow): string {
  const label = pointerLabel(r.pointer, r.live);
  const title = isCard(r.live) ? r.live.title : r.note.split("\n").find((l) => l.trim()) ?? "";
  return [label, title].filter(Boolean).join(" · ") || "A card";
}

/** How long the page is hidden before coming back to it reads again. A shorter
 * absence misses nothing: the live pushes ran while it was hidden. */
const REFOCUS_AFTER_MS = 30_000;

/** A count that goes up when the page comes back into view after being hidden
 * for `REFOCUS_AFTER_MS`: the one refocus the boards and the briefing share (#1297). */
function useRefocus(): number {
  const [n, setN] = useState(0);
  useEffect(() => {
    let hidden: number | null = document.visibilityState === "hidden" ? Date.now() : null;
    const vis = () => {
      if (document.visibilityState === "hidden") hidden ??= Date.now();
      else {
        const long = hidden !== null && Date.now() - hidden >= REFOCUS_AFTER_MS;
        hidden = null;
        if (long) setN((x) => x + 1);
      }
    };
    document.addEventListener("visibilitychange", vis);
    return () => document.removeEventListener("visibilitychange", vis);
  }, []);
  return n;
}

/** How long after a board's push the Overview gathers more before it reads
 * them (Arugula #2108): a CI run's webhooks push the boards of its PRs a few
 * at a time. */
const BURST_MS = 300;

/** The project's open boards' views from one read of the hub, so they paint
 * together (#1296), each read again when the platform says it changed, and
 * all of them when the page comes back into view after a while (`refocus`).
 * `views` is null until they land. */
function useBoardViews(project: string, refocus: number): { views: BoardView[] | null; put(v: BoardView): void; list: ProjectBoard[] | null } {
  const list = useBoards(project);
  // What the page last read of the project's boards, at once, until they're read again (Arugula #2043).
  const kept = (p: string) => {
    const v = boards.keptViews(p);
    return v ? new Map(v.map((x) => [x.board.id, x] as const)) : null;
  };
  const [read, setRead] = useState<Map<string, BoardView> | null>(() => kept(project));
  // The hub makes each open board's thread as it answers the one read: that is what pushes a board's change.
  // A hub without the route (404) doesn't, so then the page opens the threads and reads each board, as it did
  // before the route. That fallback goes once every hub answers the route.
  const [each, setEach] = useState(false);
  const ids = (list ?? []).filter((b) => !b.closed_at).map((b) => b.id);
  const key = ids.join(",");
  // Boards read alone since the last whole read began: it doesn't write over them with what it saw before.
  const newer = useRef(new Set<string>());
  const whole = useRef<() => void>(() => {});
  const asked = useRef("");
  const eachNow = useRef(false);
  const again = useRef<() => void>(() => {});
  eachNow.current = each;
  useEffect(() => {
    let live = true;
    setRead(kept(project));
    setEach(false);
    asked.current = "";
    whole.current = () => {
      newer.current = new Set();
      boards.views(project).then(
        (v) => {
          if (!live) return;
          if (!v) return setEach(true);
          setRead((was) => {
            const m = new Map(v.map((x) => [x.board.id, x] as const));
            for (const id of newer.current) if (was?.has(id)) m.set(id, was.get(id)!);
            return m;
          });
        },
        () => live && setEach(true),
      );
    };
    whole.current();
    return () => {
      live = false;
    };
  }, [project]);
  // Back after a while: the one read of every board, or, from a hub without the route, each board alone.
  const seen = useRef(refocus);
  useEffect(() => {
    if (seen.current === refocus) return;
    seen.current = refocus;
    if (!eachNow.current) whole.current();
    else again.current();
  }, [refocus]);
  // A board opened since that read (the list says so) is read for.
  useEffect(() => {
    if (read && !each && asked.current !== key && ids.some((id) => !read.has(id))) {
      asked.current = key;
      whole.current();
    }
  }, [key, read]);
  useEffect(() => {
    let live = true;
    const again = (id: string) =>
      boards.get(id).then(
        (v) => {
          if (!live) return;
          newer.current.add(id);
          setRead((m) => new Map(m ?? []).set(id, v));
        },
        () => {},
      );
    // Each board read again when it changes, at once; more pushed within
    // BURST_MS after (a burst of webhooks, Arugula #2108) wait for its end,
    // then are read alone, or in the one read when they're a third of the
    // boards or more (it costs the platform about what four boards alone
    // do, on a dozen). After the stream missed what might have, all of them
    // in the one read (Arugula #2109).
    let burst: Set<string> | null = null;
    let ends: ReturnType<typeof setTimeout> | undefined;
    const pushed = (id: string) => {
      if (burst) return void burst.add(id);
      burst = new Set();
      void again(id);
      ends = setTimeout(() => {
        const got = [...burst!];
        burst = null;
        if (!live) return;
        if (got.length > 1 && got.length * 3 >= ids.length && !eachNow.current) whole.current();
        else got.forEach((b) => void again(b));
      }, BURST_MS);
    };
    const offs = ids.map((id) => chat.onObject(id, () => pushed(id), false));
    offs.push(chat.onCatchUp(() => (eachNow.current ? ids.forEach((id) => void again(id)) : whole.current())));
    if (each && list !== null) {
      // Together, as the one read paints them.
      void Promise.all(
        ids.map((id) => {
          boards.thread(id).catch(() => {});
          return boards.get(id).then((v) => [id, v] as const, () => null);
        }),
      ).then((got) => live && setRead((m) => new Map([...(m ?? []), ...got.flatMap((g) => (g ? [g] : []))])));
    }
    again.current = () => ids.forEach((id) => void again(id));
    return () => {
      live = false;
      clearTimeout(ends);
      offs.forEach((off) => off());
    };
  }, [key, each, list !== null]);
  const views = list === null || read === null ? null : ids.flatMap((id) => (read.has(id) ? [read.get(id)!] : []));
  return { views, put: (v) => setRead((m) => new Map(m ?? []).set(v.board.id, v)), list };
}

/** The hub's sessions by card, read again a minute later; null where the
 * hub has no such route yet, or it couldn't answer, and undefined until
 * it first answers (or doesn't). */
function useByCard(project: string): SessionsByCard | null | undefined {
  const [v, setV] = useState<SessionsByCard | null | undefined>(undefined);
  useEffect(() => {
    let live = true;
    const read = () =>
      sessionsByCard(project).then(
        (x) => live && setV(x),
        () => live && setV((was) => was ?? null),
      );
    void read();
    const t = setInterval(() => document.visibilityState === "visible" && void read(), BY_CARD_EVERY_MS);
    return () => {
      live = false;
      clearInterval(t);
    };
  }, [project]);
  return v;
}

/** How many of the project's CI runs are going, read again on refocus; 0 until it answers. */
function useCiRuns(project: string, refocus: number): number {
  const [n, setN] = useState(0);
  useEffect(() => {
    let live = true;
    runs.list(project, { state: "running" }, 100).then(
      (l) => live && setN(l.runs.length),
      () => {},
    );
    return () => void (live = false);
  }, [project, refocus]);
  return n;
}

/** How a board stands, as a kit mark. */
const MARK: Record<Standing, State> = {
  needs: "asks",
  asks: "asks",
  failed: "failing",
  checks_failing: "failing",
  waits: "waits",
  quiet: "idle",
  working: "working",
  checks_running: "working",
  review: "working",
  idle: "idle",
};


/** The boards closed in the last week (Arugula #1607), newest first, each
 * with the questions still open on it once its view is read; none on a
 * phone, whose Overview keeps its cards. */
function useClosedThisWeek(list: ProjectBoard[] | null, on: boolean): ClosedBoard[] {
  const since = Date.now() - CLOSED_FOR_MS;
  const recent = on ? (list ?? []).filter((b) => b.closed_at && b.closed_at >= since).sort((a, b) => b.closed_at! - a.closed_at!).slice(0, 12) : [];
  const asksIn = (v: BoardView): ClosedBoard["asks"] => {
    const open = asksOf(v.zones.flatMap((z) => z.rows));
    return { count: open.length, who: open.every((a) => a.who === open[0]?.who) ? (open[0]?.who ?? "") : "" };
  };
  const [asks, setAsks] = useState<Map<string, ClosedBoard["asks"]>>(new Map());
  const key = recent.map((b) => b.id).join(",");
  useEffect(() => {
    let live = true;
    // What the page read of them before, at once (Arugula #2043); each is read again.
    const had = recent.flatMap((b) => {
      const v = boards.kept(b.id);
      return v && !asks.has(b.id) ? [[b.id, asksIn(v)] as const] : [];
    });
    if (had.length) setAsks((m) => new Map([...m, ...had]));
    for (const b of recent)
      if (!asks.has(b.id))
        void boards.get(b.id).then(
          (v) => live && setAsks((m) => new Map(m).set(b.id, asksIn(v))),
          () => {},
        );
    return () => void (live = false);
  }, [key]);
  return recent.map((b) => ({ id: b.id, title: b.title, closedAt: b.closed_at!, done: b.progress.done, total: b.progress.total, asks: asks.get(b.id) ?? null }));
}

/** The Overview's default pane, by the name its layout record keeps. */
const BOARDS = "boards";
const INVITE = "invite";
const defaultTitle = (name: string) => (name === BOARDS ? "Boards" : name);
/** The invitation's example asks (#1498, Jake's): each fills the chief of staff's composer, to edit and send. */
const ASKS = ["Show me what merged today", "Put the failing runs beside Boards", "Open the Docs that wait on me", "Keep a standup Doc here each morning"];
/** Who the Overview's agent is, as a pane's title row and the header say it. */
const CHIEF_WORD = "chief of staff";
/** A phone's views besides the Overview's tabs (Arugula #1714). */
const NEEDS_VIEW = "ov:needs";
const CHIEF_VIEW = "ov:chief";
const HOME_VIEW = "ov:home";
/** Home's New ideas, whole (Arugula #2115): a pane while it's shown, not one a swipe comes back to. */
const IDEAS_VIEW = "ov:ideas";
/** The pane a phone's Overview opens on (Arugula #1813): Home, or the chief of staff's, as Aaron decides. */
const FIRST: PhoneView = HOME_VIEW;
type PhoneView = typeof HOME_VIEW | typeof NEEDS_VIEW | typeof CHIEF_VIEW | typeof IDEAS_VIEW;
/** The narrowest a pane gets before panes stack. */
const PANE_MIN = 280;

const menuAt = (e: MouseEvent, items: MenuItem[]) => {
  const at = (e.currentTarget as HTMLElement).getBoundingClientRect();
  openMenu({ clientX: at.left, clientY: at.bottom + 4, preventDefault: () => e.preventDefault() }, items);
};

/** What a project is, said once per account under the first Overview's
 * title (Arugula #2162). */
const PROJECT_INTRO = "overview.project-intro";

/** Whether this is your first sight of `id` (shared/seen.ts, per account): it
 * stays said for this visit, and never again. Not with tips off. */
function useFirstVisit(id: string): boolean {
  useSubscribe(subscribeSeen);
  const [first, setFirst] = useState(false);
  const unseen = seenReady() && tipsOn() && !seen(id);
  useEffect(() => {
    if (!unseen) return;
    setFirst(true);
    markSeen(id);
  }, [unseen]);
  return first;
}

/** Midnight today, here. */
const today = () => new Date(new Date().setHours(0, 0, 0, 0)).getTime();

function OverviewBody({ project, board, card, zoom, fleet, session }: { project: string; board?: string; card?: string; zoom?: OverviewZoom; fleet: Fleet; session: AppSession | null }) {
  useSubscribe((fn) => fleet.subscribe(fn));
  useSubscribe((fn) => platform.subscribe(fn));
  // The chief of staff's room shows as the panel's first tab once chat lists it.
  useSubscribe((fn) => chat.subscribe(fn));
  const api = usePlatformApi();
  const phone = usePhone();
  const refocus = useRefocus();
  const { views, put, list: boardList } = useBoardViews(project, refocus);
  const byCard = useByCard(project) ?? null;
  const hostOf = (m: string) => fleet.hostById(m)?.name ?? fleet.host(m)?.name;
  // Whose a machine is, for a session the hub names that no pane here shows: "" for one this page doesn't know.
  const machineOwner = (m: string) => {
    const h = fleet.hostById(m);
    if (!h) return "";
    const who = fleet.personOf(h);
    return who.kind === "me" || who.name === fleet.me ? undefined : who.name;
  };
  const ovPanes = fleet.panes.map((p) => ovPane(fleet, p));
  const o = overviewOf(project, views ?? [], ovPanes, byCard, hostOf, machineOwner);
  // Needs you is the project's Inbox (Arugula #1433), as the server says it, read again when the stream says it changed and on refocus.
  const inbox = useProjectInbox(project, String(refocus));
  const p = platform.project(project);
  const staffRoom = chat.rooms.find((r) => isStaffRoom(r, project, p !== undefined && ownerKey(p) === PERSONAL));

  // The old zoom addresses (#1287) land where their things live now.
  useEffect(() => {
    if (!zoom) return;
    if ("board" in zoom) go(pathOf(zoom.card ? { page: "project", project, board: zoom.board, card: zoom.card } : { page: "board", project, board: zoom.board }, names), true);
  }, [zoom && ("board" in zoom ? `${zoom.board}/${zoom.card}` : "")]);

  // The card the address opens: the board's drawer, over the page.
  const shownView = board ? views?.find((v) => v.board.id === board) : undefined;
  const cardOpen = card ? shownView?.zones.flatMap((z) => z.rows).find((r) => r.id === card) : undefined;
  useEffect(() => {
    if (cardOpen) where.cardIs(cardOpen.id, cardWords(cardOpen));
  }, [cardOpen && cardWords(cardOpen), cardOpen?.id]);
  // The drawer's backdrop starts under the bar, so the path above it stays a way up while the card is open.
  const [barBottom, setBarBottom] = useState(0);
  useLayoutEffect(() => {
    if (cardOpen) setBarBottom(Math.max(0, Math.round(document.querySelector("[data-platform-bar]")?.getBoundingClientRect().bottom ?? 0)));
  }, [!!cardOpen, phone]);
  const act = async (write: () => Promise<BoardView>): Promise<boolean> => {
    try {
      put(await write());
      return true;
    } catch (e) {
      if (e instanceof BoardError && shownView) void boards.get(shownView.board.id).then(put, () => {});
      api.toast(`Couldn't change it: ${(e as Error).message}`);
      return false;
    }
  };

  const ovCards = o.boards.flatMap((b) => [...b.doing, ...b.review]);
  const sessions = [...ovCards.flatMap((c) => c.sessions), ...o.loose];
  const leads = o.boards.flatMap((b) => (b.lead ? [b.lead.peek] : []));

  // A session by its old address (`/work/:session`, #1287, by its tile's key or the hub's id, #1380): its pane on its machine's page, the column being the chief of staff's alone (Arugula #2475).
  const zoomKey = zoom && "session" in zoom ? zoom.session : undefined;
  const zoomed = zoomKey ? [...sessions, ...leads].find((s) => s.key.slice(s.key.indexOf("|") + 1) === zoomKey || s.hub === zoomKey) : undefined;
  useEffect(() => {
    const ov = zoomed && (zoomed.panes.find((x) => x.agent) ?? zoomed.lead);
    const fp = ov && fleet.panes.find((x) => x.key === ov.key);
    if (!zoomed) return;
    const machine = fp && fleet.host(fp.host)?.id;
    go(pathOf(fp ? { page: "machines", project, at: machine ? { at: "machine", machine, pane: fp.id } : { at: "machines", name: fp.host, pane: fp.id } } : { page: "project", project }, names), true);
  }, [zoomed?.key]);

  const moved = o.boards.filter(moving);
  // The closed rows wait for the open ones, so the list draws in one step (Arugula #2043).
  const closedWeek = useClosedThisWeek(views === null ? null : boardList, !phone);
  const quiet = o.boards.filter((b) => !moving(b));
  const [quietOpen, setQuietOpen] = useState(false);
  const failing = ovCards.filter((c) => c.standing === "failed" || c.standing === "checks_failing").length;
  const since = today();
  const doneToday = (views ?? []).flatMap((v) => v.zones.flatMap((z) => z.rows)).filter((r) => r.lane === "done" && r.updated_at >= since).length;

  // Running: what runs in the project, by kind, and its CI runs going.
  // The top bar's "N running" counts the same live panes on every machine;
  // the rest are said as elsewhere, so the two add up (Arugula #1735).
  const ciRuns = useCiRuns(project, refocus);
  const mine = ovPanes.filter((x) => x.project === project);
  const kinds = new Map<string, number>();
  const lives = fleet.panes.filter(livePane);
  for (const x of lives) if (mine.some((m) => m.key === x.key)) kinds.set(kindOf(x), (kinds.get(kindOf(x)) ?? 0) + 1);
  const elsewhere = lives.length - [...kinds.values()].reduce((a, b) => a + b, 0);
  const failed = mine.filter((x) => x.standing === "failed").length;
  // The title's working: Running's agents, one count (Arugula #1718).
  const working = kinds.get("agent") ?? 0;
  const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;
  const running = [
    kinds.get("agent") && plural(kinds.get("agent")!, "agent"),
    kinds.get("server") && plural(kinds.get("server")!, "server"),
    kinds.get("shell") && plural(kinds.get("shell")!, "shell"),
    kinds.get("app") && plural(kinds.get("app")!, "app"),
    ciRuns && plural(ciRuns, "CI run"),
  ].filter(Boolean);
  const machines = pathOf({ page: "machines", project, at: { at: "machines", running: true } }, names);
  // Your work's machines: on the reader's personal project, their own and its Cloud workspaces; on a team's, none (Arugula #1400, #2208).
  const hosted = (id: string | undefined) => (id ? session?.daemons.find((d) => d.id === id)?.hosted : undefined);
  const ownMachines = yourWorkHosts(fleet.list, { project, personal: !!p && ownerKey(p) === PERSONAL, hosted });
  const [convs, setConvs] = useState<number | null>(null);
  /** Pane `id` of machine `host`, on its machine's page, as Open in Panes shows one. */
  const paneAt = (host: string, id: number) => {
    const machine = fleet.host(host)?.id;
    go(pathOf({ page: "machines", project, at: machine ? { at: "machine", machine, pane: id } : { at: "machines", name: host, pane: id } }, names));
  };

  /** A board's tile; on Home, with who leads it, as iPhone's row says, and it opens on its channel (Arugula #1813). */
  const tile = (b: OvBoard, led = false) => {
    const to = pathOf({ page: "board", project, board: b.id }, names);
    const says = boardSays(b);
    return (
      <Surface key={b.id} kind="card" as="li" class="ov-board" data-ov-board={b.id} data-ov-standing={b.standing}>
        <a class="ov-board-title" href={to} onClick={(e) => (led && openOnChannel(b.id), follow(e, to))} data-ov-board-title>
          <Mark state={MARK[b.standing]} />
          <span>{b.title}</span>
        </a>
        <div class="ov-board-bar">
          <span class="ov-bar" role="progressbar" aria-valuemin={0} aria-valuemax={b.total} aria-valuenow={b.done} aria-label={`${b.done} of ${b.total} done`}>
            <i style={{ width: `${b.total ? Math.round((100 * b.done) / b.total) : 0}%` }} />
          </span>
          <span class="m-meta" data-ov-board-count>
            {b.total ? `${b.done}/${b.total}` : "–"}
          </span>
        </div>
        <p class="ov-says m-meta" data-ov-board-says>
          {says.map((x, i) => [i > 0 && " · ", <span key={x.standing} data-standing={MARK[x.standing]}>{x.words}</span>])}
        </p>
        {led && (
          <p class="ov-says m-meta" data-ov-board-lead>
            {b.lead ? `Led by ${b.lead.session}${b.lead.machineName ? ` on ${b.lead.machineName}` : ""}` : "No lead"}
          </p>
        )}
      </Surface>
    );
  };

  // The Overview's tabs and panes (Lift 9, design lift §3.12): the chief of
  // staff's view. Tab 1 is the title line over its default pane, Boards;
  // what the chief of staff and you open goes beside it or in a tab of its
  // own, from the person's layout of `overview:prj_…` (#1496).
  // Its tab never becomes current and its pane never takes the keys.
  // A phone reads it too: its tabs are views there (Arugula #1714).
  const arranged = usePlaceLayout(`overview:${project}`, (why) => api.toast(`Couldn't change the layout: ${why}`));
  const layout = arranged.layout;
  const [tab, setTabNow] = useState(HOME);
  /** A phone's pane besides the tabs: Home, the chief of staff or Needs you, else null for the tab. */
  const [phoneView, setPhoneView] = useState<PhoneView | null>(phone ? FIRST : null);
  /** The kind a Home chip opened Needs you at (Arugula #2113); none, them all. */
  const [needsOnly, setNeedsOnly] = useState<NeedKind | null>(null);
  const ideas = useIdeas(phone ? project : null);
  const setTab = (t: string) => (busyNow(), setPhoneView(null), setTabNow(t));
  // A phone's panes, as a machine's (#815): a swipe moves to the next or previous one, read as it lands.
  const pager = useRef<HTMLDivElement>(null);
  const paged = useRef<{ near: (dir: 1 | -1) => string | undefined; show: (id: string) => void }>({ near: () => undefined, show: () => {} });
  useEffect(() => {
    const el = pager.current;
    if (!phone || !el) return;
    return attachSwipe(el, {
      moved: () => el.firstElementChild as HTMLElement | null,
      has: (dir) => paged.current.near(dir) !== undefined,
      commit: (dir) => {
        const to = paged.current.near(dir);
        if (to !== undefined) paged.current.show(to);
      },
    });
  }, [phone]);
  // Each pane is the whole screen under the bars: from the pager's top to the places' bar (or the window's foot).
  const [pagerHeight, setPagerHeight] = useState(0);
  useLayoutEffect(() => {
    if (!phone) return;
    const fit = () => {
      const el = pager.current;
      if (!el) return;
      const foot = document.querySelector("[data-phone-tabs]")?.getBoundingClientRect().top ?? window.innerHeight;
      setPagerHeight(Math.max(220, Math.floor(foot - el.getBoundingClientRect().top - 12)));
    };
    fit();
    const raf = requestAnimationFrame(fit);
    window.addEventListener("resize", fit);
    return () => (cancelAnimationFrame(raf), window.removeEventListener("resize", fit));
  }, [phone]);
  const [focused, setFocused] = useState<string | null>(null);
  const [max, setMax] = useState<string | null>(null);
  const tabNow = layout.tabs.find((t) => t.id === tab) ?? layout.tabs[0]!;
  useEffect(() => {
    if (tabNow.id !== tab) setTabNow(HOME);
    // A tab that waited on you, looked at: its Needs you item goes (Arugula #1680).
    if (tabNow.for_you) void seenTab(place, tabNow.id);
  }, [tabNow.id]);
  // A link's tab (a Needs you row's, Arugula #1882): shown, its pane focused.
  useNamedTab(arranged, (t, pane) => (setTab(t), pane && setFocused(pane)));
  // Its panes work as Machines' do (#1589): drag a pane to an edge, drag a divider.
  const placeDesk = usePlaceDesk(arranged, tabNow, { defaults: [BOARDS], title: (t) => tabTitle(t, "Overview"), setTab });
  /** The tabs the chief of staff placed (Arugula #2475: no strip), each a view of the canvas. */
  const placed = layout.tabs.slice(1);
  const closeTab = (t: string) => (void arranged.change({ op: "close_tab", tab: t }), t === tab && setTab(HOME));
  useBindings(
    phone
      ? []
      : [
          { ...control("board.pane.back"), when: () => !!max, run: () => setMax(null) },
          // A placed tab's Esc: back to the canvas, once nothing in it took the key.
          { ...control("ov.back"), when: (e) => !max && tabNow.id !== HOME && !escapeTaken(e) && !dialogUp() && !document.activeElement?.closest("[data-kit=panel]"), bar: () => tabNow.id !== HOME, run: () => setTab(HOME) },
        ],
    [phone, max, tabNow.id],
  );
  const closePane = (pane: string) => {
    void arranged.change({ op: "close", pane });
    if (focused === pane) setFocused(null);
    if (max === pane) setMax(null);
  };
  const maxPane = (pane: string, own: boolean) => {
    if (max === pane) return setMax(null);
    setMax(pane);
    setFocused(pane);
    // A default pane's ⤢ is this page's: the record keeps only what was opened.
    if (!own) void arranged.change({ op: "maximise", pane });
  };
  const reset = () => (setMax(null), setFocused(null), void arranged.change({ op: "reset" }));
  // + Pane (#1589): Open anything (#1602), #agents first, beside the pane you're in or in a tab.
  const [paneSheet, setPaneSheet] = useState(false);
  /** The pane + Pane adds beside (a pane's +), or null for the one you're in. */
  const [splitAt, setSplitAt] = useState<string | null>(null);
  const openSheet = (at: string | null) => (setSplitAt(at), setPaneSheet(true));
  const nearId = splitAt ?? (focused && (focused === BOARDS || tabNow.panes.some((x) => x.id === focused)) ? focused : tabNow.id === HOME ? BOARDS : (tabNow.panes.at(-1)?.id ?? null));
  const near = nearId ? { id: nearId, title: nearId === BOARDS ? defaultTitle(nearId) : (tabNow.panes.find((x) => x.id === nearId)?.title ?? "it") } : null;
  /** What the Overview draws itself: a Doc, a run. A PR is PaneBody's (Arugula #1629). */
  const own = (x: LayoutPane) => {
    if (x.kind === "doc" && !x.machine) return <DocPage project={project} doc={x.ref} place={max === x.id ? "max" : "pane"} />;
    if (x.kind === "run" && x.ref.startsWith("run_") && !x.offline) return <RunPage project={project} run={x.ref} pane />;
    return null;
  };
  const item = (x: LayoutPane): PaneItem =>
    paneItem(x, {
      body: <PaneBody p={x} project={project} platform={(path) => path} own={own} retarget={(q, ref) => void retargetPane(arranged, q, ref)} />,
      above: x.kind === "prompt" ? <PromptAsk p={x} /> : undefined,
      meta: paneMeta(x, defaultTitle, CHIEF_WORD),
      dot: arranged.quiet.has(x.id),
      mine: !x.opened_by.machine,
      agent: CHIEF_WORD,
      max: () => maxPane(x.id, false),
      close: () => closePane(x.id),
      restore: x.in_place_of ? { name: defaultTitle(x.in_place_of), run: () => closePane(x.id) } : undefined,
    });
  const opened = tabNow.panes.map(item);
  // Panes open beside tab 1: Boards compacts to a list, and the right column narrows to a quarter.
  const beside = !phone && (opened.length > 0 || tabNow.id !== HOME);
  const compact = beside && tabNow.id === HOME;
  // A default pane you closed stays closed until Reset; one the chief of staff stands something in place of is hidden, ↺ puts it back.
  const gone = new Set([...layout.closed_defaults, ...layout.tabs[0]!.panes.flatMap((x) => (x.in_place_of ? [x.in_place_of] : []))]);

  // The next-morning tidy (§3.12): your first look on a new day sends what
  // the chief of staff opened before today, and you haven't touched, to the
  // closed list: its panes in tab 1, and its tabs that no longer wait on you
  // (a prompt's tab waits until it's answered). The header offers them back.
  const place = `overview:${project}`;
  const { overnight, reopen } = useNextMorningTidy(arranged, place, inbox?.items ?? null, !phone, refocus);

  const intro = useFirstVisit(PROJECT_INTRO);
  // The title's ⋯: Reset and what was closed, what the tidy closed overnight, and the tabs the chief of staff placed (no strip, Arugula #2475).
  const more: MenuItem[] = phone
    ? []
    : [
        ...layoutItems(layout, reset, (pane) => void arranged.change({ op: "reopen", pane })),
        ...(overnight.length ? ["separator" as const, ...overnight.map((x) => ({ label: `Reopen ${x.title}`, detail: "closed overnight", run: () => reopen(x.id), attrs: { "data-ov-reopen": x.id } }))] : []),
        ...(placed.length ? ["separator" as const, ...placed.map((t) => ({ label: `Open ${tabTitle(t, "Overview")}`, detail: t.for_you ? "for you" : undefined, run: () => setTab(t.id), attrs: { "data-ov-open-tab": t.id } }))] : []),
      ].filter((x, i, all) => x !== "separator" || (i > 0 && all[i - 1] !== "separator"));
  const title = (
    <header class="ov-title" data-ov-title>
      <h1>{p?.name ?? "Overview"}</h1>
      <span class="ov-title-end">
        {chat.on && p?.team && <Faces p={p} />}
        {!phone && <ChangedLine layout={layout} reset={reset} agent={CHIEF_WORD} />}
        {more.length > 0 && (
          <IconButton label="The Overview's layout" class="bar-btn sq" data-ov-more onClick={(e) => menuAt(e, more)}>
            <MoreIcon size="sm" />
          </IconButton>
        )}
      </span>
      <p class="m-meta" data-ov-stats aria-busy={views === null || undefined}>
        {views === null ? (
          "Reading the boards…"
        ) : (
          <>
            <span data-standing="working">{working} working</span> · <span data-standing={failing ? "failing" : undefined}>{failing} failing</span> · {doneToday} done today
          </>
        )}
      </p>
      {intro && (
        <p class="m-meta" data-ov-intro>
          A project holds your boards, Docs and the machines working on them.
        </p>
      )}
    </header>
  );
  // Your work (Arugula #1400, #2078), on the reader's personal project: their own machines' conversations and its Cloud workspaces' (#2208), never a teammate's or a team's box; shown once it lists one, or a paused box to wake, under the boards in their pane.
  const yourWork = ownMachines.length > 0 && (
    <section class="ov-your-work" aria-label="Your work" data-ov-your-work hidden={!convs}>
      {/* Its head is Your work's: it folds to one line there (#2135). */}
      <YourWork
        phone={phone}
        on={{
          fleet,
          hosts: ownMachines,
          workspaceOf: (h) => hosted(fleet.host(h)?.id),
          show: paneAt,
          toast: (t) => api.toast(t),
          counted: setConvs,
          head: (
            <>
              <h2>Your work</h2>
              <span class="m-meta">Claude Code and Codex conversations on {ownMachines.length > 1 ? "your machines" : ownMachines[0]}, newest first</span>
            </>
          ),
        }}
      />
    </section>
  );
  const boardsPane = (
    <section class="ov-pane" aria-label="Boards" data-ov-boards-pane>
      <header class="ov-head">
        <h2>Boards</h2>
        <span class="m-meta">
          {moved.length} moving{quiet.length ? ` · ${quiet.length} ${phone ? "quiet" : "not moving"}` : ""}
        </span>
      </header>
      {views !== null && o.boards.length === 0 && closedWeek.length === 0 ? (
        <p class="ov-quiet" data-ov-empty>
          <Shapes />
          No open boards.{" "}
          <a href={pathOf({ page: "boards", project }, names)} onClick={(e) => follow(e, pathOf({ page: "boards", project }, names))}>
            Boards
          </a>
        </p>
      ) : !phone ? (
        <BoardsLedger project={project} boards={o.boards} closed={closedWeek} pinned={arranged.layout.pinned} pin={(board, on) => void arranged.change({ op: "pin", board, on })} markOf={(b) => MARK[b.standing]} busy={views === null} compact={compact} />
      ) : (
        <ul class="ov-boards" data-ov-boards data-compact={compact ? "" : undefined} aria-busy={views === null || undefined}>
          {moved.map((b) => tile(b))}
          {quietOpen && quiet.map((b) => tile(b))}
          {quiet.length > 0 && !quietOpen && (
            <li class="ov-board ov-folded">
              <button type="button" class="ov-board-title" aria-expanded={false} data-ov-quiet onClick={() => setQuietOpen(true)}>
                <Mark state="idle" />
                <span>{quiet.length} quiet</span>
                <ChevronIcon dir="right" size="xs" />
              </button>
              <p class="ov-says m-meta" data-ov-quiet-names>{quiet.map((b) => b.title).join(", ")}</p>
            </li>
          )}
        </ul>
      )}
      {yourWork}
    </section>
  );
  // Running (#1626): one line under the panes, its counts; it opens the
  // Running drawer. On a phone, a line that goes to Machines, as before.
  const runningWords = (
    <>
      <b>Running</b>
      <span class="m-meta">
        {running.length ? running.join(" · ") : "nothing"}
        {elsewhere ? (
          <span data-ov-running-elsewhere title="Running on your machines outside this project">
            {" · "}
            {elsewhere} elsewhere
          </span>
        ) : null}
        {failed ? (
          <>
            {" · "}
            <span data-standing="failing">{failed} failed</span>
          </>
        ) : null}
      </span>
    </>
  );
  const runningLine = phone ? (
    <a class="ov-running" href={machines} onClick={(e) => follow(e, machines)} data-ov-running>
      {runningWords}
      <span class="ov-head-end m-meta">open</span>
    </a>
  ) : (
    <button type="button" class="ov-running" aria-haspopup="dialog" data-ov-running onClick={openRunning}>
      <Mark state={kinds.get("agent") ? "working" : "idle"} />
      {runningWords}
    </button>
  );
  // While tab 1 has nothing beside Boards, its empty space invites you to arrange it (#1498, Jake's idea).
  const ask = (text: string) => requestAnimationFrame(() => fillComposer(text));
  const invite = !opened.length && !!staffRoom && (
    <div class="ov-invite" data-ov-invite>
      <p class="m-meta">Your chief of staff can arrange this space: ask it to put a Doc, a run or a review here.</p>
      <div class="ov-invite-asks">
        {ASKS.map((a) => (
          <button key={a} type="button" class="secondary small" data-ov-ask={a} onClick={() => ask(a)}>
            {a}
          </button>
        ))}
      </div>
    </div>
  );
  // The invitation sits under Boards, in its pane: it isn't one of the record's.
  const items: Record<string, PaneItem> = Object.fromEntries(opened.map((x) => [x.id, x]));
  if (tabNow.id === HOME && !gone.has(BOARDS))
    items[BOARDS] = {
      id: BOARDS,
      // One shape with or without the invitation, so Boards keeps its state (a row opened in place) as the staff room arrives.
      body: (
        <>
          {boardsPane}
          {invite && <div data-ov-default={INVITE}>{invite}</div>}
        </>
      ),
      title: defaultTitle(BOARDS),
      default: true,
      max: () => maxPane(BOARDS, true),
      close: () => closePane(BOARDS),
      data: { "data-ov-default": BOARDS },
    };
  // A phone's placed tab: its panes, as tab 1 draws them on a computer.
  const phonePanes = (
    <>
      {placeDesk.root && (
        <TreePanes
          label={tabNow.id === HOME ? "Overview" : tabTitle(tabNow, "Overview")}
          root={placeDesk.root}
          items={items}
          focused={focused}
          max={max}
          min={PANE_MIN}
          onFocus={(pane) => (pane !== focused && setFocused(pane), arranged.seen(pane))}
          onWeights={placeDesk.onWeights}
          onDrop={placeDesk.onDrop}
          onSplit={openSheet}
        />
      )}
      {!placeDesk.root && (
        <EmptyLine data-ov-tab-empty>
          Nothing here.{" "}
          <button type="button" class="link" data-place-add-empty onClick={() => openSheet(null)}>
            Add a pane
          </button>
          , or Reset puts Boards back.
        </EmptyLine>
      )}
    </>
  );
  // A phone's Add a pane (Arugula #1813): from the pane menu on any pane, #agents among its rooms; it lands in the tab shown, and shows it.
  const phoneSheet = paneSheet && <AddPaneSheet project={project} place={`overview:${project}`} own={{ chat: roomChoices(project).map((c) => ({ key: typeof c.pane === "function" ? c.id : c.pane.ref, kind: "chat" as const, label: c.label, unread: c.unread, take: c.pane })) }} near={near} close={() => setPaneSheet(false)} add={(x, where) => void addPane(arranged, tabNow, x, where).then((pane) => pane && (setFocused(pane), setTab(tabNow.id)))} />;
  // A phone's panes (Arugula #1714), in order: the chief of staff, Needs
  // you, Boards, then the tabs placed here.
  const needCount = needsCount(inbox?.items ?? [], platform.me?.account);
  const phoneOrder = [{ id: HOME_VIEW, title: "Home" }, { id: CHIEF_VIEW, title: "Chief of staff" }, { id: NEEDS_VIEW, title: "Needs you", detail: needCount ? String(needCount) : undefined }, ...(phoneView === IDEAS_VIEW ? [{ id: IDEAS_VIEW, title: "New ideas" }] : []), { id: HOME, title: "Boards" }, ...layout.tabs.slice(1).map((t) => ({ id: t.id, title: tabTitle(t, "Overview") }))];
  const shownId = phoneView ?? tabNow.id;
  const at = Math.max(0, phoneOrder.findIndex((x) => x.id === shownId));
  // A Home chip's kind lasts until another pane shows (Arugula #2113).
  const showPhone = (id: string) => (setNeedsOnly(null), id === HOME_VIEW || id === NEEDS_VIEW || id === CHIEF_VIEW || id === IDEAS_VIEW ? (busyNow(), setPhoneView(id)) : setTab(id));
  paged.current = { near: (dir) => phoneOrder[at + dir]?.id, show: showPhone };
  const paneMenu = (e: MouseEvent) =>
    menuAt(e, [
      ...phoneOrder.map((x, i) => ({ label: x.title, detail: x.detail, current: i === at, run: () => showPhone(x.id), attrs: { "data-ov-pane-pick": x.id } })),
      { label: "Add a pane…", run: () => openSheet(null), attrs: { "data-ov-pane-add": "" } },
      ...(tabNow.id !== HOME && !phoneView ? [{ label: `Close ${tabTitle(tabNow, "Overview")}`, run: () => (void arranged.change({ op: "close_tab", tab: tabNow.id }), setTab(HOME)), attrs: { "data-ov-pane-close": tabNow.id } }] : []),
    ]);
  // The row under the top bar, as a machine's phone header: the pane's name (a menu of them all) and where a swipe lands.
  const pagerHead = (
    <div class="ov-pager-head" data-ov-pager-head>
      <button type="button" class="bar-btn ov-pager-name" aria-haspopup="menu" data-ov-pager-name onClick={paneMenu}>
        <span>{phoneOrder[at]!.title}</span>
        {shownId !== NEEDS_VIEW && shownId !== HOME_VIEW && needCount > 0 && <span class="m-meta" data-ov-pager-needs>· Needs you {needCount}</span>}
        <ChevronIcon dir="down" size="xs" />
      </button>
      <span class="pane-pos" data-ov-pager-pos>
        <span class="pane-dots" aria-hidden="true">
          {phoneOrder.map((x, i) => (
            <i key={x.id} class={i === at ? "on" : undefined} />
          ))}
        </span>
        <span class="pane-count">
          {at + 1}/{phoneOrder.length}
        </span>
      </span>
    </div>
  );
  // What waits on you in a tab the chief of staff placed here: its row opens it on the canvas (no numbers: there's no strip, Arugula #2475).
  const tabOf = (i: InboxItem) => {
    if (i.subject.place !== place || !i.subject.tab) return null;
    const n = layout.tabs.findIndex((t) => t.id === i.subject.tab) + 1;
    return n > 0 ? { n, word: phone ? undefined : "for you", go: () => setTab(i.subject.tab!) } : null;
  };
  // Needs you, the canvas's first panel (P9): under the title, its keys going on into the boards.
  const canvasNeeds = <NeedsYou project={project} keyed fleet={fleet} toast={(t) => api.toast(t)} tabOf={tabOf} below={boardsBelow} data-ov-needs />;
  const main = phone ? (
    <Surface kind="section" as="section" class="ov-main" aria-label="Overview" tabIndex={-1} data-ov-main data-work>
      {tabNow.id === HOME && title}
      {tabNow.id === HOME && !opened.length ? boardsPane : phonePanes}
      {runningLine}
    </Surface>
  ) : (
    <Surface kind="section" as="section" class="ov-main" aria-label="Overview" tabIndex={-1} data-ov-main data-work>
      {tabNow.id !== HOME && (
        <div class="ov-tab-back" data-ov-tab-back={tabNow.id}>
          <button type="button" class="link" data-ov-canvas onClick={() => setTab(HOME)}>
            <ChevronIcon dir="left" size="xs" /> Overview
          </button>
          <h2>{tabTitle(tabNow, "Overview")}</h2>
          <IconButton label={`Close ${tabTitle(tabNow, "Overview")}`} class="bar-btn sq" data-ov-tab-close={tabNow.id} onClick={() => closeTab(tabNow.id)}>
            <CloseIcon size="sm" />
          </IconButton>
        </div>
      )}
      {tabNow.id === HOME && title}
      {tabNow.id === HOME && canvasNeeds}
      {placeDesk.root && (
        <TreePanes
          label={tabNow.id === HOME ? "Overview" : tabTitle(tabNow, "Overview")}
          root={placeDesk.root}
          items={items}
          focused={focused}
          max={max}
          min={PANE_MIN}
          onFocus={(pane) => (pane !== focused && setFocused(pane), arranged.seen(pane))}
          onWeights={placeDesk.onWeights}
          onDrop={placeDesk.onDrop}
          onSplit={openSheet}
        />
      )}
      {!placeDesk.root && (
        <EmptyLine data-ov-tab-empty>
          Nothing here.{" "}
          <button type="button" class="link" data-place-add-empty onClick={() => openSheet(null)}>
            Add a pane
          </button>
          , or Reset puts Boards back.
        </EmptyLine>
      )}
      {runningLine}
      <PlaceDragGhost />
      {paneSheet && <AddPaneSheet project={project} place={`overview:${project}`} tabs={false} own={{ chat: roomChoices(project).map((c) => ({ key: typeof c.pane === "function" ? c.id : c.pane.ref, kind: "chat" as const, label: c.label, unread: c.unread, take: c.pane })) }} near={near} close={() => setPaneSheet(false)} add={(x, where) => void addPane(arranged, tabNow, x, where).then((pane) => pane && setFocused(pane))} />}
    </Surface>
  );

  // Home (Arugula #1813): each row one tap to its pane or page; its long lists cut short (Arugula #2115).
  const home = phone && (
    <PhoneHome
      project={project}
      // A personal project's too (Arugula #2423): a new account has only that, and its panel offers Start with chat off.
      chief={p && (!p.team || chat.on) ? { unread: staffRoom?.unread ?? 0, open: () => showPhone(CHIEF_VIEW) } : null}
      needs={<NeedsYou project={project} keyed fleet={fleet} toast={(t) => api.toast(t)} tabOf={tabOf} card={{ kind: (k) => (showPhone(NEEDS_VIEW), setNeedsOnly(k)), blocked: { n: blockedBoards(views ?? []), open: () => go(pathOf({ page: "boards", project }, names)) } }} />}
      ideas={ideas}
      allIdeas={() => showPhone(IDEAS_VIEW)}
      boards={o.boards.map((b) => tile(b, true))}
      placed={layout.tabs.slice(1).map((t) => ({ id: t.id, title: tabTitle(t, "Overview"), open: () => showPhone(t.id) }))}
    />
  );
  // A review opened here (a Needs you row, a board's PR) is a pane of the Overview's, beside the one you're in, not a jump to Machines (Arugula #2368).
  const showHere = async (pane: LayoutNewPane) => {
    const r = await arranged.change({ op: "show", pane, intent: "beside", tab: tabNow.id, in_place_of: null });
    if (r?.pane) (setFocused(r.pane), setTab(tabNow.id));
  };
  // The chief of staff's conversation, alone (P10): no other tab, nothing over it.
  const panel = () => <AgentPanel project={project} targets={[]} fleet={fleet} session={session} />;
  return (
    <ReviewHere.Provider value={showHere}>
      <div class={["ov", phone && "phone", beside && "is-beside"].filter(Boolean).join(" ")} data-overview={project} data-ov-beside={beside || undefined} style={{ "--ov-bar-bottom": `${phone ? 0 : barBottom}px` }}>
        {phone ? (
          <>
            <InViewsRow fallback={pagerHead}>{pagerHead}</InViewsRow>
            <div class="ov-pager" ref={pager} style={pagerHeight ? { height: `${pagerHeight}px` } : undefined} data-ov-pager={shownId}>
              {phoneView === HOME_VIEW ? (
                home
              ) : phoneView === NEEDS_VIEW ? (
                <NeedsYou project={project} keyed fleet={fleet} toast={(t) => api.toast(t)} tabOf={tabOf} only={needsOnly && { kind: needsOnly, clear: () => setNeedsOnly(null) }} />
              ) : phoneView === IDEAS_VIEW ? (
                <div class="ov-main" data-ideas-page>
                  <Ideas project={project} ideas={ideas} />
                </div>
              ) : phoneView === CHIEF_VIEW ? (
                panel()
              ) : (
                main
              )}
            </div>
            {phoneSheet}
          </>
        ) : (
          <>
            {main}
            <div class="ov-side" data-ov-side>
              {panel()}
            </div>
            <Keybar />
          </>
        )}
        {cardOpen && shownView && (
          <Drawer
            r={cardOpen}
            platform={(path) => path}
            close={() => go(pathOf({ page: "project", project }, names))}
            project={project}
            others={shownView.zones.flatMap((z) => z.rows)}
            write={!!p && mayWrite(p)}
            act={act}
            id={shownView.board.id}
          />
        )}
      </div>
    </ReviewHere.Provider>
  );
}
