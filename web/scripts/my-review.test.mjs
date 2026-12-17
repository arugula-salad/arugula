// The review you just sent, on the PR block before a read has it (Arugula
// #2369). Run with `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { confirmed, HOLD_MS, sentReview, withMyReview } from "../src/shell/blocks/my-review.ts";

const review = (author, state) => ({ id: `r-${author}-${state}`, author, state, commit: "abc", stale: false, at: 1, body: null, url: null });

const block = (reviews = [], over = {}) => ({
  me: "Aaron",
  number: 84,
  pr: { item: { head: { sha: "abc" }, requested: [{ user: "aaron" }] }, reviews, checks: [], events: [] },
  wants: [{ kind: "review", why: "Your review is asked for" }, { kind: "failed", why: "checks failed" }],
  ...over,
});

test("approving draws your approval at once, and it isn't asked of you any more", () => {
  const before = block([review("sam", "commented")]);
  const m = sentReview(before, "approve", 5);
  assert.deepEqual(m, { state: "approved", had: 0, at: 5 });
  // The read right after the send doesn't have it yet (the mirror lags).
  const shown = withMyReview(before, m, 6);
  const yours = shown.pr.reviews.at(-1);
  assert.equal(yours.author, "Aaron");
  assert.equal(yours.state, "approved");
  assert.equal(shown.pr.reviews.length, 2);
  assert.deepEqual(shown.wants.map((w) => w.kind), ["failed"]);
  // The read's own state is untouched.
  assert.equal(before.pr.reviews.length, 1);
  assert.equal(before.wants.length, 2);
});

test("a read with a newer review of yours confirms it, and the read is drawn as it is", () => {
  const m = sentReview(block([review("aaron", "commented")]), "request_changes");
  assert.equal(m.state, "changes_requested");
  assert.equal(m.had, 1);
  const stale = block([review("aaron", "commented")]);
  assert.equal(confirmed(stale, m), false);
  const read = block([review("aaron", "commented"), review("aaron", "changes_requested")], { wants: [] });
  assert.equal(confirmed(read, m), true);
  assert.equal(withMyReview(read, m), read);
});

test("nothing to hold when the block doesn't know who you are, or has no PR", () => {
  assert.equal(sentReview(block([], { me: null }), "approve"), null);
  assert.equal(sentReview(block([], { pr: null }), "approve"), null);
  assert.equal(sentReview(null, "approve"), null);
  const s = block();
  assert.equal(withMyReview(s, null), s);
});

test("unconfirmed, it's let go after HOLD_MS: the block shows what the forge says", () => {
  const s = block();
  const m = sentReview(s, "approve", 1_000);
  assert.equal(withMyReview(s, m, 1_000 + HOLD_MS - 1).pr.reviews.length, 1);
  assert.equal(withMyReview(s, m, 1_000 + HOLD_MS), s);
});
