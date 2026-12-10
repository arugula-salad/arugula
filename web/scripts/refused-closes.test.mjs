// A refused close of a pane for its gone shell (Arugula #2111): not sent
// again on the re-read, only once the record moves and its wait is over.
// Run with `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { MAX_RETRY_MS, RETRY_MS, RefusedCloses } from "../src/shared/refused-closes.ts";

test("a refused close isn't sent again at the same rev, however long", () => {
  const r = new RefusedCloses();
  assert.equal(r.may("pan_1", 4, 0), true);
  r.refused("pan_1", 4, "not yours", 0);
  assert.equal(r.has("pan_1"), true);
  assert.equal(r.may("pan_1", 4, 1), false);
  assert.equal(r.may("pan_1", 4, 10 * MAX_RETRY_MS), false);
  assert.equal(r.may("pan_2", 4, 1), true);
});

test("the record moved: sent again once the wait is over, which doubles up to its cap", () => {
  const r = new RefusedCloses();
  r.refused("pan_1", 4, "no", 0);
  assert.equal(r.may("pan_1", 5, RETRY_MS - 1), false);
  assert.equal(r.may("pan_1", 5, RETRY_MS), true);
  r.refused("pan_1", 5, "no", RETRY_MS);
  assert.equal(r.may("pan_1", 6, RETRY_MS + 2 * RETRY_MS - 1), false);
  assert.equal(r.may("pan_1", 6, RETRY_MS + 2 * RETRY_MS), true);
  for (let i = 0; i < 20; i++) r.refused("pan_1", 6, "no", 0);
  assert.equal(r.may("pan_1", 7, MAX_RETRY_MS), true);
});

test("why is said once per pane, and its shell back forgets it", () => {
  const r = new RefusedCloses();
  assert.equal(r.toSay("pan_1"), null);
  r.refused("pan_1", 4, "not yours", 0);
  assert.equal(r.toSay("pan_1"), "not yours");
  assert.equal(r.toSay("pan_1"), null);
  r.refused("pan_1", 5, "still not", RETRY_MS);
  assert.equal(r.toSay("pan_1"), null);
  r.forget("pan_1");
  assert.equal(r.has("pan_1"), false);
  assert.equal(r.may("pan_1", 5, 0), true);
});
