// The board's desk (Lift 5a, plan §3.3; "desk" is the code's word, never
// the screen's): what the Boards page draws around a board's lanes. On the
// left two thirds, the tabs (`1`–`6`: the board's own, then those opened
// beside it, Lift 5b's ./arranged.tsx), the red alert strip, the open PRs folded one row each, and the
// title block and progress (its lead is the panel's, #1571). On the right third, the
// board's Needs you as NeedRows (its asks, and the agents' asks and to-dos
// on its issues from the project's Inbox, Arugula #1469; a teammate's
// folded under one neutral row each),
// then the agent panel (#1520, #1522's shape): ✦ the chief of staff, and
// the board's one tab, which flips between its lead (Lead 🔒, the private
// conversation) and its channel (# the board, its thread). A page without
// the agent panel (no machines) keeps the board's thread alone. A tile
// moving into Done wins, and so do the title and bar when the board reaches
// all of it (kit/win.ts).

import { createContext, type ComponentChildren } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import type { BoardRow, BoardView, ChatRoom, CiAlerts, InboxItem } from "../proto";
import { chat } from "../chat-store";
import { platformFetch } from "../maintenance";
import { usePlatformApi } from "../platform-api";
import { shownSession } from "../chief-of-staff";
import { RoomBody } from "../chat/room";
import { CallBar, CallButton, CallLive, useInCall } from "../chat/call-bar";
import { useSubscribe } from "../ui/hooks";
import { Avatar } from "../kit/avatar";
import { CHIEF_KEY, Panel, panelKey, usePanel, type PanelTarget } from "../kit/panel";
import { PrMark, prMarkOf } from "../kit/pr-mark";
import { Row } from "../kit/row";
import { StateMark } from "../kit/state-mark";
import type { TabItem } from "../kit/tabs";
import { play } from "../kit/news";
import { win } from "../kit/win";
import { boards } from "./store";
import { boardPlace, PlaceTabs } from "./arranged";
import { boardItems, itemFor, itemWord, liveSessions, prWord, redLine, waitingOf, type OpenPr } from "./text";

/** Wins on a board as its view changes: a row newly in Done, and the
 * board reaching all of it. Nothing on its first read or another board. */
export function useDeskWins(view: BoardView | null, id: string) {
  const was = useRef<{ id: string; lanes: Map<string, string>; done: number } | null>(null);
  useEffect(() => {
    if (!view) return;
    const rows = view.zones.flatMap((z) => z.rows);
    const { done, total } = view.board.progress;
    const before = was.current?.id === id ? was.current : null;
    was.current = { id, lanes: new Map(rows.map((r) => [r.id, r.lane])), done };
    if (!before) return;
    const board = document.querySelector(`:is([data-board-desk="${CSS.escape(id)}"], [data-board="${CSS.escape(id)}"])`);
    // A done count going up rolls in (kit/news.ts).
    if (done > before.done) play(board?.querySelector("[data-board-count]"), "roll");
    if (total > 0 && done >= total && before.done < total) {
      win([board?.querySelector("[data-board-heading]"), board?.querySelector("[data-board-progress]")], "finished");
      return;
    }
    const moved = rows.find((r) => r.lane === "done" && before.lanes.has(r.id) && before.lanes.get(r.id) !== "done");
    if (moved) win(board?.querySelector(`[data-board-row="${CSS.escape(moved.id)}"]`), "done");
  }, [view, id]);
}

export function DeskTabs({ tabs, current, pick, close, children }: { tabs: TabItem[]; current: string; pick: (id: string) => void; close: (id: string) => void; children?: ComponentChildren }) {
  return (
    <div class="board-desk-tabs" data-board-tabs data-place-tabs>
      <PlaceTabs label="The board's tabs" tabs={tabs} current={current} onPick={pick} onClose={close} />
      {children}
    </div>
  );
}

/** The project's CI alerts (Arugula #774): each branch that's red, as a red mark and edge (no fill), with its issue. Nothing when none is open or they can't be read. */
export function AlertStrip({ project, platform }: { project: string; platform: (path: string) => string | undefined }) {
  const [open, setOpen] = useState<CiAlerts["open"]>([]);
  useEffect(() => {
    let live = true;
    const read = () =>
      void platformFetch(`/api/projects/${encodeURIComponent(project)}/ci-alerts`, { credentials: "same-origin" })
        .then((r) => (r.ok ? (r.json() as Promise<CiAlerts>) : null))
        .then((a) => live && setOpen(a?.on ? a.open : []))
        .catch(() => {});
    read();
    const back = () => document.visibilityState === "visible" && read();
    document.addEventListener("visibilitychange", back);
    return () => {
      live = false;
      document.removeEventListener("visibilitychange", back);
    };
  }, [project]);
  if (!open.length) return null;
  return (
    <div class="board-alerts" data-board-alerts>
      {open.map((a) => {
        const href = platform(`/p/${project}/issues/${a.issue}`);
        return (
          <div key={a.issue} class="board-alert" role="alert" data-board-alert={a.branch}>
            <StateMark state="failing" word={redLine(a)} />
            {href && (
              <a class="k-button is-plain" href={href} data-board-alert-issue={a.issue}>
                Open #{a.number}
              </a>
            )}
          </div>
        );
      })}
    </div>
  );
}

/** The board's open PRs, one row each above its lanes: GitHub's mark for its state and checks, its number and title, then its queue or state. A click opens it as a tab. */
export function PrFold({ prs, open }: { prs: OpenPr[]; open: (pr: OpenPr) => void }) {
  if (!prs.length) return null;
  return (
    <div class="board-prs" aria-label="Open PRs" data-board-prs>
      {prs.map((p) => (
        <Row
          key={p.id}
          mark={<PrMark {...prMarkOf(p.live)} />}
          title={`${p.label} ${p.live.title}`}
          meta={[prWord(p.live)]}
          onClick={() => open(p)}
          data-board-pr={p.id}
        />
      ))}
    </div>
  );
}

/** The project's Inbox, for a board: the agents' items on its rows' issues (Arugula #1469), who reads, and how they answer. Null where the page has no Inbox (the shell's block: board asks alone). Read again when the stream says the Inbox changed, and after an answer. */
export interface BoardInbox {
  byRow: Map<string, InboxItem[]>;
  /** All of the project's items, for those not on a row (a tab an agent opened for you). */
  items: InboxItem[];
  me: string | null;
  name: (account: string) => string;
  answer: (i: InboxItem, choice: string, note?: string) => Promise<boolean>;
}

export function useBoardInbox(view: BoardView | null): BoardInbox | null {
  const api = usePlatformApi();
  useSubscribe((fn) => chat.subscribe(fn));
  const said = chat.inbox?.heard ?? 0;
  const project = view?.board.project;
  const [read, setRead] = useState<{ project: string; items: InboxItem[] } | null>(null);
  const [tick, setTick] = useState(0);
  useEffect(() => {
    if (!api.inbox || !project) return;
    let live = true;
    api.inbox.read(project).then(
      (v) => live && setRead({ project, items: v.items ?? [] }),
      () => {},
    );
    return () => void (live = false);
  }, [project, said, tick]);
  const inbox = api.inbox;
  if (!inbox || !view || !read || read.project !== project) return null;
  return {
    byRow: boardItems(
      view.zones.flatMap((z) => z.rows),
      read.items,
    ),
    items: read.items,
    me: inbox.me(),
    name: inbox.name,
    answer: (i, choice, note) =>
      inbox.answer(i.id, choice, note).then(
        () => (setTick((n) => n + 1), true),
        (e: Error) => (api.toast(`Couldn't answer it: ${e.message}`), false),
      ),
  };
}

/** Each row's word for the agents' items on it, for its tile: the reader's first ("asks you", "waits on you"), else a teammate's ("asks Jake"). */
export const RowItems = createContext<Map<string, { word: string; mine: boolean }>>(new Map());

export function rowItemWords(inbox: BoardInbox | null): Map<string, { word: string; mine: boolean }> {
  const out = new Map<string, { word: string; mine: boolean }>();
  if (!inbox) return out;
  for (const [row, items] of inbox.byRow) {
    const whos = items.map((i) => ({ i, who: itemFor(i, inbox.me, inbox.name) }));
    const pick = whos.find((x) => x.who === "you") ?? whos[0];
    if (pick) out.set(row, { word: itemWord(pick.i, pick.who), mine: pick.who === "you" });
  }
  return out;
}

/** The board's Needs you (Arugula #1654): the project's one list, as on
 * every page, with this board's own first ("On this board": its asks, the
 * agents' items on its issues, what an agent put in a tab here) and the
 * rest after, never hidden. `at` is the ask a link names, drawn open. A
 * page without the list (no machines of its own) draws none. */
export function BoardNeedsYou({ view, id, at, tabs, setTab }: { view: BoardView; id: string; at?: string; tabs: { id: string }[]; setTab: (tab: string) => void }) {
  const { NeedsYou } = usePlatformApi();
  if (!NeedsYou) return null;
  // Each row's issue, and its number: an item on it says `#N`, as its tile does.
  const numbers = new Map(view.zones.flatMap((z) => z.rows.flatMap((r) => (r.pointer.kind === "issue" ? [[r.pointer.id, r.live?.number] as const] : []))));
  const place = boardPlace(id);
  const has = (i: InboxItem) => i.subject.board === id || i.subject.place === place || (!!i.subject.issue && numbers.has(i.subject.issue));
  const ref = (i: InboxItem) => {
    const n = i.subject.issue ? numbers.get(i.subject.issue) : undefined;
    return n ? `#${n}` : undefined;
  };
  const tabOf = (i: InboxItem) => {
    if (i.subject.place !== place || !i.subject.tab) return null;
    const n = tabs.findIndex((t) => t.id === i.subject.tab) + 1;
    return n > 0 ? { n, go: () => setTab(i.subject.tab!) } : null;
  };
  return <NeedsYou project={view.board.project} here={{ label: "On this board", has, ref }} tabOf={tabOf} open={at} />;
}

/** A row's worker as the agent panel's tab: its live agent block on a machine (the one that needs you, else the one that moved last). Null without one. */
export function workerOf(r: BoardRow, board: string): PanelTarget | null {
  const w = liveSessions(r, waitingOf(r))[0];
  if (w?.kind !== "block" || !w.machine) return null;
  const pane = Number(String(w.pane).replace(/^%/, ""));
  return { kind: "agent", role: "worker", machine: w.machine, pane: Number.isFinite(pane) ? pane : undefined, board, row: r.id, title: r.live && "number" in r.live ? `#${r.live.number}` : w.name };
}

/** The board's right third under Needs you (#1520): the agent panel, with ✦ and the board's tab (# channel first, ⇄ Lead 🔒), and `peek` (a card's worker, `j`/`k`) as a visitor; the board's thread alone where the page has no agent panel. */
export function BoardSide({ view, id, phone, above, peek, onPeekClose, write: asked }: { view: BoardView; id: string; phone: boolean; above: ComponentChildren; peek?: PanelTarget | null; onPeekClose?: () => void; write?: boolean }) {
  const AgentPanel = usePanel();
  // Opened to write in (a phone's Tell a board, #1819): the channel's box takes focus as it opens, once; ⇄ lets it go.
  const [write, setWrite] = useState(!!asked);
  const b = view.board;
  const lead = b.lead;
  // The channel first (#1617); ⇄ goes to the lead.
  const [side, setSide] = useState<"lead" | "channel">("channel");
  // The other boards this lead leads: one session, so the same conversation on each.
  const [also, setAlso] = useState<string[]>([]);
  useEffect(() => {
    if (!lead) return;
    let live = true;
    boards.list(b.project).then(
      (l) => live && setAlso(l.boards.filter((o) => o.id !== b.id && !o.closed_at && o.lead?.session === lead.session && o.lead.machine === lead.machine).map((o) => o.title)),
      () => {},
    );
    return () => void (live = false);
  }, [b.project, lead?.session, lead?.machine]);
  const leadT: PanelTarget | null = lead ? { kind: "agent", role: "lead", machine: lead.machine, session: lead.session, pane: lead.pane, board: b.id, title: b.title, label: "Lead 🔒", note: also.length ? `Also leads: ${also.join(", ")}` : undefined } : null;
  const channelT: PanelTarget = { kind: "thread", room: b.id, title: `# ${b.title}`, autofocus: write || undefined };
  const board = side === "lead" && leadT ? leadT : channelT;
  const boardKey = panelKey(board);
  /** The tab in front: the board's (its key), a peeked worker's, or the chief of staff (undefined). */
  const [front, setFront] = useState<string | undefined>(boardKey);
  const flip = () => {
    const next = side === "lead" ? "channel" : "lead";
    setSide(next);
    setWrite(false);
    setFront(panelKey(next === "lead" && leadT ? leadT : channelT));
  };
  // A worker peeked comes to the front; let go, the board's tab is.
  const peekKey = peek ? panelKey(peek) : undefined;
  useEffect(() => setFront(peekKey ?? boardKey), [peekKey]);
  if (!AgentPanel) return (
    <>
      {above}
      <LeadPanel view={view} id={id} phone={phone} write={write} />
    </>
  );
  const shown = front === undefined || front === boardKey || front === peekKey ? front : boardKey;
  return (
    <AgentPanel
      project={b.project}
      above={above}
      targets={[board, ...(peek ? [peek] : [])]}
      current={shown}
      chiefIcon
      toggle={leadT ? { key: boardKey, label: side === "lead" ? "channel" : "lead", title: side === "lead" ? `The board's channel, # ${b.title}` : "The lead, privately", run: flip } : undefined}
      onPick={(k) => (k === CHIEF_KEY ? setFront(undefined) : k === boardKey && shown === boardKey && leadT ? flip() : setFront(k))}
      onClose={peek ? (k) => k === peekKey && onPeekClose?.() : undefined}
    />
  );
}

/** The lead's panel where the page has no agent panel: who leads and where, then the board's thread, which its lead reads, with the box to write to it. */
export function LeadPanel({ view, id, phone, write }: { view: BoardView; id: string; phone: boolean; write?: boolean }) {
  const api = usePlatformApi();
  useSubscribe((fn) => chat.subscribe(fn));
  useSubscribe((fn) => api.ownPane?.watch(fn) ?? (() => {}), [api.ownPane]);
  const lead = view.board.lead;
  const machine = lead ? lead.machine_name || api.machine(lead.machine)?.name || "" : "";
  const name = lead ? shownSession(lead.session) : "No lead yet";
  const head = (
    <div class="board-lead-head" data-board-lead={lead?.session ?? ""}>
      <Avatar name={name} agent />
      <span class="board-lead-who">
        <b>{view.board.title}</b>
        <span class="m-meta">{lead ? ["lead", name, machine].filter(Boolean).join(" · ") : name}</span>
      </span>
      {lead?.pane !== undefined && api.ownPane?.here(lead.machine, lead.pane) && (
        <button type="button" class="k-button is-plain" title="Its pane, on its machine" data-board-lead-open onClick={() => api.goToPane(lead.machine, String(lead.pane), null)}>
          Terminal
        </button>
      )}
    </div>
  );
  // The board's thread, loaded here so its 📞 sits in the head and its call bar under it (Arugula #1921).
  const thread = useLeadRoom(id);
  const room = thread.room;
  const inCall = useInCall(room?.id);
  return (
    <Panel
      label="The board's lead"
      head={head}
      tools={room?.call ? <CallButton room={room.id} now={room.call} keyed={false} class="k-panel-tool" /> : undefined}
      lede={room ? inCall ? <CallBar room={room.id} /> : <CallLive room={room.id} now={room.call} /> : undefined}
    >
      <LeadThread {...thread} phone={phone} write={write} name={lead ? "the lead" : "the board's thread"} />
    </Panel>
  );
}

/** The board's thread, once it has loaded, or why it hasn't. */
function useLeadRoom(id: string): { room: ChatRoom | null; error: string | null; on: boolean | null } {
  const [room, setRoom] = useState<ChatRoom | null>(null);
  const [error, setError] = useState<string | null>(null);
  const on = chat.on;
  useEffect(() => {
    if (!on) return;
    let live = true;
    boards.thread(id).then(
      (r) => live && setRoom(r),
      (e: Error) => live && setError(e.message),
    );
    return () => void (live = false);
  }, [id, on]);
  // Again when control says it changed: who's on its call (Arugula #2216).
  const roomId = room?.id;
  useEffect(() => (roomId ? chat.onRoom(roomId, () => void boards.thread(id).then(setRoom, () => {})) : undefined), [roomId, id]);
  return { room, error, on };
}

function LeadThread({ room, error, on, phone, name, write }: { room: ChatRoom | null; error: string | null; on: boolean | null; phone: boolean; name: string; write?: boolean }): ComponentChildren {
  if (on === false) return <p class="m-meta">The lead's thread comes with chat, which is off for you.</p>;
  if (!room) return <p class="m-meta">{error ? `The thread didn't load: ${error}` : "Loading the thread…"}</p>;
  return (
    <div class="chat-thread board-lead-thread" data-board-thread={room.id}>
      <RoomBody key={room.id} room={room} phone={phone} embedded autofocus={write} name={name} empty={{ title: "Nothing said to the lead yet.", why: "Everyone in the project reads it. Write @name to notify someone." }} />
    </div>
  );
}

