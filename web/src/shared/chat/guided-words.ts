// A guided session's words and sums for its pane (Arugula #2241): the one
// clock, the time on the current step against its budget, each step's mark
// and word (never colour alone), what's still to run at the end, and the
// log kept whole as moves and live reads add to it. No page here, so
// web/scripts/chat-guided.test.mjs runs it in node.

import type { EntryKind, GuidedCardRef, GuidedEntry, GuidedSession, GuidedStep, StepState } from "../proto.gen";

/** A step's state as a mark and a word: the list never says it in colour
 * alone. */
export const STATE_MARK: Record<StepState, { mark: string; word: string }> = {
  open: { mark: "○", word: "open" },
  passed: { mark: "✓", word: "passed" },
  snagged: { mark: "✕", word: "snag" },
  skipped: { mark: "↷", word: "skipped" },
};

/** `ms` as the clock reads: `4:07`, or `1:02:07` past an hour. */
export function clockWords(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const ss = String(s % 60).padStart(2, "0");
  return h ? `${h}:${String(m).padStart(2, "0")}:${ss}` : `${m}:${ss}`;
}

/** The clock: from its start to now, or to its end once it ended. */
export function clockOf(s: Pick<GuidedSession, "started_at" | "ended_at">, now: number): number {
  return (s.ended_at ?? now) - s.started_at;
}

/** How long the current step has been current: since the last entry that
 * made it so (`started` or `moved` to it), to now or the end. */
export function onStepFor(s: GuidedSession, now: number): number {
  if (!s.current) return 0;
  let since = s.started_at;
  for (const e of s.log) if ((e.kind === "moved" || e.kind === "started") && e.step === s.current) since = e.at;
  return Math.max(0, (s.ended_at ?? now) - since);
}

/** The time on the step against its budget: "0:42 on this step", or
 * "2:10 of 2:00 · over" once past it. */
export function budgetWords(step: GuidedStep | undefined, onStep: number): { words: string; over: boolean } {
  const on = clockWords(onStep);
  if (!step?.budget) return { words: `${on} on this step`, over: false };
  const over = onStep > step.budget * 1000;
  return { words: `${on} of ${clockWords(step.budget * 1000)}${over ? " · over budget" : ""}`, over };
}

/** The log with `more` in it: by seq, each once, a newer copy winning. */
export function withEntries(log: readonly GuidedEntry[], more: readonly GuidedEntry[]): GuidedEntry[] {
  if (!more.length) return log as GuidedEntry[];
  const by = new Map(log.map((e) => [e.seq, e]));
  for (const e of more) by.set(e.seq, e);
  return [...by.values()].sort((a, b) => a.seq - b.seq);
}

/** The seq the log is whole up to: a read `after` it fills a gap a move's
 * own entries left (another's move landed between). */
export function wholeTo(log: readonly GuidedEntry[]): number {
  let n = 0;
  for (const e of log) {
    if (e.seq !== n + 1) break;
    n = e.seq;
  }
  return n;
}

/** The steps still to run, in order: skipped first-class, as the end
 * offers them again, then the open ones. */
export function stillToRun(s: Pick<GuidedSession, "steps">): GuidedStep[] {
  const skipped = s.steps.filter((x) => x.state === "skipped");
  const open = s.steps.filter((x) => x.state === "open");
  return [...skipped, ...open];
}

/** Whether the script is at its end: past the last step, or on it with
 * every step marked but the ones skipped. */
export function atEnd(s: Pick<GuidedSession, "steps" | "current">): boolean {
  if (!s.current) return true;
  return s.steps.every((x) => x.state !== "open");
}

/** "7 passed · 2 snags · 1 skipped · 3 to run", leaving out the noughts. */
export function tallyWords(s: { steps: readonly Pick<GuidedStep, "state">[] }): string {
  const n = (st: StepState) => s.steps.filter((x) => x.state === st).length;
  const parts: string[] = [];
  const passed = n("passed");
  const snags = n("snagged");
  const skipped = n("skipped");
  const open = n("open");
  if (passed) parts.push(`${passed} passed`);
  if (snags) parts.push(`${snags} ${snags === 1 ? "snag" : "snags"}`);
  if (skipped) parts.push(`${skipped} skipped`);
  if (open) parts.push(`${open} to run`);
  return parts.join(" · ") || "No steps";
}

/** What an ended guided session's card waits on, a few words (Arugula
 * #2243): "3 rows to file", then once answered "Rows filed" or "No rows
 * filed". */
export function cardWords(c: Pick<GuidedCardRef, "rows" | "state">): string {
  if (c.state === "approved") return "Rows filed";
  if (c.state === "denied" || c.rows === 0) return "No rows filed";
  if (c.state === "failed") return "Rows not filed: see its card";
  return c.rows === 1 ? "1 row to file" : `${c.rows} rows to file`;
}

/** The log lines the pane shows: what was said and marked, not the moves
 * (the step list says where it is). */
const SHOWN: ReadonlySet<EntryKind> = new Set<EntryKind>(["passed", "snagged", "skipped", "reopened", "note", "question", "answer", "recording", "ended"]);

/** An entry as the log reads: its kind's word and its text. */
export function entryWords(e: GuidedEntry): string {
  const said = e.text.trim();
  switch (e.kind) {
    case "passed":
      return said ? `Passed: ${said}` : "Passed";
    case "snagged":
      return said ? `Snag: ${said}` : "Snag";
    case "skipped":
      return said ? `Skipped: ${said}` : "Skipped: offered again at the end";
    case "reopened":
      return "Opened again";
    case "recording":
      return "Screen recording started: each snag and note gets a clip of it";
    case "ended":
      return "Ended";
    default:
      return said;
  }
}

/** Who an entry is from, as the log says it (Arugula #2258): who said it
 * on the call when it's known, else who made the move. */
export const saidBy = (e: Pick<GuidedEntry, "by" | "speaker">): string => (e.speaker ?? e.by).name;

/** The newest `n` lines worth showing, oldest first. */
export function shownLog(log: readonly GuidedEntry[], n: number): GuidedEntry[] {
  return log.filter((e) => SHOWN.has(e.kind)).slice(-n);
}

/** Where the current step is in the script, from 1. */
export function placeOf(s: Pick<GuidedSession, "steps" | "current">): number {
  return s.steps.findIndex((x) => x.id === s.current) + 1;
}

/** A step's Markdown as one plain line, for the call bar: no `**`, `_`,
 * backticks or links' brackets. */
export function plainWords(md: string): string {
  return md
    .replace(/\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/[*_`]+/g, "")
    .replace(/\s+/g, " ")
    .trim();
}

/** What control's answer to a read of a room's guided session means:
 * - `session`: one, running or the last;
 * - `none`: the room never had one (cloud's 404, with its words);
 * - `unsupported`: control has no guided sessions yet. That's a bare 404
 *   or a 405 (no such route), or a 200 that isn't one. The bar then shows
 *   nothing of them, and no error;
 * - `failed`: anything else, in control's words. */
export type GuidedAnswer =
  | { kind: "session"; session: GuidedSession }
  | { kind: "none" }
  | { kind: "unsupported" }
  | { kind: "failed"; words: string };

export function guidedAnswer(status: number, body: unknown): GuidedAnswer {
  const b = (body && typeof body === "object" ? body : {}) as Partial<GuidedSession> & { error?: unknown };
  const said = typeof b.error === "string" && b.error ? b.error : "";
  if (status >= 200 && status < 300)
    return typeof b.id === "string" && b.id.startsWith("gds_") && Array.isArray(b.steps) && Array.isArray(b.log) ? { kind: "session", session: b as GuidedSession } : { kind: "unsupported" };
  if (status === 405 || status === 501 || (status === 404 && !said)) return { kind: "unsupported" };
  if (status === 404) return { kind: "none" };
  return { kind: "failed", words: said || `HTTP ${status}` };
}

/** Whether the desktop app's recording of guided session `id` (Arugula
 * #2261) is done: the session ended, another took its place on the room,
 * or the call it started on was hung up (`onCall`: it started on one). A
 * reconnecting call isn't hung up. */
export function screenDone(
  s: Pick<GuidedSession, "id" | "ended_at"> | null,
  id: string,
  call: { room: string; phase: string } | null,
  room: string,
  onCall: boolean,
): boolean {
  if (s && (s.id !== id || s.ended_at != null)) return true;
  return onCall && (!call || call.room !== room || call.phase === "ended");
}

/** The pane's line when the app's recording didn't start (Arugula #2261):
 * `denied` is macOS's Screen Recording, off for Arugula; anything else is
 * the recorder's own words. */
export function screenFailedWords(why: string): string {
  return why === "denied"
    ? "macOS hasn't let Arugula record the screen. Turn on Arugula in System Settings › Privacy & Security › Screen & System Audio Recording, then try again, or record with ⌘⇧5 and pick this Mac."
    : `The screen recording didn't start: ${why}`;
}
