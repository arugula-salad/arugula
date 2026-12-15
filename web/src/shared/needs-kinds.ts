// Needs you by kind (Arugula #2113, H1): the phone Home's card says how many
// need you, then a chip a kind with its count (none for a kind with nothing),
// each opening Needs you at that kind; and how many open boards have a row
// blocked, which opens Boards. Needs you's own count and order stay its
// own (app/needs); this only sorts its rows into kinds. iPhone's and
// Android's Home count the same kinds.

import type { BoardView, InboxItem } from "./proto";
import type { Tone } from "./ui/state-chip";

/** A kind of what needs you, as a chip says it. */
export type NeedKind = "asks" | "approvals" | "reviews" | "todos";

/** Each kind's chip, in the card's order: its word for one and for many, and its tone. */
export const NEED_KINDS: { kind: NeedKind; one: string; many: string; tone: Tone }[] = [
  { kind: "asks", one: "ask", many: "asks", tone: "accent" },
  { kind: "approvals", one: "approval", many: "approvals", tone: "warn" },
  { kind: "reviews", one: "review", many: "reviews", tone: "info" },
  { kind: "todos", one: "to-do", many: "to-dos", tone: "muted" },
];

/** The kind an Inbox item's chip counts it under: an agent's or a board's ask, a permission, anything else that asks, is an ask. */
export function needKindOf(kind: InboxItem["kind"]): NeedKind {
  if (kind === "approval" || kind === "deploy_approval") return "approvals";
  if (kind === "review_request") return "reviews";
  if (kind === "todo") return "todos";
  return "asks";
}

/** The chips' counts, in `NEED_KINDS`' order, leaving out a kind with none. */
export function needCounts(items: Pick<InboxItem, "kind">[]): { kind: NeedKind; n: number }[] {
  return NEED_KINDS.map(({ kind }) => ({ kind, n: items.filter((i) => needKindOf(i.kind) === kind).length })).filter((c) => c.n > 0);
}

/** A chip's words: "1 ask", "3 asks". */
export function needWords(kind: NeedKind, n: number): string {
  const k = NEED_KINDS.find((x) => x.kind === kind)!;
  return `${n} ${n === 1 ? k.one : k.many}`;
}

/** How many open boards have a row not yet done that something open blocks (its `blocked_by` mark). */
export function blockedBoards(views: Pick<BoardView, "board" | "zones">[]): number {
  return views.filter((v) => !v.board.closed_at && v.zones.some((z) => z.rows.some((r) => r.lane !== "done" && (r.marks ?? []).some((m) => m.kind === "blocked_by")))).length;
}
