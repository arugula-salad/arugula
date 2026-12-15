// A project's boards (boards, step 2), as the platform's board
// routes give them to the reader (crates/platform/src/boards.rs): the list,
// one board with its zones and rows (and each `fi_` and `iss_` row's state
// now as `live`), and the writes. Shared: the platform page's board page
// and the shell's board block read through it. A write that names a stale
// `rev` is refused with 409 (`stale_rev`): the view reads the board again.

import type { BoardAttachRole, BoardRunAsked, BoardsOfDoc, ForgeContent, ProjectDocList, NativeIssue, BoardList, BoardPointer, BoardPutEntry, BoardView, BoardWorkItems, RelationKind, TrackerConnections, TrackerWriteDone } from "../proto";
import { chat } from "../chat-store";
import { platformFetch, refusalOf } from "../maintenance";
import type { ForgeItemRead } from "./pr-pane";

/** A refusal from the board routes: its status, and `reason` when it gave
 * one (`stale_rev` for a write on an entry that moved on). */
export class BoardError extends Error {
  constructor(
    readonly status: number,
    message: string,
    readonly reason?: string,
    /** `stale_order`'s body: the group's rows as they are now. */
    readonly rows?: string[],
  ) {
    super(message);
  }
}

/** A PR's checks as `GET /api/forge/items/{id}/checks` gives them (control-wire's `ForgeChecks`, not generated yet). */
export interface ForgeChecks {
  item: string;
  head_sha: string | null;
  checks: { kind: string; name: string; status: string; conclusion: string | null; url: string | null; updated_at: number }[];
}

export const STALE_REV = "stale_rev";

async function call<T>(method: string, path: string, body?: unknown): Promise<T> {
  const res = await platformFetch(path, {
    method,
    headers: body === undefined ? {} : { "Content-Type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
    credentials: "same-origin",
  });
  const j = (await res.json().catch(() => ({}))) as T & { error?: string; reason?: string; rows?: string[] };
  if (!res.ok) throw new BoardError(res.status, refusalOf(res.status, j, `HTTP ${res.status}`), j.reason, j.rows);
  return j;
}

const enc = encodeURIComponent;

/** The boards' titles the page has read, for their links' slugs. */
const titles = new Map<string, string>();

/** Each board's view as the page last read it (Arugula #2043): a page that
 * opens it draws this at once and reads it again, so a board the Overview
 * has read never opens blank. Only reads fill it, never a write's answer. */
const kept = new Map<string, BoardView>();
/** Each project's open boards' views in the project's order, as `views` last read them. */
const keptViews = new Map<string, BoardView[]>();
const keep = (v: BoardView) => {
  titles.set(v.board.id, v.board.title);
  kept.set(v.board.id, v);
};

export const boards = {
  title: (id: string): string | undefined => titles.get(id),
  /** The board's view as the page last read it, if it has. */
  kept: (id: string): BoardView | undefined => kept.get(id),
  /** The project's open boards' views as `views` last read them, each as it was read since. */
  keptViews: (project: string): BoardView[] | undefined => keptViews.get(project)?.map((v) => kept.get(v.board.id) ?? v),
  async list(project: string): Promise<BoardList> {
    const l = await call<BoardList>("GET", `/api/projects/${enc(project)}/boards`);
    for (const b of l.boards) titles.set(b.id, b.title);
    return l;
  },
  /** Every open board of the project as `get` reads it, in the project's order, in one read (#1296); null from a hub that has no such route yet. */
  async views(project: string): Promise<BoardView[] | null> {
    let v: BoardView[];
    try {
      v = await call<BoardView[]>("GET", `/api/projects/${enc(project)}/boards/views`);
    } catch (e) {
      if (e instanceof BoardError && e.status === 404) return null;
      throw e;
    }
    if (!Array.isArray(v)) return null;
    v.forEach(keep);
    keptViews.set(project, v);
    return v;
  },
  async create(project: string, title: string): Promise<BoardView> {
    const v = await call<BoardView>("POST", `/api/projects/${enc(project)}/boards`, { title });
    titles.set(v.board.id, v.board.title);
    return v;
  },
  async get(id: string): Promise<BoardView> {
    const v = await call<BoardView>("GET", `/api/boards/${enc(id)}`);
    keep(v);
    return v;
  },
  /** Add a row, or change one's note or pointer: what isn't given is left as it is. The answer's `said` tells when the platform attached a PR to the row of its issue instead of adding it, or found it there already. */
  put(id: string, p: Partial<BoardPutEntry>) {
    const full: BoardPutEntry = { id: null, rev: null, entry: null, zone: null, title: null, kind: null, pointer: null, note: null, status: null, ...p };
    return call<BoardView>("PUT", `/api/boards/${enc(id)}/entries`, full);
  },
  /** Attach work (a PR, an agent block, a run) or proof (a run, a link) to a row. */
  attach: (id: string, row: string, role: BoardAttachRole, pointer: BoardPointer) => call<BoardView>("POST", `/api/boards/${enc(id)}/attachments`, { row, role, pointer }),
  /** Link a project Doc to the board's Docs strip, or with `row` to that row (owners and editors). One linked there already comes back with a `said`. */
  addDoc: (id: string, pointer: BoardPointer, row?: string) => call<BoardView>("POST", `/api/boards/${enc(id)}/docs`, row ? { pointer, row } : { pointer }),
  /** Take a Doc off the strip or a row, by its `bdc_` id. */
  removeDoc: (id: string, doc: string) => call<BoardView>("DELETE", `/api/boards/${enc(id)}/docs/${enc(doc)}`),
  /** A project's Docs, for the picker (the Docs page's list). */
  docs: (project: string) => call<ProjectDocList>("GET", `/api/projects/${enc(project)}/docs`),
  /** The boards that list a project Doc, for the Doc's page. */
  ofDoc: (project: string, doc: string) => call<BoardsOfDoc>("GET", `/api/projects/${enc(project)}/docs/${enc(doc)}/boards`),
  /** Answer an ask with one of its options, or with text when it has none: the person it names, or an owner or editor for them. */
  answer: (id: string, ask: string, a: { option: string } | { text: string }) =>
    call<BoardView>("POST", `/api/boards/${enc(id)}/asks/${enc(ask)}/answer`, { option: null, text: null, ...a }),
  /** Relate two items of the project (owners and editors): `from` `kind` `to`, ids that start iss_ or fi_ (#403). The board is read again after. */
  relate: (project: string, r: { from: string; to: string; kind: RelationKind }) => call<unknown>("POST", `/api/projects/${enc(project)}/relations`, r),
  /** Take a relation off; one that comes from Plane is refused. */
  unrelate: (project: string, relation: string) => call<unknown>("DELETE", `/api/projects/${enc(project)}/relations/${enc(relation)}`),
  detach: (id: string, attachment: string) => call<BoardView>("DELETE", `/api/boards/${enc(id)}/attachments/${enc(attachment)}`),
  /** Rename the board, or change its goal (empty clears it). */
  async edit(id: string, e: { title?: string; goal?: string }): Promise<BoardView> {
    const v = await call<BoardView>("PATCH", `/api/boards/${enc(id)}`, e);
    titles.set(id, v.board.title);
    return v;
  },
  /** Close the board as an epic, with what a person can now do. */
  close: (id: string, done_note: string) => call<BoardView>("POST", `/api/boards/${enc(id)}/close`, { done_note }),
  reopen: (id: string) => call<BoardView>("POST", `/api/boards/${enc(id)}/reopen`, {}),
  /** Lead this board (Arugula #1416, #1829): its card, with the defaults filled in, goes in the reader's staff room, under Needs you. One card per board: an open one comes back `again`. */
  run: (id: string) => call<BoardRunAsked>("POST", `/api/boards/${enc(id)}/run`),
  /** Revoke the board's grant: its lead and agents run on, and nothing more starts under it. */
  revokeGrant: (id: string) => call<BoardView>("DELETE", `/api/boards/${enc(id)}/grant`),
  remove: (id: string, entry: string) => call<BoardView>("DELETE", `/api/boards/${enc(id)}/entries/${enc(entry)}`),
  /** Move a row to a group (`zone`, null: none), or a group among groups (`before`, null: last). */
  move: (id: string, entry: string, rev: number, m: { zone?: string | null; before?: string | null }) =>
    call<BoardView>("POST", `/api/boards/${enc(id)}/entries/${enc(entry)}/move`, { rev, before: null, ...m }),
  /** Mark a row's issue (a native issue or a Plane item) Not finished with what is left, so a merged PR doesn't close it (#841; owners and editors). */
  hold: (id: string, row: string, reason: string) => call<BoardView>("PUT", `/api/boards/${enc(id)}/rows/${enc(row)}/hold`, { reason }),
  /** Take the mark off: the issue closes now if a PR that names it has merged. */
  release: (id: string, row: string) => call<BoardView>("DELETE", `/api/boards/${enc(id)}/rows/${enc(row)}/hold`),
  /** The drawer's reads, through the routes the Issues page and the forge blocks use: a native issue, a mirrored item's body and comments, a PR's checks. */
  issue: (id: string) => call<NativeIssue>("GET", `/api/issues/${enc(id)}`),
  /** One mirrored item (a PR pane, Arugula #1629). */
  item: (item: string) => call<ForgeItemRead>("GET", `/api/forge/items/${enc(item)}`),
  content: (item: string) => call<ForgeContent>("GET", `/api/forge/items/${enc(item)}/content`),
  checks: (item: string) => call<ForgeChecks>("GET", `/api/forge/items/${enc(item)}/checks`),
  /** A project's work items matching `q`, newest first: what a row may point at. */
  work(project: string, q: string, limit: number): Promise<BoardWorkItems> {
    return call<BoardWorkItems>("GET", `/api/projects/${enc(project)}/work?q=${enc(q)}&limit=${limit}`);
  },
  /** The project's live Plane connections (#359), for a zone's New issue…: none when there are none. */
  async plane(project: string): Promise<{ id: string; identifier: string }[]> {
    try {
      const v = await call<TrackerConnections>("GET", `/api/projects/${enc(project)}/trackers`);
      return v.connections.filter((c) => c.purge_after === null).map((c) => ({ id: c.id, identifier: c.identifier }));
    } catch {
      return [];
    }
  },
  /** A person's new item in a Plane connection: lands at once; its `fi_` id is `item`. */
  planeCreate: (project: string, connection: string, title: string) =>
    call<TrackerWriteDone>("POST", `/api/projects/${enc(project)}/trackers/${enc(connection)}/writes`, { kind: "create", connection: null, title, body: null, state: null }),
  /** The board's thread (made the first time someone opens it, or when the project's `views` are read): the room
   * the platform pushes a change on, so a view hears of it live. */
  thread: (id: string) => chat.openObject(id),
};
