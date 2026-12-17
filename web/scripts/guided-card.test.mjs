// A guided session's card (Arugula #2243): its words, and what its Approve
// sends for the rows as the person left them. Run with
// `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { cardWords } from "../src/shared/chat/guided-words.ts";
import { atWords, draftsOf, fileLabel, fileOf, filedWords, kept, mergeUp, stepTime, tally, timesWhere, tookWords, whenWords } from "../src/shared/chat/guided-card-words.ts";

const mark = (seq, offset_ms, in_recording = true) => ({ seq, at: 1_000 + offset_ms, step: "a2", offset_ms, in_recording });
const row = (id, kind, title, words, marks) => ({ id, kind, title, words, done_when: "You see a2.", marks });
const card = {
  session: "gds_1",
  room: "ob_1",
  title: "macOS rehearsal",
  started_at: 0,
  ended_at: 300_000,
  summary: {
    passed: 1,
    snagged: 1,
    skipped: 1,
    not_run: 1,
    took_ms: 300_000,
    budget_ms: 180_000,
    steps: [
      { id: "a1", title: "Download", state: "passed", spent_ms: 40_000, budget_ms: 60_000 },
      { id: "a2", title: "Install", state: "snagged", spent_ms: 180_000, budget_ms: 120_000 },
      { id: "a3", title: "Phone", state: "skipped", spent_ms: 10_000 },
      { id: "a4", title: "Sign in", state: "open", spent_ms: 0 },
    ],
  },
  rows: [
    row("r1", "snagged", "a2: It asked for a password.", "It asked for a password.", [mark(4, 90_000)]),
    row("r2", "note", "a2: the dialog is too small", "the dialog is too small", [mark(5, 120_000)]),
    row("r3", "snagged", "a2: Install snagged", "", [mark(6, 190_000)]),
  ],
  board: { id: "brd_1", title: "Onboarding" },
  boards: [
    { id: "brd_1", title: "Onboarding" },
    { id: "brd_2", title: "Desktop app" },
  ],
};

test("the summary's words", () => {
  assert.equal(tally(card.summary), "1 passed · 1 snag · 1 skipped · 1 to run");
  assert.equal(tally({ passed: 0, snagged: 0, skipped: 0, not_run: 0, took_ms: 0, steps: [] }), "No steps");
  assert.equal(tookWords(card.summary), "Took 5:00 of 3:00");
  assert.equal(stepTime(card.summary.steps[0]), "passed · 0:40 of 1:00");
  assert.equal(stepTime(card.summary.steps[1]), "snag · 3:00 of 2:00 · over budget");
  assert.equal(stepTime(card.summary.steps[2]), "skipped · 0:10");
  assert.equal(stepTime(card.summary.steps[3]), "to run");
  assert.equal(whenWords([mark(1, 90_000)]), "1:30 in the recording");
  assert.equal(whenWords([mark(1, 90_000, false), mark(2, 190_000)]), "1:30 and 3:10 into the guided session");
});

test("a card left as proposed sends nothing but Approve", () => {
  assert.equal(fileOf(card, draftsOf(card), "brd_1"), undefined);
  assert.equal(fileLabel(3, "Onboarding"), "File 3 rows on Onboarding");
  assert.equal(fileLabel(1, null), "File 1 row");
});

test("another board, an untick, an edit and a merge are what's sent", () => {
  assert.deepEqual(fileOf(card, draftsOf(card), "brd_2"), { board: "brd_2" });
  let d = draftsOf(card);
  d = d.map((x) => (x.id === "r2" ? { ...x, keep: false } : x));
  // r3 merges into the kept row above it, r1, past the unticked r2.
  d = mergeUp(d, "r3");
  d = d.map((x) => (x.id === "r1" ? { ...x, title: "a2: the password prompt" } : x));
  assert.deepEqual(
    kept(d).map((x) => [x.id, x.merged, x.words]),
    [["r1", ["r3"], "It asked for a password."]],
  );
  assert.deepEqual(fileOf(card, d, "brd_1"), { rows: [{ id: "r1", title: "a2: the password prompt", merged: ["r3"] }] });
  // The first row has nothing above it to merge into.
  assert.deepEqual(mergeUp(draftsOf(card), "r1"), draftsOf(card));
});

test("an answered card says what it filed", () => {
  const filed = {
    ...card,
    rows: card.rows.map((r, i) => ({ ...r, filed: i < 2 ? { issue: `iss_${i}`, number: 2300 + i } : { error: "no" } })),
  };
  assert.equal(filedWords(filed, "approved"), "Filed 2 rows on Onboarding; 1 not filed");
  assert.equal(filedWords(card, "denied"), "Not filed: the summary is on its issue");
  // Dismissed (Arugula #2355): nothing filed, and no summary on its issue.
  assert.equal(filedWords(card, "dismissed"), "Dismissed: nothing filed or posted");
});

test("the ended pane's line says what its card waits on", () => {
  assert.equal(cardWords({ rows: 3, state: "open" }), "3 rows to file");
  assert.equal(cardWords({ rows: 1, state: "open" }), "1 row to file");
  assert.equal(cardWords({ rows: 0, state: "open" }), "No rows filed");
  assert.equal(cardWords({ rows: 3, state: "approved" }), "Rows filed");
  assert.equal(cardWords({ rows: 3, state: "denied" }), "No rows filed");
});

test("a row's line says its times short; the summary says where they are", () => {
  assert.equal(atWords([mark(1, 83_000)]), "at 1:23");
  assert.equal(atWords([mark(1, 83_000), mark(2, 190_000)]), "at 1:23 and 3:10");
  // Who said each (Arugula #2258): the speaker, else who made the move.
  const by = (name) => ({ kind: "account", id: "", name });
  assert.equal(atWords([{ ...mark(1, 83_000), by: by("Ann") }]), "Ann at 1:23");
  assert.equal(atWords([{ ...mark(1, 83_000), by: by("Ann") }, { ...mark(2, 190_000), by: by("Ann") }]), "Ann at 1:23 and 3:10");
  assert.equal(atWords([{ ...mark(1, 83_000), by: by("Ann") }, { ...mark(2, 190_000), by: by("Bo") }]), "Ann at 1:23, Bo at 3:10");
  assert.equal(atWords([{ ...mark(1, 83_000), by: by("Ann") }, mark(2, 190_000)]), "Ann at 1:23, someone at 3:10");
  assert.equal(timesWhere({ recording: true }), "Times are in the recording");
  assert.equal(timesWhere({}), "Times are from the guided session's start");
});
