// The MCP sign-in strip's rows (Arugula #2414): with ~20 servers it's one
// line, hidden ones are left off, and one the agent needs (or one signing
// in) shows anyway. Run with `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { stripLine, stripRows } from "../src/shell/blocks/mcp-auth-rows.ts";

const many = Array.from({ length: 19 }, (_, i) => ({ name: `server-${i}`, phase: "needs" }));

test("19 servers fold under one line", () => {
  const rows = stripRows(many);
  assert.equal(rows.needed.length, 0);
  assert.equal(rows.rest.length, 19);
  assert.equal(stripLine(rows.rest.length), "19 servers need sign-in");
  assert.equal(stripLine(1), "1 server needs sign-in");
});

test("hidden servers are left off; one the agent needs shows anyway", () => {
  const hidden = many.map((s) => ({ ...s, hidden: true }));
  assert.deepEqual(stripRows(hidden), { needed: [], rest: [], hidden: 19 });
  hidden[3] = { ...hidden[3], needed: true };
  const rows = stripRows(hidden);
  assert.deepEqual(rows.needed.map((s) => s.name), ["server-3"]);
  assert.equal(rows.rest.length, 0);
  assert.equal(rows.hidden, 18);
});

test("a server signing in stays out of the fold", () => {
  const rows = stripRows([{ name: "vanta", phase: "open" }, ...many]);
  assert.deepEqual(rows.needed.map((s) => s.name), ["vanta"]);
  assert.equal(rows.rest.length, 19);
});
