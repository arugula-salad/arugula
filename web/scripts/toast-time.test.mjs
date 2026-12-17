// How long a toast stays (Arugula #2370). Run with `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { toastMs } from "../src/shell/toast-time.ts";

test("a short toast stays 4 s, a long one longer, never past 12 s", () => {
  assert.equal(toastMs("#84: approved by alecraso"), 4_000);
  assert.equal(toastMs("x".repeat(60)), 4_000);
  assert.equal(toastMs("x".repeat(120)), 7_000);
  assert.equal(toastMs("x".repeat(1000)), 12_000);
});
