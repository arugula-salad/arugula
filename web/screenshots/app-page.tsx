// The app as the site's pictures show it (`just screenshots`): the app's
// own pages (the platform's router, rail and pages, as on app.arugula.io)
// over the shots' daemon, as e2e/app-frame-page.tsx draws them for the
// end-to-end specs, with the platform's answers made up from ./team.ts:
// Game night's team, boards, issues and chat. The specs build this with
// Vite and serve it at /p/… on the daemon's origin, so its requests and
// sockets reach the daemon. `window.__shots.machines()` adds the
// teammates' machines to the page's fleet beside the daemon.

import { render } from "preact";
import "../src/shared/style.css";
import "../src/shared/frame.css";
import "../src/platform/platform.css";
import "../src/platform/swarm.css";
import "../src/shared/ui/settings-section.css";
import "../src/platform/settings.css";
import "../src/shared/fields.css";
import "../src/shared/buttons.css";
import { startPageKey } from "../src/shell/local-key";
import { Client } from "../src/shell/client";
import { PlatformApiContext } from "../src/shared/platform-api";
import { MenuLayer, PromptLayer } from "../src/shared/ui/menu";
import { platformApi } from "../src/platform/api";
import { PlatformPage } from "../src/platform/page";
import { go } from "../src/platform/router";
import { appMachines, appOverview, appOwnPane } from "../src/app/machines";
import { appLive } from "../src/app/live";
import { appMachineSettings } from "../src/app/settings";
import { localBackend, setSeenBackend } from "../src/shared/seen";
import { session } from "../src/platform/session";
import { signedInOf } from "../src/app/signed-in";
import { apply as applyAppearance } from "../src/shared/appearance";
import { setSignedIn } from "../src/shell/signed-in";
import { setPlatformHere } from "../src/shell/platform-links";
import { followPlatformLinks } from "../src/app/platform-here";
import { boards, byCard, cardOf, HERE, issueId, issues, LABELS, LEAD_ROOM, MACHINES, ME, messages, P, PEOPLE, PERSONAL, PROPOSAL, proposalAsk, room, ROOMS, STAFF, staffMessages, staffRoom, TEAM, view } from "./team";

await startPageKey();

const now = Date.now();
/** Launch's lead, a session on the shots' daemon, as the spec names it. */
const lead = JSON.parse(sessionStorage.getItem("shots.lead") ?? "null") ?? undefined;
/** The recording's last beat is Jen's laptop: signed in as her, and the
 * daemon a teammate's machine, whose panes she watches. */
const jen = sessionStorage.getItem("shots.as") === "jen";
if (jen) Client.prototype.ownsMachine = () => false;
/** Priya's agent's state, for the recording: #14 holds its block. */
const mine = () => sessionStorage.getItem("shots.mine") ?? undefined;
/** The chief of staff's proposal (#1278), for its pictures: "open", or "approved" once Approve is pressed. */
const proposal = () => sessionStorage.getItem("shots.proposal");

const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });
const realFetch = window.fetch.bind(window);
window.fetch = async (input, init) => {
  const url = new URL(typeof input === "string" ? input : input instanceof URL ? input.href : input.url, location.href);
  const path = url.pathname;
  const method = (init?.method ?? (input instanceof Request ? input.method : "GET")).toUpperCase();
  let m: RegExpExecArray | null;
  if (path === "/api/projects")
    return json({
      me: jen ? { account: "acct_jen", login: "jen", name: "Jen" } : { account: ME, login: "priya", name: "Priya" },
      projects: [
        { id: PERSONAL, name: "Priya", owner: { kind: "personal" }, team: null },
        { id: P, name: "Game night", owner: { kind: "team", id: TEAM, name: "Dice & Co" }, team: { id: TEAM, name: "Dice & Co", role: "owner", members: PEOPLE } },
      ],
      hosted: false,
    });
  // What wants Priya: Jen's PR for review, and an issue of hers; with the
  // proposal's pictures, the chief of staff's approval (Arugula #1467),
  // answered here as its staff card is.
  if (path === `/api/inbox/${PROPOSAL.id}` && method === "POST") {
    sessionStorage.setItem("shots.proposal", "approved");
    return json({ item: PROPOSAL.id, marked: 1 });
  }
  if (path === "/api/inbox") {
    const entry = (n: number, kind: string, reason: string, title: string) => ({ item: kind === "pr" ? `gamenight/app#${n}` : issueId(n), reason, repo: "gamenight/app", number: n, kind, state: "open", title, author: "jen", url: "", project: P, seen_at: null });
    const approval = { id: PROPOSAL.id, kind: "approval", group: "decide", counts: true, title: `Start an agent on #${PROPOSAL.issue.number}?`, lines: [`${PROPOSAL.issue.title} · in ${PROPOSAL.repo}`, `Why: ${PROPOSAL.why}`], from: { name: "Chief of staff · Game night" }, subject: { type: "proposal", id: PROPOSAL.id, url: `/p/${P}`, project: P, room: STAFF, seq: 2 }, answer: { via: "card", options: ["Approve", "Deny"] }, since: now - 6 * 60_000 };
    const items = proposal() === "open" ? [approval] : [];
    return json({ entries: [entry(41, "pr", "review_requested", "Vote on which games to play"), entry(14, "issue", "assigned", "Fix the flaky session expiry test")], items, count: items.length, by_project: items.length ? { [P]: items.length } : {}, handled: 0 });
  }
  // The daemon itself, by the id control would give it (and no address, so
  // it isn't listed twice): the Overview's Work level reaches its panes by
  // it. Only there: the machine page would take it for a far machine.
  if (path === "/api/hosts" && !location.pathname.includes("/machines")) {
    const list = (await (await realFetch(input, init)).json()) as { this: string; hosts: unknown[] };
    return json({ ...list, hosts: [...list.hosts, { name: list.this, id: HERE, urls: [], transport: "tailnet", added_ms: 0, last_seen_ms: null }] });
  }
  if (path === "/api/deploys/waiting") return json({ deploys: [] });
  if (/^\/api\/(projects|owners)\/[^/]+\/settings$/.test(path)) return json([]);
  if (/^\/api\/projects\/[^/]+\/sessions\/settings$/.test(path)) return json({ model: null, models: ["opus", "sonnet"] });
  if (path === "/api/sessions/pins") return json({ pins: [] });
  if (path === "/api/grants") return json({ grants: [] });

  // Boards.
  if (path === `/api/projects/${P}/boards`) return json({ project: P, boards: boards(now, lead) });
  if (path === `/api/projects/${P}/boards/views`) return json(boards(now, lead).map((b) => view(b.id, now, lead, mine())));
  if ((m = /^\/api\/boards\/(brd_[0-9a-f]+)$/.exec(path))) return json(view(m[1], now, lead, mine()));
  // Who works on each card, on a board's page: the Overview counts the
  // fleet's panes itself, and its pictures stay as they were.
  if (path === `/api/projects/${P}/sessions/by-card`) return json({ project: P, groups: location.pathname.includes("/boards/") ? byCard(now, { pane: lead?.pane, state: mine() }) : [] });
  if (path === `/api/projects/${P}/trackers`) return json({ connections: [] });
  if (path === `/api/projects/${P}/work`) return json({ project: P, items: [], next: null, total: 0, labels: [] });

  // Issues.
  if (path === `/api/projects/${P}/issues`) return json({ project: P, issues: issues(now, url.searchParams.get("state") ?? "open"), more: false });
  if (path === `/api/projects/${P}/issue-home`) return json({ project: P, name: "Game night", home: "native", chosen: true, repos: [], native_issues: issues(now, "all").length, both: false, labels: LABELS, team: TEAM });
  if ((m = /^\/api\/issues\/iss_(\d+)$/.exec(path))) {
    const i = issues(now, "all").find((x) => x.number === Number(m![1]));
    return i ? json(i) : json({ error: "not found" }, 404);
  }

  // The chief of staff's proposal: its staff room, the ask and its answer.
  if (proposal()) {
    const open = proposal() === "open";
    if (path === `/api/chat/rooms/${STAFF}/messages`) return json({ room: staffRoom(open), messages: staffMessages(now, open), more: false });
    if (path === `/api/chat/rooms/${STAFF}/read`) return json({});
    if (path === `/api/chat/rooms/${STAFF}/asks/2`) {
      if (method === "POST") sessionStorage.setItem("shots.proposal", "approved");
      return json(proposalAsk(proposal() === "open"));
    }
  }

  // A board's thread (its lead's): `chat.openObject`, then its room.
  if (path === "/api/chat/targets" && method === "POST") return json(room(LEAD_ROOM));
  // In the recording, #14 isn't done yet: no "passes 50 runs" from its agent.
  if (path === `/api/chat/rooms/${LEAD_ROOM.id}/messages`) return json({ room: room(LEAD_ROOM), messages: messages(LEAD_ROOM, now).slice(0, mine() ? -1 : undefined), more: false });
  if (path === `/api/chat/rooms/${LEAD_ROOM.id}/read`) return json({});

  // Chat.
  if (path === "/api/chat") return json({ rooms: [...ROOMS.map((r) => room(r)), ...(proposal() ? [staffRoom(proposal() === "open")] : [])], threads_unread: 0, threads_mentions: 0 });
  if (path === "/api/chat/sidebar") return json({ error: "none" }, 404);
  if (path === "/api/chat/presence")
    return json({ mode: "auto", people: PEOPLE.map((p, i) => ({ account: p.account, state: i === 3 ? "away" : "active" })), machines_online: [] });
  if ((m = /^\/api\/chat\/rooms\/([^/]+)(\/messages|\/read)?$/.exec(path))) {
    const r = ROOMS.find((x) => x.id === m![1]);
    if (!r) return json({ error: "no such room" }, 404);
    if (m[2] === "/messages") return json({ room: room(r), messages: messages(r, now), more: false });
    if (m[2] === "/read") return json({});
    return json({ room: room(r), people: PEOPLE.map((p) => ({ account: p.account, name: p.name, dnd: false })), can_manage: true, agents: [] });
  }
  if (path.startsWith("/api/chat") || path.startsWith("/api/notify")) return json({ error: "not here" }, 404);
  void method;
  return realFetch(input, init);
};

setSignedIn(signedInOf(session));
setPlatformHere((path, replace) => go(path, replace));
followPlatformLinks((path) => go(path), "[data-platform-machines]");
setSeenBackend(localBackend());

/** The teammates' machines in the page's fleet, beside the daemon, as
 * their summaries would come (e2e/machines-page.spec.ts' way). */
function machines() {
  const fleet = (window as unknown as { __app: { fleet: { inject(p: unknown[]): void } } }).__app.fleet;
  const proto = Object.getPrototypeOf(fleet);
  const real = (k: string) => Object.getOwnPropertyDescriptor(proto, k)!.get!;
  const project = { id: P, name: "Game night" };
  const hosts = MACHINES.map((h) => {
    const ids = [...h.agents.map((a) => a[0]), ...h.shells.map((s) => s[0])];
    return {
      name: h.name,
      id: h.id,
      transport: "relay",
      status: h.online ? "online" : "offline",
      state: h.online ? "connected" : "offline",
      ...(h.owner ? { owner: h.owner, ownerId: `acct_${h.owner.toLowerCase()}` } : {}),
      lastSeen: null,
      path: null,
      summary: {
        rev: 1,
        sessions: [{ id: 1, name: "game-night", tabs: [10], project }],
        tabs: [{ id: 10, name: null, layout: { panes: ids.map((p) => [p, { x: 0, y: 0, w: 1, h: 1 }]), splits: [] } }],
        panes: [],
        machines: [],
        options: {},
      },
    };
  });
  const home = (h: (typeof MACHINES)[number]) => `/Users/${(h.owner ?? "deploy").toLowerCase().replace("á", "a")}/src/game-night`;
  const pane = (h: (typeof MACHINES)[number], id: number, info: Record<string, unknown>) => ({
    key: `${h.name}:${id}`,
    host: h.name,
    id,
    info: { id, cwd: home(h), session_project: project, activity: { last_ms: now - id * 40_000, rate: 0.6 }, ...info },
    session: { id: 1, name: "game-night" },
    stale: !h.online,
    owner: h.owner,
    person: h.owner ? { id: `account:acct_${h.owner.toLowerCase()}`, name: h.owner, kind: "person" } : { id: "team", name: "Game night", kind: "team" },
    driver: null,
    watchers: [],
    unread: 0,
    mention: false,
  });
  const panes = MACHINES.flatMap((h) => [
    ...h.agents.map(([id, n, title, attention]) => {
      const card = cardOf(n)!;
      return pane(h, id, {
        type: "agent",
        command: "claude",
        title: `#${n} ${title}`,
        attention,
        branch: `${n}-${title.toLowerCase().replace(/[^a-z]+/g, "-").replace(/-$/, "")}`,
        on_issue: { issue: `#${n}`, project: P, boards: [{ project: P, board: card.board, title: card.title, row: card.row }] },
      });
    }),
    ...h.shells.map(([id, command]) => pane(h, id, { type: "terminal", command, attention: "working", branch: "main" })),
  ]);
  // Priya's own build-box runs this release, as priya-mbp does: it can host a chief of staff.
  const realClient = (fleet as unknown as { clientOf(h: string): unknown }).clientOf.bind(fleet);
  const own = MACHINES.filter((h) => !h.owner).map((h) => h.name);
  Object.defineProperty(fleet, "clientOf", { configurable: true, value: (h: string) => realClient(h) ?? (own.includes(h) ? { features: { chief_of_staff: true } } : null) });
  Object.defineProperty(fleet, "list", { configurable: true, get: () => [...real("list").call(fleet), ...hosts] });
  Object.defineProperty(fleet, "panes", { configurable: true, get: () => [...real("panes").call(fleet).filter((p: { key: string }) => !panes.some((f) => f.key === p.key)), ...panes] });
  fleet.inject([]);
}
(window as unknown as { __shots: unknown }).__shots = { machines };

const root = document.getElementById("root")!;
root.classList.add("frame");
// The look, as the app paints it before anything draws.
applyAppearance();

render(
  <PlatformApiContext.Provider
    value={{ ...platformApi, Machines: appMachines(() => null), Overview: appOverview(() => null), ownPane: appOwnPane(() => null), ...appLive(() => null, (m) => (m === HERE ? "" : undefined)), MachineSettings: appMachineSettings(() => null, (m) => (m === HERE ? "" : undefined)), goToPane: (_machine, pane) => go(`/p/${P}/machines?pane=${pane}`) }}
  >
    <PlatformPage />
    <MenuLayer />
    <PromptLayer />
  </PlatformApiContext.Provider>,
  root,
);
