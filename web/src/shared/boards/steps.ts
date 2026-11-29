// The Steps chart's arithmetic (Arugula #1614): the old sequence chart
// (#763, #786, #824) brought back in the new brand. Each phase (the board's
// group) is a band; each linked row a line with a bar in its column; a link
// between two rows an arrow; the rows nothing links to a strip under the
// band. Columns, the chain and the links come from the board view as the
// platform works them out (`step`, `place`, `chain`, `relations` and a
// stacked PR's `after` mark), so nothing here is stored. Plain functions,
// for the view and its tests (scripts/boards.test.mjs).

import type { BoardGroup, BoardRow, BoardView } from "../proto";
import { pointerLabel, sections } from "./text.ts";

/** What an arrow says: `blocks` and `before` are the row's links, `after` a PR stacked on another row's PR. */
export type StepLinkKind = "blocks" | "before" | "after";

/** One arrow, from the row that comes first to the row that waits. */
export interface StepLink {
  from: string;
  to: string;
  kind: StepLinkKind;
  /** Both ends are next to each other on the longest open chain. */
  chain: boolean;
  /** The row it comes from is done: what the other waited on is met. */
  met: boolean;
}

/** A linked row's line: its bar's column, and what it waits on in words (the arrows' text). */
export interface StepLine {
  row: BoardRow;
  col: number;
  chain: boolean;
  done: boolean;
  /** Filled (ready, or working) or outlined (it waits on an open row). */
  waiting: boolean;
  /** `blocked by #7`, `after #12`, one per link into the row, open ones first. */
  waits: string[];
}

/** One band of the chart. */
export interface StepPhase {
  key: string;
  group: BoardGroup | null;
  lines: StepLine[];
  /** Open rows with no link to another row on the chart: the strip under the band. */
  loose: BoardRow[];
  open: number;
  done: number;
}

export interface StepChart {
  phases: StepPhase[];
  links: StepLink[];
  /** How many columns: the highest step, or place with done rows shown. */
  cols: number;
  /** The longest open chain's rows, first to last, as labels. */
  chain: string[];
}

/** A pointer's id, which a relation's `item` names the other end by. */
const itemOf = (r: BoardRow): string | null => (r.pointer.kind === "issue" || r.pointer.kind === "forge_item" ? r.pointer.id : null);

/** The PR numbers a row holds (its item, or a PR attached as work), with their repo. */
function prNumbers(r: BoardRow): { number: number; repo?: string }[] {
  const all = [{ p: r.pointer, live: r.live }, ...r.attachments.filter((a) => a.role === "work").map((a) => ({ p: a.pointer, live: a.live }))];
  return all.flatMap(({ p, live }) => (p.kind === "forge_item" && live?.kind === "pr" && live.number !== undefined ? [{ number: live.number, repo: live.repo ?? undefined }] : []));
}

/** Every arrow between `rows`, each once: a `blocks` or `before` relation the row has out, and a stacked PR's `after` mark, from the row that holds the PR below it. */
export function stepLinks(rows: BoardRow[], chain: string[] = []): StepLink[] {
  const byItem = new Map(rows.flatMap((r) => (itemOf(r) ? [[itemOf(r)!, r] as const] : [])));
  const done = new Set(rows.filter((r) => r.lane === "done").map((r) => r.id));
  const next = new Map(chain.slice(0, -1).map((id, i) => [id, chain[i + 1]]));
  const out = new Map<string, StepLink>();
  const add = (from: string, to: string, kind: StepLinkKind) => {
    if (from === to || out.has(`${from}>${to}`)) return;
    out.set(`${from}>${to}`, { from, to, kind, chain: next.get(from) === to, met: done.has(from) });
  };
  for (const r of rows) {
    for (const rel of r.relations ?? []) {
      if (rel.kind !== "blocks" && rel.kind !== "before") continue;
      const other = rel.item ? byItem.get(rel.item) : undefined;
      if (!other) continue;
      if (rel.direction === "out") add(r.id, other.id, rel.kind);
      else add(other.id, r.id, rel.kind);
    }
    for (const m of r.marks ?? []) {
      if (m.kind !== "after") continue;
      const below = rows.find((o) => o.id !== r.id && prNumbers(o).some((p) => p.number === m.number && (!m.repo || !p.repo || p.repo === m.repo)));
      if (below) add(below.id, r.id, "after");
    }
  }
  return [...out.values()];
}

/** What a link into a row says of the row it comes from. */
export function waitWords(l: StepLink, from: BoardRow): string {
  const label = pointerLabel(from.pointer, from.live);
  return `${l.kind === "blocks" ? "blocked by" : "after"} ${label}${l.met ? " (done)" : ""}`;
}

/** The chart: the board's phases in order, each with its linked rows as lines (by column, then the board's own order) and the rest as its strip. `done` shows the done rows, in their place, so finishing work doesn't move a bar. */
export function stepChart(view: Pick<BoardView, "zones" | "groups" | "chain">, opts: { done: boolean; rows?: BoardRow[] }): StepChart {
  const all = view.zones.flatMap((z) => z.rows);
  const keep = new Set((opts.rows ?? all).map((r) => r.id));
  const shown = all.filter((r) => keep.has(r.id) && (opts.done || r.lane !== "done") && (r.step !== undefined || r.place !== undefined || itemOf(r) !== null));
  const chain = view.chain ?? [];
  const links = stepLinks(shown, chain);
  const by = new Map(shown.map((r) => [r.id, r]));
  const linked = new Set(links.flatMap((l) => [l.from, l.to]));
  const onChain = new Set(chain);
  const col = (r: BoardRow) => Math.max(1, (opts.done ? r.place : r.step) ?? r.place ?? 1);
  const phases: StepPhase[] = [];
  for (const sec of sections(view)) {
    const rows = sec.lanes.flatMap((z) => z.rows).filter((r) => by.has(r.id));
    // The board's own order inside a group (`order`), so a bar's line doesn't jump when its lane changes.
    const ordered = rows.slice().sort((a, b) => all.indexOf(a) - all.indexOf(b));
    const lines = ordered
      .filter((r) => linked.has(r.id))
      .map((r): StepLine => {
        const into = links.filter((l) => l.to === r.id).sort((a, b) => Number(a.met) - Number(b.met));
        return { row: r, col: col(r), chain: onChain.has(r.id), done: r.lane === "done", waiting: r.lane === "next" && into.some((l) => !l.met), waits: into.map((l) => waitWords(l, by.get(l.from)!)) };
      })
      .sort((a, b) => a.col - b.col);
    // A done row nothing links to says nothing on the chart: it's counted in the band's heading only.
    const loose = ordered.filter((r) => !linked.has(r.id) && r.lane !== "done");
    if (!lines.length && !loose.length) continue;
    phases.push({ key: sec.group?.id ?? "none", group: sec.group, lines, loose, open: rows.filter((r) => r.lane !== "done").length, done: rows.filter((r) => r.lane === "done").length });
  }
  const cols = Math.max(1, ...phases.flatMap((p) => p.lines.map((l) => l.col)));
  return { phases, links, cols, chain: chain.flatMap((id) => (by.has(id) ? [pointerLabel(by.get(id)!.pointer, by.get(id)!.live)] : [])) };
}

/** The links of `row`, both ways: what a hovered or tapped line draws. */
export function linksOf(row: string, links: StepLink[]): StepLink[] {
  return links.filter((l) => l.from === row || l.to === row);
}

/** Below this width (CSS pixels) the chart is narrow: a pane beside chat or a Doc. Its title column shrinks and done rows start hidden. */
export const NARROW = 520;
