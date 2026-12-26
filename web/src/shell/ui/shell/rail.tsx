// The rail down the left of a machine's own page (M108, #1023): control's
// page and a daemon's. The app's places (Arugula #1345, as the app's rail:
// platform/rail.tsx): Overview, Boards, Docs and Chat are the app's (the
// platform page's, M153), and Machines is this page, its views the bar's
// (MachinePlaces). Arugula's mark (this machine on the Machines page,
// Arugula #1349; what it means everywhere is #849's) is above them,
// the Inbox and Settings at the foot. The app's places are only where
// control has a platform page.
// It stays while agents cover the panes, so the way back is
// always in one place, and Machines goes back to the session's last tab and
// pane (the routes never change the selection). The rail itself is the
// kit's (shared/kit/frame/rail.tsx); this builds this page's items, and
// you're its foot (Lift 3).

import type { ComponentChildren } from "preact";
import { useEffect, useState } from "preact/hooks";
import type { Client } from "../../client";
import { directory } from "../../hosts";
import { openSettings } from "../settings-route";
import { Rail as KitRail, type RailPlace } from "../../../shared/kit/frame/rail";
import { AccountButton } from "../app-bar";
import { openPlatform, platformHref } from "../../platform-links";
import { BOARDS_TO, DOCS_TO, INBOX_TO, PROJECTS_TO, chatUnread, closePlace, currentPlace, hasChat, machinesAt, openChat, openMachinesAt, useChatTick, type Place } from "../place-links";
import { countView } from "../../../shared/telemetry";
import { BellIcon, BoardsIcon, ChatIcon, DocsIcon, MachinesIcon, Mark, OverviewIcon, SettingsIcon } from "../../../shared/ui/icons";
import { focusSessionSearch } from "./prefs";
import { firstStartHome } from "../conversations";

/** Re-render on any route change (a place closes without a
 * hashchange). */
export function usePlace(client: Client): Place {
  useChatTick(client);
  const [, tick] = useState(0);
  useEffect(() => {
    const fn = () => tick((t) => t + 1);
    addEventListener("hashchange", fn);
    return () => removeEventListener("hashchange", fn);
  }, []);
  return currentPlace();
}

export function Rail({ client }: { client: Client }) {
  const at = usePlace(client);
  const threads = hasChat();
  const { n, mention } = threads ? chatUnread() : { n: 0, mention: false };
  const host = directory.current || "this machine";
  const settings = () => {
    countView("settings");
    openSettings();
  };
  const machines = () => {
    if (at !== "panes") closePlace(at);
    // From Your work on a first start, to its shell: picking it ends that home.
    else if (firstStartHome(client)) client.selectSession(client.shownSessions()[0].id);
    else client.viewOf(client.active() ?? -1)?.focus();
  };
  /** One of the app's places, where control has a platform page (the
   * current project's, which it knows, Arugula #880): its own tab, or this
   * window in the app (openPlatform); a modified click is the browser's. */
  const app = (to: string, label: string, tip: string, key: string, icon: ComponentChildren): RailPlace | false => {
    const href = platformHref(to);
    return !!href && { key, label, tip, here: false, icon, href, target: "arugula-platform", onClick: () => openPlatform(to) };
  };
  const items: (RailPlace | false)[] = [
    app(PROJECTS_TO, "Overview", "Overview: your project's work", "overview", <OverviewIcon />),
    app(BOARDS_TO, "Boards", "Boards: your project's boards and tickets", "boards", <BoardsIcon />),
    app(DOCS_TO, "Docs", "Docs: your project's Docs", "docs", <DocsIcon />),
    // This page: the panes, this machine's Docs and recipes.
    // Not while Your work is the first start's home (Arugula #2421): that isn't Machines.
    { key: "machines", label: "Machines", tip: "Machines: your panes and your team's machines", here: at !== "settings" && !firstStartHome(client), icon: <MachinesIcon />, onClick: machines },
    threads && {
      key: "chat",
      label: "Chat",
      tip: "Chat: your team's rooms, and every thread on every machine",
      here: false,
      icon: <ChatIcon />,
      count: { n, mention },
      onClick: () => openChat(),
    },
  ];
  // This machine's sessions: on the Machines page, at it; a machine on its
  // own has none, and its sidebar's search is.
  const onMachines = !!machinesAt(client);
  const brand = (
    <button
      class="k-rail-brand"
      data-rail-brand
      aria-label={onMachines ? `Arugula: ${host} on Machines` : `Arugula: search the sessions on ${host}`}
      title={onMachines ? `${host} on Machines: its sessions, tabs and panes` : `Search the sessions on ${host}`}
      data-open-mark
      onClick={() => openMachinesAt(client) || focusSessionSearch()}
    >
      <Mark />
    </button>
  );
  const bottom: (RailPlace | false)[] = [
    app(INBOX_TO, "Inbox", "Inbox: what wants you, across your projects", "inbox", <BellIcon />),
    { key: "settings", label: "Settings", tip: "Settings: this device, this machine and your account", here: at === "settings", icon: <SettingsIcon />, onClick: settings },
  ];
  return <KitRail brand={brand} places={items.filter((i): i is RailPlace => !!i)} foot={bottom.filter((i): i is RailPlace => !!i)} me={<AccountButton client={client} onRail />} />;
}
