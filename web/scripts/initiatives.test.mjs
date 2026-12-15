// A phone's Boards tab, initiatives first (Arugula #2117, B1): a board with a
// goal (or a Plane epic's) is an initiative, what needs you on each and its
// urgent rows, what needs you first and then the latest activity, and the
// boards with no goal and the closed ones apart. Run with
// `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { boardsTab, initiativeOf, initiativeSays, isInitiative, rowNeed, rowWords } from "../src/shared/boards/initiatives.ts";

const board = (id, goal, more = {}) => ({ id, project: "prj_1", title: id, goal, created_by: "acct_a", created_at: 1, updated_at: 1, done_note: "", closed_by: "", progress: { done: 0, total: 0, proven: 0, review: 0, doing: 0 }, ...more });
const row = (id, lane, more = {}) => ({ id, rev: 1, pointer: { kind: "issue", id: `iss_${id}` }, note: "", status: "none", lane, attachments: [], live: { state: "open", kind: "native", number: Number(id.replace(/\D/g, "")) || 1, title: `Row ${id}` }, created_at: 1, updated_at: 1, ...more });
const view = (b, rows) => ({ board: b, zones: [{ id: "z", rev: 1, title: "All", kind: "lane", rows }], groups: [], docs: [] });
const ask = (mine) => ({ id: "ask_1", who: "acct_a", who_name: "Aaron", question: "Ship it?", raised: false, mine });
const blockedBy = { kind: "blocked_by", number: 9 };

test("a board with a goal, or a Plane epic's, is an initiative; a blank goal isn't", () => {
  assert.equal(isInitiative(board("a", "Ship 1.0")), true);
  assert.equal(isInitiative(board("b", "  \n ")), false);
  assert.equal(isInitiative(board("c", "", { source: { provider: "plane", key: "ARUGU-1", url: "", connection: "ARUGU", left_out: 0, started: true } })), true);
});

test("a row needs you, is in review, is blocked or is being done; done and Next rows aren't urgent", () => {
  assert.equal(rowNeed(row("1", "doing", { ask: ask(true) })), "needs");
  assert.equal(rowNeed(row("2", "doing", { ask: ask(false) })), "doing");
  assert.equal(rowNeed(row("3", "review", { live: { state: "checks_failed", kind: "pr", number: 3, title: "PR" } })), "needs");
  assert.equal(rowNeed(row("4", "review")), "review");
  assert.equal(rowNeed(row("5", "next", { marks: [blockedBy] })), "blocked");
  assert.equal(rowNeed(row("6", "next")), null);
  assert.equal(rowNeed(row("7", "done", { ask: ask(true) })), null);
});

test("an initiative counts what needs you and what's blocked, its urgent rows the most urgent first, and its top is the first that needs you", () => {
  const b = board("a", "Ship");
  const i = initiativeOf(b, view(b, [row("1", "doing", { updated_at: 5 }), row("2", "next", { marks: [blockedBy] }), row("3", "review"), row("4", "doing", { ask: ask(true), updated_at: 2 }), row("5", "doing", { ask: ask(true), updated_at: 9 }), row("6", "done")]));
  assert.equal(i.needs, 2);
  assert.equal(i.blocked, 1);
  assert.deepEqual(i.urgent.map((u) => [u.row.id, u.need]), [["5", "needs"], ["4", "needs"], ["3", "review"], ["2", "blocked"], ["1", "doing"]]);
  assert.equal(i.top?.row.id, "5");
  assert.equal(i.last, 9);
  assert.equal(i.read, true);
  // Unread: nothing counted, nothing urgent, and it says so.
  const unread = initiativeOf(b, undefined);
  assert.deepEqual([unread.needs, unread.urgent.length, unread.top, unread.read], [0, 0, null, false]);
});

test("the tab: initiatives and other boards each what needs you first, then the latest activity; closed boards in Done, the last closed first", () => {
  const quietNew = board("quiet-new", "Goal", { updated_at: 50 });
  const quietOld = board("quiet-old", "Goal", { updated_at: 10 });
  const asking = board("asking", "Goal", { updated_at: 1 });
  const loose = board("loose", "", { updated_at: 5 });
  const looseAsks = board("loose-asks", "", { updated_at: 1 });
  const closedA = board("closed-a", "Goal", { closed_at: 3 });
  const closedB = board("closed-b", "", { closed_at: 7 });
  const views = [view(asking, [row("1", "doing", { ask: ask(true) })]), view(quietOld, [row("2", "doing", { updated_at: 20 })]), view(looseAsks, [row("3", "doing", { ask: ask(true) })])];
  const t = boardsTab([quietNew, quietOld, asking, loose, looseAsks, closedA, closedB], views);
  assert.deepEqual(t.initiatives.map((i) => i.board.id), ["asking", "quiet-new", "quiet-old"]);
  assert.deepEqual(t.others.map((i) => i.board.id), ["loose-asks", "loose"]);
  assert.deepEqual(t.done.map((b) => b.id), ["closed-b", "closed-a"]);
  // A row's activity counts as the board's: quiet-old moved at 20, still under quiet-new's 50.
  assert.equal(t.initiatives[2].last, 20);
  // Before the views are read, the order is the boards' own activity.
  assert.deepEqual(boardsTab([quietOld, quietNew, asking], null).initiatives.map((i) => i.board.id), ["quiet-new", "quiet-old", "asking"]);
});

test("a board's line says what needs you and what's blocked, or quiet; a row says its number and title", () => {
  assert.equal(initiativeSays({ needs: 1, blocked: 0 }), "1 needs you");
  assert.equal(initiativeSays({ needs: 2, blocked: 3 }), "2 need you · 3 blocked");
  assert.equal(initiativeSays({ needs: 0, blocked: 0 }), "quiet");
  assert.equal(rowWords(row("12", "doing")), "#12 · Row 12");
  assert.equal(rowWords({ ...row("x", "doing"), pointer: { kind: "none" }, live: null, note: "\nA note\nmore" }), "A note");
});
