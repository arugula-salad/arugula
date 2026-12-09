// What a board says (boards, step 2; lanes, aru-125): a row's glyph, a
// lane's count, a group's sections, a row's marks, an attachment's chip, a pointer's label and the id a person
// typed as a pointer. Plain functions, for the view and its tests
// (scripts/boards.test.mjs).

import type { LiveSource, BoardSource, BoardAttachment, BoardBlockState, BoardBlockWord, BoardGroup, BoardLane, BoardMark, BoardProgress, BoardLive, BoardLiveState, BoardPointer, BoardProof, BoardRow, BoardRowRelation, BoardRowSession, BoardView, BoardWorkItem, BoardZone, ProjectBoard, RelationKind, OnIssue, InboxItem, BoardAnsweredAsk, BoardAsk } from "../proto";
import type { Need } from "../kit/need-row";
import type { Tone } from "../ui/state-chip";

/** A row's lane as its glyph. A row asking for input shows `?` instead. */
export const LANE_GLYPH: Record<BoardLane, string> = {
  next: "○",
  doing: "◐",
  review: "◑",
  done: "●",
};

/** The glyph a row shows: its lane's, or `?` when it asks for input. */
export function rowGlyph(r: Pick<BoardRow, "lane" | "status">): string {
  return r.status === "needs_input" ? "?" : LANE_GLYPH[r.lane];
}

/** Whether a row needs the reader: a question that names them (asked, or raised by the board), a PR whose checks failed or that left its merge queue while open (#766), or an agent that waits for input. A stall is for the block's owner only, and reaches the reader as `ask.mine`; the amber chip says it to everyone. The row's chips say which; its title takes a dot (#903). Only what the reader may see counts: an item they can't read has no `live`. */
export function needsDot(r: Pick<BoardRow, "ask" | "live" | "attachments">): boolean {
  if (r.ask?.mine) return true;
  const trouble = (l: BoardLive | null | undefined) => l?.state === "checks_failed" || (!!l?.left_queue && isOpenPr(l));
  if (trouble(r.live) || r.attachments?.some((a) => a.role === "work" && trouble(a.live))) return true;
  return !!r.attachments?.some((a) => holdsRow(a) && a.block?.state === "needs_input");
}

/** The rows that wait on the reader, in the board's order: those [`needsDot`] marks. A row counts once, however many things in it wait. */
export function needsYou(v: Pick<BoardView, "zones">): BoardRow[] {
  return v.zones.flatMap((z) => z.rows).filter(needsDot);
}

/** The board header's count: `Needs you (2)`. */
export function needsYouLine(n: number): string {
  return `Needs you (${n})`;
}

/** What a row says while it waits on a person's answer (Arugula #764): `waiting for you` when the open ask is the reader's (#903), else `waiting on Sam`. Only an ask a person or an agent made counts; the board's own raised ask comes from a stall and waits on nobody. Null when the row waits on no one. */
export function waitingOf(r: Pick<BoardRow, "ask">): { words: string; mine: boolean } | null {
  const a = r.ask;
  if (!a || a.raised) return null;
  return a.mine ? { words: "waiting for you", mine: true } : { words: `waiting on ${a.who_name || "someone"}`, mine: false };
}

/** Whether a row has an issue or a PR as its item: only those rows are
 * counted, and only they are proven or not (a note is neither). */
export function counted(r: Pick<BoardRow, "pointer">): boolean {
  return r.pointer.kind === "issue" || r.pointer.kind === "forge_item";
}

/** What a pointer's live state says, as a tag. */
export const LIVE_LABEL: Record<BoardLiveState, string> = {
  open: "open",
  checks_running: "checks running",
  checks_failed: "checks failed",
  merged: "merged",
  closed: "closed",
  running: "running",
  succeeded: "succeeded",
  run_failed: "failed",
  other: "not run",
};

/** The mark on a Done row: how it is proven, or that it isn't yet. Null for a
 * row that isn't Done, for a note, which has nothing to prove, and for a
 * cancelled one, whose `cancelled` mark says it instead. */
export function proofMark(r: Pick<BoardRow, "lane" | "pointer" | "proof" | "marks">): { proven: boolean; words: string; title: string } | null {
  if (r.lane !== "done" || !counted(r)) return null;
  if (r.marks?.some((m) => m.kind === "cancelled")) return null;
  const p: BoardProof | undefined = r.proof;
  if (!p) return { proven: false, words: "no proof", title: "not proven yet" };
  return { proven: true, words: "Proof", title: p.by === "ci" ? "proven by CI" : "proven" };
}

/** The lanes in the order every board stacks them: the most actionable first, what waits for review right after (#479). The server sends them Next, Doing, Review, Done; the board page, the block and the swarm's board focus all order them with [`inLaneOrder`]. Four across, the board's CSS reads them Next, Doing, Review, Done instead, to match the progress bar; the DOM keeps this order. */
export const LANE_ORDER: BoardLane[] = ["doing", "review", "next", "done"];

/** A board's zones in [`LANE_ORDER`]; a zone that is no lane goes last, in the order it came. */
export function inLaneOrder<Z extends { id: string }>(zones: Z[]): Z[] {
  const at = (z: Z) => {
    const i = LANE_ORDER.findIndex((l) => z.id === `lane_${l}`);
    return i < 0 ? LANE_ORDER.length : i;
  };
  return [...zones].sort((a, b) => at(a) - at(b));
}

/** A board's sections, top to bottom: each group with the four lanes of its
 * rows, then the rows with no group (only if there are any). A board with
 * no groups is one section without a group, its lanes as they came. */
export type Section = { group: BoardGroup | null; lanes: BoardZone[] };

export function sections(v: Pick<BoardView, "zones" | "groups">): Section[] {
  const groups = v.groups ?? [];
  if (!groups.length) return [{ group: null, lanes: inLaneOrder(v.zones) }];
  const of = (keep: (r: BoardRow) => boolean): BoardZone[] => inLaneOrder(v.zones).map((z) => ({ ...z, rows: z.rows.filter(keep) }));
  const out: Section[] = groups.map((g) => ({ group: g, lanes: of((r) => r.group === g.id) }));
  const loose = of((r) => !r.group || !groups.some((g) => g.id === r.group));
  if (loose.some((z) => z.rows.length)) out.push({ group: null, lanes: loose });
  return out;
}

/** The Steps view (Arugula #1579): `rows` (the board's open rows, a find
 * narrows them) in the platform's `sequence`, as `board_read`'s Steps block
 * has them, grouped by step. */
export function stepsOf(v: Pick<BoardView, "sequence">, rows: BoardRow[]): { step: number; rows: BoardRow[] }[] {
  const by = new Map(rows.map((r) => [r.id, r]));
  const out: { step: number; rows: BoardRow[] }[] = [];
  for (const r of (v.sequence ?? []).flatMap((id) => by.get(id) ?? [])) {
    const step = r.step ?? 1;
    if (out.at(-1)?.step === step) out.at(-1)!.rows.push(r);
    else out.push({ step, rows: [r] });
  }
  return out;
}

/** A group's progress in words: `2 of 5 done`, or `no work yet`. */
export function groupLine(p: Pick<BoardProgress, "done" | "total">): string {
  return p.total ? `${p.done} of ${p.total} done` : "no work yet";
}

/** A row's Not finished mark (#841): the issue is marked with `reason` (what is left), or an open issue's PR merged and nobody said why (`reason` null). `merged`: a PR of the row merged. `by` and `at` are who marked it and when, when someone did. A server from before the mark says `merged_not_closed`, which reads as no reason, merged. */
export type NotFinished = { reason: string | null; merged: boolean; by?: string; at?: number };

/** The card's words for the mark: `Not finished: second PR for the API`, or `Not finished · no reason given`. */
export function notFinishedLine(n: Pick<NotFinished, "reason">): string {
  return n.reason ? `Not finished: ${n.reason}` : "Not finished · no reason given";
}

/** What a row's marks say, for its card: `not finished: why`; `cancelled`; `after #1859`
 * for a PR stacked on another (the row waits for it); `blocked by #7` for each
 * open blocker, or `blocked by something you can't see` when the reader may not
 * read it (#403); and the attachments of agents that were replaced
 * (`earlier`), which the card folds. */
export function marksOf(r: Pick<BoardRow, "marks">, now: number = Date.now()): { notFinished: NotFinished | null; cancelled: boolean; after: { words: string; repo?: string } | null; stalled: { words: string; since: number } | null; blocked: { words: string; title?: string; repo?: string }[]; earlier: Set<string> } {
  const marks: BoardMark[] = r.marks ?? [];
  const after = marks.find((m) => m.kind === "after");
  const stalled = marks.find((m) => m.kind === "stalled");
  const nf = marks.find((m) => m.kind === "not_finished" || m.kind === "merged_not_closed");
  return {
    notFinished: !nf ? null : nf.kind === "not_finished" ? { reason: nf.reason ?? null, merged: nf.merged, by: nf.by, at: nf.at } : { reason: null, merged: true },
    cancelled: marks.some((m) => m.kind === "cancelled"),
    after: after && after.kind === "after" ? { words: `after #${after.number}`, repo: after.repo } : null,
    stalled: stalled && stalled.kind === "stalled" ? { words: `stalled ${stalledFor(stalled.since, now)}`, since: stalled.since } : null,
    blocked: marks.flatMap((m) => (m.kind === "blocked_by" ? [m.number === undefined ? { words: UNSEEN_BLOCKER } : { words: `blocked by #${m.number}`, title: m.title, repo: m.repo }] : [])),
    earlier: new Set(marks.flatMap((m) => (m.kind === "earlier" ? [m.attachment] : []))),
  };
}

/** For an issue a merged PR closed, which PR and by which words, so a wrong
 * close is easy to spot (Arugula #743): `closed with acme/site#70, by "(#4)"
 * in the title`. Null otherwise. */
export function closedWithLine(live: Pick<BoardLive, "closed_with" | "closed_by"> | null | undefined): string | null {
  if (!live?.closed_with) return null;
  return `closed with ${live.closed_with}${live.closed_by ? `, by ${live.closed_by}` : ""}`;
}

/** What a row's Plane item says that its work doesn't (Arugula #1857), as a
 * muted chip beside its note: `Plane says In Progress · nothing attached`, or
 * `merged; Plane still open`, with Plane's state and what's attached as its
 * hover. A kind this client doesn't know shows its text all the same. Null
 * when there's none. */
export function planeHint(r: { live?: Pick<BoardLive, "plane_hint"> | null }): { kind: string; text: string; title: string } | null {
  const h = r.live?.plane_hint;
  if (!h?.text) return null;
  return { kind: h.kind, text: h.text, title: h.title || h.text };
}

/** How long ago a stall began, to the minute, as the wire's `ago` says it: `42m`, `3h5m`, `2d` (#404). */
export function stalledFor(since: number, now: number): string {
  const m = Math.max(0, Math.floor((now - since) / 60_000));
  const [d, h, min] = [Math.floor(m / 1440), Math.floor(m / 60) % 24, m % 60];
  if (d > 0) return `${d}d`;
  if (h === 0) return `${min}m`;
  return min === 0 ? `${h}h` : `${h}h${min}m`;
}

/** The source of what an environment runs, in words: `the running server`, `its last deploy`. */
const LIVE_SOURCE: Record<LiveSource, string> = { running_server: "the running server", deploy: "its last deploy", other: "the platform" };

/** A row's Live marks (Arugula #1769), one for each environment that runs a merged PR of it: `Live in production`, and for the hover the environment's commit, release, source and age (`1a2b3c4d5e6f (server-412) · the running server · 3m ago`). None says nothing: no evidence isn't "not live". */
export function liveInOf(r: Pick<BoardRow, "live_in">, now: number = Date.now()): { environment: string; words: string; title: string }[] {
  return (r.live_in ?? []).map((l) => {
    const release = l.release ? ` (${l.release})` : "";
    return { environment: l.environment, words: `Live in ${l.environment}`, title: `${l.commit.slice(0, 12)}${release} · ${LIVE_SOURCE[l.source] ?? "the platform"} · ${stalledFor(l.observed_at, now)} ago` };
  });
}

/** Whether an attachment is an agent block holding its row: work, reported and not closed, and not taken over (#404). A person releases it by taking it off. */
export function holdsRow(a: Pick<BoardAttachment, "role" | "block" | "released">): boolean {
  return a.role === "work" && !a.released && !!a.block && a.block.state !== "closed";
}

/** What a row says of a blocker the reader may not read. */
export const UNSEEN_BLOCKER = "blocked by something you can't see";

/** The board header's count of rows that can start now: `3 ready` (#403). */
export function readyCount(v: Pick<BoardView, "ready">): number {
  return v.ready?.length ?? 0;
}

/** The kinds a person may relate by, with their words from the first item's side and the second's. */
export const RELATION_KINDS: { kind: RelationKind; out: string; in: string }[] = [
  { kind: "blocks", out: "Blocks", in: "Blocked by" },
  { kind: "before", out: "Before", in: "After" },
  { kind: "relates", out: "Relates to", in: "Relates to" },
  { kind: "duplicate_of", out: "Duplicate of", in: "Duplicated by" },
  { kind: "discovered_from", out: "Discovered from", in: "Led to" },
];

/** An edge of a row's item as the drawer says it: `Blocked by #7 Design`, or `Blocked by something you can't see` when the reader may not read the other end. */
export function relationLine(x: Pick<BoardRowRelation, "kind" | "direction" | "other">): string {
  const k = RELATION_KINDS.find((r) => r.kind === x.kind);
  const lead = (x.direction === "out" ? k?.out : k?.in) ?? x.kind;
  const other = x.other ? `#${x.other.number} ${x.other.title}`.trim() : "something you can't see";
  return `${lead} ${other}`;
}

/** What a machine reported of an agent block, as a tag. */
export const BLOCK_LABEL: Record<BoardBlockWord, string> = {
  working: "working",
  needs_input: "needs input",
  idle: "idle",
  closed: "closed",
};

/** The facts of a block worth saying beside its chip: its branch, pushed state and uncommitted files once it has stopped working (idle or closed), where they say what is left to do. While it works or waits, the state is all. */
export function settledFacts(b: BoardBlockState): string[] {
  return b.state === "idle" || b.state === "closed" ? blockFacts(b) : [];
}

/** The rest of a block's report, each fact short: `branch@head`, pushed or
 * unpushed, the uncommitted files and the diffstat (`3 files, +40 −2`). */
export function blockFacts(b: BoardBlockState): string[] {
  const out: string[] = [];
  if (b.branch && b.head) out.push(`${b.branch}@${b.head}`);
  else if (b.branch || b.head) out.push((b.branch ?? b.head)!);
  if (b.pushed != null) out.push(b.pushed ? "pushed" : "unpushed");
  if (b.uncommitted) out.push(`${b.uncommitted} uncommitted`);
  const d = b.diffstat;
  if (d) out.push(`${d.files} file${d.files === 1 ? "" : "s"}, +${d.added} −${d.removed}`);
  return out;
}

/** One of a row's work sessions, as the drawer's Live session picks among them (Arugula iss_c62e00eee3b4b953ff054d2951827de8): an agent block on a machine (`machine` blank when the reader isn't told which), or a session on a hosted box. `word` and `tone` are its state; `facts` its branch and the rest, short. */
export type LiveSession = { key: string; name: string; word: string; tone: Tone; facts: string[]; needs: boolean } & ({ kind: "block"; machine: string; pane: string } | { kind: "hosted"; session: string; live: boolean });

/** A row's work sessions, the one to show first first: one that needs a person, then one working, then one stopped, then those that no longer move the row. Nothing says when each last moved, so among equals the one attached last comes first. `waiting` is the row's open ask (`waitingOf`): the agent that holds the row waits with it; `stalled`, the row's stall (`marksOf`), which it says while it waits on no one. */
export function liveSessions(r: Pick<BoardRow, "attachments"> & Partial<Pick<BoardRow, "sessions">>, waiting?: { words: string; mine: boolean } | null, stalled?: string | null): LiveSession[] {
  const out: (LiveSession & { rank: number; at: number })[] = [];
  r.attachments.forEach((a, at) => {
    const p = a.pointer;
    if (a.role !== "work" || p.kind !== "block") return;
    const b = a.block;
    const holds = holdsRow(a);
    const asks = !!waiting && holds;
    const needs = b?.state === "needs_input" || (asks && waiting!.mine);
    const stall = !asks && holds && !needs && !!stalled;
    const word = asks ? waiting!.words : stall ? stalled! : b ? BLOCK_LABEL[b.state] : "not reported";
    const rank = needs ? 0 : !holds ? 3 : b!.state === "working" ? 1 : 2;
    out.push({ kind: "block", key: a.id, machine: p.machine, pane: p.pane, name: b?.title?.trim() || pointerLabel(p, a.live), word, tone: needs ? "warn" : stall ? "danger" : "muted", facts: b ? blockFacts(b) : [], needs, rank, at });
  });
  (r.sessions ?? []).forEach((x: BoardRowSession, i) => {
    const needs = x.live && x.state === "needs_input";
    const rank = needs ? 0 : !x.live ? 3 : x.state === "working" || x.state === "queued" ? 1 : 2;
    out.push({ kind: "hosted", key: x.session, session: x.session, live: x.live, name: x.branch.replace(/^arugula\//, ""), word: x.state.replace(/_/g, " "), tone: needs ? "warn" : "muted", facts: [], needs, rank, at: r.attachments.length + i });
  });
  return out.sort((a, b) => a.rank - b.rank || b.at - a.at).map(({ rank: _r, at: _a, ...s }) => s as LiveSession);
}

/** A lane's rows, and how many of them are proven (only the Done lane has
 * any). */
export function laneCount(z: Pick<BoardZone, "rows">): { total: number; proven: number } {
  return { total: z.rows.length, proven: z.rows.filter((r) => r.proof).length };
}

/** The lanes, in the board's order, by name. Nobody puts a row in one: its work does (Arugula #1383). */
export const LANES: { lane: BoardLane; title: string }[] = [
  { lane: "next", title: "Next" },
  { lane: "doing", title: "Doing" },
  { lane: "review", title: "Review" },
  { lane: "done", title: "Done" },
];

/** The words of a PR's chip: its repo's short name and number, `cloud#16`, since `#16` alone doesn't say which repo (#903). The board doesn't tell the project's own linked repo from another, so it is always short. */
function prLabel(live: BoardLive): string {
  return `${live.repo!.split("/").pop()}#${live.number}`;
}

/** An attachment's chip: what it points at, its state when the reader may see it (an item they can't read says nothing but what it is), and the tone of that state. The chip in trouble carries the problem (#903): a PR's `checks failed` in danger, an agent's `waiting for you` in accent, and with `stalled` (the row's words, `stalled 2h`) the agent holding the row in warn. A row that waits on a person says so on that agent's chip instead (`waiting` is [`waitingOf`]'s words, #764), and a stall isn't said. */
export function chipOf(a: Pick<BoardAttachment, "pointer" | "live" | "block" | "role"> & Partial<Pick<BoardAttachment, "released">>, stalled?: string | null, waiting?: { words: string; mine: boolean } | null, now: number = Date.now()): { label: string; state: string | null; tone: Tone | null } {
  const label = a.live?.kind === "pr" && a.live.repo && a.pointer.kind === "forge_item" ? prLabel(a.live) : pointerLabel(a.pointer, a.live);
  // The block's own name, when its starter gave it one (#372).
  // "working" is what the Doing lane already says; the other states stay.
  if (a.block) {
    const name = a.block.title?.trim() || label;
    const holds = holdsRow({ role: a.role, block: a.block, released: a.released });
    if (waiting && holds) return { label: name, state: waiting.words, tone: waiting.mine ? "warn" : "muted" };
    if (stalled && holds) return { label: name, state: stalled, tone: "danger" };
    if (a.block.state === "needs_input") return { label: name, state: "waiting for you", tone: "warn" };
    return { label: name, state: a.block.state === "working" ? null : BLOCK_LABEL[a.block.state], tone: "muted" };
  }
  const q = a.live && queueChip(a.live, now);
  if (q) return { label, state: q.word, tone: q.tone };
  if (a.live) return { label, state: liveWord(a.live), tone: a.live.state === "merged" ? "merged" : liveTone(a.live.state) };
  return { label, state: null, tone: null };
}

/** Whether a live item is a PR still open: not merged or closed. */
function isOpenPr(l: Pick<BoardLive, "kind" | "state">): boolean {
  return l.kind === "pr" && l.state !== "merged" && l.state !== "closed";
}

/** What a PR says of its merge queue (#766), as the wire's `Live::queue_line` does: `queued 12m` in accent while it's in, `left queue: checks timed out` in danger once it left unmerged (GitHub's reason in lower case words, an unknown one as it came), null for a repo with no queue. It replaces the state word, since queued or out is what the reader needs. */
export function queueChip(l: Pick<BoardLive, "kind" | "state" | "queued" | "queued_since" | "left_queue">, now: number = Date.now()): { word: string; tone: Tone } | null {
  if (l.kind !== "pr") return null;
  if (l.queued && isOpenPr(l)) return { word: l.queued_since ? `queued ${stalledFor(l.queued_since, now)}` : "queued", tone: "accent" };
  if (l.left_queue) return { word: `left queue: ${l.left_queue.reason.toLowerCase().replace(/_/g, " ")}`, tone: "danger" };
  return null;
}

/** Work that knows its issue (#372): the chip `#12 · Launch` on an agent block's or a session's header, or `#12` when it is on no board (or isn't known to be), and the platform page's address of the board with `#row=` its row, for its link. */
export function workChip(issue: string, on?: { project: string; board: string; title: string; row: string } | null): { label: string; path: string | null } {
  if (!on) return { label: issue, path: null };
  const path = `/p/${encodeURIComponent(on.project)}/boards/${encodeURIComponent(on.board)}#row=${encodeURIComponent(on.row)}`;
  return { label: `${issue} · ${on.title}`, path };
}

/** The chip of the work on a session row or a swarm card (#372): the first agent's issue, `#12 +2` when two more are on other issues, with its board in the tooltip, and the board's row for its link. Panes on the same card (a session's, which each of its panes carries) count once. `null` when none is on an issue. */
export function onIssueChip(works: (OnIssue | null | undefined)[]): { label: string; title: string; path: string | null } | null {
  const by = new Map<string, OnIssue>();
  for (const w of works) {
    if (!w) continue;
    const key = `${w.project ?? ""} ${w.issue}`;
    if (!by.get(key)?.boards?.length) by.set(key, w);
  }
  const on = [...by.values()];
  if (!on.length) return null;
  const board = on[0].boards?.[0];
  const more = on.length - 1;
  const title = board ? `${on[0].issue} on ${board.title}` : `Started on ${on[0].issue}`;
  return { label: more ? `${on[0].issue} +${more}` : on[0].issue, title: more ? `${title} (and ${more} more)` : title, path: workChip(on[0].issue, board).path };
}

/** The swarm's group for agents on no board, which goes last. */
export const NO_BOARD = "No board";

/** The swarm's "By board" group of a pane: the title of the first board its agent is on, else [`NO_BOARD`]. */
export function boardGroup(on?: OnIssue | null): string {
  const board = on?.boards?.[0];
  return board ? board.title || "Untitled board" : NO_BOARD;
}

/** The longest goal the platform takes (`GOAL_MAX`, control-wire). */
export const GOAL_MAX = 2000;

/** A text's first line that says something: a goal or a done note on a list. */
export function firstLine(text: string): string {
  return text.split("\n").map((l) => l.trim()).find(Boolean) ?? "";
}

/** A board's work that is done, in review and doing, in words, and how much of the done is proven;
 * `pct` is done's share for its bar, and `segments` the bar's parts in order (a lane with no rows has none). */
export function epicLine(p: Pick<BoardProgress, "done" | "total" | "proven" | "review" | "doing">): {
  words: string;
  /** Just the done share, for a board's bar and card; `words` is the rest too, for the bar's label. */
  short: string;
  pct: number;
  segments: { lane: "done" | "review" | "doing"; pct: number }[];
} {
  if (!p.total) return { words: "No work yet", short: "No work yet", pct: 0, segments: [] };
  const share = (n: number) => Math.round((n / p.total) * 100);
  const proven = p.done ? `, ${p.proven} proven` : "";
  const words = [`${p.done} of ${p.total} done${proven}`, p.review ? `${p.review} in review` : "", p.doing ? `${p.doing} doing` : ""];
  const segments = (["done", "review", "doing"] as const)
    .filter((lane) => p[lane] > 0)
    .map((lane) => ({ lane, pct: share(p[lane]) }));
  return { words: words.filter(Boolean).join(" · "), short: `${p.done} of ${p.total} done`, pct: share(p.done), segments };
}

/** The last characters of an id, for a row that says nothing better. */
const short = (id: string) => id.replace(/^[a-z]+_/, "").slice(0, 8);

/** The words of a row's link: the item's repo and number when the
 * platform read it, else the pointer's kind and a bit of its id. */
export function pointerLabel(p: BoardPointer, live?: BoardLive | null): string {
  switch (p.kind) {
    case "none":
      return "";
    case "forge_item":
    case "issue":
      if (live?.identifier) return `${live.identifier}-${live.number}`;
      if (live) return live.repo ? `${live.repo}#${live.number}` : `#${live.number}`;
      return p.kind === "issue" ? `issue ${short(p.id)}` : `PR or issue ${short(p.id)}`;
    case "run":
      return `run ${short(p.id)}`;
    case "workspace":
      return `workspace ${short(p.id)}`;
    case "block":
      // A pane number means nothing to a reader: the block's title names it (`chipOf`).
      return "agent";
    case "link":
      return p.url.replace(/^https:\/\//, "");
    case "doc":
      return `Doc ${short(p.id)}`;
    case "machine_doc":
      return p.title;
  }
}

/** Whether a row reads as a card: it points at an issue or a PR the
 * platform read (a run's `live` stays a link and a tag). */
export function isCard(live?: BoardLive | null): live is BoardLive {
  return !!live && live.kind !== "run";
}

/** Who a card is assigned to, comma-separated: three names, then `+N`. */
export function assigneesLine(who?: string[] | null): string {
  const list = (who ?? []).filter(Boolean);
  if (list.length <= 3) return list.join(", ");
  return `${list.slice(0, 2).join(", ")} +${list.length - 2}`;
}

/** The pointer as the id a person edits: none for a block's, which isn't typed. */
export function pointerText(p: BoardPointer): string {
  return p.kind === "none" || p.kind === "block" || p.kind === "machine_doc" ? "" : p.kind === "link" ? p.url : p.id;
}

/** An id a person typed as a row's item (`fi_…`, `iss_…`) or an `https://`
 * link (a note's), or null when it isn't one; empty is no pointer. A run or
 * an agent block isn't a row's item: it is attached. */
export function parsePointer(text: string): BoardPointer | null {
  const t = text.trim();
  if (!t) return { kind: "none" };
  if (/^https:\/\/[^\s\u0000-\u001f\u007f]+$/.test(t)) return { kind: "link", url: t };
  const m = /^(fi|iss)_[0-9A-Za-z]{1,64}$/.exec(t);
  if (!m) return null;
  return m[1] === "fi" ? { kind: "forge_item", id: t } : { kind: "issue", id: t };
}

/** How many results the "points at" picker lists. */
export const PICK_LIMIT = 8;

/** How long the picker waits after a keystroke before it searches. */
export const PICK_DELAY_MS = 250;

/** A result's source label: `OWNER/NAME#N` for a mirrored item, `ARUGU-12`
 * for a tracker's, `#N` for a native issue, the run's own title for a run. */
export function workLabel(w: Pick<BoardWorkItem, "source" | "repo" | "identifier" | "number" | "title">): string {
  if (w.source === "run" || w.number == null) return w.title;
  if (w.identifier) return `${w.identifier}-${w.number}`;
  return w.repo ? `${w.repo}#${w.number}` : `#${w.number}`;
}

/** A ref as a row's id column shows it: `cloud#310` for
 * `arugula-salad/cloud#310`, the owner dropped (a row's item is from one of
 * the project's own linked repos); the full ref goes in its tooltip. */
export const rowRef = (ref: string) => ref.replace(/^[\w.-]+\/(?=[\w.-]+#\d+$)/, "");

/** Call `fn` once, `ms` after the last call. `cancel` drops a pending one. */
export function debounced<A extends unknown[]>(fn: (...a: A) => void, ms: number): ((...a: A) => void) & { cancel: () => void } {
  let t: ReturnType<typeof setTimeout> | undefined;
  const run = (...a: A) => {
    clearTimeout(t);
    t = setTimeout(() => fn(...a), ms);
  };
  run.cancel = () => clearTimeout(t);
  return run;
}

/** The active result after an arrow key: down and up wrap round, and -1 is
 * none (the field itself). */
export function stepActive(active: number, count: number, down: boolean): number {
  if (count <= 0) return -1;
  if (down) return active + 1 >= count ? 0 : active + 1;
  return active <= 0 ? count - 1 : active - 1;
}

/** What a row's form sends as the pointer: a picked result's, else the typed
 * text's when it differs from `start` (the row's own), else none, so a note
 * edit leaves a link or an agent block's pointer alone. Null when the typed
 * text isn't a pointer. */
export function pointerToSend(text: string, start: string, picked: BoardPointer | null): { pointer?: BoardPointer } | null {
  if (picked) return { pointer: picked };
  const pointer = parsePointer(text);
  if (!pointer) return null;
  return text.trim() !== start ? { pointer } : {};
}

/** What a card's state tag says: a tracker's own name for the state
 * (`In Progress`), else `LIVE_LABEL`'s. */
export function liveWord(l: Pick<BoardLive, "state" | "state_name"> & Partial<Pick<BoardLive, "draft">>): string {
  // A draft says so while open, as GitHub does (Arugula #1570).
  if (l.draft && l.state === "open") return "draft";
  return l.state_name || LIVE_LABEL[l.state];
}

/** What a Doc's chip says after its title: `3/5` sections written for a project Doc, `on <machine>` for a machine's, nothing for a Doc that is gone. */
export function docWords(d: { pointer: BoardPointer; sections?: number; written?: number; missing?: boolean; machine_name?: string }): string {
  if (d.missing) return "";
  const counts = d.sections ? `${d.written ?? 0}/${d.sections}` : "";
  // A machine Doc has counts once the machine copied it up (native #673).
  if (d.pointer.kind === "machine_doc") return `${counts ? `${counts} ` : ""}on ${d.machine_name || "a machine"}`;
  return counts;
}

/** What a board says after its lead's name when a post there won't reach it
 * (Arugula #1492); the same words `board_read` prints. */
export function leadReachWords(reach?: "offline" | "lost"): string {
  if (reach === "offline") return "(offline)";
  if (reach === "lost") return "(not reachable: take the lead with board_write lead_board)";
  return "";
}

/** Where a board lists a Doc, for the Doc's page: `Docs strip`, `2 rows`, or both. */
export function onBoardWords(b: { strip: boolean; rows: number }): string {
  const rows = b.rows === 1 ? "1 row" : `${b.rows} rows`;
  return [b.strip ? "Docs strip" : "", b.rows > 0 ? rows : ""].filter(Boolean).join(", ");
}

/** A project Doc's page on the platform page, in the project, by the host's `platform` paths. */
export const docHref = (project: string, id: string, platform: (path: string) => string | undefined): string | undefined => platform(`/p/${project}/docs/${id}`);

/** Where a row's link goes: an item on its forge, a native issue or a run on
 * the platform page (`platform`, the paths of ids a host knows how to open). */
export function pointerHref(r: Pick<BoardRow, "pointer" | "live">, platform: (path: string) => string | undefined): string | undefined {
  const p = r.pointer;
  if (p.kind === "forge_item") {
    const l = r.live;
    if (l?.provider === "plane") return l.url && /^https:\/\//.test(l.url) ? l.url : undefined;
    return l?.repo ? `https://github.com/${l.repo}/${l.kind === "issue" ? "issues" : "pull"}/${l.number}` : undefined;
  }
  if (p.kind === "issue") return platform(`/issues/${p.id}`);
  if (p.kind === "run") return platform(`/runs/${p.id}`);
  if (p.kind === "link") return /^https:\/\//.test(p.url) ? p.url : undefined;
  return undefined;
}

/** A live item's state chip tone, as the lists' chips take it: open in review (info), merged ok, checks running the accent (working), failed danger, closed muted. */
export function liveTone(s: BoardLiveState): Tone {
  if (s === "checks_running" || s === "running") return "accent";
  if (s === "checks_failed" || s === "run_failed") return "danger";
  if (s === "other" || s === "closed") return "muted";
  return s === "open" ? "info" : "ok";
}

/** Where a group goes when it moves one place up or down, as `before` for the move route: the group it goes before, `null` for last, `undefined` when it is already at that end. */
export function groupMove(groups: Pick<BoardGroup, "id">[], id: string, down: boolean): { before: string | null } | undefined {
  const i = groups.findIndex((g) => g.id === id);
  if (i < 0 || (down ? i === groups.length - 1 : i === 0)) return undefined;
  return { before: down ? (groups[i + 2]?.id ?? null) : groups[i - 1].id };
}

/** The pull requests behind a row, for its checks: the primary item if it is one, then the attached ones (a mirrored PR is a `forge_item` whose live kind is `pr`). */
export function prsOf(r: Pick<BoardRow, "pointer" | "live" | "attachments">): { id: string; label: string }[] {
  const out: { id: string; label: string }[] = [];
  const add = (p: BoardPointer, live?: BoardLive | null) => {
    if (p.kind === "forge_item" && live?.kind === "pr" && !out.some((o) => o.id === p.id)) out.push({ id: p.id, label: pointerLabel(p, live) });
  };
  add(r.pointer, r.live);
  for (const a of r.attachments) if (a.role === "work") add(a.pointer, a.live);
  return out;
}

/** One open PR on the board, for the fold above its lanes (Lift 5a): its id, the row it's on, its live state and label. */
export interface OpenPr {
  id: string;
  row: BoardRow;
  live: BoardLive;
  label: string;
}

/** The agent block a row's PR reviews beside (Arugula #1789): the newest
 * one holding the row, as its machine and pane. None for a row no agent
 * holds, such as a coworker's PR. */
export function rowAgent(r: Pick<BoardRow, "attachments">): { machine: string; pane: number } | undefined {
  for (const a of [...r.attachments].reverse()) {
    const p = a.pointer;
    const pane = p.kind === "block" ? Number(p.pane.replace(/^%/, "")) : NaN;
    if (p.kind === "block" && holdsRow(a) && Number.isInteger(pane)) return { machine: p.machine, pane };
  }
  return undefined;
}

/** The board's open PRs, each once, in the board's order: a row's own PR, then those attached to it as work. */
export function openPrs(v: Pick<BoardView, "zones">): OpenPr[] {
  const out: OpenPr[] = [];
  const add = (row: BoardRow, p: BoardPointer, live?: BoardLive | null) => {
    if (p.kind === "forge_item" && live && isOpenPr(live) && !out.some((o) => o.id === p.id)) out.push({ id: p.id, row, live, label: pointerLabel(p, live) });
  };
  for (const r of v.zones.flatMap((z) => z.rows)) {
    add(r, r.pointer, r.live);
    for (const a of r.attachments) if (a.role === "work") add(r, a.pointer, a.live);
  }
  return out;
}

/** What an open PR's fold row says of it: its queue (`queued 12m`), else its state's word. */
export function prWord(l: BoardLive, now: number = Date.now()): string {
  return queueChip(l, now)?.word ?? liveWord(l);
}

/** The alert strip's words for a branch's open red issue: `main has been red for 3 hours`. */
export function redLine(a: { branch: string; opened_at: number }, now: number = Date.now()): string {
  const m = Math.max(1, Math.floor((now - a.opened_at) / 60_000));
  const [v, unit] = m < 60 ? [m, "minute"] : m < 2880 ? [Math.floor(m / 60), "hour"] : [Math.floor(m / 1440), "day"];
  return `${a.branch} has been red for ${v} ${unit}${v === 1 ? "" : "s"}`;
}

/** The title block's meta: `140/191 · 2 ask you · #2868 queued`; the parts with nothing to say are left out. */
export function deskLine(p: Pick<BoardProgress, "done" | "total">, mine: number, prs: OpenPr[], now: number = Date.now()): string[] {
  const queued = prs.find((o) => o.live.queued);
  return [p.total ? `${p.done}/${p.total}` : "", mine ? `${mine} ask${mine === 1 ? "s" : ""} you` : "", queued ? `${queued.label} ${prWord(queued.live, now)}` : ""].filter(Boolean);
}

/** The progress line's words: `73% · 140 of 191 done · 105 proven · 2 in review`. */
export function progressWords(p: Pick<BoardProgress, "done" | "total" | "proven" | "review">): string {
  if (!p.total) return "No work yet";
  return [`${Math.round((p.done / p.total) * 100)}%`, `${p.done} of ${p.total} done`, p.proven ? `${p.proven} proven` : "", p.review ? `${p.review} in review` : ""].filter(Boolean).join(" · ");
}

/** A tile's mark and its state word (Lift 5a): who it waits on before what it is. `needs`: it waits on the reader (its edge is amber, never a fill); `sessionNeeds`, a session on its card waits on input. */
export interface TileState {
  mark: "working" | "asks" | "waits" | "stuck" | "failing" | "done" | "idle";
  word?: string;
  needs?: boolean;
}

export function tileState(r: Pick<BoardRow, "lane" | "ask" | "live" | "attachments" | "marks">, now: number = Date.now(), sessionNeeds = false, item?: { word: string; mine: boolean }): TileState {
  const a = r.ask && !r.ask.raised ? r.ask : null;
  if (a?.mine) return { mark: "asks", word: "asks you", needs: true };
  // An agent's item on its issue (Arugula #1469): "asks you", "waits on you".
  if (item?.mine) return { mark: "asks", word: item.word, needs: true };
  if (sessionNeeds || r.attachments.some((x) => holdsRow(x) && x.block?.state === "needs_input")) return { mark: "asks", word: "needs you", needs: true };
  if (a) return { mark: "waits", word: `asks ${a.who_name || "someone"}` };
  if (item) return { mark: "waits", word: item.word };
  const failing = (l: BoardLive | null | undefined) => l?.state === "checks_failed" || l?.state === "run_failed" || (!!l?.left_queue && isOpenPr(l));
  if (failing(r.live) || r.attachments.some((x) => x.role === "work" && failing(x.live))) return { mark: "failing", word: "failing" };
  const m = marksOf(r, now);
  if (m.stalled) return { mark: "stuck", word: m.stalled.words };
  if (m.cancelled) return { mark: "done", word: "cancelled" };
  if (m.blocked.length) return { mark: "waits", word: m.blocked[0]!.words };
  if (m.after) return { mark: "waits", word: m.after.words };
  if (m.notFinished) return { mark: r.lane === "done" ? "done" : "waits", word: "not finished" };
  return { mark: r.lane === "next" ? "idle" : r.lane === "doing" ? "working" : r.lane === "review" ? "waits" : "done" };
}

/** A tile's meta line, each part dim: its open PR and where it is (`PR #2868 · queued 2m`), else a done item's end (`merged · proven`); then who works on it (`fix-crumb · working`); a row with neither in Next or Doing says `no agent yet`. */
export function tileMeta(r: Pick<BoardRow, "lane" | "pointer" | "live" | "attachments" | "proof" | "marks" | "live_in">, who: { name: string; word: string } | undefined, now: number = Date.now()): string[] {
  const out: string[] = [];
  const pr = openPrs({ zones: [{ rows: [r as BoardRow] } as BoardZone] })[0];
  if (pr && pr.id !== (r.pointer.kind === "forge_item" ? r.pointer.id : "")) out.push(`PR ${pr.label} · ${prWord(pr.live, now)}`);
  else if (pr) out.push(prWord(pr.live, now));
  else if (r.lane === "done" && r.live) out.push([liveWord(r.live), proofMark(r)?.proven ? "proven" : ""].filter(Boolean).join(" · "));
  for (const l of liveInOf(r, now)) out.push(l.words);
  if (who) out.push(`${who.name} · ${who.word}`);
  if (!out.length && (r.lane === "next" || r.lane === "doing") && r.pointer.kind !== "none") out.push("no agent yet");
  return out;
}

/** A lane's rows with those that wait on the reader first, the rest in the board's order. */
export function needsFirst<R extends Pick<BoardRow, "lane" | "ask" | "live" | "attachments" | "marks">>(rows: R[], mine: (r: R) => boolean = () => false): R[] {
  const needs = (r: R) => mine(r) || !!tileState(r).needs;
  return [...rows.filter(needs), ...rows.filter((r) => !needs(r))];
}

/** How many of Done's rows show before "N more". */
export const DONE_SHOWN = 2;

/** A check run as the mirror says it (`/checks`), as CheckList takes it (Arugula #1629): its status until it's done, then its conclusion. */
export function asCheck(c: { name: string; status: string; conclusion: string | null; url: string | null }): { name: string; state: string; url: string | null } {
  const state = c.status !== "completed" ? (c.status === "queued" || c.status === "pending" ? "queued" : "running") : c.conclusion === "timed_out" || c.conclusion === "startup_failure" ? "failure" : (c.conclusion ?? "neutral");
  return { name: c.name, state, url: c.url && /^https:\/\//.test(c.url) ? c.url : null };
}

/** What a board from a Plane epic says while the epic is still in backlog or unstarted. */
export const NOT_STARTED = "Not started in Plane";

/** The board header's word for where a board comes from: `From Plane · ARUGU-10`. */
export function sourceLine(s: Pick<BoardSource, "key">): string {
  return `From Plane · ${s.key}`;
}

/** Whether a source's link is safe to show as one. */
export function sourceLinked(s: Pick<BoardSource, "url">): boolean {
  return s.url.startsWith("https://");
}

/** The header's note on a board too full for all its done children. */
export function leftOutLine(n: number): string {
  return `${n} done ${n === 1 ? "child" : "children"} left out`;
}

/** What a row says of itself that a find reads: the item's title (a note row has its pointer's words), the note, and the item's labels when the view carries them. */
function rowWords(r: Pick<BoardRow, "pointer" | "live" | "note">): string {
  const title = r.live ? r.live.title : pointerLabel(r.pointer, r.live);
  return [title, r.note, ...(r.live?.labels ?? [])].join("\n").toLowerCase();
}

/** Whether a row's item has this label, case-insensitive and whole (#547). */
export function rowHasLabel(r: Pick<BoardRow, "live">, label: string): boolean {
  const l = label.trim().toLowerCase();
  return !!l && (r.live?.labels ?? []).some((x) => x.toLowerCase() === l);
}

/** Whether a row's item is assigned to someone whose name or login holds `who`, case-insensitive; a space in a name reads as `_`, as `@alice_diaz` writes it. */
export function rowHasPerson(r: Pick<BoardRow, "live">, who: string): boolean {
  const w = who.trim().toLowerCase().replace(/\s+/g, "_");
  return !!w && (r.live?.assignees ?? []).some((a) => a.toLowerCase().replace(/\s+/g, "_").includes(w));
}

/** Whether a row answers a find box's text, case-insensitive. A word is `#541` or `541` (the item's number), `ARUGU-12` (a tracker key), `label:boards` (a label) or `@alice` (a person assigned), or text that appears in the title, the note or a label; every word has to hold. An empty text matches every row. */
export function rowMatches(r: Pick<BoardRow, "pointer" | "live" | "note">, q: string): boolean {
  const words = q.trim().toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return true;
  const text = rowWords(r);
  const number = r.live && r.live.number > 0 ? r.live.number : undefined;
  const key = number !== undefined && r.live?.identifier ? `${r.live.identifier}-${number}`.toLowerCase() : undefined;
  return words.every((w) => {
    if (w.startsWith("label:") && w.length > 6) return rowHasLabel(r, w.slice(6));
    if (w.startsWith("@") && w.length > 1) return rowHasPerson(r, w.slice(1));
    const hash = /^#(\d+)$/.exec(w);
    if (hash) return number === Number(hash[1]);
    if (/^\d+$/.test(w)) return number === Number(w) || text.includes(w);
    if (/^[a-z][a-z0-9]*-\d+$/.test(w)) return key === w || text.includes(w);
    return text.includes(w);
  });
}

/** What narrows a board: the find box's text, and the Label and Person menus. */
/** `groups`: the Group menu's (Arugula #1129), group ids and `none` for the rows with no group. */
export type BoardFilter = { q: string; labels: string[]; people: string[]; groups?: string[] };

/** The Group menu's value for the rows with no group. */
export const NO_GROUP = "none";

/** Whether a filter narrows anything. */
export function filtering(f: BoardFilter): boolean {
  return !!f.q.trim() || f.labels.length > 0 || f.people.length > 0 || (f.groups?.length ?? 0) > 0;
}

/** Whether a row passes a filter: the text and each menu all hold, and within a menu any value does. */
export function rowPasses(r: Pick<BoardRow, "pointer" | "live" | "note"> & { group?: string | null }, f: BoardFilter): boolean {
  return (
    rowMatches(r, f.q) &&
    (!f.labels.length || f.labels.some((l) => rowHasLabel(r, l))) &&
    (!f.people.length || f.people.some((p) => rowHasPerson(r, p))) &&
    (!f.groups?.length || f.groups.includes(r.group ?? NO_GROUP))
  );
}

/** The Group menu's choices (Arugula #1129): each group in the board's order with how many rows it holds, then No group when a row has none. */
export function groupChoices(groups: Pick<BoardGroup, "id" | "title">[], rows: { group?: string | null }[]): { value: string; label: string; count: number }[] {
  const n = (g: string | null) => rows.filter((r) => (r.group ?? null) === g).length;
  const loose = n(null);
  return [...groups.map((g) => ({ value: g.id, label: g.title, count: n(g.id) })), ...(loose ? [{ value: NO_GROUP, label: "No group", count: loose }] : [])];
}

/** The labels (or people) the rows have, most common first, for a menu: each once, as its first row spells it. */
export function filterChoices(rows: Pick<BoardRow, "live">[], of: "labels" | "assignees"): { value: string; count: number }[] {
  const seen = new Map<string, { value: string; count: number }>();
  for (const r of rows) {
    for (const v of new Set((r.live?.[of] ?? []).filter(Boolean).map((x) => x.toLowerCase()))) {
      const first = (r.live![of] ?? []).find((x) => x.toLowerCase() === v)!;
      const e = seen.get(v);
      if (e) e.count++;
      else seen.set(v, { value: first, count: 1 });
    }
  }
  return [...seen.values()].sort((a, b) => b.count - a.count || a.value.localeCompare(b.value));
}

/** A filter as a URL hash, `q=…&label=boards&person=alice`; empty for none. */
export function filterHash(f: BoardFilter): string {
  const p = new URLSearchParams();
  if (f.q.trim()) p.set("q", f.q.trim());
  for (const l of f.labels) p.append("label", l);
  for (const w of f.people) p.append("person", w);
  for (const g of f.groups ?? []) p.append("group", g);
  return p.toString();
}

/** A filter from a URL hash (with or without the `#`); `null` when it names none. */
export function parseFilterHash(hash: string): BoardFilter | null {
  const p = new URLSearchParams(hash.replace(/^#/, ""));
  const groups = p.getAll("group").filter(Boolean);
  const f: BoardFilter = { q: p.get("q") ?? "", labels: p.getAll("label").filter(Boolean), people: p.getAll("person").filter(Boolean), ...(groups.length ? { groups } : {}) };
  return filtering(f) ? f : null;
}

/** At most `max` of `list`, and how many more there are, for chips with a `+N`. */
export function topAndMore<T>(list: T[], max: number): { top: T[]; more: number } {
  return { top: list.slice(0, max), more: Math.max(0, list.length - max) };
}

/** The find box's count: `7 of 89 rows`. */
export function findLine(shown: number, all: number): string {
  return `${shown} of ${all} ${all === 1 ? "row" : "rows"}`;
}

/** Whether a board in a list answers the filter box: its title, its epic's key or its goal, every word of it. */
export function boardMatches(b: Pick<ProjectBoard, "title" | "goal" | "source">, q: string): boolean {
  const words = q.trim().toLowerCase().split(/\s+/).filter(Boolean);
  const text = [b.title, b.source?.key ?? "", b.goal].join("\n").toLowerCase();
  return words.every((w) => text.includes(w));
}

/** Kinds that aren't Needs you: an alert is the board's red strip and Running's (Arugula #1393). */
const ALERT_KINDS = new Set(["checks_failed", "run_failed", "agent_failed"]);

/** The word a NeedRow says of an item's kind. */
export const NEED_KIND: Record<string, string> = {
  agent_ask: "ask",
  board_ask: "ask",
  permission: "permission",
  approval: "approval",
  deploy_approval: "approval",
  changes_requested: "changes",
  todo: "todo",
  // A tab an agent opened for you on a place (Lift 5b): it waits there.
  for_you: "tab",
};

/** The agents' items on a board's issues (Arugula #1469), by the row each is on: the Inbox's open decisions whose `subject.issue` is a row's native issue, oldest first. A board ask isn't one: the view has it as the row's `ask`. */
export function boardItems(rows: Pick<BoardRow, "id" | "pointer">[], items: InboxItem[]): Map<string, InboxItem[]> {
  const rowOf = new Map(rows.flatMap((r) => (r.pointer.kind === "issue" ? [[r.pointer.id, r.id] as const] : [])));
  const out = new Map<string, InboxItem[]>();
  for (const i of items) {
    const row = i.subject.issue && rowOf.get(i.subject.issue);
    if (!row || i.group !== "decide" || i.done_at || i.kind === "board_ask" || ALERT_KINDS.has(i.kind)) continue;
    out.set(row, [...(out.get(row) ?? []), i]);
  }
  for (const list of out.values()) list.sort((a, b) => a.since - b.since);
  return out;
}

/** Who an item waits on, as a NeedRow says it: "you", or the teammate's name. */
export const itemFor = (i: Pick<InboxItem, "for">, me: string | null, name: (account: string) => string): string => (i.for && me && i.for !== me ? name(i.for) : "you");

/** An ask on a row, as the A2P row draws it, on its issue `#number` if it has one: the option it recommends first (`y`, #1580), and marked; your own words too, as "Something else…" (Arugula #2048). */
export function askNeed(a: BoardAsk, number: number | undefined, now: number): Need {
  const options = [...a.options].sort((x, y) => Number(y === a.recommend) - Number(x === a.recommend));
  return {
    kind: "ask",
    title: a.question,
    from: { name: a.asked_by },
    for: a.mine ? "you" : a.who_name || "someone",
    subject: number ? { kind: "issue", id: `#${number}` } : undefined,
    why: a.why || undefined,
    answer: a.can_answer ? { via: "card", even: true, typed: true, options: options.map((o) => ({ id: o, label: o, recommended: o === a.recommend })) } : undefined,
    // An answered ask's card (chat's preview) has no asked-at: no age, not one since 1970 (#2049).
    age: a.created_at ? stalledFor(a.created_at, now) : "",
  };
}

/** An agent's item on a row as a NeedRow draws it: answered in place when it's an approval or a to-do (its options), else opened where it lives. */
export function itemNeed(i: InboxItem, who: string, number: number | undefined, now: number = Date.now()): Need {
  const lines = i.lines ?? [];
  // A to-do's how is its line with newlines in it (Arugula #1467): the well's.
  const how = i.kind === "todo" ? lines.find((l) => l.includes("\n")) : undefined;
  const answers = i.answer && (i.answer.via === "card" || i.answer.via === "todo") && i.answer.options.length ? i.answer.options : null;
  return {
    kind: NEED_KIND[i.kind] ?? i.kind,
    title: i.title,
    from: i.from,
    for: who,
    subject: number ? { kind: "issue", id: `#${number}` } : undefined,
    lines: lines.filter((l) => l !== how),
    answer: answers ? { via: i.kind === "todo" ? "todo" : "card", options: answers.map((o) => ({ id: o, label: o })) } : undefined,
    escalated: i.escalated,
    how,
    age: i.since ? stalledFor(i.since, now) : "",
  };
}

/** A tile's word for an agent's item on it: "asks you", "waits on you" (a to-do), "asks Jake". */
export function itemWord(i: Pick<InboxItem, "kind">, who: string): string {
  return `${i.kind === "todo" ? "waits on" : "asks"} ${who}`;
}

/** An answer's words in a card's Activity, after who: a board ask's or an approval's `answered Squash`; a to-do's `did Rotate the key` (`couldn't do …` for Can't), with the note its record keeps; a withdrawn ask's `withdrew the ask Ship it?` (Arugula #1627), with why: never an answer. */
export function answeredWords(a: Pick<BoardAnsweredAsk, "kind" | "question" | "answer" | "note">): { verb: string; what: string; note?: string } {
  if (a.kind === "todo") return { verb: a.answer === "Can't" ? "couldn't do" : "did", what: a.question, note: a.note || undefined };
  if (a.kind === "withdrawn") return { verb: "withdrew the ask", what: a.question, note: a.note || undefined };
  return { verb: "answered", what: a.answer };
}
