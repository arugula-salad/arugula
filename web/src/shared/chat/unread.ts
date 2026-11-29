// What counts as unread, and where it's counted. The Chat button counts
// only the rooms the chat page lists (a team's channels and DMs, the
// threads on panes and sessions, archives), so its number is one you can
// find and clear there. The threads on objects (M196: a native issue's, a
// run's, a mirrored PR's or issue's, a hosted workspace's) aren't listed
// in chat: they're on their objects' pages, so their unread is on the
// Issues and Runs lists and places, and in the inbox's "New in threads".
// Your own agents' posts count as unread everywhere (M197): control says
// so in `unread`, and nothing here second-guesses it. A count is another
// matter: most of an object's thread is agents reporting to nobody in
// particular, so on the default level a count there is `wants`, what
// control says asks something of you. The rest is a dot on its row.
//
// No page state: rooms in, counts out, so `scripts/chat-unread.test.mjs`
// runs it without a browser.

import type { ChatRoom, InboxEntry } from "../proto.gen";

/** What a room adds to a count (#113): its unread, or only its mentions
 * where the person chose less than every message. A channel on "mentions"
 * (the default) counts the mentions and shows its other unread as bold
 * ([`bold`]), as Slack does; a muted ("nothing") room counts its mentions
 * too. A DM and a pane's or session's thread keep counting their unread: they have no quieter setting than a push's. An object's
 * thread counts what wants the reader (`wants`), unless they asked for
 * every message there. */
export function counted(r: ChatRoom): number {
  switch (r.level) {
    case "nothing":
      return r.mentions;
    case "mentions":
      if (r.kind === "object") return r.wants ?? r.unread;
      return r.kind === "channel" ? r.mentions : r.unread;
    case "all":
      return r.unread;
    // A room from before the level (a test's, an older server's).
    default:
      return r.muted ? r.mentions : r.unread;
  }
}

/** Whether the room's name shows bold: it has unread the person asked to
 * hear about (everything but a muted room's, whose mentions count). */
export function bold(r: ChatRoom): boolean {
  return r.level === "nothing" || (r.level === undefined && r.muted) ? r.mentions > 0 : r.unread > 0;
}

/** Whether the room's row reads as read (#1623): its name dim, as Slack's.
 * One with nothing new, and a muted or archived one even when it isn't. */
export function read(r: ChatRoom): boolean {
  return !bold(r) || r.archived || r.level === "nothing" || (r.level === undefined && r.muted);
}

/** A room's row in a list of rooms (#1623): bold, dim, its count, and
 * whether it mentions you (the count's `@`). */
export type Loudness = { bold: boolean; read: boolean; n: number; mention: boolean };
export function loudness(r: ChatRoom): Loudness {
  return { bold: bold(r), read: read(r), n: counted(r), mention: r.mentions > 0 };
}

/** Whether the chat page's sidebar lists a room (`groupsOf` in
 * shared/chat/rooms.tsx): a team's channels and DMs, the threads on
 * panes and sessions, and archives. */
export function listedInChat(r: ChatRoom): boolean {
  switch (r.kind) {
    case "channel":
    case "dm":
      return !!r.team;
    case "pane":
    case "session":
    case "archive":
      return true;
    default:
      return false;
  }
}

/** The Chat button's count, and whether any of it mentions me: the rooms
 * chat lists, muted ones by their mentions. With `team`, only one
 * project's chat's (UI audit #193, as `inScope` in ./sidebar): a team's
 * rooms, or (`null`, Personal) the rooms of no team. */
export function chatUnread(rooms: readonly ChatRoom[], team?: string | null): { n: number; mention: boolean } {
  let n = 0;
  let mention = false;
  for (const r of rooms) {
    if (!listedInChat(r)) continue;
    if (team !== undefined && (team ? r.team !== team : !!r.team)) continue;
    n += counted(r);
    mention ||= r.mentions > 0;
  }
  return { n, mention };
}

/** The desktop app's Dock badge (#498): the Chat button's count across
 * every project (mentions, DMs, rooms set to every message), and whether
 * anything chat lists is unread at all, bold in the sidebar, for a dot
 * when nothing counts. Muted rooms add only their mentions, as there. */
export function dockBadge(rooms: readonly ChatRoom[]): { count: number; unread: boolean } {
  let count = 0;
  let unread = false;
  for (const r of rooms) {
    if (!listedInChat(r)) continue;
    count += counted(r);
    unread ||= bold(r);
  }
  return { count, unread };
}

/** The thread on an object (`iss_…`, `run_…`), if someone's opened it. */
export function objectRoom(rooms: readonly ChatRoom[], target: string): ChatRoom | undefined {
  return rooms.find((r) => r.kind === "object" && r.target === target);
}

/** The thread on an object, for its row on a list: what counts (`n`), and
 * whether there's anything unread at all (`quiet`, a dot with no number). */
export function objectUnread(rooms: readonly ChatRoom[], target: string): { n: number; mention: boolean; quiet: number; room?: ChatRoom } {
  const room = objectRoom(rooms, target);
  const n = room ? counted(room) : 0;
  const quiet = n || room?.level === "nothing" ? 0 : (room?.unread ?? 0);
  return { n, mention: !!room?.mentions, quiet, room };
}

/** Unread in the threads on a project's objects whose ids start with
 * `prefix` (`iss_` for its Issues, `run_` for its Runs). */
export function projectUnread(rooms: readonly ChatRoom[], project: string, prefix: string): { n: number; mention: boolean } {
  let n = 0;
  let mention = false;
  for (const r of rooms) {
    if (r.kind !== "object" || r.project !== project || !r.target?.startsWith(prefix)) continue;
    n += counted(r);
    mention ||= r.mentions > 0;
  }
  return { n, mention };
}

/** A mention the inbox already has an entry for. */
const MENTIONS = new Set(["mentioned", "thread_mention"]);

/** The inbox's "New in threads": each object's thread with something
 * unread, unless an unseen mention in the inbox already points at it (a
 * native issue's `mentioned`, a mirrored item's `thread_mention`). Once
 * that's seen, what comes after it is new here. Mentions first, then the
 * most unread. */
export function threadNews(rooms: readonly ChatRoom[], entries: readonly InboxEntry[]): ChatRoom[] {
  const covered = new Set<string>();
  for (const e of entries) {
    if (!MENTIONS.has(e.reason) || e.seen_at || e.done_at) continue;
    covered.add(e.item);
    if (e.room) covered.add(e.room);
  }
  return rooms
    .filter((r) => r.kind === "object" && counted(r) > 0 && !covered.has(r.id) && !(r.target && covered.has(r.target)))
    .sort((a, b) => Number(b.mentions > 0) - Number(a.mentions > 0) || counted(b) - counted(a) || a.name.localeCompare(b.name));
}
