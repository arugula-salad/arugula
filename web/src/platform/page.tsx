// The platform page (M150), at each route: the bar, then the page. Chat
// draws its own (the rooms view puts its search in the bar), in the same
// frame (./pages/chat, UI audit #169). Before anyone
// is signed in here it says where to sign in.

import { useEffect, useState } from "preact/hooks";
import { chat } from "../shared/chat-store";
import { usePhone, useSubscribe } from "../shared/ui/hooks";
import { usePlatformApi } from "../shared/platform-api";
import { MaintenanceNote } from "../shared/ui/maintenance-note";
import { CallDock } from "../shared/chat/call-bar";
import { PageGuard } from "../shared/ui/guard";
import { PageHeader } from "../shared/ui/page-header";
import { PlatformBar } from "./bar";
import { PlaceViews, WithRail } from "./rail";
import { homes, movedHome, names, resolve, roomElsewhere, roomTitle, teamProject } from "./links";
import { currentProject, entryPath, homeProject, type Entry } from "./current-project";
import { slugIn } from "./paths";
import { arrive, openingChat } from "./chat-nav";
import { current, go, loadedAt, onRoute, pathOf, popCount, pushCount, useRoute, type Route } from "./router";
import { installStack } from "../shared/kit/frame/stack";
import type { MachineAt } from "../shared/machine-paths";
import { controlOrigin, session } from "./session";
import { signIn } from "./signin";
import { toasts } from "./toast";
import { IssuePage } from "./pages/issue";
import { issues } from "../shared/issues/store";
import { ChatPage } from "./pages/chat";
import { Home } from "./pages/home";
import { DeployPage } from "./pages/deploy";
import { InboxPage } from "./pages/inbox";
import { Missing, ProjectHome } from "./pages/project";
import { Installed } from "./pages/project-settings";
import { MovePage } from "./move/move-page";
import { SplitNote } from "./move/split-note";
import { DesignPage } from "./pages/design";
import { SettingsPage } from "./pages/settings";
import { HostedWorkspacePage, HostedWorkspaces } from "./pages/hosted-workspace";
import { RunPage } from "./pages/runs";
import { AllBoardsPage, BoardsPage } from "./pages/boards";
import { DocPage, DocsPage, docsHome } from "./pages/docs";
import { projectDocs } from "../shared/docs/store";
import { SessionPage } from "./pages/session";
import { MachinesPage } from "./pages/machines";
import { runs } from "./runs";
import { runTitle } from "./runs-text";
import { titleOf } from "./titles";
import { lastProject, notePlace } from "./places-kept";
import { seenReady, subscribeSeen } from "../shared/seen";
import { firstRunV2 } from "../shared/first-run";
import { handOver, handedOver, moveToPanel } from "../shared/first-run-move";
import { PERSONAL, ownerKey } from "./owners";
import { barProject, where } from "./where";
import { KeysSheetLayer } from "../shared/kit/frame/keys-sheet";
import { addGoSource, GoToLayer } from "../shared/kit/frame/goto";
import { platformGoTo } from "./goto-source";
import { NewProjectLayer } from "./new-project";
import { NewTeamLayer } from "./new-team";
import { Walkthrough } from "./walkthrough";

export function PlatformPage() {
  // Go to…: your projects, their places, boards and Docs.
  useEffect(() => addGoSource(platformGoTo), []);
  // One back stack across projects; Escape's last use and flip back.
  useEffect(() => installStack({ here: () => ({ path: location.pathname + location.search, project: barProject(current()) ?? null }), go: (path) => go(path), onRoute, pops: popCount }), []);
  const first = useFirstRun();
  const { FirstRun } = usePlatformApi();
  // The design reference needs no one signed in and no project, so nothing of
  // the session is loaded for it (#693).
  const design = useRoute().page === "design";
  return (
    <>
      {design ? (
        <PageGuard at="design">
          <DesignPage />
        </PageGuard>
      ) : first === WAIT || first === HOLD ? (
        // No rail while it might be the first conversation's window.
        <div class="platform" data-platform data-first-run-hold={first === HOLD ? "" : undefined}>
          <p class="platform-section dim">{first === HOLD ? "Getting your chief of staff ready…" : "Loading…"}</p>
        </div>
      ) : first && FirstRun ? (
        <FirstRun project={first} onReady={() => toPanel(first)} />
      ) : (
        <Routed />
      )}
      {/* `?`: every key the page has; ⌘K: a place, anywhere, or a command. None
          while the first conversation fills the window: nowhere else to go. */}
      {(design || !first) && (
        <>
          <KeysSheetLayer />
          <GoToLayer />
          <NewProjectLayer />
          <NewTeamLayer />
        </>
      )}
    </>
  );
}

/** `useFirstRun`'s answer until the account's prefs say whether the first conversation has moved. */
const WAIT = "wait";
/** Its answer while the account's personal project isn't listed yet: a new
 * account's, in its first seconds. */
const HOLD = "hold";
/** How often the projects are asked again while it holds. */
const HOLD_READ_MS = 2_000;
/** How long it holds before the full app is ready anyway, for good. */
const HOLD_MS = 60_000;

/** First run v2 (Arugula #2451): the personal project whose chief of
 * staff's first conversation fills the window, while the switch is on
 * (#2448), the page draws one (`FirstRun`) and it hasn't moved to the
 * panel yet; `WAIT` until the prefs say; `HOLD` while the personal project
 * isn't listed yet; else null, today's page. The switch is fixed for the
 * window's life, so with it off this reads nothing and the page is today's,
 * and its hooks are called or not for good. */
function useFirstRun(): string | null {
  const { FirstRun } = usePlatformApi();
  return FirstRun && firstRunV2() ? useFirstRunOn() : null;
}

function useFirstRunOn(): string | null {
  useSubscribe((fn) => session.subscribe(fn));
  useSubscribe(subscribeSeen);
  // Routed loads the session, and isn't drawn while this waits for it.
  useEffect(() => void (session.state === null && session.load()), []);
  const ready = session.state === "ready";
  const home = ready ? session.projects.find((p) => ownerKey(p) === PERSONAL)?.id : undefined;
  // A new account's project comes a moment after it (Arugula #2451): the
  // window holds, with nowhere else to go, asking again, until it's listed,
  // or gives the full app after a minute.
  const holding = ready && seenReady() && !handedOver() && !home;
  useEffect(() => {
    if (!holding) return;
    const read = setInterval(() => void session.load(), HOLD_READ_MS);
    const enough = setTimeout(handOver, HOLD_MS);
    return () => {
      clearInterval(read);
      clearTimeout(enough);
    };
  }, [holding]);
  // Loading the session draws no rail either; signed out, or an error, is today's page.
  if (session.state === null) return WAIT;
  if (!ready) return null;
  if (!seenReady()) return WAIT;
  if (handedOver()) return null;
  return home ?? HOLD;
}

/** The first conversation moves into `project`'s Overview's panel, and the
 * full app appears around it, from now on. */
function toPanel(project: string) {
  moveToPanel(
    () => {
      handOver();
      go(pathOf({ page: "project", project }, names), true);
    },
    () => document.querySelector<HTMLElement>("[data-overview] [data-kit=panel]"),
  );
}

function Routed() {
  useSubscribe((fn) => session.subscribe(fn));
  const { Machines } = usePlatformApi();
  const r = useRoute();
  useEffect(() => void session.load(), []);
  useSlug(r);
  const lost = useFind(r);
  useTitle(r);
  useWhereIWas(r);
  const s = session.state;
  // Each page in a guard (Arugula #615): one that throws while drawing says
  // so in its place, and the rail goes on working. Its address without
  // slugs: putting a slug right isn't another page.
  const at = pathOf(r);
  if (s === null) return <Shell><p class="platform-section dim">Loading…</p></Shell>;
  if (s === "signed-out") return <SignIn />;
  if (typeof s === "object") return <Shell><p class="platform-section control-error">{s.error}</p></Shell>;
  // Chat draws its own frame, so a failure is drawn in the others'.
  const inShell = (note: preact.ComponentChildren) => <Shell>{note}</Shell>;
  if (r.page === "chat")
    return (
      <PageGuard at={at} frame={inShell}>
        <ChatPage project={r.project} route={{ room: r.room, msg: r.msg, thread: r.thread, view: r.view, q: r.q, all: r.all }}>
          <Toast />
          <PageCall />
        </ChatPage>
      </PageGuard>
    );
  if (r.page === "dm")
    return (
      <PageGuard at={at} frame={inShell}>
        <ChatPage project={r.project} route={{ room: r.room, msg: r.msg, thread: r.thread }}>
          <Toast />
          <PageCall />
        </ChatPage>
      </PageGuard>
    );
  // A machine's page has its own header (Arugula #989): the rail, then it.
  if (r.page === "machines" && Machines) return <MachinesShell project={r.project} at={r.at} page={at} />;
  return <Shell page={at}>{body(r, lost)}</Shell>;
}

/** `lost`: the issue or run an id-only address names, when it couldn't be
 * read. */
function body(r: Route, lost: string | null) {
  switch (r.page) {
    case "find":
      if (r.what === "issue" && lost === r.issue) return <Missing what="That issue isn't one you can read (or it's gone)." />;
      if (r.what === "run" && lost === r.run) return <Missing what="That run isn't one you can read (or it's gone)." />;
      return <p class="platform-section dim">Finding it…</p>;
    case "home":
      return r.to ? <Entering to={r.to} /> : <Home />;
    case "project":
      return <ProjectHome id={r.project} board={r.board} card={r.card} zoom={r.zoom} />;
    case "issues":
      return <BoardsPage project={r.project} issues={{ state: r.state, q: r.q, label: r.label, assignee: r.assignee }} />;
    case "new-issue":
      // New issue is a sheet over All issues (Lift 5a).
      return <BoardsPage project={r.project} issues={{}} adding />;
    case "issue":
      return <IssuePage project={r.project} issue={r.issue} msg={r.msg} thread={r.thread} />;
    case "triage":
      return <BoardsPage project={r.project} triage />;
    case "boards":
      return <BoardsPage project={r.project} />;
    case "board":
      return <BoardsPage project={r.project} board={r.board} />;
    case "docs":
      return <DocsPage project={r.project} all={r.all} shared={r.shared} />;
    case "doc":
      return <DocPage project={r.project} doc={r.doc} listed />;
    case "runs":
      // The Runs list went in Lift 6a (Arugula #1483): `movedPage` takes it to Running, or a spec's to Settings.
      return null;
    case "run":
      return <RunPage project={r.project} run={r.run} msg={r.msg} thread={r.thread} />;
    case "sessions":
      // Folded into each card's row (Arugula #1082): useSlug takes an old
      // link on to Boards.
      return null;
    case "session":
      return <SessionPage project={r.project} session={r.session} />;
    case "workspaces":
      return <HostedWorkspaces project={r.project} />;
    case "move":
      return <MovePage project={r.project} />;
    case "installed":
      return <Installed project={r.project} repo={r.repo} />;
    case "workspace":
      // M184: a hosted workspace is a machine of the project.
      return <HostedWorkspacePage project={r.project} workspace={r.workspace} />;
    case "inbox":
      return <InboxPage />;
    case "all-boards":
      return <AllBoardsPage board={r.board} />;
    case "settings":
      return <SettingsPage r={r} />;
    case "deploy":
      return <DeployPage id={r.deploy} />;
    case "team":
      return <p class="platform-section dim">Finding it…</p>;
    case "machines":
      return <MachinesPage project={r.project} at={r.at} />;
    default:
      return <Missing what="Nothing's at this address." />;
  }
}

/** A shell button's place (`/?to=docs`): in the current project once the page
 * knows the reader's, else the last one you were in, else your only one (a
 * new account's, Arugula #2162), else the global page. */
function Entering({ to }: { to: Entry }) {
  useSubscribe((fn) => session.subscribe(fn));
  useSubscribe(subscribeSeen);
  // The last project is a pref: wait for them, as useWhereIWas does.
  const ready = session.state === "ready" && seenReady();
  useEffect(() => {
    if (!ready) return;
    // The shell's Chat button hands over by a page load: still opened from the app.
    if (to === "chat") openingChat();
    const project = homeProject(session.projects, currentProject(), lastProject());
    go(entryPath(to, project ? session.project(project) : undefined, names), true);
  }, [ready]);
  return <p class="platform-section dim">Finding it…</p>;
}

/** A thread's call, docked on the page while its room isn't on screen
 * (Arugula #1921). */
function PageCall() {
  const { nav } = usePlatformApi();
  return <CallDock open={(room) => nav.openRoom(room)} />;
}

/** `page`: the page's address, for its guard. */
function Shell({ page, children }: { page?: string; children: preact.ComponentChildren }) {
  // On a phone the place takes the screen's width (Arugula #1550).
  const phone = usePhone();
  return (
    <div class="platform" data-platform>
      <WithRail>
        <PlatformBar>
          <PlaceViews />
        </PlatformBar>
        <MaintenanceNote />
        <SplitNote />
        <main class="platform-main" data-phone={phone ? "" : undefined}>
          <PageGuard at={page}>{children}</PageGuard>
        </main>
      </WithRail>
      <Toast />
      <PageCall />
      {/* First run v2's walk over the full app (Arugula #2453), with its switch on. */}
      <Walkthrough />
    </div>
  );
}

/** Machines, beside the rail. The list has the bar, with Machines'
 * views (Arugula #1345); a machine's page and Swarm draw their own heads,
 * and on a phone keep the bottom (a pane's key bar, Swarm's field). */
function MachinesShell({ project, at, page }: { project: string; at: MachineAt; page: string }) {
  // The lists (the machines, their panes) and Swarm, the Overview's view
  // (Arugula #1348), sit under the platform's bar; a machine's page has its own.
  const barred = (at.at === "machines" && at.pane === undefined && !at.name) || at.at === "panes" || at.at === "swarm";
  return (
    <div class="platform platform-machines" data-platform data-platform-machines>
      <WithRail tabs={barred}>
        {barred && (
          <PlatformBar>
            <PlaceViews />
          </PlatformBar>
        )}
        <PageGuard at={page}>
          <MachinesPage project={project} at={at} />
        </PageGuard>
      </WithRail>
      <Toast />
      <PageCall />
      {/* First run v2's walk over the full app (Arugula #2453), with its switch on. */}
      <Walkthrough />
    </div>
  );
}

function SignIn() {
  return (
    <div class="platform" data-platform data-platform-signed-out>
      <main class="platform-main">
        <section class="platform-section sw-page">
          <PageHeader title="Arugula" />
          <p>
            <button class="primary" data-sign-in onClick={() => void signIn(controlOrigin())}>
              Sign in
            </button>{" "}
            <span class="dim">on your machines page, where your passkeys are; it brings you back here.</span>
          </p>
        </section>
      </main>
    </div>
  );
}

function Toast() {
  useSubscribe((fn) => toasts.subscribe(fn));
  const t = toasts.shown();
  return t ? (
    <div class={t.action ? "platform-toast split-note" : "platform-toast"} role="status" data-platform-toast>
      <span>{t.text}</span>
      {t.action && (
        <button type="button" class="link" data-toast-action onClick={() => toasts.act()}>
          {t.action.label}
        </button>
      )}
    </div>
  ) : null;
}

/** An id-only address (`/chat/:room`…) goes where it belongs as soon as
 * the page can say, in its place in history. */
function useFind(r: Route): string | null {
  useSubscribe((fn) => chat.subscribe(fn));
  useSubscribe((fn) => issues.subscribe(fn));
  useSubscribe((fn) => runs.subscribe(fn));
  const to = r.page === "find" && session.state === "ready" ? resolve(r) : null;
  // An issue's or a run's project is its own to say: read it once.
  const ask = r.page === "find" && (r.what === "issue" || r.what === "run") && session.state === "ready" && !to ? (r.what === "issue" ? r.issue : r.run) : null;
  // The one that couldn't be read, while the address names it: going
  // anywhere else and back asks again.
  const [lost, setLost] = useState<string | null>(null);
  useEffect(() => {
    setLost(null);
    let live = true;
    if (ask) (ask.startsWith("run_") ? runs.get(ask) : issues.get(ask)).catch(() => live && setLost(ask));
    return () => void (live = false);
  }, [ask]);
  // Not after a Back: an effect runs after the paint, and a Back before
  // then has left the page it was found for (Arugula #1074).
  const pops = popCount();
  useEffect(() => {
    if (to && popCount() === pops) arrive(to);
  }, [to, pops]);
  return lost;
}

/** The app opened at `/` (not a step to it inside the page): it opens your
 * last project's Overview (Arugula #989, decision 4; #1617). Not Projects'
 * `/?back` that lands on the list: the list is where it asked for
 * (Arugula #2394). */
let reopening = loadedAt === "/";

/** Keep where you are, per project (the switcher opens a project there);
 * and on opening the app, go to your last project's Overview once your prefs
 * and projects have loaded. With no project kept, your one project's
 * Overview: a new account's, just signed in (Arugula #2077). With several,
 * the list stays. */
function useWhereIWas(r: Route) {
  useSubscribe(subscribeSeen);
  // Routed loads the session, and isn't drawn while this waits for it.
  useEffect(() => void (session.state === null && session.load()), []);
  const ready = session.state === "ready";
  const path = location.pathname + location.search;
  useEffect(() => {
    if (r.page !== "home") reopening = false;
    notePlace(r, path);
  }, [path]);
  useEffect(() => {
    // No projects listed yet: wait for them rather than settle on the list.
    if (!reopening || r.page !== "home" || r.to || !ready || !seenReady() || !session.projects.length) return;
    reopening = false;
    const project = homeProject(session.projects, lastProject());
    if (!project) return;
    go(pathOf({ page: "project", project }, names), true);
  }, [r.page, ready, seenReady(), session.projects.length]);
}

/** The tab's title for the route (UI audit #159), as names arrive. */
function useTitle(r: Route) {
  useSubscribe((fn) => where.subscribe(fn));
  // A Doc renamed here or by someone else reaches its tab (#979).
  useSubscribe((fn) => projectDocs.subscribe(fn));
  const title = titleOf(r, {
    project: (id) => session.project(id)?.name,
    issue: (id) => issues.known(id),
    doc: (id) => projectDocs.title(id),
    run: (id) => {
      const x = runs.known(id);
      return x ? runTitle(x.op) : null;
    },
    room: roomTitle,
    team: names,
    shown: barProject(r),
  });
  useEffect(() => void (document.title = title), [title]);
}

/** Where a page that moved is now: the Sessions page folded into Boards
 * (Arugula #1082), Build's panes into Machines (#1346), every project's
 * Boards and Docs into a project's (Lift 5a, 6b). Here, not in an effect of its own, which raced this one:
 * the slug's rewrite ran after it and put the old address back (Arugula
 * #1155). */
function movedPage(r: Route): Route {
  if (r.page === "sessions") return { page: "boards", project: r.project };
  // Every project's Boards (`/boards`, `?all=1`) is the current project's, else your first's (Lift 5a, Arugula #1525).
  if (r.page === "all-boards" && !r.board) {
    const here = currentProject();
    const project = here && session.project(here) ? here : session.projects[0]?.id;
    if (project) return { page: "boards", project };
  }
  // Every project's Docs (`/docs`, `?all=1`) is one project's (Lift 6b); `?shared=1` stays, at Shared by you.
  if (r.page === "docs" && !r.project && !r.shared) {
    const home = docsHome();
    if (home) return { page: "docs", project: home.id };
  }
  // A team's old page is its project's chat (Lift 7), once the page knows it.
  if (r.page === "team") {
    const project = teamProject(r.team);
    if (project) return { page: "chat", project };
  }
  // Build's list of panes (#1083) is the Machines page (Arugula #1346).
  if (r.page === "machines" && r.at.at === "panes") return { ...r, at: { at: "machines" } };
  // The Runs list is Running, over Machines; a spec's, its project's Settings' Runs (Lift 6a, Arugula #1483). A run keeps its page.
  if (r.page === "runs") return r.spec ? { page: "settings", scope: "project", project: r.project, section: "runs" } : { page: "machines", project: r.project, at: { at: "machines", running: true } };
  return r;
}

/** Put the address's slugs right once the names are known: only the ids
 * are read, so an old slug lands, and the bar shows the current one. An id
 * whose name isn't known yet (a Doc's, until it's read) keeps the slug it
 * has, so loading a page doesn't take it off the address and put it back. A
 * room of another project's goes to its own (UI audit #169), and a page that
 * moved to its new address. The hash stays: it can name a Doc's tab. */
function useSlug(r: Route) {
  // An issue, Doc or board moved by a split goes to its new project's address (Arugula #972).
  useSubscribe((fn) => homes.subscribe(fn));
  useSubscribe((fn) => issues.subscribe(fn));
  const known = (id: string) => names(id) ?? slugIn(location.pathname, id);
  const want = r.page === "missing" || r.page === "find" || (r.page === "home" && r.to) ? null : (roomElsewhere(r) ?? movedHome(r) ?? pathOf(movedPage(r), known));
  // Not after a Back, nor after a step to elsewhere: the effect runs after
  // the paint, and a Back (or Escape's step to the Overview) before then
  // would have it replace the entry gone to with this page's (Arugula #1074).
  const pops = popCount();
  const pushes = pushCount();
  // Nor, in Chat, after a step from one room to another in place (`j`): the
  // room it was drawn for is gone, so its fix would undo the step.
  const drawn = location.pathname + location.search;
  const chatting = r.page === "chat" || r.page === "dm";
  useEffect(() => {
    const now = location.pathname + location.search;
    // Settings' `#section` is in the path now (Arugula #1104): the hash goes.
    if (want && want !== now && (!chatting || now === drawn) && popCount() === pops && pushCount() === pushes && session.state === "ready") go(want + (r.page === "settings" ? "" : location.hash), true);
  }, [want, pops, session.state]);
}
