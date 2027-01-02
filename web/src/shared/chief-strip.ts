// The chief of staff's strip at the top of a work section's agent column
// (One layout, Arugula #2466; Doc pdc_890db0d03e973e15d14c5cde9f33fa4e,
// principles 3 and 4), its pure parts: the line it shows (its newest post
// in the staff room, one line of plain text) and its badge (its own asks
// that wait on you). The strip itself is the platform's
// (platform/chief-strip.tsx), reached through `PlatformApi.ChiefStrip`.

import type { ChatMessage, InboxItem } from "./proto.gen.ts";
import { chiefProject } from "./chief-of-staff.ts";

/** What the strip says of it: its newest post's first line, and the post's number. */
export interface ChiefLine {
  seq: number;
  text: string;
}

/** The chief of staff's newest line in its staff room: the newest post by
 * an agent (the room is one person and their own agents), as plain text,
 * its first line that says something; null before it has said anything. */
export function chiefLine(messages: readonly ChatMessage[] | undefined): ChiefLine | null {
  for (let i = (messages?.length ?? 0) - 1; i >= 0; i--) {
    const m = messages![i]!;
    if (!m.agent || m.deleted) continue;
    const text = firstProse(m.text);
    if (text) return { seq: m.seq, text };
  }
  return null;
}

/** A post's first line of prose: outside a fence (a chart, a drawing, code),
 * with its Markdown marks taken off (a heading's #, a list's -, emphasis). */
function firstProse(md: string): string {
  let fenced = false;
  for (const raw of md.split("\n")) {
    if (/^\s*(```|~~~)/.test(raw)) {
      fenced = !fenced;
      continue;
    }
    if (fenced) continue;
    const line = raw
      .replace(/^\s*(#+|>|[-*+]|\d+\.)\s+/, "")
      .replace(/!\[([^\]]*)\]\([^)]*\)/g, "$1")
      .replace(/\[([^\]]*)\]\([^)]*\)/g, "$1")
      .replace(/(\*\*|__|`)/g, "")
      .trim();
    if (line) return line;
  }
  return "";
}

/** Whether an Inbox item is `project`'s chief of staff's own ask. */
export function fromChief(i: InboxItem, project: string): boolean {
  const { name, agent } = i.from;
  if (chiefProject(agent) === project || chiefProject(name) === project) return true;
  // Named as people read it ("Chief of staff · Arugula"): by its subject's project.
  return !!name?.startsWith("Chief of staff") && i.subject.project === project;
}

/** How many of the chief of staff's asks wait on `me`: the strip's badge. */
export function chiefAsks(items: readonly InboxItem[] | undefined, project: string, me: string | null | undefined): number {
  return (items ?? []).filter((i) => i.counts && !i.done_at && (!i.for || !me || i.for === me) && fromChief(i, project)).length;
}
