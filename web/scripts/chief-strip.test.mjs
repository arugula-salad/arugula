// The chief of staff's strip (One layout, Arugula #2466), its pure parts:
// the line it shows and the badge it counts. Run with
// `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { chiefAsks, chiefLine, fromChief } from "../src/shared/chief-strip.ts";

const P = "prj_aaaa0002";
const agent = { machine: "m_dust", machine_name: "dust", session: `Chief of staff · ${P}` };
const msg = (seq, text, by = agent, deleted = null) => ({ seq, at: seq, author: "acct_a", name: "Sam", text, quote: null, pane: null, mentions: [], edited: null, deleted, imported: null, agent: by, reactions: [] });

test("its line is its newest post's first line of prose, never yours, a deleted one or a fence", () => {
  assert.equal(chiefLine(undefined), null);
  assert.equal(chiefLine([]), null);
  assert.equal(chiefLine([msg(1, "What are you working on?", null)]), null);
  assert.deepEqual(chiefLine([msg(1, "Older."), msg(2, "Yours.", null)]), { seq: 1, text: "Older." });
  assert.deepEqual(chiefLine([msg(1, "Kept."), msg(2, "Gone.", agent, 5)]), { seq: 1, text: "Kept." });
  assert.deepEqual(chiefLine([msg(3, "\n\n## **Two** boards need you\nMore.")]), { seq: 3, text: "Two boards need you" });
  assert.deepEqual(chiefLine([msg(4, "```chart\n{}\n```\n- Started [#12](/p/x/issues/12) on `geek`")]), { seq: 4, text: "Started #12 on geek" });
  // Words with underscores keep them.
  assert.deepEqual(chiefLine([msg(5, "Said first_run_ready.")]), { seq: 5, text: "Said first_run_ready." });
  // Only a fence: nothing to say, so the one before.
  assert.deepEqual(chiefLine([msg(1, "Before."), msg(2, "```svg\n<svg/>\n```")]), { seq: 1, text: "Before." });
});

const item = (over = {}) => ({ id: "prp_x", kind: "approval", group: "decide", counts: true, title: "Start a worker?", from: { name: "Chief of staff · Arugula" }, subject: { type: "proposal", id: "prp_x", project: P }, since: 1, ...over });

test("its asks are the project's items from its chief of staff, by session name or as people read it", () => {
  assert.equal(fromChief(item(), P), true);
  assert.equal(fromChief(item({ from: { agent: `Chief of staff · ${P}` }, subject: { type: "proposal", id: "prp_x" } }), P), true);
  assert.equal(fromChief(item({ subject: { type: "proposal", id: "prp_x", project: "prj_other" } }), P), false);
  assert.equal(fromChief(item({ from: { name: "claude@geek", agent: "fix-installer" } }), P), false);
});

test("its badge counts only what waits on you: counted, not done, not a teammate's", () => {
  assert.equal(chiefAsks(undefined, P, "acct_a"), 0);
  const items = [item(), item({ id: "b", for: "acct_a" }), item({ id: "c", counts: false }), item({ id: "d", done_at: 9 }), item({ id: "e", for: "acct_jo" }), item({ id: "f", from: { name: "jake" } })];
  assert.equal(chiefAsks(items, P, "acct_a"), 2);
});
