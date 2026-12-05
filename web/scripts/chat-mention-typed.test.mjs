// Which mention lines a message may show (#1167): a machine the text names,
// in any case or as the machine is shown, and what the chip says; and the
// room's lead's, once it read, answered or didn't get it (Arugula #1751,
// #1877). Run with `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { leadRow, typesMachine } from "../src/shared/chat/mention-typed.ts";

test("a typed mention is found by handle, by display name and in any case", () => {
  assert.equal(typesMachine("hey @geek/keymaster look", "geek"), true);
  assert.equal(typesMachine("@GEEK look", "geek"), true);
  assert.equal(typesMachine("hey @aarons-mac-mini.local/ui-fixes", "Aarons-Mac-mini.local"), true);
  assert.equal(typesMachine("hey @Aarons-Mac-mini.local, look", "Aarons-Mac-mini.local"), true);
  assert.equal(typesMachine("@My-Mini hi", "My Mini"), true);
  assert.equal(typesMachine("ok @geek.", "geek"), true);
});

test("a message that doesn't name the machine doesn't type it", () => {
  assert.equal(typesMachine("no mention at all", "geek"), false);
  assert.equal(typesMachine("", "geek"), false);
  assert.equal(typesMachine("mail me at bob@geek.com", "geek"), false);
  assert.equal(typesMachine("@geeky thing", "geek"), false);
  assert.equal(typesMachine("@geek-two hi", "geek"), false);
  assert.equal(typesMachine("geek without the at", "geek"), false);
});

const LEAD = { machine: "m_dust", machine_name: "dust", session: "Design lift" };
const post = (text, more = {}) => ({ seq: 1, text, mentions: ["machine:m_dust"], ...more });
const row = (state, more = {}) => ({ machine: "m_dust", machine_name: "dust", session: "Design lift", state, ...more });

test("the room's lead shows only once it has read or answered a plain post", () => {
  for (const state of ["sending", "delivered", "working", "fell_back"]) assert.equal(leadRow(LEAD, post("Is the cut today?"), row(state)), "hidden", state);
  assert.equal(leadRow(LEAD, post("Is the cut today?"), row("read")), "shown");
  assert.equal(leadRow(LEAD, post("Is the cut today?"), row("answered", { reply: 4 })), "shown");
});

test("a delivery problem to the room's lead shows", () => {
  for (const state of ["waiting", "queued", "silenced", "no_such_session", "offline", "mentions_off", "chain", "stopped", "dropped", "not_granted"]) assert.equal(leadRow(LEAD, post("Is the cut today?"), row(state)), "shown", state);
});

test("a post that names the lead shows it as any mention, on its way too", () => {
  assert.equal(leadRow(LEAD, post("@dust/design-lift rebase, please."), row("delivered")), "named");
  assert.equal(leadRow(LEAD, post("@cos hold the merge.", { tags: [{ kind: "cos", text: "cos" }] }), row("working")), "named");
});

test("the lead's own post to another session on its machine stays hidden, read or not (#1678)", () => {
  const own = post("Yes: PR up.", { agent: { machine: "m_dust", session: "1412" } });
  assert.equal(leadRow(LEAD, own, row("read", { session: "starter" })), "hidden");
  assert.equal(leadRow(LEAD, own, row("working", { session: "starter" })), "hidden");
});

test("another machine, or a room with no lead, isn't the lead's", () => {
  assert.equal(leadRow(LEAD, post("hi"), { machine: "m_geek", machine_name: "geek", state: "delivered" }), "other");
  assert.equal(leadRow(undefined, post("hi"), row("delivered")), "other");
});
