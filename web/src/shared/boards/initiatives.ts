// A phone's Boards tab, initiatives first (Arugula #2117, B1): Arugula has
// no level above a board, so an initiative is a board with a goal (an epic,
// in board_write's words), a Plane epic's board among them. Each says what
// needs you on it, how many and the first, and folds open to its urgent
// rows (Doing, Review, blocked). The boards with no goal are Other boards,
// and the closed ones Done, each one folded line. iPhone's and Android's
// Boards tab group and order them the same way (Boards.swift, Boards.kt).

import type { BoardRow, BoardView, ProjectBoard } from "../proto.ts";
import { isCard, needsDot, pointerLabel } from "./text.ts";

/** Why a row not done is urgent, the most urgent first: it needs you (as
 * the board's own Needs you counts it, `needsDot`), it's in review,
 * something open blocks it, or it's being done. */
export type RowNeed = "needs" | "review" | "blocked" | "doing";
const ORDER: RowNeed[] = ["needs", "review", "blocked", "doing"];

/** The word an urgent row says of itself. */
export const NEED_WORD: Record<RowNeed, string> = {
  needs: "needs you",
  review: "in review",
  blocked: "blocked",
  doing: "doing",
};

/** An urgent row of a board. */
export interface Urgent {
  row: BoardRow;
  need: RowNeed;
}

/** A board on the tab: how many of its rows need you and how many are
 * blocked, its urgent rows (most urgent first, then the one that moved
 * last), the first that needs you, and when it or a row last changed.
 * `read` is false while its rows aren't known: it counts nothing yet. */
export interface Initiative {
  board: ProjectBoard;
  needs: number;
  blocked: number;
  urgent: Urgent[];
  top: Urgent | null;
  last: number;
  read: boolean;
}

/** A board is an initiative when it has a goal, or follows a Plane epic. */
export const isInitiative = (b: Pick<ProjectBoard, "goal" | "source">): boolean => !!b.goal.trim() || !!b.source;

const blocked = (r: BoardRow) => r.lane !== "done" && (r.marks ?? []).some((m) => m.kind === "blocked_by");

/** How a row stands, as `RowNeed`; null when it's done or nothing urgent. */
export function rowNeed(r: BoardRow): RowNeed | null {
  if (r.lane === "done") return null;
  if (needsDot(r)) return "needs";
  if (r.lane === "review") return "review";
  if (blocked(r)) return "blocked";
  if (r.lane === "doing") return "doing";
  return null;
}

/** A row's words: `#983 · Its title`. */
export function rowWords(r: BoardRow): string {
  const label = pointerLabel(r.pointer, r.live);
  const title = isCard(r.live) ? r.live.title : (r.note.split("\n").find((l) => l.trim()) ?? "");
  return [label, title].filter(Boolean).join(" · ") || "A card";
}

/** `b` as the tab shows it, from its view when that's been read. */
export function initiativeOf(b: ProjectBoard, v: Pick<BoardView, "zones"> | undefined): Initiative {
  const rows = v ? v.zones.flatMap((z) => z.rows) : [];
  const urgent = rows
    .flatMap((row): Urgent[] => {
      const need = rowNeed(row);
      return need ? [{ row, need }] : [];
    })
    .sort((a, c) => ORDER.indexOf(a.need) - ORDER.indexOf(c.need) || c.row.updated_at - a.row.updated_at);
  const needs = urgent.filter((u) => u.need === "needs");
  return {
    board: b,
    needs: needs.length,
    blocked: rows.filter(blocked).length,
    urgent,
    top: needs[0] ?? null,
    last: Math.max(b.updated_at, ...rows.map((r) => r.updated_at)),
    read: !!v,
  };
}

/** What needs you first, then the most recent activity, then by title. */
export function byNeed(a: Initiative, b: Initiative): number {
  return Number(b.needs > 0) - Number(a.needs > 0) || b.last - a.last || a.board.title.localeCompare(b.board.title);
}

/** The tab's three groups: the open initiatives and the open boards with no
 * goal, each in `byNeed`'s order, and the closed boards, the last closed
 * first. `views` are the open boards' (none while they're read). */
export function boardsTab(list: ProjectBoard[], views: Pick<BoardView, "board" | "zones">[] | null): { initiatives: Initiative[]; others: Initiative[]; done: ProjectBoard[] } {
  const byId = new Map((views ?? []).map((v) => [v.board.id, v] as const));
  const open = list.filter((b) => b.closed_at == null).map((b) => initiativeOf(b, byId.get(b.id)));
  return {
    initiatives: open.filter((i) => isInitiative(i.board)).sort(byNeed),
    others: open.filter((i) => !isInitiative(i.board)).sort(byNeed),
    done: list.filter((b) => b.closed_at != null).sort((a, b) => (b.closed_at ?? 0) - (a.closed_at ?? 0)),
  };
}

/** What a board's line says: `2 need you`, then how many are blocked; `quiet` for none. */
export function initiativeSays(i: Pick<Initiative, "needs" | "blocked">): string {
  const says = [i.needs && `${i.needs} need${i.needs === 1 ? "s" : ""} you`, i.blocked && `${i.blocked} blocked`].filter(Boolean);
  return says.length ? says.join(" · ") : "quiet";
}
