// What a guided session's card says (Arugula #2243), and what its Approve
// sends: kept apart from the card so it's tested without a page.

import type { GuidedCard, GuidedFile, GuidedMark, GuidedRow, GuidedStepTime, GuidedSummary } from "../proto";

/** `ms` as a clock: `3:07`, or `1:02:07` past an hour. */
export function clock(ms: number): string {
  const s = Math.floor(ms / 1000);
  const h = Math.floor(s / 3600);
  const m = Math.floor(s / 60) % 60;
  const ss = String(s % 60).padStart(2, "0");
  return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${ss}` : `${m}:${ss}`;
}

/** "3 passed · 2 snagged · 1 skipped · 4 not run", leaving out what's 0. */
export function tally(s: GuidedSummary): string {
  const parts = (
    [
      [s.passed, "passed"],
      [s.snagged, "snagged"],
      [s.skipped, "skipped"],
      [s.not_run, "not run"],
    ] as const
  )
    .filter(([n]) => n > 0)
    .map(([n, w]) => `${n} ${w}`);
  return parts.length ? parts.join(" · ") : "No steps";
}

/** "Took 5:00 of 3:00", or "Took 5:00" with no budget. */
export function tookWords(s: GuidedSummary): string {
  return s.budget_ms != null ? `Took ${clock(s.took_ms)} of ${clock(s.budget_ms)}` : `Took ${clock(s.took_ms)}`;
}

/** A step's line in the summary: its state's word and its time against its budget. */
export function stepTime(st: GuidedStepTime): string {
  const word = st.state === "open" ? "not run" : st.state;
  if (st.state === "open" && st.spent_ms === 0) return word;
  const took = st.budget_ms != null ? `${clock(st.spent_ms)} of ${clock(st.budget_ms)}` : clock(st.spent_ms);
  return `${word} · ${took}${over(st) ? ", over" : ""}`;
}

export const over = (st: GuidedStepTime) => st.budget_ms != null && st.spent_ms > st.budget_ms;

/** "1:30 in the recording", or "1:30 and 3:10 into the guided session". */
export function whenWords(marks: readonly GuidedMark[]): string {
  if (!marks.length) return "";
  const clocks = marks.map((m) => clock(m.offset_ms));
  const list = clocks.length === 1 ? clocks[0]! : `${clocks.slice(0, -1).join(", ")} and ${clocks[clocks.length - 1]}`;
  return marks.every((m) => m.in_recording) ? `${list} in the recording` : `${list} into the guided session`;
}

/** What a row is, a word: a snag or a note. */
export const rowKind = (r: GuidedRow) => (r.kind === "snagged" ? "snag" : "note");

/** One row as the person has it on the card: kept or not, edited, and
 * what's merged into it. */
export interface RowDraft {
  id: string;
  keep: boolean;
  title: string;
  words: string;
  done_when: string;
  /** Rows folded into this one. */
  merged: string[];
}

export const draftsOf = (c: GuidedCard): RowDraft[] => c.rows.map((r) => ({ id: r.id, keep: true, title: r.title, words: r.words, done_when: r.done_when, merged: [] }));

/** Fold row `id` into the kept row above it: its marks join that row's,
 * and its words follow that row's. Nothing when there's none above. */
export function mergeUp(drafts: readonly RowDraft[], id: string): RowDraft[] {
  const i = drafts.findIndex((d) => d.id === id);
  const at = drafts.slice(0, Math.max(i, 0)).findLastIndex((d) => d.keep);
  if (i < 1 || at < 0) return [...drafts];
  const from = drafts[i]!;
  const into = drafts[at]!;
  const words = [into.words, from.words].filter((w) => w.trim()).join("\n\n");
  return drafts.flatMap((d, n) => (n === i ? [] : n === at ? [{ ...into, words, merged: [...into.merged, from.id, ...from.merged] }] : [d]));
}

/** The rows that will be filed. */
export const kept = (drafts: readonly RowDraft[]) => drafts.filter((d) => d.keep);

/** Approve's body for the card as the person left it: none when nothing
 * changed (every row, as proposed, on the card's board). */
export function fileOf(c: GuidedCard, drafts: readonly RowDraft[], board: string | null): GuidedFile | undefined {
  const same = drafts.length === c.rows.length && drafts.every((d, i) => {
    const r = c.rows[i]!;
    return d.keep && d.id === r.id && !d.merged.length && d.title === r.title && d.words === r.words && d.done_when === r.done_when;
  });
  const boardChanged = board != null && board !== (c.board?.id ?? null);
  if (same && !boardChanged) return undefined;
  const rows = same
    ? undefined
    : kept(drafts).map((d) => {
        const r = c.rows.find((x) => x.id === d.id)!;
        return {
          id: d.id,
          ...(d.title !== r.title ? { title: d.title } : {}),
          ...(d.words !== r.words ? { words: d.words } : {}),
          ...(d.done_when !== r.done_when ? { done_when: d.done_when } : {}),
          ...(d.merged.length ? { merged: d.merged } : {}),
        };
      });
  return { ...(boardChanged ? { board: board! } : {}), ...(rows ? { rows } : {}) };
}

/** The Approve button's words: "File 3 rows on Onboarding". */
export function fileLabel(n: number, board: string | null | undefined): string {
  const rows = n === 1 ? "1 row" : `${n} rows`;
  return board ? `File ${rows} on ${board}` : `File ${rows}`;
}

/** The card's answered line: what was filed where, or that nothing was. */
export function filedWords(c: GuidedCard, state: string): string {
  const made = c.rows.filter((r) => r.filed?.number != null);
  const failed = c.rows.filter((r) => r.filed?.error);
  const on = c.filed_on?.title ?? c.board?.title;
  if (state === "denied") return "Not filed: the summary is on its issue";
  if (!made.length && !failed.length) return "Nothing filed";
  const filed = `Filed ${made.length === 1 ? "1 row" : `${made.length} rows`}${on ? ` on ${on}` : ""}`;
  return failed.length ? `${filed}; ${failed.length} not filed` : filed;
}
