// What the platform's views (chat: web/src/platform/) reach the page
// they're drawn on through (M147). The shell gives one built on its fleet
// and its control session (web/src/shell/platform-api.tsx); the platform
// page (M150) gives one with no machines at all.
// The views never import the fleet, the daemon client or control's signing
// code: what they need of them is here, and CI checks it (M148).

import { createContext, type ComponentChildren, type ComponentType } from "preact";
import { useContext } from "preact/hooks";
import type { PaneQuote } from "./chat-store";
import type { ChiefLive } from "./chief-of-staff";
import type { MachineAt } from "./machine-paths";
import type { AgentPanelProps } from "./kit/panel";
import type { ChiefStripProps } from "./kit/work-frame";
import type { Inbox, InboxItem } from "./proto";

/** Where a project's Overview is zoomed in to (Arugula #1287): a board
 * (its Board level), a card on it, or a session on no card by its key on
 * the Overview (its Work level). None: its Project level. */
export type OverviewZoom = { board: string; card?: string } | { session: string };

/** A team this account is in, as the platform's views read it: control's
 * `Team` has these and more. */
export interface PlatformTeam {
  team: string;
  role: string | null;
  roster: { name: string; members: { account: string; name: string }[] };
  /** What the team calls each member, by account. */
  names?: Record<string, string>;
}

/** Needs you, the one list (Arugula #1654): the project's Inbox, the same
 * rows and count on every page. `here` pulls the page's own rows to the top
 * under its label, never hiding the rest; `tabOf` says which tab on this
 * page an item waits in; `peek` is told of the row the keys move to;
 * `open`, the row a link names. */
export interface NeedsYouProps {
  project: string;
  /** `ref`: a row's quiet reference where the page knows it better than the item (a board's `#issue`). */
  here?: { label: string; has(i: InboxItem): boolean; ref?(i: InboxItem): string | undefined };
  tabOf?: (i: InboxItem) => { n: number; go: () => void } | null;
  peek?: (i: InboxItem) => void;
  /** The item a link names (a board's ask), drawn open and in view once it's listed. */
  open?: string;
  /** One line ("Needs you 3" and what's first) until it's clicked open: a page for reading (a Doc's). */
  folded?: boolean;
  /** Over the agent panel (the Overview's, a board's): a Minimize in its
   * head folds it to its line, kept per person (Arugula #2384). */
  minimize?: boolean;
}

/** One of the reader's machines, by control's id for it. */
export interface PlatformMachine {
  name: string;
  /** Whether it answers now. */
  up: boolean;
}

/** One of the reader's own machines that answers, and its panes, for
 * Open anything's shells and agents (Arugula #1602). `machine` is
 * control's id for it, as a place's terminal pane names it. */
export interface MachinePanes {
  machine: string;
  name: string;
  panes: { pane: number; title: string; agent: boolean; last: number }[];
}

/** Where the platform's chat links and buttons go: the shell's `#chat`
 * routes, or the platform page's paths. */
export interface ChatNav {
  /** Every room, from the top. */
  openChat(): void;
  closeChat(): void;
  /** A room, at message `msg`; with `thread`, the thread of that message
   * beside it (#106), and `msg` a reply in it to show. */
  openRoom(room: string, msg?: number, thread?: number): void;
  /** Activity, the threads I follow, or search results for `q`. */
  openChatView(view: "activity" | "saved" | "search" | "threads", q?: string, all?: boolean): void;
  /** A phone's swipe between levels (#816); a host that omits them has none.
   * `up`: where a swipe right goes (null: nowhere). `down`: where a swipe
   * left goes (null: nowhere, the drag rubber-bands). `goTo` commits one. */
  up?(): string | null;
  down?(): string | null;
  goTo?(path: string): void;
  /** Open chat where the person left it (#965): the room (and thread), with
   * the levels above it beneath, so Back climbs. A host that omits it
   * opens the list. */
  resume?(room: string, thread?: number): void;
  /** Whether chat was opened from inside the app (the rail's Chat, the Chat
   * tab) rather than by its address; says so once per opening. On a phone
   * only these resume: a page load of the list is the list. */
  openedInApp?(): boolean;
  /** A message's link, to copy; a reply's names its thread. */
  roomLink(room: string, seq: number, thread?: number): string;
  /** A room's address, for its row's `href` (UI audit #185). */
  roomHref(room: string): string;
  /** A board's page, for its channel's "Open the board" (Arugula #1522); a
   * host with no board pages omits it. */
  boardHref?(project: string, board: string): string;
  /** Go to a board's page, in the page (with `boardHref`). */
  openBoard?(project: string, board: string): void;
  /** Where the reader gives their machines' agents access to rooms (a
   * room's agents chip links here); a host with no such page omits it. */
  openGrants?(): void;
}

/** The Running drawer's opener (Lift 6a, #1483): `project` for its CI runs
 * and alerts and its machines; `opened`, open from the address
 * (`/p/:project/machines?running`, where the Runs list's lands), and
 * `closed` told when it closes, to take that off the address. `bare`:
 * the drawer alone, with no opener (a phone's bar, which has no room for
 * one until #1612: the address opens it, Arugula #1620). */
export interface RunningProps {
  project: string | null;
  opened?: boolean;
  closed?: () => void;
  bare?: boolean;
}

/** Open the Running drawer from elsewhere on the page (the Overview's
 * footer, Arugula #1626): the top bar's opener listens, so there's one
 * drawer and one way to it. */
const runningWanted = new Set<() => void>();
export const openRunning = () => runningWanted.forEach((fn) => fn());
export function onOpenRunning(fn: () => void): () => void {
  runningWanted.add(fn);
  return () => void runningWanted.delete(fn);
}

export interface PlatformApi {
  /** The teams this account is in; none until they're known. */
  teams(): PlatformTeam[];
  /** Re-render on what the getters here read (teams, machines, panes). */
  subscribe(fn: () => void): () => void;
  toast(text: string): void;
  nav: ChatNav;
  /** The reader's machine, when this page reaches it. */
  machine(id: string | null | undefined): PlatformMachine | undefined;
  /** What a pane does, when this page sees it; "" otherwise. */
  paneTitle(machine: string | null | undefined, pane: number | string): string;
  /** A project's name, when this page has its projects (Arugula #1457):
   * a chief of staff's session is named by its project's id, and shown by
   * this. None: such a name shows as it is. */
  projectName?(id: string): string | undefined;
  /** New team… (Arugula #2335): where the page can make one, chat's word
   * for someone in no team ends with it. None: no such word. */
  newTeam?(): void;
  /** A session's name, when this page sees it; "" otherwise. */
  sessionName(machine: string | null | undefined, session: number | string): string;
  /** Show a pane (with the quote found in it), or a session. Says why not
   * when it can't. */
  goToPane(machine: string, pane: string, quote: string | null): void;
  goToSession(machine: string): void;
  /** The pane an agent's tab (`session`, as its post named it) is, on a
   * machine this page reaches; undefined when the page can't open it (not
   * the reader's, not shared with them, or no such tab now). `up` says
   * whether the machine answers. */
  agentPane(machine: string, session: string): { pane: string; up: boolean; mentionsOff?: boolean } | undefined;
  /** Act on the reader's own agent's pane (#653), through this page's own
   * connection to its machine: silence mentions of it,
   * allow them again, or stop its turn. Says why not when it can't. A page
   * with no machines leaves it out. */
  agentAct?(machine: string, pane: string, act: "silence" | "allow" | "stop"): Promise<string | null>;
  /** The page's bar, with what a view puts in it. */
  Bar: ComponentType<{ children?: ComponentChildren }>;
  /** Pick lines from one of the reader's panes to quote, where the page
   * reads panes; `can` says whether a machine is there to quote from. */
  quote?: { can(): boolean; Picker: ComponentType<{ close: () => void; take: (q: PaneQuote) => void }> };
  /** Where control's page opens `hash` (`pane=<machine>.<pane>`,
   * `machine=<id>`), for a page that isn't control's own; the shell omits
   * it and opens panes itself (`goToPane`). */
  controlHref?(hash: string): string;
  /** An agent session's own page (M257), where the page has one. */
  sessionHref?(project: string, ses: string): string;
  /** Docs kept on a machine (#517): the shell opens one in a block when it is on that machine (`here`), beside the board block's pane when `beside` is given, and the platform page omits this. */
  machineDoc?: { here(machine: string): boolean; open(machine: string, doc: string, beside?: number): void };
  /** A machine's library Docs, which only that machine moves (its `doc
   * move`, Arugula #971), where the page reaches the reader's own machines
   * (the app's): `watch` reads them, calling `fn` as they change, until its
   * answer is called; `here` says whether the page reaches `machine` now;
   * `move` gives one Doc to a team's project, and says why not when it
   * can't; `open` opens one on its machine, null once it has. A page without it sends the person to the machine. */
  machineDocs?: { watch(fn: () => void): () => void; here(machine: string): boolean; move(machine: string, doc: string, project: string): Promise<string | null>; open(machine: string, doc: string): Promise<string | null> };
  /** The Docs the reader shared by link (Arugula #1315), as the machine
   * that shared each (control's id) knows them: its title, its URL (which
   * holds the key) and its pane. Where the page reaches the reader's own
   * machines (the app). `watch` reads them, calling `fn` as they change,
   * until its answer is called; `here` says whether `machine` answers now,
   * and `name` what it's called; `titles` is each link's Doc title, by
   * link id; `url` and `open` (the pane its Doc opened in) throw why not;
   * `unshare` is whether the machine took the link down itself. A page
   * without it shows the links with neither Open nor Copy link. */
  docLinks?: {
    watch(fn: () => void): () => void;
    here(machine: string): boolean;
    name(machine: string): string | undefined;
    titles(machine: string): Promise<Map<string, string>>;
    url(machine: string, link: string): Promise<string>;
    open(machine: string, link: string): Promise<number>;
    unshare(machine: string, link: string): Promise<boolean>;
  };
  /** One project's Inbox (Arugula #1469), where the page reads it (the
   * platform's): a board's Needs you and its card take the agents' items on
   * their issues from it (`subject.issue`). `use` is the project's Inbox
   * as a hook, the one read every mount shares (Arugula #2110), null until
   * read or for a null project. `me` is the reader's account,
   * `name` a teammate's name, `answer` an approval's or a to-do's choice
   * (`POST /api/inbox/{id}`), throwing the server's words. `useAll` is the
   * reader's whole Inbox, every project's, as a hook: a call's bar shows
   * the card raised for them during the call from it, wherever the call is
   * (Arugula #2331). A page without it draws board asks alone. */
  inbox?: {
    use(project: string | null): Inbox | null;
    useAll?(): Inbox | null;
    me(): string | null;
    name(account: string): string;
    answer(id: string, choice: string, note?: string): Promise<void>;
  };
  /** Whether pane `pane` of machine `machine` is in the fleet this page
   * reaches and the reader's own, as the Overview's peek tells it (a
   * board's lead, Arugula iss_89b78ece43ac3d6271f78d797cdbdc61): `watch`
   * reads the machines, calling `fn` as they change, until its answer is
   * called. Where the page reaches machines itself (the app); a page
   * without it opens no lead's pane. */
  ownPane?: { watch(fn: () => void): () => void; here(machine: string, pane: number): boolean };
  /** The reader's machines and their panes, and a new shell on one
   * (its pane; with `typed` typed in, not run, a failed turn's sign-in,
   * Arugula #2365), for Open anything (#1602); a page with no machines
   * leaves it out. A new shell started for a place (`place`) is marked
   * as that place's on its machine. A place's terminal pane and its shell
   * go together (Arugula #1863), as a tab and its panes do in Machines:
   * `here` says whether a machine still has a pane (null while the page
   * doesn't hear from it), and `end` ends a shell of the reader's own
   * machine that `place` started. `newAgent` starts a Claude Code agent
   * block on one (its pane), as iPhone's New idea does on a machine
   * (Arugula #1818). */
  machinePanes?: { watch(fn: () => void): () => void; list(): MachinePanes[]; newShell(machine: string, place?: string, typed?: string): Promise<number>; newAgent?(machine: string, config: Record<string, unknown>): Promise<number>; here?(machine: string, pane: number): boolean | null; end?(machine: string, pane: number, place: string): Promise<void> };
  /** A pull request (`owner/repo#N`) opened as a forge block on one of the
   * reader's machines, to review it there (Arugula #1800): its machine and
   * pane; throws why not. A page with no machines leaves it out. `review`
   * leads with its Files, and `beside` (its row's agent block) opens it
   * beside that agent where the reader's machine has it (Arugula #1789). */
  openForge?(pr: string, opts?: { review?: boolean; beside?: { machine: string; pane: number } }): Promise<{ machine: string; pane: number }>;
  /** A live pane in a fixed slot: the shell draws its own PaneSlot; a page that can't draw one leaves it out and the drawer shows the session's state card. */
  LivePane?: ComponentType<{ machine: string; pane: string }>;
  /** A pane at the Overview's Work level (Arugula #1289): the view Panes mounts, filling its slot, typed into unless `watch` (a teammate's session) or the reader only views it. Where the page reaches machines itself (the app). */
  LiveWork?: ComponentType<{ machine: string; pane: string; watch?: boolean }>;
  /** A pane's question and its choices, answered in place as Swarm's cards answer them; nothing while it asks none. Where the page reaches machines itself (the app): a board drawer draws it at its top, and with it says when a row has no session yet. Control's page leaves it out. */
  LiveAsk?: ComponentType<{ machine: string; pane: string }>;
  /** The bottom of a board drawer whose live session is an agent block on a machine (Arugula #1019): why its pane's session is on this card, where the page can tell, and Change card, the pane chip's picker on that session. Where the page reaches machines itself (the app); a page without it shows neither. */
  CardWhy?: ComponentType<{ machine: string; pane: string }>;
  /** The machines, a machine's page and Swarm, in a project (Arugula
   * #989): the app's, where it reaches machines. A page without it sends
   * them to control's page. */
  Machines?: ComponentType<{ project: string; at: MachineAt }>;
  /** A project's Overview (Arugula inversion, L6): its open boards, a row
   * each, with their cards in flight and the sessions on them, and Needs
   * you, where the page reaches machines; `board` and `card` name the card
   * whose drawer is open. Its children are the project's page as it was,
   * shown only where there is no Overview (the page doesn't reach
   * machines, #1088). A page without it shows those alone. */
  Overview?: ComponentType<{ project: string; board?: string; card?: string; zoom?: OverviewZoom; children?: ComponentChildren }>;
  /** The Inbox (Lift 6d, #1486): every project's items, answered in place,
   * a pane's ask through its machine where the page reaches machines. */
  Inbox?: ComponentType;
  /** An Inbox pane of a place (Arugula #1648): the Inbox's rows matching `filter` (a pane's `ref`, shared/inbox-filter.ts), its chips changing it through `setFilter`. Where the page reaches machines itself (the app); a page without it shows the pane as a note. */
  InboxPane?: ComponentType<{ filter: string; setFilter: (ref: string) => void }>;
  /** The agent panel (Lift 4, #1480): the project's chief of staff first,
   * then agents, rooms and reply threads as tabs (kit/panel.tsx's
   * `usePanel`). Where the page reaches machines itself (the app); a page
   * without it has no panel. */
  AgentPanel?: ComponentType<AgentPanelProps>;
  /** The chief of staff's strip at the top of a work section's agent
   * column (Arugula #2466): its latest line and a badge for its asks, which
   * opens its conversation in the column (kit/work-frame.tsx). A page
   * without it has a column with no strip. */
  ChiefStrip?: ComponentType<ChiefStripProps>;
  /** First run v2 (Arugula #2451): the first conversation with `project`'s
   * chief of staff, filling the window, with nowhere else to go; `onReady`
   * when it or the person says the full app is ready. Where the page
   * reaches machines itself (the app). */
  FirstRun?: ComponentType<{ project: string; onReady: () => void }>;
  /** How a project's chief of staff stands (Arugula #1880), as the
   * panel's head says it, for the staff room's head and its row in chat:
   * `watch` reads the machines, calling `fn` as they change, until its
   * answer is called; `of` is undefined until they're read. Where the page
   * reaches machines itself (the app); a page without it shows no state. */
  chiefLive?: { watch(fn: () => void): () => void; of(project: string, projectName?: (id: string) => string | undefined): ChiefLive | undefined };
  /** Needs you (Arugula #1654), its prompts answered on their machines,
   * where the page reaches machines itself (the app). */
  NeedsYou?: ComponentType<NeedsYouProps>;
  /** Running (Lift 6a, §3.9): the top bar's "N running" and its drawer, over the page's machines. Where the page reaches machines itself (the app). */
  Running?: ComponentType<RunningProps>;
  /** Settings › Machines' sections (Arugula #1107): Access and sharing,
   * Agents and Advanced, whose parts are mostly the machine's own, read
   * from it through the page's own client to it, each saying so when the
   * page can't reach it. `grants`, the platform's part of Agents;
   * `children`, its sections about the machine (Name), go before
   * Advanced. Where the page reaches machines itself (the app); a page
   * without it draws the platform's alone, and says the rest aren't there. */
  MachineSettings?: ComponentType<{ machine: string; name: string; grants?: ComponentChildren; children?: ComponentChildren }>;
}

const none = () => () => {};

/** A page with no machines: what the platform page has, and the default. */
export const noMachines: Pick<PlatformApi, "machine" | "paneTitle" | "sessionName" | "goToPane" | "goToSession" | "agentPane"> = {
  machine: () => undefined,
  paneTitle: () => "",
  sessionName: () => "",
  goToPane: () => {},
  goToSession: () => {},
  agentPane: () => undefined,
};

export const PlatformApiContext = createContext<PlatformApi>({
  teams: () => [],
  subscribe: none,
  toast: () => {},
  nav: { openChat() {}, closeChat() {}, openRoom() {}, openChatView() {}, roomLink: () => "", roomHref: () => "" },
  ...noMachines,
  Bar: ({ children }) => <>{children}</>,
});

export const usePlatformApi = () => useContext(PlatformApiContext);
