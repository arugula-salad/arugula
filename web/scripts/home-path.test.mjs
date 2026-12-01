// Your work's folders as `~/…` (Arugula #1396): the home is guessed from the
// conversations' paths, wherever it lives. Run with `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { homeOf, tilde } from "../src/shell/ui/home-path.ts";

test("a home under /home, /Users or /root", () => {
  assert.equal(homeOf(["/home/me/dev/x"]), "/home/me");
  assert.equal(homeOf(["/Users/me/src/shop"]), "/Users/me");
  assert.equal(homeOf(["/root/x"]), "/root");
  assert.equal(homeOf(["/home/me"]), "/home/me");
});

test("a home anywhere else: /var/home, or under another folder", () => {
  assert.equal(homeOf(["/var/home/me/dev/x"]), "/var/home/me");
  assert.equal(homeOf(["/tmp/demo/machines/laptop/home/ruth/src/shop"]), "/tmp/demo/machines/laptop/home/ruth");
  // The first home/<name>, not a folder called home inside it.
  assert.equal(homeOf(["/home/me/projects/home/site"]), "/home/me");
});

test("no home: the first folder that has one, else none", () => {
  assert.equal(homeOf(["/srv/app", "/home/me/x"]), "/home/me");
  assert.equal(homeOf(["/srv/app", "/opt/homebrew/x"]), null);
  assert.equal(homeOf([]), null);
});

test("tilde shortens only what's inside the home", () => {
  assert.equal(tilde("/var/home/me/dev/x", "/var/home/me"), "~/dev/x");
  assert.equal(tilde("/var/home/me", "/var/home/me"), "~");
  assert.equal(tilde("/var/home/meg/x", "/var/home/me"), "/var/home/meg/x");
  assert.equal(tilde("/srv/app", null), "/srv/app");
});
