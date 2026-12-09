// A PR's Files by directory (Arugula #1789). Run with `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { byDir, isViewed } from "../src/shell/blocks/pr-files.ts";

const f = (path, add = 1, del = 0) => ({ path, status: "modified", add, del, hunks: [] });

test("files group by their directory, in path order, with what each directory adds and removes", () => {
  const g = byDir([f("web/src/b.ts", 2, 1), f("README.md"), f("web/src/a.ts", 3), f("crates/x/lib.rs", 0, 4)]);
  assert.deepEqual(g.map((x) => x.dir), ["", "crates/x", "web/src"]);
  assert.deepEqual(g[2].files.map((x) => x.path), ["web/src/a.ts", "web/src/b.ts"]);
  assert.deepEqual([g[2].add, g[2].del, g[1].del], [5, 1, 4]);
  assert.deepEqual(byDir([]), []);
});

test("a file is viewed at the blob it was marked at; a push that changes it isn't; one with no blob never is", () => {
  const viewed = [{ path: "a.ts", sha: "b1" }];
  assert.equal(isViewed({ path: "a.ts", sha: "b1" }, viewed), true);
  assert.equal(isViewed({ path: "a.ts", sha: "b2" }, viewed), false);
  assert.equal(isViewed({ path: "b.ts", sha: "b1" }, viewed), false);
  assert.equal(isViewed({ path: "a.ts" }, viewed), false);
});
