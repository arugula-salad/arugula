// The fixture page for the app's frame (Arugula #989): the app's own pages
// (the platform's router, rail and pages) with its machine places
// (`appMachines`), over the suite's daemon instead of the hub: the app's
// machines with no session are a daemon's own page's, reached directly.
// Only the platform's project list is made up. app-frame.spec.ts builds
// this with Vite and serves it at /p/prj_aaaa0002/… on the daemon's
// origin, so its requests and sockets reach the daemon.

import { render } from "preact";
import type { InboxItem } from "../src/shared/proto.gen";
import "../src/shared/style.css";
import "../src/shared/frame.css";
import "../src/platform/platform.css";
import "../src/platform/swarm.css";
import "../src/shared/ui/settings-section.css";
import "../src/platform/settings.css";
import "../src/shared/fields.css";
import "../src/shared/buttons.css";
import { startPageKey } from "../src/shell/local-key";
import { PlatformApiContext } from "../src/shared/platform-api";
import { MenuLayer, PromptLayer } from "../src/shared/ui/menu";
import { apply as applyAppearance } from "../src/shared/appearance";
import { watchKeyboard } from "../src/shared/ui/keyboard";
import { AppearanceLayer } from "../src/shared/ui/appearance";
import { platformApi } from "../src/platform/api";
import { PlatformPage } from "../src/platform/page";
import { go } from "../src/platform/router";
import { appAgentPanel, appFirstRun, appNeedsYou, appInbox, appInboxPane, appMachinePanes, appMachines, appOverview, appOwnPane, appOpenForge, appRunning } from "../src/app/machines";
import { appLive } from "../src/app/live";
import { appMachineSettings } from "../src/app/settings";
import { chat } from "../src/shared/chat-store";
import { localBackend, setSeenBackend } from "../src/shared/seen";
import { session } from "../src/platform/session";
import { signedInOf } from "../src/app/signed-in";
import { setSignedIn } from "../src/shell/signed-in";
import { setPlatformHere } from "../src/shell/platform-links";
import { followPlatformLinks } from "../src/app/platform-here";
import { setHomeMachine } from "../src/shell/pins";
import type { PlatformApi } from "../src/shared/platform-api";

// The daemon's page key on this page's requests, as its own page has.
await startPageKey();

const json = (body: unknown, status = 200, headers: Record<string, string> = {}) => new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json", ...headers } });
const realFetch = window.fetch.bind(window);
window.fetch = async (input, init) => {
  const url = new URL(typeof input === "string" ? input : input instanceof URL ? input.href : input.url, location.href);
  if (url.pathname === "/api/projects")
    return json({
      me: { account: "acct_a", login: "sam", name: "Sam" },
      // Or the spec's own (`window.__projectList`), set before the page loads.
      projects: (window as unknown as { __projectList?: unknown[] }).__projectList ?? [
        { id: "prj_aaaa0001", name: "Default", owner: { kind: "personal" }, team: null },
        { id: "prj_aaaa0002", name: "Arugula", owner: { kind: "team", id: "tm_1", name: "Arugula team" }, team: { id: "tm_1", name: "Arugula team", role: "owner", members: [{ account: "acct_a", name: "Sam", role: "owner" }, { account: "acct_b", name: "Jo", role: "editor" }] } },
        { id: "prj_aaaa0003", name: "Site", owner: { kind: "team", id: "tm_1", name: "Arugula team" }, team: null },
      ],
      // Or the spec's (`window.__hosted`): on the cloud workspaces' list.
      hosted: (window as unknown as { __hosted?: boolean }).__hosted ?? false,
      // Where a Doc's prototype runs, as control says it (`window.__protoOrigin`): none by default.
    }, 200, (window as unknown as { __protoOrigin?: string }).__protoOrigin ? { "x-arugula-proto": (window as unknown as { __protoOrigin: string }).__protoOrigin } : {});
  // What wants you: three things in Arugula, and one of no project's, as
  // the one Inbox's items (Arugula #1433), or the spec's own
  // (`window.__inbox`); with `project`, that project's alone. The count
  // and its split by project follow the server's rule: counted, and for
  // the reader (acct_a) or no one.
  // Answering an item (Arugula #1467): kept in `window.__inboxPosted`, and the item leaves the list.
  // A to-do's answer is kept on its card's record (#1462), as control keeps it, for
  // `GET /api/chat/rooms/{room}/asks/{seq}`, with the note it kept (`window.__todoKept`,
  // when a spec says it kept other words). `window.__inboxRefuse` is control's refusal instead.
  const answering = /^\/api\/inbox\/(.+)$/.exec(url.pathname);
  if (answering && init?.method === "POST") {
    const w = window as unknown as { __inbox?: InboxItem[]; __inboxPosted?: unknown[]; __inboxRefuse?: { status: number; error: string }; __todos?: Record<string, unknown>; __todoKept?: string };
    const id = decodeURIComponent(answering[1]!);
    const body = JSON.parse(String(init.body)) as { choice: string; note?: string };
    (w.__inboxPosted ??= []).push({ id, ...body });
    if (w.__inboxRefuse) return json({ error: w.__inboxRefuse.error }, w.__inboxRefuse.status);
    const it = (w.__inbox ?? []).find((i) => i.id === id);
    if (it?.kind === "todo" && it.subject.room) {
      const note = w.__todoKept ?? body.note;
      const todo = { what: it.title, how: "", answered_at: Date.now(), ...(note ? { note } : {}) };
      const proposal = { id, action: "todo", state: body.choice === "Done" ? "done" : "cant", answered_by_name: "Sam", why: "", todo };
      (w.__todos ??= {})[`${it.subject.room}/${it.subject.seq}`] = { room: it.subject.room, seq: it.subject.seq, kind: "proposal", open: false, mine: true, proposal };
    }
    w.__inbox = (w.__inbox ?? []).filter((i) => i.id !== id);
    return json({ item: id, marked: 1 });
  }
  // A board's ask answered (Arugula #1654): it leaves the Inbox, and the stream says so, as control does.
  const boardAnswer = /^\/api\/boards\/[^/]+\/asks\/([^/]+)\/answer$/.exec(url.pathname);
  if (boardAnswer && init?.method === "POST") {
    const r = await realFetch(input, init);
    const w = window as unknown as { __inbox?: InboxItem[] };
    if (r.ok && w.__inbox) (window as unknown as { __inboxSay(items: InboxItem[]): void }).__inboxSay(w.__inbox.filter((i) => i.id !== boardAnswer[1]));
    return r;
  }
  const record = /^\/api\/chat\/rooms\/([^/]+)\/asks\/(\d+)$/.exec(url.pathname);
  if (record) {
    const r = (window as unknown as { __todos?: Record<string, unknown> }).__todos?.[`${decodeURIComponent(record[1]!)}/${record[2]}`];
    return r ? json(r) : json({ error: "not found" }, 404);
  }
  if (url.pathname === "/api/inbox") {
    const project = url.searchParams.get("project");
    // Each project's read, counted (Arugula #2110).
    if (project) (window as unknown as { __inboxReads?: string[] }).__inboxReads?.push(project);
    const item = (n: number, project: string | null) => ({ id: `iss_${n}:assigned`, kind: "assigned", group: "named", counts: true, title: `#${n} Thing ${n}`, from: {}, subject: { type: "issue", id: `iss_${n}`, url: "", ...(project ? { project } : {}) }, since: n });
    const all: InboxItem[] = (window as unknown as { __inbox?: InboxItem[] }).__inbox ?? [item(1, "prj_aaaa0002"), item(2, "prj_aaaa0002"), item(3, "prj_aaaa0002"), item(4, null)];
    const items = all.filter((i) => !project || i.subject.project === project);
    const by_project: Record<string, number> = {};
    let count = 0;
    for (const i of items) {
      if (!i.counts || (i.for && i.for !== "acct_a")) continue;
      count++;
      if (i.subject.project) by_project[i.subject.project] = (by_project[i.subject.project] ?? 0) + 1;
    }
    return json({ entries: [], items, count, by_project, handled: 0 });
  }
  if (url.pathname === "/api/deploys/waiting") return json({ deploys: [] });
  // A project's settings and its owner's defaults: none set.
  if (/^\/api\/(projects|owners)\/[^/]+\/settings$/.test(url.pathname)) return json([]);
  // The model its agent sessions use: the strongest, which follows the team's default.
  if (/^\/api\/projects\/[^/]+\/sessions\/settings$/.test(url.pathname)) return json({ model: null, models: ["opus", "sonnet"] });
  // The platform's chat and settings aren't this page's to show.
  if (url.pathname.startsWith("/api/chat") || url.pathname.startsWith("/api/notify")) return json({ error: "not here" }, 404);
  return realFetch(input, init);
};

// The spec seeds chat's rooms (the unread on Boards and Machines) through this.
(window as unknown as { __chat: typeof chat }).__chat = chat;
// A spec's projects, as the platform lists them (the staff tab says whose, #1909).
(window as unknown as { __projects(p: unknown[]): void }).__projects = (p) => void (session.projects = p as typeof session.projects);
// The projects asked again, as a change to them has the page do.
(window as unknown as { __loadProjects(): Promise<void> }).__loadProjects = () => session.load();
// A spec's Inbox (`/api/inbox` above), said as the stream says it changed.
(window as unknown as { __inboxSay(items: InboxItem[]): void }).__inboxSay = (items) => {
  (window as unknown as { __inbox: InboxItem[] }).__inbox = items;
  (chat as unknown as { heard(ev: unknown): void }).heard({ type: "inbox", count: 0, by_project: {}, changed: [] });
};

// Who's signed in, for the shell's blocks in a machine's pane: the
// platform's session (sam), as app/main.tsx says.
setSignedIn(signedInOf(session));
// And the platform is this page, as there: its links stay in it.
setPlatformHere((path, replace) => go(path, replace));
followPlatformLinks((path) => go(path), "[data-platform-machines]");

// Prefs (where you were) are this browser's here, as the app's are until
// the hub answers on its host.
setSeenBackend(localBackend());

/** The suite's daemon as Settings' This machine names it: a machine's id is hex. */
const SUITE = "5e771e0000000001";
// And what a pin names it by (session-pins.spec.ts stubs the pins).
setHomeMachine(SUITE);

// The reader's Look, and its keys (`s`, `t`, `d`), as the app's (app/main.tsx).
applyAppearance();
watchKeyboard();

// Your machines for Open anything (Arugula #1713), when a spec names them
// (`window.__machines`): each is the suite's daemon, this page's origin, so
// "New shell on …" starts a real shell as the app does, marked as its
// place's, and New idea's agent block goes there too (#1818); whether a
// shell is still there, and ending one, are the app's
// own too (#1863).
const named = (window as unknown as { __machines?: { machine: string; name: string }[] }).__machines;
const app = appMachinePanes(() => null);
const machinePanes: PlatformApi["machinePanes"] = named && {
  watch: app.watch,
  here: app.here,
  end: app.end,
  list: () => named.map((m) => ({ ...m, panes: [] })),
  newShell: app.newShell,
  newAgent: app.newAgent,
};

// In the frame, as app.html's root is (shared/frame.css).
const root = document.getElementById("root")!;
root.classList.add("frame");
render(
  // A board card's session (board-live.spec.ts, overview.spec.ts): the machine `m_suite` is the suite's daemon, this page's origin.
  <PlatformApiContext.Provider
    value={{ ...platformApi, Machines: appMachines(() => null), Overview: appOverview(() => null), Inbox: appInbox(() => null), InboxPane: appInboxPane(() => null), AgentPanel: appAgentPanel(() => null), FirstRun: appFirstRun(() => null), NeedsYou: appNeedsYou(() => null), Running: appRunning(() => null), ownPane: appOwnPane(() => null), openForge: appOpenForge(() => null), ...appLive(() => null, (m) => (m === "m_suite" ? "" : undefined)), MachineSettings: appMachineSettings(() => null, (m) => (m === SUITE ? "" : undefined)), goToPane: (_machine, pane) => go(`/p/prj_aaaa0002/machines?pane=${pane}`), ...(machinePanes ? { machinePanes } : {}) }}
  >
    <PlatformPage />
    <MenuLayer />
    <PromptLayer />
    <AppearanceLayer />
  </PlatformApiContext.Provider>,
  root,
);
