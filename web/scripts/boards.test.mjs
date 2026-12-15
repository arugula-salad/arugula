// A board's words and paths (boards, step 2): a row's glyph, a
// zone's progress, a pointer's label and the id a person types for one, and
// the board routes' paths. Run with `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { askNeed, closedWithLine, planeHint, holdsRow, stalledFor, settledFacts, LANE_GLYPH, asCheck, groupMove, liveTone, prsOf, assigneesLine, chipOf, counted, debounced, epicLine, firstLine, groupLine, isCard, laneCount, liveWord, marksOf, waitingOf, notFinishedLine, readyCount, relationLine, UNSEEN_BLOCKER, needsDot, needsYou, needsYouLine, parsePointer, pointerHref, pointerLabel, pointerToSend, proofMark, rowGlyph, sections, stepActive, workLabel, rowRef, workChip, onIssueChip, boardGroup, NO_BOARD, sourceLine, sourceLinked, leftOutLine, docWords, docHref, onBoardWords, pointerText, rowMatches, findLine, boardMatches, rowHasLabel, rowHasPerson, rowPasses, filtering, filterChoices, filterHash, parseFilterHash, groupChoices, NO_GROUP, topAndMore, liveSessions, LANES, openPrs, rowAgent, prWord, redLine, deskLine, progressWords, tileState, tileMeta, liveInOf, needsFirst, boardItems, itemFor, itemNeed, itemWord, answeredWords, leadReachWords } from "../src/shared/boards/text.ts";
import { parse, pathOf } from "../src/platform/paths.ts";

const P = "prj_8f2ec0ffee00112233445566778899aa";
const B = "brd_0123456789abcdef0123456789abcdef";

test("a lane is a glyph, a row asking for input is a ?, and a lane counts its proven rows", () => {
  assert.deepEqual(Object.values(LANE_GLYPH), ["○", "◐", "◑", "●"]);
  assert.equal(rowGlyph({ lane: "review", status: "none" }), "◑");
  assert.equal(rowGlyph({ lane: "doing", status: "needs_input" }), "?");
  const rows = [{ proof: { by: "ci" } }, {}, { proof: { by: "evidence" } }];
  assert.deepEqual(laneCount({ rows }), { total: 3, proven: 2 });
  assert.deepEqual(laneCount({ rows: [] }), { total: 0, proven: 0 });
});

test("an epic's progress is in words, and a text's first line is what a list shows", () => {
  const z = { review: 0, doing: 0 };
  assert.deepEqual(epicLine({ done: 3, total: 5, proven: 2, ...z }), {
    words: "3 of 5 done, 2 proven",
    short: "3 of 5 done",
    pct: 60,
    segments: [{ lane: "done", pct: 60 }],
  });
  assert.deepEqual(epicLine({ done: 0, total: 2, proven: 0, ...z }), { words: "0 of 2 done", short: "0 of 2 done", pct: 0, segments: [] });
  assert.deepEqual(epicLine({ done: 0, total: 0, proven: 0, ...z }), { words: "No work yet", short: "No work yet", pct: 0, segments: [] });
  // Every part says its count; a part with none is left out, of the words and of the bar.
  assert.deepEqual(epicLine({ done: 3, total: 10, proven: 0, review: 2, doing: 1 }), {
    words: "3 of 10 done, 0 proven · 2 in review · 1 doing",
    short: "3 of 10 done",
    pct: 30,
    segments: [{ lane: "done", pct: 30 }, { lane: "review", pct: 20 }, { lane: "doing", pct: 10 }],
  });
  assert.deepEqual(epicLine({ done: 0, total: 4, proven: 0, review: 0, doing: 1 }), {
    words: "0 of 4 done · 1 doing",
    short: "0 of 4 done",
    pct: 0,
    segments: [{ lane: "doing", pct: 25 }],
  });
  assert.equal(epicLine({ done: 1, total: 4, proven: 1, review: 3, doing: 0 }).words, "1 of 4 done, 1 proven · 3 in review");
  assert.equal(firstLine("\n  Ship it  \nand more"), "Ship it");
  assert.equal(firstLine(""), "");
});

test("a pointer is labelled by its item when the platform read it", () => {
  const live = { state: "merged", kind: "pr", repo: "acme/app", number: 7, title: "Fix" };
  assert.equal(pointerLabel({ kind: "forge_item", id: "fi_abc123" }, live), "acme/app#7");
  assert.equal(pointerLabel({ kind: "forge_item", id: "fi_abc123" }), "PR or issue abc123");
  assert.equal(pointerLabel({ kind: "issue", id: "iss_abc123" }, { state: "open", kind: "native", number: 3, title: "x" }), "#3");
  const plane = { state: "open", kind: "issue", repo: "Arugula", number: 12, title: "x", provider: "plane", identifier: "ARUGU", state_name: "In Progress", url: "https://app.plane.so/acme/browse/ARUGU-12/" };
  assert.equal(pointerLabel({ kind: "forge_item", id: "fi_abc123" }, plane), "ARUGU-12");
  assert.equal(liveWord(plane), "In Progress");
  assert.equal(liveWord({ state: "open" }), "open");
  // A draft says so while it's open (Arugula #1570); merged or closed, not.
  assert.equal(liveWord({ state: "open", draft: true }), "draft");
  assert.equal(liveWord({ state: "merged", draft: true }), "merged");
  assert.equal(workLabel({ source: "plane", repo: "Arugula", identifier: "ARUGU", number: 12, title: "x" }), "ARUGU-12");
  assert.equal(pointerLabel({ kind: "block", machine: "m1", pane: "p2" }), "agent");
  assert.equal(pointerLabel({ kind: "none" }), "");
  const here = (path) => `https://app.example${path}`;
  assert.equal(pointerHref({ pointer: { kind: "forge_item", id: "fi_abc123" }, live }, here), "https://github.com/acme/app/pull/7");
  assert.equal(pointerHref({ pointer: { kind: "issue", id: "iss_abc123" } }, here), "https://app.example/issues/iss_abc123");
  assert.equal(pointerHref({ pointer: { kind: "block", machine: "m", pane: "p" } }, here), undefined);
  assert.equal(pointerHref({ pointer: { kind: "forge_item", id: "fi_abc123" }, live: plane }, here), "https://app.plane.so/acme/browse/ARUGU-12/");
});

test("an issue or a PR reads as a card, a run does not", () => {
  const live = (kind) => ({ state: "open", kind, number: 1, title: "x" });
  assert.deepEqual(["pr", "issue", "native", "run"].map((k) => isCard(live(k))), [true, true, true, false]);
  assert.equal(isCard(undefined), false);
  assert.equal(isCard(null), false);
});

test("a card's assignees are comma-separated, and shortened past three", () => {
  assert.equal(assigneesLine(undefined), "");
  assert.equal(assigneesLine([]), "");
  assert.equal(assigneesLine(["ana"]), "ana");
  assert.equal(assigneesLine(["ana", "bo", "cy"]), "ana, bo, cy");
  assert.equal(assigneesLine(["ana", "bo", "cy", "di"]), "ana, bo +2");
  assert.equal(assigneesLine(["a", "b", "c", "d", "e"]), "a, b +3");
});

test("a typed pointer is an id of a kind a row may have as its item", () => {
  assert.deepEqual(parsePointer(""), { kind: "none" });
  assert.deepEqual(parsePointer(" iss_0abc "), { kind: "issue", id: "iss_0abc" });
  assert.deepEqual(parsePointer("fi_0abc"), { kind: "forge_item", id: "fi_0abc" });
  assert.equal(parsePointer("hw_0abc"), null, "a workspace is not a row's item");
  assert.equal(parsePointer("run_0abc"), null, "a run is attached, not a row's item");
  assert.deepEqual(parsePointer("https://example.com/x"), { kind: "link", url: "https://example.com/x" });
  assert.equal(parsePointer("http://example.com/x"), null);
  assert.equal(parsePointer("https://example.com/a b"), null);
  assert.equal(parsePointer("brd_0abc"), null);
});

test("a Done row says how it is proven, or that it isn't yet; others say nothing", () => {
  const issue = { kind: "issue", id: "iss_a" };
  assert.deepEqual(proofMark({ lane: "done", pointer: issue, proof: { by: "ci" } }), { proven: true, words: "Proof", title: "proven by CI" });
  assert.deepEqual(proofMark({ lane: "done", pointer: issue, proof: { by: "evidence" } }), { proven: true, words: "Proof", title: "proven" });
  assert.deepEqual(proofMark({ lane: "done", pointer: issue }), { proven: false, words: "no proof", title: "not proven yet" });
  assert.equal(proofMark({ lane: "review", pointer: issue }), null);
  // A cancelled row says so in its mark and is not "not proven yet".
  assert.equal(proofMark({ lane: "done", pointer: issue, marks: [{ kind: "cancelled" }] }), null);
  assert.equal(marksOf({ marks: [{ kind: "cancelled" }] }).cancelled, true);
  // Which PR closed a row's issue, and by which words (Arugula #743).
  assert.equal(closedWithLine({ closed_with: "acme/site#70", closed_by: "\"Closes #4\" in the body" }), "closed with acme/site#70, by \"Closes #4\" in the body");
  assert.equal(closedWithLine({ closed_with: "acme/site#70" }), "closed with acme/site#70");
  assert.equal(closedWithLine({}), null);
  assert.equal(closedWithLine(undefined), null);
  assert.equal(proofMark({ lane: "done", pointer: { kind: "none" } }), null, "a note has nothing to prove");
  assert.equal(counted({ pointer: { kind: "forge_item", id: "fi_a" } }), true);
  assert.equal(counted({ pointer: { kind: "link", url: "https://x.example/1" } }), false);
});

test("a Plane item that disagrees with its row is a chip with Plane's state as its hover (Arugula #1857)", () => {
  const nothing = { kind: "nothing_attached", text: "Plane says In Progress · nothing attached", title: "Plane: In Progress (started). Attached: nothing." };
  assert.deepEqual(planeHint({ live: { plane_hint: nothing } }), nothing);
  const merged = { kind: "merged_open", text: "merged; Plane still open", title: "Plane: In Review (started). Attached: acme/app#12, merged." };
  assert.deepEqual(planeHint({ live: { plane_hint: merged } }), merged);
  // A kind this client doesn't know still shows its text.
  assert.deepEqual(planeHint({ live: { plane_hint: { kind: "later", text: "Plane says Done", title: "" } } }), { kind: "later", text: "Plane says Done", title: "Plane says Done" });
  assert.equal(planeHint({ live: {} }), null);
  assert.equal(planeHint({ live: null }), null);
  assert.equal(planeHint({}), null);
});

test("an attachment's chip is its label and its state, and says nothing of what the reader can't see", () => {
  const link = { role: "proof", pointer: { kind: "link", url: "https://ci.example.com/1" } };
  assert.deepEqual(chipOf(link), { label: "ci.example.com/1", state: null, tone: null });
  assert.equal(pointerHref(link, () => undefined), "https://ci.example.com/1");
  const live = { state: "merged", kind: "pr", repo: "acme/app", number: 7, title: "Fix" };
  assert.deepEqual(chipOf({ role: "work", pointer: { kind: "forge_item", id: "fi_abc123" }, live }), { label: "app#7", state: "merged", tone: "merged" }, "a PR's chip says its repo's short name");
  assert.deepEqual(chipOf({ role: "work", pointer: { kind: "forge_item", id: "fi_abc123" } }), { label: "PR or issue abc123", state: null, tone: null });
  assert.deepEqual(chipOf({ role: "work", pointer: { kind: "block", machine: "m", pane: "7" }, block: { state: "working" } }), { label: "agent", state: null, tone: "muted" }, "the Doing lane says working");
});

test("the chip in trouble carries the problem: failed checks, waiting for you, stalled (#903)", () => {
  const pr = { kind: "forge_item", id: "fi_1" };
  const failed = chipOf({ role: "work", pointer: pr, live: { state: "checks_failed", kind: "pr", repo: "acme/cloud", number: 16, title: "x" } });
  assert.deepEqual(failed, { label: "cloud#16", state: "checks failed", tone: "danger" });
  const block = { kind: "block", machine: "m", pane: "7" };
  assert.deepEqual(chipOf({ role: "work", pointer: block, block: { state: "needs_input" } }), { label: "agent", state: "waiting for you", tone: "warn" });
  const idle = { role: "work", pointer: block, block: { state: "idle" } };
  assert.deepEqual(chipOf(idle, "stalled 2h"), { label: "agent", state: "stalled 2h", tone: "danger" });
  assert.equal(chipOf({ ...idle, released: true }, "stalled 2h").state, "idle", "an agent that was taken off the row doesn't carry it");
  assert.equal(chipOf({ ...idle, block: { state: "closed" } }, "stalled 2h").state, "closed");
});

test("a PR's chip says it's queued, for how long, or that it left the queue and why (#766)", () => {
  const pr = { kind: "forge_item", id: "fi_1" };
  const live = (extra) => ({ state: "open", kind: "pr", repo: "acme/cloud", number: 16, title: "x", ...extra });
  const chip = (l, now) => chipOf({ role: "work", pointer: pr, live: l }, null, null, now);
  const t0 = 1_000_000_000;
  assert.deepEqual(chip(live({ queued: true, queued_since: t0 }), t0 + 12 * 60_000 + 5_000), { label: "cloud#16", state: "queued 12m", tone: "accent" });
  assert.equal(chip(live({ queued: true }), t0).state, "queued", "no time, no duration");
  assert.deepEqual(chip(live({ left_queue: { reason: "CHECKS_TIMED_OUT", at: t0 } }), t0), { label: "cloud#16", state: "left queue: checks timed out", tone: "danger" });
  assert.equal(chip(live({ state: "closed", left_queue: { reason: "MERGE_CONFLICT", at: t0 } }), t0).state, "left queue: merge conflict", "a closed PR still says why");
  assert.equal(chip(live({ left_queue: { reason: "SOMETHING_NEW", at: t0 } }), t0).state, "left queue: something new", "a reason GitHub adds reads the same way");
  // A repo with no queue, and a PR that landed, say nothing new.
  assert.deepEqual(chip(live({}), t0), { label: "cloud#16", state: "open", tone: "info" });
  assert.equal(chip(live({ state: "merged", queued: true, queued_since: t0 }), t0).state, "merged");
  assert.equal(chip({ state: "open", kind: "issue", repo: "acme/cloud", number: 3, title: "x", queued: true }, t0).state, "open");
});

test("a PR that left its merge queue needs the reader while it's open, as failed checks do (#766)", () => {
  const row = (live, attachments) => ({ live, attachments });
  const pr = (state, extra) => ({ state, kind: "pr", repo: "acme/cloud", number: 16, title: "x", ...extra });
  const left = { reason: "CHECKS_FAILED", at: 1 };
  assert.equal(needsDot(row(pr("open", { left_queue: left }))), true);
  assert.equal(needsDot(row(undefined, [{ role: "work", pointer: { kind: "forge_item", id: "fi_1" }, live: pr("checks_running", { left_queue: left }) }])), true);
  assert.equal(needsDot(row(pr("closed", { left_queue: left }))), false, "only an open PR");
  assert.equal(needsDot(row(pr("open", { queued: true, queued_since: 1 }))), false, "queued is going well");
  assert.equal(needsDot(row(pr("open"))), false);
});

test("a row needs the reader when a question, failed checks, a waiting agent or a stall says so, and counts once (#903)", () => {
  const ask = { id: "ask_1", question: "Ship?", options: [], mine: true, raised: false, can_answer: true, who: "a", who_name: "Sam", asked_by: "x" };
  const block = (state, over) => ({ id: "att_1", role: "work", pointer: { kind: "block", machine: "m", pane: "1" }, block: { state }, ...over });
  const pr = (state) => ({ id: "att_2", role: "work", pointer: { kind: "forge_item", id: "fi_1" }, live: { state, kind: "pr", repo: "a/b", number: 1, title: "t" } });
  const row = (over) => ({ id: "r", attachments: [], ...over });
  assert.equal(needsDot(row({})), false);
  assert.equal(needsDot(row({ ask })), true);
  assert.equal(needsDot(row({ ask: { ...ask, mine: false } })), false);
  assert.equal(needsDot(row({ ask: { ...ask, raised: true, id: "" } })), true);
  assert.equal(needsDot(row({ attachments: [pr("checks_failed")] })), true);
  assert.equal(needsDot(row({ attachments: [pr("checks_running")] })), false);
  assert.equal(needsDot(row({ live: { state: "checks_failed", kind: "pr", number: 2, title: "t" } })), true);
  assert.equal(needsDot(row({ attachments: [block("needs_input")] })), true);
  assert.equal(needsDot(row({ attachments: [block("needs_input", { released: true })] })), false, "a released agent doesn't hold the row");
  assert.equal(needsDot(row({ attachments: [block("working")] })), false);
  assert.equal(needsDot(row({ marks: [{ kind: "stalled", since: 1 }] })), false, "a stall reaches the reader as ask.mine, which the server scopes to the block's owner");
  assert.equal(needsDot(row({ marks: [{ kind: "stalled", since: 1 }], ask: { ...ask, raised: true, id: "" } })), true);
  const both = row({ id: "both", ask, attachments: [pr("checks_failed")] });
  assert.deepEqual(needsYou({ zones: [{ rows: [both, row({ id: "none" })] }, { rows: [row({ id: "stalled", marks: [{ kind: "stalled", since: 1 }] })] }] }).map((r) => r.id), ["both"]);
});

test("a block's chip is its title, and work on an issue says its board and links to the row (#372)", () => {
  const block = { role: "work", pointer: { kind: "block", machine: "m", pane: "7" } };
  assert.deepEqual(chipOf({ ...block, block: { state: "idle", title: "Lexer lane" } }), { label: "Lexer lane", state: "idle", tone: "muted" });
  assert.deepEqual(chipOf({ ...block, block: { state: "idle", tone: "muted" } }), { label: "agent", state: "idle", tone: "muted" });
  // The pane number is never the name.
  assert.deepEqual(chipOf({ ...block, block: { state: "idle", title: "  " } }), { label: "agent", state: "idle", tone: "muted" });
  const on = { project: P, board: B, title: "Launch", row: "row_0a1b" };
  assert.deepEqual(workChip("#12", on), { label: "#12 · Launch", path: `/p/${P}/boards/${B}#row=row_0a1b` });
  assert.deepEqual(workChip("#12", null), { label: "#12", path: null });
  assert.deepEqual(workChip("ARUGU-7"), { label: "ARUGU-7", path: null });
});

test("the board routes read and write the same paths", () => {
  assert.deepEqual(parse(`/p/${P}/boards`), { page: "boards", project: P });
  assert.deepEqual(parse(`/p/${P}/boards/${B}-launch`), { page: "board", project: P, board: B });
  assert.equal(parse(`/p/${P}/boards/iss_0123`).page, "missing");
  const names = (id) => ({ [P]: "Arugula", [B]: "Launch" })[id];
  assert.equal(pathOf({ page: "board", project: P, board: B }, names), `/p/${P}-arugula/boards/${B}-launch`);
  assert.equal(pathOf({ page: "boards", project: P }), `/p/${P}/boards`);
});

test("a result is labelled by its source", () => {
  assert.equal(workLabel({ source: "github", repo: "acme/app", number: 7, title: "Fix" }), "acme/app#7");
  assert.equal(workLabel({ source: "native", repo: null, number: 3, title: "Fix" }), "#3");
  assert.equal(workLabel({ source: "run", repo: null, number: null, title: "manual run" }), "manual run");
});

test("a row's id column drops a repo's owner, and leaves the rest (#1562)", () => {
  assert.equal(rowRef("arugula-salad/cloud#310"), "cloud#310");
  assert.equal(rowRef("arugula-salad/arugula#2981"), "arugula#2981");
  for (const same of ["#1551", "ARUGU-12", "manual run", "a/b c#1"]) assert.equal(rowRef(same), same);
});

test("the arrow keys step through the results and wrap", () => {
  assert.equal(stepActive(-1, 3, true), 0);
  assert.equal(stepActive(2, 3, true), 0);
  assert.equal(stepActive(-1, 3, false), 2);
  assert.equal(stepActive(0, 3, false), 2);
  assert.equal(stepActive(1, 3, false), 0);
  assert.equal(stepActive(0, 0, true), -1);
});

test("a search waits for the last keystroke", async () => {
  const seen = [];
  const f = debounced((q) => seen.push(q), 20);
  f("a");
  f("ab");
  await new Promise((r) => setTimeout(r, 60));
  assert.deepEqual(seen, ["ab"]);
  f("c");
  f.cancel();
  await new Promise((r) => setTimeout(r, 60));
  assert.deepEqual(seen, ["ab"]);
});

test("a row sends a pointer that was picked or typed, never one it only kept", () => {
  const picked = { kind: "issue", id: "iss_0abc" };
  // Picked, then the note edited: the picked pointer still goes.
  assert.deepEqual(pointerToSend("#3", "", picked), { pointer: picked });
  assert.deepEqual(pointerToSend("#3", "https://ci.example.com/1", picked), { pointer: picked });
  // A note edited alone: no pointer, so a link or a block's stays.
  assert.deepEqual(pointerToSend("https://ci.example.com/1", "https://ci.example.com/1", null), {});
  assert.deepEqual(pointerToSend("", "", null), {});
  // A typed id or link goes as before; text that is neither is refused.
  assert.deepEqual(pointerToSend("iss_0abc", "", null), { pointer: picked });
  assert.deepEqual(pointerToSend("https://example.com/x", "", null), { pointer: { kind: "link", url: "https://example.com/x" } });
  assert.equal(pointerToSend("some words", "", null), null);
});

test("a board with groups is a section for each, its lanes under it, and the rows with none last", () => {
  const row = (id, group) => ({ id, group });
  const lanes = [
    { id: "lane_next", title: "Next", rows: [row("a", "zon_1"), row("b", "zon_2"), row("c")] },
    { id: "lane_doing", title: "Doing", rows: [] },
    { id: "lane_review", title: "Review", rows: [] },
    { id: "lane_done", title: "Done", rows: [row("d", "zon_1")] },
  ];
  const groups = [
    { id: "zon_1", title: "One", progress: { done: 1, total: 2, proven: 0 } },
    { id: "zon_2", title: "Two", progress: { done: 0, total: 0, proven: 0 } },
  ];
  const got = sections({ zones: lanes, groups });
  assert.deepEqual(got.map((s) => s.group?.title ?? null), ["One", "Two", null]);
  assert.deepEqual(got.map((s) => s.lanes.length), [4, 4, 4], "four lanes in each");
  assert.deepEqual(got.map((s) => s.lanes.flatMap((z) => z.rows.map((r) => r.id))), [["a", "d"], ["b"], ["c"]]);
  assert.deepEqual(got[0].lanes.map((z) => z.id), ["lane_doing", "lane_review", "lane_next", "lane_done"], "Doing, Review, Next, Done (#479)");
  // Nothing ungrouped: no last section. A row in a group that's gone is ungrouped.
  assert.equal(sections({ zones: lanes.map((z) => ({ ...z, rows: z.rows.filter((r) => r.group) })), groups }).length, 2);
  assert.equal(sections({ zones: [{ id: "lane_next", title: "Next", rows: [row("x", "zon_9")] }], groups }).at(-1).lanes[0].rows[0].id, "x");
  // No groups (or none from an old platform): the lanes in the board's order.
  const ordered = ["lane_doing", "lane_review", "lane_next", "lane_done"].map((id) => lanes.find((z) => z.id === id));
  assert.deepEqual(sections({ zones: lanes, groups: [] }), [{ group: null, lanes: ordered }]);
  assert.deepEqual(sections({ zones: lanes }), [{ group: null, lanes: ordered }]);
  assert.equal(groupLine({ done: 1, total: 2 }), "1 of 2 done");
  assert.equal(groupLine({ done: 0, total: 0 }), "no work yet");
});

test("a row's marks: not finished, after a PR, and earlier agents folded", () => {
  assert.deepEqual(marksOf({}), { notFinished: null, cancelled: false, after: null, stalled: null, blocked: [], earlier: new Set() });
  const m = marksOf({
    marks: [
      { kind: "not_finished", reason: "second PR", merged: true, by: "ana", at: 5 },
      { kind: "after", number: 1859, repo: "acme/app" },
      { kind: "earlier", attachment: "att_1" },
      { kind: "earlier", attachment: "att_2" },
    ],
  });
  assert.deepEqual(m.notFinished, { reason: "second PR", merged: true, by: "ana", at: 5 });
  assert.equal(notFinishedLine(m.notFinished), "Not finished: second PR");
  assert.equal(notFinishedLine({ reason: null }), "Not finished · no reason given");
  // A marked row with nothing merged, and a platform from before the mark.
  assert.deepEqual(marksOf({ marks: [{ kind: "not_finished", reason: "verify", merged: false }] }).notFinished, { reason: "verify", merged: false, by: undefined, at: undefined });
  assert.deepEqual(marksOf({ marks: [{ kind: "merged_not_closed" }] }).notFinished, { reason: null, merged: true });
  assert.deepEqual(m.after, { words: "after #1859", repo: "acme/app" });
  assert.deepEqual([...m.earlier], ["att_1", "att_2"]);
  assert.equal(marksOf({ marks: [{ kind: "after", number: 3 }] }).after.repo, undefined);
});

test("a board counts the asks that wait on the reader, raised ones included", () => {
  const ask = (over) => ({ id: "ask_1", question: "Ship?", options: [], mine: false, raised: false, can_answer: false, who: "a", who_name: "Sam", asked_by: "an agent on m1", ...over });
  const zones = [
    { rows: [{ id: "row_1", ask: ask({ mine: true }) }, { id: "row_2" }, { id: "row_3", ask: ask({ id: "" , raised: true, mine: true }) }] },
    { rows: [{ id: "row_4", ask: ask({ mine: false }) }] },
  ];
  assert.deepEqual(needsYou({ zones }).map((r) => r.id), ["row_1", "row_3"]);
  assert.deepEqual(needsYou({ zones: [{ rows: [] }] }), []);
  assert.equal(needsYouLine(2), "Needs you (2)");
});

test("an agent's issue is a chip on a session row and a swarm card, the first and how many more (#372)", () => {
  const on = (issue, ...titles) => ({ issue, boards: titles.map((title, i) => ({ project: P, board: B, title, row: `row_${i}` })) });
  assert.equal(onIssueChip([]), null);
  assert.equal(onIssueChip([null, undefined]), null);
  assert.deepEqual(onIssueChip([null, on("#12", "Launch")]), { label: "#12", title: "#12 on Launch", path: `/p/${P}/boards/${B}#row=row_0` });
  assert.deepEqual(onIssueChip([on("#12")]), { label: "#12", title: "Started on #12", path: null });
  assert.deepEqual(onIssueChip([on("#12", "Launch"), null, on("#13"), on("#14", "Later")]), { label: "#12 +2", title: "#12 on Launch (and 2 more)", path: `/p/${P}/boards/${B}#row=row_0` });
  // A session's card is on each of its panes: it counts once, with the board an agent's copy knows.
  assert.deepEqual(onIssueChip([on("#12"), on("#12"), on("#12", "Launch")]), { label: "#12", title: "#12 on Launch", path: `/p/${P}/boards/${B}#row=row_0` });
  assert.deepEqual(onIssueChip([{ issue: "#12", project: P }, { issue: "#12", project: "prj_other" }]).label, "#12 +1");
});

test("a pane's board group is its agent's first board, else No board (#372)", () => {
  const on = (...titles) => ({ issue: "#1", boards: titles.map((title) => ({ project: P, board: B, title, row: "r" })) });
  assert.equal(boardGroup(on("Launch", "Later")), "Launch");
  assert.equal(boardGroup(on("")), "Untitled board");
  assert.equal(boardGroup(on()), NO_BOARD);
  assert.equal(boardGroup({ issue: "#1" }), NO_BOARD);
  assert.equal(boardGroup(null), NO_BOARD);
  assert.equal(boardGroup(undefined), NO_BOARD);
});

test("a live item's tone, and how long a stall has been", () => {
  assert.deepEqual(["open", "checks_running", "checks_failed", "merged", "closed", "other"].map(liveTone), ["info", "accent", "danger", "ok", "muted", "muted"]);
});

test("a group moves one place, and not past either end", () => {
  const g = [{ id: "a" }, { id: "b" }, { id: "c" }];
  assert.deepEqual(groupMove(g, "b", false), { before: "a" });
  assert.deepEqual(groupMove(g, "a", true), { before: "c" });
  assert.deepEqual(groupMove(g, "b", true), { before: null });
  assert.equal(groupMove(g, "a", false), undefined);
  assert.equal(groupMove(g, "c", true), undefined);
  assert.equal(groupMove(g, "zzz", true), undefined);
});

test("the PRs behind a row are its own item if it is one, then the attached ones, once each", () => {
  const pr = (id, number) => ({ pointer: { kind: "forge_item", id }, live: { kind: "pr", repo: "acme/app", number, state: "open", title: "t" } });
  const row = { pointer: { kind: "issue", id: "iss_1" }, live: { kind: "native", number: 1, state: "open", title: "t" }, attachments: [{ role: "work", ...pr("fi_1", 7) }, { role: "work", ...pr("fi_1", 7) }, { role: "proof", ...pr("fi_2", 8) }, { role: "work", pointer: { kind: "link", url: "https://x.test/" } }] };
  assert.deepEqual(prsOf(row).map((p) => p.id), ["fi_1"]);
  assert.deepEqual(prsOf({ ...pr("fi_3", 9), attachments: [] }).map((p) => p.id), ["fi_3"]);
});

test("a check is its status until it's done, then its conclusion; a timeout fails; only an https link is kept", () => {
  const c = (status, conclusion = null, url = null) => ({ name: "e2e", status, conclusion, url });
  assert.deepEqual([c("completed", "success"), c("completed", "failure"), c("queued"), c("in_progress"), c("completed", "timed_out"), c("completed", "skipped")].map((x) => asCheck(x).state), ["success", "failure", "queued", "running", "failure", "skipped"]);
  assert.equal(asCheck(c("completed", "success", "https://x.test/run")).url, "https://x.test/run");
  assert.equal(asCheck(c("completed", "success", "javascript:alert(1)")).url, null);
});

test("a block's branch, pushed state and uncommitted files show only once it has stopped working", () => {
  const facts = { branch: "feat/x", head: "abc1234", pushed: false, uncommitted: 2 };
  assert.deepEqual(settledFacts({ state: "working", ...facts }), []);
  assert.deepEqual(settledFacts({ state: "needs_input", ...facts }), []);
  assert.deepEqual(settledFacts({ state: "idle", ...facts }), ["feat/x@abc1234", "unpushed", "2 uncommitted"]);
  assert.equal(settledFacts({ state: "closed", ...facts }).length, 3);
});

test("a blocked row says what blocks it, or that it can't say, and the board counts the rows that can start", () => {
  const m = marksOf({
    marks: [
      { kind: "blocked_by", number: 7, title: "Design", repo: "acme/app" },
      { kind: "blocked_by" },
    ],
  });
  assert.deepEqual(m.blocked, [{ words: "blocked by #7", title: "Design", repo: "acme/app" }, { words: UNSEEN_BLOCKER }]);
  assert.equal(UNSEEN_BLOCKER, "blocked by something you can't see");
  assert.equal(readyCount({ ready: ["row_1", "row_2"] }), 2);
  assert.equal(readyCount({}), 0);
  const live = { number: 7, title: "Design" };
  assert.equal(relationLine({ kind: "blocks", direction: "in", other: live }), "Blocked by #7 Design");
  assert.equal(relationLine({ kind: "blocks", direction: "out", other: live }), "Blocks #7 Design");
  assert.equal(relationLine({ kind: "duplicate_of", direction: "in" }), "Duplicated by something you can't see");
  assert.equal(relationLine({ kind: "discovered_from", direction: "out", other: live }), "Discovered from #7 Design");
});

test("an answered ask's card, with no asked-at, shows no age (#2049)", () => {
  const ask = { id: "ask_1", question: "Ship?", options: [], mine: false, raised: false, can_answer: false, who: "", who_name: "", asked_by: "an agent", created_at: 0 };
  const now = Date.UTC(2026, 11, 9);
  assert.equal(askNeed(ask, 2045, now).age, "", "not 20796d, the days since 1970");
  assert.equal(askNeed({ ...ask, created_at: now - 5 * 60_000 }, 2045, now).age, "5m");
});

test("a stalled row says how long, takes the danger tone, and a block holds its row until it closes or is released", () => {
  assert.deepEqual(["0", "59", "60", "65", "1440", "3000"].map((m) => stalledFor(0, Number(m) * 60_000)), ["0m", "59m", "1h", "1h5m", "1d", "2d"]);
  const m = marksOf({ marks: [{ kind: "stalled", since: 1_000 }] }, 1_000 + 42 * 60_000);
  assert.deepEqual(m.stalled, { words: "stalled 42m", since: 1_000 });
  const block = (state) => ({ role: "work", block: { state }, released: false });
  assert.equal(holdsRow(block("idle")), true);
  assert.equal(holdsRow(block("closed")), false);
  assert.equal(holdsRow({ ...block("working"), released: true }), false);
  assert.equal(holdsRow({ role: "proof", block: { state: "working" } }), false);
  assert.equal(holdsRow({ role: "work" }), false, "a reader who can't see the block sees no claim");
});

test("folds: everything starts open, a toggle is kept per board, and a bad or blocked store reads as none (#480)", async () => {
  const { FOLD_DONE_BY_DEFAULT, groupFold, groupLaneFold, isFolded, laneFold, loadFolds, saveFolds } = await import("../src/shared/boards/folds.ts");
  const mem = new Map();
  globalThis.localStorage = { getItem: (k) => mem.get(k) ?? null, setItem: (k, v) => void mem.set(k, v) };
  assert.equal(FOLD_DONE_BY_DEFAULT, false);
  assert.equal(isFolded({}, groupFold("zon_1")), false);
  assert.equal(isFolded({}, laneFold("lane_done")), false);
  assert.equal(groupLaneFold("zon_1", "lane_done"), "lane:zon_1:lane_done");
  assert.equal(groupLaneFold(null, "lane_done"), "lane:none:lane_done");
  assert.notEqual(groupLaneFold("zon_1", "lane_done"), laneFold("lane_done"));
  const inA = { [groupLaneFold("zon_1", "lane_done")]: true };
  assert.equal(isFolded(inA, groupLaneFold("zon_1", "lane_done")), true);
  assert.equal(isFolded(inA, groupLaneFold("zon_2", "lane_done")), false, "another group's lane is untouched");
  assert.equal(isFolded(inA, groupLaneFold(null, "lane_done")), false);
  assert.equal(isFolded(inA, laneFold("lane_done")), false);
  saveFolds("brd_a", { [groupFold("zon_1")]: true, [laneFold("lane_next")]: false });
  assert.deepEqual(loadFolds("brd_a"), { "group:zon_1": true, "lane:lane_next": false });
  assert.deepEqual(loadFolds("brd_b"), {}, "another board is untouched");
  mem.set("arugula.board.folds.brd_c", "not json");
  assert.deepEqual(loadFolds("brd_c"), {});
  mem.set("arugula.board.folds.brd_d", JSON.stringify({ a: true, b: "yes", c: 1 }));
  assert.deepEqual(loadFolds("brd_d"), { a: true });
  globalThis.localStorage = { getItem: () => { throw new Error("blocked"); }, setItem: () => { throw new Error("blocked"); } };
  assert.deepEqual(loadFolds("brd_a"), {});
  saveFolds("brd_a", { x: true });
  delete globalThis.localStorage;
});

test("a board from a Plane epic says where from, links only an https url, and counts what it left out", () => {
  assert.equal(sourceLine({ key: "ARUGU-10" }), "From Plane · ARUGU-10");
  assert.equal(sourceLinked({ url: "https://app.plane.so/a/browse/ARUGU-10/" }), true);
  assert.equal(sourceLinked({ url: "javascript:alert(1)" }), false);
  assert.equal(sourceLinked({ url: "" }), false);
  assert.equal(leftOutLine(1), "1 done child left out");
  assert.equal(leftOutLine(3), "3 done children left out");
});

test("a Doc's chip says its written sections, or the machine it is on; only work is a PR", () => {
  const doc = { kind: "doc", id: "pdc_0123456789abcdef0123456789abcdef" };
  assert.equal(docWords({ pointer: doc, sections: 5, written: 3 }), "3/5");
  assert.equal(docWords({ pointer: doc, sections: 2 }), "0/2");
  assert.equal(docWords({ pointer: doc, sections: 0, written: 0 }), "", "a Doc with no sections says nothing");
  assert.equal(docWords({ pointer: doc, missing: true }), "");
  const machine = { kind: "machine_doc", machine: "m1", doc: "00112233445566ff", title: "Perf notes" };
  assert.equal(docWords({ pointer: machine, machine_name: "geek-box" }), "on geek-box");
  assert.equal(docWords({ pointer: machine }), "on a machine");
  assert.equal(docWords({ pointer: machine, machine_name: "geek-box", sections: 2, written: 1 }), "1/2 on geek-box", "a machine Doc with a copy has counts");
  assert.equal(pointerLabel(machine), "Perf notes");
  assert.equal(pointerLabel(doc), "Doc 01234567");
  assert.equal(pointerText(machine), "", "a machine Doc is never typed in");
  assert.equal(docHref(P, doc.id, (path) => `https://x.test${path}`), `https://x.test/p/${P}/docs/${doc.id}`);
  assert.equal(docHref(P, doc.id, () => undefined), undefined);
  assert.equal(onBoardWords({ strip: true, rows: 0 }), "Docs strip");
  assert.equal(onBoardWords({ strip: false, rows: 1 }), "1 row");
  assert.equal(onBoardWords({ strip: true, rows: 2 }), "Docs strip, 2 rows");
  // Only work is a row's PR: proof is none.
  const pr = { kind: "forge_item", id: "fi_1" };
  const live = { state: "open", kind: "pr", repo: "a/b", number: 1, title: "t" };
  const row = { pointer: { kind: "none" }, live: null, attachments: [{ id: "att_1", role: "proof", pointer: { kind: "forge_item", id: "fi_9" }, live }, { id: "att_2", role: "work", pointer: pr, live }] };
  assert.deepEqual(prsOf(row).map((p) => p.id), ["fi_1"]);
});

test("the lanes are the board's four, in order, and none is a place a person puts a row (Arugula #1383)", () => {
  assert.deepEqual(LANES.map((l) => l.lane), ["next", "doing", "review", "done"]);
  assert.deepEqual(LANES.map((l) => l.title), ["Next", "Doing", "Review", "Done"]);
});

test("a find box matches a row by number, tracker key or words, and every word has to hold (#546)", () => {
  const row = (title, number, extra = {}, note = "") => ({ pointer: { kind: "issue", id: "iss_1" }, note, live: { title, number, kind: "native", state: "open", ...extra } });
  const a = row("Search the board", 541);
  const b = row("Plane epics fold", 12, { identifier: "ARUGU", provider: "plane" }, "folded lanes unfold on a match");
  const note = { pointer: { kind: "none" }, note: "Remember the Launch checklist" };
  assert.equal(rowMatches(a, ""), true, "an empty find keeps every row");
  assert.equal(rowMatches(a, "  "), true);
  assert.equal(rowMatches(a, "#541"), true);
  assert.equal(rowMatches(a, "541"), true);
  assert.equal(rowMatches(a, "#54"), false, "a number is the whole number, not a prefix");
  assert.equal(rowMatches(a, "#12"), false);
  assert.equal(rowMatches(b, "arugu-12"), true, "a tracker key, in any case");
  assert.equal(rowMatches(b, "ARUGU-13"), false);
  assert.equal(rowMatches(a, "ARUGU-541"), false, "a native issue has no tracker key");
  assert.equal(rowMatches(a, "SEARCH BOARD"), true, "words in any order, any case");
  assert.equal(rowMatches(a, "search lane"), false, "every word has to appear");
  assert.equal(rowMatches(b, "unfold match"), true, "the note is read");
  assert.equal(rowMatches(b, "#12 unfold"), true, "a number and a word together");
  assert.equal(rowMatches(b, "#13 unfold"), false);
  assert.equal(rowMatches(note, "launch"), true, "a note row has its note");
  assert.equal(rowMatches(note, "#1"), false);
  assert.equal(rowMatches(row("Search", 1, { labels: ["boards"] }), "boards"), true, "plain words read the labels");
  assert.equal(rowMatches(row("Run", 0), "#0"), false, "a run has no number");
  assert.equal(findLine(7, 89), "7 of 89 rows");
  assert.equal(findLine(1, 1), "1 of 1 row");
});

test("a boards list filters by title, epic key or goal, open and closed alike (#546)", () => {
  const b = { title: "Launch", goal: "Ship the editor", source: { key: "ARUGU-10" } };
  assert.equal(boardMatches(b, ""), true);
  assert.equal(boardMatches(b, "launch"), true);
  assert.equal(boardMatches(b, "arugu-10"), true);
  assert.equal(boardMatches(b, "ship editor"), true);
  assert.equal(boardMatches(b, "ship docs"), false);
  assert.equal(boardMatches({ title: "Done one", goal: "", source: undefined }, "arugu"), false);
});

test("label: and @ in the find box are a label and a person; the menus are OR within and AND across (#547)", () => {
  const row = (title, labels, assignees) => ({ pointer: { kind: "issue", id: "iss_1" }, note: "", live: { title, number: 4, kind: "native", state: "open", labels, assignees } });
  const a = row("Search", ["boards", "ui"], ["Ana Diaz"]);
  const b = row("Fold", ["docs"], ["bob"]);
  const c = row("Bare", undefined, undefined);
  assert.equal(rowMatches(a, "label:boards"), true);
  assert.equal(rowMatches(a, "LABEL:UI"), true, "any case");
  assert.equal(rowMatches(a, "label:board"), false, "a label is whole");
  assert.equal(rowMatches(b, "label:boards"), false);
  assert.equal(rowMatches(c, "label:boards"), false, "no labels, no match");
  assert.equal(rowMatches(a, "@ana"), true, "part of a name");
  assert.equal(rowMatches(a, "@ana_diaz"), true, "a space reads as _");
  assert.equal(rowMatches(a, "@bob"), false);
  assert.equal(rowMatches(c, "@bob"), false);
  assert.equal(rowMatches(a, "label:boards @ana search"), true, "words together");
  assert.equal(rowMatches(a, "label:boards @bob"), false, "every word has to hold");
  assert.equal(rowMatches(a, "label:"), false, "a bare label: is text");
  assert.equal(rowHasLabel(a, " Boards "), true);
  assert.equal(rowHasPerson(a, ""), false);
  const f = (labels, people, q = "") => ({ q, labels, people });
  assert.deepEqual([a, b, c].map((r) => rowPasses(r, f([], []))), [true, true, true], "no filter keeps all");
  assert.deepEqual([a, b, c].map((r) => rowPasses(r, f(["boards", "docs"], []))), [true, true, false], "any label of the menu");
  assert.deepEqual([a, b, c].map((r) => rowPasses(r, f(["boards", "docs"], ["bob"]))), [false, true, false], "the menus both hold");
  assert.deepEqual([a, b, c].map((r) => rowPasses(r, f(["boards", "docs"], ["bob", "ana"], "fold"))), [false, true, false], "and the text");
  assert.equal(filtering(f([], [])), false);
  assert.equal(filtering(f([], [], " x ")), true);
  assert.equal(filtering(f(["a"], [])), true);
  assert.deepEqual(filterChoices([a, b, row("x", ["Docs", "ui"], ["bob"]), c], "labels"), [
    { value: "docs", count: 2 }, { value: "ui", count: 2 }, { value: "boards", count: 1 },
  ].sort((x, y) => y.count - x.count || x.value.localeCompare(y.value)), "most common first, each once");
  assert.deepEqual(filterChoices([a, b], "assignees").map((x) => x.value), ["Ana Diaz", "bob"]);
});

test("the Group menu: each group with its rows, No group last, and a row passes when its group is picked (Arugula #1129)", () => {
  const rows = [{ group: "zone_a" }, { group: "zone_a" }, { group: null }, {}];
  assert.deepEqual(groupChoices([{ id: "zone_a", title: "Phase 1" }, { id: "zone_b", title: "Phase 2" }], rows), [
    { value: "zone_a", label: "Phase 1", count: 2 },
    { value: "zone_b", label: "Phase 2", count: 0 },
    { value: NO_GROUP, label: "No group", count: 2 },
  ]);
  assert.deepEqual(groupChoices([{ id: "zone_a", title: "Phase 1" }], [{ group: "zone_a" }]).map((c) => c.value), ["zone_a"], "No group only when a row has none");
  const r = (group) => ({ pointer: { kind: "none" }, note: "x", group });
  const f = (groups) => ({ q: "", labels: [], people: [], groups });
  assert.deepEqual([r("zone_a"), r("zone_b"), r(null)].map((x) => rowPasses(x, f(["zone_a", NO_GROUP]))), [true, false, true]);
  assert.equal(filtering(f([])), false);
  assert.equal(filtering(f(["zone_b"])), true);
});

test("a filter lives in the URL hash, and the chips fold into +N (#547)", () => {
  const f = { q: "fold", labels: ["boards", "needs work"], people: ["Ana Diaz"] };
  const h = filterHash(f);
  assert.equal(h, "q=fold&label=boards&label=needs+work&person=Ana+Diaz");
  assert.deepEqual(parseFilterHash("#" + h), f);
  assert.equal(filterHash({ q: " ", labels: [], people: [] }), "");
  assert.equal(parseFilterHash(""), null);
  assert.equal(parseFilterHash("#other=1"), null, "a hash that names no filter is none");
  assert.deepEqual(parseFilterHash("#label=x&label="), { q: "", labels: ["x"], people: [] });
  assert.deepEqual(topAndMore(["a", "b", "c", "d", "e"], 3), { top: ["a", "b", "c"], more: 2 });
  // The Group menu (Arugula #1129): its ids ride in the hash, and only when picked.
  const g = { q: "", labels: [], people: [], groups: ["zone_a", NO_GROUP] };
  assert.equal(filterHash(g), "group=zone_a&group=none");
  assert.deepEqual(parseFilterHash("#group=zone_a&group=none"), g);
  assert.deepEqual(topAndMore(["a"], 3), { top: ["a"], more: 0 });
});

// The Steps view (Arugula #763): a reorder keeps to its group's order, a link is an arrow the way its kind runs.
test("a host is this page's machine when its address is the client's, and one that is gone is not", async () => {
  const { isThisMachine } = await import("../src/shell/this-machine.ts");
  assert.equal(isThisMachine("e2e:dmn_a", () => "e2e:dmn_a"), true);
  assert.equal(isThisMachine("e2e:dmn_a", () => "e2e:dmn_b"), false);
  assert.equal(isThisMachine("", () => ""), true);
  assert.equal(isThisMachine("", () => { throw new Error("gone"); }), false);
});

test("a row waiting on a person says who, and a stall doesn't colour it (#764)", () => {
  const ask = { id: "ask_1", question: "Ship?", options: [], mine: false, raised: false, can_answer: true, who: "acc", who_name: "Sam", asked_by: "an agent on m1" };
  assert.deepEqual(waitingOf({ ask }), { words: "waiting on Sam", mine: false });
  assert.deepEqual(waitingOf({ ask: { ...ask, mine: true } }), { words: "waiting for you", mine: true }, "the reader's own ask keeps its words (#903)");
  assert.equal(waitingOf({ ask: { ...ask, raised: true, id: "", who: "", who_name: "" } }), null, "the board's own ask waits on nobody");
  assert.equal(waitingOf({}), null);
  assert.equal(waitingOf({ ask: { ...ask, who_name: "" } }).words, "waiting on someone");
  // On the agent's chip, ahead of a stall and of the agent's own wait.
  const block = { role: "work", pointer: { kind: "block", machine: "m", pane: "7" }, block: { state: "idle" } };
  assert.deepEqual(chipOf(block, "stalled 2h", waitingOf({ ask })), { label: "agent", state: "waiting on Sam", tone: "muted" });
  assert.deepEqual(chipOf(block, null, waitingOf({ ask: { ...ask, mine: true } })), { label: "agent", state: "waiting for you", tone: "warn" });
  assert.equal(chipOf({ ...block, block: { state: "needs_input" } }, null, waitingOf({ ask })).state, "waiting on Sam");
  assert.equal(chipOf({ ...block, released: true }, null, waitingOf({ ask })).state, "idle", "an agent taken off the row doesn't carry it");
  assert.equal(chipOf(block, "stalled 2h", null).state, "stalled 2h");
});

test("a row's live session: the one that needs you first, then working, then stopped, then those that no longer move the row; the latest attached first among equals", () => {
  const block = (id, state, extra = {}) => ({ id, role: "work", pointer: { kind: "block", machine: "m1", pane: id.slice(-1) }, block: { state, ...extra } });
  const ses = (session, state, live = true) => ({ session, state, live, branch: `arugula/${session}-fix` });
  const keys = (r, w) => liveSessions(r, w).map((s) => s.key);
  assert.deepEqual(keys({ attachments: [block("a1", "idle"), block("a2", "working"), block("a3", "idle")] }), ["a2", "a3", "a1"]);
  assert.deepEqual(keys({ attachments: [block("a1", "working"), block("a2", "needs_input")], sessions: [ses("s1", "working")] }), ["a2", "s1", "a1"]);
  // Closed, released and stopped ones come last; proof and other pointers aren't sessions.
  assert.deepEqual(
    keys({ attachments: [block("a1", "closed"), { ...block("a2", "working"), released: true }, { ...block("a3", "idle"), role: "proof" }, { id: "a4", role: "work", pointer: { kind: "issue", id: "iss_1" } }, block("a5", "idle")], sessions: [ses("s1", "done", false)] }),
    ["a5", "s1", "a2", "a1"],
  );
  // The agent that holds the row waits with its open ask.
  const [held] = liveSessions({ attachments: [block("a1", "idle", { title: "Fixer", branch: "arugula/x", head: "abc1234", diffstat: { files: 2, added: 5, removed: 1 } })] }, { words: "waiting for you", mine: true });
  assert.deepEqual(held, { kind: "block", key: "a1", machine: "m1", pane: "1", name: "Fixer", word: "waiting for you", tone: "warn", facts: ["arugula/x@abc1234", "2 files, +5 −1"], needs: true });
  // A stall is said by the agent that holds the row, while it waits on no one.
  const [stalled] = liveSessions({ attachments: [block("a1", "idle")] }, null, "idle 2h");
  assert.deepEqual([stalled.word, stalled.tone, stalled.needs], ["idle 2h", "danger", false]);
  assert.equal(liveSessions({ attachments: [block("a1", "idle")] }, { words: "waiting on Sam", mine: false }, "idle 2h")[0].word, "waiting on Sam");
  const [hosted] = liveSessions({ attachments: [], sessions: [ses("s9", "needs_input")] });
  assert.deepEqual(hosted, { kind: "hosted", key: "s9", session: "s9", live: true, name: "s9-fix", word: "needs input", tone: "warn", facts: [], needs: true });
  assert.deepEqual(liveSessions({ attachments: [] }), []);
});

test("the desk's words: open PRs once each, a PR's queue, how long main is red, the title block's meta and the progress line (Lift 5a)", () => {
  const live = (number, state, more = {}) => ({ state, kind: "pr", number, title: `PR ${number}`, ...more });
  const pr = (id, l) => ({ id: `att_${id}`, role: "work", pointer: { kind: "forge_item", id }, live: l });
  const row = (id, attachments, pointer = { kind: "none" }, l = null) => ({ id, pointer, live: l, attachments });
  const v = { zones: [{ rows: [row("r1", [pr("fi_1", live(1, "checks_running", { queued: true, queued_since: 60_000 })), pr("fi_2", live(2, "merged"))]), row("r2", [pr("fi_1", live(1, "open"))], { kind: "forge_item", id: "fi_3" }, live(3, "open"))] }] };
  const prs = openPrs(v);
  assert.deepEqual(prs.map((p) => [p.id, p.row.id, p.label]), [["fi_1", "r1", "#1"], ["fi_3", "r2", "#3"]]);
  assert.equal(prWord(prs[0].live, 13 * 60_000), "queued 12m");
  assert.equal(prWord(prs[1].live), "open");
  const now = 10 * 3_600_000;
  assert.equal(redLine({ branch: "main", opened_at: now - 3 * 3_600_000 - 1 }, now), "main has been red for 3 hours");
  assert.equal(redLine({ branch: "main", opened_at: now - 60_000 }, now), "main has been red for 1 minute");
  assert.equal(redLine({ branch: "release", opened_at: now - 50 * 3_600_000 }, now), "release has been red for 2 days");
  assert.deepEqual(deskLine({ done: 140, total: 191 }, 2, prs, 3 * 60_000), ["140/191", "2 ask you", "#1 queued 2m"]);
  assert.deepEqual(deskLine({ done: 0, total: 0 }, 1, []), ["1 asks you"]);
  assert.equal(progressWords({ done: 140, total: 191, proven: 105, review: 2 }), "73% · 140 of 191 done · 105 proven · 2 in review");
  assert.equal(progressWords({ done: 0, total: 0, proven: 0, review: 0 }), "No work yet");
});

test("a tile says its state in a word and who it waits on, no fill; those that wait on you sort first (Lift 5a)", () => {
  const ask = (mine, who_name = "Jake") => ({ id: "a", mine, raised: false, who_name, question: "q", options: [] });
  const row = (lane, more = {}) => ({ id: lane, lane, pointer: { kind: "issue", id: "iss_1" }, live: { state: "open", kind: "native", number: 1, title: "t" }, attachments: [], marks: [], ...more });
  assert.deepEqual(tileState(row("doing", { ask: ask(true) })), { mark: "asks", word: "asks you", needs: true });
  assert.deepEqual(tileState(row("review", { ask: ask(false) })), { mark: "waits", word: "asks Jake" });
  assert.deepEqual(tileState(row("doing", { attachments: [{ role: "work", released: false, block: { state: "needs_input" }, pointer: { kind: "block" } }] })), { mark: "asks", word: "needs you", needs: true });
  assert.deepEqual(tileState(row("review", { live: { state: "checks_failed", kind: "pr", number: 2, title: "t" } })), { mark: "failing", word: "failing" });
  assert.deepEqual(tileState(row("doing", { marks: [{ kind: "stalled", since: 0 }] }), 42 * 60_000), { mark: "stuck", word: "stalled 42m" });
  assert.deepEqual(["next", "doing", "review", "done"].map((l) => tileState(row(l)).mark), ["idle", "working", "waits", "done"]);
  assert.equal(tileState(row("done")).word, undefined, "no word, and never no proof");
  // The meta line: the open PR, else a done item's end; who works on it; else no agent yet.
  const pr = { role: "work", pointer: { kind: "forge_item", id: "fi_9" }, live: { state: "open", kind: "pr", number: 9, title: "p", queued: true, queued_since: 1 } };
  assert.deepEqual(tileMeta(row("review", { attachments: [pr] }), { name: "fix-crumb", word: "working" }, 120_001), ["PR #9 · queued 2m", "fix-crumb · working"]);
  assert.deepEqual(tileMeta(row("done", { live: { state: "merged", kind: "pr", number: 3, title: "t" }, proof: { by: "ci" } }), undefined), ["merged · proven"]);
  assert.deepEqual(tileMeta(row("done", { live: { state: "closed", kind: "native", number: 3, title: "t" } }), undefined), ["closed"]);
  assert.deepEqual(tileMeta(row("next"), undefined), ["no agent yet"]);
  // A row an environment runs says Live in it, with the commit, release, source and age on hover (Arugula #1769); none says nothing.
  const prod = { environment: "production", source: "running_server", commit: "1a2b3c4d5e6f7a8b9c0d1a2b3c4d5e6f7a8b9c0d", release: "server-412", observed_at: 0 };
  assert.deepEqual(tileMeta(row("done", { live: { state: "closed", kind: "native", number: 3, title: "t" }, live_in: [prod] }), undefined, 180_000), ["closed", "Live in production"]);
  assert.deepEqual(liveInOf({ live_in: [prod, { ...prod, environment: "staging", source: "deploy", release: undefined }] }, 180_000), [
    { environment: "production", words: "Live in production", title: "1a2b3c4d5e6f (server-412) · the running server · 3m ago" },
    { environment: "staging", words: "Live in staging", title: "1a2b3c4d5e6f · its last deploy · 3m ago" },
  ]);
  assert.deepEqual(liveInOf({}), []);
  assert.deepEqual(needsFirst([row("a"), row("b", { ask: ask(true) }), row("c")]).map((r) => r.id), ["b", "a", "c"]);
});

test("the agents' items on a board's issues: by row, oldest first; who they wait on; a tile's word; the fold; an answer's Activity words (Arugula #1469)", () => {
  const rows = [
    { id: "row_1", pointer: { kind: "issue", id: "iss_1" } },
    { id: "row_2", pointer: { kind: "issue", id: "iss_2" } },
    { id: "row_3", pointer: { kind: "forge_item", id: "fi_3" } },
  ];
  const item = (id, more = {}) => ({ id, kind: "todo", group: "decide", counts: true, title: id, from: {}, subject: { type: "proposal", id, url: "/inbox", issue: "iss_1" }, since: 2, ...more });
  const items = [
    item("prp_b", { since: 5 }),
    item("prp_a", { since: 1, kind: "approval", answer: { via: "card", options: ["Approve", "Deny"] } }),
    item("ses_1:9", { kind: "agent_ask", subject: { type: "session", id: "ses_1", url: "/p/x/chat/r?msg=1", issue: "iss_2" }, for: "acc_jake" }),
    item("ask_1", { kind: "board_ask" }),
    item("fi_9:checks_failed", { kind: "checks_failed" }),
    item("prp_done", { done_at: 3 }),
    item("prp_other", { subject: { type: "proposal", id: "prp_other", url: "/inbox", issue: "iss_9" } }),
    item("prp_none", { subject: { type: "proposal", id: "prp_none", url: "/inbox" } }),
  ];
  const by = boardItems(rows, items);
  assert.deepEqual([...by.keys()], ["row_1", "row_2"]);
  assert.deepEqual(by.get("row_1").map((i) => i.id), ["prp_a", "prp_b"], "a board ask is the row's own, an alert isn't Needs you, done ones go");
  const name = (a) => (a === "acc_jake" ? "Jake" : a);
  assert.equal(itemFor(items[2], "acc_me", name), "Jake");
  assert.equal(itemFor(items[0], "acc_me", name), "you");
  assert.equal(itemFor({ for: "acc_me" }, "acc_me", name), "you");
  assert.equal(itemWord(items[0], "you"), "waits on you");
  assert.equal(itemWord(items[2], "Jake"), "asks Jake");
  // A to-do's how is its line with newlines; an approval answers in place, an agent's ask opens where it is.
  const todo = itemNeed(item("prp_t", { lines: ["Why: the key expired", "op item get\nrotate"], answer: { via: "todo", options: ["Done", "Can't"] } }), "you", 7, 2 + 5 * 60_000);
  assert.deepEqual([todo.kind, todo.for, todo.subject.id, todo.lines, todo.how, todo.age], ["todo", "you", "#7", ["Why: the key expired"], "op item get\nrotate", "5m"]);
  assert.deepEqual(todo.answer, { via: "todo", options: [{ id: "Done", label: "Done" }, { id: "Can't", label: "Can't" }] });
  assert.equal(itemNeed(items[1], "you", 1).answer.via, "card");
  assert.equal(itemNeed(items[2], "Jake", 2).answer, undefined);
  // A tile names who is asked; one that waits on you sorts first.
  const tile = (id, more = {}) => ({ id, lane: "doing", pointer: { kind: "issue", id }, live: null, attachments: [], marks: [], ...more });
  assert.deepEqual(tileState(tile("a"), 0, false, { word: "waits on you", mine: true }), { mark: "asks", word: "waits on you", needs: true });
  assert.deepEqual(tileState(tile("a"), 0, false, { word: "asks Jake", mine: false }), { mark: "waits", word: "asks Jake" });
  assert.deepEqual(needsFirst([tile("a"), tile("b")], (r) => r.id === "b").map((r) => r.id), ["b", "a"]);
  // Activity: a board ask's and an approval's answer; a to-do's what and the note its record keeps.
  assert.deepEqual(answeredWords({ question: "Squash?", answer: "Squash" }), { verb: "answered", what: "Squash" });
  assert.deepEqual(answeredWords({ kind: "approval", question: "Start?", answer: "Approve" }), { verb: "answered", what: "Approve" });
  assert.deepEqual(answeredWords({ kind: "todo", question: "Rotate the key", answer: "Done", note: "in 1Password" }), { verb: "did", what: "Rotate the key", note: "in 1Password" });
  assert.deepEqual(answeredWords({ kind: "todo", question: "Rotate the key", answer: "Can't" }), { verb: "couldn't do", what: "Rotate the key", note: undefined });
  // A withdrawn ask (Arugula #1627) is never an answer: it says why.
  assert.deepEqual(answeredWords({ kind: "withdrawn", question: "Ship it?", answer: "Withdrawn", note: "answered in chat: A, see seq 362" }), { verb: "withdrew the ask", what: "Ship it?", note: "answered in chat: A, see seq 362" });
});

test("a board's lead line says when its lead isn't reachable", () => {
  assert.equal(leadReachWords(undefined), "");
  assert.equal(leadReachWords("offline"), "(offline)");
  assert.equal(leadReachWords("lost"), "(not reachable: take the lead with board_write lead_board)");
});

// The Steps chart (Arugula #1614): columns, arrows, the chain and the strip.
import { stepChart, stepLinks, linksOf, waitWords } from "../src/shared/boards/steps.ts";

const srow = (id, n, lane, o = {}) => ({ id, lane, status: "none", attachments: [], pointer: { kind: "issue", id: `iss_${n}` }, live: { kind: "native", number: n, title: `T${n}`, state: lane === "done" ? "closed" : "open" }, ...o });
const rel = (kind, direction, n) => ({ id: `rel_${kind}${direction}${n}`, kind, direction, source: "agent", item: `iss_${n}`, removable: true });

test("Steps: a row's blocks and before links are arrows from what comes first, each once, and a stacked PR's after mark is one too", () => {
  const a = srow("row_a", 1, "next", { step: 1, place: 1, relations: [rel("before", "out", 2), rel("relates", "out", 3)] });
  const b = srow("row_b", 2, "next", { step: 2, place: 2, relations: [rel("before", "in", 1), rel("blocks", "out", 3)] });
  const c = srow("row_c", 3, "next", { step: 3, place: 3, relations: [rel("blocks", "in", 2), rel("relates", "in", 1)] });
  const pr = { id: "att_1", role: "work", pointer: { kind: "forge_item", id: "fi_9" }, live: { kind: "pr", number: 3100, repo: "acme/app", title: "base", state: "open" } };
  const d = srow("row_d", 4, "review", { step: 1, place: 1, attachments: [pr] });
  const e = srow("row_e", 5, "review", { step: 1, place: 1, marks: [{ kind: "after", number: 3100, repo: "acme/app" }] });
  const links = stepLinks([a, b, c, d, e], ["row_a", "row_b", "row_c"]);
  assert.deepEqual(
    links.map((l) => [l.from, l.to, l.kind, l.chain]),
    [
      ["row_a", "row_b", "before", true],
      ["row_b", "row_c", "blocks", true],
      ["row_d", "row_e", "after", false],
    ],
  );
  assert.deepEqual(linksOf("row_b", links).length, 2);
  assert.equal(waitWords(links[1], b), "blocked by #2");
});

test("Steps: bars sit in their step, or their place with done rows shown; rows nothing links to are the phase's strip", () => {
  const view = {
    groups: [{ id: "zon_1", title: "Phase A", rev: 1 }],
    chain: ["row_b", "row_c"],
    zones: [
      { id: "lane_next", kind: "lane", title: "Next", rev: 0, rows: [srow("row_b", 2, "next", { group: "zon_1", step: 1, place: 2, relations: [rel("before", "out", 3), rel("before", "in", 1)] }), srow("row_c", 3, "next", { group: "zon_1", step: 2, place: 3, relations: [rel("before", "in", 2)] }), srow("row_x", 9, "next", { group: "zon_1", step: 1, place: 1 })] },
      { id: "lane_done", kind: "lane", title: "Done", rev: 0, rows: [srow("row_a", 1, "done", { group: "zon_1", place: 1, relations: [rel("before", "out", 2)] })] },
    ],
  };
  const open = stepChart(view, { done: false });
  assert.equal(open.cols, 2);
  assert.deepEqual(open.phases[0].lines.map((l) => [l.row.id, l.col, l.chain, l.waiting]), [["row_b", 1, true, false], ["row_c", 2, true, true]]);
  assert.deepEqual(open.phases[0].loose.map((r) => r.id), ["row_x"]);
  assert.deepEqual(open.phases[0].lines[1].waits, ["after #2"]);
  assert.deepEqual(open.chain, ["#2", "#3"]);
  const all = stepChart(view, { done: true });
  assert.equal(all.cols, 3);
  assert.deepEqual(all.phases[0].lines.map((l) => [l.row.id, l.col]), [["row_a", 1], ["row_b", 2], ["row_c", 3]]);
  assert.deepEqual(all.phases[0].lines[1].waits, ["after #1 (done)"]);
  assert.equal(all.links.find((l) => l.from === "row_a").met, true);
  assert.deepEqual([all.phases[0].open, all.phases[0].done], [3, 1]);
});

test("a PR reviews beside its row's agent: the newest block holding the row; a coworker's PR has none (Arugula #1789)", () => {
  const block = (pane, over = {}) => ({ id: `att_${pane}`, role: "work", pointer: { kind: "block", machine: "m_dust", pane }, block: { state: "working" }, ...over });
  assert.equal(rowAgent({ attachments: [] }), undefined);
  assert.equal(rowAgent({ attachments: [{ id: "att_pr", role: "work", pointer: { kind: "forge_item", id: "fi_1" } }] }), undefined);
  assert.deepEqual(rowAgent({ attachments: [block("%4"), block("9")] }), { machine: "m_dust", pane: 9 });
  // An earlier agent, a closed one or one that never reported isn't it.
  assert.deepEqual(rowAgent({ attachments: [block("4"), block("9", { released: true })] }), { machine: "m_dust", pane: 4 });
  assert.equal(rowAgent({ attachments: [block("4", { block: { state: "closed" } })] }), undefined);
  assert.equal(rowAgent({ attachments: [block("4", { block: null })] }), undefined);
});
