// A call's summary in words (Arugula #1923): its heading, its buttons
// and its receipts, apart from the card (`./call-summary`) so the node
// tests read them.

import type { CallMade, CallProject, CallProposal, ChatCallSummary, ChatRoom } from "../proto";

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

/** What a proposal's make button says: an issue names the project it
 * goes in, when control said (Arugula #2067): "Make this issue in Arugula". */
export function makeLabel(p: Pick<CallProposal, "kind">, filesIn?: CallProject | null): string {
  if (p.kind === "ask") return "Make this ask";
  return filesIn?.name ? `Make this issue in ${filesIn.name}` : "Make this issue";
}

/** Whether the reader may make a proposal (Arugula #2067): control says,
 * for each reader. From a control that didn't, an issue may be made and an
 * ask only in an issue's thread, as before. */
export function makes(p: Pick<CallProposal, "kind" | "makes">, room: Pick<ChatRoom, "kind" | "target">): boolean {
  if (p.makes != null) return p.makes;
  return p.kind !== "ask" || (room.kind === "object" && !!room.target?.startsWith("iss_"));
}

/** What a proposal that was there already says (Arugula #2060): done
 * during the call, or found when someone clicked Make. "Filed as #2058",
 * "Asked on #2057"; tracked apart from the call (#2127), "Already tracked:
 * #224"; null when it wasn't. */
export function alreadyLine(p: Pick<CallProposal, "kind" | "done">): string | null {
  const d = p.done;
  if (!d?.already || !d.made || !d.item) return null;
  if (d.tracked) return `Already tracked: ${d.item}`;
  return `${p.kind === "ask" ? "Asked on" : "Filed as"} ${d.item}`;
}

/** What a point's link says before it (Arugula #2127): a decision just
 * links where it's recorded; an open question already asked on a row
 * says "asked on", one answered "answered". */
export function pointLinkWords(section: "decided" | "questions", a: Pick<CallMade, "kind">): string {
  if (section === "decided") return "";
  return a.kind === "ask" ? "asked on: " : "answered: ";
}
