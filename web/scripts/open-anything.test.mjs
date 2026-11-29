// Open anything's words (Arugula #1602): what `#`, `@` and an address
// narrow to, how a thing matches, and each kind's rows. Run with
// `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { isAddress, offers, parse, rowsOf, score } from "../src/shared/open-anything/match.ts";

const f = (key, label, more = {}) => ({ key, kind: "chat", label, take: key, ...more });

test("# narrows to chat, @ to people and DMs, an address to a web page", () => {
  assert.deepEqual(parse("#jhgaylor"), { words: "jhgaylor", only: "chat" });
  assert.deepEqual(parse(" @sam "), { words: "sam", only: "people" });
  assert.deepEqual(parse("example.com/x"), { words: "example.com/x", only: "web" });
  assert.deepEqual(parse("release plan"), { words: "release plan", only: null });
  for (const a of ["https://a.b", "localhost:3000", ":8080/path", "docs.arugula.dev"]) assert.ok(isAddress(a), a);
  for (const a of ["release", "fix the.thing now", "#2868"]) assert.ok(!isAddress(a), a);
  assert.ok(offers("chat", parse("@x")) && !offers("doc", parse("@x")));
  assert.ok(offers("web", parse("a.io")) && !offers("chat", parse("a.io")));
});

test("a title's start beats a word's start beats inside a word beats the meta; every word must match", () => {
  assert.equal(score({ label: "Release plan" }, "rel"), 0);
  assert.equal(score({ label: "The release plan" }, "rel"), 1);
  assert.equal(score({ label: "Prerelease" }, "rel"), 2);
  assert.equal(score({ label: "Plan", meta: "release" }, "rel"), 3);
  assert.equal(score({ label: "#agents" }, "age"), 0);
  assert.equal(score({ label: "Release plan" }, "rel nope"), null);
});

test("empty: the new lines, then 3 newest, no people; typed: matches best first, a search's after, once each", () => {
  const known = [f("a", "#alpha"), f("b", "#beta"), f("p", "@Pat", { person: true }), f("c", "#gamma"), f("d", "#delta")];
  const fresh = [f("new", "New thing")];
  assert.deepEqual(rowsOf(parse(""), fresh, known).map((x) => x.key), ["new", "a", "b", "c"]);
  assert.deepEqual(rowsOf(parse("a"), [], known).map((x) => x.key), ["a", "b", "p", "c", "d"]);
  assert.deepEqual(rowsOf(parse("@pa"), [], known).map((x) => x.key), ["p"]);
  // A search's answer that matched on its body still shows, after the titles; one known already shows once.
  const found = [f("a", "#alpha"), f("z", "#zeta")];
  assert.deepEqual(rowsOf(parse("alp"), [], known, found).map((x) => x.key), ["a", "z"]);
});
