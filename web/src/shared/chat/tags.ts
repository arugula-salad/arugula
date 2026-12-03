// Tags in the agents' rooms (Arugula #1522): `@channel`, `@here`, `@cos`
// and `@<board>`, resolved by id rather than by text. Who a post reached is
// its mention statuses' (./mention-status, Arugula #1560). No page state,
// so `scripts/chat-tags.test.mjs` runs it without a browser.
//
// The wire here is #1522's (its server half is Arugula #1536): a post
// sends `tags` beside its text, and a message comes back with its `tags`.
// Without them, its tags are matched by today's names.

import type { ChatMessage, ChatPost } from "../proto";

/** One tag in a post, as written (`text`, without the `@`) and as meant. A
 * board's is its id, so a rename keeps it. A chief of staff's is a role of
 * an account (Arugula #1653): `@cos` the poster's, `@jake/cos` with Jake's
 * `account`, never a machine's. */
export type ChatTag =
  | { kind: "channel" | "here"; text: string }
  | { kind: "cos"; text: string; account?: string }
  | { kind: "board"; board: string; text: string };

export type TaggedMessage = ChatMessage & { tags?: ChatTag[] };
export type TaggedPost = ChatPost & { tags?: ChatTag[] };

/** A board as a tag names it. */
export interface TagBoard {
  id: string;
  title: string;
  lead: boolean;
}

/** Which tags a room offers: #agents' and a board channel's all of them;
 * any other room (a team channel, a DM, the staff room, an issue's or a
 * PR's thread) `@cos` (Arugula #1653) and its projects' boards (Arugula
 * #1582). */
export type RoomTags = "agents" | "board" | "room";

/** What the `@` list offers in an agents' room, `typed` being what follows
 * the `@` so far: @channel, @here, @cos, then a board's lead each. */
export interface TagOption {
  tag: ChatTag;
  note: string;
}

export function tagOptions(room: RoomTags, boards: TagBoard[], typed: string): TagOption[] {
  const t = typed.toLowerCase();
  const leads = boards.map((b) => ({ tag: { kind: "board" as const, board: b.id, text: b.title }, note: b.lead ? "its lead" : "no lead yet" }));
  const cos: TagOption = { tag: { kind: "cos", text: "cos" }, note: "your chief of staff" };
  const all: TagOption[] = room === "room" ? [cos, ...leads] : [
    { tag: { kind: "channel", text: "channel" }, note: room === "agents" ? "every agent here" : "the lead and every worker" },
    { tag: { kind: "here", text: "here" }, note: room === "agents" ? "the active ones" : "its active workers" },
    cos,
    ...leads,
  ];
  return all.filter((o) => o.tag.text.toLowerCase().startsWith(t) || o.tag.text.toLowerCase().split(/\s+/).some((w) => w.startsWith(t)));
}

/** The tags a text has, from what the `@` list offered: each `@name` at a
 * word's start and end, the longest name first ("@A2P" isn't "@A"). */
export function tagsIn(text: string, options: TagOption[]): ChatTag[] {
  const out: ChatTag[] = [];
  const names = [...options].sort((a, b) => b.tag.text.length - a.tag.text.length);
  const lower = text.toLowerCase();
  const taken: [number, number][] = [];
  for (const o of names) {
    const want = `@${o.tag.text.toLowerCase()}`;
    for (let i = lower.indexOf(want); i >= 0; i = lower.indexOf(want, i + 1)) {
      const end = i + want.length;
      if (i > 0 && /\w/.test(text[i - 1]!)) continue;
      if (end < text.length && /\w/.test(text[end]!)) continue;
      if (taken.some(([a, b]) => i < b && end > a)) continue;
      taken.push([i, end]);
      if (!out.some((t) => same(t, o.tag))) out.push(o.tag);
    }
  }
  return out;
}

const same = (a: ChatTag, b: ChatTag) =>
  a.kind === b.kind && (a.kind !== "board" || (b.kind === "board" && a.board === b.board)) && (a.kind !== "cos" || (b.kind === "cos" && a.account === b.account));

/** Another person's chief of staff as `@` offers it and a post tags it
 * (Arugula #1653): `@<their word>/cos`, by their account. */
export function cosTag(token: string, account: string): ChatTag {
  return { kind: "cos", text: `${token}/cos`, account };
}

/** "Jake's chief of staff": a chief of staff by its person's first name. */
export function cosName(name: string): string {
  const first = name.trim().split(/\s+/)[0] || "Someone";
  return `${first}'s chief of staff`;
}

/** A tag at the start of `from` (which starts with `@`): the message's own
 * tags first (a board's drawn with its name now, another person's chief of
 * staff as "Jake's chief of staff"), else today's names. `len` is how much
 * of `from` it is. */
export function tagAt(
  from: string,
  tags: ChatTag[],
  title: (board: string) => string | undefined,
  person: (account: string) => string | undefined = () => undefined,
): { len: number; kind: ChatTag["kind"]; name: string } | null {
  const lower = from.toLowerCase();
  const fits = (text: string) => lower.startsWith(`@${text.toLowerCase()}`) && !/[\w/]/.test(from[text.length + 1] ?? "");
  const found = [...tags].sort((a, b) => b.text.length - a.text.length).find((t) => fits(t.text));
  if (!found) return null;
  const name = found.kind === "board" ? (title(found.board) ?? found.text) : found.kind === "cos" && found.account ? cosName(person(found.account) ?? found.text.split("/")[0]!) : found.text;
  return { len: found.text.length + 1, kind: found.kind, name };
}

/** What `@word/session` may be read as (Arugula #1653), when no tag of the
 * message's says: `person` the name of the room's person whose word it is,
 * `machine` the room's agent whose handle `word` is (its owner's name with
 * it), and `lead` the board a machine's session leads ("Design lift"). */
export interface RoleLookup {
  machine: (word: string) => { machine: string; owner_name: string } | undefined;
  person: (word: string) => string | undefined;
  lead: (machine: string, session: string) => string | undefined;
}

/** A chief of staff's session as its slug reads: the handle `cos`, or its
 * name's (`chief-of-staff-prj-…`). */
const CHIEF_SLUG = /^(?:cos|chief-of-staff(?:-[\p{L}\p{N}-]*)?)$/u;

/** An `@person/cos` or `@machine/session` at the start of `from` drawn as
 * the role it names (Arugula #1653): `@jake/cos` as "Jake's chief of
 * staff", an old `@dust/cos` or `@dust/chief-of-staff-prj-…` as "Aaron's
 * chief of staff", a lead's session as "Design lift lead". A person's word
 * wins over a machine called the same, as control reads it. Null for any
 * other session, which stays a machine's chip. Display only. */
export function roleAt(from: string, find: RoleLookup): { len: number; kind: "cos" | "lead"; name: string } | null {
  const m = /^@([\p{L}\p{N}_.-]+)\/([\p{L}\p{N}_.-]+)/u.exec(from);
  if (!m) return null;
  const word = m[1]!.replace(/[.-]+$/, "").toLowerCase();
  const session = m[2]!.replace(/[.-]+$/, "").toLowerCase();
  if (!word || !session || m[1]!.length !== word.length) return null;
  const len = 1 + m[1]!.length + 1 + session.length;
  const person = session === "cos" ? find.person(word) : undefined;
  if (person) return { len, kind: "cos", name: cosName(person) };
  const machine = find.machine(word);
  if (machine) {
    if (CHIEF_SLUG.test(session)) return { len, kind: "cos", name: cosName(machine.owner_name) };
    const board = find.lead(machine.machine, session);
    return board ? { len, kind: "lead", name: `${board} lead` } : null;
  }
  return null;
}

/** The line under the composer: who a post here reaches. */
export function composerLine(room: Exclude<RoomTags, "room">, reply: boolean): string {
  if (reply) return "Replies reach whoever the post reached";
  return room === "agents" ? "Every lead gets this, no tag needed" : "Its lead gets this · @here adds active workers";
}

/** Under the `@` list: the delivery rule, in #agents. */
export const TAG_RULE = "In #agents, a post from you or the chief of staff reaches every lead, unless it names a chief of staff or a session. A lead's post reaches only the leads it tags.";
