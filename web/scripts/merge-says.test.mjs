// What the Merge sheet says Merge will do (Arugula #1789). Run with `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { mergeSays } from "../src/shell/blocks/merge-says.ts";

test("a branch with a queue joins it; one without merges now, by the method picked; GitHub's not yet known says so", () => {
  assert.equal(mergeSays("main", true, true, "squash"), "Joins main's merge queue: it merges when its group passes, by the queue's own method.");
  assert.equal(mergeSays("main", false, true, "squash"), "Merges into main now (squash).");
  assert.equal(mergeSays("main", undefined, true, "merge"), "Checking whether main has a merge queue…");
  assert.equal(mergeSays("main", undefined, false, "rebase"), "Merges into main now (rebase).");
});
