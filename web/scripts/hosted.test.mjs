// Hosted machines (M178): the page's copy of `arugula_e2e::hosted` reads
// the same bytes as Rust's (hosted.fixture.json, which
// `the_pages_fixture_is_these_bytes` in crates/e2e/src/hosted.rs pins).
// Run with `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { delegationId } from "../src/shell/e2e/hosted.ts";
import { directUrls, renamesOnControl } from "../src/shared/hosted.ts";

const f = JSON.parse(readFileSync(new URL("./hosted.fixture.json", import.meta.url), "utf8"));

test("a delegation's id is Rust's", async () => {
  assert.equal(await delegationId(f.delegation), f.id);
});

test("a hosted machine has no direct URLs to try; a joined one keeps its own", () => {
  const hosted = { urls: ["http://10.0.0.5:7681"], hosted: { project: "prj_1", workspace: "hw_1", role: "owner" } };
  assert.deepEqual(directUrls(hosted), []);
  assert.deepEqual(directUrls({ urls: ["http://geek:7681"] }), ["http://geek:7681"]);
  assert.deepEqual(directUrls({ urls: ["http://geek:7681"], hosted: undefined }), ["http://geek:7681"]);
});

test("control renames a joined machine, never a hosted one (Arugula #2204)", () => {
  const daemons = [
    { id: "geek0000", urls: [] },
    { id: "box00000", urls: [], hosted: { project: "prj_1", workspace: "hw_1", role: "owner" } },
  ];
  assert.equal(renamesOnControl(daemons, "geek0000"), true);
  assert.equal(renamesOnControl(daemons, "box00000"), false);
  assert.equal(renamesOnControl(daemons, "other000"), true);
});
