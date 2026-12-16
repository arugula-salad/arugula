// The standing project grant (M211): the page's copy of
// `arugula_e2e::project_grant` writes the same bytes as Rust's
// (run-grant.fixture.json, which `the_pages_fixture_is_these_bytes` in
// crates/e2e/src/project_grant.rs pins): v1 grants and device revokes as
// the platform still holds them, for history, and DK6's v2 grant and v3
// revoke with the challenge a passkey signs. Run with
// `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { delegationId } from "../src/shell/e2e/hosted.ts";
import { grantBody, grantRevokeBody, newGrant, newGrantRevoke, passkeyChallenge } from "../src/shell/e2e/run-grant.ts";

const f = JSON.parse(readFileSync(new URL("./run-grant.fixture.json", import.meta.url), "utf8"));
const b64u = (b) => Buffer.from(b).toString("base64url");

test("the v1 bodies are Rust's, as history shows them", async () => {
  assert.equal(grantBody(f.grant), f.body);
  assert.equal(grantRevokeBody(f.revoke), f.revoke_body);
  assert.equal(f.grant.delegation, await delegationId(f.delegation));
});

test("a v2 grant and a v3 revoke made here are Rust's bytes, and their passkey challenges", async () => {
  assert.equal(grantBody(f.grant_v2), f.grant_v2_body);
  assert.equal(grantRevokeBody(f.revoke_v3), f.revoke_v3_body);
  const g = await newGrant(f.delegation, "acct1", f.grant_v2.expires, f.grant_v2.id, f.grant_v2.made);
  assert.deepEqual(g, f.grant_v2);
  assert.equal(grantBody(g), f.grant_v2_body);
  assert.equal(b64u(await passkeyChallenge(grantBody(g))), f.grant_v2_challenge);
  const r = newGrantRevoke(f.revoke_v3.project, f.revoke_v3.delegation, "stop", "acct1", f.revoke_v3.at);
  assert.deepEqual(r, f.revoke_v3);
  assert.equal(b64u(await passkeyChallenge(grantRevokeBody(r))), f.revoke_v3_challenge);
  // Any change is another challenge.
  assert.notEqual(b64u(await passkeyChallenge(grantBody({ ...g, caps: ["runs.start"] }))), f.grant_v2_challenge);
  assert.notEqual(b64u(await passkeyChallenge(grantRevokeBody({ ...r, running: "finish" }))), f.revoke_v3_challenge);
});
