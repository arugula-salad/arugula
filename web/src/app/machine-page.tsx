// The machines inside the app (Arugula #989): the shell's machine page,
// unchanged but for the shell's rail (the app's is beside it), and Swarm,
// at the project's `/machines…` places. One `Machines` for the page, made
// the first time one of these is shown: a client for the machine shown and
// a summaries-only fleet of every machine, over the app's session (or, on
// a daemon's own page, the daemon's hosts).

import "../shell/shell-chrome.css";
import "../shell/pane-chrome.css";
import "../shell/interaction-chrome.css";
import "../shell/block-chrome.css";
import "../shell/phone-sheet.css";
import "../shell/phone-machines.css";
import "../shell/settings-page.css";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import type { MachineAt } from "../shared/machine-paths";
import { PlatformApiContext } from "../shared/platform-api";
import { useSubscribe } from "../shared/ui/hooks";
import { directory } from "../shell/hosts";
import { followSource, Machines } from "../shell/machines";
import { shellPlatformApi } from "../shell/platform-api";
import { AgentDialogLayer, startAgent } from "../shell/ui/agent-dialog";
import { ClaudeSignInLayer, signInWithClaude } from "../shell/ui/claude-signin";
import { measureCell, type Cell } from "../shell/ui/cells";
import { installKeys } from "../shell/ui/keys";
import { MachineView, OldLinkLanding } from "../shell/views";
import { names } from "../platform/links";
import { session as platform } from "../platform/session";
import { current, go, pathOf } from "../platform/router";
import type { FleetHost } from "../shell/fleet";
import type { AppSession } from "./session";
import type { Client } from "../shell/client";
import { OPS, opPath } from "../shell/ops";
import type { DocLinkUrl, DocMoveRequest, DocOpened, DocOpenRequest, DocRow } from "../shared/proto.gen";
import { startShell, typeIn } from "./new-shell";
import { isKeptStep, notePane } from "../platform/places-kept";
import { popOutIn } from "../shell/ui/panes/pop-out";
import { MachinesList } from "./machines-list";
import { sessionName, yours } from "./needs";
import { kindOf } from "../shell/fleet-model";
import { cleanTitle } from "../shared/titles";
import type { MachinePanes } from "../shared/platform-api";
import { newSessionsIn } from "../shell/new-session";
import { projectRef } from "../shell/ui/session-project";
import { inShown, projectOf, showProject } from "../shell/project-view";

export interface Booted {
  machines: Machines;
  cell: Cell;
  /** Arugula #1658: a machine's page is shown until the call it returns:
   * the shown machine's client dials (and wakes a hosted machine) now. */
  show(): () => void;
}

let booted: Promise<Booted> | null = null;
/** The machines, once booted: what `panes` reads. */
let up: Booted | null = null;

/** The page's machines, made once. */
export function boot(session: AppSession | null): Promise<Booted> {
  return (booted ??= (async () => {
    // The route names the machine shown, not `?machine=`.
    directory.keepsAddress = false;
    popOutIn.app = true;
    if (session) {
      followSource(session);
      session.start();
      await answered(session);
    }
    const machines = new Machines(session);
    // Arugula #1658: the shown machine's client dials only while a
    // machine's page shows it. A page that only lists machines (the
    // Overview, Machines' list, the panel) has the fleet's summary link to
    // each: no second link beside it, and no hosted machine woken.
    let showing = 0;
    // With a session, only a machine's own client connects: until the
    // list comes, the client is a stand-in on this page's origin.
    const ours = () => !session || !!machines.client.e2e;
    const connect = () => {
      if (showing && ours()) machines.client.connect();
    };
    const show = () => {
      showing++;
      // Shown: dialed now, woken if it's a hosted machine asleep, even if
      // it was away (as a pick, Arugula #1647).
      if (ours()) machines.client.wake();
      return () => void showing--;
    };
    machines.startFleet();
    machines.onSwap(connect);
    machines.followDirectory();
    connect();
    // A pane opened from Swarm (or a card) shows on its machine's page, in
    // the project of the page it was opened from: Swarm stays where it is
    // (`leave` below), so Back from the pane comes back to it.
    const opened = machines.fleet.onOpen;
    machines.fleet.onOpen = (host, pane, ...rest) => {
      opened?.(host, pane, ...rest);
      const r = current();
      if (r.page === "machines") go(paneAt(r.project, host, pane));
    };
    // For end-to-end tests, as the shell's page has `window.__arugula`.
    Object.assign(window, {
      __app: {
        get client() {
          return machines.client;
        },
        get fleet() {
          return machines.fleet;
        },
        text: (pane: number) => machines.client.panes.get(pane)?.view.text() ?? "",
        /** A machine's page shown, for a spec that drives the shown
         * machine's client from a page that only lists machines. */
        show,
      },
    });
    // The visible height excludes a phone's on-screen keyboard, so the
    // key bar sits just above it.
    const vv = window.visualViewport;
    const fit = () => document.documentElement.style.setProperty("--app-height", `${vv?.height ?? innerHeight}px`);
    vv?.addEventListener("resize", fit);
    fit();
    up = { machines, cell: await measureCell(), show };
    return up;
  })());
}

/** The machines booted as for their own places, calling `fn` as they and
 * their panes change (`PlatformApi.machineDocs`' watch). */
export function watchMachines(session: AppSession | null, fn: () => void): () => void {
  let off: (() => void) | null = null;
  let live = true;
  void boot(session).then(({ machines }) => {
    if (!live) return;
    const offs = [machines.fleet.subscribe(fn), directory.subscribe(fn), session?.subscribe(fn) ?? (() => {})];
    off = () => offs.forEach((o) => o());
    fn();
  });
  return () => {
    live = false;
    off?.();
  };
}

/** A machine by control's id. On a daemon's own page (no session) its
 * hosts carry no ids: the page's own daemon stands in, as `openPane` does. */
function hostById(id: string, session: AppSession | null): FleetHost | undefined {
  const fleet = up?.machines.fleet;
  return fleet?.hostById(id) ?? (session ? undefined : fleet?.list.find((h) => h.name === directory.home));
}

/** Whether the reader's own machine `id` answers now, so it can be asked
 * to move its Docs (`PlatformApi.machineDocs`). */
export function docsHere(id: string, session: AppSession | null): boolean {
  const h = hostById(id, session);
  return !!h && !h.owner && h.state === "connected";
}

/** Whether pane `pane` of machine `id` is in the fleet and the reader's
 * own, as the Overview's peek tells it (`PlatformApi.ownPane`). */
export function paneHere(id: string, pane: number, session: AppSession | null): boolean {
  const fleet = up?.machines.fleet;
  const h = hostById(id, session);
  const p = h && fleet?.panes.find((x) => x.host === h.name && x.id === pane && !x.stale);
  return !!p && yours(fleet!, p);
}

/** Ask machine `id` to give its Doc `doc` to `project` (its `doc move`):
 * null once it has, else why not. */
export async function moveDoc(id: string, doc: string, project: string, session: AppSession | null): Promise<string | null> {
  const h = hostById(id, session);
  if (!h || !up) return "that machine isn't reached from here";
  try {
    const res = await up.machines.fleet.request(h.name, OPS["doc.move"].method, opPath("doc.move", { id: doc }), { project } satisfies DocMoveRequest);
    if (res.ok) return null;
    return (await res.json<{ error?: string }>().catch(() => null))?.error ?? `HTTP ${res.status}`;
  } catch (e) {
    return (e as Error).message;
  }
}

/** Ask the reader's own machine `id`, which must answer now, for `op`:
 * its answer, or its `{error}` thrown. */
async function ask<T>(id: string, session: AppSession | null, op: keyof typeof OPS, path: string, body?: unknown): Promise<T> {
  const h = hostById(id, session);
  if (!h || !up || h.owner || h.state !== "connected") throw new Error("its machine is offline");
  const res = await up.machines.fleet.request(h.name, OPS[op].method, path, body);
  const v = await res.json<T & { error?: string }>().catch(() => null);
  if (!res.ok || !v) throw new Error(v?.error ?? `${h.name} said ${res.status}`);
  return v;
}

/** What machine `id`'s Docs shared by link are titled, by link id
 * (`PlatformApi.docLinks`, Arugula #1315). */
export async function linkTitles(id: string, session: AppSession | null): Promise<Map<string, string>> {
  const docs = await ask<DocRow[]>(id, session, "docs.list", opPath("docs.list"));
  return new Map((Array.isArray(docs) ? docs : []).flatMap((d) => (d.shared?.link ? [[d.shared.link, d.title] as const] : [])));
}

/** A link's URL, key and all, from the machine that shared it. */
export async function linkUrl(id: string, link: string, session: AppSession | null): Promise<string> {
  const v = await ask<Partial<DocLinkUrl>>(id, session, "doc_link.get", opPath("doc_link.get", { id: link }));
  if (!v.url) throw new Error("it has no link");
  return v.url;
}

/** The pane machine `id` opens a link's Doc in. */
export async function openLink(id: string, link: string, session: AppSession | null): Promise<number> {
  const v = await ask<Partial<DocOpened>>(id, session, "doc.open", opPath("doc.open"), { link } satisfies DocOpenRequest);
  if (typeof v.pane !== "number") throw new Error("it opened none");
  return v.pane;
}

/** Open machine `id`'s Doc `doc` there, and go to its pane (a Doc on a place's pane, Arugula #1649): null once it has, else why not. */
export async function openDoc(id: string, doc: string, session: AppSession | null): Promise<string | null> {
  try {
    const v = await ask<Partial<DocOpened>>(id, session, "doc.open", opPath("doc.open"), { id: doc } satisfies DocOpenRequest);
    if (typeof v.pane !== "number") return "it opened none";
    go(pathOf({ page: "find", what: "machines", at: { at: "machine", machine: id, pane: v.pane } }, names));
    return null;
  } catch (e) {
    return (e as Error).message;
  }
}

/** Whether machine `id` took a link down itself (clearing its Doc's block). */
export async function unshareLink(id: string, link: string, session: AppSession | null): Promise<boolean> {
  const h = hostById(id, session);
  if (!h || !up || h.owner || h.state !== "connected") return false;
  const res = await up.machines.fleet.request(h.name, OPS["doc_link.delete"].method, opPath("doc_link.delete", { id: link }));
  return res.ok;
}

/** The reader's own machines that answer, and their panes (Open anything, Arugula #1602): a shell or an agent to show in a place. */
export function machinePanes(): MachinePanes[] {
  const fleet = up?.machines.fleet;
  if (!fleet) return [];
  return fleet.list.flatMap((h) =>
    h.id && !h.owner && h.state === "connected"
      ? [{ machine: h.id, name: h.name, panes: fleet.panes.filter((p) => p.host === h.name && !p.stale).map((p) => ({ pane: p.id, title: cleanTitle(p.info.title ?? "") || sessionName(p), agent: kindOf(p) === "agent", last: p.info.activity?.last_ms ?? 0 })) }]
      : [],
  );
}

/** A new shell on the reader's own machine `id`: its pane, marked as
 * `place`'s when it's started for one, with `typed` typed in, not run
 * (Arugula #2365), when it's given. */
export async function newShell(id: string, session: AppSession | null, place?: string, typed?: string): Promise<number> {
  const h = hostById(id, session);
  if (!h || !up || h.owner || h.state !== "connected") throw new Error("its machine is offline");
  const fleet = up.machines.fleet;
  const ask = (method: string, path: string, body: unknown) => fleet.request(h.name, method, path, body);
  const pane = await startShell(h.name, ask);
  if (place) fleet.clientOf(h.name)?.intent({ op: "set_option", scope: { kind: "pane", id: pane }, name: PLACE_OPTION, value: place });
  if (typed) await typeIn(h.name, ask, pane, typed);
  return pane;
}

/** A Claude Code agent block on the reader's own machine `id`, with
 * `config` (its prompt, title and work): its pane, or why not. As iPhone's
 * New idea starts one there (Arugula #1818). */
export async function newAgent(id: string, session: AppSession | null, config: Record<string, unknown>): Promise<number> {
  const h = hostById(id, session);
  if (!h || !up || h.owner || h.state !== "connected") throw new Error("its machine is offline");
  const res = await up.machines.fleet.request(h.name, "POST", "/api/blocks", { type: "agent", config: { agent: "claude", ...config } });
  const v = await res.json<{ block?: number; error?: string }>().catch(() => null);
  if (!res.ok || typeof v?.block !== "number") throw new Error(v?.error ?? `${h.name} said ${res.status}`);
  return v.block;
}

/** Whether machine `id` still has pane `pane` (a place's terminal pane,
 * Arugula #1863): null while the page doesn't hear from that machine. */
export function shellHere(id: string, pane: number, session: AppSession | null): boolean | null {
  const fleet = up?.machines.fleet;
  const h = hostById(id, session);
  if (!fleet || !h || h.state !== "connected") return null;
  return fleet.panes.some((p) => p.host === h.name && p.id === pane && !p.stale);
}

/** The pane option that marks a shell as started for a place, its value
 * the place (Arugula #1863): only such a shell ends with its pane there. */
const PLACE_OPTION = "@place";

/** End pane `pane` on machine `id` as Machines' close does, when it's a
 * shell `place` started on the reader's own machine (Arugula #1863). A
 * shell started anywhere else (in Machines, by an agent, for another
 * place) only loses this view of it, as does one on a teammate's machine. */
export async function endShell(id: string, pane: number, place: string, session: AppSession | null): Promise<void> {
  const fleet = up?.machines.fleet;
  const h = hostById(id, session);
  const p = h && fleet?.panes.find((x) => x.host === h.name && x.id === pane && !x.stale);
  if (!p || h.owner || h.state !== "connected" || p.person.kind !== "me" || kindOf(p) === "agent") return;
  const marks = fleet!.clientOf(h.name)?.state?.options.panes?.find(([id]) => id === pane)?.[1];
  if (marks?.[PLACE_OPTION] !== place) return;
  await fleet!.request(h.name, OPS["pane.close"].method, opPath("pane.close", { id: pane }));
}

/** A pull request (`owner/repo#N`) as a forge block on the reader's first
 * own machine that answers, to review it there (Arugula #1800: a place
 * pane's Review, until the pane reviews in place, #1808). Opened to review
 * (Arugula #1789), its Files lead; `beside`, its row's agent block, puts it
 * beside that agent when the agent is on one of the reader's own machines
 * that answers, else it opens alone as before. */
export async function openForge(pr: string, session: AppSession | null, opts: { review?: boolean; beside?: { machine: string; pane: number } } = {}): Promise<{ machine: string; pane: number }> {
  const { machines } = await boot(session);
  // With no session, the home daemon's own page: its machine (as `hostById`).
  const fleet = machines.fleet.list;
  const by = opts.beside && machines.fleet.hostById(opts.beside.machine);
  const near = by && !by.owner && by.state === "connected" ? by : undefined;
  const h = near ?? fleet.find((h) => h.id && !h.owner && h.state === "connected") ?? (session ? undefined : fleet.find((h) => h.name === directory.home));
  if (!h) throw new Error("none of your machines is online");
  const split = near ? { split: opts.beside!.pane, from_pane: opts.beside!.pane } : {};
  const res = await machines.fleet.request(h.name, "POST", "/api/blocks", { type: "forge", config: { pr, ...(opts.review ? { review: true } : {}) }, local: true, ...split });
  const v = await res.json<{ block?: number; error?: string }>().catch(() => null);
  if (!res.ok || typeof v?.block !== "number") throw new Error(v?.error ?? `${h.name} said ${res.status}`);
  return { machine: h.id ?? h.name, pane: v.block };
}

/** A machine's name, by control's id. */
export const machineName = (id: string) => hostOf(id);

/** Once the session has first said what it has. */
function answered(s: AppSession): Promise<void> {
  return new Promise((done) => {
    if (s.phase !== "loading") return done();
    const off = s.subscribe(() => {
      if (s.phase === "loading") return;
      off();
      done();
    });
  });
}

const hostOf = (id: string) => directory.list?.hosts.find((h) => h.id === id)?.name;

/** Pane `pane` of machine `host` on its machine's page, in `project`. */
function paneAt(project: string, host: string, pane: number): string {
  const id = directory.find(host)?.id;
  return pathOf({ page: "machines", project, at: id ? { at: "machine", machine: id, pane } : { at: "machines", name: host, pane } }, names);
}

export function MachinesPlace({ project, at, session }: { project: string; at: MachineAt; session: AppSession | null }) {
  const [b, setB] = useState<Booted | null>(null);
  useEffect(() => {
    let live = true;
    void boot(session).then((x) => live && setB(x));
    return () => void (live = false);
  }, []);
  if (!b) return <p class="platform-section dim" data-machines-loading>Reaching your machines…</p>;
  return <Place project={project} at={at} b={b} session={session} />;
}

function Place({ project, at, b: { machines, cell, show }, session }: { project: string; at: MachineAt; b: Booted; session: AppSession | null }) {
  useSubscribe((fn) => directory.subscribe(fn));
  useSubscribe((fn) => platform.subscribe(fn));
  // Everything here shows this project's sessions only (Arugula #1164), and a session made here starts in it (Arugula #1163).
  const p = platform.project(project);
  const shown = { id: project, name: p?.name ?? "this project", personal: platform.personal()?.id === project };
  useEffect(() => {
    // With its team, so the team watches a new session at once (Arugula #1162).
    newSessionsIn(p ? projectRef(p) : { id: project, name: "" });
    return () => newSessionsIn(null);
  }, [project, p?.name, p?.owner?.kind === "team" ? p.owner.id : null]);
  useLayoutEffect(() => {
    showProject({ ...shown, machines: () => go(pathOf({ page: "machines", project, at: { at: "machines" } }, names)) });
    machines.client.reselect();
  }, [project, shown.name, shown.personal]);
  useEffect(() => () => showProject(null), []);
  // A list in the platform's panel: the Machines page (Arugula #1346), at its old address too.
  const list = (at.at === "machines" && at.pane === undefined && !at.name) || at.at === "panes";
  // The shell's keys while a machine's page or Swarm is shown, and only then.
  useEffect(() => (list ? undefined : installKeys(() => machines.client)), [list]);
  const [, tick] = useState(0);
  useEffect(() => machines.onSwap(() => tick((n) => n + 1)), []);
  // The machine and pane the address names, once the machines are known.
  const known = !!directory.list;
  const machine = at.at === "machine" ? at.machine : undefined;
  const name = at.at === "machines" ? at.name : undefined;
  const pane = at.at === "swarm" || at.at === "panes" ? undefined : at.pane;
  useEffect(() => {
    if (at.at === "swarm" || at.at === "panes" || list || !known) return;
    if (name && directory.find(name)) directory.select(name);
    if (pane !== undefined) machines.openPane(pane, machine, at.at === "machine" && !!at.share, at.at === "machine" ? at.follow : undefined);
    else if (machine && hostOf(machine)) directory.select(hostOf(machine)!);
    if (at.at === "machine" && at.agent)
      machines.untilShown((c) => {
        if (!c.connected) return false;
        startAgent(c, {});
        return true;
      });
    if (at.at === "machine" && at.signin)
      machines.untilShown((c) => {
        if (!c.connected) return false;
        signInWithClaude(c);
        return true;
      });
  }, [project, machine, name, pane, known, list]);
  // Arugula #1658: a machine's page dials its machine, after the one the
  // address names is picked above, so the client it replaces isn't dialed
  // (and woken) first.
  const shows = at.at !== "swarm" && !list;
  useEffect(() => (shows ? show() : undefined), [shows]);

  if (at.at === "swarm") return <SwarmPlace project={project} at={at} />;
  if (list)
    return (
      // In the panel the project's other pages sit in.
      <main class="platform-main">
        <MachinesList
          project={project}
          fleet={machines.fleet}
          show={at.at === "machines" ? at.show : undefined}
          card={at.at === "machines" ? at.session : undefined}
          add={at.at === "machines" && !!at.add}
          cloud={at.at === "machines" && !!at.cloud}
          session={session}
        />
      </main>
    );
  const client = machines.client;
  // The home machine's has no daemon: the pop-out page takes it from the directory.
  const pop = at.pop && at.pane !== undefined ? { daemon: at.at === "machine" ? at.machine : undefined, pane: at.pane } : null;
  return (
    // What a pane's thread and blocks reach the machine through (M147).
    <PlatformApiContext.Provider value={shellPlatformApi(client)}>
      <MachineView client={client} cell={cell} pop={pop} frame="app" />
      {!pop && <KeepPane key={client.base} project={project} client={client} asked={at.pane} />}
      {at.pane !== undefined && <PaneProject key={client.base} project={project} client={client} at={at} />}
      {/* An old `#swarm` link lands here (Lift 6a). */}
      <OldLinkLanding client={client} />
      <AgentDialogLayer />
      <ClaudeSignInLayer />
    </PlatformApiContext.Provider>
  );
}

/** The pane the machine's page shows is the address, and your pane in this
 * project (Arugula #989, decision 5): a reload, or Machines on the rail,
 * comes back to it. Not before the pane the address `asked` for has shown
 * (or is gone), so the one the page restored can't take its place. */
function KeepPane({ project, client, asked }: { project: string; client: Client; asked: number | undefined }) {
  useSubscribe((fn) => client.subscribe(fn));
  const settled = useRef(asked === undefined);
  const pane = client.connected && client.state ? client.active() : null;
  if (!settled.current && pane !== null && (pane === asked || !client.info(asked!))) settled.current = true;
  const machine = client.e2e?.daemon.id ?? directory.find(directory.current)?.id;
  // Only a pane of this project's: one of another's is about to be left.
  const sid = pane === null || pane === undefined ? null : client.sessionOfPane(pane);
  const ours = client.shownSessions().some((s) => s.id === sid);
  useEffect(() => {
    if (pane === null || !settled.current || !ours) return;
    const at: MachineAt = machine ? { at: "machine", machine, pane } : { at: "machines", pane };
    const path = pathOf({ page: "machines", project, at }, names);
    notePane(project, path);
    if (current().page === "machines" && location.pathname + location.search !== path) go(path, true);
  }, [pane, machine, settled.current, ours]);
  return null;
}

/** A link to a pane in another of your projects (a notification, Needs
 * you, a pinned pane: #1161, decision 3) switches to that project first,
 * so the tile always matches what's shown. */
function PaneProject({ project, client, at }: { project: string; client: Client; at: MachineAt }) {
  useSubscribe((fn) => client.subscribe(fn));
  const pane = at.at === "swarm" || at.at === "panes" ? undefined : at.pane;
  const sid = pane === undefined || !client.state ? null : client.sessionOfPane(pane);
  const s = sid === null ? undefined : client.state?.sessions.find((x) => x.id === sid);
  const yours = !!client.state && !client.state.roles;
  const its = s && !inShown(s.project, yours) ? projectOf(s.project, yours, platform.personal()?.id) : null;
  // Coming back to a project's kept place, a pane that has since moved to another project isn't followed: the project opens at its own page (Arugula #1606).
  const restored = useRef(isKeptStep()).current;
  const to = its && its !== project && platform.project(its) ? (restored ? pathOf({ page: "project", project }, names) : pathOf({ page: "machines", project: its, at }, names)) : null;
  useEffect(() => {
    if (to) go(to, true);
  }, [to]);
  return null;
}

/** Swarm's old address (Lift 6a, #1483: Swarm is gone): Machines, at the
 * pane it named. */
function SwarmPlace({ project, at }: { project: string; at: Extract<MachineAt, { at: "swarm" }> }) {
  useEffect(() => {
    const f = at.focus;
    go(pathOf({ page: "machines", project, at: f ? (f.machine ? { at: "machine", machine: f.machine, pane: f.pane } : { at: "machines", pane: f.pane }) : { at: "machines" } }, names), true);
  }, []);
  return null;
}
