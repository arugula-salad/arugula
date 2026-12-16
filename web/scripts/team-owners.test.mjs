// Owner changes (DK7): the page's `changesOwners` and `ownerChallenge` run
// Rust's example file (contract/examples/logic/team/owners.json, written by
// crates/e2e/tests/logic/team.rs) case by case and give the same output:
// which versions change who the owners are, and what an owner's passkey
// signs for one. And the bodies a link's one-time key still signs here
// (team/bodies.json): a redeemed version, its redeem line, an ask. Run
// with `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { askBody, changesOwners, ownerChallenge, redeemBody, rosterBody } from "../src/shell/e2e/team.ts";

const f = JSON.parse(readFileSync(new URL("../../contract/examples/logic/team/owners.json", import.meta.url), "utf8"));
const b64u = (b) => Buffer.from(b).toString("base64url");

test("which versions change the owners, and their challenge, are Rust's", async () => {
  assert.ok(f.cases.length > 0);
  for (const c of f.cases) {
    const prev = f.objects[c.input.prev];
    const r = f.objects[c.input.roster];
    const got = { changes_owners: changesOwners(r, prev), challenge: b64u(await ownerChallenge(r)) };
    assert.deepEqual(got, c.output, c.about);
  }
});

test("what an invite link's one-time key signs is Rust's bytes", () => {
  const b = JSON.parse(readFileSync(new URL("../../contract/examples/logic/team/bodies.json", import.meta.url), "utf8"));
  const body = {
    roster: (i) => rosterBody(b.objects[i.roster]),
    redeem: (i) => redeemBody(b.objects[i.invite], i.version, i.member),
    ask: (i) => askBody(b.objects[i.invite], i.account, i.root),
  };
  const cases = b.cases.filter((c) => body[c.input.of]);
  assert.equal(cases.length, 4);
  for (const c of cases) assert.equal(body[c.input.of](c.input), c.output.body, c.about);
});
