// The chat page on control's chat (M123): a team's channels and DMs, and
// the threads on panes and sessions, all rooms that control holds. The
// sidebar lists them (Starred and the person's own sections first, then each
// team's channels and DMs, the threads by machine, and archives); the room
// is ./room's. Nothing here needs a
// machine to be up: a pane's thread reads and posts with its machine
// asleep, and only its chip waits for it.
//
// Routes: `#chat` (the room last open, else the newest unread, else the
// newest), `#chat=<room>`
// and `#chat=<room>&msg=<n>`, `#chat=activity`, `#chat=search/<words>`.

import { EmptyState } from "../ui/block-states";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import { chat, type ChatStore } from "../chat-store";
import { bold, counted, listedInChat, read } from "./unread";
import { bellFor, openBell } from "./bell";
import { loadNotify, subscribeNotify } from "./notify";
import type { ChatRoom } from "../proto";
import { MaintenanceNote } from "../ui/maintenance-note";
import { Modal } from "../ui/modal";
import { useMid, usePhone, useSubscribe } from "../ui/hooks";
import { useBackCloses } from "../ui/back-closes";
import { askText, openMenu, type MenuItem } from "../ui/menu";
import type { ChatRoute } from "./route";
import { SavedView } from "./saved";
import { ChatSearch, RoomActivityView, RoomSearchView } from "./find";
import { MsgAvatar } from "./avatar";
import { WebPreviewsSwitch } from "./previews";
import { AboutButton, editDescription, editTopic, PinsButton, pinsItem, TopicLine } from "./pins-ui";
import { ThreadPanel } from "./thread-panel";
import { ThreadsView } from "./threads-view";
import { badge } from "./threads";
import { browseChannels, ChatDialogs, LeaveButton, leaveItem, MemberTools, newChannelDialog, newDmDialog } from "./members";
import { machineName, machineUp, roomLabel, roomSigil, RoomBody } from "./room";
import { ChiefRowMark, ChiefState, useChiefLive } from "./chief-live";
import { AgentsChip } from "./agents-chip";
import { CallBar, CallButton, CallLive, CallLiveMark, callOn } from "./call-bar";
import { newSection, openGroupMenu, openRoomMenu, RoomOptionsButton, RoomStarButton, starItem, toggleGroup } from "./sections";
import { inScope, ordered, place, placed, present, sortOf, STARRED, type ChatScope } from "./sidebar";
import { BookmarkIcon, ChevronIcon, CloseIcon, IconButton, MoreIcon, SearchIcon, ThreadIcon } from "../ui/icons";
import type { ChatSort } from "../proto";
import { fuzzy } from "../fuzzy";
import { usePlatformApi, type ChatNav, type PlatformApi, type PlatformTeam } from "../platform-api";
import { Count } from "../ui/state-chip";
import { Row } from "../kit/row";
import { AGENTS_GROUP, AgentsSection, agentOrder, movedByKey, useAgentRooms } from "./agents-section";
import { agentName } from "../agent-name";
import { inAgents, isAgentRoom, isAgentsRoom, isBoardChannel, isStaffRoom } from "./agent-rooms";
import { AgentAbout } from "./agent-about";
import { composerLine } from "./tags";
import { placeLayouts } from "../place-layout";
import { Kbd } from "../kit/kbd";
import { control } from "../controls";
import { useBinding } from "../keys";
import { Bar as HeadBar, BarTitle, BarWhere, type BarFold } from "../ui/bar";
import { attachSwipe } from "../ui/swipe";
import { sessionLabel } from "../chief-of-staff";

/** The room head's width under which each of its folds goes into ⋯, in the
 * order they go: Go to pane, Members, pins, star, bell. Measured: with a
 * name of about 110px, and Details, the room's ⋯ and the agents chip's
 * place in the row, Go to pane (84px) needs 480px, Members (63) 420, pins
 * (42) 350, the star (24) 300 and the bell 270. A longer name or a topic
 * takes room from these: the name shrinks to its ellipsis, and `Bar` folds
 * one more while the row still overflows. */
const ROOM_FOLD = [480, 420, 350, 300, 270];

function remembered<T>(key: string, fallback: T): T {
  try {
    const v = localStorage.getItem(key);
    return v === null ? fallback : (JSON.parse(v) as T);
  } catch {
    return fallback;
  }
}

function remember(key: string, v: unknown) {
  try {
    localStorage.setItem(key, JSON.stringify(v));
  } catch {
    // private window: it lasts for this page only
  }
}

const SIDE_MIN = 200;
const SIDE_MAX = 420;
let sideWidth = remembered("chat.side", 260);
let unreadOnly = remembered("chat.unreadOnly", false);
let detailsOpen = remembered<unknown>("chat.details", 0) === 1;

/** The teams this account is in, as the page knows them. */
function teams(api: PlatformApi): PlatformTeam[] {
  return api.teams().filter((t) => t.role !== null);
}

function teamName(api: PlatformApi, id: string | null): string {
  return (id && teams(api).find((t) => t.team === id)?.roster.name) || "a team";
}

/** The sidebar's groups, in order: per team its channels then its DMs,
 * then the threads by machine, then archives: the rooms `listedInChat`
 * says, which are what the Chat button counts. */
interface Group {
  key: string;
  title: string;
  /** What `+` makes here. */
  make?: { label: string; aria: string; run: () => void };
  /** The channel browser (#118). */
  browse?: () => void;
  rooms: ChatRoom[];
  none?: string;
  /** Where dropping a room here puts it: `starred`, a section's id, or
   * null for the built-in groups (where its kind puts it). */
  drop: string | null;
  /** A section of the person's own (#120): renamed and deleted. */
  custom?: boolean;
  /** How it sorts until the person chooses. */
  sort: ChatSort;
}

const byNewest = (a: ChatRoom, b: ChatRoom) => b.last - a.last || a.name.localeCompare(b.name);

/** The sidebar's groups (#120): Starred (while it has rooms, or a room is
 * being dragged), the person's own sections, then the built-in ones, minus
 * the rooms they placed. With a `scope`, only its rooms (UI audit #169): a
 * section of other projects' rooms only isn't shown. */
function groupsOf(store: ChatStore, api: PlatformApi, dragging: boolean, scope?: ChatScope): Group[] {
  const sb = store.sidebar;
  const out: Group[] = [];
  const label = (r: ChatRoom) => roomLabel(r, api);
  // The agents' rooms have no team: a project's page lists them by project, so they can be placed (Arugula #1753).
  const all = store.rooms.filter((r) => inScope(r, scope) || (!!scope?.project && inAgents(r, scope.project)));
  const starred = present(sb.starred, all);
  if (starred.length || dragging) {
    out.push({ key: STARRED, title: "★ Starred", rooms: ordered(starred, sortOf(sb, STARRED), label), none: "Drag a room here, or star it.", drop: STARRED, sort: "name" });
  }
  for (const x of sb.sections) {
    const rooms = present(x.rooms, all);
    if (scope && !rooms.length && present(x.rooms, store.rooms).length) continue;
    out.push({ key: x.id, title: x.name, rooms: ordered(rooms, sortOf(sb, x.id), label), none: "Drag rooms here, or move one from its ⋯ menu.", drop: x.id, custom: true, sort: "name" });
  }
  const taken = placed(sb);
  const free = (r: ChatRoom) => !taken.has(r.id);
  // A built-in group sorted as the person chose, else as it always was.
  const sorted = (key: string, rooms: ChatRoom[], fallback: ChatSort) => ordered(rooms.filter(free), sortOf(sb, key, fallback), label);
  const ts = teams(api);
  const known = new Set(ts.map((t) => t.team));
  // Rooms of a team this page hasn't loaded (yet): still listed.
  for (const r of store.rooms) if (r.team && !known.has(r.team)) known.add(r.team);
  // A project's page: its team's, or none for the reader's own.
  if (scope) for (const team of known) if (team !== scope.team) known.delete(team);
  const many = known.size > 1;
  for (const team of known) {
    const t = ts.find((x) => x.team === team);
    const name = t?.roster.name ?? teamName(api, team);
    const mayMake = t?.role === "owner" || t?.role === "editor";
    const channels = all.filter((r) => r.kind === "channel" && r.team === team);
    // A project's chief of staff is in its Agents section (Arugula #1522).
    const dms = all.filter((r) => r.kind === "dm" && r.team === team && !(scope?.project && isStaffRoom(r, scope.project)));
    out.push({
      key: `${team}/channels`,
      title: many ? `${name} · Channels` : "Channels",
      make: mayMake ? { label: "+", aria: many ? `New channel in ${name}` : "New channel", run: () => newChannelDialog(store, team, name, api) } : undefined,
      browse: t ? () => browseChannels(store, team, name, api) : undefined,
      rooms: sorted(`${team}/channels`, channels, "name"),
      none: mayMake ? "No channels joined. Browse them, or make one with +." : "No channels joined. Browse them.",
      drop: null,
      sort: "name",
    });
    out.push({
      key: `${team}/dms`,
      title: many ? `${name} · Direct messages` : "Direct messages",
      make: t ? { label: "+", aria: many ? `New direct message in ${name}` : "New direct message", run: () => newDmDialog(store, t, api) } : undefined,
      rooms: sorted(`${team}/dms`, dms, "recent"),
      drop: null,
      sort: "recent",
    });
  }
  const threads = all.filter((r) => r.kind === "pane" || r.kind === "session");
  const machines = new Map<string, ChatRoom[]>();
  for (const r of threads) {
    const m = r.machine ?? "";
    (machines.get(m) ?? machines.set(m, []).get(m)!).push(r);
  }
  for (const [m, rooms] of machines) {
    const name = machineName(api, m, rooms[0].machine_name ?? "a machine");
    const shown = sorted(`machine/${m}`, rooms, "recent");
    if (shown.length) out.push({ key: `machine/${m}`, title: `${name}${machineUp(api, m) ? "" : " (asleep)"}`, rooms: shown, drop: null, sort: "recent" });
  }
  const archives = sorted("archives", all.filter((r) => r.kind === "archive"), "recent");
  if (archives.length) out.push({ key: "archives", title: "Archives", rooms: archives, drop: null, sort: "recent" });
  return out;
}

/** Where this device last left chat, for this account and page (#965): a
 * room (and its thread), or on a phone the list. Kept per account, since
 * two accounts can share a browser. */
type Last = { room: string; thread?: number } | "list";

const lastKey = (store: ChatStore, scope?: ChatScope) => `chat.last.${store.me}.${scope ? (scope.team ?? "personal") : "all"}`;

function lastOf(store: ChatStore, scope?: ChatScope): Last | null {
  if (!store.me) return null;
  const v = remembered<unknown>(lastKey(store, scope), null);
  if (v === "list") return v;
  const x = v as { room?: unknown; thread?: unknown } | null;
  if (!x || typeof x.room !== "string") return null;
  return typeof x.thread === "number" ? { room: x.room, thread: x.thread } : { room: x.room };
}

/** The room `last` names, if the person still has it, listed and in scope. */
function keptRoom(store: ChatStore, last: Last | null, scope?: ChatScope): ChatRoom | null {
  if (!last || last === "list") return null;
  const r = store.room(last.room);
  return r && listedInChat(r) && inScope(r, scope) ? r : null;
}

/** The room shown: the route's, else (on a computer) the room last open,
 * else the newest unread, else the newest. Unread elsewhere doesn't move
 * the person (#965): the sidebar shows it. */
function pickRoom(store: ChatStore, route: ChatRoute, phone: boolean, scope?: ChatScope): ChatRoom | null {
  if (route.room) return store.room(route.room) ?? null;
  if (phone || route.view) return null;
  const kept = keptRoom(store, lastOf(store, scope), scope);
  if (kept) return kept;
  // Object threads (M196) aren't listed here: one opens from its object,
  // and its unread counts there (./unread).
  const live = store.rooms.filter((r) => r.kind !== "archive" && listedInChat(r) && inScope(r, scope));
  return live.filter((r) => r.unread).sort(byNewest)[0] ?? live.filter((r) => r.last).sort(byNewest)[0] ?? live[0] ?? null;
}

/** Keep where the person is (#965), and open chat where they were. A room
 * in the route is kept as the last one; on a phone, going back to the list
 * keeps "list". Chat opened from the app with no room in the route (the
 * rail's Chat) goes to the kept room, with the list beneath it on a phone
 * so Back climbs; a page load of the list is the list there, as the
 * address says. A computer shows the kept room without moving the address,
 * unless a thread was open. Only once per opening: the list reached later
 * is the list. */
function useLast(store: ChatStore, route: ChatRoute, phone: boolean, scope: ChatScope | undefined, picked: ChatRoom | null, off: boolean) {
  const { nav } = usePlatformApi();
  const before = useRef<ChatRoute | null>(null);
  const opened = useRef(false);
  const wrote = useRef("");
  // As the page is committed, not after it paints: a room left within a
  // frame is still the one kept.
  useLayoutEffect(() => {
    const prev = before.current;
    before.current = route;
    if (off || !store.me) return;
    const key = lastKey(store, scope);
    const keep = (v: Last) => {
      const text = JSON.stringify(v);
      if (wrote.current === key + text) return;
      wrote.current = key + text;
      remember(key, v);
    };
    if (route.view) {
      opened.current = true;
      return;
    }
    if (route.room) {
      opened.current = true;
      if (store.room(route.room)) keep(route.thread !== undefined ? { room: route.room, thread: route.thread } : { room: route.room });
      return;
    }
    if (phone && prev?.room) {
      opened.current = true;
      return keep("list");
    }
    if (!opened.current) {
      const last = lastOf(store, scope);
      // Rooms not loaded yet: ask again when they are.
      if (!store.rooms.length) return;
      opened.current = true;
      // Asked even where it isn't needed, so it's spent by this opening.
      const inApp = nav.openedInApp?.() ?? true;
      const kept = keptRoom(store, last, scope);
      if (kept && last !== "list" && last && ((phone && inApp) || (!phone && last.thread !== undefined))) return nav.resume?.(kept.id, last.thread);
    }
    if (picked) keep({ room: picked.id });
  });
}

/** How a host fits chat in its box (#123). The platform page fills the
 * window and has neither. */
export interface ChatFit {
  /** Draw the phone's one-pane-at-a-time layout though the window is wide: a
   * block is as narrow as its slot. */
  narrow?: boolean;
  /** One room, no sidebar: the room is the route's. */
  pinned?: boolean;
  /** The page has other views of chat (blocks): keys answer only while focus
   * is in this one. */
  scoped?: boolean;
}

/** `scope`: the one project's rooms a page lists (UI audit #169); none
 * for every room. */
export function RoomsView({ route, store, fit = {}, scope }: { route: ChatRoute; store: ChatStore; fit?: ChatFit; scope?: ChatScope }) {
  // A phone's window, not a narrow block's slot (which closes its pane by ×).
  const handset = usePhone();
  const phone = handset || !!fit.narrow;
  // The keys (and the switcher they open) are this view's while focus is in
  // it: a page with two chat blocks has two views.
  const root = useRef<HTMLDivElement>(null);
  const [switching, setSwitching] = useState(false);
  const api = usePlatformApi();
  const { nav, Bar } = api;
  useSubscribe((fn) => store.subscribe(fn));
  useSubscribe((fn) => api.subscribe(fn));
  const [, setTick] = useState(0);
  const redraw = () => setTick((t) => t + 1);
  // The room being dragged to a section (#120), on a computer.
  const [dragging, setDragging] = useState<string | null>(null);
  const [over, setOver] = useState<string | null>(null);
  const picked = pickRoom(store, route, phone, scope);
  useLast(store, route, phone, scope, picked, !!fit.pinned);
  const groups = groupsOf(store, api, dragging !== null, scope);
  // Mark all as read is this page's rooms'.
  const readAll = () => void store.readAll((r) => inScope(r, scope));
  const collapsed = new Set(store.sidebar.collapsed);
  // A room the route names that isn't (yet) in the list: loaded once, in
  // case it came since (a push for a room just made).
  const missing = route.room && !picked ? route.room : null;
  useEffect(() => {
    if (missing) void store.loadRooms().catch(() => {});
  }, [missing]);

  // #816: a phone's swipe moves between levels when the host has them (the
  // platform page's). The level swiped away is the card; the one beneath is
  // drawn only while a drag or its slide is on.
  const [under, setUnder] = useState<"list" | "room" | null>(null);
  const now = useRef(route);
  now.current = route;
  const swipes = phone && !fit.pinned && !!nav.up && !!nav.goTo;
  useEffect(() => {
    const el = root.current;
    if (!swipes || !el) return;
    return attachSwipe(el, {
      moved: () => el.querySelector<HTMLElement>(".chat-level"),
      has: (dir) => (dir < 0 ? nav.up?.() : nav.down?.()) != null,
      commit: (dir) => {
        const to = dir < 0 ? nav.up?.() : nav.down?.();
        if (to != null) nav.goTo?.(to);
      },
      claim: (dir) => {
        const at = now.current;
        setUnder(dir > 0 || at.view ? null : at.thread !== undefined ? "room" : at.room ? "list" : null);
      },
      settle: () => setUnder(null),
    });
  }, [swipes, nav]);

  useEffect(() => {
    document.documentElement.style.setProperty("--chat-side", `${sideWidth}px`);
  });
  useEffect(() => () => document.documentElement.style.removeProperty("--chat-side"), []);

  const agents = useAgentRooms(store, scope?.project);
  const order = [...groups.flatMap((g) => (collapsed.has(g.key) ? [] : g.rooms)), ...(collapsed.has(AGENTS_GROUP) ? [] : agentOrder(agents))];
  useRoomKeys(fit.pinned ? [] : order, picked?.id ?? null, readAll, nav, () => setSwitching(true), fit.scoped && !fit.pinned ? root : null);
  const savedTodo = store.savedTodo(scope);
  const threads = store.threadsBadge(scope);
  const mentions = store.rooms.reduce((n, r) => n + (r.mentions ? 1 : 0), 0);

  const toggle = (key: string) => toggleGroup(store, key, api.toast);
  const drop = (g: Group, e: DragEvent) => {
    e.preventDefault();
    const id = e.dataTransfer?.getData("text/x-arugula-room") || dragging;
    setDragging(null);
    setOver(null);
    if (id) void store.editSidebar((s) => place(s, id, g.drop)).catch((err: Error) => api.toast(`Couldn't keep that: ${err.message}`));
  };

  const row = (r: ChatRoom) => {
    const n = counted(r);
    // A link to the room (UI audit #185), so a middle click and "Copy
    // link" work; a plain click stays on the page.
    return (
      <Row
        key={r.id}
        kind={r.id === picked?.id ? "selected" : "plain"}
        bold={bold(r)}
        href={nav.roomHref(r.id)}
        data-chat-room={r.id}
        data-room-kind={r.kind}
        data-read={read(r) ? "" : undefined}
        data-dragging={dragging === r.id ? "" : undefined}
        lead={
          r.kind === "dm" && r.with && r.others.length < 2 ? (
            <span class="chat-sigil chat-dm-pic">
              <MsgAvatar who={r.with.account} name={r.with.name} account={r.with.account} dot />
            </span>
          ) : (
            <span class="chat-sigil">{r.staff ? <span class="k-chief">✦</span> : roomSigil(r)}</span>
          )
        }
        title={scope?.project && isStaffRoom(r, scope.project) ? `${agentName({ role: "chief" })} · ${scope.name}` : roomLabel(r, api)}
        meta={[
          r.with?.dnd && (
            <span class="chat-dnd" title={`${r.with.name} has paused notifications`} aria-label="Paused notifications" data-dnd>
              🌙
            </span>
          ),
          r.staff && <ChiefRowMark project={r.project} />,
          // A call on now (Arugula #2216), for its readers not on it too.
          callOn(r.call) > 0 && <CallLiveMark now={r.call} />,
          n > 0 && <Count for={r.mentions ? "mention" : "you"}>{r.mentions ? `@${n}` : n}</Count>,
        ].filter(Boolean)}
        line={{
          title: r.kind === "channel" ? `#${r.name} in ${teamName(api, r.team)}${r.topic ? `\n${r.topic}` : ""}` : r.kind === "dm" ? r.staff ? `You and your agents${r.lead ? `: ${sessionLabel(r.lead.session, api.projectName)} on ${r.lead.machine_name || "a machine"} leads it` : ""}` : r.others.length > 1 ? `You and ${r.others.map((p) => p.name).join(", ")}` : `You and ${r.with?.name ?? "them"}` : `${r.name} on ${machineName(api, r.machine, r.machine_name ?? "")}`,
          draggable: !phone,
          onDragStart: (e: DragEvent) => {
            e.dataTransfer?.setData("text/x-arugula-room", r.id);
            if (e.dataTransfer) e.dataTransfer.effectAllowed = "move";
            // After the browser has taken its drag image: drawing the drop
            // targets first would cancel the drag on some of them.
            setTimeout(() => setDragging(r.id));
          },
          onDragEnd: () => {
            setDragging(null);
            setOver(null);
          },
          onContextMenu: (e: MouseEvent) => openRoomMenu(e, store, r, api.toast, [r.staff ? null : leaveItem(store, r, api)].filter((x) => x !== null)),
        }}
        onClick={(e) => {
          if (e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
          e.preventDefault();
          nav.openRoom(r.id);
        }}
      />
    );
  };

  const list = (
    <nav class="chat-list" aria-label="Rooms">
      <div class="chat-top">
        <Row
          kind={route.view === "activity" ? "selected" : "plain"}
          bold={mentions > 0}
          data-read={mentions > 0 ? undefined : ""}
          data-chat-activity
          lead={<span class="chat-sigil">@</span>}
          title="Activity"
          meta={mentions > 0 ? [<Count for="mention">{mentions}</Count>] : undefined}
          onClick={() => nav.openChatView("activity")}
        />
        <Row
          kind={route.view === "saved" ? "selected" : "plain"}
          data-chat-saved
          data-read={savedTodo > 0 ? undefined : ""}
          lead={
            // A bookmark: ★ is Starred's (UI audit #169).
            <span class="chat-sigil">
              <BookmarkIcon size="xs" />
            </span>
          }
          title="Saved"
          meta={savedTodo > 0 ? [<Count>{savedTodo}</Count>] : undefined}
          onClick={() => nav.openChatView("saved")}
        />
        <Row
          kind={route.view === "threads" ? "selected" : "plain"}
          bold={threads.n > 0}
          data-read={threads.n > 0 ? undefined : ""}
          data-chat-threads
          lead={
            <span class="chat-sigil">
              <ThreadIcon size="sm" />
            </span>
          }
          title="Threads"
          meta={threads.n > 0 ? [<Count for={threads.mentions ? "mention" : "you"}>{badge(threads.n, threads.mentions)}</Count>] : undefined}
          onClick={() => nav.openChatView("threads")}
        />
      </div>
      {groups.length === 0 && (
        <p class="chat-none" data-chat-no-team>
          {scope && scope.team === null
            ? "Your machines' threads show here: a pane's or a session's. A team's channels and messages are in the team's project."
            : "Chat is a team's: its channels and messages. Make a team or join one, and a pane's thread shows here too."}
          {/* In no team at all: where to make one, here where people talk (Arugula #2335). */}
          {api.newTeam && api.teams().length === 0 && (
            <>
              {" "}
              <button type="button" class="link" data-chat-new-team onClick={() => api.newTeam!()}>
                New team…
              </button>
            </>
          )}
        </p>
      )}
      {groups.map((g) => {
        const shut = collapsed.has(g.key);
        const shown = unreadOnly ? g.rooms.filter((r) => r.unread || r.id === picked?.id) : g.rooms;
        const unread = g.rooms.reduce((n, r) => n + r.unread, 0);
        return (
          <section
            key={g.key}
            data-chat-group={g.key}
            class={dragging && over === g.key ? "chat-drop" : undefined}
            onDragOver={(e) => {
              if (!dragging) return;
              e.preventDefault();
              if (over !== g.key) setOver(g.key);
            }}
            onDrop={(e) => drop(g, e)}
          >
            <h2 class="chat-section chat-channels-head">
              <button aria-expanded={!shut} onClick={() => toggle(g.key)} title={shut ? "Show them" : "Hide them"}>
                <span class="chat-caret" aria-hidden="true">
                  <ChevronIcon open={!shut} />
                </span>
                {g.title}
                {shut && unread > 0 && <Count for="you" class="count-after">{unread}</Count>}
              </button>
              {g.browse && (
                <button class="chat-new" title="Browse channels" aria-label="Browse channels" data-room-browse={g.key} onClick={g.browse}>
                  <SearchIcon size="xs" />
                </button>
              )}
              <IconButton
                label={`Options for ${g.title}`}
                title={`Sort${g.custom ? ", rename" : ""}`}
                class="chat-new chat-group-menu"
                data-group-menu={g.key}
                onClick={(e) => {
                  const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
                  openGroupMenu({ clientX: r.left, clientY: r.bottom + 4, preventDefault: () => e.preventDefault() }, store, { key: g.key, custom: !!g.custom, title: g.title, fallback: g.sort }, api.toast);
                }}
              >
                <MoreIcon size="sm" />
              </IconButton>
              {g.make && (
                <button class="chat-new" title={g.make.aria} aria-label={g.make.aria} data-room-new={g.key} onClick={g.make.run}>
                  {g.make.label}
                </button>
              )}
            </h2>
            {!shut && g.rooms.length === 0 && g.none && <p class="chat-none">{g.none}</p>}
            {!shut && g.rooms.length > 0 && shown.length === 0 && <p class="chat-none">Nothing unread.</p>}
            {!shut && shown.map(row)}
          </section>
        );
      })}
      {agents && scope && <AgentsSection store={store} rooms={agents} picked={picked?.id} projectName={scope.name} />}
      <ChatDialogs />
    </nav>
  );

  const view = route.view ? (
    route.view === "activity" ? (
      <RoomActivityView store={store} phone={phone} scope={scope} />
    ) : route.view === "saved" ? (
      <SavedView phone={phone} scope={scope} />
    ) : route.view === "threads" ? (
      <ThreadsView store={store} phone={phone} scope={scope} />
    ) : (
      <RoomSearchView store={store} q={route.q ?? ""} phone={phone} scope={scope} all={route.all} />
    )
  ) : picked ? (
    <RoomView key={picked.id} store={store} room={picked} phone={phone} focus={route.msg} thread={route.thread} />
  ) : missing ? (
    <RoomMissing />
  ) : null;

  const workspaceMenu = (e: MouseEvent) => {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const items: MenuItem[] = [
      { label: "Mark all as read", run: readAll },
      { label: "New section…", run: () => void newSection(store, api.toast) },
      "separator",
      { label: "Show every room", checked: !unreadOnly, run: () => ((unreadOnly = false), remember("chat.unreadOnly", false), redraw()) },
      { label: "Show unread only", checked: unreadOnly, run: () => ((unreadOnly = true), remember("chat.unreadOnly", true), redraw()) },
    ];
    openMenu({ clientX: r.left, clientY: r.bottom + 4, preventDefault: () => e.preventDefault() }, items);
  };

  if (fit.pinned) {
    return (
      <div class={phone ? "chat phone pinned" : "chat pinned"} ref={root} data-chat data-chat-control data-chat-pinned={route.room}>
        <MaintenanceNote />
        {picked ? (
          <div class="chat-body">
            <RoomView key={picked.id} store={store} room={picked} phone={phone} focus={route.msg} pinned thread={route.thread} />
          </div>
        ) : (
          <RoomMissing pinned />
        )}
      </div>
    );
  }

  if (phone) {
    const head = () => (
      <>
        {/* Whose rooms: a phone has no bar to say (UI audit #169). */}
        <HeadBar
          class="chat-head"
          title={<BarTitle class="chat-title">{scope?.name ?? "Chat"}</BarTitle>}
          actions={
            <>
              <button class="chat-search-open bar-btn sq" title="Search chat" aria-label="Search chat" data-chat-search-open onClick={() => nav.openChatView("search")}>
                <SearchIcon size="md" />
              </button>
              <IconButton label="Chat options" title="Mark all as read, sections, unread only" class="chat-search-open bar-btn sq" data-chat-options onClick={workspaceMenu}>
                <MoreIcon size="sm" />
              </IconButton>
              {/* A phone's rooms are a place of its own, its tabs below (#1550 audit, C5). */}
              {!handset && (
                <IconButton label="Close chat" title="Close" class="thread-close" onClick={nav.closeChat}>
                  <CloseIcon size="sm" />
                </IconButton>
              )}
            </>
          }
        />
        {list}
      </>
    );
    const card = (
      <>
        <MaintenanceNote />
        {view ?? head()}
      </>
    );
    if (!swipes) {
      return (
        <div class="chat phone" ref={root} data-chat data-chat-control>
          {card}
        </div>
      );
    }
    return (
      <div class="chat phone" ref={root} data-chat data-chat-control>
        {under && (
          <div class="chat-beneath" aria-hidden="true" inert data-chat-beneath={under}>
            {under === "list" ? head() : picked && <RoomView key={picked.id} store={store} room={picked} phone={phone} />}
          </div>
        )}
        <div class="chat-level">{card}</div>
      </div>
    );
  }

  const resize = (e: PointerEvent) => {
    e.preventDefault();
    const x0 = e.clientX;
    const w0 = sideWidth;
    const move = (m: PointerEvent) => {
      sideWidth = Math.max(SIDE_MIN, Math.min(SIDE_MAX, w0 + m.clientX - x0));
      redraw();
    };
    const up = () => {
      removeEventListener("pointermove", move);
      removeEventListener("pointerup", up);
      remember("chat.side", sideWidth);
    };
    addEventListener("pointermove", move);
    addEventListener("pointerup", up);
  };

  // No head of its own (Lift 6c, #1485): the bar says whose rooms these
  // are, and ⋯ (the view's menu) sits beside search there.
  return (
    <div class="chat" ref={root} data-chat data-chat-control>
      <Bar>
        <ChatSearch route={route} scope={scope} slash={!phone && !fit.scoped} />
        <IconButton label="Chat options" title="Mark all as read, sections, unread only" class="chat-workspace bar-btn sq" aria-haspopup="menu" data-chat-workspace onClick={workspaceMenu}>
          <MoreIcon size="sm" />
        </IconButton>
      </Bar>
      <MaintenanceNote />
      <RoomSwitcher rooms={order} open={switching} close={() => setSwitching(false)} />
      <div class="chat-body">
        <aside class="chat-side" aria-label="Rooms" onContextMenu={(e) => e.target === e.currentTarget && workspaceMenu(e)}>
          {list}
          <div class="list-handle chat-resize" role="separator" aria-orientation="vertical" title="Drag to resize" onPointerDown={resize} />
        </aside>
        {view ?? (
          <div class="chat-thread">
            {scope && scope.team === null ? (
              <EmptyState title="No rooms yet." why="A pane's or a session's room shows here once someone writes in it." />
            ) : (
              <EmptyState title="No rooms yet." why="Make a channel, or write to someone in your team." />
            )}
          </div>
        )}
      </div>
    </div>
  );
}

/** A room the address names that the reader can't read (UI audit #169),
 * with the way back to the rooms; a block pinned to it has no list to go
 * back to. */
function RoomMissing({ pinned }: { pinned?: boolean }) {
  const { nav } = usePlatformApi();
  return (
    <div class="chat-thread" data-room-missing>
      <EmptyState
        title="That room isn't one you can read."
        why="It may be gone."
        action={
          !pinned && (
            <button class="secondary" data-room-missing-back onClick={() => nav.openChat()}>
              Back to your rooms
            </button>
          )
        }
      />
    </div>
  );
}

/** What the header's second line says. */
function topicOf(r: ChatRoom, api: PlatformApi): string {
  switch (r.kind) {
    case "channel":
      return [r.private ? "private" : "", r.topic, r.archived ? "archived" : ""].filter(Boolean).join(" · ");
    case "dm":
      return `${r.others.length > 1 ? "Group message" : "Direct message"} · ${teamName(api, r.team)}`;
    case "pane":
    case "session": {
      const name = machineName(api, r.machine, r.machine_name ?? "a machine");
      return `${r.kind === "pane" ? "A pane's thread" : "A session's thread"} · ${name}${machineUp(api, r.machine) ? "" : " is asleep"}`;
    }
    case "object":
      if (isAgentsRoom(r)) return "work across boards: deploys, merge order, holds";
      if (isBoardChannel(r)) return "its lead, its workers and its people";
      return "A thread on an object · its project's members read it";
    default:
      return "Archive";
  }
}

function RoomView({
  store,
  room,
  phone,
  focus,
  pinned,
  thread,
}: {
  store: ChatStore;
  room: ChatRoom;
  phone: boolean;
  focus?: number;
  pinned?: boolean;
  thread?: number;
}) {
  const [details, setDetails] = useState(detailsOpen && !phone);
  // At mid widths (Arugula #1618) a thread, Details or About takes the
  // room's column, not one beside it: ⓘ swaps the room for Details (or an
  // agents' room's About) until × or ⓘ again. Not kept, as Details is.
  const mid = useMid() && !phone && !pinned;
  // A phone's window, not a narrow block's slot.
  const handset = usePhone();
  const [swapped, setSwapped] = useState(false);
  // Back puts the room back, as × does (Arugula #1609); a thread here is the route's, which Back pops already.
  useBackCloses(mid && swapped, () => setSwapped(false));
  // Opened by j or k: its box to write in leaves the keys where they are.
  const [still] = useState(movedByKey);
  const api = usePlatformApi();
  const { nav, toast } = api;
  // The staff room's head says how its chief of staff stands (Arugula #1880).
  const chief = useChiefLive(room.staff ? room.project : null);
  // A board's channel opens as a pane on its board (Arugula #1522): `o`.
  const asPane = useRef<HTMLAnchorElement>(null);
  const paneHref = !phone && !pinned && isBoardChannel(room) && room.project && room.target ? api.nav.boardHref?.(room.project, room.target) : undefined;
  useBinding(paneHref ? { ...control("chat.as-pane"), run: () => asPane.current?.click() } : null, [paneHref]);
  // The bell's moon follows a snooze, here or in Settings.
  useSubscribe(subscribeNotify);
  useEffect(() => void loadNotify(), []);
  const people = store.people(room.id);
  const label = roomLabel(room, api);
  const name = room.kind === "channel" || isAgentRoom(room) ? `#${room.name}` : label;
  const toggleDetails = () => {
    detailsOpen = !details;
    remember("chat.details", detailsOpen ? 1 : 0);
    setDetails(detailsOpen);
  };
  const info = mid ? { on: swapped, toggle: () => setSwapped(!swapped) } : { on: details, toggle: toggleDetails };
  const reachable = (room.kind === "pane" || room.kind === "session") && !!room.machine && !!api.machine(room.machine);
  // Leaving is the room menu's, and Details' (UI audit #169).
  const leave = leaveItem(store, room, api);
  const go = () => {
    if (!room.machine || room.target === null) return;
    if (room.kind === "pane") return api.goToPane(room.machine, room.target, null);
    api.goToSession(room.machine);
  };
  // A thread open beside the room (#106): the whole screen on a phone. The
  // room's own `&msg=` is the room's unless it's a reply in that thread.
  const closeThread = () => nav.openRoom(room.id);
  // What the head folds into ⋯, as menu rows; the menus they open hang
  // from that ⋯.
  const moreButton = () => {
    const q = (sel: string) => document.querySelector<HTMLElement>(`[data-room-view="${room.id}"] ${sel}`);
    return q("[data-hbar-more]") ?? q("[data-room-move]");
  };
  const pins = pinsItem(room, nav, toast, moreButton);
  if (thread !== undefined && phone) {
    return (
      <div class="chat-main">
        <ThreadPanel key={thread} store={store} room={room} parent={thread} phone focus={focus} close={closeThread} />
      </div>
    );
  }
  // What the head may fold into its ⋯. A phone's head has one ⋯, the
  // room's own, and these are its rows (the #1550 audit, C3), but Star,
  // which that menu has.
  const oneMore = handset && !pinned;
  const fold: BarFold[] = [
    ...(reachable
      ? [
          {
            key: "go",
            node: (
              <button class="chat-go" data-chat-go onClick={go}>
                {room.kind === "pane" ? "Go to pane" : "Go to session"}
              </button>
            ),
            item: { label: room.kind === "pane" ? "Go to pane" : "Go to session", run: go },
          },
        ]
      : []),
    ...(!phone && people.length > 0
      ? [
          {
            key: "members",
            node: (
              <button class="chat-members" title={people.map((p) => p.name).join(", ")} onClick={() => !info.on && info.toggle()}>
                {people.slice(0, 3).map((p) => (
                  <MsgAvatar key={p.account} who={p.account} name={p.name} account={p.account} dot />
                ))}
                <span>{people.length}</span>
              </button>
            ),
            item: { label: `Members (${people.length})`, run: () => !info.on && info.toggle() },
          },
        ]
      : []),
    ...(pins ? [{ key: "pins", node: <PinsButton room={room} toast={toast} />, item: pins }] : []),
    { key: "star", node: <RoomStarButton store={store} room={room} toast={toast} />, item: starItem(store, room, toast) },
    {
      key: "bell",
      node: (
        <button
          class={`chat-info bar-btn sq chat-bell${room.level === "all" ? "" : " on"}${bellFor(room).quiet ? " quiet" : ""}`}
          title={bellFor(room).title}
          aria-label={bellFor(room).title}
          aria-haspopup="menu"
          data-room-bell
          data-room-level={room.level}
          onClick={(e) => openBell(e, room, (l) => store.setLevel(room.id, l), toast)}
        >
          {bellFor(room).glyph}
        </button>
      ),
      item: { label: bellFor(room).title, run: () => {
          const at = moreButton();
          if (at) openBell({ currentTarget: at, preventDefault() {} }, room, (l) => store.setLevel(room.id, l), toast);
        },
      },
    },
  ];
  // #agents and a board's channel (Arugula #1522): a thread opens in the
  // room's own column, "‹ #room" and Esc go back, and the room's About is
  // always beside it. At mid widths every room's thread does.
  const inPlace = (isAgentRoom(room) || mid) && !pinned && !phone;
  return (
    <div class="chat-main">
      {inPlace && thread !== undefined ? (
        <ThreadPanel key={thread} store={store} room={room} parent={thread} phone={false} focus={focus} close={closeThread} inPlace />
      ) : mid && swapped ? (
        isAgentRoom(room) ? <AgentAbout store={store} room={room} close={info.toggle} /> : <RoomDetails store={store} room={room} close={info.toggle} inPlace />
      ) : (
      <section class="chat-thread" aria-label={name} data-room-view={room.id}>
        <HeadBar
          class="chat-head"
          lead={
            phone && !pinned ? (
              <IconButton label="Every room" class="chat-back" onClick={() => nav.openChat()}>
                    <ChevronIcon dir="left" size="md" />
                  </IconButton>
            ) : undefined
          }
          title={
            <BarTitle class="chat-title">
              <span class="chat-title-sigil">{room.staff ? <span class="k-chief">✦</span> : roomSigil(room)}</span>
              {label}
            </BarTitle>
          }
          where={
            <BarWhere class="chat-topic-line">
              <TopicLine room={room} fallback={topicOf(room, api)} toast={toast} />
            </BarWhere>
          }
          data-chief-live={chief}
          status={<ChiefState live={chief} />}
          foldBelow={ROOM_FOLD}
          fold={oneMore ? [] : fold}
          actions={
            <>
              {/* On a computer the room's About is in Details (UI audit #169):
                  one ⓘ, not two. A phone has no Details. */}
              {phone && <AboutButton room={room} toast={toast} />}
              {paneHref && (
                <a
                  ref={asPane}
                  class="chat-go"
                  href={paneHref}
                  title="Open as a pane, on its board (o)"
                  data-room-open-pane
                  onClick={(e) => {
                    if (e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
                    e.preventDefault();
                    // On its board's layout first, so the board opens with it.
                    void placeLayouts
                      .change(`board:${room.target}`, { op: "show", pane: { kind: "room", ref: room.id, title: `#${room.name}`, machine: null, state: null }, intent: "beside", tab: null, in_place_of: null })
                      .catch((x: Error) => toast(`Couldn't open it as a pane: ${x.message}`))
                      .finally(() => nav.openBoard?.(room.project!, room.target!));
                  }}
                >
                  Open as a pane <Kbd keys="o" />
                </a>
              )}
              {/* A call is on a thread (aru-146): control says where the reader may start or join one. */}
              {room.call && <CallButton room={room.id} now={room.call} />}
              <AgentsChip room={room.id} />
              <RoomOptionsButton store={store} room={room} toast={toast} more={[...(oneMore ? fold.filter((f) => f.key !== "star").map((f) => f.item) : []), ...(leave ? [leave] : [])]} />
              {/* On a phone ‹ goes back; × was a second way (C3). */}
              {phone && !pinned && !handset && (
                <IconButton label="Close chat" title="Close" class="thread-close" onClick={nav.closeChat}>
                  <CloseIcon size="sm" />
                </IconButton>
              )}
              {!phone && (mid || !isAgentRoom(room)) && (
                <button class={info.on ? "chat-info bar-btn sq on" : "chat-info bar-btn sq"} title={info.on ? "Hide details" : "Details: who's in it"} aria-pressed={info.on} data-chat-details onClick={info.toggle}>
                  ⓘ
                </button>
              )}
            </>
          }
        />
        <CallBar room={room.id} />
        <CallLive room={room.id} now={room.call} keyed={!phone} />
        <RoomBody room={room} phone={phone} focus={thread === undefined ? focus : undefined} name={name} chip target={isAgentRoom(room) ? composerLine(isAgentsRoom(room) ? "agents" : "board", false) : ""} still={still} />
      </section>
      )}
      {mid ? null : inPlace ? (
        <AgentAbout store={store} room={room} />
      ) : thread !== undefined ? (
        <ThreadPanel key={thread} store={store} room={room} parent={thread} phone={false} focus={focus} close={closeThread} resizable />
      ) : (
        details && <RoomDetails store={store} room={room} close={toggleDetails} />
      )}
    </div>
  );
}

/** The right-hand panel: who reads the room; a team owner's channel tools.
 * `inPlace`: in the room's own column, at mid widths. */
function RoomDetails({ store, room, close, inPlace }: { store: ChatStore; room: ChatRoom; close: () => void; inPlace?: boolean }) {
  const api = usePlatformApi();
  const toast = api.toast;
  const people = store.people(room.id);
  const owner = room.kind === "channel" && teams(api).find((t) => t.team === room.team)?.role === "owner";
  return (
    <aside class={inPlace ? "chat-thread" : "chat-details"} aria-label="Details" data-chat-details-panel>
      <HeadBar
        class="chat-head"
        title={<BarTitle>Details</BarTitle>}
        actions={
          <IconButton label="Close" class="thread-close" onClick={close}>
            <CloseIcon size="sm" />
          </IconButton>
        }
      />
      <div class="chat-details-body">
        {(room.kind === "pane" || room.kind === "session") && (
          <p class="chat-none">
            {machineUp(api, room.machine)
              ? `On ${machineName(api, room.machine, room.machine_name ?? "")}. Who reads this thread is whom the machine says may read its ${room.kind}.`
              : `${machineName(api, room.machine, room.machine_name ?? "Its machine")} is asleep. Its thread is still here.`}
          </p>
        )}
        {room.kind === "channel" && (room.topic || room.description || room.topic_writable) && (
          <div class="chat-about" data-chat-about-panel>
            <h3>About</h3>
            <p class={room.topic ? "" : "dim"}>{room.topic || "No topic yet."}</p>
            {room.description && <p class="chat-pop-text">{room.description}</p>}
            {room.topic_writable && (
              <div class="thread-offer-buttons">
                <button onClick={() => void editTopic(store, room, toast)}>{room.topic ? "Change topic" : "Set topic"}</button>
                <button onClick={() => void editDescription(store, room, toast)}>{room.description ? "Change description" : "Add description"}</button>
              </div>
            )}
          </div>
        )}
        <h3>People</h3>
        {people.length === 0 && <p class="chat-none">Just you, so far.</p>}
        <MemberTools store={store} room={room} people={people} />
        {room.team && teams(api).find((t) => t.team === room.team)?.role === "owner" && <WebPreviewsSwitch team={room.team} toast={toast} />}
        {owner && (
          <div class="thread-offer-buttons">
            <button
              onClick={async () => {
                const v = await askText(`Rename #${room.name}`, room.name, "one word");
                if (v?.trim() && v.trim() !== room.name) store.rename(room.id, v.trim()).catch((e: Error) => toast(e.message));
              }}
            >
              Rename
            </button>
            <button onClick={() => store.archive(room.id, !room.archived).catch((e: Error) => toast(e.message))}>{room.archived ? "Unarchive" : "Archive"}</button>
          </div>
        )}
        <LeaveButton store={store} room={room} />
      </div>
    </aside>
  );
}

// ---- the switcher (Ctrl/Cmd+K) and keys

function RoomSwitcher({ rooms, open, close }: { rooms: ChatRoom[]; open: boolean; close: () => void }) {
  const api = usePlatformApi();
  const [q, setQ] = useState("");
  const [pick, setPick] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => {
    setQ("");
    setPick(0);
    if (open) input.current?.focus();
  }, [open]);
  if (!open) return null;
  const list = rooms
    .map((r) => ({ r, score: fuzzy(q, `${roomLabel(r, api)} ${r.machine_name ?? ""}`) }))
    .filter((x): x is { r: ChatRoom; score: number } => x.score !== null)
    .sort((a, b) => b.score - a.score || b.r.unread - a.r.unread || b.r.last - a.r.last)
    .map((x) => x.r)
    .slice(0, 12);
  const go = (r: ChatRoom | undefined) => {
    close();
    if (r) api.nav.openRoom(r.id);
  };
  return (
    <Modal bare close={close} label="Jump to a room" class="picker palette chat-switcher" root={{ "data-chat-switcher": "" }}>
      <input
        ref={input}
        placeholder="Jump to…"
        value={q}
        onInput={(e) => {
          setQ((e.target as HTMLInputElement).value);
          setPick(0);
        }}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown" || e.key === "ArrowUp") {
            e.preventDefault();
            if (list.length) setPick((p) => (p + (e.key === "ArrowDown" ? 1 : list.length - 1)) % list.length);
          } else if (e.key === "Enter") {
            e.preventDefault();
            go(list[pick]);
          }
        }}
      />
      <ul role="listbox">
        {list.map((r, i) => (
          <li
            key={r.id}
            role="option"
            aria-selected={i === pick}
            class={i === pick ? "picked" : ""}
            data-bold={bold(r) ? "" : undefined}
            data-read={read(r) ? "" : undefined}
            onMouseDown={(e) => {
              e.preventDefault();
              go(r);
            }}
          >
            <span class="chat-sigil">{r.staff ? <span class="k-chief">✦</span> : roomSigil(r)}</span>
            <span class="chat-label">{roomLabel(r, api)}</span>
            {r.kind === "channel" && r.topic && <span class="chat-switcher-host">{r.topic}</span>}
            {r.machine_name && <span class="chat-switcher-host">{machineName(api, r.machine, r.machine_name)}</span>}
            {counted(r) > 0 && <Count for={r.mentions ? "mention" : "you"} class="count-after">{r.mentions ? `@${counted(r)}` : counted(r)}</Count>}
          </li>
        ))}
        {list.length === 0 && <li class="chat-none">No room matches.</li>}
      </ul>
    </Modal>
  );
}

/** Ctrl/Cmd+K: the switcher (in the key table). Alt+↑/↓: the room above or
 * below; with Shift, the next unread one. Shift+Esc: everything read. */
function useRoomKeys(rooms: ChatRoom[], picked: string | null, markAll: () => void, nav: ChatNav, openSwitcher: () => void, within: { current: HTMLElement | null } | null) {
  const latest = useRef({ rooms, picked, markAll, nav });
  latest.current = { rooms, picked, markAll, nav };
  const free = () => !document.querySelector(".menu, .prompt") && (!within || !!within.current?.contains(document.activeElement));
  // In the key table, so Go to…'s ⌘K doesn't run too (#1535): on Chat the
  // switcher has it (#1534). A block answers only while focus is in it.
  useBinding({ ...control("chat.rooms"), when: free, run: openSwitcher }, []);
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (!free()) return;
      const { rooms, picked, markAll, nav } = latest.current;
      if (e.key === "Escape" && e.shiftKey) {
        e.preventDefault();
        markAll();
        return;
      }
      if (!e.altKey || (e.key !== "ArrowUp" && e.key !== "ArrowDown") || !rooms.length) return;
      e.preventDefault();
      const n = rooms.length;
      const at = rooms.findIndex((r) => r.id === picked);
      const down = e.key === "ArrowDown";
      for (let i = 1; i <= n; i++) {
        const idx = at < 0 ? (down ? i - 1 : n - i) : (((at + (down ? i : -i)) % n) + n) % n;
        const r = rooms[idx];
        if (idx === at) return;
        if (!e.shiftKey || counted(r)) return nav.openRoom(r.id);
      }
    };
    addEventListener("keydown", key, true);
    return () => removeEventListener("keydown", key, true);
  }, []);
}

/** The chat page's store, re-rendering on its changes. */
export function useChat(): ChatStore | null {
  useSubscribe((fn) => chat.subscribe(fn));
  return chat.on === true ? chat : null;
}
