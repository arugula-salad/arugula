// Connection to the daemon and everything the UI reads: the server's layout
// state, this client's own selection (which session and tab it shows, which
// pane is active), and one terminal per pane.
//
// Every pane's output carries its absolute stream offset. A pane remembers
// the offset just past the last byte it drew and, on reconnect, asks to
// resume from there; the daemon replays the gap or sends a snapshot.

import { cleanTitle } from "../shared/titles";
import { OPS, opPath } from "./ops";
import { FLAG_ALIASES, type FLAGS } from "../shared/proto.gen";
import { pickFollowed, WATCH_MS } from "./follow";
import { withProject } from "./new-session";
import { inShown, keepLastSession, lastSession, shownProject } from "./project-view";
import { getSignedIn } from "./signed-in";
import {
  decodeFrame,
  encodeFrame,
  FrameKind,
  type ActRequest,
  type AttachPane,
  type ClientId,
  type ClientMsg,
  type Delta,
  type Driver,
  type GuestInvite,
  type GuestInviteRequest,
  type HostFeatures,
  type HostInfo,
  type Intent,
  type NotifyPref,
  type NotifyRequest,
  type ContinueConversationRequest,
  type ContinueConversationResponse,
  type OpenConversationRequest,
  type OpenConversationResponse,
  type OpenRequest,
  type OpenResponse,
  type PaneId,
  type PaneInfo,
  type PaneOp,
  type Presence,
  type RunRequest,
  type ServerMsg,
  type Session,
  type SessionId,
  type Share,
  type ShareRequest,
  type State,
  type TabId,
  type TabView,
} from "../shared/proto";
import { decompress } from "fzstd";
import { SCROLLBACK, TerminalView } from "./terminal-view";
import { makeBlockView, type BlockView } from "./blocks";
import { E2ESocket, type DaemonClock, type DaemonRef, type LinkKey } from "./e2e/channel.ts";
import { FULL_HOLD_MS, type WakeSaid } from "./e2e/relaymux.ts";
import { e2eRoutes, wentDirect } from "./e2e/routes.ts";
import type { BlockGrants, MachineTokens } from "./e2e/machine-token.ts";
import { pick, upload } from "./upload";
import { offered } from "./hints/attach";
import { factChanged } from "./hints/facts";
import { desktopApp } from "../shared/desktop";
import { toastMs } from "./toast-time";
import { watchingNote } from "./watching-note";

/** Ack about this often (bytes drawn); the daemon allows 512 KB. */
const ACK_EVERY = 64 * 1024;
/** #369: a link up this long was a good one: the next reconnect starts
 * from the shortest delay again. */
const STABLE_MS = 10_000;
/** Arugula #1647, #1652: a machine control says is away is tried again,
 * in case its presence "up" was missed, after this long, then twice as
 * long each time (give or take a quarter)... */
const AWAY_MS = 5_000;
/** ...up to about this long, so one asleep for hours costs next to nothing. */
const AWAY_MAX_MS = 10 * 60_000;
/** Arugula #1657: any other failed dial is tried again after this long,
 * then twice as long each time... */
const RETRY_MS = 250;
/** ...the first few as they are (250 ms to 4 s), so a blip such as a
 * daemon restarting is over at once, and after that give or take a
 * quarter... */
const FAST_TRIES = 5;
/** ...up to about this long: a machine that never answers costs a dial
 * (a token and a relay open) every few minutes, not every 5 s. */
const RETRY_MAX_MS = 5 * 60_000;

/** ...but this page's own daemon is dialed at most this far apart: it's
 * on this machine, so a dial costs nothing, and its restart (an update)
 * is the commonest reconnect there is. */
const OWN_MAX_MS = 5_000;

/** Arugula #1657: how long to wait before try `n + 1` after a failure;
 * `own`, to this page's own daemon. */
function retryDelay(n: number, own: boolean): number {
  if (own) return Math.min(RETRY_MS * 2 ** n, OWN_MAX_MS);
  const ms = Math.min(RETRY_MS * 2 ** n, RETRY_MAX_MS);
  return n < FAST_TRIES ? ms : ms * (0.75 + Math.random() / 2);
}

/** Arugula #1647: why control's relay had no channel to a machine, when
 * it's a state and not a failure: `asleep` (a hosted machine's paused
 * box) or `off` (its daemon isn't on the relay). Control's close says so
 * in words (crates/control/src/relay.rs), and a hosted box in its wake
 * frame. */
export type Away = "asleep" | "off";

export function awayFrom(e: { message?: string; refused?: unknown; wake?: WakeSaid }): Away | null {
  if (!e.refused) return null;
  if (e.wake?.state === "asleep" || /that machine is asleep/.test(e.message ?? "")) return "asleep";
  if (/isn't connected to the relay/.test(e.message ?? "")) return "off";
  return null;
}
/** #713: send a lag probe this often, busy link or not... */
const PROBE_MS = 10_000;
/** ...and drop a link whose probe is unanswered this long. */
const LAG_MS = 30_000;
/** How long the terminals loading behind the shown tab wait for a snapshot
 * that may never come (a pane this person may not read sends none). */
const SNAPSHOT_WAIT_MS = 1000;
/** A probe answered later than this says the link is thin: the pong waited
 * behind that much output (Arugula #443). */
const SLOW_MS = 1000;
/** The probe's timings; a test sets `window.__arugulaLag` to shorten them. */
function lagTimes() {
  const o = (globalThis as { __arugulaLag?: { probeMs: number; lagMs: number; slowMs?: number } }).__arugulaLag;
  return { probeMs: PROBE_MS, lagMs: LAG_MS, slowMs: SLOW_MS, ...o };
}

export interface PaneEntry {
  view: TerminalView;
  epoch: number;
  offset: number | null;
  title: string;
  /** Fell behind and asked for the screen alone: keep the scrollback if a
   * snapshot comes (the daemon may replay the gap instead). Output already
   * on its way can still arrive after the resync. */
  resync?: boolean;
  /** The offset last acked: what the daemon knows we've drawn (#52). */
  acked?: number;
}

/** A block that isn't a terminal: its type's view and latest state. */
export interface BlockEntry {
  view: BlockView;
  state: unknown;
}

export interface Modifiers {
  ctrl: boolean;
  alt: boolean;
}

/** An API answer, from fetch or through an end-to-end channel. */
export interface ApiResponse {
  ok: boolean;
  status: number;
  json<T = unknown>(): Promise<T>;
  /** The body as text (a capture, M26's hover peek). */
  text?(): Promise<string>;
}

/** A daemon reached through Arugula control (M17/M18): an end-to-end
 * channel, directly when one of its URLs answers, else through the relay. */
export interface E2ETarget {
  daemon: DaemonRef;
  /** Direct URLs from the directory (`https://box.….ts.net`). */
  direct: string[];
  /** Arugula #1861: in the desktop app, whether this is its own machine,
   * whose channel the app carries (`ownMachine`, app-socket.ts), tried
   * first. Read at each connect (a getter, #2400). */
  own?: Promise<boolean>;
  /** Control's relay for it (`wss://control…/api/relay/c/<id>`). */
  relay: string;
  /** M25: control's shared relay socket (`wss://control…/api/relay/m`):
   * when set, the relayed way is a channel inside the page's one socket to
   * control, not a socket of its own. */
  mux?: string;
  /** A read-only link's one-off key (M19): its channel opens with it. */
  link?: LinkKey;
  /** aru-141: every other channel opens with machine tokens from control. */
  tokens?: MachineTokens;
  /** #1001: block grants from control, so a block's frame needs no device
   * key here. */
  blockGrants?: BlockGrants;
  /** M50: control's block domain, when control serves blocks' origins:
   * this daemon's port and editor blocks are framed there. */
  blockDomain?: string;
  /** M182: a hosted machine's project and workspace, to rebuild it by
   * when its box doesn't wake. */
  hosted?: { project: string; workspace: string };
}

/** The connection a Client talks over. */
interface Link {
  onText: (t: string) => void;
  onBinary: (b: ArrayBuffer) => void;
  /** #369: part of a message arrived (end to end, a big one comes in
   * pieces): the daemon is answering, however long the whole takes. */
  onWire?: () => void;
  /** #369: the way to the daemon, for the console when it's dropped. */
  health?(): string;
  /** `why`: for the console (#369). */
  onClose: (why: string) => void;
  readonly open: boolean;
  /** Why it couldn't connect, when control's relay was full (#344). */
  readonly full?: string;
  /** The machine itself said no to this key (#913). */
  readonly refused?: boolean;
  sendText(t: string): void;
  sendBinary(b: Uint8Array): void;
  close(): void;
}

class SocketLink implements Link {
  onText: (t: string) => void = () => {};
  onBinary: (b: ArrayBuffer) => void = () => {};
  onClose: (why: string) => void = () => {};
  private sock: WebSocket;
  constructor(url: string) {
    this.sock = new WebSocket(url);
    this.sock.binaryType = "arraybuffer";
    this.sock.onmessage = (e) => (typeof e.data === "string" ? this.onText(e.data) : this.onBinary(e.data as ArrayBuffer));
    this.sock.onclose = (e) => this.onClose(`socket closed (${e.code}${e.reason ? ` ${e.reason}` : ""})`);
  }
  get open() {
    return this.sock.readyState === WebSocket.OPEN;
  }
  sendText(t: string) {
    this.sock.send(t);
  }
  sendBinary(b: Uint8Array) {
    this.sock.send(b as Uint8Array<ArrayBuffer>);
  }
  close() {
    this.sock.close();
  }
}

class E2ELink implements Link {
  onText: (t: string) => void = () => {};
  onBinary: (b: ArrayBuffer) => void = () => {};
  onWire: () => void = () => {};
  onClose: (why: string) => void = () => {};
  sock: E2ESocket | undefined;
  full: string | undefined;
  refused = false;
  /** Machine tokens held back (`gatedTokens`): how long to wait, and the
   * line to show meanwhile. */
  hold: { ms: number; message: string } | undefined;
  /** Arugula #1647: control said the machine is away. */
  away: Away | null = null;
  private closed = false;
  /** Connects in the background; the Client sees it as a socket that opens
   * (or closes, and is retried). `wake` (M182): a hosted machine that's
   * asleep is woken, and `onWake` hears what control says of its box. */
  constructor(target: E2ETarget, onPath: (how: "direct" | "relayed") => void, wake = false, onWake?: (w: WakeSaid) => void) {
    Promise.resolve(target.own ?? false)
      .then((own) => {
        const cred = target.tokens ?? target.link;
        if (!cred) throw new Error("no token and no link to reach it with");
        return E2ESocket.connect(e2eRoutes(target, own, wake, onWake), target.daemon, cred);
      })
      .then(
        (sock) => {
          if (this.closed) return sock.close();
          this.sock = sock;
          onPath(wentDirect(sock.url, target.direct) ? "direct" : "relayed");
          sock.onWire = () => this.onWire();
          sock.onText = (t) => this.onText(t);
          sock.onBinary = (b) => this.onBinary(b.slice().buffer as ArrayBuffer);
          sock.onClose = () => this.onClose(sock.why);
          sock.start();
        },
        (e: Error & { full?: boolean; byDaemon?: boolean; retryMs?: number; refused?: unknown; wake?: WakeSaid }) => {
          if (e.full) this.full = e.message;
          this.away = awayFrom(e);
          if (e.retryMs) this.hold = { ms: e.retryMs, message: e.message };
          this.refused = !!e.byDaemon;
          this.onClose(`couldn't connect: ${e.message}`);
        },
      );
  }
  get open() {
    return !!this.sock?.open;
  }
  sendText(t: string) {
    this.sock?.sendText(t);
  }
  sendBinary(b: Uint8Array) {
    this.sock?.sendBinary(b);
  }
  health(): string {
    return this.sock?.health() ?? "no socket";
  }
  close() {
    this.closed = true;
    this.sock?.close();
  }
}

/** A Labs flag's name, as this build calls it. */
export type FlagName = (typeof FLAGS)[number]["name"];

/** The host features that follow `labs`: also off without it. */
const LABS_FEATURES: Exclude<keyof HostFeatures, "flags">[] = ["vms", "studio"];

export class Client {
  /** The daemon's origin (`https://box.….ts.net`), or "" for the one this
   * page came from. Another daemon must list this page's origin as
   * allowed (`--allow-origin`). `e2e:<id>` with a target: a daemon reached
   * through Arugula control. */
  constructor(
    readonly base = "",
    readonly e2e?: E2ETarget,
    /** M23: summaries only, for the swarm and the fleet: no terminals, no
     * pane output, just what every pane is up to. */
    readonly summary = false,
  ) {}

  /** S33: a hand's connection is told when it's up and when an agent
   * calls (see hand.ts). */
  onHello?: () => void;
  onHandCall?: (msg: Extract<ServerMsg, { type: "hand_call" }>) => void;

  /** How an end-to-end client is connected, for the host chip. */
  path: "direct" | "relayed" | null = null;

  /** A probe on this page waited behind the link's output for over
   * `SLOW_MS` (Arugula #443). It stays so for the page's life: once hidden
   * tabs stop streaming, the probes come back quick on the same link. */
  private slow = false;
  /** Arugula #443: the ping timing the link, for a client that shows panes
   * (the fleet's probe is for its summaries), and the timer sending one. */
  private slowProbe: { id: number; at: number } | null = null;
  private slowTimer: ReturnType<typeof setInterval> | undefined;

  /** Every `probeMs`, while the page is seen, ping and time the pong: one
   * later than `slowMs`, answered or not, says the link is slow. This only
   * measures; it never drops a link. */
  private timeLink() {
    if (this.summary || this.slowTimer !== undefined) return;
    const { probeMs, slowMs } = lagTimes();
    this.slowTimer = setInterval(() => {
      if (this.slow || !this.connected) return;
      if (document.hidden) {
        // Its timers run late: no judging.
        this.slowProbe = null;
        return;
      }
      if (this.slowProbe) {
        if (Date.now() - this.slowProbe.at > slowMs) this.slowed();
        return;
      }
      this.slowProbe = { id: this.nextId++, at: Date.now() };
      this.send({ type: "ping", id: this.slowProbe.id });
    }, probeMs);
  }

  private slowed() {
    this.slow = true;
    this.slowProbe = null;
    clearInterval(this.slowTimer);
    this.emit();
  }

  /** Arugula #443: the link is thin (control's relay, or a link a probe
   * found slow), so panes in hidden tabs don't stream: a busy hidden tab's
   * output would queue ahead of the tab being shown. They're detached, and
   * shown again they resume from their offset. A direct link streams every
   * pane, so a switch there sends nothing. */
  get thin(): boolean {
    return this.path === "relayed" || this.slow;
  }

  /** M30: the daemon said this person's access was removed. */
  revoked = false;
  /** M182: what control last said of a hosted machine's box: `waking`
   * while it wakes it, `asleep` or `failed` (with why) while it's down.
   * Null once the machine answers, and for any other machine. */
  box: WakeSaid | null = null;
  /** M182: the next connect wakes a hosted machine that's asleep: this
   * connection's first, and one someone asked for (the page shown again,
   * Wake pressed). A reconnect on its own doesn't: a box left open on a
   * screen still pauses between turns. Never a summary connection's. */
  private wakeNext = true;
  /** M182: when the try that asked to wake began (performance.now()). */
  private wakeAt = 0;
  /** M25: tries that ended before the daemon said hello. */
  failures = 0;
  /** M25: when the daemon last sent anything (ms), so a link that died
   * without closing (a laptop unplugged) can be noticed. */
  lastHeard = 0;
  /** M25: how a reconnect is started after `delay` ms. The fleet replaces
   * it, to spread many hosts' reconnects out. */
  schedule: (connect: () => void, delay: number) => void = (connect, delay) => void setTimeout(connect, delay);

  /** M25: ask the daemon to answer (it pongs), which keeps `lastHeard`
   * fresh on a quiet daemon. */
  heartbeat() {
    this.asked ||= Date.now();
    this.send({ type: "ping", id: this.nextId++ });
  }

  /** #369: when the first heartbeat still unanswered was sent (ms), or 0.
   * Anything the daemon sends answers it. */
  private asked = 0;

  /** M25: keep a quiet link honest, every second or so: ask a daemon
   * that's been quiet `heartbeatMs` to answer, and drop the link when an
   * ask went unanswered for `answerMs`. Judged on the ask, not on the
   * quiet alone (#369): a hidden page's timers run late, and a tick 15s
   * after the last one found every quiet link "silent" and dropped it
   * before it was asked. True if it dropped the link. */
  keepAlive(now: number, heartbeatMs: number, answerMs: number): boolean {
    if (!this.connected) return false;
    if (this.probeLag(now)) return true;
    if (this.asked && now - this.asked > answerMs) {
      // What it was waiting on, to tell a lost answer from a stuck socket
      // or a slowed page.
      const health = this.link?.health?.();
      this.drop(
        `no answer to a heartbeat (asked ${now - this.asked}ms ago, last heard ${now - this.lastHeard}ms ago` +
          `${health ? `, ${health}` : ""}${document.hidden ? ", page hidden" : ""})`,
      );
      return true;
    }
    if (!this.asked && now - this.lastHeard > heartbeatMs) this.heartbeat();
    return false;
  }

  /** #713: the probe under way: its ping's id and when it was sent (ms). */
  private probe: { id: number; at: number } | null = null;
  /** #713: when the last probe was sent (ms), or 0 for "as soon as visible". */
  private probedAt = 0;

  /** #713: a link can stay busy and still be far behind: a backlog of
   * block states trickles in, so it is never quiet and every message
   * "answers" the heartbeat. The daemon's pong rides the same queue as
   * those states, so how long the pong to a ping takes is how far behind
   * the link is. Every `PROBE_MS`, busy or not, send a ping and wait for
   * that pong (no other message answers it); unanswered for `LAG_MS`, drop
   * the link, and the reconnect's hello brings current state. A hidden
   * page doesn't judge (its timers run late, and it needn't be current):
   * a probe from before it was hidden is forgotten and a fresh one goes
   * out once it's visible. True if it dropped the link. */
  private probeLag(now: number): boolean {
    const { probeMs, lagMs } = lagTimes();
    if (document.hidden) {
      this.probe = null;
      this.probedAt = 0;
      return false;
    }
    if (this.probe) {
      if (now - this.probe.at <= lagMs) return false;
      this.drop(
        `behind: a probe sent ${Math.round((now - this.probe.at) / 1000)}s ago is unanswered ` +
          `(last heard ${Math.round((now - this.lastHeard) / 1000)}s ago)`,
      );
      return true;
    }
    if (now - this.probedAt >= probeMs) {
      this.probe = { id: this.nextId++, at: now };
      this.probedAt = now;
      this.send({ type: "ping", id: this.probe.id });
    }
    return false;
  }

  /** M25: a connection is up or being made. */
  get linked(): boolean {
    return !!this.link;
  }

  /** M25: give up on the link now (it went quiet) and reconnect as after
   * any drop. */
  drop(why = "dropped") {
    const link = this.link;
    if (!link) return;
    // Its reason first: closing it would report its own.
    link.onClose(why);
    link.close();
  }

  /** A request to the daemon's API: fetch, or through the channel. */
  async request(method: string, path: string, body?: unknown): Promise<ApiResponse> {
    if (this.e2e) {
      const sock = (this.link as E2ELink | undefined)?.sock;
      if (!sock?.open) throw new Error("not connected");
      const r = await sock.request(method, path, body);
      return { ok: r.ok, status: r.status, json: async <T,>() => r.json<T>(), text: async () => r.text() };
    }
    const res = await fetch(this.base + path, {
      method,
      // Another daemon (on the tailnet, its identity comes with the
      // request; it allows credentials only from our exact origin). This
      // page's own daemon's page key goes only to it (local-key.ts).
      credentials: /^https?:/.test(this.base) ? "include" : "same-origin",
      ...(body === undefined
        ? {}
        : body instanceof Uint8Array
          ? { headers: { "Content-Type": "application/octet-stream" }, body: body as BodyInit }
          : { headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) }),
    });
    return { ok: res.ok, status: res.status, json: <T,>() => res.json() as Promise<T>, text: () => res.text() };
  }

  state: State | null = null;
  /** What this daemon is set up for (`GET /api/host`'s `features`, #180),
   * read on each hello and when a menu opens; `null` until read, or from
   * a daemon too old to say (then menus offer everything, as before). */
  features: HostFeatures | null = null;
  /** The daemon's name for its machine (`GET /api/host`'s `name`), for a
   * page with no directory to name it, a read-only link's (UI audit #179). */
  hostName: string | null = null;
  clientId: number | null = null;
  connected = false;
  error: string | null = null;
  /** The pill's message says something went through, not wrong (Arugula #2370). */
  errorOk = false;
  /** More about the pill's message, on hover (Arugula #2399: which file
   * Turn on changed). */
  errorDetail: string | null = null;
  session: SessionId | null = null;
  tab: TabId | null = null;
  /** The project the selection was made in (Arugula #1164). */
  private shownIn: string | null = shownProject()?.id ?? null;
  readonly activePane = new Map<TabId, PaneId>();
  /** Terminals, by pane id. */
  readonly panes = new Map<PaneId, PaneEntry>();
  /** Every other block type, in the same id space. */
  readonly blocks = new Map<PaneId, BlockEntry>();
  /** Sticky modifiers from the phone key bar, applied to the next key. */
  modifiers: Modifiers = { ctrl: false, alt: false };
  /** Panes this page has sent an Enter to, this load (./ui/work-ran): a
   * line or a prompt of the person's, never a terminal's own answers. */
  readonly typed = new Set<PaneId>();
  private focused: string | undefined = undefined;

  /** Tell the daemon which pane this client is looking at (`null`: none,
   * the window is in the background). Attention skips panes being looked
   * at. `front`: a desktop window has the keyboard (#1572). */
  focusPane(pane: PaneId | null, front?: boolean) {
    const said = `${pane}/${front}`;
    if (said === this.focused || !this.connected) return;
    this.focused = said;
    this.send({ type: "focus", pane, ...(front === undefined ? {} : { front }) });
  }

  /** Say `pane` is looked at while this window is in front, until what
   * this returns is called: the daemon doesn't notify you about the pane
   * in front of you, and gives a desktop window with the keyboard the size
   * (#1572; a phone keeps #473's button). */
  reportFocus(pane: PaneId | null, phone: boolean): () => void {
    const report = () => {
      const front = document.visibilityState === "visible" && (phone || document.hasFocus());
      this.focusPane(front ? pane : null, phone ? undefined : front);
    };
    report();
    window.addEventListener("focus", report);
    window.addEventListener("blur", report);
    document.addEventListener("visibilitychange", report);
    return () => {
      window.removeEventListener("focus", report);
      window.removeEventListener("blur", report);
      document.removeEventListener("visibilitychange", report);
    };
  }

  /** Set by the UI: make this client's size the tab's size. `asked`: the
   * person pressed "Use this window's size", the only claim that takes the
   * size from another connected screen (#473). */
  claim: (tab: TabId, asked?: boolean) => void = () => {};

  private link: Link | undefined;
  private retry = 0;
  /** Arugula #1657: when the next try after a failure is due (ms), or 0. */
  private retryAt = 0;
  /** When this link's daemon said hello (ms). */
  private helloAt = 0;
  /** The version the first `hello` said: another one means an update (#419). */
  private daemonVersion: string | undefined;
  private nextId = 1;
  private listeners = new Set<() => void>();
  private errorTimer: number | undefined;
  /** When this client last made a pane, tab, or session; panes that appear
   * soon after are the ones it created, and become active. */
  private lastMadeAt = 0;
  private pendingBlocks = new Map<PaneId, unknown>();
  /** Who wants to hear that an intent was refused (M110: a layout
   * button says why), by the intent's id. */
  private refusals = new Map<number, (message: string) => void>();
  /** M28: who wants each followed editor's stream. */
  private editorFollows = new Map<PaneId, Set<(m: import("../shared/proto").FollowMsg) => void>>();

  /** Follow an editor (M28): `fn` gets what it sends, starting with what
   * it shows now. Call what this returns to stop. */
  followEditor(pane: PaneId, fn: (m: import("../shared/proto").FollowMsg) => void): () => void {
    let set = this.editorFollows.get(pane);
    if (!set) {
      set = new Set();
      this.editorFollows.set(pane, set);
      this.send({ type: "follow", pane, on: true });
    }
    set.add(fn);
    return () => {
      const s = this.editorFollows.get(pane);
      if (!s?.delete(fn) || s.size) return;
      this.editorFollows.delete(pane);
      this.send({ type: "follow", pane, on: false });
    };
  }

  /** Start a follow over: everything it shows again. */
  refollowEditor(pane: PaneId) {
    if (!this.editorFollows.has(pane)) return;
    this.send({ type: "follow", pane, on: false });
    this.send({ type: "follow", pane, on: true });
  }

  subscribe(fn: () => void): () => void {
    this.listeners.add(fn);
    return () => this.listeners.delete(fn);
  }

  emit() {
    this.notePlace();
    this.attachShown();
    for (const fn of this.listeners) fn();
  }

  // ---- where this window was, for a reload (M113)

  /** The tab and pane this window shows, kept for this browser tab only
   * (sessionStorage): a reload comes back to them, a new window doesn't. */
  private placeKey = () => `arugula.place:${this.base}`;
  private placeNoted = "";
  private placeRestored = false;

  /** Who's looking and at which machine, for the last session kept per
   * project (Arugula #1164): coming back to a project, even after a reload,
   * lands where you were in it. */
  private lastKey = () => [getSignedIn()?.account ?? "", this.base] as const;

  private notePlace() {
    const shown = shownProject()?.id;
    if (shown && shown === this.shownIn && this.session !== null && this.shownSessions().some((s) => s.id === this.session)) keepLastSession(...this.lastKey(), shown, this.session);
    if (this.tab === null || !this.state) return;
    const pane = this.activePane.get(this.tab);
    const v = JSON.stringify({ tab: this.tab, pane: pane ?? null });
    if (v === this.placeNoted) return;
    this.placeNoted = v;
    try {
      sessionStorage.setItem(this.placeKey(), v);
    } catch {
      // No storage: a reload starts at the first session.
    }
  }

  /** Once, on the first state: back to the tab and pane noted before a
   * reload, if they're still there. */
  private restorePlace(s: State) {
    if (this.placeRestored) return;
    this.placeRestored = true;
    let saved: { tab?: TabId; pane?: PaneId | null } | null = null;
    try {
      saved = JSON.parse(sessionStorage.getItem(this.placeKey()) ?? "null");
    } catch {
      return;
    }
    const tab = saved?.tab === undefined ? undefined : s.tabs.find((t) => t.id === saved!.tab);
    const session = tab && s.sessions.find((x) => x.tabs.includes(tab.id));
    if (!tab || !session) return;
    this.session = session.id;
    this.tab = tab.id;
    if (saved!.pane != null && paneIds(tab).includes(saved!.pane)) this.activePane.set(tab.id, saved!.pane);
  }

  /** Whether `session` is the one the daemon made on its first start and
   * nobody has used yet: it carries the session option [`FIRST_START`]
   * until a line is entered in it (Arugula #2074; the mux's `FIRST_START`). */
  firstStart(session: SessionId): boolean {
    return !!this.state?.options.sessions?.some(([id, o]) => id === session && FIRST_START in o);
  }

  /** The owner picked `session` (a tab of it, or it): if it's the first
   * start's, it's theirs to use from now, so the mark goes. */
  private leaveFirstStart(session: SessionId) {
    if (!this.firstStart(session) || this.state?.roles) return;
    this.intent({ op: "set_option", scope: { kind: "session", id: session }, name: FIRST_START, value: null });
  }

  // ---- reading state

  tabView(id: TabId | null = this.tab): TabView | undefined {
    return this.state?.tabs.find((t) => t.id === id);
  }

  tabOfPane(pane: PaneId): TabView | undefined {
    return this.state?.tabs.find((t) => paneIds(t).includes(pane));
  }

  sessionOfTab(tab: TabId): SessionId | undefined {
    return this.state?.sessions.find((s) => s.tabs.includes(tab))?.id;
  }

  active(tab: TabId | null = this.tab): PaneId | undefined {
    if (tab === null) return undefined;
    const t = this.tabView(tab);
    const a = this.activePane.get(tab);
    return t && a !== undefined && paneIds(t).includes(a) ? a : t ? paneIds(t)[0] : undefined;
  }

  /** The element a block of any type is drawn in, and how to show it. */
  viewOf(id: PaneId): { host: HTMLElement; setVisible(v: boolean): void; focus(): void } | undefined {
    return this.panes.get(id)?.view ?? this.blocks.get(id)?.view;
  }

  /** What a block calls itself: a terminal's title, or its view's. */
  title(id: PaneId): string {
    return cleanTitle(this.panes.get(id)?.title || this.blocks.get(id)?.view.title() || "");
  }

  // ---- other people (M13)

  /** Someone asking to drive a pane this client's person drives. */
  requests: { pane: PaneId; who: string; name: string }[] = [];
  /** M14: guests asking the owner to trust them with a pane here. */
  trustRequests: { pane: PaneId; who: string; name: string }[] = [];

  answerTrust(pane: PaneId, who: string, minutes: number | null) {
    this.trustRequests = this.trustRequests.filter((r) => !(r.pane === pane && r.who === who));
    if (minutes) this.paneOp(pane, { op: "grant_trust", to: who, minutes });
    this.emit();
  }

  /** M14: whether this client's person may type in `pane` (a guest needs
   * a VM pane, or the owner's trust). */
  mayType(pane: PaneId): boolean {
    if (!this.state?.roles) return true;
    const info = this.info(pane);
    if (!info) return false;
    const session = this.sessionOfTab(this.tabOfPane(pane)?.id ?? -1);
    if (this.role(session ?? null) === "viewer") return false;
    if (info.host != null || info.type !== "terminal") return true;
    const me = this.me();
    return (info.trusted ?? []).some(([w, until]) => w === me && until > Date.now());
  }

  /** This client's principal id (`owner` for the daemon's owner). */
  me(): string {
    return this.state?.presence?.find((p) => p.client === this.clientId)?.who ?? "owner";
  }

  /** Whether this person owns this machine. */
  ownsMachine(): boolean {
    return !this.state?.roles;
  }

  /** The session a pane is in. */
  sessionOfPane(pane: PaneId): SessionId | null {
    return this.sessionOfTab(this.tabOfPane(pane)?.id ?? -1) ?? null;
  }

  /** Everyone else connected, within what this client sees. */
  others(): Presence[] {
    const me = this.me();
    return (this.state?.presence ?? []).filter((p) => p.who !== me);
  }

  /** Who drives `pane`, if it's someone else. */
  drivenBy(pane: PaneId): Driver | undefined {
    const d = this.info(pane)?.driver;
    return d && d.who !== this.me() ? d : undefined;
  }

  /** Following someone's focus (a client id) until this client acts. */
  following: ClientId | null = null;

  follow(client: ClientId | null) {
    this.following = client;
    this.watching = null;
    this.applyFollow();
    this.emit();
  }

  /** A follow invite opened (#1473): follow `who`'s window as soon as
   * presence has one, on `pane`'s session if they have more than one, for
   * `WATCH_MS` or until this client acts. */
  watching: { who: string; session?: SessionId; until: number } | null = null;

  watch(who: string, pane: PaneId) {
    const until = Date.now() + WATCH_MS;
    const w = (this.watching = { who, session: this.sessionOfTab(this.tabOfPane(pane)?.id ?? -1), until });
    setTimeout(() => {
      if (this.watching === w) this.watching = null;
    }, WATCH_MS);
    this.applyFollow();
    this.emit();
  }

  private applyFollow() {
    const w = this.watching;
    if (w && Date.now() >= w.until) this.watching = null;
    else if (w) {
      const c = pickFollowed(this.state?.presence ?? [], w.who, w.session, (t) => this.sessionOfTab(t), this.clientId);
      if (c !== undefined) {
        this.following = c;
        this.watching = null;
      }
    }
    if (this.following === null) return;
    const p = this.state?.presence?.find((x) => x.client === this.following);
    if (!p) {
      this.following = null;
      return;
    }
    if (p.tab !== undefined && p.tab !== this.tab && this.tabView(p.tab)) {
      this.tab = p.tab;
      this.session = this.sessionOfTab(p.tab) ?? this.session;
    }
    if (p.pane !== undefined && p.tab !== undefined) this.activePane.set(p.tab, p.pane);
  }

  answerRequest(pane: PaneId, give: boolean) {
    const r = this.requests.find((x) => x.pane === pane);
    this.requests = this.requests.filter((x) => x.pane !== pane);
    if (r && give) this.paneOp(pane, { op: "give_control", to: r.who });
    this.emit();
  }

  /** This client's role in a session (M12): `owner` unless the daemon
   * said otherwise. */
  role(session: SessionId | null = this.session): "viewer" | "editor" | "owner" {
    const r = session === null ? undefined : this.state?.roles?.find(([s]) => s === session)?.[1];
    return this.state?.roles ? (r ?? "viewer") : "owner";
  }

  cwd(pane: PaneId): string | null {
    return this.info(pane)?.cwd ?? null;
  }

  info(pane: PaneId) {
    return this.state?.panes.find((p) => p.id === pane);
  }

  /** The machine a pane runs on, if not the daemon's host. */
  machine(pane: PaneId) {
    const host = this.info(pane)?.host;
    return host == null ? undefined : this.state?.machines?.find((m) => m.id === host);
  }

  /** The machine a tab owns, which its panes share. */
  tabMachine(tab: TabId) {
    return this.state?.machines?.find((m) => "tab" in m.owner && m.owner.tab === tab);
  }

  /** Panes running on a machine. */
  panesOn(machine: number): PaneId[] {
    return (this.state?.panes ?? []).filter((p) => p.host === machine).map((p) => p.id);
  }

  /** Read what this daemon is set up for again (#180). Menus show what
   * was last read; a change (a studio linked, say) shows next time. */
  async loadFeatures() {
    try {
      const res = await this.request(OPS["host.get"].method, opPath("host.get"));
      if (!res.ok) return;
      const h = await res.json<HostInfo>();
      const features = h.features ?? null;
      const name = h.name || null;
      if (JSON.stringify(features) === JSON.stringify(this.features) && name === this.hostName) return;
      this.features = features;
      this.hostName = name;
      this.emit();
    } catch {
      // as it was
    }
  }

  /** M50: control's block domain, when this page reaches the daemon
   * through a control that serves block origins. */
  blockDomain(): string | null {
    return this.e2e?.blockDomain ?? null;
  }

  /** M50: port and editor blocks can be shown from this page: on the
   * daemon's own block sites, or through control's block origins. */
  showsBlocks(): boolean {
    return this.has("blocks") || (!!this.blockDomain() && this.features?.block_channels === true);
  }

  /** #1001: the daemon takes block grants the hub signs. Unknown means
   * no: control serves this page to older daemons too. */
  takesBlockGrants(): boolean {
    return this.features?.block_grants === true;
  }

  /** M50: the daemon's clock, from this page's channel to it. */
  daemonClock(): DaemonClock | undefined {
    const sock = (this.link as E2ELink | undefined)?.sock;
    return sock?.open ? sock.clock : undefined;
  }

  /** M50: the daemon's own `wss://…/e2e`, when this page reached it
   * directly rather than through control's relay. */
  directE2E(): string | null {
    const sock = (this.link as E2ELink | undefined)?.sock;
    return this.e2e && this.path === "direct" && sock?.open && /^wss?:\/\/.*\/e2e$/.test(sock.url) ? sock.url : null;
  }

  /** Is `f` set up here? Yes when the daemon didn't say, except for what
   * labs turns on (VMs, studio): those need `hasLabs()` as well. */
  has(f: Exclude<keyof HostFeatures, "flags">): boolean {
    if (LABS_FEATURES.includes(f) && !this.hasLabs()) return false;
    return this.features?.[f] ?? true;
  }

  /** Whether this machine has any Labs flag on: something a stranger
   * doesn't get (chat, studio, VMs, agents, docs). `flag` says which. Unlike `has`, unknown means no:
   * control serves this page to older daemons too, which never say. */
  hasLabs(): boolean {
    return this.features?.labs === true;
  }

  /** Whether the Labs flag `name` is on here, whatever else its feature
   * needs (`has` says that for VMs and studio). A daemon from
   * before flags says only `labs`, which was all of them; one from before
   * a flag was renamed (aru-117) names it by its old name. */
  flag(name: FlagName): boolean {
    const f = this.features;
    if (f?.labs !== true) return false;
    if (!f.flags) return true;
    return f.flags.includes(name) || FLAG_ALIASES.some(([old, now]) => now === name && f.flags!.includes(old));
  }

  /** Whether this machine's owner has turned on Guest SSH access, a
   * sharing setting (native #205): a pane's menu offers *Invite over
   * ssh…*. A daemon from before says it as the `guest-ssh` flag. */
  guestSsh(): boolean {
    const f = this.features;
    if (f?.guest_ssh !== undefined) return f.guest_ssh;
    // Not a flag name any more, so read the old daemon's list by hand.
    return f?.labs === true && (!f.flags || f.flags.includes("guest-ssh"));
  }

  /** Whether this machine has asked for Developer settings (`arugulad flags`).
   * The machine menu offers them to the owner either way. */
  hasDev(): boolean {
    return this.features?.dev === true;
  }

  /** POST to the API; a failure shows as a toast. */
  async api(path: string, body: unknown = {}, failure = "that didn't work") {
    try {
      const res = await this.request("POST", path, body);
      if (!res.ok) this.toast((await res.json<{ error?: string }>().catch(() => null))?.error ?? `${failure} (${res.status})`);
      return res.ok;
    } catch {
      this.toast(failure);
      return false;
    }
  }

  /** A read-only link to a terminal pane (M4c), good for `ttlSecs`; copied
   * to the clipboard when the browser lets us. */
  async share(pane: PaneId, ttlSecs = 3600): Promise<string | null> {
    try {
      const res = await this.request(OPS["share.mint"].method, opPath("share.mint"), { pane, ttl_secs: ttlSecs } satisfies ShareRequest);
      const body = await res.json<Partial<Share> & { error?: string }>().catch(() => null);
      if (!res.ok || !body) {
        this.toast(body?.error ?? `couldn't share it (${res.status})`);
        return null;
      }
      const url = body.url ?? new URL(body.path ?? "", location.href).href;
      await navigator.clipboard?.writeText(url).catch(() => {});
      return url;
    } catch {
      this.toast("couldn't share it");
      return null;
    }
  }

  /** An ssh invite to a terminal pane for someone with only OpenSSH (M65):
   * read-only, one login, an hour. The command to send them, copied to the
   * clipboard when the browser lets us. */
  async guestInvite(pane: PaneId): Promise<string | null> {
    try {
      const res = await this.request(OPS["guest.mint"].method, opPath("guest.mint"), { pane } satisfies GuestInviteRequest);
      const body = await res.json<Partial<GuestInvite> & { error?: string }>().catch(() => null);
      if (!res.ok || !body?.command) {
        this.toast(body?.error ?? `couldn't make an invite (${res.status})`);
        return null;
      }
      await navigator.clipboard?.writeText(body.command).catch(() => {});
      return body.command;
    } catch {
      this.toast("couldn't make an invite");
      return null;
    }
  }

  /**
   * A shell on a new throwaway VM: a tab in `session` whose panes share it
   * (`tab`), a pane-owned one in a tab of its own, or a split of `split`.
   */
  async newVm(where: { session?: number; split?: PaneId; tab?: boolean }) {
    // The session's own pane names it exactly (a session id given as text
    // could also be another session's name).
    const tab = where.session === undefined ? undefined : this.state?.sessions.find((s) => s.id === where.session)?.tabs[0];
    const fromPane = tab === undefined ? null : (this.active(tab) ?? null);
    // Show it when it appears, as for a tab made here.
    this.lastMadeAt = Date.now();
    await this.api(
      "/api/run",
      {
        vm: !where.tab,
        vm_tab: !!where.tab,
        from_pane: fromPane,
        session: fromPane === null ? (where.session?.toString() ?? null) : null,
        split: where.tab ? null : (where.split ?? null),
      } satisfies RunRequest,
      "couldn't start a VM",
    );
  }

  /** An agent block (M6b): beside `split`, or in a new tab of `session`. */
  async newAgent(o: { config: Record<string, unknown>; vm: boolean; split?: PaneId; session?: number; from?: PaneId }) {
    this.lastMadeAt = Date.now();
    await this.api(
      "/api/blocks",
      {
        type: "agent",
        config: o.config,
        vm: o.vm,
        split: o.split ?? null,
        from_pane: o.from ?? null,
        session: o.from === undefined ? (o.session?.toString() ?? null) : null,
      } satisfies OpenRequest,
      "couldn't start the agent",
    );
  }

  /** A chat block: a conversation with Claude, no tools, on this page's
   * machine; beside `split`, or in a new tab of `session`. */
  async newChat(o: { split?: PaneId; session?: number; from?: PaneId } = {}) {
    this.lastMadeAt = Date.now();
    await this.api(
      "/api/blocks",
      {
        type: "chat",
        config: { agent: "claude" },
        split: o.split ?? null,
        from_pane: o.from ?? null,
        session: o.from === undefined ? (o.session?.toString() ?? null) : null,
        local: true,
      } satisfies OpenRequest,
      "couldn't start the chat",
    );
  }

  /** Continue here: a Claude Code or Codex conversation going on in a
   * terminal pane running `claude --resume` or `codex resume`, in a new tab
   * named after it, or the pane or block that has it already, shown. `home`: its folder is gone, run it
   * there. `move`: stop it in the other terminal first (Move here). A
   * refusal (409: it won't stop, or its program isn't installed, #2080)
   * goes to `refused` instead of a toast. The answer
   * (`folder_gone` and no pane: ask about home), or null (and the error as
   * a toast). */
  async continueConversation(o: {
    id: string;
    home?: boolean;
    move?: boolean;
    from?: PaneId;
    session?: number;
    refused?: (why: string) => void;
  }): Promise<ContinueConversationResponse | null> {
    this.lastMadeAt = Date.now();
    try {
      const res = await this.request(OPS["conversation.continue"].method, opPath("conversation.continue"), {
        id: o.id,
        // Bools on the daemon: null is refused (422), so unsaid is false.
        home: o.home ?? false,
        move_here: o.move ?? false,
        from_pane: o.from ?? null,
        session: o.from === undefined ? (o.session?.toString() ?? null) : null,
      } satisfies ContinueConversationRequest);
      const v = await res.json<Partial<ContinueConversationResponse> & { error?: string }>().catch(() => null);
      if (!res.ok || !v || typeof v.conversation !== "string") {
        const why = v?.error ?? `couldn't continue it (${res.status})`;
        if (res.status === 409 && o.refused) o.refused(why);
        else this.toast(why);
        return null;
      }
      if (v.pane != null && !v.opened) this.focusPane(v.pane);
      return v as ContinueConversationResponse;
    } catch {
      this.toast("couldn't continue it");
      return null;
    }
  }

  /** A Claude Code conversation as an agent block (M33), or the block that
   * has it already, shown; `then` continues or forks it. Its id, or null
   * (and the error as a toast). */
  async openConversation(o: { id: string; then?: "continue" | "fork"; split?: PaneId; session?: number }): Promise<PaneId | null> {
    this.lastMadeAt = Date.now();
    try {
      const res = await this.request(OPS["conversation.open"].method, opPath("conversation.open"), {
        id: o.id,
        then: o.then ?? null,
        split: o.split ?? null,
        from_pane: o.split ?? null,
        session: o.split === undefined ? (o.session?.toString() ?? null) : null,
      } satisfies OpenConversationRequest);
      const v = await res.json<Partial<OpenConversationResponse>>().catch(() => null);
      if (!res.ok || typeof v?.block !== "number") {
        this.toast(v?.error ?? `couldn't open it (${res.status})`);
        return null;
      }
      if (!v.opened) this.focusPane(v.block);
      if (v.error) this.toast(v.error);
      return v.block;
    } catch {
      this.toast("couldn't open it");
      return null;
    }
  }

  /** Open a block (`POST /api/blocks`) and show it: its id, or null (and
   * the error as a toast). */
  async openBlock(body: OpenRequest, failure = "couldn't open that"): Promise<PaneId | null> {
    this.lastMadeAt = Date.now();
    try {
      const res = await this.request("POST", "/api/blocks", body);
      const v = await res.json<Partial<OpenResponse> & { error?: string }>().catch(() => null);
      if (res.ok && typeof v?.block === "number") return v.block;
      this.toast(v?.error ?? `${failure} (${res.status})`);
    } catch {
      this.toast(failure);
    }
    return null;
  }

  /** POST to the API and show what it makes (a pane from `/api/run`);
   * the error if it failed, for whoever asked to show it. */
  async make(path: string, body: unknown): Promise<string | null> {
    this.lastMadeAt = Date.now();
    try {
      const res = await this.request("POST", path, body);
      if (res.ok) return null;
      return (await res.json<{ error?: string }>().catch(() => null))?.error ?? `that didn't work (${res.status})`;
    } catch {
      return "can't reach the daemon";
    }
  }

  /** M29: which agents this person is told about here (not the owner). */
  notifyPref: NotifyPref | null = null;

  async loadNotify() {
    try {
      const res = await this.request(OPS["notify.get"].method, opPath("notify.get"));
      if (res.ok) this.notifyPref = await res.json<NotifyPref>();
      this.emit();
    } catch {
      // not connected yet
    }
  }

  async setNotify(body: NotifyRequest) {
    try {
      const res = await this.request(OPS["notify.set"].method, opPath("notify.set"), body);
      if (res.ok) this.notifyPref = await res.json<NotifyPref>();
      else this.toast((await res.json<{ error?: string }>().catch(() => null))?.error ?? "couldn't change that");
      this.emit();
    } catch {
      this.toast("couldn't change that");
    }
  }

  /** M24: do something about one pane's reason, or several at once; true
   * if any of them took. */
  async act(req: ActRequest): Promise<boolean> {
    return this.api("/api/attention/act", req, "couldn't do that");
  }

  /** Take a machine-level notice away (#551): the owner opened or dismissed
   * it. Every client sees it go. */
  dismissNotice(key: string) {
    this.send({ type: "dismiss_notice", key });
  }

  paneOp(pane: PaneId, op: PaneOp) {
    this.send({ type: "pane", pane, op });
  }

  // ---- changing local selection

  selectTab(tab: TabId) {
    this.tab = tab;
    this.session = this.sessionOfTab(tab) ?? this.session;
    if (this.session !== null) this.leaveFirstStart(this.session);
    this.emit();
  }

  selectSession(session: SessionId) {
    this.session = session;
    this.leaveFirstStart(session);
    this.tab = this.state?.sessions.find((s) => s.id === session)?.tabs[0] ?? null;
    this.emit();
  }

  setActive(pane: PaneId) {
    const tab = this.tabOfPane(pane);
    if (!tab) return;
    if (this.tab !== tab.id) this.selectTab(tab.id);
    if (this.activePane.get(tab.id) !== pane) {
      this.activePane.set(tab.id, pane);
      this.emit();
    }
  }

  /** Show a pane the daemon just named, once this client's state has it
   * (a block opened a moment ago isn't in the state yet). */
  showWhenKnown(pane: PaneId) {
    if (this.info(pane)) return this.setActive(pane);
    const off = this.subscribe(() => {
      if (!this.info(pane)) return;
      off();
      this.setActive(pane);
    });
    setTimeout(off, 5000);
  }

  // ---- talking to the daemon

  /** Arugula #1657: a retry's timer may dial: not one from before a wake
   * whose own dial failed meanwhile, and whose next try is due later. */
  private due(): boolean {
    return Date.now() >= this.retryAt - 100;
  }

  connect() {
    // Already connecting or connected (a retry and a wake can both ask),
    // or away and not yet due (Arugula #1647).
    if (this.closed || this.asleep || this.link || this.awayTimer !== undefined) return;
    this.retryAt = 0;
    let link: Link;
    if (this.e2e) {
      const wake = this.wakeNext && !this.summary;
      this.wakeNext = false;
      if (wake) this.wakeAt = performance.now();
      link = new E2ELink(
        this.e2e,
        (how) => {
          this.path = how;
          this.emit();
        },
        wake,
        (w) => {
          if (this.link !== link) return;
          this.box = w;
          this.emit();
        },
      );
    } else {
      const here = `${location.protocol === "https:" ? "wss" : "ws"}://${location.host}`;
      // The app's window says so: its webview's User-Agent is a
      // browser's, and the daemon counts clients by where (M103).
      const via = desktopApp() ? "?via=desktop" : "";
      const url = /^https?:/.test(this.base) ? `${this.base.replace(/^http/, "ws")}/ws${via}` : `${here}${this.base}/ws${via}`;
      link = new SocketLink(url);
    }
    this.link = link;
    const started = Date.now();
    link.onText = (t) => {
      this.lastHeard = Date.now();
      this.asked = 0;
      this.onMessage(JSON.parse(t) as ServerMsg);
    };
    link.onBinary = (b) => {
      this.lastHeard = Date.now();
      this.asked = 0;
      this.onFrame(b);
    };
    // #369: a piece of a big message answers too: the pong is behind it.
    link.onWire = () => {
      this.lastHeard = Date.now();
      this.asked = 0;
    };
    link.onClose = (why) => {
      if (this.link !== link) return;
      const up = this.connected ? Date.now() - this.helloAt : null;
      if (!this.connected) this.failures++;
      // #369: back off from the shortest delay again only after a link
      // that lasted; one that dies right after hello keeps backing off.
      if (up !== null && up > STABLE_MS) this.retry = 0;
      // Arugula #1647: asleep, or not on the relay, is the machine's state,
      // not a failure: said once when it changes, then quiet.
      const away = link instanceof E2ELink ? link.away : null;
      if (!away || away !== this.away) {
        console.info(
          `arugula: link to ${this.base || location.host} closed ` +
            `${up === null ? `before hello, ${Date.now() - started}ms in` : `after ${up}ms up`}: ${why}` +
            (away ? ": waiting for it to be back" : ` (try ${this.retry + 1})`),
        );
      }
      this.away = away;
      this.link = undefined;
      this.connected = false;
      this.clientId = null;
      this.asked = 0;
      // A read-only link's key is either live on its machine or over.
      if (link.refused && this.e2e?.link) this.revoked = true;
      // Control's relay is full (#344): say so, and wait half a minute or
      // so (spread out, as everyone's page is waiting) rather than seconds.
      const hold = link instanceof E2ELink ? link.hold : undefined;
      const delay = link.full ? FULL_HOLD_MS + Math.random() * FULL_HOLD_MS : hold ? hold.ms + Math.random() * 1000 : retryDelay(this.retry, !this.e2e && !this.base);
      if (link.full) {
        console.warn(`relay: ${link.full}`);
        this.showError(link.full);
      } else if (hold && /limiting/.test(hold.message)) this.showError(hold.message);
      if (away) {
        // Arugula #1647: no fast backoff: the next dial is when control's
        // presence says it's up (`presenceUp`), or someone opens it (`wake`),
        // or, in case that word was missed, a slow try that backs off to
        // about ten minutes (#1652).
        this.retry = 0;
        this.emit();
        const ms = Math.min(AWAY_MS * 2 ** this.awayTries, AWAY_MAX_MS);
        this.awayTries++;
        this.awayTimer = setTimeout(
          () => {
            this.awayTimer = undefined;
            this.schedule(() => this.connect(), 0);
          },
          ms * (0.75 + Math.random() / 2),
        );
        return;
      }
      this.awayTries = 0;
      this.retry++;
      this.retryAt = Date.now() + delay;
      this.emit();
      this.schedule(() => this.due() && this.connect(), delay);
    };
  }

  /** Arugula #1647: control said this machine is asleep, or its daemon
   * isn't on the relay, so it isn't dialed until it's back. Null once it
   * answers, or after any other close. */
  away: Away | null = null;
  /** Arugula #1647: the slow try while it's away. */
  private awayTimer: ReturnType<typeof setTimeout> | undefined;
  /** Arugula #1652: slow tries since it went away, or was last said up or
   * opened: the next waits longer. */
  private awayTries = 0;

  private stopAwayTimer() {
    clearTimeout(this.awayTimer);
    this.awayTimer = undefined;
  }

  /** Arugula #1647: control's presence says this machine is up: dial it
   * once, now, if it was away, or down and backing off (#1657), and back
   * off from the shortest delay again. Not one that was never dialed: a
   * page that only lists machines leaves the shown one's client so (#1658). */
  presenceUp() {
    if (this.closed || this.link || (!this.away && !this.retryAt)) return;
    this.stopAwayTimer();
    this.awayTries = 0;
    this.retry = 0;
    this.retryAt = 0;
    this.schedule(() => this.connect(), 0);
  }

  /** Arugula #1657: the page is back (online again, or shown): one down
   * and backing off is dialed now, from the shortest delay again. One away
   * still waits for its presence, and a hosted box isn't woken for it. */
  retryNow() {
    if (this.closed || this.link || this.away) return;
    this.retry = 0;
    this.retryAt = 0;
    this.schedule(() => this.connect(), 0);
  }

  /** Done with this daemon (another host is shown): disconnect for good,
   * so a sandbox isn't kept awake, and let go of its terminals. */
  close() {
    this.closed = true;
    clearInterval(this.slowTimer);
    this.stopAwayTimer();
    const link = this.link;
    this.link = undefined;
    this.connected = false;
    link?.close();
    for (const p of this.panes.values()) p.view.dispose();
    for (const b of this.blocks.values()) b.view.dispose();
    this.panes.clear();
    this.blocks.clear();
    this.listeners.clear();
  }

  private closed = false;
  private asleep = false;

  /** Let go of the connection until `wake`: nothing is sent or received
   * meanwhile (a test freezes a layout against live deltas with it). */
  sleep() {
    if (this.closed || !this.link) return;
    this.asleep = true;
    const link = this.link;
    this.link = undefined;
    this.connected = false;
    link.close();
    this.emit();
  }

  /** Reconnect now if the socket is down (a phone coming back), from the
   * shortest delay again. `fresh: false` keeps the backoff: a reconnect
   * the fleet queued (#369), which otherwise never backed off. */
  wake(fresh = true) {
    this.asleep = false;
    // M182: someone's here (or pressed Wake): a hosted machine's box is
    // woken by the next try, even one already under way's successor.
    if (fresh) this.wakeNext = true;
    // Arugula #1647: opened, or Wake pressed: dialed now, away or not, and
    // the slow tries start short again (#1652).
    if (fresh) {
      this.stopAwayTimer();
      this.awayTries = 0;
    }
    if (!this.link && !this.closed) {
      if (fresh) {
        this.retry = 0;
        this.retryAt = 0;
      } else if (!this.due()) return;
      this.connect();
    }
  }

  send(msg: ClientMsg) {
    if (this.link?.open) this.link.sendText(JSON.stringify(msg));
  }

  /** Send `intent`; `refused` hears the daemon's reason if it says no. */
  intent(intent: Intent, refused?: (message: string) => void): number {
    intent = withProject(intent);
    // Stamp the time only for intents that create panes, tabs, or sessions.
    if (intent.op === "new_session" || intent.op === "new_tab" || intent.op === "split") {
      this.lastMadeAt = Date.now();
    }
    // Closing a block that stands for something elsewhere (#17: a remote
    // pane) closes that too.
    const closing =
      intent.op === "close_pane"
        ? [intent.pane]
        : intent.op === "close_tab"
          ? (this.tabView(intent.tab) ? paneIds(this.tabView(intent.tab)!) : [])
          : intent.op === "close_session"
            ? (this.state?.sessions.find((s) => s.id === intent.session)?.tabs ?? []).flatMap((t) => (this.tabView(t) ? paneIds(this.tabView(t)!) : []))
            : [];
    for (const id of closing) this.blocks.get(id)?.view.closing?.();
    const id = this.nextId++;
    if (refused) {
      this.refusals.set(id, refused);
      // An answer comes only when it's refused: forget the rest.
      setTimeout(() => this.refusals.delete(id), 30_000);
    }
    this.send({ type: "intent", id, intent });
    return id;
  }

  view(tab: TabId, cols: number, rows: number, zoom: PaneId | null, claim: boolean, asked = false) {
    this.send({ type: "view", tab, cols, rows, zoom, claim, ...(asked ? { asked } : {}) });
  }

  input(pane: PaneId, data: Uint8Array) {
    data = this.applyModifiers(data);
    if (!this.link?.open) return;
    if (data.includes(13)) this.typed.add(pane);
    this.link.sendBinary(encodeFrame(FrameKind.Input, pane, data));
  }

  private applyModifiers(data: Uint8Array): Uint8Array {
    const { ctrl, alt } = this.modifiers;
    if (!ctrl && !alt) return data;
    this.modifiers = { ctrl: false, alt: false };
    this.emit();
    let out = data;
    if (ctrl && data.length === 1) {
      const c = data[0];
      if (c >= 0x61 && c <= 0x7a) out = Uint8Array.of(c - 0x60); // a-z
      else if (c >= 0x40 && c <= 0x5f) out = Uint8Array.of(c - 0x40); // @A-Z[\]^_
      else if (c === 0x20) out = Uint8Array.of(0); // space
    }
    if (alt) out = Uint8Array.of(0x1b, ...out);
    return out;
  }

  /** Show a short message in the status pill; `ok`: something went through.
   * `detail`: the rest of it, on hover. */
  toast(message: string, ok = false, detail?: string) {
    this.showError(message, ok, detail);
  }

  /** Put the pill's message away now (a click on it). */
  dismissToast() {
    clearTimeout(this.errorTimer);
    this.error = null;
    this.emit();
  }

  private showError(message: string, ok = false, detail?: string) {
    // Arugula #2400: "you're watching" is information, short and plain.
    const note = watchingNote(message);
    if (note) [message, ok] = [note, true];
    this.error = message;
    this.errorOk = ok;
    this.errorDetail = detail ?? null;
    clearTimeout(this.errorTimer);
    // Arugula #2370: a longer one stays long enough to read (a click still
    // puts it away).
    this.errorTimer = window.setTimeout(() => {
      this.error = null;
      this.emit();
    }, toastMs(message));
    this.emit();
  }

  private onMessage(msg: ServerMsg) {
    switch (msg.type) {
      case "hello":
        // The daemon that served this page came back as another version (an
        // update restarted it, #419): its web client changed too, so load the
        // new one. Not for a page from elsewhere (a host's, control's).
        if (!this.base && !this.e2e && this.daemonVersion && this.daemonVersion !== msg.version) {
          location.reload();
          return;
        }
        this.daemonVersion = msg.version;
        this.revoked = false;
        // M182: back from a wake: how long it took, shown a moment.
        if (this.box?.state === "waking") {
          const ms = Math.round(performance.now() - this.wakeAt);
          console.info(`arugula: ${this.e2e?.daemon.id ?? this.base} woke and answered ${ms}ms after it was opened`);
          const awake: WakeSaid = { state: "awake", ms };
          this.box = awake;
          setTimeout(() => {
            if (this.box !== awake) return;
            this.box = null;
            this.emit();
          }, 4000);
        } else this.box = null;
        this.away = null;
        this.awayTries = 0;
        this.clientId = msg.client;
        this.connected = true;
        this.focused = undefined;
        this.helloAt = Date.now();
        // #713: a new link starts its probing afresh.
        this.probe = null;
        this.probedAt = this.helloAt;
        this.loadingBehind.clear();
        this.snapshotsDue.clear();
        this.parked.clear();
        this.slowProbe = null;
        this.timeLink();
        if (this.summary) this.send({ type: "subscribe", summary: true });
        // #713: agent blocks' states as what changed, and (#739) only for
        // the ones the tab we view shows. A daemon from before ignores this
        // and sends them all, whole.
        this.send({ type: "block_patches" });
        // A new connection: follow again what was followed.
        for (const pane of this.editorFollows.keys()) this.send({ type: "follow", pane, on: true });
        this.applyState(msg.state, true);
        if (msg.state.roles) void this.loadNotify();
        void this.loadFeatures();
        this.onHello?.();
        break;
      case "pong":
        // #713: the pong to the probe's ping says the link is current.
        if (this.probe?.id === msg.id) this.probe = null;
        // Arugula #443: and how far behind it is.
        if (this.slowProbe?.id === msg.id) {
          if (Date.now() - this.slowProbe.at > lagTimes().slowMs) this.slowed();
          this.slowProbe = null;
        }
        break;
      case "state": {
        // Someone changed what you may do here (#551): say so, or the
        // last "you're watching" stands.
        const was = this.state?.roles ? this.role() : null;
        this.applyState(msg.state, false);
        const now = this.state?.roles && this.session !== null && this.state.roles.some(([s]) => s === this.session) ? this.role() : null;
        if (was && now && was !== now) {
          const name = this.state?.sessions.find((s) => s.id === this.session)?.name ?? "this session";
          this.toast(now === "viewer" ? `you only watch ${name} now` : `you may drive ${name} now`);
        }
        break;
      }
      case "delta":
        this.applyDelta(msg.delta);
        break;
      case "size":
        this.panes.get(msg.pane)?.view.resize(msg.cols, msg.rows);
        break;
      case "resync": {
        // Resume from what we have: the daemon replays a small gap, and
        // otherwise sends the screen alone rather than the history again
        // (which, behind a flood, puts us behind again).
        const p = this.panes.get(msg.pane);
        if (p && !this.parked.has(msg.pane)) this.attach([{ pane: msg.pane, offset: p.offset, history: p.offset === null ? undefined : 0 }]);
        break;
      }
      case "error":
        // M30: the daemon hangs up next; what it showed is no longer ours.
        if (msg.message === "your access was removed") this.revoked = true;
        if (msg.id !== null) {
          this.refusals.get(msg.id)?.(msg.message);
          this.refusals.delete(msg.id);
        }
        this.showError(msg.message);
        break;
      case "notice":
        this.showError(msg.message);
        break;
      case "control_request":
        this.requests = [...this.requests.filter((r) => r.pane !== msg.pane), { pane: msg.pane, who: msg.who, name: msg.name }];
        this.emit();
        break;
      case "trust_request":
        this.trustRequests = [
          ...this.trustRequests.filter((r) => !(r.pane === msg.pane && r.who === msg.who)),
          { pane: msg.pane, who: msg.who, name: msg.name },
        ];
        this.emit();
        break;
      case "hand_call":
        if (this.onHandCall) this.onHandCall(msg);
        else this.send({ type: "hand_reply", id: msg.id, error: "this page doesn't lend tools" });
        break;
      case "follow":
        for (const fn of this.editorFollows.get(msg.pane) ?? []) fn(msg.msg);
        break;
      case "block": {
        const b = this.blocks.get(msg.block);
        let state = msg.state;
        if (patchAt(state) !== undefined) {
          // #713: what changed, on the state it has.
          state = applyBlockPatch(b ? b.state : this.pendingBlocks.get(msg.block), state);
          if (state === undefined) {
            // It can't (it never should): start over, each block whole.
            this.send({ type: "block_patches" });
            break;
          }
        }
        if (b) {
          b.state = state;
          b.view.update(state);
          this.emit();
        } else {
          // Its state can arrive before the layout that has it.
          this.pendingBlocks.set(msg.block, state);
        }
        break;
      }
    }
  }

  /** M23: the fields that changed. Panes come and go with a new State;
   * a pane new to this client here (it became visible) goes the same
   * way. */
  private applyDelta(d: Delta) {
    const old = this.state;
    if (!old) return;
    const byId = new Map<PaneId, PaneInfo>(old.panes.map((p) => [p.id, p]));
    let added = false;
    for (const patch of d.panes ?? []) {
      const was = byId.get(patch.id);
      if (!was) added = true;
      byId.set(patch.id, { ...(was ?? {}), ...patch } as PaneInfo);
    }
    for (const id of d.gone ?? []) byId.delete(id);
    const state: State = {
      ...old,
      panes: [...byId.values()].sort((a, b) => a.id - b.id),
      machines: d.machines ?? old.machines,
      presence: d.presence ?? old.presence,
      notices: d.notices ?? old.notices,
    };
    if (added || d.gone?.length) return this.applyState(state, false);
    this.state = state;
    this.applyFollow();
    this.emit();
  }

  /** Bring panes and the local selection in line with the server. On a
   * new connection every known pane resumes from its offset. */
  private applyState(state: State, reconnect: boolean) {
    this.state = state;
    if (this.summary) {
      this.fixSelection();
      this.emit();
      return;
    }
    const attach: AttachPane[] = [];
    const created: PaneId[] = [];
    const live = new Set(state.panes.map((p) => p.id));
    for (const [id, entry] of this.panes) {
      if (!live.has(id)) {
        entry.view.dispose();
        this.panes.delete(id);
        this.parked.delete(id);
      }
    }
    for (const [id, entry] of this.blocks) {
      if (!live.has(id)) {
        entry.view.dispose();
        this.blocks.delete(id);
      }
    }
    for (const info of state.panes) {
      if (info.type !== "terminal") {
        if (!this.blocks.has(info.id)) {
          const view = makeBlockView(info.type, this, info.id);
          const pending = this.pendingBlocks.get(info.id);
          this.pendingBlocks.delete(info.id);
          if (pending !== undefined) view.update(pending);
          this.blocks.set(info.id, { view, state: pending ?? null });
          if (!reconnect) created.push(info.id);
        }
        continue;
      }
      let entry = this.panes.get(info.id);
      if (entry && entry.epoch !== info.epoch) {
        // A different stream (daemon restarted): our offset means nothing.
        entry.epoch = info.epoch;
        entry.offset = null;
        attach.push({ pane: info.id, offset: null });
      } else if (!entry) {
        entry = this.newPane(info.id, info.epoch);
        attach.push({ pane: info.id, offset: null });
        if (!reconnect) created.push(info.id);
      } else if (reconnect) {
        attach.push({ pane: info.id, offset: entry.offset });
      }
    }
    // Layout is the truth for sizes of visible panes.
    for (const t of state.tabs) {
      for (const [id, r] of t.layout.panes) {
        this.panes.get(id)?.view.resize(r.cols, r.rows);
        this.blocks.get(id)?.view.layout?.(r.cols, r.rows);
      }
    }
    this.fixSelection();
    this.applyFollow();
    // Show what we just made: a split's new pane, a new tab or session.
    if (created.length && Date.now() - this.lastMadeAt < 3000) {
      const tab = this.tabOfPane(created[0]);
      if (tab) {
        this.session = this.sessionOfTab(tab.id) ?? this.session;
        this.tab = tab.id;
        this.activePane.set(tab.id, created[0]);
      }
    }
    // A new connection's history comes for the tab on screen first; the
    // other terminals load behind it, or as soon as they're shown. On a
    // thin link, hidden ones wait until they're shown (Arugula #443).
    const thin = this.thin;
    const hidden = attach.filter((a) => !this.isShown(a.pane));
    const later = reconnect || thin ? hidden.filter((a) => a.offset === null) : [];
    const parked = thin ? hidden.filter((a) => a.offset !== null) : [];
    const now = attach.filter((a) => !later.includes(a) && !parked.includes(a));
    for (const a of attach) this.parked.delete(a.pane);
    for (const a of now) this.loadingBehind.delete(a.pane);
    for (const a of later) this.loadingBehind.add(a.pane);
    for (const a of parked) this.parked.add(a.pane);
    if (now.length) this.attachFirst(now);
    this.loadNextBehind();
    this.emit();
  }

  // ---- terminals loading behind the shown tab

  /** Terminals not asked for yet: each snapshot is written on this thread,
   * without yielding unless it's in pieces, so asked for at once they hold up
   * the page and the tab on screen waits its turn. */
  private loadingBehind = new Set<PaneId>();
  /** Snapshots asked for and not yet written: the next waits for these. */
  private snapshotsDue = new Set<PaneId>();
  private snapshotTimer: ReturnType<typeof setTimeout> | undefined;
  private nextBehindQueued = false;

  private isShown(pane: PaneId): boolean {
    return this.drawnAlone.has(pane) || (this.tab !== null && this.tabOfPane(pane)?.id === this.tab);
  }

  /** Panes drawn outside the tab on screen, each by how many hold it: the
   * Overview's Work level shows a card's panes from any tab (Arugula
   * #1289), so they stream as the tab's do, even on a thin link. */
  private drawnAlone = new Map<PaneId, number>();

  /** Draw `pane` though its tab isn't shown, until the answer is called. */
  drawAlone(pane: PaneId): () => void {
    this.drawnAlone.set(pane, (this.drawnAlone.get(pane) ?? 0) + 1);
    this.emit();
    let held = true;
    return () => {
      if (!held) return;
      held = false;
      const n = (this.drawnAlone.get(pane) ?? 1) - 1;
      if (n > 0) this.drawnAlone.set(pane, n);
      else this.drawnAlone.delete(pane);
      this.emit();
    };
  }

  /** Ask for panes, counting those that bring a snapshot. */
  private attachFirst(panes: AttachPane[]) {
    const due = panes.filter((a) => a.offset === null).map((a) => a.pane);
    for (const pane of due) this.snapshotsDue.add(pane);
    if (due.length) {
      clearTimeout(this.snapshotTimer);
      this.snapshotTimer = setTimeout(() => {
        this.snapshotsDue.clear();
        this.loadNextBehind();
      }, SNAPSHOT_WAIT_MS);
    }
    this.attach(panes);
  }

  /** A tab just shown doesn't wait its turn. */
  private attachShown() {
    this.settleHidden();
    if (!this.loadingBehind.size || !this.connected) return;
    const shown = [...this.loadingBehind].filter((pane) => this.isShown(pane));
    for (const pane of shown) this.loadingBehind.delete(pane);
    if (shown.length) this.attachFirst(shown.map((pane) => ({ pane, offset: null })));
  }

  // ---- hidden tabs on a thin link (Arugula #443)

  /** Terminals detached while hidden on a thin link, each still at the
   * offset it drew to. */
  private parked = new Set<PaneId>();

  /** On a thin link, detach the terminals of hidden tabs and resume those
   * shown again; on a link that isn't, resume them all. A resume asks for
   * the screen alone, as after a resync: the daemon replays a gap smaller
   * than the screen, and otherwise sends the screen, the scrollback kept
   * here under a rule. Attention needs no stream: the daemon reads it. */
  private settleHidden() {
    if (!this.connected || this.summary) return;
    const thin = this.thin;
    const view = this.tab === null ? undefined : this.tabView(this.tab);
    const shown = new Set([...(view ? paneIds(view) : []), ...this.drawnAlone.keys()]);
    const resume: AttachPane[] = [];
    for (const pane of this.parked) {
      if (thin && !shown.has(pane)) continue;
      this.parked.delete(pane);
      const offset = this.panes.get(pane)?.offset ?? null;
      resume.push({ pane, offset, history: offset === null ? undefined : 0 });
    }
    if (resume.length) this.attachFirst(resume);
    if (!thin) return;
    const detach: PaneId[] = [];
    for (const pane of this.panes.keys()) {
      if (this.parked.has(pane) || this.loadingBehind.has(pane) || shown.has(pane)) continue;
      this.parked.add(pane);
      this.snapshotsDue.delete(pane);
      detach.push(pane);
    }
    if (detach.length) this.send({ type: "detach", panes: detach });
  }

  /** One more terminal, when the last is written and the page is idle. On a
   * thin link they wait to be shown. */
  private loadNextBehind() {
    if (this.thin || this.nextBehindQueued || this.snapshotsDue.size || !this.loadingBehind.size) return;
    this.nextBehindQueued = true;
    whenIdle(() => {
      this.nextBehindQueued = false;
      if (!this.connected || this.closed || this.thin || this.snapshotsDue.size) return;
      const [pane] = this.loadingBehind;
      if (pane === undefined) return;
      this.loadingBehind.delete(pane);
      if (this.panes.has(pane)) this.attachFirst([{ pane, offset: null }]);
      else this.loadNextBehind();
    });
  }

  private snapshotWritten(pane: PaneId) {
    if (!this.snapshotsDue.delete(pane) || this.snapshotsDue.size) return;
    clearTimeout(this.snapshotTimer);
    this.loadNextBehind();
  }

  /** What a link in terminal output opens as: a PR or an issue block, or
   * null for a plain link. GitHub's, Forgejo's and GitLab's alike (they
   * left Labs at launch, native #523). */
  forgeLink(uri: string): "pr" | "issue" | null {
    return forgePr(uri) ? "pr" : forgeIssue(uri) ? "issue" : null;
  }

  /** A PR's or an issue's link from `pane` as a block beside it; false
   * when it isn't one (or isn't ours to open), for the browser to have. */
  openForgeLink(pane: PaneId, uri: string): boolean {
    if (this.state?.roles) return false;
    const what = this.forgeLink(uri);
    if (!what) return false;
    const failure = what === "pr" ? "couldn't open the pull request" : "couldn't open the issue";
    void this.openBlock({ type: "forge", config: { [what]: uri, dir: this.cwd(pane) ?? undefined }, split: pane, from_pane: pane }, failure);
    return true;
  }

  private newPane(id: PaneId, epoch: number): PaneEntry {
    // M36: a pull request's link (Forgejo's; M38: GitHub's; M39: a GitLab
    // merge request's) opens as a PR block beside the terminal (Shift: in
    // the browser, as any other link).
    // M37: an issue's link opens as an issue block.
    const view = new TerminalView((uri, e) => !e.shiftKey && this.openForgeLink(id, uri));
    const entry: PaneEntry = { view, epoch, offset: null, title: "" };
    view.onInput((data) => this.input(id, data));
    view.onTitle((t) => {
      entry.title = t;
      this.emit();
    });
    view.onFocus(() => this.setActive(id));
    view.onFiles((files) => void this.sendFiles(id, files));
    // Hints (./hints/attach): a path pasted, or files dragged over it.
    view.onOffered((what) => offered(id, what));
    // ./hints/marks: a command's mark.
    view.onMark(factChanged);
    this.panes.set(id, entry);
    return entry;
  }

  /** M70: files onto the pane's host, their paths pasted into it. */
  sendFiles(pane: PaneId, files: File[]): Promise<void> {
    if (!this.mayType(pane)) {
      this.toast("you can't type in this pane, so you can't paste files into it");
      return Promise.resolve();
    }
    return upload((m, p, b) => this.request(m, p, b), pane, files, this.panes.get(pane)?.view.chip);
  }

  /** M70: pick files (a phone's photos or camera too) for the pane. */
  async attachFiles(pane: PaneId) {
    const files = await pick();
    if (files.length) await this.sendFiles(pane, files);
  }

  /** The sessions the view shows (Arugula #1164): the shown project's,
   * every one on the daemon's own page. */
  shownSessions(): Session[] {
    const s = this.state;
    if (!s) return [];
    // A session placed nowhere is its machine owner's: yours when you own it.
    return s.sessions.filter((x) => inShown(x.project, !s.roles));
  }

  /** The panes of the sessions the view shows (Arugula #1347). */
  shownPanes(): PaneId[] {
    return this.shownSessions().flatMap((s) =>
      s.tabs.flatMap((t) => {
        const v = this.tabView(t);
        return v ? paneIds(v) : [];
      }),
    );
  }

  /** The view shows another project: show your last session in it here,
   * else its first, else none. */
  reselect() {
    const now = shownProject()?.id ?? null;
    if (now === this.shownIn) return;
    this.shownIn = now;
    this.fixSelection();
    this.emit();
  }

  private fixSelection() {
    const s = this.state;
    if (!s) return;
    this.restorePlace(s);
    const shown = this.shownSessions();
    if (!shown.some((x) => x.id === this.session)) {
      const last = this.shownIn === null ? null : lastSession(...this.lastKey(), this.shownIn);
      this.session = (shown.find((x) => x.id === last) ?? shown[0])?.id ?? null;
    }
    const tabs = s.sessions.find((x) => x.id === this.session)?.tabs ?? [];
    if (this.tab === null || !tabs.includes(this.tab)) this.tab = tabs[0] ?? null;
  }

  /** Attach panes, asking for no more history than a pane keeps and for
   * compressed snapshots. Only an attach brings a snapshot, so the latest
   * one says how to take it. */
  private attach(panes: AttachPane[]) {
    for (const p of panes) {
      const entry = this.panes.get(p.pane);
      if (entry) entry.resync = p.history === 0;
    }
    const capped = panes.map((p) => ({ ...p, history: p.history ?? SCROLLBACK }));
    this.send({ type: "attach", panes: capped, zstd: true, acks: true });
  }

  /** xterm has drawn `p` up to `end`: tell the daemon every so often, so it
   * holds output back while we're slow instead of letting it pile up. */
  private drew(pane: PaneId, p: PaneEntry, end: number) {
    if (this.panes.get(pane) !== p || end - (p.acked ?? 0) < ACK_EVERY) return;
    p.acked = end;
    this.send({ type: "ack", pane, offset: end });
  }

  private onFrame(buf: ArrayBuffer) {
    const f = decodeFrame(buf);
    const p = this.panes.get(f.pane);
    if (!p) return;
    if (f.kind === FrameKind.Snapshot || f.kind === FrameKind.SnapshotZstd) {
      const data = f.kind === FrameKind.SnapshotZstd ? decompress(f.data) : f.data;
      if (p.resync) p.view.skipGap();
      else p.view.reset();
      p.resync = false;
      const written = () => this.snapshotWritten(f.pane);
      // Whole where it shows, or the page would scroll through it; in
      // pieces behind, so the page stays responsive.
      if (this.isShown(f.pane)) p.view.write(data, written);
      else p.view.writeInPieces(data, written);
      p.offset = f.offset;
      // A snapshot isn't stream bytes: the daemon counts from its offset.
      p.acked = f.offset;
      return;
    }
    if (f.kind !== FrameKind.Output || p.offset === null) return;
    let data = f.data;
    if (f.offset > p.offset) {
      // A gap we can't fill: start over from a snapshot (once shown, if
      // it's parked).
      p.offset = null;
      if (!this.parked.has(f.pane)) this.attach([{ pane: f.pane, offset: null }]);
      return;
    }
    if (f.offset < p.offset) {
      const skip = p.offset - f.offset;
      if (skip >= data.length) return;
      data = data.subarray(skip);
    }
    const end = p.offset + data.length;
    p.view.write(data, () => this.drew(f.pane, p, end));
    p.offset = end;
  }
}

/** Run `fn` when the page has nothing better to do (Safari has only lately
 * had `requestIdleCallback`). */
function whenIdle(fn: () => void) {
  if (typeof requestIdleCallback === "function") requestIdleCallback(fn, { timeout: 250 });
  else setTimeout(fn, 16);
}

/** The session option that marks the session a daemon made on its first
 * start, until it's used (Arugula #2074). */
export const FIRST_START = "@first-start";

export function paneIds(tab: TabView): PaneId[] {
  const out: PaneId[] = [];
  const walk = (n: TabView["root"]) => {
    if (n.type === "pane") out.push(n.pane);
    else n.children.forEach((c) => walk(c.node));
  };
  walk(tab.root);
  return out;
}

/** What to call a tab: its name, else its active pane's title or folder. */

export { cleanTitle };

export function tabLabel(client: Client, tab: TabView): string {
  if (tab.name) return tab.name;
  const pane = client.active(tab.id);
  if (pane === undefined) return `@${tab.id}`;
  const title = client.title(pane);
  if (title) return title;
  const cwd = client.cwd(pane);
  return cwd ? cwd.split("/").filter(Boolean).pop() ?? "/" : `@${tab.id}`;
}

/** A link to a Forgejo issue (M37: `…/OWNER/REPO/issues/N`, GitHub's
 * too). */
export function forgeIssue(uri: string): boolean {
  try {
    const u = new URL(uri);
    return /^https?:$/.test(u.protocol) && /^\/(?:[^/]+\/)*[^/]+\/[^/]+\/issues\/\d+(?:\/|$)/.test(u.pathname);
  } catch {
    return false;
  }
}

/** A link to a pull request: Forgejo's (`…/OWNER/REPO/pulls/N`), GitHub's
 * (`OWNER/REPO/pull/N`, on github.com or an Enterprise host: M38), or a
 * GitLab merge request (`…/GROUP/[SUB/…]PROJECT/-/merge_requests/N`, M39). */
export function forgePr(uri: string): boolean {
  try {
    const u = new URL(uri);
    if (!/^https?:$/.test(u.protocol)) return false;
    if (/^\/[^/]+\/[^/]+\/pull\/\d+(?:\/|$)/.test(u.pathname)) return true;
    if (/^\/(?:[^/]+\/){2,}-\/merge_requests\/\d+(?:\/|$)/.test(u.pathname)) return true;
    return /^\/(?:[^/]+\/)*[^/]+\/[^/]+\/pulls\/\d+(?:\/|$|[?#])/.test(u.pathname + (u.search || ""));
  } catch {
    return false;
  }
}

/** Where a block state that's a patch (#713) starts its entries, or
 * `undefined` when it's whole. */
function patchAt(state: unknown): number | undefined {
  const at = (state as { entries_at?: unknown } | null)?.entries_at;
  return typeof at === "number" ? at : undefined;
}

type Windowed = { entries_from?: number; entries?: unknown[]; entries_at?: number };

/** `patch` on `old`, whole (`crates/proto/src/block_patch.rs`): the patch's
 * fields, and its entries after the ones `old` has before `entries_at`.
 * `undefined` when `old` doesn't have them. */
export function applyBlockPatch(old: unknown, patch: unknown): unknown {
  if (!old || typeof old !== "object") return undefined;
  const { entries_at: at = 0, ...rest } = patch as Windowed;
  const from = rest.entries_from ?? 0;
  const had = old as Windowed;
  const hadFrom = had.entries_from ?? 0;
  const hadEntries = had.entries ?? [];
  if (at > from && (hadFrom > from || hadFrom + hadEntries.length < at)) return undefined;
  const kept = at > from ? hadEntries.slice(from - hadFrom, at - hadFrom) : [];
  return { ...rest, entries: [...kept, ...(rest.entries ?? [])] };
}
