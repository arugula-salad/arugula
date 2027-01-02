// The zoom ladder (One layout, P7, Arugula #2468): `[` `]` step to the
// sibling before or after the open one in the list's order, none past
// either end, and `n` opens the next one that wants you, round to the
// first, never the open one. Run with `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { listRows, nextNeed, nextNeedOf, step, stepOf } from "../src/shared/kit/ladder.ts";

const row = (key, need = false) => ({ key, title: key, href: `/${key}`, need });
// As the list draws them: the ones that want you first.
const ROWS = [row("a", true), row("b", true), row("c"), row("d")];

test("`[` `]` step along the list from the open one, and stop at its ends", () => {
  assert.equal(stepOf(ROWS, "c", 1)?.key, "d");
  assert.equal(stepOf(ROWS, "c", -1)?.key, "b");
  assert.equal(stepOf(ROWS, "d", 1), undefined);
  assert.equal(stepOf(ROWS, "a", -1), undefined);
});

test("with the open one not in the list, `]` is its first and `[` its last", () => {
  assert.equal(stepOf(ROWS, "zz", 1)?.key, "a");
  assert.equal(stepOf(ROWS, undefined, -1)?.key, "d");
  assert.equal(stepOf([], "a", 1), undefined);
});

test("`n` is the next that wants you after the open one, round to the first, never the open one", () => {
  assert.equal(nextNeedOf(ROWS, "a")?.key, "b");
  assert.equal(nextNeedOf(ROWS, "b")?.key, "a");
  assert.equal(nextNeedOf(ROWS, "c")?.key, "a");
  assert.equal(nextNeedOf(ROWS, undefined)?.key, "a");
  assert.equal(nextNeedOf([row("a", true), row("c")], "a"), undefined, "the open one is the only one");
  assert.equal(nextNeedOf([row("c"), row("d")], "c"), undefined);
});

test("the keys open the row through the list drawn now, and do nothing once it's gone", () => {
  const opened = [];
  const off = listRows({ rows: ROWS, current: "c", open: (r) => opened.push(r.key) });
  assert.equal(step(1), true);
  assert.equal(step(-1), true);
  assert.equal(nextNeed(), true);
  assert.deepEqual(opened, ["d", "b", "a"]);
  off();
  assert.equal(step(1), false);
  assert.equal(nextNeed(), false);
});

test("a list drawn over another is the one the keys walk; the older's going leaves it", () => {
  const opened = [];
  const off1 = listRows({ rows: ROWS, current: "a", open: (r) => opened.push(`1${r.key}`) });
  const off2 = listRows({ rows: ROWS, current: "a", open: (r) => opened.push(`2${r.key}`) });
  off1();
  step(1);
  off2();
  assert.deepEqual(opened, ["2b"]);
});
