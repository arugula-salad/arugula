// When a page catches up with what its live stream missed (Arugula #2109):
// at once after a quiet minute, else later each time, and its objects'
// re-reads spread over a few seconds. Run with `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { gapOf, MOST_MS, plan, QUIET_MS, SPREAD_MS } from "../src/shared/chat/catch-up.ts";

test("the first catch-up, or one after a quiet minute, runs at once", () => {
  assert.deepEqual(plan(1_000, null), { at: 1_000, wait: 0 });
  assert.deepEqual(plan(100_000, { at: 100_000 - QUIET_MS, wait: 20_000 }), { at: 100_000, wait: 0 });
});

test("catch-ups close together wait twice as long each time, up to a most", () => {
  let last = plan(0, null);
  const waits = [];
  for (let now = 100; waits.length < 6; now = last.at + 100) {
    last = plan(now, last);
    waits.push(last.wait);
  }
  assert.deepEqual(waits, [5_000, 10_000, 20_000, MOST_MS, MOST_MS, MOST_MS]);
  // From when the last one ran, not from when this one was asked.
  assert.deepEqual(plan(4_000, { at: 1_000, wait: 0 }), { at: 6_000, wait: 5_000 });
  assert.deepEqual(plan(9_000, { at: 1_000, wait: 0 }), { at: 9_000, wait: 5_000 });
});

test("a page's objects are read again over a few seconds, never all at once nor slowly", () => {
  assert.equal(gapOf(1), 500);
  assert.equal(gapOf(6), 500);
  assert.equal(gapOf(20), SPREAD_MS / 20);
  assert.equal(gapOf(1_000), 50);
  assert.equal(gapOf(0), 500);
});
