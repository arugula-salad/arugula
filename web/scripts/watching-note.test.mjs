// A "you're watching" refusal in the status pill (Arugula #2400): short,
// and in its plain tone. Run with `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { watchingNote } from "../src/shell/watching-note.ts";

const FIX = "its owner turns it on with `arugulad sharing remote-input on` on the machine; Settings › Machines shows whether it's on";

test("remote input off: one short line that says where to look, not the command", () => {
  const said = watchingNote(`you're watching this session; you can't type or change it: remote input is off on this machine; ${FIX}`);
  assert.equal(said, "You're watching: remote typing is off on this machine. Settings › Machines says how to turn it on.");
  assert.ok(said.length < 110, said);
  // The API's refusal (crates/daemon's authz) words it a little differently.
  assert.equal(watchingNote(`you're watching this session; you can't change it: remote input is off on this machine; ${FIX}`), said);
});

test("a viewer's refusal is a plain note too", () => {
  assert.equal(watchingNote("you're watching this session; you can't type or change it"), "You're watching this session: you can't type or change it.");
});

test("any other message is left as it is", () => {
  assert.equal(watchingNote("couldn't share it"), null);
  assert.equal(watchingNote("remote input is off on this machine, so nothing starts here: " + FIX), null);
  assert.equal(watchingNote("you only watch calm delta now"), null);
});
