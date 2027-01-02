// The Overview's Boards as a ledger (Arugula #1607, Aaron's pick of the
// Doc's four: A, with B's expand and C's closed rule). One row per board,
// in sections: the boards you pinned whatever they're doing, those that ask
// you, those moving, the open ones with nothing moving (never folded), and
// those closed this week, dimmed, with the questions still open on them.
// A row says its lead, its phases, done of total, what's going on now and
// when it last moved; its chevron, or Space on the row, opens its goal,
// phases and live items in place. On the canvas (Arugula #2475) `j` `k`
// come down into the rows from Needs you (`boardsBelow`) and move along
// them, and `↵` on a row opens its board, whose Esc comes back. Beside an opened pane (`compact`) a row
// drops its lead and phases. A board's done count going up wins its row,
// and its bar grows and the count rolls in (kit/news.ts); reaching all of it
// wins its title and bar (kit/win.ts). A working board's bar has a sheen.
// On a phone the Overview keeps its cards (./overview.tsx).

import type { ComponentChildren } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import type { BoardRow } from "../shared/proto";
import { isCard, pointerLabel } from "../shared/boards/text";
import { Mark, type State } from "../shared/kit/state-mark";
import { play } from "../shared/kit/news";
import { win } from "../shared/kit/win";
import { ChevronIcon, IconButton, StarIcon } from "../shared/ui/icons";
import { ago, day } from "../shared/time";
import { STATE_WORD, type OvBoard, type OvCard } from "../shell/fleet-overview";
import { follow, go, pathOf } from "../platform/router";
import { control } from "../shared/controls";
import { useBindings } from "../shared/keys";
import type { Below } from "./needs";
import { names } from "../platform/links";
import { IdChip } from "../shared/kit/avatar";

/** A board closed in the last week, as its row shows it; `asks` is null until its view is read. */
export interface ClosedBoard {
  id: string;
  title: string;
  closedAt: number;
  done: number;
  total: number;
  asks: { count: number; who: string } | null;
}

/** The rows the keys move along: every board's, open or closed. */
const ROWS = "[data-ov-ledger] .ov-row[tabindex]";
const rows = () => [...document.querySelectorAll<HTMLElement>(ROWS)];
/** The row focus is in (on it, or on its pin or chevron). */
const rowAt = () => (document.activeElement?.closest?.(ROWS) as HTMLElement | null) ?? null;
const focusRow = (r: HTMLElement | undefined) => {
  r?.focus();
  r?.scrollIntoView({ block: "nearest" });
  return !!r;
};

/** The ledger under Needs you on the canvas (Arugula #2475): `j` past the last ask comes down into it, `k` from its first row goes back up. */
export const boardsBelow: Below = {
  on: () => !!rowAt(),
  atTop: () => !!rowAt() && rowAt() === rows()[0],
  enter: () => focusRow(rows()[0]),
};

/** How long a closed board stays in Boards. */
export const CLOSED_FOR_MS = 7 * 24 * 3600_000;

/** A row's words: `#983 · Its title`. */
export function rowWords(r: BoardRow): string {
  const label = pointerLabel(r.pointer, r.live);
  const title = isCard(r.live) ? r.live.title : (r.note.split("\n").find((l) => l.trim()) ?? "");
  return [label, title].filter(Boolean).join(" · ") || "A card";
}

/** A board moves while it has cards in flight or something to say. */
export const moving = (b: OvBoard) => b.doing.length + b.review.length > 0 || b.standing !== "idle";

const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

function leadWords(b: OvBoard): string {
  if (!b.lead) return "no lead";
  const s = b.lead.standing;
  return `${b.lead.session} · ${b.lead.machineName}${s === null ? " · away" : s !== "idle" && STATE_WORD[s] ? ` · ${STATE_WORD[s]}` : ""}`;
}

/** What's going on now, in one line: your question first, then the first card in flight, then someone else's question, then how much waits in Next. */
function NowLine({ b }: { b: OvBoard }) {
  const mine = b.asks.find((a) => a.mine);
  if (mine)
    return (
      <span data-standing="asks">
        {pointerLabel(mine.row.pointer, mine.row.live)} asks you: {mine.question}
      </span>
    );
  const cards = [...b.doing, ...b.review];
  const c = cards[0];
  if (c) {
    const more = cards.length - 1;
    return (
      <span>
        <span data-standing={c.row.lane === "review" ? "review" : "working"}>{c.row.lane === "review" ? "review" : "doing"}</span> {rowWords(c.row)}
        {more > 0 && <span> +{more}</span>}
      </span>
    );
  }
  const other = b.asks[0];
  if (other) return <span>{`${pointerLabel(other.row.pointer, other.row.live)} asks ${other.who || "someone"}`}</span>;
  return <span>{b.next ? `${b.next} in Next · nothing moving` : "nothing moving"}</span>;
}

/** The board's phases as ticks, one a phase, filled by what's done; one bar for a board with none. Working, its fills carry a sheen. */
function Phases({ b, working }: { b: Pick<OvBoard, "phases" | "done" | "total" | "title">; working?: boolean }) {
  const ph = b.phases.length ? b.phases : [{ title: "", done: b.done, total: b.total }];
  return (
    <span class="ov-phases" role="progressbar" aria-valuemin={0} aria-valuemax={b.total} aria-valuenow={b.done} aria-label={`${b.title}: ${b.done} of ${b.total} done`} title={b.phases.map((p) => `${p.title} · ${p.done}/${p.total}`).join("\n") || undefined}>
      {ph.map((p, i) => (
        <span key={i} class="ov-bar">
          <i class={working ? "k-sheen" : undefined} style={{ width: `${p.total ? Math.round((100 * p.done) / p.total) : 0}%` }} />
        </span>
      ))}
    </span>
  );
}

function CardLine({ c }: { c: OvCard }) {
  return (
    <div data-ov-board-line>
      <span data-standing={c.row.lane === "review" ? "review" : "working"}>{c.row.lane === "review" ? "review" : "doing"}</span> {rowWords(c.row)}
    </div>
  );
}

/** At most this many asks, and this many cards in flight, in an opened row; the rest are "+N more", on to the board. */
const MORE_ASKS = 2;
const MORE_CARDS = 4;

/** A goal without the ids written into it (`(Doc pdc_…)`, `(brd_…)`): the board itself keeps them. */
const goalWords = (goal: string) =>
  goal
    .replace(/\s*\((?:Doc\s+)?[a-z]{3}_[0-9a-f]{6,}…?\)/g, "")
    .replace(/\bDoc\s+pdc_[0-9a-f]+/g, "the Doc")
    .trim();

/** A row opened in place (#1720): its goal in two lines, a line a phase with its bar (the current one in ink, finished ones faint), then its asks and what's in flight, a line each. */
function More({ b, to }: { b: OvBoard; to: string }) {
  const cur = b.phases.findIndex((p) => p.done < p.total);
  const cards = [...b.doing, ...b.review];
  const asks = b.asks.slice(0, MORE_ASKS);
  const shown = cards.slice(0, MORE_CARDS);
  const more = b.asks.length - asks.length + cards.length - shown.length;
  return (
    <div class="ov-row-more m-meta" data-ov-board-more>
      <div class="ov-goal" data-ov-goal title={b.goal || undefined}>
        {goalWords(b.goal) || "No goal written."}
      </div>
      {b.phases.length > 0 && (
        <div class="ov-phase-list" data-ov-phases>
          {b.phases.map((p, i) => (
            <div key={i} class="ov-phase" data-ov-phase data-current={i === cur || undefined} data-done={p.done >= p.total || undefined}>
              <span>{p.title}</span>
              <span class="ov-bar">
                <i style={{ width: `${p.total ? Math.round((100 * p.done) / p.total) : 0}%` }} />
              </span>
              <span>{`${p.done}/${p.total}`}</span>
            </div>
          ))}
        </div>
      )}
      {asks.map((a) => (
        <div key={a.row.id} data-ov-board-line data-standing={a.mine ? "asks" : undefined}>
          {pointerLabel(a.row.pointer, a.row.live)} asks {a.mine ? "you" : a.who || "someone"}: {a.question}
        </div>
      ))}
      {shown.map((c) => (
        <CardLine key={c.row.id} c={c} />
      ))}
      {more > 0 && (
        <div data-ov-board-line>
          <a href={to} onClick={(e) => follow(e, to)} data-ov-board-rest>
            +{more} more
          </a>
        </div>
      )}
    </div>
  );
}

interface Props {
  project: string;
  boards: OvBoard[];
  closed: ClosedBoard[];
  /** The boards you pinned; undefined where the platform can't keep pins yet, and then nothing offers one. */
  pinned: string[] | undefined;
  pin(board: string, on: boolean): void;
  markOf(b: OvBoard): State;
  /** Still reading the boards. */
  busy: boolean;
  /** Panes are open beside it: it's narrower (its columns follow its width either way). */
  compact?: boolean;
  now?: number;
}

/** Each board's done count since the last draw: one that went up wins. */
function useBoardWins(boards: OvBoard[]) {
  const was = useRef(new Map<string, number>());
  useEffect(() => {
    for (const b of boards) {
      const before = was.current.get(b.id);
      if (before === undefined || b.done <= before) continue;
      const row = document.querySelector(`.ov-ledger [data-ov-board="${CSS.escape(b.id)}"]`);
      play(row?.querySelector("[data-ov-board-count]"), "roll");
      if (b.total > 0 && b.done >= b.total) win([row?.querySelector("[data-ov-board-title]"), row?.querySelector(".ov-phases")], "finished");
      else win(row, "board");
    }
    was.current = new Map(boards.map((b) => [b.id, b.done]));
  }, [boards]);
}

export function BoardsLedger({ project, boards, closed, pinned, pin, markOf, busy, compact, now = Date.now() }: Props) {
  const [open, setOpen] = useState<ReadonlySet<string>>(new Set());
  const toggle = (id: string) => setOpen((s) => (s.has(id) ? new Set([...s].filter((x) => x !== id)) : new Set([...s, id])));
  const pins = new Set(pinned ?? []);
  const isPinned = (id: string) => pins.has(id);
  const byLast = (a: { last: number }, b: { last: number }) => b.last - a.last;
  const free = boards.filter((b) => !isPinned(b.id));
  const asksYou = free.filter((b) => b.asks.some((a) => a.mine));
  const moved = free.filter((b) => !asksYou.includes(b) && moving(b));
  const still = free.filter((b) => !asksYou.includes(b) && !moving(b)).sort(byLast);
  const pinnedOpen = boards.filter((b) => isPinned(b.id));
  const pinnedClosed = closed.filter((c) => isPinned(c.id));
  const closedFree = closed.filter((c) => !isPinned(c.id)).sort((a, b) => b.closedAt - a.closedAt);
  useBoardWins(boards);
  // Along the rows, and into a board: Needs you's `j` `k` while focus isn't here.
  const along = (by: number) => {
    const all = rows();
    const at = all.indexOf(rowAt()!);
    focusRow(all[Math.max(0, Math.min(all.length - 1, at + by))]);
  };
  useBindings(
    [
      { ...control("ov.board-next"), when: () => !!rowAt(), run: () => along(1) },
      { ...control("ov.board-prev"), when: () => !!rowAt() && rowAt() !== rows()[0], run: () => along(-1) },
      {
        ...control("ov.board-open"),
        // On the row itself: its link and buttons take Enter as theirs.
        when: () => !!document.activeElement?.matches(ROWS),
        run: () => go(pathOf({ page: "board", project, board: (document.activeElement as HTMLElement).dataset.ovBoard! }, names)),
      },
    ],
    [project],
  );

  // Without pins the cell stays, so the columns line up.
  const pinButton = (id: string, title: string) =>
    !pinned ? (
      <span />
    ) : (
      <IconButton class="ov-pin" aria-pressed={isPinned(id)} label={`${isPinned(id) ? "Unpin" : "Pin"} ${title}`} title={isPinned(id) ? "Pinned: it stays in view. Unpin" : "Pin: keep it in view"} data-ov-pin={id} onClick={() => pin(id, !isPinned(id))}>
        <StarIcon on={isPinned(id)} size="xs" />
      </IconButton>
    );

  const row = (b: OvBoard) => {
    const to = pathOf({ page: "board", project, board: b.id }, names);
    const expanded = open.has(b.id);
    const mine = b.asks.some((a) => a.mine);
    return (
      <div
        key={b.id}
        role="listitem"
        class="ov-row"
        data-ov-board={b.id}
        data-ov-standing={b.standing}
        data-asks={mine || undefined}
        data-expanded={expanded || undefined}
        tabIndex={0}
        aria-expanded={expanded}
        onKeyDown={(e) => {
          // Space on the row itself (not its link or buttons) opens it in place; Enter opens its board (ov.board-open).
          if (e.target !== e.currentTarget || e.key !== " ") return;
          e.preventDefault();
          toggle(b.id);
        }}
      >
        <div class="ov-row-line">
          {pinButton(b.id, b.title)}
          <a class="ov-board-title" href={to} onClick={(e) => follow(e, to)} data-ov-board-title>
            <Mark state={mine ? "asks" : markOf(b)} />
            <IdChip id={b.id} />
            <span>{b.title}</span>
          </a>
          {!compact && (
            <span class="ov-lead m-meta" data-ov-board-lead>
              {leadWords(b)}
            </span>
          )}
          {!compact && <Phases b={b} working={b.standing === "working"} />}
          <span class="ov-count m-meta" data-ov-board-count>
            {b.total ? `${b.done}/${b.total}` : "–"}
          </span>
          <span class="ov-now m-meta" data-ov-board-says>
            <NowLine b={b} />
          </span>
          <span class="ov-ago m-meta" data-ov-board-last title={new Date(b.last).toLocaleString()}>
            {ago(b.last, now)}
          </span>
          <IconButton class="ov-expand" aria-expanded={expanded} label={`More about ${b.title}`} data-ov-expand onClick={() => toggle(b.id)}>
            <ChevronIcon dir={expanded ? "down" : "right"} size="xs" />
          </IconButton>
        </div>
        {expanded && <More b={b} to={to} />}
      </div>
    );
  };

  const closedRow = (c: ClosedBoard) => {
    const to = pathOf({ page: "board", project, board: c.id }, names);
    return (
      <div key={c.id} role="listitem" class="ov-row" data-ov-board={c.id} data-closed tabIndex={0}>
        <div class="ov-row-line">
          {pinButton(c.id, c.title)}
          <a class="ov-board-title" href={to} onClick={(e) => follow(e, to)} data-ov-board-title>
            <Mark state="done" />
            <IdChip id={c.id} />
            <span>{c.title}</span>
          </a>
          {!compact && <span />}
          {!compact && <Phases b={{ phases: [], done: c.done, total: c.total, title: c.title }} />}
          <span class="ov-count m-meta" data-ov-board-count>
            {c.total ? `${c.done}/${c.total}` : "–"}
          </span>
          <span class="ov-now m-meta" data-ov-board-says>
            closed {day(c.closedAt, now)}
            {c.asks && c.asks.count > 0 && (
              <span data-standing="asks" data-ov-closed-asks>
                {" "}
                · {plural(c.asks.count, "question")} still open{c.asks.who ? ` for ${c.asks.who}` : ""}
              </span>
            )}
          </span>
          <span class="ov-ago m-meta">{ago(c.closedAt, now)}</span>
          <span />
        </div>
      </div>
    );
  };

  const section = (key: string, title: string, items: ComponentChildren[], note?: string) =>
    items.length > 0 && (
      <section class="ov-section" data-ov-section={key} aria-label={title}>
        <h3 class="m-meta">
          {title} <span class="m-meta">{items.length}</span>
          {note && <span class="m-meta"> {note}</span>}
        </h3>
        <div role="list">{items}</div>
      </section>
    );

  return (
    <div class="ov-ledger" data-ov-boards data-ov-ledger data-compact={compact ? "" : undefined} aria-busy={busy || undefined}>
      {section("pinned", "Pinned", [...pinnedOpen.map(row), ...pinnedClosed.map(closedRow)])}
      {section("asks", "Asks you", asksYou.map(row))}
      {section("moving", "Moving", moved.map(row))}
      {section("still", "Not moving", still.map(row))}
      {section("closed", "Closed this week", closedFree.map(closedRow))}
    </div>
  );
}
