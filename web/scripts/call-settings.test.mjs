// An owner's call settings (Arugula #1924): read from the server's list,
// shown only where it has all four, and said in a few words. Run with
// `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { callsOf, callsSummary, keepChoices, keepWords } from "../src/platform/settings/calls-settings.ts";

const set = (calls, transcription, stt, days) => [
  { key: "calls", value: calls, source: "default" },
  { key: "call_transcription", value: transcription, source: "default" },
  { key: "call_stt", value: stt, source: "default" },
  { key: "call_transcript_days", value: days, source: "owner" },
  { key: "stall_minutes", value: 30, source: "default" },
];

test("the four from the owner's settings, or none from a server without them", () => {
  assert.deepEqual(callsOf(set(true, true, "local", null)), { calls: true, transcription: true, stt: "local", days: null });
  assert.deepEqual(callsOf(set(false, false, "local", 30)), { calls: false, transcription: false, stt: "local", days: 30 });
  assert.equal(callsOf([{ key: "stall_minutes", value: 30, source: "default" }]), null, "an older server");
  assert.equal(callsOf(set(true, true, "local", null).slice(1)), null, "all four or nothing");
});

test("said in a few words", () => {
  assert.equal(callsSummary(callsOf(set(true, true, "local", null))), "On · Transcribed");
  assert.equal(callsSummary(callsOf(set(true, true, "local", 30))), "On · Transcribed · Kept 30 days");
  assert.equal(callsSummary(callsOf(set(true, true, "local", 365))), "On · Transcribed · Kept a year");
  assert.equal(callsSummary(callsOf(set(true, false, "local", 30))), "On · Not transcribed");
  assert.equal(callsSummary(callsOf(set(false, true, "local", 30))), "Off");
});

test("days kept: the usual few, and another that's set", () => {
  assert.equal(keepWords(null), "As long as the thread");
  assert.equal(keepWords(1), "1 day");
  assert.deepEqual(keepChoices(30), [null, 7, 30, 90, 365]);
  assert.deepEqual(keepChoices(14), [null, 7, 14, 30, 90, 365]);
});
