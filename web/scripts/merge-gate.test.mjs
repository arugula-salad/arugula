// Why a PR won't merge yet, and whether your approval counts, in the PR
// block's strip (Arugula #1789). Run with `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { gateWords, needsWords, yoursWords } from "../src/shell/blocks/merge-gate.ts";

const gate = (over = {}) => ({ decision: "review_required", state: "blocked", needed: 2, approvals: 0, yours: "counts", ...over });

test("what the reviews need, and whether yours counts", () => {
  assert.equal(gateWords(gate(), "main"), "Needs 2 approvals; yours counts");
  assert.equal(gateWords(gate({ approvals: 1 }), "main"), "Needs 1 more approval; yours counts");
  assert.equal(gateWords(gate({ code_owners: true, owners: ["arugula-salad/core"], yours: "not_owner" }), "main"), "Needs 2 approvals, one from @arugula-salad/core; yours counts toward the number, not as a code owner's");
  assert.equal(gateWords(gate({ needed: undefined, yours: "author" }), "main"), "Needs an approving review; you opened it, so yours doesn't count");
  assert.equal(gateWords(gate({ needed: undefined, code_owners: true, owners: ["sam"], yours: "unknown" }), "main"), "Needs an approval from @sam");
  assert.equal(gateWords(gate({ yours: "cant_write" }), "main"), "Needs 2 approvals; yours doesn't count: you can't write to the repository");
  // More approvals than the rule asks, but a code owner's still missing: one more.
  assert.equal(needsWords(gate({ needed: 1, approvals: 2, code_owners: true, owners: ["o/t"] })), "Needs 1 more approval, one from @o/t");
});

test("changes requested, behind, or blocked by another rule; nothing when it's clear", () => {
  assert.equal(gateWords(gate({ decision: "changes_requested" }), "main"), "Changes were requested: it merges once they're approved");
  assert.equal(gateWords(gate({ decision: "approved", state: "behind" }), "main"), "Behind main: update its branch to merge");
  assert.equal(gateWords(gate({ decision: null, state: "blocked" }), "main"), "GitHub's rules still block it (required checks, or another rule than reviews)");
  assert.equal(gateWords(gate({ decision: "approved", state: "clean" }), "main"), null);
  assert.equal(yoursWords("given"), "you approved it");
  assert.equal(yoursWords("unknown"), null);
});
