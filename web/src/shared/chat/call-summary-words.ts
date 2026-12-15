// A call's summary in words (Arugula #1923): its heading, its buttons
// and its receipts, apart from the card (`./call-summary`) so the node
// tests read them.

import type { CallItemLink, CallMade, CallProject, CallProposal, ChatCall, ChatCallSummary, ChatRoom, ChatRoomCall } from "../proto";
import { onCallWho } from "./call-people.ts";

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
 * goes in, when control said (Arugula #2067): "Make this issue in Arugula".
 * A to-do (#2133) goes in the reader's own Needs you. */
export function makeLabel(p: Pick<CallProposal, "kind">, filesIn?: CallProject | null): string {
  if (p.kind === "ask") return "Make this ask";
  if (p.kind === "todo") return "Add to my to-dos";
  return filesIn?.name ? `Make this issue in ${filesIn.name}` : "Make this issue";
}

/** Whether the reader may make a proposal (Arugula #2067): control says,
 * for each reader. From a control that didn't, an issue may be made and an
 * ask only in an issue's thread, as before. */
export function makes(p: Pick<CallProposal, "kind" | "makes">, room: Pick<ChatRoom, "kind" | "target">): boolean {
  if (p.makes != null) return p.makes;
  if (p.kind === "todo") return false;
  return p.kind !== "ask" || (room.kind === "object" && !!room.target?.startsWith("iss_"));
}

/** What a proposal that was there already says (Arugula #2060): done
 * during the call, or found when someone clicked Make. "Filed as #2058",
 * "Asked on #2057"; tracked apart from the call (#2127), "Already tracked:
 * #224", or "Already tracked: #2099, #2108, #2110" for work several cover
 * between them (#2248); a to-do its person has open already (#2133),
 * "Already a to-do"; done by a post in the room while the call ran
 * (#2150), "Done in this room"; null when it wasn't. */
export function alreadyLine(p: Pick<CallProposal, "kind" | "done">): string | null {
  const words = alreadyWords(p);
  return words && `${words}${alreadyItems(p).map((l) => l.item).join(", ")}`;
}

/** What `alreadyLine` says before its items ("Already tracked: "), or
 * all of it when it names none. */
export function alreadyWords(p: Pick<CallProposal, "kind" | "done">): string | null {
  const d = p.done;
  if (p.kind === "todo" && d?.already && d.made) return "Already a to-do";
  if (byPost(d)) return "Done in this room";
  if (!d?.already || !d.made || !d.item) return null;
  if (d.tracked) return "Already tracked: ";
  return `${p.kind === "ask" ? "Asked on" : "Filed as"} `;
}

/** The items a proposal that was there already links (Arugula #2248): its
 * `item`, then the others that cover it with it. None for a to-do or a
 * post's mark. */
export function alreadyItems(p: Pick<CallProposal, "kind" | "done">): CallItemLink[] {
  const d = p.done;
  if (p.kind === "todo" || byPost(d) || !d?.already || !d.made || !d.item) return [];
  return [{ item: d.item, url: d.url }, ...(d.also ?? [])];
}

/** Done only by a post in the room while the call ran (Arugula #2150):
 * the model's judgment, not an item's match, so the reader may still make
 * it anyway, where control says they may. */
export function byPost(d: CallProposal["done"]): boolean {
  return !!d && d.already === true && d.made && d.seq != null && !d.item;
}

/** What a to-do proposal says once made (Arugula #2133): "Added to your
 * to-dos" for its person, "Added to Ada's to-dos" for anyone else. */
export function todoReceipt(p: Pick<CallProposal, "kind" | "done" | "who">, mine: boolean): string | null {
  if (p.kind !== "todo" || !p.done?.made || p.done.already) return null;
  if (mine) return "Added to your to-dos";
  const name = p.done.name || p.who;
  return name ? `Added to ${name}'s to-dos` : "Added to their to-dos";
}

/** Who a proposal is for, as its row's meta says: "ask Bo", "issue",
 * "to-do for Ada". */
export function proposalMeta(p: Pick<CallProposal, "kind" | "who">): string {
  if (p.kind === "ask") return p.who ? `ask ${p.who}` : "ask";
  if (p.kind === "todo") return p.who ? `to-do for ${p.who}` : "to-do";
  return "issue";
}

/** What a point's link says before it (Arugula #2127): a decision just
 * links where it's recorded; an open question already asked on a row
 * says "asked on", one answered "answered". */
export function pointLinkWords(section: "decided" | "questions", a: Pick<CallMade, "kind">): string {
  if (section === "decided") return "";
  return a.kind === "ask" ? "asked on: " : "answered: ";
}

/** Whether a call's item (Arugula #2219) is of a call still on. */
export function callItemOn(c: Pick<ChatCall, "ended_at">): boolean {
  return c.ended_at == null;
}

/** A call's item's line (Arugula #2219), after its mark and word (live
 * or ended): "Call · Ada, Sam and 2 more" while it's on, by who's on it
 * now (the room's word, `now`; who was on it when the room has nobody);
 * "Call · 14 min · Ada and Sam" once it ended, by everyone who was. Names
 * as the room's strip and row say them (`onCallWho`, Arugula #2216). */
export function callItemHeading(c: ChatCall, now?: ChatRoomCall): string {
  const was = { people: c.people, names: c.people };
  const on = callItemOn(c);
  const { on: n, who } = onCallWho(on && now && onCallWho(now).on > 0 ? now : was);
  const parts = on ? ["Call"] : ["Call", callLength({ started_at: c.started_at, ended_at: c.ended_at ?? c.started_at })];
  return [...parts, n > 0 ? who : ""].filter(Boolean).join(" · ");
}
