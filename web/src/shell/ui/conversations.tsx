// Your work (Arugula #1396): the Claude Code and Codex conversations on the
// daemon's machine (M33), from a terminal, the desktop app's Code tab, VS
// Code or Codex, grouped by repo (their folder) and newest first, three a
// repo until "N more". A row's first line is its first prompt, in the
// person's own words, and its second the last one. Each has one button:
// Continue here, a terminal pane in its folder running the person's own
// `claude --resume <id>` (or `codex resume <id>`), in a new tab named after
// it (no adapter to install); Go to pane when it's open here already. One
// that Claude Code or Codex runs in a terminal outside Arugula on this machine asks
// first ("Running in iTerm. Move here?"): *Move here* stops it there
// (SIGINT, then SIGTERM: the daemon's `move_here`, Arugula #1399, #2079) and
// continues it here; if it won't stop, the row says to quit it there. If
// its folder is gone, the row says so and offers to run it in home. `⋯` holds *Open as agent block* (stopped, its transcript
// as it grows) and *Fork here*; a Codex one has neither.
//
// `YourWork` is the one component: the owner's home on the daemon's page
// when no session is open (ui/app.tsx), the dialog the pane menu, the
// palette, the agent dialog and the phone's sheet open (`pickConversation`),
// and the Overview's (Arugula #1400, `on`). On a phone the dialog is a
// full-height sheet.
//
// On the Overview it lists the reader's own machines' (never a teammate's),
// each asked through the page's fleet, not control: none of them is "here",
// so Continue here and Move here run on its machine and a pane they open
// shows on its machine's page, as Open in Panes does. One open in a pane
// already is listed with Go to pane, which shows that pane there (#2078).
//
// With more than one host (#78), the dialog lists every host's, grouped by
// host and then repo: each host is asked over the fleet's connection (M25)
// at once and shows up as it answers. One that's asleep isn't woken to be
// asked, and one that doesn't answer in a few seconds says so. Opening one
// of another host's opens it on that host and shows it there. The page is
// this machine's.
//
// On the Overview a Cloud workspace of the reader's is one of their
// machines (Arugula #2208). A paused one's conversations are on its disk,
// so it isn't woken to be asked: it shows as a line with Wake it, and its
// list once it's back.
//
// The owner can fold it to one line, "Conversations (N)", and hide a
// folder from its `⋯` (Arugula #2135). Each machine keeps both for its
// owner (`conversations.view`), so every browser, phone and app that reaches
// it, the daemon's page and the Overview alike, shows it the same. A folder
// is a path on its machine; "Hidden (N)" at the end of the machine's list
// brings one back. The dialog never folds: it was opened to pick one.

import { OPS, opPath } from "../ops";
import type { ComponentChildren } from "preact";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "preact/hooks";
import type { ApiResponse, Client } from "../client";
import { directory } from "../hosts";
import type { ContinueConversationRequest, ContinueConversationResponse, ConversationsView, ConversationsViewRequest, OpenConversationRequest, OpenConversationResponse, PaneId } from "../../shared/proto";
import { getFleet } from "./hosts";
import type { Fleet } from "../fleet";
import { countView } from "../../shared/telemetry";
import { Time } from "../../shared/ui/time";
import type { AgentContext, Estimate } from "../blocks/agent-context";
import { Modal } from "../../shared/ui/modal";
import { PageHeader } from "../../shared/ui/page-header";
import { EmptyLine, EmptyState } from "../../shared/ui/block-states";
import { openMenu, type MenuItem } from "../../shared/ui/menu";
import { ChevronIcon, CloseIcon, IconButton, MoreIcon } from "../../shared/ui/icons";
import { useSubscribe } from "../../shared/ui/hooks";
import { homeOf, tilde } from "./home-path";
import { CloudAsleep, type Workspace } from "./cloud-asleep";
import { shownProject } from "../project-view";

export interface Conversation {
  id: string;
  cwd: string;
  cwd_exists: boolean;
  branch?: string;
  /** Whose it is: Codex's go on in a terminal pane, not an agent block. */
  agent?: "claude" | "codex";
  source: "terminal" | "desktop" | "vscode" | "codex" | "other";
  title: string;
  first_prompt?: string;
  last_prompt?: string;
  model?: string;
  updated_ms: number;
  forked_from?: string;
  archived: boolean;
  live?: { pid: number; pane?: PaneId; block?: PaneId; place: string; status: string; entrypoint?: string; terminal?: string };
  /** What it and its subagents cost at API list prices (#398), once the
   *  daemon has read it. */
  estimate?: Estimate;
  /** What Claude Code said of it from inside, live (#453). */
  context?: AgentContext;
  /** The agent block that has it open. */
  block: PaneId | null;
}

export interface ConversationsWhere {
  /** Split this block (desktop), else a new tab in `session`. */
  split?: PaneId;
  session?: number;
  /** Folders under this one first. */
  cwd?: string;
}

let open: { client: Client; where: ConversationsWhere; phone: boolean } | null = null;
const listeners = new Set<() => void>();
const changed = () => listeners.forEach((fn) => fn());

/** Show Your work as a dialog. */
export function pickConversation(client: Client, where: ConversationsWhere, phone = false) {
  countView("conversations");
  open = { client, where, phone };
  changed();
}

/** Your work from Go to… or the machine menu: beside the active pane,
 * in its folder first. */
export function openYourWork(client: Client) {
  const pane = client.active();
  pickConversation(client, pane === undefined ? { session: client.session ?? undefined } : { split: pane, cwd: client.cwd(pane) ?? undefined });
}

export function ConversationsLayer() {
  const [, setTick] = useState(0);
  useEffect(() => {
    const fn = () => setTick((t) => t + 1);
    listeners.add(fn);
    return () => {
      listeners.delete(fn);
    };
  }, []);
  if (!open) return null;
  const { client, where, phone } = open;
  const close = () => {
    open = null;
    changed();
  };
  return (
    <Modal bare close={close} label="Your work" class={phone ? "your-work-dialog phone" : "your-work-dialog"}>
      <YourWork client={client} where={where} phone={phone} done={close} everywhere />
    </Modal>
  );
}

/** Whether the owner's empty home is Your work. Under a test runner
 * (Playwright sets `navigator.webdriver`) it's the plain empty layout, as
 * Getting started and the hints keep quiet there; a spec that wants the
 * first screen as a person sees it opts in with `__arugulaFirstRun`. */
export function yourWorkHome(): boolean {
  return !navigator.webdriver || !!(window as { __arugulaFirstRun?: boolean }).__arugulaFirstRun;
}

/** The owner's machine holds nothing but the session its first start made,
 * one idle shell nobody has used: its home is Your work, not that shell
 * (Arugula #2074). Picking the session or its tab ends it
 * (`Client.selectSession`), as does a line entered in it, a second pane or a
 * second session. */
export function firstStartHome(client: Client): boolean {
  const state = client.state;
  if (!state || state.roles || !yourWorkHome() || shownProject()) return false;
  const shown = client.shownSessions();
  if (shown.length !== 1 || shown[0].tabs.length !== 1 || !client.firstStart(shown[0].id)) return false;
  return client.tabView(shown[0].tabs[0])?.root.type === "pane";
}

/** A folder's name: its repo, as people call it. */
function repoName(cwd: string): string {
  return cwd.replace(/[/\\]+$/, "").split(/[/\\]/).pop() || cwd || "(no folder)";
}

/** One host's conversations, or why there are none. */
interface HostConvs {
  host: string;
  /** Asked, no answer yet; answered; asleep (not asked); or away. */
  state: "reading" | "ok" | "asleep" | "away";
  list: Conversation[];
  note?: string;
  /** How its owner keeps Your work there (#2135), as it answered; `keeps`:
   * it answered so at all (an older daemon doesn't, and is never asked to
   * keep it, nor is one that won't list them for the reader). */
  keeps?: boolean;
  folded?: boolean;
  hidden?: string[];
}

/** How long a host gets to answer before it's shown as not answering. */
const HOST_MS = 5000;
/** How many of a repo's show before "N more". */
const PER_REPO = 3;

function within<T>(p: Promise<T>, ms: number): Promise<T> {
  return new Promise((resolve, reject) => {
    const t = setTimeout(() => reject(new Error("not answering")), ms);
    p.then(
      (v) => (clearTimeout(t), resolve(v)),
      (e) => (clearTimeout(t), reject(e)),
    );
  });
}

interface Repo {
  host: string;
  cwd: string;
  home: string | null;
  convs: Conversation[];
}

/** One host's repos and how it answered; `repos` by their newest
 * conversation, the one we came from first. */
interface HostView {
  h: HostConvs;
  repos: Repo[];
}

type Conv = { c: Conversation; host: string };

/** Where a conversation runs that isn't here, for people: the terminal
 * app the daemon named (iTerm, Ghostty…), else what it came from. */
export function elsewhere(c: Conversation): string {
  if (c.live?.terminal) return c.live.terminal;
  if (c.source === "desktop") return "the Claude desktop app";
  if (c.source === "vscode") return "VS Code";
  return "another terminal";
}

/** Your work on the Overview (Arugula #1400): the reader's own machines,
 * by name, asked through `fleet`; `show` opens a pane of one, `toast` says
 * what went wrong, and `counted` hears how many it lists (null while it
 * reads), a paused Cloud workspace to wake counting as one, so the page
 * knows whether it's empty. */
export interface YourWorkOn {
  fleet: Fleet;
  hosts: string[];
  show: (host: string, pane: PaneId) => void;
  toast: (text: string) => void;
  counted?: (n: number | null) => void;
  /** A Cloud workspace's, by its machine's name: what wakes its box (#2208). */
  workspaceOf?: (host: string) => Workspace | undefined;
  /** The page's pane head (its title and line); the fold's chevron goes at its end. */
  head?: ComponentChildren;
}

/** The machine's conversations as Your work: a page (`done` unset) or the
 * dialog's body (`done` closes it). `everywhere`: every host of a fleet's.
 * `on`: the Overview's, with no client of the page's own (`client` unset). */
export function YourWork({
  client,
  where = {},
  phone = false,
  done,
  everywhere = false,
  on,
}: {
  client?: Client;
  where?: ConversationsWhere;
  phone?: boolean;
  done?: () => void;
  everywhere?: boolean;
  on?: YourWorkOn;
}) {
  useSubscribe((fn) => directory.subscribe(fn));
  useSubscribe((fn) => on?.fleet.subscribe(fn) ?? (() => {}));
  const dialog = !!done;
  const [hosts, setHosts] = useState<HostConvs[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [sel, setSel] = useState(0);
  const [busy, setBusy] = useState(false);
  /** Repos shown in full, by `host:cwd`. */
  const [more, setMore] = useState<Set<string>>(new Set());
  /** Hosts whose "Hidden (N)" is open. */
  const [hiddenOpen, setHiddenOpen] = useState<Set<string>>(new Set());
  /** The conversation whose folder is gone, as Continue here found: offer home. */
  const [gone, setGone] = useState<{ id: string; host: string; cwd: string } | null>(null);
  /** The one Move here couldn't stop, and what the daemon said. */
  const [refused, setRefused] = useState<{ id: string; host: string; why: string } | null>(null);
  const input = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const loads = useRef(0);
  const close = () => done?.();

  // This page's host, and with a fleet the others (#78). On the Overview,
  // none is here: each of its machines is asked through the fleet.
  const fleet = on?.fleet ?? getFleet();
  const here = on ? "" : directory.current;
  const multi = on ? on.hosts.length > 1 : everywhere && !!fleet && fleet.list.length > 1;
  const toast = (text: string) => (on ? on.toast(text) : client!.toast(text));
  const show = (host: string, pane: PaneId) => (on ? on.show(host, pane) : fleet!.open(host, pane));
  // The Overview's machines as the fleet has them: one that connects is asked again.
  const states = on ? on.hosts.map((h) => `${h}:${fleet!.host(h)?.state ?? ""}`).join(" ") : "";

  const ask = (host: string, path: string): Promise<ApiResponse> =>
    host === here ? client!.request(OPS["conversations.list"].method, path) : fleet!.request(host, OPS["conversations.list"].method, path);

  const load = () => {
    const gen = ++loads.current;
    setError(null);
    const path = `${opPath("conversations.list")}?limit=1000`;
    const others = on ? on.hosts.flatMap((n) => fleet!.host(n) ?? []) : multi ? fleet!.list.filter((h) => h.name !== here) : [];
    const start: HostConvs[] = [
      ...(on ? [] : [{ host: here, state: "reading" as const, list: [] }]),
      ...others.map((h): HostConvs => {
        if (h.state === "asleep") return { host: h.name, state: "asleep", list: [], note: "asleep" };
        if (h.state === "capped") return { host: h.name, state: "away", list: [], note: "not live (too many machines)" };
        if (on && h.state !== "connected") return { host: h.name, state: "away", list: [], note: h.state };
        return { host: h.name, state: "reading", list: [] };
      }),
    ];
    // A reload keeps what's shown until the answer replaces it.
    setHosts((cur) => start.map((h) => (h.state === "reading" && cur?.find((x) => x.host === h.host && x.state === "ok")) || h));
    const set = (h: HostConvs) => gen === loads.current && setHosts((cur) => cur && cur.map((x) => (x.host === h.host ? h : x)));
    for (const h of start) {
      if (h.state !== "reading") continue;
      within(ask(h.host, path), HOST_MS)
        .then(async (res) => {
          if (!res.ok) throw new Error(`couldn't list them (${res.status})`);
          const got = await res.json<{ conversations: Conversation[]; folded?: boolean; hidden?: string[] }>();
          set({ host: h.host, state: "ok", list: got.conversations, keeps: typeof got.folded === "boolean", folded: !!got.folded, hidden: got.hidden ?? [] });
        })
        .catch((e: Error) => {
          if (!multi && !on && gen === loads.current) setError(e.message);
          const st = fleet?.host(h.host)?.state;
          const why = st === "stale" || st === "offline" ? `${st} · ${e.message}` : e.message;
          set({ host: h.host, state: "away", list: [], note: why });
        });
    }
  };
  useEffect(() => {
    load();
    // Coming back to the page: what's live may have changed.
    const back = () => document.visibilityState === "visible" && load();
    document.addEventListener("visibilitychange", back);
    return () => document.removeEventListener("visibilitychange", back);
  }, [here, states]);
  useLayoutEffect(() => {
    if (dialog && !phone) input.current?.focus();
  }, []);

  /** The pane it runs in, if that's one of its host's panes. */
  const inPane = (c: Conversation, host: string): boolean => {
    const p = c.live?.pane;
    if (p === undefined) return false;
    if (host === here) return !!client!.info(p);
    return !!fleet?.panes.some((x) => x.host === host && x.id === p && !x.stale);
  };
  /** Open here already: in a pane or an agent block. */
  const openHere = (c: Conversation, host: string) => c.block !== null || inPane(c, host);
  // Each host's repos by their newest conversation; this host first, and
  // in it the folder we came from.
  const view: HostView[] = useMemo(() => {
    if (!hosts) return [];
    const words = query.toLowerCase().split(/\s+/).filter(Boolean);
    return hosts.map((h) => {
      const home = homeOf(h.list.map((c) => c.cwd));
      const hits = h.list.filter((c) => {
        const hay = `${c.title} ${c.first_prompt ?? ""} ${c.last_prompt ?? ""} ${c.cwd}`.toLowerCase();
        return words.every((w) => hay.includes(w));
      });
      const groups = new Map<string, Conversation[]>();
      const hidden = new Set(h.hidden ?? []);
      for (const c of [...hits].sort((a, b) => b.updated_ms - a.updated_ms)) {
        if (hidden.has(c.cwd)) continue;
        const g = groups.get(c.cwd) ?? [];
        g.push(c);
        groups.set(c.cwd, g);
      }
      const cwd = h.host === here ? where.cwd : undefined;
      const near = (a: string) => (cwd && (cwd === a || cwd.startsWith(a + "/") || a.startsWith(cwd + "/")) ? 1 : 0);
      const order = [...groups.keys()].sort((a, b) => {
        if (near(a) !== near(b)) return near(b) - near(a);
        return groups.get(b)![0].updated_ms - groups.get(a)![0].updated_ms;
      });
      return { h, repos: order.map((f) => ({ host: h.host, cwd: f, home, convs: groups.get(f)! })) };
    });
  }, [hosts, query, where.cwd, here]);
  /** A repo's rows as shown: three, or all of them once asked, or while searching. */
  const shown = (r: Repo) => (query || more.has(`${r.host}:${r.cwd}`) ? r.convs : r.convs.slice(0, PER_REPO));
  const convs: Conv[] = view.flatMap((v) => v.repos.flatMap((r) => shown(r).map((c) => ({ c, host: r.host }))));
  const reading = !!hosts && hosts.some((h) => h.state === "reading");
  const total = hosts?.reduce((n, h) => n + h.list.length, 0) ?? 0;
  const listed = view.reduce((n, v) => n + v.repos.reduce((m, r) => m + r.convs.length, 0), 0);
  const hiddenCount = hosts?.reduce((n, h) => n + (h.hidden?.length ?? 0), 0) ?? 0;
  /** A paused Cloud workspace of the reader's, shown as a line to wake (#2208). */
  const napping = (h: HostConvs) => (h.state === "asleep" && on?.workspaceOf?.(h.host)) || undefined;
  const naps = hosts?.filter(napping).length ?? 0;
  // Hidden folders count too: "Hidden (N)" is how they come back; and a box to wake.
  const counted = !hosts || (reading && listed === 0) ? null : listed + hiddenCount + naps;
  useEffect(() => on?.counted?.(counted), [counted]);
  // Folded when its machine says so; on the Overview, when any of them does.
  const folded = !dialog && !!hosts?.some((h) => h.state === "ok" && h.folded);
  const keeps = (h: HostConvs) => h.state === "ok" && !!h.keeps;

  /** Keep a change to how Your work is kept on `host` (#2135); shown at
   * once, and put back as the machine has it if it can't keep it. */
  const keep = async (host: string, req: ConversationsViewRequest, now: (h: HostConvs) => HostConvs) => {
    setHosts((cur) => cur && cur.map((h) => (h.host === host ? now(h) : h)));
    const op = OPS["conversations.view"];
    try {
      const res = await within(host === here ? client!.request(op.method, opPath("conversations.view"), req) : fleet!.request(host, op.method, opPath("conversations.view"), req), HOST_MS);
      if (!res.ok) throw new Error(`${res.status}`);
      const v = await res.json<ConversationsView>();
      setHosts((cur) => cur && cur.map((h) => (h.host === host ? { ...h, folded: v.folded, hidden: v.hidden } : h)));
    } catch (e) {
      toast(`couldn't keep that on ${host || "this machine"}: ${(e as Error).message}`);
      load();
    }
  };
  /** Fold or open it on every machine it lists that keeps it. */
  const fold = (f: boolean) => {
    for (const h of hosts ?? []) if (keeps(h)) void keep(h.host, { folded: f }, (x) => ({ ...x, folded: f }));
  };
  const hide = (host: string, cwd: string) => void keep(host, { hide: cwd }, (h) => ({ ...h, hidden: [...(h.hidden ?? []).filter((x) => x !== cwd), cwd] }));
  const unhide = (host: string, cwd: string) => void keep(host, { show: cwd }, (h) => ({ ...h, hidden: (h.hidden ?? []).filter((x) => x !== cwd) }));

  useEffect(() => {
    if (sel >= convs.length && convs.length > 0) setSel(convs.length - 1);
  }, [convs.length]);
  useEffect(() => {
    listRef.current?.querySelector(".yw-row.selected")?.scrollIntoView({ block: "nearest" });
  }, [sel]);

  /** Running somewhere Arugula doesn't show: another terminal, the desktop app. */
  const runsElsewhere = (c: Conversation, host: string) => !!c.live && !openHere(c, host);
  /** Running at a terminal outside Arugula on this machine: Move here can
   * stop it there and go on with it here. Never another host's, but on the
   * Overview any of the reader's own: it goes on in a pane on that machine. */
  const movable = (c: Conversation, host: string): boolean =>
    (host === here || !!on) && c.live?.entrypoint === "cli" && runsElsewhere(c, host);

  /** Continue here: where it's open already, else `claude --resume` in a
   * terminal pane on its host. `home`: its folder is gone, run it there.
   * `move`: it's running in another terminal, stop it there first (the
   * person said yes to Move here). */
  const goOn = async (c: Conversation, host: string, home = false, move = false) => {
    if (busy) return;
    // Running elsewhere: only Move here's button stops it.
    if (runsElsewhere(c, host) && !move) return;
    const there = host !== here && fleet;
    if (openHere(c, host)) {
      const p = c.block ?? c.live!.pane!;
      if (there) show(host, p);
      else client!.focusPane(p);
      close();
      return;
    }
    setBusy(true);
    try {
      let v: ContinueConversationResponse | null;
      setRefused(null);
      if (there) {
        // Moving waits for it to stop there, which takes as long as it takes.
        const asked = fleet.request(host, OPS["conversation.continue"].method, opPath("conversation.continue"), { id: c.id, home, ...(move ? { move_here: true } : {}) } satisfies ContinueConversationRequest);
        const res = await (move ? asked : within(asked, HOST_MS));
        const body = await res.json<Partial<ContinueConversationResponse> & { error?: string }>().catch(() => null);
        v = res.ok && typeof body?.conversation === "string" ? (body as ContinueConversationResponse) : null;
        const why = body?.error ?? `couldn't continue it on ${host} (${res.status})`;
        if (!v && res.status === 409) setRefused({ id: c.id, host, why });
        else if (!v) toast(why);
      } else {
        v = await client!.continueConversation({
          id: c.id,
          home,
          move,
          from: where.split,
          session: where.session,
          refused: (why) => setRefused({ id: c.id, host, why }),
        });
      }
      // Moving refused: it's still running there; show it as it is.
      if (!v && move) load();
      if (!v) return;
      if (v.pane == null) {
        if (v.folder_gone) setGone({ id: c.id, host, cwd: v.cwd });
        return;
      }
      if (there) show(host, v.pane);
      close();
    } catch (e) {
      toast(`couldn't continue it on ${host}: ${(e as Error).message}`);
    } finally {
      setBusy(false);
    }
  };

  /** As an agent block (`then` unset), or forked into one. */
  const asBlock = async (c: Conversation, host: string, then?: "fork") => {
    if (busy) return;
    if (host !== here && fleet) return asBlockThere(c, host, then);
    if (c.block !== null && !then) {
      client!.focusPane(c.block);
      close();
      return;
    }
    setBusy(true);
    const block = await client!.openConversation({ id: c.id, then, split: where.split, session: where.session });
    setBusy(false);
    if (block === null) return;
    close();
  };

  // Another host's: opened there (its first session, a tab of its own),
  // then shown there, as the swarm opens a pane on its host.
  const asBlockThere = async (c: Conversation, host: string, then?: "fork") => {
    const f = fleet!;
    if (!then && c.block !== null) {
      show(host, c.block);
      close();
      return;
    }
    setBusy(true);
    try {
      const res = await within(f.request(host, OPS["conversation.open"].method, opPath("conversation.open"), { id: c.id, then: then ?? null } satisfies OpenConversationRequest), HOST_MS);
      const v = await res.json<Partial<OpenConversationResponse>>().catch(() => null);
      if (!res.ok || typeof v?.block !== "number") {
        toast(v?.error ?? `couldn't open it on ${host} (${res.status})`);
        return;
      }
      if (v.error) toast(v.error);
      show(host, v.block);
      close();
    } catch (e) {
      toast(`couldn't open it on ${host}: ${(e as Error).message}`);
    } finally {
      setBusy(false);
    }
  };

  /** The row's one button. */
  const act = (r: Conv) => {
    const move = movable(r.c, r.host);
    if (gone?.id === r.c.id && gone.host === r.host) return void goOn(r.c, r.host, true, move);
    void goOn(r.c, r.host, false, move);
  };

  const menu = (e: MouseEvent, r: Conv) => {
    const { c, host } = r;
    const items: MenuItem[] = [];
    if (!c.live && c.block === null) items.push({ label: "Open as agent block", hint: "Stopped, showing its transcript", run: () => void asBlock(c, host) });
    items.push({ label: "Fork here", hint: "A new conversation from this point; the original stays as it was", attrs: { "data-fork-here": "" }, run: () => void asBlock(c, host, "fork") });
    openMenu(e, items, e.currentTarget as HTMLElement);
  };

  const onKey = (e: KeyboardEvent) => {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      setSel((s) => Math.min(convs.length - 1, s + 1));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setSel((s) => Math.max(0, s - 1));
    } else if (e.key === "Enter" && !(e.target as Element).closest?.("button")) {
      e.preventDefault();
      const r = convs[sel];
      if (r) act(r);
    }
  };

  const title = dialog ? null : "Your work";
  const sub = `Claude Code and Codex conversations on ${multi ? "your machines" : (on ? on.hosts[0] : here) || "this machine"}, newest first.`;
  let i = -1;
  const list = (
    <div class="yw-list" ref={listRef} role="listbox" aria-label="Your work" tabIndex={dialog ? -1 : 0} onKeyDown={dialog ? undefined : onKey}>
      {!multi && !on && !hosts?.[0]?.list.length && reading && !error && <EmptyLine role="status">Reading…</EmptyLine>}
      {!multi && !on && hosts && !reading && !error && total === 0 && (
        <EmptyState
          where={dialog ? "pane" : "page"}
          title="No conversations yet."
          why={`When you use Claude Code or Codex on ${here || "this machine"}, each conversation shows here by its repo, ready to continue.`}
          action={
            !dialog && (
              <button class="primary" data-your-work-new disabled={!client!.connected} onClick={() => client!.intent({ op: "new_session", name: null, from_pane: null })}>
                New terminal
              </button>
            )
          }
          data-your-work-empty
        />
      )}
      {!multi && hosts && !reading && total > 0 && convs.length === 0 && (query || (!on && !hiddenCount)) && (
        <EmptyLine clear={() => setQuery("")}>Nothing matches.</EmptyLine>
      )}
      {view.map(({ h, repos }) => (
        <div key={h.host} class="yw-host" data-host={h.host}>
          {multi && (
            <div class={`yw-host-head ${h.state}`} data-host-head={h.host}>
              <span class="yw-host-name">{h.host}</span>
              <span class="yw-host-state">{h.state === "reading" ? "reading…" : h.state === "ok" ? `${h.list.length} conversation${h.list.length === 1 ? "" : "s"}` : (h.note ?? "")}</span>
            </div>
          )}
          {repos.map((r) => {
            const rows = shown(r);
            const left = r.convs.length - rows.length;
            const branch = r.convs.find((c) => c.branch)?.branch;
            return (
              <section key={`${r.host}:${r.cwd}`} class="yw-repo" data-repo={r.cwd}>
                <div class="yw-repo-head" title={r.cwd}>
                  <b class="yw-repo-name">{repoName(r.cwd)}</b>
                  <span class="yw-mono">{tilde(r.cwd, r.home)}</span>
                  {branch && <span class="yw-mono">⎇ {branch}</span>}
                  {keeps(h) && (
                    <IconButton
                      label="More"
                      class="secondary sq small yw-repo-tools"
                      aria-haspopup="menu"
                      data-folder-more
                      onClick={(e: MouseEvent) => openMenu(e, [{ label: "Hide this folder", attrs: { "data-hide-folder": "" }, run: () => hide(r.host, r.cwd) }], e.currentTarget as HTMLElement)}
                    >
                      <MoreIcon size="sm" />
                    </IconButton>
                  )}
                </div>
                <ul class="yw-rows">
                  {rows.map((c) => {
                    i += 1;
                    const n = i;
                    const row = { c, host: r.host };
                    const isSel = n === sel;
                    const isGone = gone?.id === c.id && gone.host === r.host;
                    const move = movable(c, r.host);
                    // Running where it can't be moved from (another host's,
                    // Codex, the desktop app): go on there, or fork it.
                    const stuck = runsElsewhere(c, r.host) && !move;
                    const no = refused?.id === c.id && refused.host === r.host ? refused : null;
                    const label = isGone ? "Run it in home" : openHere(c, r.host) ? "Go to pane" : move ? "Move here" : "Continue here";
                    const codex = c.agent === "codex";
                    return (
                      <li
                        key={`${r.host}:${c.id}`}
                        role="option"
                        aria-selected={isSel}
                        class={`yw-row${isSel ? " selected" : ""}`}
                        data-conversation={c.id}
                        data-host={r.host}
                        onClick={() => setSel(n)}
                        onDblClick={() => act(row)}
                      >
                        <span class="yw-first" title={c.first_prompt ?? c.title}>
                          {c.first_prompt ?? c.title}
                        </span>
                        {no ? (
                          <span class="yw-last ask" data-move-refused>
                            {no.why}
                          </span>
                        ) : move && isSel && !isGone ? (
                          <span class="yw-last ask" data-move-ask>
                            Running in {elsewhere(c)}. Move here?
                          </span>
                        ) : (
                          <span class="yw-last" data-folder-gone={isGone ? true : undefined}>
                            {isGone ? `${gone!.cwd} is gone. Run it in your home folder instead?` : (c.last_prompt ?? "")}
                          </span>
                        )}
                        <span class="yw-meta">
                          {(c.live || c.block !== null) && (
                            <span class="yw-live" data-live>
                              ● {openHere(c, r.host) ? (on ? "in a pane" : "in a pane here") : `running in ${elsewhere(c)}`}
                            </span>
                          )}
                          <span class="yw-tool">{codex ? "Codex" : "Claude Code"}</span>
                          <Time class="yw-when" at={Math.min(c.updated_ms, Date.now())} />
                          <span class="yw-acts">
                            <button
                              class="primary small"
                              data-continue-here={label === "Continue here" ? true : undefined}
                              data-continue-home={isGone ? true : undefined}
                              data-go-to-pane={label === "Go to pane" ? true : undefined}
                              data-move-here={label === "Move here" ? true : undefined}
                              disabled={busy || stuck}
                              title={
                                stuck
                                  ? `It's running in ${elsewhere(c)}: go on there${codex ? "" : ", or fork it"}`
                                  : move
                                    ? "Stop it there (gently, as Ctrl-C would) and continue it here"
                                    : label === "Continue here"
                                      ? `Your own ${codex ? "codex resume" : "claude --resume"}, in a terminal pane in its folder`
                                      : undefined
                              }
                              onClick={(e) => {
                                e.stopPropagation();
                                setSel(n);
                                act(row);
                              }}
                            >
                              {label}
                            </button>
                            {!codex && (
                              <IconButton
                                label="More"
                                class="secondary sq small"
                                aria-haspopup="menu"
                                data-conv-more
                                disabled={busy}
                                onClick={(e: MouseEvent) => {
                                  e.stopPropagation();
                                  setSel(n);
                                  menu(e, row);
                                }}
                              >
                                <MoreIcon size="sm" />
                              </IconButton>
                            )}
                          </span>
                        </span>
                      </li>
                    );
                  })}
                </ul>
                {left > 0 && (
                  <button class="yw-more" data-repo-more onClick={() => setMore((m) => new Set(m).add(`${r.host}:${r.cwd}`))}>
                    {left} more in {repoName(r.cwd)}
                  </button>
                )}
              </section>
            );
          })}
          {napping(h) && <CloudAsleep name={h.host} workspace={napping(h)} tag="yw" />}
          {!!h.hidden?.length && (
            <div class="yw-hidden" data-hidden-folders={h.host}>
              <button
                class="yw-more"
                aria-expanded={hiddenOpen.has(h.host)}
                data-hidden-toggle
                onClick={() =>
                  setHiddenOpen((s) => {
                    const n = new Set(s);
                    if (!n.delete(h.host)) n.add(h.host);
                    return n;
                  })
                }
              >
                <ChevronIcon open={hiddenOpen.has(h.host)} /> Hidden ({h.hidden.length})
              </button>
              {hiddenOpen.has(h.host) && (
                <ul class="yw-rows">
                  {h.hidden.map((cwd) => (
                    <li key={cwd} class="yw-repo-head" title={cwd} data-hidden-folder={cwd}>
                      <b class="yw-repo-name">{repoName(cwd)}</b>
                      <span class="yw-mono">{tilde(cwd, homeOf(h.list.map((c) => c.cwd)))}</span>
                      <button class="secondary small yw-repo-tools" data-show-folder onClick={() => unhide(h.host, cwd)}>
                        Show
                      </button>
                    </li>
                  ))}
                </ul>
              )}
            </div>
          )}
        </div>
      ))}
      {error && <p class="error yw-error">{error}</p>}
    </div>
  );
  // Folded (#2135): one line, the whole of it opens it again.
  const unfold = (
    <button type="button" class={on ? "ov-head k-needs-fold" : "yw-more yw-fold"} aria-expanded={false} data-yw-unfold onClick={() => fold(false)}>
      <ChevronIcon open={false} />
      {on ? <h2>Conversations ({listed})</h2> : <b class="yw-repo-name">Conversations ({listed})</b>}
    </button>
  );
  const foldButton = !!hosts?.some(keeps) && (
    <IconButton label="Fold" class={on ? "secondary sq small k-needs-end" : "secondary sq small"} aria-expanded data-yw-fold onClick={() => fold(true)}>
      <ChevronIcon open />
    </IconButton>
  );
  const cls = dialog ? "your-work in-dialog" : on ? "your-work on-overview" : phone ? "your-work page phone" : "your-work page";
  if (folded)
    return (
      <div class={`${cls} folded`} data-your-work data-your-work-folded>
        {unfold}
      </div>
    );
  return (
    <div class={cls} data-your-work onKeyDown={dialog ? onKey : undefined}>
      {/* The Overview heads it with its own pane head, the fold at its end. */}
      {on ? (
        on.head && (
          <header class="ov-head">
            {on.head}
            {foldButton}
          </header>
        )
      ) : dialog ? (
        <div class="yw-dialog-head">
          <h2>Your work</h2>
          <span class="yw-sub">{sub}</span>
          {/* A phone has no Escape: × closes it. */}
          <IconButton label="Close" title="Close" class="yw-close" data-your-work-close onClick={close}>
            <CloseIcon size="md" />
          </IconButton>
          <input
            ref={input}
            class="yw-filter"
            placeholder="Search prompts and folders"
            aria-label="Search prompts and folders"
            value={query}
            autocomplete="off"
            autocapitalize="off"
            spellcheck={false}
            onInput={(e) => {
              setQuery(e.currentTarget.value);
              setSel(0);
            }}
          />
        </div>
      ) : (
        <PageHeader title={title} sub={sub} actions={foldButton} />
      )}
      {list}
    </div>
  );
}
