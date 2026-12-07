// A thread's call (Arugula #1921): a person's joins are one person, and a
// disconnect says why. Run with `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { endedWords, peopleOf, whoseJoin } from "../src/shared/chat/call-people.ts";

const join = (identity, name, more = {}) => ({ identity, account: whoseJoin(identity).id, agent: whoseJoin(identity).agent, name, me: false, muted: false, speaking: false, ...more });

test("a join is whose its metadata says, else its identity's", () => {
  assert.deepEqual(whoseJoin("acct:acct_a:1f2e", JSON.stringify({ kind: "acct", id: "acct_a", zone: "tm_1" })), { id: "acct_a", agent: false });
  assert.deepEqual(whoseJoin("chr:chr_9:1f2e", JSON.stringify({ kind: "chr", id: "chr_9", owner: "acct_a" })), { id: "chr_9", agent: true });
  assert.deepEqual(whoseJoin("acct:acct_a:1f2e"), { id: "acct_a", agent: false });
  assert.deepEqual(whoseJoin("chr:chr_9:1f2e", "not json"), { id: "chr_9", agent: true });
  assert.deepEqual(whoseJoin("x:1f2e", JSON.stringify({ account: "acct_z" })), { id: "acct_z", agent: false });
  assert.deepEqual(whoseJoin("x:1f2e", "", { account: "acct_y" }), { id: "acct_y", agent: false });
  assert.deepEqual(whoseJoin("acct_a:1f2e"), { id: "acct_a", agent: false });
  assert.deepEqual(whoseJoin("acct_a"), { id: "acct_a", agent: false });
});

test("one person on two tabs is one person with two joins: muted only if both are, talking if either is", () => {
  const people = peopleOf([
    join("acct:acct_b:1", "Jake"),
    join("acct:acct_a:1", "Sam", { me: true, muted: true }),
    join("acct:acct_a:2", "Sam", { speaking: true }),
    join("chr:chr_c:1", "Ava", { muted: true }),
  ]);
  assert.deepEqual(
    people.map((p) => [p.account, p.me, p.joins, p.muted, p.speaking]),
    [
      ["acct_a", true, 2, false, true],
      ["chr_c", false, 1, true, false],
      ["acct_b", false, 1, false, false],
    ],
  );
});

test("a disconnect says why; leaving yourself says nothing", () => {
  assert.equal(endedWords("CLIENT_INITIATED"), null);
  assert.match(endedWords("DUPLICATE_IDENTITY"), /another tab or device/);
  assert.equal(endedWords("PARTICIPANT_REMOVED"), "You were removed from the call.");
  assert.match(endedWords(undefined), /disconnected/);
});
