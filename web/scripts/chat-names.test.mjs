// An agent in chat by what it is (Arugula #1582): a board's lead by its
// board, the chief of staff as "Chief of staff", any other by its session,
// never `machine/…`. Run with `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { agentFace, chatAgentName, twinOwners } from "../src/shared/agent-name.ts";

const boards = [
  { id: "brd_lift", title: "Design lift", lead: { machine: "m_dust", session: "Design lift" } },
  { title: "Old", closed_at: 1, lead: { machine: "m_dust", session: "old-work" } },
  { title: "No lead", lead: null },
];

test("a board's lead reads by its board, matched by machine and the session's slug", () => {
  assert.equal(chatAgentName({ machine: "m_dust", machine_name: "dust", session: "design-lift" }, boards), "Design lift lead");
  assert.equal(chatAgentName({ machine: "m_dust", machine_name: "dust", session: "Design lift" }, boards), "Design lift lead");
  // Another machine's session of that name leads nothing.
  assert.equal(chatAgentName({ machine: "m_geek", machine_name: "geek", session: "design-lift" }, boards), "design-lift");
  // A closed board's lead is its session again.
  assert.equal(chatAgentName({ machine: "m_dust", machine_name: "dust", session: "old-work" }, boards), "old-work");
});

test("the chief of staff reads as Chief of staff, any other agent by its session, never its machine", () => {
  for (const session of ["Chief of staff · prj_3e5d80aa", "chief-of-staff-arugula", "cos"]) {
    assert.equal(chatAgentName({ machine: "m_dust", machine_name: "dust", session }, boards), "Chief of staff");
  }
  assert.equal(chatAgentName({ machine: "m_dust", machine_name: "dust", session: "ux pass" }), "ux pass");
  assert.equal(chatAgentName({ machine: "m_dust", machine_name: "dust" }), "an agent on dust");
  assert.doesNotMatch(chatAgentName({ machine: "m_dust", machine_name: "dust", session: "ux" }), /\//);
});

// Arugula #1739: with no session, its owner's, as a board's card names it.
test("an agent with no session reads as its owner's, with the machine only beside another of theirs", () => {
  assert.equal(chatAgentName({ machine: "m_mbp", machine_name: "priya-mbp", owner: "Priya" }), "Priya's agent");
  assert.equal(chatAgentName({ machine: "m_mbp", machine_name: "priya-mbp", owner: "Priya", twin: true }), "Priya's agent on priya-mbp");
  assert.equal(chatAgentName({ machine: "m_mbp", machine_name: "priya-mbp", session: "launch", owner: "Priya" }), "launch");
  const said = (author, machine) => ({ author, agent: machine ? { machine } : null });
  assert.deepEqual([...twinOwners([said("priya", "m_mbp"), said("priya", "m_mbp"), said("jen"), said("marcus", "m_a"), said("marcus", "m_b")])], ["marcus"]);
});

// Arugula #1715: its face in chat by the same rule.
test("a lead's face is ✻ on its board's color, the chief of staff's ✦; any other agent's ✻ on its owner's (#2019)", () => {
  assert.deepEqual(agentFace({ machine: "m_dust", session: "design-lift" }, boards), { glyph: "✻", id: "brd_lift" });
  assert.deepEqual(agentFace({ machine: "m_dust", session: "cos" }, boards), { glyph: "✦" });
  assert.deepEqual(agentFace({ machine: "m_dust", session: "chief-of-staff-arugula" }, boards), { glyph: "✦" });
  assert.deepEqual(agentFace({ machine: "m_dust", session: "old-work" }, boards), { glyph: "✻" });
  assert.deepEqual(agentFace({ machine: "m_dust", session: "ux pass" }, boards), { glyph: "✻" });
  assert.deepEqual(agentFace({ machine: "m_dust" }, boards), { glyph: "✻" });
});
