// An owner's call settings (Arugula #1924): read from the server's list,
// shown only where it has all four, and said in a few words. Run with
// `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { callsOf, callsSummary, keepChoices, keepNote, keepWords } from "../src/platform/settings/calls-settings.ts";

const set = (calls, transcription, stt, days, daysFrom = "owner") => [
  { key: "calls", value: calls, source: "default" },
  { key: "call_transcription", value: transcription, source: "default" },
  { key: "call_stt", value: stt, source: "default" },
  { key: "call_transcript_days", value: days, source: daysFrom },
  { key: "stall_minutes", value: 30, source: "default" },
];

test("the four from the owner's settings, or none from a server without them", () => {
  assert.deepEqual(callsOf(set(true, true, "local", null)), { calls: true, transcription: true, stt: "local", days: null, daysSet: true });
  assert.deepEqual(callsOf(set(false, false, "local", 30)), { calls: false, transcription: false, stt: "local", days: 30, daysSet: true });
  assert.equal(callsOf(set(true, true, "local", 90, "default")).daysSet, false, "the server's default");
  assert.equal(callsOf([{ key: "stall_minutes", value: 30, source: "default" }]), null, "an older server");
  assert.equal(callsOf(set(true, true, "local", null).slice(1)), null, "all four or nothing");
});

test("said in a few words", () => {
  assert.equal(callsSummary(callsOf(set(true, true, "local", null))), "On · Transcribed", "an older server's none");
  assert.equal(callsSummary(callsOf(set(true, true, "local", 90, "default"))), "On · Transcribed · Kept 90 days");
  assert.equal(callsSummary(callsOf(set(true, true, "local", 30))), "On · Transcribed · Kept 30 days");
  assert.equal(callsSummary(callsOf(set(true, true, "local", 365))), "On · Transcribed · Kept a year");
  assert.equal(callsSummary(callsOf(set(true, false, "local", 30))), "On · Not transcribed");
  assert.equal(callsSummary(callsOf(set(false, true, "local", 30))), "Off");
});

test("days kept: the usual few, and another that's set", () => {
  assert.equal(keepWords(null), "As long as the thread");
  assert.equal(keepWords(1), "1 day");
  assert.deepEqual(keepChoices(30), [7, 30, 90, 365]);
  assert.deepEqual(keepChoices(14), [7, 14, 30, 90, 365]);
  assert.deepEqual(keepChoices(null), [null, 7, 30, 90, 365], "an older server's none, as it's set");
});

test("the default is said as one until the owners change it (Arugula #2344)", () => {
  assert.equal(keepNote(callsOf(set(true, true, "local", 90, "default"))), "90 days unless you change it.");
  assert.equal(keepNote(callsOf(set(true, true, "local", 30))), "");
  assert.equal(keepNote(callsOf(set(true, true, "local", null, "default"))), "", "an older server's none");
});
