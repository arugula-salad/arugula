// Whether a message's text names a machine's agents with an `@mention`
// (#1167). Control reports a line for every machine it routed a post to,
// including ones the poster never typed (a thread's lead, a board's session),
// and the wire doesn't say which, so the text does.

import type { ChatMentionStatus, ChatMessage, ChatRoomLead } from "../proto";
import { machineHandle } from "./agents.ts";

/** True when `text` has `@machine` or `@machine/session` for the machine
 * named `name`, either as control resolves it (`aarons-mac-mini.local`) or as
 * the machine is shown (`Aarons-Mac-mini.local`), in any case. */
export function typesMachine(text: string, name: string): boolean {
  const words = new Set([machineHandle(name), name.toLowerCase()]);
  words.delete("");
  const low = text.toLowerCase();
  for (const w of words) {
    let from = 0;
    for (;;) {
      const at = low.indexOf(`@${w}`, from);
      if (at < 0) break;
      from = at + 1;
      const before = at > 0 ? low[at - 1] : "";
      const after = low[at + 1 + w.length] ?? "";
      // Not the tail of a longer word (an address), nor the head of a longer name.
      if (/[\p{L}\p{N}_]/u.test(before) || /[\p{L}\p{N}_-]/u.test(after) || (after === "." && /[\p{L}\p{N}_]/u.test(low[at + 2 + w.length] ?? ""))) continue;
      return true;
    }
  }
  return false;
}

/** States that say a post didn't get to an agent, or waits: held, offline,
 * not delivered. */
const PROBLEMS: readonly ChatMentionStatus["state"][] = ["waiting", "queued", "silenced", "no_such_session", "offline", "mentions_off", "chain", "stopped", "dropped", "not_granted"];

/** How a status on the room's lead's machine shows (Arugula #1751,
 * https://app.arugula.io/issues/iss_c4b8ce4ced85ca3fcd92de19e1e40beb). The
 * room (a board channel, a staff room, an issue thread) tells its lead of
 * every post, so a receipt for it while on its way would be on every post:
 * one shows once it has read or answered the post, or didn't get it.
 * `other`: not the lead's machine. `named`: the post names it, by its text
 * (`@machine`, `@machine/session`) or a tag (`@cos`, `@board`), so it shows
 * as any mention; control puts the lead's `machine:<id>` in every post it
 * tells the lead of, and its status's session is the one the daemon routed
 * to, renamed or not, so neither says the post named it. `shown`: read,
 * answered or a problem. `hidden`: on its way, or the lead's own post to
 * another session on its machine (the issue thread's starter, #1678). */
export function leadRow(lead: ChatRoomLead | undefined, m: ChatMessage, s: ChatMentionStatus): "other" | "named" | "shown" | "hidden" {
  if (!lead || lead.machine !== s.machine) return "other";
  if (m.tags?.some((t) => t.kind === "cos" || t.kind === "board") || typesMachine(m.text ?? "", s.machine_name || lead.machine_name)) return "named";
  if (m.agent?.machine === lead.machine) return "hidden";
  return s.state === "read" || s.state === "answered" || PROBLEMS.includes(s.state) ? "shown" : "hidden";
}
