// Chat held by control (M123, on M122's API): the rooms this person sees
// (a team's channels and DMs, the threads on panes and sessions), the
// messages the page has fetched, and one live stream (SSE) that says what
// changed. Only on control's page, and only while control's `chat` flag is
// on for the account; the page asks `GET /api/chat`, which says 403
// `chat_off` otherwise. While it's off there is no chat: no machine keeps
// threads of its own (M125), and the Chat page says chat is control's.
// A control that says `chat_off` in a 200 instead lists the rooms that need
// no team's chat, the person's own home (Arugula #1935), and streams them.
//
// No machine has to be up for any of it: a pane's quote is copied into
// the message, and its chip says whether it opens for this reader.

import type {
  ChatChannel,
  ChatChannels,
  ChatFound,
  ChatLive,
  ChatMessage,
  ChatMessages,
  ChatOpenAgent,
  ChatPaneRef,
  ChatPerson,
  ChatPin,
  ChatPins,
  ChatPostTarget,
  ChatPosted,
  ChatRoom,
  ChatRoomAgent,
  ChatRoomDetail,
  ChatRooms,
  ChatSidebar,
  ChatSaved,
  ChatSavedItem,
  ChatTargetKind,
  ChatToGithub,
  NotifyLevel,
  ThreadsUnread,
} from "./proto";
import { platformFetch, refusalOf } from "./maintenance";
import { reacted } from "./chat/reactions";
import { chatUnread, listedInChat } from "./chat/unread";
import { presence } from "./chat/presence";
import { savedIn, threadsIn } from "./chat/badges";
import { emptySidebar, type ChatScope } from "./chat/sidebar";
import { sessionPins } from "./session-pins-store";
import { ThreadState } from "./chat/thread-state";
import type { ChatTag, TaggedPost } from "./chat/tags";
import { burstOf, typingBody, Warming } from "./chat/warm";
import { gapOf, plan, type Ran } from "./chat/catch-up";

/** A refusal from control's chat API: its status, and `reason`
 * (`chat_off`, or `maintenance` for a window that outlasted the wait,
 * M141) when it gave one. */
export class ChatError extends Error {
  constructor(
    readonly status: number,
    message: string,
    readonly reason?: string,
  ) {
    super(message);
  }
}

export async function call<T>(method: string, path: string, body?: unknown): Promise<T> {
  const res = await platformFetch(path, {
    method,
    headers: body === undefined ? {} : { "Content-Type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
    credentials: "same-origin",
  });
  const j = (await res.json().catch(() => ({}))) as T & { error?: string; reason?: string };
  if (!res.ok) throw new ChatError(res.status, refusalOf(res.status, j, `HTTP ${res.status}`), j.reason);
  return j;
}

const enc = encodeURIComponent;

/** How long a typing ping shows, and the gap between a page's pings:
 * control's `TYPING_MS` and `TYPING_PING_MS` (#111). */
const TYPING_MS = 6_000;
const TYPING_PING_MS = 3_000;

/** A room's messages as far as the page has them, oldest first, and
 * whether older ones are left to fetch. */
export interface Loaded {
  list: ChatMessage[];
  older: boolean;
}

/** A pane quoted from a page: the machine (control's id for it), the pane
 * and the lines chosen. */
export interface PaneQuote {
  machine: string;
  pane: number;
  text: string;
}

/** Room ids as control makes them (`ch_`, `dm_`, `th_` and 16 hex), and
 * any later prefix of the same shape (an archive's). */
export const ROOM_ID = /^[a-z]{2}_[0-9a-f]{8,32}$/;

/** Who hears an object change: whether a catch-up reads it again too. */
interface Heeder {
  fn: () => void;
  catchUp: boolean;
}

export class ChatStore {
  /** Whether chat is on for this account: null until control has said. */
  on: boolean | null = null;
  /** Off because control no longer knows this page's session (a 401), not
   * because chat is off for the account (UI audit #143). */
  signedOut = false;
  /** The last ask didn't reach control (it's asked again soon): while `on`
   * is still null, the page says so rather than "loading" forever. */
  unreachable = false;
  /** The account reading: control's id for it. */
  me = "";
  /** What `@` of me looks like: my login and name, lowercased. */
  myNames: string[] = [];
  rooms: ChatRoom[] = [];
  /** How this account arranges the sidebar (#120), the same on every device. */
  sidebar: ChatSidebar = emptySidebar();
  /** This page's live stream, once control said hello. */
  stream: string | null = null;
  private loaded = new Map<string, Loaded>();
  private detail = new Map<string, ChatRoomDetail>();
  /** Rooms' pins (#119), once asked for: kept current by the stream. */
  private pinned = new Map<string, ChatPin[]>();
  private fetching = new Map<string, Promise<void>>();
  /** Rooms the stream told of while a read of theirs was out: control may
   * have answered that read before what it told of was posted, so the room
   * is read once more when it's back. */
  private again = new Set<string>();
  private es: EventSource | null = null;
  /** The rooms this page shows, by who shows each: a page with two chat
   * blocks (#123) has two, and closing one mustn't say the other's shut. */
  private open = new Map<unknown, string>();
  /** Rooms this page keeps hearing without showing them (`keepOpen`): the
   * room of a call with a guided session on it, wherever the page is. */
  private kept = new Map<unknown, string>();
  private listeners = new Set<() => void>();
  private probe: number | undefined;
  private roomsTimer: number | undefined;
  private started = false;
  /** Who is typing where (#111), by `room account`, until when. Never
   * fetched: only what the stream said in the last few seconds. */
  private typers = new Map<string, { room: string; account: string; name: string; until: number }>();
  private typed = new Map<string, number>();
  /** How my comments' sends to GitHub ended (M205, Arugula #584), by
   * `room seq`: the post answers while the send is out, and its end comes
   * on the stream. Only this page's posts are asked about. */
  private toGithub = new Map<string, ChatToGithub>();
  private warming = new Warming();
  /** Saved for later (#116): null until control has said. */
  saved: ChatSavedItem[] | null = null;
  /** Rooms I marked unread from a message (or another page of mine did),
   * and the message: while the room stays open its "New" line is there and
   * nothing reads it again. Leaving the room lets go. */
  private held = new Map<string, number>();
  /** Reply threads (#106): the ones open, and the Threads view's list. */
  readonly threads = new ThreadState(
    (m, p, b) => call(m, p, b),
    () => this.emit(),
    (room, parent) => this.replace(room, parent),
    (m) => this.mine(m),
  );
  /** Unread replies in the threads I follow, and how many mention me: the
   * Threads view's badge. Not counted in `unread()`: Activity's is apart. */
  threadsUnread = { n: 0, mentions: 0 };
  /** The same by room, from a server that says (Arugula #1529); null from
   * one that doesn't: the totals are all there is. */
  threadsByRoom: ThreadsUnread[] | null = null;
  /** The reader's Inbox as the stream last said it (Arugula #1430,
   * #1433): its one count, that count by project, and how many times it's
   * been said, so what lists its items reads them again. */
  inbox: { count: number; by_project: Record<string, number>; heard: number } | null = null;

  /** Whether control has signed this page in (so chat is only off). */
  get signedIn(): boolean {
    return this.started;
  }

  subscribe(fn: () => void): () => void {
    this.listeners.add(fn);
    return () => void this.listeners.delete(fn);
  }

  /** Who wants to hear that what an object's thread is on changed (M203:
   * a native issue), or that an agent session changed (M257), by its id. */
  private objects = new Map<string, Set<Heeder>>();
  /** Who reads again only when the stream comes back after missing what
   * might have (`onCatchUp`). */
  private catchUps = new Set<Heeder>();

  /** Call `fn` when what `target`'s thread is on changes, or (unless
   * `catchUp` is false) the stream comes back after missing what might
   * have. A `target` ending in `*` is any object whose id starts with the
   * rest (`brd_*`: any board). */
  onObject(target: string, fn: () => void, catchUp = true): () => void {
    const h = { fn, catchUp };
    const hs = this.objects.get(target) ?? new Set<Heeder>();
    this.objects.set(target, hs.add(h));
    return () => {
      hs.delete(h);
      this.owed.delete(h);
      if (!hs.size) this.objects.delete(target);
    };
  }

  /** Call `fn` when the stream comes back after missing what might have:
   * for a page that reads many objects in one read (the Overview's boards),
   * which then hears each with `onObject(id, fn, false)`. */
  onCatchUp(fn: () => void): () => void {
    const h = { fn, catchUp: true };
    this.catchUps.add(h);
    return () => {
      this.catchUps.delete(h);
      this.owed.delete(h);
    };
  }

  private guidedHeard = new Map<string, Set<(id: string, rev: number) => void>>();

  /** Call `fn` with a guided session's id and rev when one on `room`'s call
   * changes (Arugula #2241). Control tells only a stream that has the room
   * open, so the caller keeps it open (`setOpen`), and reads again on
   * `onCatchUp`. */
  onGuided(room: string, fn: (id: string, rev: number) => void): () => void {
    const fns = this.guidedHeard.get(room) ?? new Set();
    this.guidedHeard.set(room, fns.add(fn));
    return () => {
      fns.delete(fn);
      if (!fns.size) this.guidedHeard.delete(room);
    };
  }

  /** Call `fn` when room `room` changes, as control says (a character on
   * its call couldn't join, Arugula #2090), or the stream comes back after
   * missing what might have. */
  onRoom(room: string, fn: () => void): () => void {
    return this.onObject(room, fn);
  }

  private objectChanged(target: string) {
    const hit = (t: string) => t === target || (t.endsWith("*") && target.startsWith(t.slice(0, -1)));
    for (const [t, hs] of this.objects)
      if (hit(t))
        for (const h of hs) {
          // Read now: a catch-up owes it nothing more.
          this.owed.delete(h);
          h.fn();
        }
  }

  // ---- catching up (Arugula #2109)

  /** The last catch-up, and the next one's timer while it waits. */
  private ran: Ran | null = null;
  private catchUpTimer: number | undefined;
  private catchUpResync = false;
  /** What a catch-up has yet to read again, and the timer of the next. */
  private owed = new Set<Heeder>();
  private paying: number | undefined;

  /** Catch up with what the stream may have missed (`resync` says it did):
   * once, however many ask while it waits, and later each time it's asked
   * again soon (`plan`), so a stream that keeps lagging can't make the page
   * re-read everything over and over. */
  private catchUp(resync: boolean) {
    this.catchUpResync ||= resync;
    if (this.catchUpTimer !== undefined) return;
    const now = Date.now();
    const next = plan(now, this.ran);
    this.catchUpTimer = window.setTimeout(() => {
      this.catchUpTimer = undefined;
      this.ran = { at: Date.now(), wait: next.wait };
      const resync = this.catchUpResync;
      this.catchUpResync = false;
      this.caughtUp(resync);
    }, next.at - now);
  }

  /** What's on the page, read again: the room list, the rooms shown (whole
   * after a `resync`, else what's come since), their pins and open threads,
   * and every object a view shows, a few at a time (`payOwed`). Rooms not
   * shown are read when they're next read. */
  private caughtUp(resync: boolean) {
    const shown = new Set(this.open.values());
    // Chat off but for the reader's home (Arugula #1935): only its rooms.
    const home = this.on === false;
    this.roomsSoon();
    if (!home) {
      void this.loadSaved();
      void this.loadSidebar();
      sessionPins.heard();
    }
    const pins = [...this.pinned.keys()].filter((r) => shown.has(r));
    this.pinned.clear();
    if (resync) {
      this.detail.clear();
      this.threads.clear();
    } else this.threads.reloadAll();
    // The rooms shown read again now; the rest when something next reads
    // them (kept meanwhile: a view that loaded one may still show it).
    for (const r of this.loaded.keys()) this.stale.set(r, resync || this.stale.get(r) === true);
    for (const r of shown) this.freshen(r);
    for (const r of this.loading()) this.again.add(r);
    for (const r of pins) void this.loadPins(r);
    // A home's stream tells of objects too (layouts, its sessions).
    for (const hs of this.objects.values()) for (const h of hs) if (h.catchUp) this.owed.add(h);
    for (const h of this.catchUps) this.owed.add(h);
    this.payOwed();
    this.emit();
  }

  /** Read again what a catch-up owes, one at a time, over a few seconds;
   * none while the page is hidden: it goes on when it's shown. */
  private payOwed() {
    if (this.paying !== undefined) return;
    const gap = gapOf(this.owed.size);
    const next = () => {
      this.paying = undefined;
      if (document.visibilityState === "hidden") return;
      const [h] = this.owed;
      if (!h) return;
      this.owed.delete(h);
      h.fn();
      if (this.owed.size) this.paying = window.setTimeout(next, gap);
    };
    next();
  }

  private emit() {
    for (const fn of [...this.listeners]) fn();
  }

  /** Begin, as `account`, once control has signed it in: ask whether
   * chat is on, and if it is, load the rooms and open the stream. While
   * it's off, ask again now and then (a team owner may turn it on). */
  start(account: string, names: string[]) {
    this.me = account;
    this.myNames = names.map((n) => n.toLowerCase()).filter(Boolean);
    if (this.started) return;
    this.started = true;
    void this.check();
    addEventListener("visibilitychange", () => {
      this.tellOpen();
      this.payOwed();
    });
  }

  /** Ask control whether chat is on (and load the rooms if it is). */
  async check() {
    clearTimeout(this.probe);
    let failed = false;
    try {
      // The rooms and the person's sidebar together, drawn once (#296):
      // drawn before it, the rooms showed in their kinds' groups and the
      // starred ones jumped up when it came. While chat is off, the probe
      // asks only for the rooms, and the sidebar follows once it's on.
      const sidebar = this.on === false ? undefined : this.fetchSidebar();
      await this.loadRooms(sidebar);
      if (!sidebar && this.on) void this.loadSidebar();
      if (!this.es) this.listen();
    } catch (e) {
      if (e instanceof ChatError && (e.reason === "chat_off" || e.status === 401 || e.status === 404)) this.turnOff(e.status === 401);
      // Control didn't answer, or a maintenance window (M141) outlasted
      // the wait: as it was, and ask again soon, the live stream too.
      else failed = true;
    }
    if (failed !== this.unreachable) {
      this.unreachable = failed;
      this.emit();
    }
    if (this.on !== true || failed) this.probe = window.setTimeout(() => void this.check(), failed ? 15_000 : 60_000);
  }

  /** Chat off; with `home`, control's word that it's off but these rooms
   * in the reader's own scope need none (Arugula #1935): their personal
   * projects' home, kept with its stream while the rest of chat is off. */
  private turnOff(signedOut: boolean, home?: ChatRoom[]) {
    const was = this.on;
    const wasOut = this.signedOut;
    this.on = false;
    this.signedOut = signedOut;
    if (!home) {
      this.es?.close();
      this.es = null;
      this.stream = null;
    }
    if (!home || was !== false) {
      this.sidebar = emptySidebar();
      this.saved = null;
      this.held.clear();
      this.loaded.clear();
      this.stale.clear();
      this.detail.clear();
      this.owed.clear();
      presence.stop();
    }
    this.rooms = home ?? [];
    this.threadsUnread = { n: 0, mentions: 0 };
    this.threadsByRoom = null;
    if (was !== false || wasOut !== signedOut || home) this.emit();
  }

  /** The room list; with `sidebar` (a read of it already asked for), its
   * groups too, in the same draw. */
  async loadRooms(sidebar?: Promise<ChatSidebar | null>) {
    const r = await call<ChatRooms>("GET", "/api/chat?home=1");
    if (r.chat_off) return this.turnOff(false, r.rooms);
    const s = sidebar ? await sidebar : null;
    if (s && !this.sidebarPending) this.sidebar = s;
    // On again with the home's stream still open: what its hello skipped.
    if (this.on === false && this.es) void this.loadSaved();
    this.on = true;
    this.signedOut = false;
    presence.start();
    this.rooms = r.rooms;
    this.threadsUnread = { n: r.threads_unread ?? 0, mentions: r.threads_mentions ?? 0 };
    this.threadsByRoom = r.threads_by_room ?? null;
    this.emit();
  }

  /** Edits sent and not yet answered: what is read meanwhile is older. */
  private sidebarPending = 0;

  /** The person's sidebar, or null if control didn't give it: the rooms
   * still list, in their kinds' groups. */
  private fetchSidebar(): Promise<ChatSidebar | null> {
    return call<ChatSidebar>("GET", "/api/chat/sidebar").catch(() => null);
  }

  async loadSidebar() {
    const s = await this.fetchSidebar();
    if (!s || this.sidebarPending) return;
    this.sidebar = s;
    this.emit();
  }

  /** Change the sidebar: shown at once, kept on the server (the last write
   * wins), and told to the account's other pages. If control refuses, it's
   * read again so the page shows what is kept. */
  async editSidebar(change: (s: ChatSidebar) => ChatSidebar) {
    const was = this.sidebar;
    const next = change(was);
    if (next === was) return;
    this.sidebar = next;
    this.emit();
    this.sidebarPending++;
    try {
      const kept = await call<ChatSidebar>("PUT", "/api/chat/sidebar", next);
      if (this.sidebarPending === 1) this.sidebar = kept;
    } catch (e) {
      this.sidebarPending--;
      await this.loadSidebar();
      throw e;
    }
    this.sidebarPending--;
    this.emit();
  }

  /** The room list again, soon: several events in a row load it once. */
  private roomsSoon() {
    clearTimeout(this.roomsTimer);
    this.roomsTimer = window.setTimeout(() => {
      this.loadRooms().catch((e) => {
        if (e instanceof ChatError && e.reason === "chat_off") this.turnOff(false);
      });
    }, 120);
  }

  private listen() {
    if (typeof EventSource === "undefined") return;
    // `home`: with chat off, the stream of the reader's home (Arugula #1935).
    const es = new EventSource("/api/chat/live?home=1");
    this.es = es;
    es.onmessage = (e) => {
      let ev: ChatLive;
      try {
        ev = JSON.parse(e.data as string) as ChatLive;
      } catch {
        return;
      }
      // The id the stream last sent, which it resumes from (`hello`).
      this.heard(ev, e.lastEventId);
    };
    es.onerror = () => {
      // EventSource reconnects by itself (with Last-Event-ID); a refusal
      // (chat turned off, signed out, a maintenance window's 503) closes
      // it for good: ask again, which waits a window out before listening.
      if (es.readyState === EventSource.CLOSED && this.es === es) {
        this.es = null;
        this.stream = null;
        window.setTimeout(() => void this.check(), 5_000);
      }
    };
  }

  /** Hear every event the stream sends, after the store has (Arugula
   * #2185: a room's agents read again on `agents`). */
  private liveHeard = new Set<(ev: ChatLive) => void>();
  onLive(fn: (ev: ChatLive) => void): () => void {
    this.liveHeard.add(fn);
    return () => void this.liveHeard.delete(fn);
  }

  private heard(ev: ChatLive, lastId = "") {
    this.heardBy(ev, lastId);
    for (const fn of [...this.liveHeard]) fn(ev);
  }

  private heardBy(ev: ChatLive, lastId: string) {
    switch (ev.type) {
      case "hello":
        this.stream = ev.stream;
        this.tellOpen(true);
        // Back after a drop with the id it last sent (`Last-Event-ID`):
        // control sends what was missed next, or `resync` if it can't, so
        // nothing is read again here (Arugula #2109).
        if (lastId) return;
        // A new stream: anything missed while there was none (and Saved,
        // read first here).
        this.catchUp(false);
        return;
      case "object":
        this.objectChanged(ev.target);
        // Assigned or closed: what an issue's thread wants of me moved.
        if (ev.target.startsWith("iss_")) this.roomsSoon();
        return;
      case "session":
        // M257: a session's card reads it again (`onObject(ses)`).
        this.objectChanged(ev.ses);
        return;
      case "message":
        this.roomsSoon();
        if (this.loaded.has(ev.room)) void this.newer(ev.room);
        else if (this.fetching.has(`load:${ev.room}`)) this.again.add(ev.room);
        return;
      case "changed":
        if (this.loaded.has(ev.room)) void this.refetch(ev.room, ev.seq);
        this.roomsSoon();
        return;
      case "reacted":
        // Only the message: no room's count or order moved.
        if (this.loaded.has(ev.room)) void this.refetch(ev.room, ev.seq);
        return;
      case "pinned":
        if (this.pinned.has(ev.room) || this.loaded.has(ev.room)) void this.loadPins(ev.room);
        return;
      case "reply":
      case "threadread":
        // A thread moved (#106): its first message's summary in the room's
        // list, the thread if it's open, and my Threads badge.
        if (this.loaded.has(ev.room)) void this.refetch(ev.room, ev.parent);
        this.threads.heard(ev);
        this.roomsSoon();
        return;
      case "read": {
        const r = this.room(ev.room);
        if (r && ev.seq !== r.read) {
          // Backwards is another page marking a message unread (#116):
          // this one, if it shows the room, keeps it unread too.
          if (ev.seq < r.read) this.held.set(ev.room, ev.seq + 1);
          this.rooms = this.rooms.map((x) => (x.id === ev.room ? { ...x, read: ev.seq } : x));
          this.emit();
        }
        this.roomsSoon();
        return;
      }
      case "sidebar":
        void this.loadSidebar();
        return;
      case "pins":
        sessionPins.heard();
        return;
      case "room":
        this.detail.delete(ev.room);
        this.roomsSoon();
        this.objectChanged(ev.room);
        return;
      case "saved":
        void this.loadSaved();
        return;
      case "inbox":
        this.inbox = { count: ev.count, by_project: ev.by_project ?? {}, heard: (this.inbox?.heard ?? 0) + 1 };
        this.emit();
        return;
      case "guided":
        // A room's guided session moved (Arugula #2241): its pane reads
        // what's new (`onGuided(room)`), whoever moved it.
        for (const fn of [...(this.guidedHeard.get(ev.room) ?? [])]) fn(ev.id, ev.rev);
        return;
      case "layout":
        // A place's layout changed (Arugula #1496): its page reads it again (`onObject(place)`).
        this.objectChanged(ev.place);
        return;
      case "github":
        this.toGithub.set(`${ev.room} ${ev.seq}`, ev.github);
        this.emit();
        return;
      case "typing":
        this.typers.set(`${ev.room} ${ev.account}`, { ...ev, until: Date.now() + TYPING_MS });
        this.emit();
        return;
      case "resync":
        this.typers.clear();
        this.catchUp(true);
        this.emit();
        return;
      case "agents":
        // Its dots read the room again (./chat/agents-live, `onLive`).
        return;
    }
  }

  // ---- what the page has open

  /** The room `by` shows (null: it shows none), so control pushes nobody
   * here for it. A hidden page has none open. `by` is whatever one view
   * of a room passes every time; the default is the page's only one. */
  setOpen(room: string | null, by: unknown = this) {
    const was = this.open.get(by) ?? null;
    if (room === was) return;
    if (room === null) this.open.delete(by);
    else this.open.set(by, room);
    // Closed (#116): a room marked unread is no longer held, unless another view still shows it.
    if (was && ![...this.open.values()].includes(was)) this.held.delete(was);
    this.tellOpen();
  }

  /** Keep hearing `room`'s live events while it isn't shown (null: stop),
   * for `by` (Arugula #2241: the call's guided session, from the dock).
   * Told after the rooms shown, so the first is still the one a thread is
   * open in. */
  keepOpen(room: string | null, by: unknown) {
    if ((this.kept.get(by) ?? null) === room) return;
    if (room === null) this.kept.delete(by);
    else this.kept.set(by, room);
    this.tellOpen();
  }

  /** The machines whose agents' dots the page draws, by room (Arugula
   * #2185): the stream hears their changes (`agents`). */
  private agentsShown: ChatOpenAgent[] = [];
  showAgents(pairs: ChatOpenAgent[]) {
    this.agentsShown = pairs;
    this.tellOpen();
  }

  /** The thread open beside it (#106): replies in it aren't pushed for. */
  private openThread: number | null = null;
  setOpenThread(parent: number | null) {
    if (parent === this.openThread) return;
    this.openThread = parent;
    this.tellOpen();
  }

  private told: string | undefined = undefined;
  /** Whether a POST of what's open is out, and what waits for it: null
   * for nothing, else whether that was forced. One at a time (#285): two
   * at once (the hello's, with no room yet, and the room's a moment later)
   * can reach control in either order, and the older one landing last left
   * the stream with no room open there. Then the room's typing never came,
   * and its pushes did, for a room on screen. */
  private telling = false;
  private tellAgain: boolean | null = null;
  private tellOpen(force = false) {
    if (!this.stream) return;
    if (this.telling) {
      this.tellAgain = this.tellAgain === true || force;
      return;
    }
    const visible = document.visibilityState === "visible";
    const rooms = visible ? [...new Set(this.open.values())] : [];
    const kept = visible ? [...new Set(this.kept.values())].filter((r) => !rooms.includes(r)) : [];
    // The thread is the first room's (the one a page shows first).
    const thread = rooms.length ? this.openThread : null;
    const agents = visible ? this.agentsShown : [];
    const key = `${rooms.join(" ")}|${thread ?? ""}|${kept.join(" ")}|${agents.map((a) => `${a.room}/${a.machine}`).join(" ")}`;
    if (!force && key === this.told) return;
    this.told = key;
    this.telling = true;
    void call("POST", "/api/chat/live/open", { stream: this.stream, room: rooms[0] ?? null, more: [...rooms.slice(1), ...kept], ...(thread !== null ? { thread } : {}), ...(agents.length ? { agents } : {}) })
      .catch(() => {})
      .finally(() => {
        this.telling = false;
        const again = this.tellAgain;
        this.tellAgain = null;
        // What changed meanwhile, from the page as it is now.
        if (again !== null) this.tellOpen(again);
      });
  }

  // ---- a comment's copy on GitHub (M205)

  /** How the send of my message `seq` in `room` to GitHub ended, once the
   * stream has said (Arugula #584). */
  githubOf(room: string, seq: number): ChatToGithub | undefined {
    return this.toGithub.get(`${room} ${seq}`);
  }

  // ---- typing (#111)

  /** Who else is typing in a room now, by name, longest first. */
  typingIn(room: string): string[] {
    const now = Date.now();
    return [...this.typers.values()].filter((t) => t.room === room && t.until > now && t.account !== this.me).map((t) => t.name);
  }

  /** The next time a name in a room stops showing, for a redraw. */
  typingEnds(room: string): number | null {
    const ends = [...this.typers.values()].filter((t) => t.room === room).map((t) => t.until);
    return ends.length ? Math.min(...ends) : null;
  }

  /** Tell the room I'm typing: at most one ping per [`TYPING_PING_MS`] per
   * room, and the caller sends none while the composer is empty. `asks`
   * (M262): the text asks `@arugula` where it works, so the burst's first
   * such ping says `warm` (control wakes the project's box), sent at once
   * rather than after the gap. A reply thread's composer (`thread`, its
   * parent) shows no typing: it sends only that warm ping. */
  typing(room: string, asks = false, thread?: number) {
    const now = Date.now();
    const warm = this.warming.ping(burstOf(room, thread), asks);
    const body = typingBody(warm, thread !== undefined);
    if (body === null) return;
    if (!warm && now - (this.typed.get(room) ?? 0) < TYPING_PING_MS) return;
    if (thread === undefined) this.typed.set(room, now);
    void call("POST", `/api/chat/rooms/${enc(room)}/typing`, body).catch(() => {});
  }

  /** The composer in `room` (or its reply thread `thread`) was emptied
   * (sent, or cleared): its burst is over, and its next `@arugula` warms
   * again. */
  composed(room: string, thread?: number) {
    this.warming.ended(burstOf(room, thread));
  }

  /** Whoever wrote a message has stopped typing it. */
  private sent(room: string, list: ChatMessage[]) {
    let any = false;
    for (const m of list) if (m.author && this.typers.delete(`${room} ${m.author}`)) any = true;
    if (any) this.emit();
  }

  // ---- rooms

  room(id: string): ChatRoom | undefined {
    return this.rooms.find((r) => r.id === id);
  }

  /** The thread on a pane or a session, if it's been made. */
  roomOf(machine: string, kind: ChatTargetKind, target: string | number): ChatRoom | undefined {
    const t = String(target);
    return this.rooms.find((r) => r.kind === kind && r.machine === machine && r.target === t);
  }

  /** Unread on a pane's thread, for its badge and the swarm's corner. */
  paneUnread(machine: string | undefined, pane: number): { unread: number; mention: boolean; room?: ChatRoom } {
    const r = machine ? this.roomOf(machine, "pane", pane) : undefined;
    return { unread: r?.unread ?? 0, mention: !!r?.mentions, room: r };
  }

  /** What's unread in the rooms the chat page lists, and whether any of
   * it mentions me: the Chat button's count. Muted rooms count only their
   * mentions. An object's thread (an issue's, a run's) counts on its
   * object's list and in the inbox instead (./chat/unread). */
  unread(): { n: number; mention: boolean } {
    return chatUnread(this.rooms);
  }

  async detailOf(id: string, fresh = false): Promise<ChatRoomDetail> {
    const had = this.detail.get(id);
    if (had && !fresh) return had;
    const d = await call<ChatRoomDetail>("GET", `/api/chat/rooms/${enc(id)}`);
    this.detail.set(id, d);
    this.emit();
    return d;
  }

  /** Who `@` reaches in a room, as loaded (empty until it is). */
  people(id: string): ChatPerson[] {
    return this.detail.get(id)?.people ?? [];
  }

  /** Whether I add and remove a channel's members, as loaded (#118). */
  canManage(id: string): boolean {
    return this.detail.get(id)?.can_manage ?? false;
  }

  /** The machines whose agents a grant lets read or post in a room (M197),
   * as loaded (empty until it is). */
  agents(id: string): ChatRoomAgent[] {
    return this.detail.get(id)?.agents ?? [];
  }

  private took(room: ChatRoom) {
    const i = this.rooms.findIndex((r) => r.id === room.id);
    this.rooms = i < 0 ? [...this.rooms, room] : this.rooms.map((r) => (r.id === room.id ? room : r));
    this.emit();
    return room;
  }

  async newChannel(team: string, name: string, opts: { private?: boolean; topic?: string } = {}): Promise<ChatRoom> {
    return this.took(await call<ChatRoom>("POST", `/api/chat/teams/${enc(team)}/channels`, { name, ...opts }));
  }

  /** The DM with one person or, with up to seven more, a group's: the same
   * people reopen it (#117). */
  async newDm(team: string, who: string | string[]): Promise<ChatRoom> {
    const [first, ...and] = typeof who === "string" ? [who] : who;
    return this.took(await call<ChatRoom>("POST", `/api/chat/teams/${enc(team)}/dms`, { with: first, and }));
  }

  /** The reader's staff room in a team's project (Arugula #1275): a DM of
   * them and their own agents, the chief of staff's, made the first time. */
  async staffRoom(project: string): Promise<ChatRoom> {
    return this.took(await call<ChatRoom>("POST", `/api/chat/projects/${enc(project)}/staff`));
  }

  /** The team's public channels, joined or not (#118). */
  async channels(team: string, q = ""): Promise<ChatChannel[]> {
    const r = await call<ChatChannels>("GET", `/api/chat/teams/${enc(team)}/channels${q ? `?q=${enc(q)}` : ""}`);
    return r.channels;
  }

  async join(id: string): Promise<ChatRoom> {
    return this.took(await call<ChatRoom>("POST", `/api/chat/rooms/${enc(id)}/join`));
  }

  /** Out of a channel or a DM: it leaves the list (a public channel stays
   * in the browser). */
  async leave(id: string) {
    await call<unknown>("POST", `/api/chat/rooms/${enc(id)}/leave`);
    this.rooms = this.rooms.filter((r) => r.id !== id);
    this.detail.delete(id);
    this.emit();
  }

  async addMembers(id: string, accounts: string[]) {
    this.took(await call<ChatRoom>("POST", `/api/chat/rooms/${enc(id)}/members`, { accounts }));
    await this.detailOf(id, true);
  }

  async removeMember(id: string, account: string) {
    this.took(await call<ChatRoom>("DELETE", `/api/chat/rooms/${enc(id)}/members/${enc(account)}`));
    await this.detailOf(id, true);
  }

  /** The thread on a pane or a session (made the first time). */
  async openTarget(machine: string, kind: ChatTargetKind, target: string | number): Promise<ChatRoom> {
    return this.took(await call<ChatRoom>("POST", "/api/chat/targets", { machine, kind, target: String(target) }));
  }

  /** The thread on an object (M196: a native issue, `iss_…`), made the
   * first time; for a member of its project. */
  async openObject(target: string): Promise<ChatRoom> {
    return this.took(await call<ChatRoom>("POST", "/api/chat/targets", { machine: "", kind: "object", target }));
  }

  async rename(id: string, name: string) {
    return this.took(await call<ChatRoom>("PATCH", `/api/chat/rooms/${enc(id)}`, { name }));
  }

  async archive(id: string, archived: boolean) {
    return this.took(await call<ChatRoom>("PATCH", `/api/chat/rooms/${enc(id)}`, { archived }));
  }

  async mute(id: string, muted: boolean) {
    await call("POST", `/api/chat/rooms/${enc(id)}/mute`, { muted });
    this.rooms = this.rooms.map((r) => (r.id === id ? { ...r, muted } : r));
    this.emit();
  }

  /** What I'm notified of in a room (#113); none is my default for rooms
   * like it. The server says what that comes to. */
  async setLevel(id: string, level: NotifyLevel | null) {
    return this.took(await call<ChatRoom>("POST", `/api/chat/rooms/${enc(id)}/level`, { level }));
  }

  /** Read up to `seq` (it only moves forward). */
  async read(id: string, seq: number) {
    const r = this.room(id);
    if (!r || (seq <= r.read && r.unread === 0)) return;
    this.rooms = this.rooms.map((x) => (x.id === id ? { ...x, read: Math.max(x.read, seq), unread: 0, mentions: 0, wants: 0 } : x));
    this.emit();
    await call("POST", `/api/chat/rooms/${enc(id)}/read`, { seq }).catch(() => {});
  }

  /** Mark a message unread (#116): the room's read mark goes to just
   * before it, here and on my other pages. The room stays unread while it's
   * open (`held`), with its "New" line at the message. */
  async markUnread(id: string, seq: number) {
    this.held.set(id, seq);
    try {
      this.took(await call<ChatRoom>("POST", `/api/chat/rooms/${enc(id)}/unread`, { seq }));
    } catch (e) {
      this.held.delete(id);
      throw e;
    }
  }

  /** The message my "New" line is at in a room I marked unread, while it's
   * open. */
  heldAt(id: string): number | undefined {
    return this.held.get(id);
  }

  // ---- saved for later (#116)

  async loadSaved() {
    try {
      this.saved = (await call<ChatSaved>("GET", "/api/chat/saved")).items;
      this.emit();
    } catch {
      // Chat off, or control away: as it was.
    }
  }

  isSaved(room: string, seq: number): boolean {
    return !!this.saved?.some((i) => i.room === room && i.seq === seq && i.done === null);
  }

  /** What's saved in the rooms `scope` lists (every room, with none), done
   * or not: the Saved view's list, null until read. A room the store
   * doesn't know isn't in a scope (Arugula #1529). */
  savedIn(scope?: ChatScope): ChatSavedItem[] | null {
    return this.saved ? savedIn(this.saved, (id) => this.room(id), scope) : null;
  }

  /** What's saved there and not done: the Saved view's count. */
  savedTodo(scope?: ChatScope): number {
    return this.savedIn(scope)?.filter((i) => i.done === null).length ?? 0;
  }

  /** Unread followed-thread replies, and how many mention the reader, in the
   * rooms `scope` lists: the Threads badge, which counts the rooms its view
   * shows. An older server gives totals only: those, whatever the scope. */
  threadsBadge(scope?: ChatScope): { n: number; mentions: number } {
    return threadsIn(this.threadsByRoom, this.threadsUnread, (id) => this.room(id), scope);
  }

  /** Save a message, with a reminder at `remindAt` (ms) if given; saving
   * it again changes the reminder and takes it out of Done. */
  async save(room: string, seq: number, remindAt?: number) {
    await call("PUT", `/api/chat/rooms/${enc(room)}/messages/${seq}/saved`, remindAt === undefined ? {} : { remind_at: remindAt });
    await this.loadSaved();
  }

  async savedDone(room: string, seq: number, done: boolean) {
    await call("PATCH", `/api/chat/rooms/${enc(room)}/messages/${seq}/saved`, { done });
    await this.loadSaved();
  }

  async unsave(room: string, seq: number) {
    await call("DELETE", `/api/chat/rooms/${enc(room)}/messages/${seq}/saved`);
    await this.loadSaved();
  }

  /** Everything the chat page lists read, as its button counts it. The
   * threads on objects stay as they are: they're read on their objects'
   * pages, or from the inbox. */
  /** Every listed room read; `only`: of these (a project's, UI audit #169). */
  async readAll(only: (r: ChatRoom) => boolean = () => true) {
    await Promise.all(this.rooms.filter((r) => listedInChat(r) && r.unread && only(r)).map((r) => this.read(r.id, r.last)));
  }

  // ---- messages

  messages(id: string): Loaded | undefined {
    this.freshen(id);
    return this.loaded.get(id);
  }

  /** The newest page of a room, once (later ones come by the stream);
   * with `whole`, again, in place of what's loaded. */
  load(id: string, whole = false): Promise<void> {
    if (this.loaded.has(id) && !whole) {
      this.freshen(id);
      return Promise.resolve();
    }
    return this.once(`load:${id}`, async () => {
      const r = await call<ChatMessages>("GET", `/api/chat/rooms/${enc(id)}/messages`);
      this.loaded.set(id, { list: r.messages, older: r.more });
      this.took(r.room);
      // Told of a message while this was out: what's come since.
      if (this.again.delete(id)) void this.newer(id);
    });
  }

  /** Rooms loaded before a catch-up, read again when something next reads
   * them: whole (`true`, after a `resync`: what was missed may be edits),
   * or what's come since. */
  private stale = new Map<string, boolean>();

  private freshen(id: string) {
    const whole = this.stale.get(id);
    if (whole === undefined) return;
    this.stale.delete(id);
    void (whole ? this.load(id, true).then(() => this.emit(), () => {}) : this.newer(id));
  }

  /** The rooms whose first read is out. */
  private loading(): string[] {
    return [...this.fetching.keys()].filter((k) => k.startsWith("load:")).map((k) => k.slice("load:".length));
  }

  /** What's new in a room something here just changed (an Agent on this
   * that posted in it): read now, not only when the stream says. */
  readNew(id: string): Promise<void> {
    if (this.loaded.has(id)) return this.newer(id);
    if (this.fetching.has(`load:${id}`)) this.again.add(id);
    return Promise.resolve();
  }

  /** The page before the oldest loaded. */
  older(id: string): Promise<void> {
    const had = this.loaded.get(id);
    if (!had?.older || !had.list.length) return Promise.resolve();
    return this.once(`older:${id}`, async () => {
      const r = await call<ChatMessages>("GET", `/api/chat/rooms/${enc(id)}/messages?before=${had.list[0].seq}`);
      const now = this.loaded.get(id) ?? had;
      this.loaded.set(id, { list: merge(r.messages, now.list), older: r.more });
      this.emit();
    });
  }

  /** What's come since the newest loaded. Asked while a read is out, that
   * read may have been answered before what's asked for was posted: it
   * reads once more before it's done. */
  private newer(id: string): Promise<void> {
    if (this.fetching.has(`newer:${id}`)) this.again.add(id);
    return this.once(`newer:${id}`, async () => {
      for (;;) {
        this.again.delete(id);
        const had = this.loaded.get(id);
        if (!had) return;
        const last = had.list.at(-1)?.seq;
        const r = await call<ChatMessages>("GET", `/api/chat/rooms/${enc(id)}/messages${last === undefined ? "" : `?after=${last}`}`).catch(
          (e: unknown) => {
            // Gone, or not ours any more.
            if (e instanceof ChatError && e.status === 404) this.loaded.delete(id);
            return null;
          },
        );
        if (!r) return this.emit();
        // Into the list as it is now: a pin, reaction or edit may have
        // landed in it while this was asked.
        const now = this.loaded.get(id) ?? had;
        this.loaded.set(id, { list: merge(now.list, r.messages), older: last === undefined ? r.more : now.older });
        this.sent(id, r.messages);
        this.took(r.room);
        if ((last === undefined || !r.more) && !this.again.has(id)) return;
      }
    });
  }

  /** One message again (edited or deleted). */
  private async refetch(id: string, seq: number) {
    const r = await call<ChatMessages>("GET", `/api/chat/rooms/${enc(id)}/messages?after=${seq - 1}&limit=1`).catch(() => null);
    const had = this.loaded.get(id);
    if (!r || !had) return;
    this.loaded.set(id, { ...had, list: merge(had.list, r.messages.filter((m) => m.seq === seq)) });
    this.emit();
  }

  private once(key: string, fn: () => Promise<void>): Promise<void> {
    const had = this.fetching.get(key);
    if (had) return had;
    const p = fn().finally(() => this.fetching.delete(key));
    this.fetching.set(key, p);
    return p;
  }

  async post(
    id: string,
    text: string,
    quote?: PaneQuote,
    files?: string[] | null,
    notifyAnyway?: boolean,
    tags?: ChatTag[],
  ): Promise<ChatPosted> {
    const body: TaggedPost = { text };
    // An agents' room's tags, by id (Arugula #1522): an older control
    // leaves the field alone.
    if (tags?.length) body.tags = tags;
    if (files?.length) body.files = files;
    if (notifyAnyway) body.notify_anyway = true;
    if (quote) {
      body.pane = { machine: quote.machine, pane: String(quote.pane) } satisfies ChatPaneRef;
      if (quote.text) body.quote = quote.text;
    }
    const posted = await call<ChatPosted>("POST", `/api/chat/rooms/${enc(id)}/messages`, body);
    if (!this.loaded.has(id)) this.loaded.set(id, { list: [], older: true });
    await this.newer(id);
    return posted;
  }

  /** Reply in the thread of message `parent` (#106). Sent to the channel too
   * (`also`), the room's list reads it back as well. */
  async reply(id: string, parent: number, text: string, also: boolean, files?: string[] | null, to?: ChatPostTarget[]): Promise<ChatPosted> {
    const posted = await this.threads.post(id, parent, text, also, files, to);
    if (also && this.loaded.has(id)) await this.newer(id);
    // The first message's summary, in the room's list.
    if (this.loaded.has(id)) void this.refetch(id, parent);
    return posted;
  }

  async edit(id: string, seq: number, text: string) {
    const m = await call<ChatMessage>("PATCH", `/api/chat/rooms/${enc(id)}/messages/${seq}`, { text });
    this.replace(id, m);
  }

  async remove(id: string, seq: number) {
    const m = await call<ChatMessage>("DELETE", `/api/chat/rooms/${enc(id)}/messages/${seq}`);
    this.replace(id, m);
  }

  /** React to a message with `emoji`, or take mine back (#104). It shows at
   * once and the server's answer replaces it; a refusal puts it back. */
  async react(id: string, seq: number, emoji: string, on: boolean) {
    const was = this.loaded.get(id)?.list.find((m) => m.seq === seq) ?? this.threads.find(id, seq);
    if (was) this.replace(id, reacted(was, emoji, on, this.me));
    const path = `/api/chat/rooms/${enc(id)}/messages/${seq}/reactions`;
    try {
      this.replace(id, on ? await call<ChatMessage>("POST", path, { emoji }) : await call<ChatMessage>("DELETE", `${path}?emoji=${enc(emoji)}`));
    } catch (e) {
      if (was) this.replace(id, was);
      throw e;
    }
  }

  private replace(id: string, m: ChatMessage) {
    this.threads.replace(id, m);
    const had = this.loaded.get(id);
    // A reply is in the room's list only when it was sent there too.
    if (!had || (m.parent !== undefined && !m.also && !had.list.some((x) => x.seq === m.seq))) return this.emit();
    this.loaded.set(id, { ...had, list: merge(had.list, [m]) });
    this.emit();
  }

  // ---- topic and pins (#119)

  /** A room's pins, newest first, as loaded (`undefined` until they are). */
  pinsOf(id: string): ChatPin[] | undefined {
    return this.pinned.get(id);
  }

  /** Ask for a room's pins, and mark its loaded messages pinned or not. */
  async loadPins(id: string) {
    const r = await call<ChatPins>("GET", `/api/chat/rooms/${enc(id)}/pins`).catch(() => null);
    if (!r) return;
    this.pinned.set(id, r.pins);
    const had = this.loaded.get(id);
    if (had) {
      const set = new Set(r.pins.map((p) => p.message.seq));
      this.loaded.set(id, { ...had, list: had.list.map((m) => (m.pinned === set.has(m.seq) ? m : { ...m, pinned: set.has(m.seq) })) });
    }
    this.emit();
  }

  /** Pin a message, or take its pin off. The stream tells every page,
   * this one too; the answer shows it here at once. */
  async pin(id: string, seq: number, on: boolean) {
    const path = `/api/chat/rooms/${enc(id)}/messages/${seq}/pin`;
    this.replace(id, await call<ChatMessage>(on ? "PUT" : "DELETE", path));
    void this.loadPins(id);
  }

  /** Write a channel's topic and/or description (what's left out stays). */
  async setTopic(id: string, change: { topic?: string; description?: string }) {
    return this.took(await call<ChatRoom>("PUT", `/api/chat/rooms/${enc(id)}/topic`, change));
  }

  /** Search the rooms I see (words, `mea*`, `in:#ch`, `from:@login`,
   * `has:quote`), newest first. */
  async search(q: string, team?: string): Promise<ChatFound> {
    return call<ChatFound>("GET", `/api/chat/search?q=${enc(q)}${team ? `&team=${enc(team)}` : ""}`);
  }

  /** Whether a message is mine: written by me, not by my agent (M197). */
  mine(m: ChatMessage): boolean {
    return !!m.author && m.author === this.me && !m.agent;
  }

  /** Whether an `@word` names me. */
  isMe = (token: string): boolean => this.myNames.includes(token.toLowerCase());
}

/** Two runs of messages as one, by number, the later copy winning. */
function merge(a: ChatMessage[], b: ChatMessage[]): ChatMessage[] {
  const by = new Map<number, ChatMessage>();
  for (const m of a) by.set(m.seq, m);
  for (const m of b) by.set(m.seq, m);
  return [...by.values()].sort((x, y) => x.seq - y.seq);
}

/** The page's one store; `chatStore()` is it while chat is on in control. */
export const chat = new ChatStore();

export function chatStore(): ChatStore | null {
  return chat.on === true ? chat : null;
}
