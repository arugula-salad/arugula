// A call's summary in words (Arugula #1923): its heading, its buttons
// and its receipts, apart from the card (`./call-summary`) so the node
// tests read them.

import type { CallProposal, ChatCallSummary } from "../proto";

/** How long the call ran, in words: "under a minute", "14 min", "1 h 5 min". */
export function callLength(s: Pick<ChatCallSummary, "started_at" | "ended_at">): string {
  const min = Math.round(Math.max(0, s.ended_at - s.started_at) / 60_000);
  if (min < 1) return "under a minute";
  if (min < 60) return `${min} min`;
  return `${Math.floor(min / 60)} h${min % 60 ? ` ${min % 60} min` : ""}`;
}

/** The summary's heading line: "Call summary · 14 min · Ada, Bo". */
export function summaryHeading(s: ChatCallSummary): string {
  return ["Call summary", callLength(s), s.people.join(", ")].filter(Boolean).join(" · ");
}

/** What a proposal's make button says. */
export function makeLabel(p: CallProposal): string {
  return p.kind === "ask" ? "Make this ask" : "Make this issue";
}

/** What a proposal that was there already says (Arugula #2060): done
 * during the call, or found when someone clicked Make. "Filed as #2058",
 * "Asked on #2057"; null when it wasn't. */
export function alreadyLine(p: Pick<CallProposal, "kind" | "done">): string | null {
  const d = p.done;
  if (!d?.already || !d.made || !d.item) return null;
  return `${p.kind === "ask" ? "Asked on" : "Filed as"} ${d.item}`;
}
