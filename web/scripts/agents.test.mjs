// Agents in conversations (M197): how an agent's message is labelled, the
// line a room shows when an agent grant reaches it, and what the settings'
// switches read of the grants. Run with `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { agentLines, agentOwners, authorLabel, chipLabel, ciName, githubLogin, isArugulaLine, isLogLine, isSystemLine, lineApart, lineParts, cosMentions, machineHandle, machineMentions, sessionSlug, webhookName } from "../src/shared/chat/agents.ts";
import {
  blindLine,
  blindMachines,
  boardsLimit,
  boardsLevel,
  columnRefused,
  revokedByOther,
  boardsMove,
  cellKey,
  cellOf,
  COLUMNS,
  COMMAND_POWERS,
  deployGrant,
  hasWorkOnBoards,
  liveOver,
  machinesOf,
  matrixOf,
  powersFor,
  cosMissing,
  cosNeeds,
  needLabel,
  reaching,
  RUN_POWERS,
  SINGLE,
  singleGrant,
  withWorkOnBoards,
  WORK_ON_BOARDS,
} from "../src/platform/settings/grants.ts";

const msg = (over) => ({ author: "a1", name: "Jake", agent: null, ...over });

test("an agent's message is its owner's agent's, on its machine", () => {
  assert.equal(authorLabel(msg({})), "Jake");
  assert.equal(authorLabel(msg({ agent: { machine: "d1", machine_name: "geek" } })), "Jake's agent on geek");
  assert.equal(authorLabel(msg({ agent: { machine: "d1", machine_name: "" } })), "Jake's agent on a machine that left");
  assert.equal(authorLabel(msg({ author: "", name: "" })), "a deleted account");
  // A guided session's summary and clips are Arugula's too (#2243, #2244).
  const clip = msg({ author: "", name: "", via: "guided", text: "The recording of **Checkout** from 0:39 to 1:09, around step a2 at 0:59." });
  assert.equal(isArugulaLine(clip), true);
  assert.equal(authorLabel(clip), "Arugula");
});

test("a comment from GitHub on an issue opened there is its login's, and only with no author (M205)", () => {
  const gh = msg({ author: "", name: "", via: "github:dana-gh" });
  assert.equal(githubLogin(gh), "dana-gh");
  assert.equal(authorLabel(gh), "dana-gh");
  // A person's message posted via a product isn't GitHub's.
  assert.equal(githubLogin(msg({ via: "github:dana-gh" })), null);
  assert.equal(githubLogin(msg({})), null);
  assert.equal(isSystemLine(gh), false);
});

test("an agent's log line is a line, under its agent; a system line's links are links (Arugula #2091)", () => {
  const agent = { machine: "m1", machine_name: "dust", session: "cos" };
  const done = msg({ via: "system", agent, text: "Done alone (1 of 50 today): read %3" });
  assert.equal(isLogLine(done), true);
  assert.equal(isSystemLine(done), false, "it keeps its author");
  assert.equal(lineApart(done), true);
  // The chief of staff's real message, and the platform's line, aren't.
  assert.equal(isLogLine(msg({ agent, text: "hi" })), false);
  assert.equal(lineApart(msg({ agent, text: "hi" })), false);
  assert.equal(isLogLine(msg({ author: "", name: "", via: "system" })), false);
  assert.equal(lineApart(msg({ author: "", name: "", via: "system" })), true);

  assert.deepEqual(lineParts("F-12 · agent bug · it broke → [#108](/issues/iss_1a)"), [
    { text: "F-12 · agent bug · it broke → " },
    { link: "#108", href: "/issues/iss_1a" },
  ]);
  assert.deepEqual(lineParts("see [docs](https://arugula.io/docs) now"), [{ text: "see " }, { link: "docs", href: "https://arugula.io/docs" }, { text: " now" }]);
  // Only our pages and http(s): any other stays as written.
  for (const t of ["[x](javascript:alert(1))", "[x](//evil.example)", "no links here", ""]) {
    assert.deepEqual(lineParts(t), t ? [{ text: t }] : []);
  }
});

test("what an agent session said is the session's, not a person's (Arugula #215)", () => {
  assert.equal(authorLabel(msg({ author: "", name: "", via: "said:ses_1a2b3c4d5e6f" })), "Agent session 1a2b3c4d");
  // Its card's message, and an answer from before, aren't.
  assert.equal(authorLabel(msg({ author: "", name: "", via: "session:ses_1a2b3c4d5e6f" })), "a deleted account");
  assert.equal(authorLabel(msg({ via: "session:ses_1a2b3c4d5e6f" })), "Jake");
});

test("what CI wrote is CI's, and only with no author (native #774)", () => {
  const ci = msg({ author: "", name: "", via: "ci:chant" });
  assert.equal(ciName(ci), "chant CI");
  assert.equal(authorLabel(ci), "chant CI");
  // A person's message posted via a product named like it isn't CI's.
  assert.equal(ciName(msg({ via: "ci:chant" })), null);
  assert.equal(authorLabel(msg({ via: "ci:chant" })), "Jake");
  assert.equal(ciName(msg({ author: "", name: "", via: "ci:" })), null);
});

test("what a channel's webhook posted is the hook's name, never a deleted account's", () => {
  const hook = msg({ author: "", via: "webhook:wh_1a2b", name: "Merge queue" });
  assert.equal(webhookName(hook), "Merge queue");
  assert.equal(authorLabel(hook), "Merge queue");
  // With no name sent, still the webhook's.
  assert.equal(authorLabel(msg({ author: "", name: "", via: "webhook:wh_1a2b" })), "a webhook");
  // A person's message posted via a product named like it isn't the hook's.
  assert.equal(webhookName(msg({ via: "webhook:wh_1a2b", name: "Merge queue" })), null);
  assert.equal(authorLabel(msg({ via: "webhook:wh_1a2b" })), "Jake");
  assert.equal(isSystemLine(hook), false);
});

test("a room says whose agents reach it, and what they may do", () => {
  const a = (owner, owner_name, machine_name, powers) => ({ owner, owner_name, machine: machine_name, machine_name, powers });
  assert.deepEqual(agentLines([]), []);
  assert.deepEqual(agentLines([a("a1", "Jake", "geek", ["threads.post", "threads.read"])]), [
    "Jake's agents on geek can read and post here",
  ]);
  assert.deepEqual(
    agentLines([
      a("a1", "Jake", "geek", ["threads.post", "threads.read"]),
      a("a1", "Jake", "mini", ["threads.post", "threads.read"]),
      a("a1", "Jake", "box", ["threads.read"]),
      a("a2", "Ana", "lap", ["threads.post"]),
    ]),
    ["Jake's agents on geek and mini can read and post here", "Jake's agents on box can read here", "Ana's agents on lap can post here"],
  );
  // On a native issue's thread, an agent that may only write issues says so.
  assert.deepEqual(
    agentLines([a("a1", "Jake", "geek", ["threads.post", "threads.read"]), a("a1", "Jake", "mini", ["issues.write"])]),
    ["Jake's agents on geek can read and post here", "Jake's agents on mini can edit this issue here"],
  );
});

test("the switches read a machine's live agent grants over one scope", () => {
  const g = (id, machine, power, kind, scope, live = true) => ({
    id,
    subject: { kind: "daemon", id: machine, name: machine === "d1" ? "geek" : null },
    power,
    scope: { kind, id: scope },
    live,
  });
  const grants = [
    g("g1", "d1", "cloud.drive", "account", "a1"),
    g("g2", "d1", "threads.read", "project", "prj_1"),
    g("g3", "d1", "threads.post", "project", "prj_1", false),
    g("g4", "d1", "threads.read", "account", "a1"),
    g("g5", "d2", "threads.read", "project", "prj_1"),
  ];
  const ids = (l) => l.map((x) => x.id);
  assert.deepEqual(ids(liveOver(grants, "d1", { kind: "project", id: "prj_1", name: "" })), ["g2"]);
  assert.deepEqual(ids(liveOver(grants, "d1", { kind: "account", name: "" })), ["g4"], "not cloud.drive");
  assert.deepEqual(ids(liveOver(grants, "d1", { kind: "project", id: "prj_2", name: "" })), []);
  assert.deepEqual(machinesOf(grants), [{ id: "d2", name: "d2" }, { id: "d1", name: "geek" }]);
  assert.deepEqual(powersFor("account"), ["threads.read", "threads.post"]);
  assert.ok(powersFor("project").includes("issues.write"));
});

test("deploys.plan has its own switch (M218), never the conversation one's", () => {
  const g = (id, power, scope, live = true) => ({ id, subject: { kind: "daemon", id: "d1", name: "geek" }, power, scope: { kind: "project", id: scope }, live });
  const grants = [g("g1", "threads.read", "prj_1"), g("g2", "deploys.plan", "prj_1"), g("g3", "deploys.plan", "prj_2", false)];
  assert.deepEqual(liveOver(grants, "d1", { kind: "project", id: "prj_1", name: "" }).map((x) => x.id), ["g1"]);
  assert.equal(deployGrant(grants, "d1", "prj_1")?.id, "g2");
  assert.equal(deployGrant(grants, "d1", "prj_2"), undefined, "a revoked one is off");
  assert.ok(!powersFor("project").includes("deploys.plan"), "turning conversations on doesn't let agents plan deploys");
});

test("the runs and commands switches read only their own grants, and the conversations switch none of them", () => {
  const g = (id, power, live = true) => ({
    id,
    subject: { kind: "daemon", id: "d1", name: "geek" },
    power,
    scope: { kind: "project", id: "prj_1" },
    live,
  });
  const grants = [g("g1", "threads.read"), g("g2", "runs.read"), g("g3", "runs.start", false), g("g4", "runs.command")];
  const p = { kind: "project", id: "prj_1", name: "" };
  const ids = (l) => l.map((x) => x.id);
  assert.deepEqual(ids(liveOver(grants, "d1", p)), ["g1"]);
  assert.deepEqual(ids(liveOver(grants, "d1", p, RUN_POWERS)), ["g2"]);
  assert.deepEqual(ids(liveOver(grants, "d1", p, COMMAND_POWERS)), ["g4"]);
  assert.deepEqual(RUN_POWERS, ["runs.read", "runs.start"]);
});

test("boards grants (given by `arugula grants add`) are not the conversations switch's, so turning it off leaves them", () => {
  const g = (id, power) => ({ id, subject: { kind: "daemon", id: "d1", name: "geek" }, power, scope: { kind: "project", id: "prj_1" }, live: true });
  const grants = [g("g1", "threads.read"), g("g2", "boards.read"), g("g3", "boards.write")];
  assert.deepEqual(liveOver(grants, "d1", { kind: "project", id: "prj_1", name: "" }).map((x) => x.id), ["g1"]);
});

test("the boards column has three levels, and each move gives and revokes what it takes (#293)", () => {
  const g = (id, power, machine = "d1", live = true) => ({ id, subject: { kind: "daemon", id: machine, name: machine }, power, scope: { kind: "project", id: "prj_1" }, live });
  const ids = (m) => ({ give: m.give, revoke: m.revoke.map((x) => x.id) });
  const move = (grants, to) => ids(boardsMove(grants, "d1", "prj_1", to));
  const p = { kind: "project", id: "prj_1", name: "Acme" };
  const none = [g("g0", "threads.read")];
  const read = [g("g1", "boards.read")];
  const write = [g("g2", "boards.write")];
  const both = [g("g1", "boards.read"), g("g2", "boards.write")];

  assert.equal(boardsLevel(none, "d1", "prj_1"), "off");
  assert.equal(boardsLevel(read, "d1", "prj_1"), "read");
  assert.equal(boardsLevel(write, "d1", "prj_1"), "write", "a write reads too");
  assert.equal(boardsLevel(both, "d1", "prj_1"), "write");
  assert.equal(boardsLevel([g("g3", "boards.write", "d1", false), g("g4", "boards.read", "d2")], "d1", "prj_1"), "off", "revoked and other machines' don't count");

  // Up.
  assert.deepEqual(move(none, "read"), { give: ["boards.read"], revoke: [] });
  assert.deepEqual(move(none, "write"), { give: ["boards.write"], revoke: [] });
  assert.deepEqual(move(read, "write"), { give: ["boards.write"], revoke: [] });
  // Down: write to read revokes boards.write and keeps boards.read.
  assert.deepEqual(move(write, "read"), { give: ["boards.read"], revoke: ["g2"] });
  assert.deepEqual(move(both, "read"), { give: [], revoke: ["g2"] }, "read stays, write goes");
  // Off revokes both.
  assert.deepEqual(move(both, "off"), { give: [], revoke: ["g1", "g2"] });
  assert.deepEqual(move(write, "off"), { give: [], revoke: ["g2"] });
  assert.deepEqual(move(read, "off"), { give: [], revoke: ["g1"] });
  // Where it already is: nothing to do.
  assert.deepEqual(move(read, "read"), { give: [], revoke: [] });
  assert.deepEqual(move(write, "write"), { give: [], revoke: [] });
  assert.deepEqual(move(none, "off"), { give: [], revoke: [] });

  assert.deepEqual(cellOf(read, "d1", p, "boards"), { on: true, only: null, limited: null, revoked: null });
  assert.deepEqual(cellOf(none, "d1", p, "boards"), { on: false, only: null, limited: null, revoked: null });
  assert.equal(cellKey("d1", p, "boards"), "d1/prj_1/boards");
});

test("a project's matrix on /settings: a row per machine, a switch per column, partial grants said", () => {
  const g = (id, machine, power, kind = "project", scope = "prj_1", live = true) => ({
    id,
    subject: { kind: "daemon", id: machine, name: machine },
    power,
    scope: { kind, id: scope },
    live,
  });
  const grants = [
    g("g1", "d1", "threads.read"),
    g("g2", "d1", "threads.post"),
    g("g3", "d1", "issues.write"),
    g("g12", "d1", "docs.write"),
    g("g4", "d1", "runs.read"),
    g("g5", "d1", "deploys.plan"),
    g("g6", "d2", "threads.read"),
    g("g7", "d2", "runs.command"),
    g("g8", "d2", "runs.start", "project", "prj_1", false),
    g("g9", "d2", "threads.read", "account", "a1"),
    g("g10", "d2", "threads.post", "account", "a1"),
    g("g11", "d3", "cloud.drive", "account", "a1"),
  ];
  const p = { kind: "project", id: "prj_1", name: "Acme" };
  assert.deepEqual(COLUMNS, ["threads", "runs", "commands", "deploys", "start", "reply", "boards", "plane"]);
  // All four conversation powers (docs.write since #2397) is on; one of the two runs powers is partial.
  assert.deepEqual(cellOf(grants, "d1", p, "threads"), { on: true, only: null, limited: null, revoked: null });
  assert.deepEqual(cellOf(grants, "d1", p, "runs"), { on: true, only: ["runs.read"], limited: null, revoked: null });
  assert.deepEqual(cellOf(grants, "d1", p, "commands"), { on: false, only: null, limited: null, revoked: null });
  assert.deepEqual(cellOf(grants, "d1", p, "deploys"), { on: true, only: null, limited: null, revoked: null });
  assert.deepEqual(cellOf(grants, "d2", p, "threads"), { on: true, only: ["threads.read"], limited: null, revoked: null });
  assert.deepEqual(cellOf(grants, "d2", p, "runs"), { on: false, only: null, limited: null, revoked: null }, "a revoked runs.start is off");
  assert.deepEqual(cellOf(grants, "d2", p, "commands"), { on: true, only: null, limited: null, revoked: null });
  // Your DMs: read and post is all there is.
  const dms = { kind: "account", name: "Your DMs" };
  assert.deepEqual(cellOf(grants, "d2", dms, "threads"), { on: true, only: null, limited: null, revoked: null });
  assert.deepEqual(cellOf(grants, "d3", dms, "threads"), { on: false, only: null, limited: null, revoked: null }, "cloud.drive isn't a DM switch");

  const machines = machinesOf(grants);
  const rows = matrixOf(grants, machines, p, COLUMNS);
  assert.deepEqual(
    rows.map((r) => r.machine.id),
    ["d1", "d2", "d3"],
  );
  assert.deepEqual(
    rows[2].cells.map((c) => c.on),
    [false, false, false, false, false, false, false, false],
  );
  assert.equal(reaching(rows), 2, "d3 has nothing on in prj_1");
  assert.equal(reaching(matrixOf(grants, machines, dms, ["threads"])), 1);
  assert.equal(reaching(matrixOf(grants, machines, { kind: "project", id: "prj_2", name: "" }, COLUMNS)), 0);

  assert.equal(cellKey("d1", p, "deploys"), "d1/prj_1/deploys");
  assert.equal(cellKey("d1", dms, "threads"), "d1/dms/threads");
});

test("a live grant on a viewer's says what it does under its switch, and the switch stays on (Arugula #683)", () => {
  const g = (id, power, limited = null, live = true) => ({
    id,
    subject: { kind: "daemon", id: "d1", name: "geek" },
    power,
    scope: { kind: "project", id: "prj_1" },
    live,
    limited,
  });
  const idle = { label: "idle", why: "issues.write does nothing here" };
  const reads = { label: "reads only", why: "boards.write reads its boards" };
  const s = { kind: "project", id: "prj_1", name: "Acme" };
  const grants = [g("g1", "threads.read"), g("g2", "threads.post"), g("g3", "issues.write", idle), g("g6", "docs.write"), g("g4", "boards.write", reads), g("g5", "deploys.plan", reads, false)];
  assert.deepEqual(cellOf(grants, "d1", s, "threads"), { on: true, only: null, limited: idle, revoked: null });
  assert.deepEqual(cellOf(grants, "d1", s, "boards"), { on: true, only: null, limited: reads, revoked: null });
  assert.deepEqual(boardsLimit(grants, "d1", "prj_1"), reads);
  assert.deepEqual(cellOf(grants, "d1", s, "deploys"), { on: false, only: null, limited: null, revoked: null }, "a revoked one is off, not limited");
  // An older platform that says nothing: never limited.
  const older = grants.map(({ limited: _, ...g }) => g);
  assert.equal(cellOf(older, "d1", s, "threads").limited, null);
  assert.equal(boardsLimit(older, "d1", "prj_1"), null);
});

test("a viewer's switch gives what a viewer's machine is given, and isn't partial without the rest (Arugula #683)", () => {
  assert.deepEqual(powersFor("project", "viewer"), ["threads.read", "threads.post"]);
  assert.deepEqual(powersFor("project", "editor"), ["threads.read", "threads.post", "issues.write", "docs.write"]);
  assert.deepEqual(powersFor("account", "viewer"), ["threads.read", "threads.post"]);
  const g = (id, power) => ({ id, subject: { kind: "daemon", id: "d1", name: "geek" }, power, scope: { kind: "project", id: "prj_1" }, live: true });
  const grants = [g("g1", "threads.read"), g("g2", "threads.post"), g("g3", "runs.read")];
  const s = { kind: "project", id: "prj_1", name: "Acme" };
  assert.equal(cellOf(grants, "d1", s, "threads", "viewer").only, null, "all a viewer's machine gets");
  assert.deepEqual(cellOf(grants, "d1", s, "threads", "editor").only, ["threads.read", "threads.post"], "an editor's is partial");
  assert.equal(cellOf(grants, "d1", s, "runs", "viewer").only, null);
  assert.deepEqual(cellOf(grants, "d1", s, "runs").only, ["runs.read"]);
  // Columns with nothing to give a viewer can't be turned on; the rest can.
  assert.deepEqual(COLUMNS.filter((c) => columnRefused(c, "viewer")), ["commands", "plane"]);
  assert.ok(!COLUMNS.some((c) => columnRefused(c, "editor")));
});

test("a switch says who revoked its grant when that wasn't the giver, until a live one replaces it (Arugula #683)", () => {
  const g = (id, power, live, revoked_by, revoked_at) => ({
    id,
    subject: { kind: "daemon", id: "d1", name: "geek" },
    power,
    scope: { kind: "project", id: "prj_1" },
    live,
    granted_by: "me",
    revoked_at,
    revoked_by,
  });
  const s = { kind: "project", id: "prj_1", name: "Acme" };
  const owner = { account: "o1", name: "Sam" };
  const grants = [
    g("g1", "threads.read", false, owner, 50),
    g("g2", "threads.post", false, { account: "me", name: "Me" }, 60),
    g("g3", "deploys.plan", false, { account: null, name: "an account since deleted" }, 70),
    g("g4", "runs.read", false, owner, 10),
    g("g5", "runs.read", true, null, null),
  ];
  assert.deepEqual(revokedByOther(grants, "d1", s, ["threads.read", "threads.post", "issues.write"]), { name: "Sam", at: 50 });
  assert.deepEqual(cellOf(grants, "d1", s, "threads").revoked, { name: "Sam", at: 50 });
  assert.deepEqual(cellOf(grants, "d1", s, "deploys").revoked, { name: "an account since deleted", at: 70 });
  assert.equal(cellOf(grants, "d1", s, "runs").revoked, null, "given again since");
  assert.equal(revokedByOther(grants, "d1", s, ["threads.post"]), null, "the giver's own revoke isn't news");
  // An older platform says nothing about who.
  const older = grants.map(({ revoked_by: _, ...g }) => g);
  assert.equal(cellOf(older, "d1", s, "threads").revoked, null);
});

test("sessions.start and sessions.reply have a switch each (aru-121), never the conversation one's", () => {
  const g = (id, power, scope = "prj_1", live = true) => ({
    id,
    subject: { kind: "daemon", id: "d1", name: "geek" },
    power,
    scope: { kind: "project", id: scope },
    live,
  });
  const grants = [
    g("g1", "threads.read"),
    g("g2", "sessions.start"),
    g("g3", "sessions.reply", "prj_1", false),
    g("g4", "sessions.reply", "prj_2"),
    g("g5", "trackers.write"),
  ];
  const p = { kind: "project", id: "prj_1", name: "Acme" };
  // Turning conversations off leaves the session grants alone.
  assert.deepEqual(liveOver(grants, "d1", p).map((x) => x.id), ["g1"]);
  // trackers.write (#359) has its own switch too.
  assert.deepEqual(cellOf(grants, "d1", p, "plane"), { on: true, only: null, limited: null, revoked: null });
  assert.equal(SINGLE.plane, "trackers.write");
  assert.ok(!powersFor("project").some((x) => x.startsWith("sessions.")), "conversations on doesn't start sessions");
  assert.deepEqual(cellOf(grants, "d1", p, "start"), { on: true, only: null, limited: null, revoked: null });
  assert.deepEqual(cellOf(grants, "d1", p, "reply"), { on: false, only: null, limited: null, revoked: null }, "a revoked sessions.reply is off");
  assert.deepEqual(cellOf(grants, "d1", { kind: "project", id: "prj_2", name: "" }, "reply"), { on: true, only: null, limited: null, revoked: null });
  assert.equal(SINGLE.start, "sessions.start");
  assert.equal(SINGLE.reply, "sessions.reply");
  assert.equal(singleGrant(grants, "d1", "prj_1", "sessions.start")?.id, "g2");
  assert.equal(singleGrant(grants, "d1", "prj_1", "sessions.reply"), undefined);
});

test("the header chip counts machines and the popover lists them all", () => {
  const a = (owner, owner_name, machine, powers) => ({ owner, owner_name, machine, machine_name: `${machine}.local`, powers });
  const agents = [
    a("a2", "Alec", "m2", ["threads.read", "threads.post"]),
    a("a1", "Jake", "m1", ["threads.read"]),
    a("a2", "Alec", "m3", ["threads.read"]),
    a("a1", "Jake", "m0", ["issues.write"]),
  ];
  assert.equal(chipLabel(agents), "4 machines' agents");
  assert.equal(chipLabel(agents.slice(1, 2)), "1 machine's agents");
  const owners = agentOwners(agents);
  assert.deepEqual(
    owners.map((o) => [o.name, o.machines.map((m) => `${m.name}: ${m.does}`)]),
    [
      ["Alec", ["m2.local: read and post", "m3.local: read"]],
      ["Jake", ["m0.local: edit this issue", "m1.local: read"]],
    ],
  );
  // A grant with no power this room names still shows: nothing is hidden.
  assert.equal(agentOwners([a("a1", "Jake", "m9", [])])[0].machines[0].does, "nothing here");
});

test("a line the platform wrote isn't a person's", () => {
  const line = msg({ author: "", name: "", via: "system", text: "Alec's agents on geek can now read here" });
  assert.equal(isSystemLine(line), true);
  assert.equal(authorLabel(line), "Arugula");
  assert.equal(isSystemLine(msg({ via: "notes" })), false);
  assert.equal(isSystemLine(msg({ author: "", name: "" })), false);
});

test("Arugula's own message is Arugula's, not a deleted account's (#2049)", () => {
  const cleared = msg({ author: "", name: "", via: "arugula", text: "#2045 closed when its PR merged before you answered …" });
  assert.equal(isArugulaLine(cleared), true);
  assert.equal(isSystemLine(cleared), false, "drawn as a message, not a note");
  assert.equal(authorLabel(cleared), "Arugula");
  // A person's message posted from a product named arugula stays theirs.
  assert.equal(isArugulaLine(msg({ author: "acc_1", name: "Alec", via: "arugula" })), false);
  assert.equal(authorLabel(msg({ author: "", name: "" })), "a deleted account");
});

test("Work on boards is boards.write, issues.write and trackers.write together (#366)", () => {
  assert.deepEqual(WORK_ON_BOARDS, ["boards.write", "issues.write", "trackers.write"]);
  assert.equal(hasWorkOnBoards(["boards.write", "issues.write"]), false, "two of three isn't it");
  const on = withWorkOnBoards(["threads.read", "issues.write"], true);
  assert.deepEqual(on, ["threads.read", ...WORK_ON_BOARDS]);
  assert.equal(hasWorkOnBoards(on), true);
  // Off takes the three and keeps the others.
  assert.deepEqual(withWorkOnBoards(on, false), ["threads.read"]);
});

const agent = (over) => ({ owner: "a1", owner_name: "Aaron", machine: "m1", machine_name: "Mini", powers: ["threads.read"], mentionable: true, sessions: [], ...over });

test("a session's name is spelled as the daemon matches it", () => {
  assert.equal(sessionSlug("UX Improvements"), "ux-improvements");
  assert.equal(sessionSlug("  fix: the #428 bug!! "), "fix-the-428-bug");
  assert.equal(sessionSlug("***"), "");
});

test("@ offers the machines a mention reaches once their name is typed, and their sessions after `/` (Arugula #1653)", () => {
  const agents = [
    agent({ sessions: ["UX Improvements", "UX  improvements", "Billing"] }),
    agent({ machine: "m2", machine_name: "geek-box", sessions: ["Docs"] }),
    agent({ machine: "m3", machine_name: "pad", mentionable: false, sessions: ["Nope"] }),
    agent({ machine: "m4", machine_name: "Aaron's Mac" }),
  ];
  const tokens = (typed) => machineMentions(agents, typed).map((m) => m.token);
  assert.deepEqual(tokens(""), [], "no machine prefixes among the defaults");
  assert.deepEqual(tokens("a"), ["aaron-s-mac"], "a name with a space or an apostrophe is a word too (#500)");
  assert.deepEqual(tokens("g"), ["geek-box"]);
  assert.deepEqual(tokens("mini/"), ["mini", "mini/ux-improvements", "mini/billing"]);
  assert.deepEqual(tokens("mini/u"), ["mini", "mini/ux-improvements"]);
  assert.deepEqual(tokens("mini/zzz"), []);
  assert.deepEqual(tokens("pad"), [], "without the grant it isn't offered");
});

test("a machine's cos is offered as its owner's Chief of staff (Arugula #1515)", () => {
  const agents = [{ machine: "m1", machine_name: "dust", mentionable: true, sessions: ["cos", "Product Improvements"] }];
  const shown = machineMentions(agents, "dust/").map((m) => [m.token, m.name]);
  assert.deepEqual(shown, [["dust", "dust"], ["dust/cos", "Chief of staff"], ["dust/product-improvements", "Product Improvements"]]);
});

test("@ offers another person's chief of staff by their account, wherever it runs (Arugula #1653)", () => {
  const people = [
    { token: "jake", name: "Jake Moss", who: "acc_j" },
    { token: "sam", name: "Sam", who: "acc_s" },
  ];
  const leads = [agent({ owner: "acc_j", machine: "hw_1", machine_name: "workspace", sessions: ["cos", "Docs"] }), agent({ owner: "acc_s", machine: "m9", machine_name: "pad", sessions: ["Billing"] })];
  assert.deepEqual(cosMentions(people, leads), [
    { account: "acc_j", token: "jake/cos", tag: { kind: "cos", text: "jake/cos", account: "acc_j" }, name: "Jake's chief of staff", machine: "hw_1" },
  ]);
  // It moved: the same row, by the same account, on the new machine.
  const moved = [agent({ owner: "acc_j", machine: "m_dust", machine_name: "dust", sessions: ["cos"] })];
  assert.deepEqual(cosMentions(people, moved).map((c) => [c.token, c.tag, c.machine]), [["jake/cos", { kind: "cos", text: "jake/cos", account: "acc_j" }, "m_dust"]]);
  assert.deepEqual(cosMentions(people, [agent({ owner: "acc_j", mentionable: false, sessions: ["cos"] })]), [], "a machine that can't read the room can't be told");
});

test("a machine's word is control's (#500): the hostname as before, a renamed one by its new name", () => {
  assert.equal(machineHandle("Aarons-Mac-mini.local"), "aarons-mac-mini.local");
  assert.equal(machineHandle("My Mini"), "my-mini");
  assert.equal(machineHandle("  mini. "), "mini");
  assert.equal(machineHandle("***"), "");
  // Only the current name is offered, never an old one.
  const renamed = [agent({ machine_name: "mini" })];
  assert.deepEqual(machineMentions(renamed, "mi").map((m) => m.token), ["mini"]);
  assert.deepEqual(machineMentions(renamed, "aarons").map((m) => m.token), []);
});

test("the Boards page names the machines whose agents can't see a project's boards (#313)", () => {
  const g = (id, power, daemon, live = true, project = "prj_1") => ({
    id,
    subject: { kind: "daemon", id: daemon, name: daemon },
    power,
    scope: { kind: "project", id: project },
    live,
  });
  // Every machine has had a grant since it joined; only boards.* count here.
  const grants = [g("a", "cloud.drive", "alpha"), g("b", "threads.read", "beta"), g("c", "boards.read", "gamma"), g("d", "boards.write", "delta"), g("e", "boards.read", "eps", false)];
  assert.deepEqual(blindMachines(grants, "prj_1"), ["alpha", "beta", "eps"]);
  assert.deepEqual(blindMachines(grants, "prj_2"), ["alpha", "beta", "delta", "eps", "gamma"], "another project's boards aren't granted");
  assert.deepEqual(blindMachines([], "prj_1"), []);

  assert.equal(blindLine([]), "");
  assert.equal(blindLine(["mac"]), "Agents on mac can't see these boards.");
  assert.equal(blindLine(["a", "b"]), "Agents on a and b can't see these boards.");
  assert.equal(blindLine(["a", "b", "c"]), "Agents on a, b and c can't see these boards.");
  assert.equal(blindLine(["a", "b", "c", "d"]), "Agents on a, b and 2 more can't see these boards.");
});

// Arugula #1341, #1944, #2189: what the chief of staff's Start asks its
// machine for: its template's grants over your DMs and the project, the
// ones not live, its own; one switched off stays off unless it leads with it.
test("the chief of staff needs its template's grants, and Start asks for the ones not given", () => {
  const needs = (project, role) => cosNeeds(project, role).map((n) => `${n.scope.kind === "project" ? n.scope.id : "dms"}/${n.power}`);
  assert.deepEqual(needs("prj_1"), ["dms/threads.read", "dms/threads.post", "prj_1/threads.read", "prj_1/threads.post", "prj_1/issues.write", "prj_1/docs.write", "prj_1/boards.read", "prj_1/boards.write"]);
  assert.deepEqual(needs(""), ["dms/threads.read", "dms/threads.post"], "no project: the DMs' alone");
  assert.ok(!needs("prj_1", "viewer").includes("prj_1/issues.write") && !needs("prj_1", "viewer").includes("prj_1/docs.write"), "never what a viewer's machine is refused");
  const g = (power, scope, more = {}) => ({ id: `g_${power}_${scope.kind}`, subject: { kind: "daemon", id: "m_geek", name: "geek" }, power, scope, live: true, ...more });
  const dms = { kind: "account", id: "acct_a" };
  const here = { kind: "project", id: "prj_1" };
  const missing = (grants, machine = "m_geek") => cosMissing(grants, machine, "prj_1").map((n) => `${n.scope.kind}/${n.power}`);
  assert.equal(missing([]).length, 8, "nothing given: all of it, on one card");
  const all = cosNeeds("prj_1").map((n) => g(n.power, n.scope.kind === "account" ? dms : here));
  assert.deepEqual(missing(all), []);
  assert.equal(missing(all, "m_mini").length, 8, "another machine's aren't its");
  // Over another project, or the DMs' over a project: still missing.
  assert.deepEqual(missing([...all.filter((x) => x.power !== "docs.write"), g("docs.write", { kind: "project", id: "prj_2" })]), ["project/docs.write"]);
  // Switched off (revoked, none live): not asked again, unless it leads with it.
  const off = all.map((x) => (x.power === "boards.write" || (x.power === "threads.post" && x.scope.kind === "account") ? { ...x, live: false, revoked_at: 5 } : x));
  assert.deepEqual(missing(off), ["account/threads.post"]);
  assert.equal(needLabel("boards.write", "Mods"), "Work on boards in Mods");
  assert.equal(needLabel("threads.read", "your DMs"), "Read threads in your DMs");
});
