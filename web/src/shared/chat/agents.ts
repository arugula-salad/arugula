// Agents in chat (M197): how a message an agent wrote is labelled, and the
// line a room shows when an agent grant reaches it. Plain functions, for
// ./room and the search results, and their tests
// (scripts/agents.test.mjs).

import type { ChatMessage, ChatRoomAgent } from "../proto";
import { agentOf, ciWriter } from "../agent-label.ts";
import { cosName, cosTag, type ChatTag } from "./tags.ts";

/** A line the platform wrote in a room (#122: a grant let agents in), not
 * a person: no author, and `via` says so. Drawn as a note, not a message. */
export function isSystemLine(m: ChatMessage): boolean {
  return m.via === "system" && !m.author;
}

/** An agent's log line (Arugula #2091: the chief of staff's "Done alone"):
 * `via` `system` under its author and agent. Drawn as a system line, under
 * the agent's name, and never unread. */
export function isLogLine(m: ChatMessage): boolean {
  return m.via === "system" && !!m.author && !!m.agent;
}

/** Whether `m` is drawn apart from the messages around it, as a line:
 * what happened (#119), the platform's (#122) or an agent's log line, a
 * board ask's typed answer while it's held (`ask-taken:`, Arugula #2192),
 * or a call's item (Arugula #2219). A message after one starts its own run. */
export function lineApart(m: ChatMessage): boolean {
  return !!m.system || m.via === "system" || !!m.via?.startsWith("ask-taken:") || !!m.call;
}

/** A system line's text, its Markdown links (`→ [#108](/issues/iss_…)`)
 * apart (Arugula #2091): a link only to a page of ours (`/…`) or to
 * `http(s)`; any other stays as written. */
export function lineParts(text: string): ({ text: string } | { link: string; href: string })[] {
  const out: ({ text: string } | { link: string; href: string })[] = [];
  let at = 0;
  for (const m of text.matchAll(/\[([^\]\n]+)\]\(([^)\s]+)\)/g)) {
    const href = m[2];
    if (!/^(\/(?!\/)|https?:\/\/[^\s/])/i.test(href)) continue;
    if (m.index > at) out.push({ text: text.slice(at, m.index) });
    out.push({ link: m[1], href });
    at = m.index + m[0].length;
  }
  if (at < text.length) out.push({ text: text.slice(at) });
  return out;
}

/** A message Arugula itself wrote (control's `via` `arugula`, no author: a
 * taken row #765, a closed session #1691, a cleared ask #1870, shared
 * characters #1931; or `guided`: a guided session's summary #2243 and its
 * recording's clips #2244): drawn as a message, Arugula's, with its mark,
 * never as a deleted account's (Arugula #2049). */
export function isArugulaLine(m: ChatMessage): boolean {
  return (m.via === "arugula" || m.via === "guided") && !m.author;
}

/** The GitHub login of a comment brought in from GitHub (M205: an issue
 * opened there, whose comments cross): no author, `via` `github:<login>`.
 * Null for any other message. */
export function githubLogin(m: ChatMessage): string | null {
  return !m.author && m.via?.startsWith("github:") ? m.via.slice("github:".length) || "someone" : null;
}

/** What CI wrote (native #774): no author, `via` `ci:<source>`. Its
 * name, "chant CI", or null for any other message. */
export function ciName(m: ChatMessage): string | null {
  return !m.author && m.via?.startsWith("ci:") && m.via.length > 3 ? ciWriter(m.via.slice(3)) : null;
}

/** What a channel's webhook posted (Arugula iss_ac4da877095b74a5a21af8f9fbd70acb):
 * no author, `via` `webhook:<id>`, and the name it was posted under in
 * `name`, or "a webhook" with none; null for any other message. */
export function webhookName(m: ChatMessage): string | null {
  return !m.author && m.via?.startsWith("webhook:") ? m.name || "a webhook" : null;
}

/** Who wrote a message, as it's shown: its author's name, or "<owner>'s
 * agent on <machine>" for one an agent wrote (M197), everywhere it shows. */
export function authorLabel(m: ChatMessage): string {
  if (isSystemLine(m) || isArugulaLine(m)) return "Arugula";
  const gh = githubLogin(m);
  if (gh) return gh;
  const ci = ciName(m);
  if (ci) return ci;
  const hook = webhookName(m);
  if (hook) return hook;
  // What an agent session said in its thread (Arugula #215): the session's.
  if (!m.author && m.via?.startsWith("said:ses_")) return `Agent session ${m.via.slice("said:ses_".length, "said:ses_".length + 8)}`;
  const name = m.author ? m.name || "someone" : "a deleted account";
  return m.agent ? `${agentOf(name)} on ${m.agent.machine_name || "a machine that left"}` : name;
}

/** "a, b and c". */
function listed(names: string[]): string {
  return names.length < 2 ? (names[0] ?? "") : `${names.slice(0, -1).join(", ")} and ${names.at(-1)}`;
}

/** What a grant's powers let an agent do in a room. */
const DOES: [string, string][] = [
  ["threads.read", "read"],
  ["threads.post", "post"],
  ["issues.write", "edit this issue"],
];

/** What a room says of the agents a grant lets in (M197): one line per
 * owner and what theirs may do, "Jake's agents on geek can read and post
 * here". */
export function agentLines(agents: ChatRoomAgent[]): string[] {
  const by = new Map<string, { owner: string; machines: string[]; what: string }>();
  for (const a of agents) {
    const what = listed(DOES.filter(([p]) => a.powers.includes(p)).map(([, w]) => w));
    if (!what) continue;
    const key = `${a.owner}\n${what}`;
    const had = by.get(key) ?? { owner: a.owner_name || "Someone", machines: [], what };
    had.machines.push(a.machine_name || a.machine);
    by.set(key, had);
  }
  return [...by.values()].map((g) => `${g.owner}'s agents on ${listed(g.machines)} can ${g.what} here`);
}


/** One owner's machines in a room and what their agents may do there, for
 * the header chip's popover (#122). */
export interface AgentOwner {
  owner: string;
  name: string;
  machines: { machine: string; name: string; does: string }[];
}

/** Who reaches a room, by owner then machine, nothing left out: a machine
 * whose grant gives no power the room names still shows, with "nothing
 * here", so no agent that can read a room is hidden from its people. */
export function agentOwners(agents: ChatRoomAgent[]): AgentOwner[] {
  const by = new Map<string, AgentOwner>();
  for (const a of agents) {
    const g = by.get(a.owner) ?? { owner: a.owner, name: a.owner_name || "Someone", machines: [] };
    g.machines.push({
      machine: a.machine,
      name: a.machine_name || a.machine,
      does: listed(DOES.filter(([p]) => a.powers.includes(p)).map(([, w]) => w)) || "nothing here",
    });
    by.set(a.owner, g);
  }
  const out = [...by.values()].sort((x, y) => x.name.localeCompare(y.name));
  for (const g of out) g.machines.sort((x, y) => x.name.localeCompare(y.name));
  return out;
}

/** The chip's words: "3 machines' agents". */
export function chipLabel(agents: ChatRoomAgent[]): string {
  const n = new Set(agents.map((a) => a.machine)).size;
  return `${n} ${n === 1 ? "machine's" : "machines'"} agents`;
}

/** A session's name as `@machine/session` spells it (#429): lowercase, each
 * run of anything but letters and digits one `-`, none at the ends. The
 * daemon matches by this rule (agent_mentions.rs `slug`), so they agree. */
export function sessionSlug(name: string): string {
  return name.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, "-").replace(/^-+|-+$/g, "");
}

/** A machine `@` offers (#428), or one of its recent sessions. */
export interface MachineMention {
  /** What goes after the `@`: the machine's name as a word
   * ([`machineHandle`]), as control resolves it, or `<machine>/<session slug>`. */
  token: string;
  machine: string;
  /** The machine's name, or the session's. */
  name: string;
  /** With a session: the machine it's under. */
  session?: boolean;
}

/** The word `@machine` names a machine by (control-wire `machine::handle`,
 * #500): its name lowercased, each run of anything but letters, digits, `_`,
 * `-` and `.` one dash, none at either end. The hostname
 * `Aarons-Mac-mini.local` is `aarons-mac-mini.local`; "My Mini" is `my-mini`. */
export function machineHandle(name: string): string {
  return name
    .toLowerCase()
    .replace(/[^\p{L}\p{N}_.]+/gu, "-")
    .replace(/^[.-]+|[.-]+$/g, "");
}

/** What control's `@` can name (platform chat.rs `at_words`): letters,
 * digits, `_`, `-` and `.`, not ending in `-` or `.`. */
const MENTIONABLE_WORD = /^[\p{L}\p{N}_.-]*[\p{L}\p{N}_]$/u;

/** How `@` shows a session control offers: `cos`, the handle that follows
 * its owner's chief of staff (Arugula #1515), by what it is. */
function shownSession(name: string): string {
  return name === "cos" ? "Chief of staff" : name;
}

/** The machines a mention reaches in a room (control says: `mentionable`),
 * for `@`. `typed` is what follows the `@`: nothing offers none (Arugula
 * #1653: no machine prefixes among the defaults), `geek` the machines it
 * starts the name of, `geek/` and `geek/ux` that machine and its recent
 * sessions. A machine is offered by its current name only. */
export function machineMentions(agents: ChatRoomAgent[], typed: string): MachineMention[] {
  const q = typed.toLowerCase();
  const slash = q.indexOf("/");
  const out: MachineMention[] = [];
  const seen = new Set<string>();
  for (const a of agents) {
    const token = machineHandle(a.machine_name);
    if (!a.mentionable || !token || !MENTIONABLE_WORD.test(token) || seen.has(token)) continue;
    seen.add(token);
    const mine = a.sessions.map((s) => ({ name: shownSession(s), slug: sessionSlug(s) })).filter((s, i, all) => s.slug && all.findIndex((t) => t.slug === s.slug) === i);
    if (slash >= 0) {
      if (token !== q.slice(0, slash)) continue;
      const tail = q.slice(slash + 1);
      const shown = mine.filter((s) => s.slug.startsWith(tail));
      if (shown.length) out.push({ token, machine: a.machine, name: a.machine_name }, ...shown.map((s) => ({ token: `${token}/${s.slug}`, machine: a.machine, name: s.name, session: true })));
    } else if (q && (token.startsWith(q) || a.machine_name.toLowerCase().startsWith(q))) {
      out.push({ token, machine: a.machine, name: a.machine_name });
    }
  }
  return out;
}

/** Another person's chief of staff, as `@` offers it beside them (Arugula
 * #1653). */
export interface CosMention {
  /** Its person's account: the tag goes by it. */
  account: string;
  /** What goes after the `@`: `<their word>/cos`. */
  token: string;
  /** The tag a post that names it sends. */
  tag: ChatTag;
  /** "Jake's chief of staff". */
  name: string;
  /** The machine it runs on now: only for its dot (asleep or not). */
  machine: string;
}

/** The room's people who have a chief of staff in its project, each with
 * the machine it runs on now (control lists `cos` first among a machine's
 * sessions while it leads its owner's staff room, asleep or not), for `@`
 * to offer right after them. By account, never by machine. */
export function cosMentions(people: { token: string; name: string; who: string }[], agents: ChatRoomAgent[]): CosMention[] {
  const out: CosMention[] = [];
  for (const p of people) {
    const a = agents.find((x) => x.owner === p.who && x.mentionable && x.sessions[0] === "cos");
    const tag = cosTag(p.token, p.who);
    if (a) out.push({ account: p.who, token: tag.text, tag, name: cosName(p.name), machine: a.machine });
  }
  return out;
}
