// A chief of staff's session is named by its project's id (Arugula #1457):
// where projects mix, people read it by the project's name where the page
// knows the project, else as Chief of staff, and on a project's own pages as
// Chief of staff (Arugula #1561); every other session's name shows as it is. Run with
// `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { chiefProject, sessionLabel, shownSession } from "../src/shared/chief-of-staff.ts";

const names = { prj_3e5d80aa: "Launch crew", prj_77: "Other crew", prj_blank: "  " };
const projectName = (id) => names[id];

test("where projects mix, a chief of staff's session reads by its project's name, else as Chief of staff", () => {
  assert.equal(chiefProject("Chief of staff · prj_3e5d80aa"), "prj_3e5d80aa");
  assert.equal(sessionLabel("Chief of staff · prj_3e5d80aa", projectName), "Chief of staff · Launch crew");
  // Two projects of one name each read by it; their names still differ.
  assert.equal(sessionLabel("Chief of staff · prj_77", projectName), "Chief of staff · Other crew");
  // A project the page hasn't loaded, one with no name, or no lookup: Chief of staff, never its id (Arugula #1561).
  assert.equal(sessionLabel("Chief of staff · prj_unknown", projectName), "Chief of staff");
  assert.equal(sessionLabel("Chief of staff · prj_blank", projectName), "Chief of staff");
  assert.equal(sessionLabel("Chief of staff · prj_3e5d80aa"), "Chief of staff");
});

test("no other session's name changes", () => {
  for (const other of ["Chief of staff", "Chief of staff · Launch crew", "My staff", "fix-1457", "Chief of staff · prj_3e5d80aa · extra", "chief of staff · prj_3e5d80aa"]) {
    assert.equal(chiefProject(other), null, other);
    assert.equal(sessionLabel(other, projectName), other);
  }
});

test("where the page is the project's, a chief of staff's name, title or slug reads Chief of staff (Arugula #1561)", () => {
  for (const name of ["Chief of staff · prj_3e5d80aa", "Chief of staff · Launch crew", "chief-of-staff-prj-3e5d80aa", "chief-of-staff-arugula", "chief-of-staff"]) assert.equal(shownSession(name), "Chief of staff", name);
  for (const other of ["fix-1457", "My staff", "chief-of-staffing", "Chief of staff notes"]) assert.equal(shownSession(other), other);
});

// A project's character list (Arugula #1908): a session it names reads by its row, whatever its name.
const { learnCharacters, characterTabs, loadCharacters } = await import("../src/shared/characters.ts");
const { chiefTarget } = await import("../src/shared/kit/panel-key.ts");
const row = (o) => ({ id: "chr_1", template: "cos", zone: "team:t", project: "prj_3e5d80aa", session: "Chief of staff · chr_1", owner: "account:a", owner_name: "Ana", mine: true, ...o });

test("a session the character list names reads by its row: its template's title and its project", () => {
  learnCharacters("prj_3e5d80aa", [row()]);
  assert.equal(chiefProject("Chief of staff · chr_1"), "prj_3e5d80aa");
  assert.equal(sessionLabel("Chief of staff · chr_1", projectName), "Chief of staff · Launch crew");
  assert.equal(sessionLabel("Chief of staff · chr_1"), "Chief of staff");
  assert.equal(shownSession("Chief of staff · chr_1"), "Chief of staff");
  assert.ok(chiefTarget({ kind: "agent", role: "agent", machine: "m", session: "Chief of staff · chr_1" }, "prj_3e5d80aa"));
  assert.ok(!chiefTarget({ kind: "agent", role: "agent", machine: "m", session: "Chief of staff · chr_1" }, "prj_77"));
  // A legacy name with its backfilled row reads as before.
  learnCharacters("prj_77", [row({ id: "chr_2", project: "prj_77", session: "Chief of staff · prj_77" })]);
  assert.equal(sessionLabel("Chief of staff · prj_77", projectName), "Chief of staff · Other crew");
  // A list that drops a row forgets its name.
  learnCharacters("prj_3e5d80aa", []);
  assert.equal(chiefProject("Chief of staff · chr_1"), null);
  assert.equal(sessionLabel("Chief of staff · chr_1", projectName), "Chief of staff · chr_1");
});

test("the panel's strip is the chief of staff's tab first, then the reader's own characters it has a view for", () => {
  assert.deepEqual(characterTabs("prj_none"), ["cos"]);
  learnCharacters("prj_s", [row({ project: "prj_s", template: "scribe", session: "s1" }), row({ project: "prj_s", template: "scribe", session: "s2" }), row({ project: "prj_s", template: "designer", session: "s3", mine: false })]);
  assert.deepEqual(characterTabs("prj_s"), ["cos"]);
  assert.deepEqual(characterTabs("prj_s", () => true), ["cos", "scribe"]);
});

test("a control without the route lists none, and names read as before", async () => {
  await loadCharacters("prj_old", () => Promise.reject(Object.assign(new Error("HTTP 404"), { status: 404 })));
  assert.equal(sessionLabel("Chief of staff · prj_3e5d80aa", projectName), "Chief of staff · Launch crew");
  // Any other failure asks again next time.
  let asks = 0;
  const fail = () => (asks++, Promise.reject(new Error("HTTP 502")));
  await loadCharacters("prj_flaky", fail);
  await loadCharacters("prj_flaky", fail);
  assert.equal(asks, 2);
});

// A character's voice (Arugula #2008): its owner's pick, else its template's.
const { voiceOf, voiceChoices, learnVoice, charactersOf } = await import("../src/shared/characters.ts");

test("a character speaks with its owner's pick, else its template's, and the choices say which", () => {
  assert.equal(voiceOf(row()), "kokoro:af_heart");
  assert.equal(voiceOf(row({ voice: "kokoro:bm_george" })), "kokoro:bm_george");
  const plain = voiceChoices(row());
  assert.deepEqual(plain[0], { label: "Default: Heart · American, female", pick: null, checked: true });
  assert.equal(plain.filter((c) => c.checked).length, 1);
  assert.equal(plain.length, 29, "the default, then Kokoro's 28 English voices");
  const george = voiceChoices(row({ voice: "kokoro:bm_george" }));
  assert.deepEqual(george.filter((c) => c.checked).map((c) => c.label), ["George · British, male"]);
  // A pick the list doesn't have (a blend) is listed, checked, not shown as another.
  const blend = voiceChoices(row({ voice: "kokoro:af_heart,bf_emma" }));
  assert.deepEqual(blend.filter((c) => c.checked).map((c) => c.pick), ["kokoro:af_heart,bf_emma"]);
});

test("a pick control answers replaces the row's, and null goes back to the template's", () => {
  learnCharacters("prj_v", [row({ project: "prj_v" }), row({ id: "chr_9", project: "prj_v", session: "other" })]);
  learnVoice("prj_v", "chr_1", "kokoro:bf_lily");
  assert.deepEqual(charactersOf("prj_v").map((r) => r.voice), ["kokoro:bf_lily", undefined]);
  learnVoice("prj_v", "chr_1", null);
  assert.equal(voiceOf(charactersOf("prj_v")[0]), "kokoro:af_heart");
});
