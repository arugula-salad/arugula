// The phone Home's card (Arugula #2113, H1): what needs you by kind, a chip
// a kind with its count (none at zero), and the boards with a row blocked.
// Run with `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { blockedBoards, needCounts, needKindOf, needWords } from "../src/shared/needs-kinds.ts";

test("each Inbox kind counts under its chip; anything else that asks is an ask", () => {
  assert.equal(needKindOf("agent_ask"), "asks");
  assert.equal(needKindOf("board_ask"), "asks");
  assert.equal(needKindOf("permission"), "asks");
  assert.equal(needKindOf("approval"), "approvals");
  assert.equal(needKindOf("deploy_approval"), "approvals");
  assert.equal(needKindOf("review_request"), "reviews");
  assert.equal(needKindOf("todo"), "todos");
});

test("the chips go asks, approvals, reviews, to-dos, and a kind with none has no chip", () => {
  const items = ["todo", "review_request", "agent_ask", "permission", "deploy_approval", "todo"].map((kind) => ({ kind }));
  assert.deepEqual(needCounts(items), [
    { kind: "asks", n: 2 },
    { kind: "approvals", n: 1 },
    { kind: "reviews", n: 1 },
    { kind: "todos", n: 2 },
  ]);
  assert.deepEqual(needCounts([{ kind: "review_request" }]), [{ kind: "reviews", n: 1 }]);
  assert.deepEqual(needCounts([]), []);
});

test("a chip says one or many", () => {
  assert.equal(needWords("asks", 1), "1 ask");
  assert.equal(needWords("todos", 3), "3 to-dos");
  assert.equal(needWords("approvals", 2), "2 approvals");
});

test("a board is blocked while a row not done has a blocked_by mark", () => {
  const row = (lane, marks) => ({ lane, marks });
  const view = (id, rows, closed_at) => ({ board: { id, closed_at }, zones: [{ rows }] });
  const views = [
    view("a", [row("doing", [{ kind: "blocked_by", number: 7 }])]),
    view("b", [row("done", [{ kind: "blocked_by", number: 7 }])]),
    view("c", [row("next", [{ kind: "stalled", since: 1 }]), row("next", undefined)]),
    view("d", [row("next", [{ kind: "blocked_by" }])], 5),
    view("e", [row("review", [{ kind: "cancelled" }, { kind: "blocked_by" }]), row("next", [{ kind: "blocked_by" }])]),
  ];
  assert.equal(blockedBoards(views), 2);
  assert.equal(blockedBoards([]), 0);
});
