// The platform page's `PlatformApi` (M150): what chat reaches this page
// through. It has no machines: a pane's chip shows its quote and says where
// the pane is, and opening one is the shell's (a link to control's page).
// Its links are paths ("Platform URLs are ids with cosmetic slugs").

import { noMachines, type PlatformApi, type PlatformTeam } from "../shared/platform-api";
import { PlatformBar } from "./bar";
import { ChiefStrip } from "./chief-strip";
import { arrive, chatGo, leaveChatTo, openedInApp, openingChat, swipeDown, swipeGo, swipeUp } from "./chat-nav";
import { chatProject, currentProject, lastTeamProject } from "./current-project";
import { names, roomPath } from "./links";
import { current, go, pathOf, type Route } from "./router";
import { controlOrigin, session } from "./session";
import { toast } from "./toast";
import { openNewTeam } from "./new-team";
import { answerItem, memberName, useInbox, useProjectInbox } from "./inbox";
import { barProject } from "./where";

const chatIn = (view?: "activity" | "saved" | "search" | "threads", q?: string, all?: boolean): Route | null => {
  // The project the bar is in (each has its own rooms, UI audit #169),
  // else a team's: the current one's (Arugula #882).
  const project = barProject(current()) ?? chatProject(session.projects, currentProject(), lastTeamProject()) ?? session.personal()?.id;
  return project ? { page: "chat", project, view, q, all } : null;
};

export const platformApi: PlatformApi = {
  teams: (): PlatformTeam[] =>
    session.projects.flatMap((p) => (p.team ? [{ team: p.team.id, role: p.team.role, roster: { name: p.team.name, members: p.team.members } }] : [])),
  subscribe: (fn) => session.subscribe(fn),
  projectName: (id) => session.project(id)?.name,
  newTeam: () => openNewTeam(),
  toast,
  nav: {
    openChat() {
      const r = chatIn();
      if (r) openingChat();
      go(r ? pathOf(r, names) : "/");
    },
    closeChat() {
      const project = barProject(current());
      if (project) leaveChatTo(project);
      else go("/");
    },
    openRoom: (room, msg, thread) => chatGo(roomPath(room, msg, thread)),
    openedInApp,
    resume: (room, thread) => arrive(roomPath(room, undefined, thread)),
    up: () => swipeUp(),
    down: () => swipeDown(),
    goTo: swipeGo,
    openChatView(view, q = "", all = false) {
      const r = chatIn(view, q, all);
      if (!r) return;
      // Typing in search replaces the entry, so Back doesn't step through it.
      const now = current();
      go(pathOf(r, names), view === "search" && now.page === "chat" && now.view === "search");
    },
    roomLink: (room, seq, thread) => `${location.origin}${roomPath(room, seq, thread)}`,
    roomHref: (room) => roomPath(room),
    boardHref: (project, board) => pathOf({ page: "board", project, board }, names),
    openBoard: (project, board) => go(pathOf({ page: "board", project, board }, names)),
    openGrants: () => go("/settings"),
  },
  ...noMachines,
  // A pane's chip opens on control's page, where the machines are.
  goToPane: () => toast(`Panes open on your machines (${new URL(controlOrigin()).host})`),
  goToSession: () => toast(`Sessions open on your machines (${new URL(controlOrigin()).host})`),
  Bar: PlatformBar,
  // The chief of staff's strip over a work section's agent column (Arugula #2466).
  ChiefStrip,
  controlHref: (hash) => `${controlOrigin()}/#${hash}`,
  sessionHref: (project, ses) => pathOf({ page: "session", project, session: ses }, names),
  // A board's Needs you and its card take the agents' items on its issues from here (Arugula #1469).
  inbox: { use: useProjectInbox, useAll: () => useInbox().inbox, me: () => session.me?.account ?? null, name: memberName, answer: answerItem },
};
