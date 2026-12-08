// A call's summary in words (Arugula #1923): its heading and its
// buttons, apart from the card (`./call-summary`) so the node tests read
// them.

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
