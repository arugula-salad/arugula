// A chat card's words for what Needs you lists (Arugula #2192): which
// messages are asks, and an approval's or a to-do's `Need`, so its card in
// chat is a `NeedRow` saying what Needs you's row says. One record: the
// card and the row answer the same ask, so answering either clears both.
// Kept apart from the cards so `node --experimental-strip-types` tests it.

import type { ChatAsk, ChatMessage, ChatProposal } from "../proto";
import type { Need, NeedOption } from "../kit/need-row";

/** What an ask's message asks of, if it's one: `repo`, a session's id
 * (`ses_…`), a proposal's (`prp_…`), or a board's ask (`ask_…`, whose
 * message carries the ask's link and draws as its card). */
export function askOfMessage(m: Pick<ChatMessage, "author" | "via">): string | null {
  const v = m.via ?? "";
  if (m.author || !v.startsWith("ask:")) return null;
  const of = v.slice("ask:".length);
  return of === "repo" || of.startsWith("ses_") || of.startsWith("prp_") || of.startsWith("ask_") ? of : null;
}

/** "3:41 PM". */
export const clock = (ms: number) => new Date(ms).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });

export type ProposalAction = "start" | "close" | "run_board" | "dismiss_asks" | "todo";

/** A proposal's action, as its card draws it: anything unknown is a start. */
export function proposalAction(p: Pick<ChatProposal, "action">): ProposalAction {
  return p.action === "close" || p.action === "run_board" || p.action === "dismiss_asks" || p.action === "todo" ? p.action : "start";
}

/** What an agent a card starts can't do (Arugula #2354): it has no
 * Claude in Chrome (#1854), so it hands browser steps to its person. */
export const NO_BROWSER = "No browser: it can't use your Chrome, so it hands any browser steps to you.";

/** An open start's or task's line that its agent has no browser; none for
 * any other card. Phones say it too (ProposalRead's `noBrowser`). */
export function noBrowser(p: Pick<ChatProposal, "action" | "state">): string | null {
  return p.state === "open" && proposalAction(p) === "start" && p.action !== "guided_findings" ? NO_BROWSER : null;
}

const plural = (n: number, one: string) => (n === 1 ? `1 ${one}` : `${n} ${one}s`);

/** What it asks, as the row's title: "Start an agent on #12". */
export function proposalTitle(a: Pick<ChatAsk, "question" | "proposal">): string {
  const p = a.proposal!;
  switch (proposalAction(p)) {
    case "todo":
      return p.todo?.what || a.question;
    case "close":
      return `Stop ${plural(p.sessions.length, "session")}`;
    case "run_board":
      return `Lead ${p.run?.board_title || p.run?.board || "a board"}`;
    case "dismiss_asks":
      return `Dismiss ${plural(p.asks?.length ?? 0, "ask")} from Needs you`;
    default: {
      const i = p.issue;
      return i ? `Start an agent on ${i.ident ?? `#${i.number}`}` : "Start an agent";
    }
  }
}

/** Who it's from: the chief of staff proposes; a to-do from a machine's
 * agent names the agent, after its issue when it has one ("#12 · Claude"),
 * which is all its record says of it; one with no agent is the chief of
 * staff's. */
export function proposalSource(p: ChatProposal): string {
  if (proposalAction(p) !== "todo") return "Chief of staff";
  const agent = p.todo?.conversation?.agent;
  const who = agent ? agent.charAt(0).toUpperCase() + agent.slice(1) : "Chief of staff";
  const on = p.issue ? (p.issue.ident ?? `#${p.issue.number}`) : "";
  return on ? `${on} · ${who}` : who;
}

/** What Approve says while it's sent. */
const SENDING: Record<string, string> = { close: "Stopping…", dismiss_asks: "Dismissing…" };

/** An open approval's or to-do's row (Arugula #2192): its title, who it's
 * from, its why, a to-do's how, and its answers: Approve (the default) and
 * Deny, or the to-do's choices. `busy` is the choice being sent: its
 * button says so, and every answer waits. Someone else's waits on them. */
export function proposalNeed(a: ChatAsk, busy: string | null): Need {
  const p = a.proposal!;
  const action = proposalAction(p);
  const todo = action === "todo";
  const choices = todo ? (a.choices.length ? a.choices : ["Done", "Can't"]) : ["Approve", "Deny"];
  const options: NeedOption[] = choices.map((c) => ({
    id: c,
    label: busy === c && !todo && c === "Approve" ? (SENDING[action] ?? "Starting…") : c,
    busy: busy === c,
    data: todo ? { "data-todo-answer": c } : c === "Approve" ? { "data-proposal-approve": "" } : c === "Deny" ? { "data-proposal-deny": "" } : undefined,
  }));
  return {
    kind: todo ? "todo" : "approval",
    title: proposalTitle(a),
    source: proposalSource(p),
    from: { name: proposalSource(p) },
    for: a.mine ? "you" : a.asker_name || "its person",
    why: p.why || undefined,
    how: todo ? p.todo?.how || undefined : undefined,
    answer: { via: todo ? "todo" : "card", options },
    age: "",
  };
}

/** A board ask's card leads with where it's from: "Launch · #12". */
export function boardAskSource(board: string, issue: number | null | undefined): string {
  return issue ? `${board} · #${issue}` : board;
}

/** A board ask's card offers Open on its board, except in the board's own
 * channel: a room about (whose `target` is) the board. */
export const opensBoard = (about: string | null | undefined, board: string) => about !== board;
