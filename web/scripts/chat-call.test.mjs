// A thread's call (Arugula #1921): a person's joins are one person, and a
// disconnect says why. Run with `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { endedWords, LINES_KEPT, macMicWords, MIC_CAPTURE, micClaim, micPacket, micStopped, micWords, onCallWho, othersPausedWords, outranks, pausedBy, pausedOf, pausedPacket, pausedWords, peopleOf, waitingCard, whoseJoin, withLine } from "../src/shared/chat/call-people.ts";

const meta = (kind, id) => JSON.stringify({ kind, id, zone: "team:tm_1", chat_room: "ch_1" });
const join = (identity, name, metadata, more = {}) => ({ identity, account: whoseJoin(identity, metadata).id, agent: whoseJoin(identity, metadata).agent, name, me: false, muted: false, paused: false, speaking: false, ...more });

test("a join is whose its metadata says; the identity is never parsed", () => {
  assert.deepEqual(whoseJoin("account:acct_a:1f2e3d4c", JSON.stringify({ kind: "account", id: "acct_a", account: "acct_a", zone: "team:tm_1" })), { id: "acct_a", agent: false });
  assert.deepEqual(whoseJoin("character:chr_9:1f2e3d4c", JSON.stringify({ kind: "character", id: "chr_9", owner: "acct_a" })), { id: "chr_9", agent: true });
  assert.deepEqual(whoseJoin("x", JSON.stringify({ account: "acct_z" })), { id: "acct_z", agent: false });
  assert.deepEqual(whoseJoin("account:acct_a:1f2e3d4c"), { id: "account:acct_a:1f2e3d4c", agent: false });
  assert.deepEqual(whoseJoin("account:acct_a:1f2e3d4c", "not json"), { id: "account:acct_a:1f2e3d4c", agent: false });
});

test("one person on two tabs is one person with two joins: muted only if both are, talking if either is", () => {
  const people = peopleOf([
    join("account:acct_b:00000001", "Jake", meta("account", "acct_b")),
    join("account:acct_a:00000001", "Sam", meta("account", "acct_a"), { me: true, muted: true }),
    join("account:acct_a:00000002", "Sam", meta("account", "acct_a"), { speaking: true }),
    join("character:chr_c:00000001", "Ava", meta("character", "chr_c"), { muted: true }),
  ]);
  assert.deepEqual(
    people.map((p) => [p.account, p.me, p.joins, p.muted, p.speaking]),
    [
      ["acct_a", true, 2, false, true],
      ["chr_c", false, 1, true, false],
      ["acct_b", false, 1, false, false],
    ],
  );
});

test("a disconnect says why; leaving yourself says nothing", () => {
  assert.equal(endedWords("CLIENT_INITIATED"), null);
  assert.match(endedWords("DUPLICATE_IDENTITY"), /another tab or device/);
  assert.equal(endedWords("PARTICIPANT_REMOVED"), "You were removed from the call.");
  assert.match(endedWords(undefined), /disconnected/);
});

test("a transcriber is nobody in the call, and its attributes say who paused it (Arugula #1922)", () => {
  assert.deepEqual(whoseJoin("transcriber:dust:00", JSON.stringify({ kind: "transcriber", id: "dust", owner: "acct_a", lease: "cwk_1" })), { id: "dust", agent: false, transcriber: true });
  assert.equal(pausedBy(undefined), null);
  assert.equal(pausedBy({ paused: "", paused_by: "" }), null);
  assert.equal(pausedBy({ paused: "1", paused_by: "Jake" }), "Jake");
  assert.equal(pausedBy({ paused: "1" }), "someone");
});

test("a character that can't speak says why, from its join (Arugula #2102)", async () => {
  const { textOnly } = await import("../src/shared/chat/call-people.ts");
  assert.equal(textOnly([]), null);
  assert.equal(textOnly([{ attributes: {} }, { attributes: { text_only: "" } }]), null, "cleared once it speaks");
  const line = "Chief of staff can't speak on geek (no voice engine for Linux yet), so its replies show here as text.";
  assert.equal(textOnly([{}, { attributes: { text_only: line } }]), line);
});

test("a character asked on says it's joining, then why it's slow, until it's on with its notes (Arugula #2285)", async () => {
  const { joiningWords, readingOf } = await import("../src/shared/chat/call-people.ts");
  const at = { joined: false, reading: false, worker: false, slow: false };
  assert.equal(joiningWords("Chief", at), "Chief is joining…", "at once, whatever's slow");
  assert.equal(joiningWords("Chief", { ...at, slow: true }), "Chief is joining: getting its machine ready…", "its worker isn't in the call yet");
  assert.equal(joiningWords("Chief", { ...at, slow: true, worker: true }), "Chief is joining…", "its worker is in: it's only joining");
  // Its machine says where it is (Arugula #2303).
  const slow = (stage, machine_name = "dust") => joiningWords("Chief", { ...at, slow: true, joining: { stage, machine_name } });
  assert.equal(slow("warming"), "Chief is joining: getting ready on dust (first call after an update)…");
  assert.equal(slow("building"), "Chief is joining: setting up calls on dust (this takes a minute)…");
  assert.equal(slow("starting"), "Chief is joining: starting on dust…");
  assert.equal(slow("starting", ""), "Chief is joining: starting…", "a machine that's gone: no name");
  assert.equal(joiningWords("Chief", { ...at, joining: { stage: "warming", machine_name: "dust" } }), "Chief is joining…", "not slow yet");
  assert.equal(joiningWords("Chief", { ...at, slow: true, worker: true, joining: { stage: "warming", machine_name: "dust" } }), "Chief is joining…", "its worker is in");
  assert.equal(joiningWords("Chief", { ...at, joined: true, reading: true }), "Chief is reading its notes…");
  assert.equal(joiningWords("Chief", { ...at, joined: true, worker: true }), null, "on with its notes: nothing to say");
  assert.equal(readingOf([]), false);
  assert.equal(readingOf([{ attributes: { stage: "" } }, {}]), false, "cleared once its notes are in");
  assert.equal(readingOf([{ attributes: { text_only: "x", stage: "reading" } }]), true);
});

test("the live transcript keeps the newest lines, a line sent again once", () => {
  let lines = [];
  for (let i = 0; i < LINES_KEPT + 5; i++) lines = withLine(lines, { id: `seg_${i}`, name: "Sam", me: false, text: `line ${i}` });
  assert.equal(lines.length, LINES_KEPT);
  assert.equal(lines.at(-1).text, `line ${LINES_KEPT + 4}`);
  lines = withLine(lines, { id: `seg_${LINES_KEPT + 4}`, name: "Sam", me: false, text: "again" });
  assert.equal(lines.length, LINES_KEPT);
  assert.equal(lines.at(-1).text, "again");
});

test("the add control offers only your own characters off the call: one by name, several in a menu", async () => {
  const { addControl, onCall, pttPacket } = await import("../src/shared/chat/call-people.ts");
  const chief = { key: "chr_1", name: "Chief", mine: true, on: false };
  const scout = { key: "chr_2", name: "Scout", mine: true, on: false, cant: "its machine is offline" };
  const theirs = { key: "chr_9", name: "Ava", mine: false, on: true };
  assert.equal(addControl([]), null);
  assert.equal(addControl([theirs]), null, "another's, on the call: nothing to add");
  assert.deepEqual(addControl([chief, theirs]), { label: "Add Chief", menu: false, rows: [chief] });
  assert.deepEqual(addControl([chief, scout]), { label: "Add a character", menu: true, rows: [chief, scout] });
  assert.equal(addControl([{ ...chief, on: true }]), null, "already on");
  assert.equal(onCall([chief, theirs]), theirs);
  assert.equal(onCall([chief]), null);
  assert.deepEqual(JSON.parse(pttPacket(true)), { state: "down" });
  assert.deepEqual(JSON.parse(pttPacket(false)), { state: "up" });
});

test("a call's summary says how long it ran and who spoke, and what each proposal makes (Arugula #1923)", async () => {
  const { callLength, makeLabel, summaryHeading } = await import("../src/shared/chat/call-summary-words.ts");
  const at = (min) => ({ started_at: 1_000, ended_at: 1_000 + min * 60_000 });
  assert.equal(callLength(at(0.2)), "under a minute");
  assert.equal(callLength(at(14)), "14 min");
  assert.equal(callLength(at(60)), "1 h");
  assert.equal(callLength(at(65)), "1 h 5 min");
  assert.equal(summaryHeading({ ...at(14), people: ["Ada", "Bo"] }), "Call summary · 14 min · Ada, Bo");
  assert.equal(summaryHeading({ ...at(14), people: [] }), "Call summary · 14 min");
  assert.equal(makeLabel({ kind: "issue" }), "Make this issue");
  assert.equal(makeLabel({ kind: "ask" }), "Make this ask");
  // It names the project it goes in (Arugula #2067).
  assert.equal(makeLabel({ kind: "issue" }, { id: "prj_1", name: "Arugula" }), "Make this issue in Arugula");
  assert.equal(makeLabel({ kind: "ask" }, { id: "prj_1", name: "Arugula" }), "Make this ask");
});

test("a call's item says who's on it now, then how long it ran and who was, as the room's strip says them (Arugula #2219, #2216)", async () => {
  const { callItemHeading, callItemOn } = await import("../src/shared/chat/call-summary-words.ts");
  const live = { started_at: 1_000, people: ["Ada", "Bo", "Chief"] };
  assert.equal(callItemOn(live), true);
  assert.equal(callItemHeading(live, { people: ["a"], characters: ["chr_c"], names: ["Ada", "Chief"] }), "Call · Ada and Chief");
  assert.equal(callItemHeading(live, { people: ["a", "b", "c", "d"], names: ["Ada", "Bo", "Cy", "Di"] }), "Call · Ada, Bo and 2 more");
  // The room says nobody yet: who was on it.
  assert.equal(callItemHeading(live, { people: [] }), "Call · Ada, Bo and Chief");
  assert.equal(callItemHeading(live), "Call · Ada, Bo and Chief");
  const ended = { ...live, ended_at: 1_000 + 14 * 60_000 };
  assert.equal(callItemOn(ended), false);
  assert.equal(callItemHeading(ended, { people: ["a"], names: ["Ada"] }), "Call · 14 min · Ada, Bo and Chief");
  assert.equal(callItemHeading({ started_at: 0, ended_at: 10_000, people: [] }), "Call · under a minute");
});

test("a proposal that was there already says where, and a made or dismissed one doesn't (Arugula #2060)", async () => {
  const { alreadyLine } = await import("../src/shared/chat/call-summary-words.ts");
  const done = (d) => ({ made: true, by: "", name: "Chief", at: 1, item: "#58", ...d });
  assert.equal(alreadyLine({ kind: "issue", done: done({ already: true }) }), "Filed as #58");
  assert.equal(alreadyLine({ kind: "ask", done: done({ already: true, item: "#57" }) }), "Asked on #57");
  assert.equal(alreadyLine({ kind: "issue", done: done({}) }), null, "made from the summary");
  assert.equal(alreadyLine({ kind: "issue", done: done({ already: true, made: false }) }), null);
  assert.equal(alreadyLine({ kind: "issue" }), null);
});

test("a proposal tracked apart from the call says so, and a point links its ask or its record (Arugula #2127)", async () => {
  const { alreadyLine, pointLinkWords } = await import("../src/shared/chat/call-summary-words.ts");
  const done = { made: true, by: "", name: "", at: 1, item: "#224", already: true, tracked: true };
  assert.equal(alreadyLine({ kind: "issue", done }), "Already tracked: #224");
  assert.equal(alreadyLine({ kind: "ask", done: { ...done, item: "#230" } }), "Already tracked: #230");
  assert.equal(pointLinkWords("questions", { kind: "ask" }), "asked on: ");
  assert.equal(pointLinkWords("questions", { kind: "answer" }), "answered: ");
  assert.equal(pointLinkWords("questions", { kind: "issue" }), "answered: ");
  assert.equal(pointLinkWords("decided", { kind: "issue" }), "");
});

test("work several tracked issues cover says each, with no Make (Arugula #2248)", async () => {
  const { alreadyItems, alreadyLine, byPost } = await import("../src/shared/chat/call-summary-words.ts");
  const link = (n) => ({ item: `#${n}`, url: `/issues/iss_${n}` });
  const done = { made: true, by: "", name: "", at: 1, item: "#2099", url: "/issues/iss_2099", already: true, tracked: true, also: [link(2108), link(2110)] };
  assert.equal(alreadyLine({ kind: "issue", done }), "Already tracked: #2099, #2108, #2110");
  assert.deepEqual(alreadyItems({ kind: "issue", done }), [link(2099), link(2108), link(2110)]);
  assert.equal(byPost(done), false, "an item's mark: no Make anyway");
  assert.equal(alreadyLine({ kind: "issue", done: { ...done, tracked: false } }), "Filed as #2099, #2108, #2110");
  assert.equal(alreadyLine({ kind: "issue", done: { ...done, also: undefined } }), "Already tracked: #2099", "from an older control");
  assert.equal(alreadyLine({ kind: "todo", done: { ...done, item: "prp_1", also: [] } }), "Already a to-do");
  assert.deepEqual(alreadyItems({ kind: "issue", done: { made: true, by: "", name: "", at: 1, already: true, seq: 82 } }), []);
});

test("a proposal an agent's post did during the call says so (Arugula #2150)", async () => {
  const { alreadyLine, byPost, makes } = await import("../src/shared/chat/call-summary-words.ts");
  const done = { made: true, by: "", name: "alecraso", at: 1, already: true, seq: 82 };
  assert.equal(byPost(done), true, "Make anyway");
  assert.equal(byPost({ ...done, item: "#58" }), false, "an item's mark has no Make anyway");
  assert.equal(makes({ kind: "issue", done, makes: true }, { kind: "dm", target: null }), true, "where control says they may");
  assert.equal(makes({ kind: "issue", done, makes: false }, { kind: "dm", target: null }), false);
  assert.equal(alreadyLine({ kind: "issue", done }), "Done in this room");
  assert.equal(alreadyLine({ kind: "ask", done }), "Done in this room");
  assert.equal(alreadyLine({ kind: "issue", done: { ...done, already: false } }), null, "a seq alone isn't done");
});

test("a proposal is made only where control says the reader may, else as before (Arugula #2067)", async () => {
  const { makes } = await import("../src/shared/chat/call-summary-words.ts");
  const dm = { kind: "dm", target: null };
  const thread = { kind: "object", target: "iss_1" };
  assert.equal(makes({ kind: "issue", makes: false }, dm), false, "nowhere to file it");
  assert.equal(makes({ kind: "issue", makes: true }, dm), true);
  assert.equal(makes({ kind: "ask", makes: false }, thread), false, "no row to ask on");
  // From an older control that didn't say.
  assert.equal(makes({ kind: "issue" }, dm), true);
  assert.equal(makes({ kind: "ask" }, dm), false);
  assert.equal(makes({ kind: "ask" }, thread), true);
});

test("a microphone that can't open says why (Arugula #2041)", () => {
  assert.match(micWords({ name: "NotAllowedError", message: "Permission denied" }), /blocked/);
  assert.match(micWords({ name: "NotFoundError" }), /No microphone/);
  assert.match(micWords({ name: "NotReadableError" }), /another app/);
  assert.equal(micWords({ name: "Error", message: "publishing rejected" }), "Couldn't open your microphone: publishing rejected");
  assert.equal(micWords({}), "Couldn't open your microphone.");
  assert.match(micWords({ name: "NotAllowedError" }, false), /https or on localhost/);
});

test("in the desktop app on macOS, a microphone macOS has off offers its settings (Arugula #2045)", () => {
  assert.deepEqual(macMicWords("denied"), { words: "macOS has the microphone off for Arugula: turn it on in System Settings, then Unmute.", settings: true });
  assert.equal(macMicWords("restricted").settings, false);
  for (const not of ["granted", "undetermined", "unknown", null]) assert.equal(macMicWords(not), null);
});

test("a to-do is its person's to make, and says whose it is (Arugula #2133)", async () => {
  const { alreadyLine, makeLabel, makes, proposalMeta, todoReceipt } = await import("../src/shared/chat/call-summary-words.ts");
  const room = { kind: "dm", target: null };
  assert.equal(makeLabel({ kind: "todo" }), "Add to my to-dos");
  assert.equal(makes({ kind: "todo", makes: true }, room), true, "control says, for its person");
  assert.equal(makes({ kind: "todo" }, room), false, "a control that didn't say: nobody");
  assert.equal(proposalMeta({ kind: "todo", who: "Ada" }), "to-do for Ada");
  const done = { made: true, by: "acct_a", name: "Ada", at: 1 };
  assert.equal(todoReceipt({ kind: "todo", who: "Ada", done }, true), "Added to your to-dos");
  assert.equal(todoReceipt({ kind: "todo", who: "Ada", done }, false), "Added to Ada's to-dos");
  assert.equal(todoReceipt({ kind: "issue", done }, true), null);
  assert.equal(alreadyLine({ kind: "todo", done: { ...done, by: "", already: true } }), "Already a to-do");
});

test("one person's joins settle on one microphone: the higher claim, then the higher identity (Arugula #2153)", () => {
  assert.deepEqual(micClaim(micPacket(3), "account:acct_a:2"), { n: 3, identity: "account:acct_a:2" });
  for (const bad of ["", "{}", '{"n":0}', '{"n":1.5}', '{"n":"2"}', "not json"]) assert.equal(micClaim(bad, "x"), null, bad);
  const a = { n: 2, identity: "account:acct_a:1" };
  const b = { n: 2, identity: "account:acct_a:2" };
  assert.equal(outranks(a, null), true);
  assert.equal(outranks({ n: 3, identity: "account:acct_a:0" }, b), true);
  assert.equal(outranks(a, { n: 3, identity: "account:acct_a:0" }), false);
  // Taken at once on both: each side picks the same one.
  assert.equal(outranks(b, a), true);
  assert.equal(outranks(a, b), false);
});

test("a microphone the phone stopped is one muted or ended; none, or a live one, isn't (Arugula #2222)", () => {
  assert.equal(micStopped(null), false);
  assert.equal(micStopped({ muted: false, readyState: "live" }), false);
  assert.equal(micStopped({ muted: true, readyState: "live" }), true);
  assert.equal(micStopped({ muted: false, readyState: "ended" }), true);
  assert.match(pausedWords(true), /screen locked/);
  assert.doesNotMatch(pausedWords(false), /screen locked/);
  // Only an iPhone or iPad has the app that keeps a call with the screen locked (Arugula #2228).
  assert.match(pausedWords(true, true), /Use the Arugula app to keep talking with the screen locked\.$/);
  assert.doesNotMatch(pausedWords(true), /Arugula app/);
  assert.doesNotMatch(pausedWords(false, true), /Arugula app/);
});

test("a paused join is paused only while the person has no join talking, and the others' bar names them", () => {
  const sam = (id, more) => join(`account:acct_a:${id}`, "Sam", meta("account", "acct_a"), more);
  const jake = join("account:acct_b:00000001", "Jake", meta("account", "acct_b"), { me: true });
  const one = peopleOf([jake, sam("00000001", { muted: true, paused: true })]);
  assert.equal(one.find((p) => p.account === "acct_a").paused, true);
  assert.equal(othersPausedWords(one), "Sam's mic paused when their phone locked: they can hear you but you can't hear them.");
  // Their laptop still talks: not paused.
  const two = peopleOf([jake, sam("00000001", { muted: true, paused: true }), sam("00000002")]);
  assert.equal(two.find((p) => p.account === "acct_a").paused, false);
  assert.equal(othersPausedWords(two), null);
  // Your own pause is your banner's, not this line's.
  assert.equal(othersPausedWords([{ name: "Me", me: true, paused: true }]), null);
  assert.match(othersPausedWords([{ name: "Sam", me: false, paused: true }, { name: "Ava", me: false, paused: true }, { name: "Lee", me: false, paused: true }]), /^Sam, Ava and Lee's mics paused when their phones locked/);
});

test("a paused packet says paused or back; anything else is none", () => {
  assert.equal(pausedOf(pausedPacket(true)), true);
  assert.equal(pausedOf(pausedPacket(false)), false);
  assert.equal(pausedOf("{}"), null);
  assert.equal(pausedOf("nope"), null);
});

test("the call's microphone cancels the speakers' echo, so a character never hears itself (Arugula #2221)", async () => {
  assert.deepEqual(MIC_CAPTURE, { echoCancellation: true, autoGainControl: true, noiseSuppression: true });
  const source = (await import("node:fs")).readFileSync(new URL("../src/shared/chat/call.ts", import.meta.url), "utf8");
  assert.match(source, /new LkRoom\(\{[^}]*audioCaptureDefaults: MIC_CAPTURE/, "the room's microphone defaults");
  assert.match(source, /setMicrophoneEnabled\(true, MIC_CAPTURE\)/, "and the microphone it opens");
});

test("a room's call says who's on it to its readers: names, then how many more (Arugula #2216)", () => {
  assert.deepEqual(onCallWho(undefined), { on: 0, who: "0 people" });
  assert.deepEqual(onCallWho({ people: [] }), { on: 0, who: "0 people" });
  assert.deepEqual(onCallWho({ people: ["acc_a"], names: ["Ada"] }), { on: 1, who: "Ada" });
  assert.deepEqual(onCallWho({ people: ["acc_a"], characters: ["chr_c"], names: ["Ada", "Chief"] }), { on: 2, who: "Ada and Chief" });
  assert.deepEqual(onCallWho({ people: ["a", "b", "c"], names: ["Ada", "Sam", "Jo"] }), { on: 3, who: "Ada, Sam and Jo" });
  assert.deepEqual(onCallWho({ people: ["a", "b", "c", "d"], names: ["Ada", "Sam", "Jo", "Lu"] }), { on: 4, who: "Ada, Sam and 2 more" });
  // A server before names: only how many.
  assert.deepEqual(onCallWho({ people: ["a", "b"] }), { on: 2, who: "2 people" });
  assert.deepEqual(onCallWho({ people: ["a"] }), { on: 1, who: "1 person" });
  // A name left empty counts in "more".
  assert.deepEqual(onCallWho({ people: ["a", "b"], names: ["Ada", ""] }), { on: 2, who: "Ada and 1 more" });
});

test("a call's bar shows the newest card raised for you since you joined, and how many more (Arugula #2331)", () => {
  const joined = 1_000_000;
  const item = (id, kind, since, extra = {}) => ({ id, kind, group: "asks", counts: true, title: id, from: { agent: "ses_1" }, subject: { type: "card", id, url: "" }, since, ...extra });
  const items = [
    item("prp_old", "approval", joined - 10 * 60_000),
    item("prp_joining", "approval", joined - 30_000),
    item("prp_new", "approval", joined + 5_000),
    item("todo_done", "todo", joined + 6_000, { done_at: joined + 7_000 }),
    item("ask_aaron", "board_ask", joined + 8_000, { for: "acc_aaron", counts: false }),
    item("pr_review", "review_requested", joined + 9_000),
  ];
  assert.deepEqual(waitingCard(items, "acc_jake", joined), { item: items[2], more: 1 }, "the newest; one raised as you joined counts, an older one doesn't");
  assert.equal(waitingCard(items.slice(3), "acc_jake", joined), null, "done, someone else's, or not a card");
  assert.equal(waitingCard([], "acc_jake", joined), null);
});
