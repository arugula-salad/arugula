// A guided session's pane (Arugula #2241): one clock, the time on a step
// against its budget, the log kept whole as moves and live reads add to
// it, and what's still to run at the end. Run with
// `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { atEnd, budgetWords, clockOf, clockWords, entryWords, onStepFor, placeOf, plainWords, saidBy, screenDone, screenFailedWords, shownLog, stillToRun, tallyWords, wholeTo, withEntries } from "../src/shared/chat/guided-words.ts";

const by = { kind: "account", id: "a", name: "Ada" };
const entry = (seq, kind, step, at = 1_000 + seq * 1_000, text = "") => ({ seq, at, step, kind, text, by });
const step = (id, state = "open", more = {}) => ({ id, title: `Do ${id}`, see: "", snag_if: "", state, ...more });

test("the clock reads m:ss, then h:mm:ss, and stops when it ends", () => {
  assert.equal(clockWords(0), "0:00");
  assert.equal(clockWords(247_900), "4:07");
  assert.equal(clockWords(3_727_000), "1:02:07");
  assert.equal(clockWords(-5), "0:00");
  assert.equal(clockOf({ started_at: 1_000 }, 61_000), 60_000);
  assert.equal(clockOf({ started_at: 1_000, ended_at: 31_000 }, 99_000), 30_000);
});

test("the time on a step runs from the last move to it, against its budget", () => {
  const s = { started_at: 1_000, current: "b", steps: [step("a"), step("b", "open", { budget: 60 })], log: [entry(1, "started", "a", 1_000), entry(2, "moved", "b", 11_000), entry(3, "moved", "a", 21_000), entry(4, "moved", "b", 31_000)] };
  assert.equal(onStepFor(s, 61_000), 30_000);
  assert.deepEqual(budgetWords(s.steps[1], 30_000), { words: "0:30 of 1:00", over: false });
  assert.deepEqual(budgetWords(s.steps[1], 70_000), { words: "1:10 of 1:00 · over budget", over: true });
  assert.deepEqual(budgetWords(s.steps[0], 5_000), { words: "0:05 on this step", over: false });
  assert.equal(onStepFor({ ...s, current: undefined }, 61_000), 0);
});

test("the log takes a move's entries and a read's, each once, and says where it's whole to", () => {
  const log = [entry(1, "started", "a"), entry(2, "passed", "a")];
  const moved = withEntries(log, [entry(4, "moved", "b")]);
  assert.deepEqual(moved.map((e) => e.seq), [1, 2, 4]);
  assert.equal(wholeTo(moved), 2, "3 is someone else's move, still to read");
  const read = withEntries(moved, [entry(3, "note", "a", 0, "slow"), entry(4, "moved", "b")]);
  assert.deepEqual(read.map((e) => e.seq), [1, 2, 3, 4]);
  assert.equal(wholeTo(read), 4);
  assert.equal(withEntries(log, []), log);
});

test("skipped steps stay, and come back first at the end", () => {
  const steps = [step("a1", "passed"), step("a2", "skipped"), step("a3", "snagged"), step("a4")];
  assert.deepEqual(stillToRun({ steps }).map((s) => s.id), ["a2", "a4"]);
  assert.equal(atEnd({ steps, current: "a4" }), false);
  assert.equal(atEnd({ steps, current: undefined }), true, "past the last step");
  assert.equal(atEnd({ steps: steps.map((s) => (s.id === "a4" ? { ...s, state: "passed" } : s)), current: "a4" }), true);
  assert.equal(tallyWords({ steps }), "1 passed · 1 snag · 1 skipped · 1 to run");
  assert.equal(tallyWords({ steps: [] }), "No steps");
  assert.equal(placeOf({ steps, current: "a3" }), 3);
});

test("the log shows what was said and marked, in words, not the moves", () => {
  const log = [entry(1, "started", "a"), entry(2, "snagged", "a", 0, "a modal"), entry(3, "moved", "b"), entry(4, "skipped", "b"), entry(5, "note", "b", 0, "slow"), entry(6, "passed", "c")];
  assert.deepEqual(shownLog(log, 3).map(entryWords), ["Skipped: offered again at the end", "slow", "Passed"]);
  assert.equal(entryWords(entry(2, "snagged", "a", 0, "a modal")), "Snag: a modal");
  // Who said it on the call, else who moved it (Arugula #2258).
  assert.equal(saidBy(entry(5, "note", "b")), by.name);
  assert.equal(saidBy({ ...entry(5, "note", "b"), speaker: { kind: "guest", id: "g_1", name: "Bo" } }), "Bo");
  // Its screen recording's start shows, saying what it's for (Arugula #2244).
  assert.deepEqual(shownLog([entry(1, "moved", "a"), entry(2, "recording", "a")], 3).map(entryWords), ["Screen recording started: each snag and note gets a clip of it"]);
});

test("a step's Markdown reads as one plain line in the bar", () => {
  assert.equal(plainWords("**Start the timer.** In Safari, open [arugula.io](https://arugula.io) and `download`"), "Start the timer. In Safari, open arugula.io and download");
});

test("a control without guided sessions shows none and no error; one with them says none yet in words", async () => {
  const { guidedAnswer } = await import("../src/shared/chat/guided-words.ts");
  const s = { id: "gds_1", steps: [], log: [] };
  assert.deepEqual(guidedAnswer(200, s), { kind: "session", session: s });
  assert.deepEqual(guidedAnswer(404, { error: "no such guided session" }), { kind: "none" });
  assert.deepEqual(guidedAnswer(404, null), { kind: "unsupported" }, "no such route: a bare 404");
  assert.deepEqual(guidedAnswer(404, {}), { kind: "unsupported" });
  assert.deepEqual(guidedAnswer(405, { error: "method not allowed" }), { kind: "unsupported" });
  assert.deepEqual(guidedAnswer(200, null), { kind: "unsupported" }, "a page that isn't one");
  assert.deepEqual(guidedAnswer(200, { id: "x" }), { kind: "unsupported" });
  assert.deepEqual(guidedAnswer(403, { error: "you don't read this room" }), { kind: "failed", words: "you don't read this room" });
  assert.deepEqual(guidedAnswer(500, null), { kind: "failed", words: "HTTP 500" });
});

test("the app's screen recording stops when its session ends, another starts, or its call is hung up (Arugula #2261)", () => {
  const on = { room: "r", phase: "on" };
  const running = { id: "gds_a" };
  assert.equal(screenDone(running, "gds_a", on, "r", true), false);
  assert.equal(screenDone(null, "gds_a", on, "r", true), false, "not read yet");
  assert.equal(screenDone({ id: "gds_a", ended_at: 5 }, "gds_a", on, "r", true), true);
  assert.equal(screenDone({ id: "gds_b" }, "gds_a", on, "r", true), true, "another took its place");
  assert.equal(screenDone(running, "gds_a", null, "r", true), true, "hung up");
  assert.equal(screenDone(running, "gds_a", { room: "other", phase: "on" }, "r", true), true, "on another call");
  assert.equal(screenDone(running, "gds_a", { room: "r", phase: "ended" }, "r", true), true);
  assert.equal(screenDone(running, "gds_a", { room: "r", phase: "reconnecting" }, "r", true), false);
  assert.equal(screenDone(running, "gds_a", null, "r", false), false, "never on its call: only the end stops it");
});

test("the pane says why the app's recording didn't start", () => {
  assert.match(screenFailedWords("denied"), /^macOS hasn't let Arugula record the screen\. .*Screen & System Audio Recording.*⌘⇧5/);
  assert.equal(screenFailedWords("could not create image from display"), "The screen recording didn't start: could not create image from display");
});
