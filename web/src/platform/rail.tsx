// The app's rail (#377; the project-rooted rail of Arugula #989; one
// button per place since Arugula #1345; the kit's since Lift 3, #1479): the
// same one as a machine's own page's (shared/kit/frame/rail), down the left
// on a computer. At its top the active team's avatar (in Personal, the
// project's), whose menu switches team or project, over the marks of that
// team's projects only; the rail wears its identity color (Arugula #2188).
// Then the places: Overview, Boards, Docs,
// Machines and Chat; at the foot the Inbox, Settings and you. A place's
// views are the bar's (`PlaceViews`), beside the path to where you are
// (./bar). A phone has no rail: the places are a bar along the bottom
// (`PhoneTabs`), and the Inbox a bell in the top bar (`PhoneInbox`). On its
// side (Arugula #1608) the bottom is too short to give away, so they're a
// slim rail down the left instead (`PhoneRail`). A phone's places are
// navigation option B's (Arugula #1813): Home (the Overview's route), Boards,
// ＋ (New's sheet: tell a board, or a new idea), Chat and More, whose sheet
// holds Docs, Machines, Running, Look and Settings.

import type { ComponentChildren } from "preact";
import { chat } from "../shared/chat-store";
import { chatUnread, projectUnread } from "../shared/chat/unread";
import { isAgentsRoom } from "../shared/chat/agent-rooms";
import { control } from "../shared/controls";
import { useBinding } from "../shared/keys";
import { usePlatformApi } from "../shared/platform-api";
import { usePhone, usePhoneLandscape, useSubscribe } from "../shared/ui/hooks";
import { BellIcon, BoardsIcon, ChatIcon, DocsIcon, MachinesIcon, Mark, MoreIcon, OverviewIcon, PlusIcon, SettingsIcon } from "../shared/ui/icons";
import { useState } from "preact/hooks";
import { NewSheet } from "./new-sheet";
import { menuBelow, openMenu, type MenuItem } from "../shared/ui/menu";
import { Avatar } from "../shared/kit/avatar";
import { openAppearance } from "../shared/ui/appearance";
import { Rail, type ProjectMark, type RailPlace } from "../shared/kit/frame/rail";
import { Count } from "../shared/ui/state-chip";
import { AccountButton, chatPath, sectionOf } from "./bar";
import { chatTeam } from "./chat-scope";
import { currentProject, entryPath, onCurrentProject } from "./current-project";
import { useInboxCounts } from "./inbox";
import { openNewTeam, TEAM_GIVES } from "./new-team";
import { leftAt } from "./goto-source";
import { ownerKey, owners, type Owner } from "./owners";
import type { PlatformProject } from "../shared/proto.gen";
import { KEPT_STATE, placeOf } from "./places-kept";
import { names, roomPath } from "./links";
import { follow, go, pathOf, useRoute, type Route } from "./router";
import { controlOrigin, session } from "./session";
import { openGoTo } from "../shared/kit/frame/goto";
import { surfacesFor } from "../shared/surfaces";
import { subscribeSeen } from "../shared/seen";
import { barProject, where } from "./where";

/** A place on the rail or the phone's bar, or a view in a place's bar. */
interface PlaceLink {
  key: string;
  label: string;
  tip: string;
  icon?: ComponentChildren;
  to: string;
  here: boolean;
  count?: { n: number; mention: boolean };
}

/** The rail's places (Arugula #1345). */
export type PlaceKey = "overview" | "boards" | "docs" | "machines" | "chat";

const none = { n: 0, mention: false };

/** The places and their views, for the project the page is in (else the
 * current one, else Personal's), as the rail, the bar and the phone's bar
 * draw them. */
function usePlaces() {
  useSubscribe((fn) => session.subscribe(fn));
  useSubscribe((fn) => chat.subscribe(fn));
  useSubscribe((fn) => where.subscribe(fn));
  useSubscribe(onCurrentProject);
  useSubscribe(subscribeSeen);
  const r = useRoute();
  const { Machines } = usePlatformApi();
  // The only count across projects: the server's, as it is (Lift 6d, #1486).
  const inbox = useInboxCounts();
  const shown = barProject(r);
  const p = session.project(shown);
  // As the bar does: an id that's none of the reader's lights no place.
  const unknown = !!shown && !p && session.state === "ready";
  const section = unknown ? null : sectionOf(r);
  const project = p ?? session.project(currentProject()) ?? session.personal();
  const at = (page: "project" | "boards" | "docs" | "workspaces") => (project ? pathOf({ page, project: project.id } as Route, names) : "/");
  const talk = !unknown ? chatUnread(chat.rooms, chatTeam(p, project)) : none;
  const chatTo = shown ? chatPath(shown) : entryPath("chat", project, names);
  // What's new in the threads on the project's issues (Boards).
  const issues = !unknown && project && chat.on !== false ? projectUnread(chat.rooms, project.id, "iss_") : none;

  // The machines are the app's own places where it has them; else control's page.
  const m = r.page === "machines" ? r.at : null;
  const machines = !!Machines && !!project;
  // Machines opens on the Machines page (Arugula #1346); a pane opens on its machine's page.
  const machinesTo = machines ? pathOf({ page: "machines", project: project.id, at: { at: "machines" } }, names) : `${controlOrigin()}/`;
  // The Overview has no views of its own: Swarm, its other one, went in Lift 6a (#1483).
  const overviewViews: PlaceLink[] = [];
  // Workspaces are Machines' (Arugula #1082); what runs is the top bar's Running (the Runs tab went in Lift 6a, #1483).
  const machineViews: PlaceLink[] = !machines
    ? []
    : [
        { key: "machines", label: "Machines", tip: "Machines: every machine's sessions and panes", to: machinesTo, here: !!m },
        ...(session.hosted ? [{ key: "workspaces", label: "Workspaces", tip: "Workspaces: this project's cloud workspaces", to: at("workspaces"), here: section === "workspaces" }] : []),
      ];
  const places: (PlaceLink & { key: PlaceKey; views: PlaceLink[] })[] = [
    // A deploy's page opens from a link (its Needs-you row, a push): it's the Overview's.
    { key: "overview", label: "Overview", tip: "Overview: this project's work", icon: <OverviewIcon />, to: at("project"), here: section === "home", views: overviewViews },
    { key: "boards", label: "Boards", tip: "Boards: this project's boards and tickets", icon: <BoardsIcon />, to: at("boards"), here: section === "boards", count: issues, views: [] },
    { key: "docs", label: "Docs", tip: "Docs: this project's Docs", icon: <DocsIcon />, to: at("docs"), here: section === "docs", views: [] },
    { key: "machines", label: "Machines", tip: "Machines: your team's computers, their panes, cloud workspaces and runs", icon: <MachinesIcon />, to: machinesTo, here: !!m || section === "workspaces", views: machineViews },
    { key: "chat", label: "Chat", tip: "Chat: your team's rooms", icon: <ChatIcon />, to: chatTo, here: section === "chat", count: talk, views: [] },
  ];
  const foot: PlaceLink[] = [
    { key: "inbox", label: "Inbox", tip: "Inbox: what wants you, across your projects", icon: <BellIcon />, to: "/inbox", here: section === "inbox", count: { n: inbox.all, mention: false } },
    // Settings at the project you're in (Arugula #2594), else yours; account settings are also the avatar's menu.
    { key: "settings", label: "Settings", tip: shown ? "Settings: this project's" : "Settings", icon: <SettingsIcon />, to: shown && project ? pathOf({ page: "settings", scope: "project", project: project.id }, names) : "/settings", here: section === "settings" },
  ];
  // A phone's places (Arugula #1813): Home is the Overview's route, with
  // what's for you in the project on it; Docs, Machines, Running, Look and
  // Settings are More's.
  const forYou = project ? (inbox.by.get(project.id) ?? 0) : 0;
  const more = (from: HTMLElement) => {
    const items: MenuItem[] = [
      { label: "Docs", run: () => go(at("docs")), current: section === "docs", attrs: { "data-more-docs": "" } },
      { label: "Machines", run: () => (external(machinesTo) ? location.assign(machinesTo) : go(machinesTo)), current: !!m || section === "workspaces", attrs: { "data-more-machines": "" } },
      ...(machines ? [{ label: "Running", detail: "What runs in the project", run: () => go(pathOf({ page: "machines", project: project!.id, at: { at: "machines", running: true } }, names)), attrs: { "data-more-running": "" } }] : []),
      { label: "Look", detail: "This device's theme", run: openAppearance, attrs: { "data-more-look": "" } },
      { label: "Settings", run: () => go(foot[1]!.to), current: section === "settings", attrs: { "data-more-settings": "" } },
    ];
    openMenu(menuBelow(from), items, from);
  };
  const phonePlaces: PhoneLink[] = [
    { ...places[0]!, label: "Home", tip: "Home: what needs you, your boards and people", count: forYou ? { n: forYou, mention: false } : undefined },
    places[1]!,
    places[4]!,
    { key: "more", label: "More", tip: "More: Docs, Machines, Running, Look and Settings", icon: <MoreIcon size="lg" />, to: "", here: section === "docs" || section === "settings" || !!m || section === "workspaces", more },
  ];
  return { places, foot, project, shown, phonePlaces };
}

/** A phone's places, ＋ among them, and New's sheet while it's open (Arugula #1813). */
function usePhonePlaces() {
  const { phonePlaces, project } = usePlaces();
  const [adding, setAdding] = useState(false);
  const plus: PhoneLink = { key: "new", label: "New", tip: "New: tell a board, or a new idea", icon: <PlusIcon size="lg" />, to: "", here: false, more: () => setAdding(true) };
  const places = project ? [...phonePlaces.slice(0, 2), plus, ...phonePlaces.slice(2)] : phonePlaces;
  return { places, sheet: adding && project && <NewSheet project={project.id} close={() => setAdding(false)} /> };
}

/** A phone's place: a link, or a sheet (More's, New's). */
type PhoneLink = PlaceLink & { more?: (from: HTMLElement) => void };

const external = (to: string) => /^https?:/.test(to);

const railPlace = (p: PlaceLink): RailPlace => ({
  key: p.key,
  label: p.label,
  tip: p.tip,
  icon: p.icon,
  here: p.here,
  count: p.count,
  href: p.to,
  // Control's page is a page load; the rest are this page's.
  onClick: external(p.to) ? undefined : () => go(p.to),
});

/** Open `p` where you left it, else at its Overview. */
function openProject(p: PlatformProject) {
  const kept = placeOf(p.id);
  if (kept) go(kept, false, KEPT_STATE);
  else go(pathOf({ page: "project", project: p.id }, names));
}

/** The active team's projects as the rail's marks (v6; one team's since
 * Arugula #2188): each with what's for you there and where you left it. */
function useMarks(owner: Owner | undefined, shown: string | undefined): ProjectMark[] {
  const counts = useInboxCounts();
  return (owner?.projects ?? []).map((p) => ({ id: p.id, name: p.name, here: p.id === shown, count: counts.by.get(p.id) ?? 0, left: leftAt(placeOf(p.id)), go: () => openProject(p) }));
}

/** Whose the rail is (Arugula #2188): the team the active project is in, or,
 * in Personal, which has no avatar of its own, the project. Its id picks the
 * rail's identity color. */
function whose(owner: Owner, project: PlatformProject) {
  return owner.kind === "team" ? { id: owner.key, name: owner.name } : { id: project.id, name: project.name };
}

/** The rail's top (Arugula #2188): the active team's or project's avatar, in
 * Arugula's mark's place. Its menu switches team (to the team's first
 * project, where you left it), or project in this team, makes a new team
 * (Arugula #2335: where you'd look for one), or opens every project's list
 * or Arugula's home. */
function TeamSwitch({ all, owner, project }: { all: Owner[]; owner: Owner; project: PlatformProject }) {
  const who = whose(owner, project);
  const open = (from: HTMLElement) => {
    const teams = all.filter((o) => o.projects.length > 0);
    const items: MenuItem[] = [
      { header: "Teams" },
      ...teams.map((o) => ({
        label: o.kind === "personal" ? "Personal" : o.name,
        detail: o.projects.length === 1 ? "1 project" : `${o.projects.length} projects`,
        current: o.key === owner.key,
        attrs: { "data-switch-team": o.key },
        run: () => o.key !== owner.key && openProject(o.projects[0]!),
      })),
      { label: "New team…", hint: TEAM_GIVES, attrs: { "data-switch-new-team": "" }, run: () => openNewTeam() },
      { header: owner.kind === "personal" ? "Personal" : owner.name, name: true },
      ...owner.projects.map((p) => ({ label: p.name, current: p.id === project.id, attrs: { "data-switch-project": p.id }, run: () => p.id !== project.id && openProject(p) })),
      "separator",
      { label: "All projects…", run: () => openGoTo("projects"), attrs: { "data-switch-all": "" } },
      { label: "Arugula home", run: () => go("/"), attrs: { "data-switch-home": "" } },
    ];
    openMenu(menuBelow(from), items, { from, label: "Switch team or project", attrs: { "data-team-menu": "" } });
  };
  return (
    <button
      type="button"
      class="k-rail-brand is-team"
      data-rail-brand
      data-rail-team={who.id}
      aria-label={`${who.name}: switch team or project`}
      aria-haspopup="menu"
      onClick={(e) => open(e.currentTarget)}
    >
      <Avatar name={who.name} id={who.id} />
    </button>
  );
}

export function PlatformRail() {
  const { places, foot, project, shown } = usePlaces();
  const all = owners(session.projects);
  const owner = project ? all.find((o) => o.key === ownerKey(project)) : undefined;
  const marks = useMarks(owner, shown);
  // `g a`: the project's #agents, from anywhere (a board and Chat have their own).
  const agents = project && chat.on !== false ? chat.rooms.find((r) => isAgentsRoom(r, project.id)) : undefined;
  useBinding(agents ? { ...control("go.agents"), run: () => go(roomPath(agents.id)) } : null, [agents?.id]);
  // Arugula's mark until there's a project to be in.
  const brand =
    owner && project ? (
      <TeamSwitch all={all} owner={owner} project={project} />
    ) : (
      <a class="k-rail-brand" data-rail-brand href="/" title="Arugula: your projects" aria-label="Arugula" onClick={(e) => follow(e, "/")}>
        <Mark />
      </a>
    );
  const shows = surfacesFor(session.me?.account, shown).rail;
  // What's for you in the project you're in is on its Overview, not its mark; another's stays on its mark (#1617). Not the phone's bar.
  const here = marks.find((m) => m.here)?.count ?? 0;
  const railPlaces = places.map((p) => (p.key === "overview" && here ? { ...p, count: { n: here, mention: false } } : p));
  const railMarks = marks.map((m) => (m.here ? { ...m, count: 0 } : m));
  return <Rail brand={brand} tint={owner && project ? whose(owner, project).id : undefined} marks={railMarks} onProjects={() => openGoTo("projects")} places={railPlaces.filter((p) => shows.includes(p.key)).map(railPlace)} foot={foot.map(railPlace)} me={<AccountButton />} />;
}

/** The place you're in's views, in the bar (Arugula #1345): the Overview's
 * Swarm, Machines' Runs and Workspaces, as a machine's page has its own
 * (shell/ui/places' MachinePlaces). Boards, Docs and Chat have none. */
export function PlaceViews() {
  const { places } = usePlaces();
  // A lone view is the place itself, which the breadcrumb (a phone's bottom tab) names already (Arugula #1620, #1718).
  const place = places.find((s) => s.here && s.views.length > 1);
  if (!place) return null;
  return (
    <nav class="places" aria-label={`${place.label}'s views`} data-place-views={place.key}>
      {place.views.map((p) => (
        <a
          key={p.key}
          class={p.here ? "place frame-place here" : "place frame-place"}
          href={p.to}
          title={p.tip}
          aria-current={p.here ? "page" : undefined}
          {...{ [`data-view-${p.key}`]: "" }}
          onClick={(e) => !external(p.to) && follow(e, p.to)}
        >
          {p.label}
          {!!p.count?.n && <Count for={p.count.mention ? "mention" : "you"} class="count-after">{p.count.mention ? `@${p.count.n}` : p.count.n}</Count>}
        </a>
      ))}
    </nav>
  );
}

/** The phone's bar along the bottom (decision 15; Arugula #1345; option
 * B, Arugula #1813): Home, Boards, Chat and More. A place's views are the
 * top bar's; the Inbox is its bell (`PhoneInbox`). */
export function PhoneTabs() {
  const { places: phonePlaces, sheet } = usePhonePlaces();
  return (
    <>
      <nav class="app-tabs" aria-label="Places" data-phone-tabs>
        {phonePlaces.map((p) => {
          const inner = (
            <>
              {p.icon}
              <span>{p.label}</span>
              {!!p.count?.n && <span class={p.count.mention ? "k-rail-count is-mention" : "k-rail-count"} data-count>{p.count.mention ? `@${p.count.n}` : p.count.n}</span>}
            </>
          );
          const attrs = { class: p.here ? "app-tab here" : "app-tab", "aria-current": p.here ? ("page" as const) : undefined, [`data-tab-${p.key}`]: "" };
          return p.more ? (
            <button key={p.key} type="button" {...attrs} aria-haspopup={p.key === "more" ? "menu" : "dialog"} onClick={(e) => p.more!(e.currentTarget)}>
              {inner}
            </button>
          ) : (
            <a key={p.key} {...attrs} href={p.to} onClick={(e) => !external(p.to) && (e.preventDefault(), go(p.to))}>
              {inner}
            </a>
          );
        })}
      </nav>
      {sheet}
    </>
  );
}

/** A phone on its side's places (Arugula #1608): the bottom bar's, as
 * the kit's rail draws them, slim, down the left. The top bar keeps the
 * projects, the Inbox's bell and you, as it does upright. */
export function PhoneRail() {
  const { places: phonePlaces, sheet } = usePhonePlaces();
  return (
    <>
      <Rail slim places={phonePlaces.map((p) => (p.more ? { ...railPlace(p), href: undefined, onClick: () => p.more!(document.querySelector<HTMLElement>(`[data-phone-rail] [data-open-${p.key}]`)!) } : railPlace(p)))} foot={[]} />
      {sheet}
    </>
  );
}

/** The Inbox on a phone (Arugula #1345): a bell in the top bar, with its count. */
export function PhoneInbox() {
  const { foot } = usePlaces();
  const inbox = foot.find((p) => p.key === "inbox")!;
  const n = inbox.count?.n ?? 0;
  return (
    <a
      class={inbox.here ? "platform-inbox-bell here" : "platform-inbox-bell"}
      href={inbox.to}
      title={inbox.tip}
      aria-label={n ? `Inbox, ${n}${inbox.count?.mention ? ", for you" : ""}` : "Inbox"}
      aria-current={inbox.here ? "page" : undefined}
      data-phone-inbox
      onClick={(e) => follow(e, inbox.to)}
    >
      <BellIcon />
      {!!n && <span class={inbox.count?.mention ? "k-rail-count is-mention" : "k-rail-count"} data-count>{inbox.count?.mention ? `@${n}` : n}</span>}
    </a>
  );
}

/** The page's body beside its rail: the rail on a computer; on a phone, the
 * bar along the bottom instead, unless `tabs` is false (a machine's page,
 * whose key bar has the bottom). On its side, the slim rail on every page:
 * it takes none of the bottom. */
export function WithRail({ children, tabs = true }: { children: ComponentChildren; tabs?: boolean }) {
  const phone = usePhone();
  const side = usePhoneLandscape();
  return (
    <>
      {!phone && <PlatformRail />}
      {phone && side && <PhoneRail />}
      <div class="ws-shell-body platform-body">{children}</div>
      {phone && !side && tabs && <PhoneTabs />}
    </>
  );
}
