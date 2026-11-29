// What counts as unread, and where (shared/chat/unread): the Chat button
// counts only the rooms chat lists, an object's thread counts on its
// issue's or run's row and its project's place, and the inbox's New in
// threads has each object thread with something unread that an unseen
// mention doesn't already point at. Run with `node
// --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { chatTeam } from "../src/platform/chat-scope.ts";
import { bold, counted, chatUnread, dockBadge, listedInChat, objectUnread, projectUnread, read, threadNews } from "../src/shared/chat/unread.ts";

const P = "prj_8f2ec0ffee00112233445566778899aa";
const Q = "prj_00112233445566778899aabbccddeeff";
let n = 0;
const room = (kind, over = {}) => ({
  id: `${kind.slice(0, 2)}_${String(++n).padStart(16, "0")}`,
  kind,
  team: kind === "channel" || kind === "dm" ? "t1" : null,
  name: kind,
  machine: null,
  machine_name: null,
  target: null,
  project: null,
  with: null,
  last: 5,
  read: 0,
  unread: 0,
  mentions: 0,
  muted: false,
  archived: false,
  writable: true,
  ...over,
});
const thread = (target, over = {}) => room("object", { target, project: P, name: target.startsWith("iss_") ? "issue #1" : "run 1a2b", ...over });
const entry = (item, reason, over = {}) => ({ item, reason, repo: "acme", number: 1, kind: "issue", state: "open", title: "", author: null, url: "", project: P, room: null, created_at: 0, updated_at: 0, seen_at: null, done_at: null, ...over });

test("chat lists channels, DMs, pane and session threads and archives, never an object's thread", () => {
  for (const k of ["channel", "dm", "pane", "session", "archive"]) assert.equal(listedInChat(room(k)), true, k);
  assert.equal(listedInChat(room("object", { target: "iss_1" })), false);
  // A channel or DM outside a team has no group to be in.
  assert.equal(listedInChat(room("channel", { team: null })), false);
});

test("the Chat button counts what chat lists, and only that", () => {
  const rooms = [
    room("channel", { unread: 2 }),
    room("dm", { unread: 1 }),
    room("pane", { unread: 3 }),
    // 93 posts by your own agents, in threads chat doesn't list (the bug).
    thread("iss_a", { unread: 60, mentions: 1 }),
    thread("run_b", { unread: 33 }),
  ];
  assert.deepEqual(chatUnread(rooms), { n: 6, mention: false });
  assert.deepEqual(chatUnread([thread("iss_a", { unread: 4, mentions: 4 })]), { n: 0, mention: false });
  // Muted: only its mentions count, and they still raise the mention.
  assert.deepEqual(chatUnread([room("channel", { unread: 9, mentions: 1, muted: true })]), { n: 1, mention: true });
});

test("a project's Chat counts its own chat's rooms: a team's, or Personal's (UI audit #193)", () => {
  const rooms = [
    room("channel", { unread: 2, mentions: 1, level: "all" }),
    room("dm", { team: "t2", unread: 3 }),
    room("pane", { unread: 4 }),
    room("object", { unread: 9, target: "iss_1" }),
  ];
  assert.deepEqual(chatUnread(rooms, "t1"), { n: 2, mention: true });
  assert.deepEqual(chatUnread(rooms, "t2"), { n: 3, mention: false });
  assert.deepEqual(chatUnread(rooms, null), { n: 4, mention: false }, "Personal: the rooms of no team");
  assert.deepEqual(chatUnread(rooms), { n: 9, mention: true }, "every room chat lists");
});

test("an issue's or a run's row counts its own thread", () => {
  const rooms = [thread("iss_a", { unread: 3 }), thread("run_b", { unread: 2, mentions: 1 }), room("pane", { target: "iss_a", unread: 7 })];
  assert.deepEqual({ ...objectUnread(rooms, "iss_a"), room: undefined }, { n: 3, mention: false, quiet: 0, room: undefined });
  assert.equal(objectUnread(rooms, "iss_a").room?.id, rooms[0].id);
  assert.equal(objectUnread(rooms, "run_b").mention, true);
  // Nobody's opened its thread: nothing.
  assert.deepEqual(objectUnread(rooms, "iss_none"), { n: 0, mention: false, quiet: 0, room: undefined });
  assert.equal(objectUnread([thread("iss_m", { unread: 5, mentions: 0, muted: true })], "iss_m").n, 0);
});

test("a thread that asks nothing of the reader is a dot on its row, in no count", () => {
  const quiet = thread("iss_q", { level: "mentions", unread: 3, wants: 0 });
  const asks = thread("iss_a", { level: "mentions", unread: 4, wants: 1 });
  const rooms = [quiet, asks];
  assert.deepEqual({ ...objectUnread(rooms, "iss_q"), room: undefined }, { n: 0, mention: false, quiet: 3, room: undefined });
  assert.deepEqual({ ...objectUnread(rooms, "iss_a"), room: undefined }, { n: 1, mention: false, quiet: 0, room: undefined });
  assert.equal(objectUnread([{ ...quiet, level: "nothing" }], "iss_q").quiet, 0);
  assert.deepEqual(projectUnread(rooms, P, "iss_"), { n: 1, mention: false });
  assert.deepEqual(threadNews(rooms, []).map((r) => r.target), ["iss_a"]);
});

test("a project's Issues and Runs places sum their threads", () => {
  const rooms = [
    thread("iss_a", { unread: 3 }),
    thread("iss_b", { unread: 2, mentions: 1 }),
    thread("run_c", { unread: 4 }),
    thread("iss_d", { unread: 9, project: Q }),
    thread("fi_e", { unread: 8 }),
    room("channel", { unread: 1 }),
  ];
  assert.deepEqual(projectUnread(rooms, P, "iss_"), { n: 5, mention: true });
  assert.deepEqual(projectUnread(rooms, P, "run_"), { n: 4, mention: false });
  assert.deepEqual(projectUnread(rooms, Q, "run_"), { n: 0, mention: false });
});

test("New in threads: object threads with something unread, unless an unseen mention points at it", () => {
  const issue = thread("iss_a", { unread: 2 });
  const run = thread("run_b", { unread: 5 });
  const mirrored = thread("fi_c", { unread: 1, name: "PR acme/app#3" });
  const mentionedIssue = thread("iss_d", { unread: 1, mentions: 1 });
  const read = thread("iss_e", { unread: 0 });
  const muted = thread("iss_f", { unread: 4, muted: true });
  const rooms = [issue, run, mirrored, mentionedIssue, read, muted, room("channel", { unread: 3 })];
  const ids = (list) => list.map((r) => r.target);

  // Mentions first, then the most unread.
  assert.deepEqual(ids(threadNews(rooms, [])), ["iss_d", "run_b", "iss_a", "fi_c"]);
  // An unseen mention already in the inbox: a native issue's by its item,
  // a mirrored item's thread_mention by its room.
  const entries = [entry("iss_d", "mentioned"), entry("fi_c", "thread_mention", { room: mirrored.id }), entry("iss_a", "assigned")];
  assert.deepEqual(ids(threadNews(rooms, entries)), ["run_b", "iss_a"]);
  // Once the mention's seen (or done), what's new after it is here again.
  const seen = [entry("iss_d", "mentioned", { seen_at: 1 }), entry("fi_c", "thread_mention", { room: mirrored.id, done_at: 1 })];
  assert.deepEqual(ids(threadNews(rooms, seen)), ["iss_d", "run_b", "iss_a", "fi_c"]);
  // Reading a thread (Done here, or opening it) takes it out.
  assert.deepEqual(ids(threadNews(rooms.map((r) => (r === run ? { ...r, unread: 0, read: r.last } : r)), entries)), ["iss_a"]);
});

test("a channel on mentions counts its mentions and shows its other unread as bold (#113)", () => {
  const quiet = room("channel", { level: "mentions", unread: 4, mentions: 0 });
  assert.equal(counted(quiet), 0);
  assert.equal(bold(quiet), true);
  assert.equal(counted({ ...quiet, mentions: 1 }), 1);
  // Every message counts them all; nothing counts only mentions and never bolds.
  assert.equal(counted({ ...quiet, level: "all" }), 4);
  const none = { ...quiet, level: "nothing", mentions: 2 };
  assert.deepEqual([counted(none), bold(none)], [2, true]);
  assert.deepEqual([counted({ ...none, mentions: 0 }), bold({ ...none, mentions: 0 })], [0, false]);
  // A DM, a pane's thread and an object's keep counting everything.
  for (const k of ["dm", "pane", "session"]) assert.equal(counted(room(k, { level: "mentions", unread: 3 })), 3, k);
  // An object's thread counts what wants the reader, unless they asked for it all.
  const asks = thread("iss_x", { level: "mentions", unread: 5, wants: 2 });
  assert.equal(counted(asks), 2);
  assert.equal(counted({ ...asks, level: "all" }), 5);
  assert.equal(counted(thread("iss_x", { level: "mentions", unread: 2 })), 2, "a server from before `wants`");
  // The Chat button follows: a quiet channel adds nothing.
  assert.deepEqual(chatUnread([quiet, room("dm", { level: "all", unread: 1 })]), { n: 1, mention: false });
});

test("a room reads as read (dim) with nothing new, and muted or archived even with something (#1623)", () => {
  assert.equal(read(room("channel", { level: "all" })), true);
  assert.equal(read(room("channel", { level: "all", unread: 2 })), false);
  assert.equal(read(room("channel", { level: "mentions", unread: 2 })), false, "plain unread is loud too");
  assert.equal(read(room("channel", { level: "nothing", unread: 2 })), true);
  assert.equal(read(room("channel", { level: "nothing", unread: 2, mentions: 1 })), true, "muted stays dim, its mention bold");
  assert.equal(read(room("channel", { muted: true, unread: 2 })), true, "a server from before the level");
  assert.equal(read(room("archive", { level: "all", unread: 1, archived: true })), true);
});

test("the Chat count is the current team's: the route's project's, else the current one's (#883)", () => {
  const acme = { team: { id: "t1" } };
  const other = { team: { id: "t2" } };
  const mine = {};
  assert.equal(chatTeam(acme, other), "t1");
  // Personal on the route counts the rooms of no team, as before.
  assert.equal(chatTeam(mine, acme), null);
  // Off a project's pages: the current project's team, else every room.
  assert.equal(chatTeam(undefined, other), "t2");
  assert.equal(chatTeam(undefined, mine), undefined);
  assert.equal(chatTeam(undefined, undefined), undefined);
  const rooms = [room("channel", { unread: 2, team: "t1" }), room("channel", { unread: 5, team: "t2" }), room("pane", { unread: 1 })];
  assert.equal(chatUnread(rooms, chatTeam(undefined, acme)).n, 2);
  assert.equal(chatUnread(rooms, chatTeam(undefined, undefined)).n, 8);
});

test("the Dock badge (#498): a number for mentions and DMs, a dot for unread alone, nothing when read", () => {
  // A channel on the default level: its messages are a dot, its mentions a number.
  assert.deepEqual(dockBadge([room("channel", { level: "mentions", unread: 4 })]), { count: 0, unread: true });
  assert.deepEqual(dockBadge([room("channel", { level: "mentions", unread: 4, mentions: 2 })]), { count: 2, unread: true });
  // A DM counts every message, in any project.
  assert.deepEqual(dockBadge([room("dm", { level: "mentions", unread: 3, team: "t2" })]), { count: 3, unread: true });
  // A muted room: only its mentions, and no dot for the rest.
  assert.deepEqual(dockBadge([room("channel", { level: "nothing", unread: 9 })]), { count: 0, unread: false });
  assert.deepEqual(dockBadge([room("channel", { level: "nothing", unread: 9, mentions: 1 })]), { count: 1, unread: true });
  // An object's thread is its list's and the inbox's, not chat's.
  assert.deepEqual(dockBadge([thread("iss_a", { unread: 4, mentions: 4 })]), { count: 0, unread: false });
  assert.deepEqual(dockBadge([]), { count: 0, unread: false });
});
