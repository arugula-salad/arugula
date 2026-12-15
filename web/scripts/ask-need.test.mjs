// Chat's cards for what Needs you lists (Arugula #2192): an approval's or a
// to-do's row, a board ask's source and its Open, and which messages draw
// as an ask. Run with `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { askOfMessage, boardAskSource, opensBoard, proposalNeed, proposalTitle, takenOf } from "../src/shared/chat/ask-need.ts";

const proposal = (over = {}) => ({
  id: "prp_1",
  action: "start",
  by_session: "ses_cos",
  issue: { id: "iss_12", number: 12, title: "Fix the installer" },
  repo: "acme/app",
  prompt: null,
  sessions: [],
  why: "Nobody works on it.",
  state: "open",
  answered_by_name: null,
  outcome: null,
  started: null,
  asks: [],
  ...over,
});
const ask = (p, over = {}) => ({ room: "dm_cos", seq: 2, parent: null, kind: "proposal", asker: "acct_a", asker_name: "Sam", question: "", choices: ["Approve", "Deny"], open: true, mine: true, session: null, proposal: p, ...over });

test("an approval is a row from the chief of staff: its why, Approve first, then Deny", () => {
  const n = proposalNeed(ask(proposal()), null);
  assert.equal(n.kind, "approval");
  assert.equal(n.title, "Start an agent on #12");
  assert.equal(n.source, "Chief of staff");
  assert.equal(n.for, "you");
  assert.equal(n.why, "Nobody works on it.");
  assert.equal(n.how, undefined);
  assert.deepEqual(
    n.answer.options.map((o) => [o.label, o.busy, Object.keys(o.data)]),
    [
      ["Approve", false, ["data-proposal-approve"]],
      ["Deny", false, ["data-proposal-deny"]],
    ],
  );
});

test("while Approve is sent it says what it does, and it's busy", () => {
  assert.deepEqual(proposalNeed(ask(proposal()), "Approve").answer.options.map((o) => [o.label, o.busy]), [["Starting…", true], ["Deny", false]]);
  assert.equal(proposalNeed(ask(proposal({ action: "close" })), "Approve").answer.options[0].label, "Stopping…");
  assert.equal(proposalNeed(ask(proposal({ action: "dismiss_asks" })), "Approve").answer.options[0].label, "Dismissing…");
});

test("each action's title", () => {
  const sessions = [{ id: "ses_a", title: "a", state: "done" }];
  assert.equal(proposalTitle(ask(proposal({ action: "close", sessions }))), "Stop 1 session");
  assert.equal(proposalTitle(ask(proposal({ action: "dismiss_asks", asks: [{}, {}] }))), "Dismiss 2 asks from Needs you");
  assert.equal(proposalTitle(ask(proposal({ action: "run_board", run: { board: "brd_1", board_title: "Later" } }))), "Lead Later");
  assert.equal(proposalTitle(ask(proposal({ issue: { id: "x", number: 0, ident: "ENG-4", title: "t" } }))), "Start an agent on ENG-4");
  assert.equal(proposalTitle(ask(proposal({ issue: null }))), "Start an agent");
});

test("a to-do waits on its person: its what, how and choices, each its hook", () => {
  const p = proposal({ action: "todo", issue: null, why: "Only you can reach it.", todo: { what: "Swap the spool", how: "1. Open\n2. Swap", conversation: { agent: "claude", id: "c1" } } });
  const n = proposalNeed(ask(p, { choices: [] }), null);
  assert.equal(n.kind, "todo");
  assert.equal(n.title, "Swap the spool");
  assert.equal(n.source, "Claude");
  assert.equal(n.how, "1. Open\n2. Swap");
  assert.equal(n.answer.via, "todo");
  assert.deepEqual(
    n.answer.options.map((o) => [o.id, o.data["data-todo-answer"]]),
    [
      ["Done", "Done"],
      ["Can't", "Can't"],
    ],
  );
  // On its issue, the issue first.
  assert.equal(proposalNeed(ask({ ...p, issue: { id: "iss_1", number: 12, ident: null, title: "t" } }), null).source, "#12 · Claude");
  // A to-do the chief of staff left.
  assert.equal(proposalNeed(ask({ ...p, todo: { what: "x", how: "" } }), null).source, "Chief of staff");
});

test("someone else's waits on them", () => {
  assert.equal(proposalNeed(ask(proposal(), { mine: false }), null).for, "Sam");
  assert.equal(proposalNeed(ask(proposal(), { mine: false, asker_name: "" }), null).for, "its person");
});

test("a board ask leads with its board and row; Open only outside its board's channel", () => {
  assert.equal(boardAskSource("Launch", 12), "Launch · #12");
  assert.equal(boardAskSource("Launch", null), "Launch");
  // A room about the board is its channel.
  assert.equal(opensBoard("brd_launch", "brd_launch"), false);
  assert.equal(opensBoard("iss_12", "brd_launch"), true);
  assert.equal(opensBoard(null, "brd_launch"), true);
});

test("which platform messages are asks: a board ask's too", () => {
  const m = (via, author = "") => ({ author, via });
  assert.equal(askOfMessage(m("ask:repo")), "repo");
  assert.equal(askOfMessage(m("ask:ses_1")), "ses_1");
  assert.equal(askOfMessage(m("ask:prp_1")), "prp_1");
  assert.equal(askOfMessage(m("ask:ask_1")), "ask_1");
  assert.equal(askOfMessage(m("ask:other")), null);
  // Someone's own message is never an ask's.
  assert.equal(askOfMessage(m("ask:ask_1", "acct_a")), null);
  assert.equal(askOfMessage({ author: "", via: null }), null);
});

test("a taken answer's line names its board ask; anything else isn't one", () => {
  assert.equal(takenOf({ author: null, via: "ask-taken:ask_7" }), "ask_7");
  assert.equal(takenOf({ author: null, via: "system" }), null, "sent, undone or overtaken, it's a plain line");
  assert.equal(takenOf({ author: null, via: "ask:ask_7" }), null, "the ask's own message is its card");
  assert.equal(takenOf({ author: "acct_a", via: "ask-taken:ask_7" }), null, "a person's message never is");
  assert.equal(takenOf({ author: null, via: "ask-taken:ses_1" }), null);
  assert.equal(takenOf({ author: null, via: null }), null);
});
