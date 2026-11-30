// Tags in the agents' rooms (Arugula #1522): the `@` list, the tags a post
// sends by id, and a tag drawn by its board's name now.
// Run with `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { composerLine, cosName, cosTag, roleAt, tagAt, tagOptions, tagsIn } from "../src/shared/chat/tags.ts";

const boards = [
  { id: "brd_1", title: "Design lift", lead: true },
  { id: "brd_2", title: "A2P", lead: true },
  { id: "brd_3", title: "A2P follow-ups", lead: false },
];
const title = (id) => boards.find((b) => b.id === id)?.title;

test("the @ list: channel, here, cos, then each board's lead; any word of a board's name matches", () => {
  assert.deepEqual(tagOptions("agents", boards, "").map((o) => o.tag.text), ["channel", "here", "cos", "Design lift", "A2P", "A2P follow-ups"]);
  assert.deepEqual(tagOptions("agents", boards, "li").map((o) => o.tag.text), ["Design lift"]);
  assert.equal(tagOptions("agents", boards, "").find((o) => o.tag.text === "A2P follow-ups").note, "no lead yet");
  assert.equal(tagOptions("board", boards, "here")[0].note, "its active workers");
});

test("a post's tags are by id, the longest name first, at word edges, once each", () => {
  const all = tagOptions("agents", boards, "");
  assert.deepEqual(tagsIn("@A2P follow-ups and @Design lift, then @a2p again; me@here no", all), [
    { kind: "board", board: "brd_3", text: "A2P follow-ups" },
    { kind: "board", board: "brd_1", text: "Design lift" },
    { kind: "board", board: "brd_2", text: "A2P" },
  ]);
  assert.deepEqual(tagsIn("@here @cos", all).map((t) => t.kind), ["here", "cos"]);
  assert.deepEqual(tagsIn("@heresy", all), []);
});

test("a tag is drawn by its board's name now: a rename keeps it", () => {
  const tags = [{ kind: "board", board: "brd_1", text: "Old name" }];
  assert.deepEqual(tagAt("@Old name, merge", tags, title), { len: 9, kind: "board", name: "Design lift" });
  assert.equal(tagAt("@Old names", tags, title), null);
});

test("the composer's line", () => {
  assert.equal(composerLine("agents", false), "Every lead gets this, no tag needed");
  assert.equal(composerLine("board", false), "Its lead gets this · @here adds active workers");
  assert.equal(composerLine("agents", true), "Replies reach whoever the post reached");
});

test("any other room's @ list is @cos (Arugula #1653) and its projects' boards (Arugula #1582)", () => {
  assert.deepEqual(tagOptions("room", boards, "").map((o) => o.tag.text), ["cos", "Design lift", "A2P", "A2P follow-ups"]);
  assert.deepEqual(tagOptions("room", boards, "co").map((o) => o.tag.text), ["cos"]);
  assert.deepEqual(tagOptions("room", boards, "des").map((o) => o.tag.text), ["Design lift"]);
  assert.deepEqual(tagOptions("room", boards, "here"), []);
  assert.deepEqual(tagsIn("@Design lift can you look?", tagOptions("room", boards, "")), [{ kind: "board", board: "brd_1", text: "Design lift" }]);
});

test("another person's chief of staff is tagged by their account and drawn by their name (Arugula #1653)", () => {
  const jake = cosTag("jake", "acc_j");
  assert.deepEqual(jake, { kind: "cos", text: "jake/cos", account: "acc_j" });
  assert.equal(cosName("Jake Moss"), "Jake's chief of staff");
  const all = [...tagOptions("room", boards, ""), { tag: jake, note: "" }];
  assert.deepEqual(tagsIn("@jake/cos and @cos, look", all), [jake, { kind: "cos", text: "cos" }]);
  const named = (a) => (a === "acc_j" ? "Jake Moss" : undefined);
  assert.deepEqual(tagAt("@jake/cos please", [jake], title, named), { len: 9, kind: "cos", name: "Jake's chief of staff" });
  assert.deepEqual(tagAt("@cos please", [{ kind: "cos", text: "cos" }], title, named), { len: 4, kind: "cos", name: "cos" });
  assert.equal(tagAt("@cos/x", [{ kind: "cos", text: "cos" }], title, named), null);
});

test("an old @machine/session is drawn as the role it names, never the machine's path (Arugula #1653)", () => {
  const find = {
    machine: (w) => (w === "dust" ? { machine: "m_dust", owner_name: "Aaron Biller" } : undefined),
    person: (w) => (w === "jake" ? "Jake" : undefined),
    lead: (m, s) => (m === "m_dust" && s === "design-lift" ? "Design lift" : undefined),
  };
  assert.deepEqual(roleAt("@dust/cos thanks", find), { len: 9, kind: "cos", name: "Aaron's chief of staff" });
  assert.deepEqual(roleAt("@dust/chief-of-staff-prj-3e5d80aa.", find), { len: 33, kind: "cos", name: "Aaron's chief of staff" });
  assert.deepEqual(roleAt("@dust/design-lift go", find), { len: 17, kind: "lead", name: "Design lift lead" });
  assert.equal(roleAt("@dust/billing", find), null, "any other session stays the machine's chip");
  assert.deepEqual(roleAt("@jake/cos", find), { len: 9, kind: "cos", name: "Jake's chief of staff" });
  assert.equal(roleAt("@jake/docs", find), null);
  assert.equal(roleAt("@nobody/cos", find), null);
  // dust is a person's word too: theirs wins, as control reads it.
  const clash = { ...find, person: (w) => (w === "dust" ? "Dusty Rhodes" : undefined) };
  assert.deepEqual(roleAt("@dust/cos", clash), { len: 9, kind: "cos", name: "Dusty's chief of staff" });
  assert.deepEqual(roleAt("@dust/chief-of-staff-prj-1", clash).name, "Aaron's chief of staff");
});
