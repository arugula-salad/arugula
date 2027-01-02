// `/p/:project/boards` and `/p/:project/boards/:board` (boards,
// step 2): a project's boards, and one, on the list page (Arugula #1128): the
// boards in the list, the one selected in the middle. `/boards` (#339): every project's,
// a group a project on the same list (Arugula #1131), where the rail's Boards goes. A board is the platform's object
// (crates/platform/src/boards.rs): zones of rows, each pointing at an issue,
// a PR, a run, a workspace or an agent block, with a note and a status.
// The view is shared with the board block (../../shared/boards/view).
// Boards are on for everyone (they left Labs, #191).

import { useEffect, useState } from "preact/hooks";
import { platformFetch } from "../../shared/maintenance";
import type { BoardView, ProjectBoard } from "../../shared/proto";
import { BoardPanel } from "../../shared/boards/view";
import { openTab } from "../../shared/docs/doc-actions";
import { DocPage } from "./docs";
import { boards } from "../../shared/boards/store";
import { useBoardPins } from "../../shared/place-layout";
import { boardMatches, epicLine, firstLine, NOT_STARTED } from "../../shared/boards/text";
import { boardsTab, NEED_WORD, rowWords, initiativeSays, type Initiative, type RowNeed, type Urgent } from "../../shared/boards/initiatives";
import { usePhone, useSubscribe } from "../../shared/ui/hooks";
import { ChevronIcon, StarIcon } from "../../shared/ui/icons";
import { BlockLoading, EmptyLine, EmptyState } from "../../shared/ui/block-states";
import { Card } from "../../shared/ui/card";
import { ListPage, TIME_SORTS, useListSort, type ListGroup, type ListRowParts, type TimeSort } from "../../shared/ui/list-page";
import { Modal } from "../../shared/ui/modal";
import { PageHeader } from "../../shared/ui/page-header";
import { SearchField } from "../../shared/ui/search-field";
import { homes, names } from "../links";
import { follow, go, pathOf } from "../router";
import { RunPage } from "./runs";
import { SectionHead } from "../../shared/ui/section-head";
import { controlOrigin, session, type PlatformProject } from "../session";
import { blindLine, blindMachines, type Grant } from "../settings/grants";
import { toast } from "../toast";
import { roleIn } from "../settings/environments";
import { IssueList, mayWrite, useIssueHome } from "./issues";
import type { IssueFilter } from "../../shared/issues/text";
import { Missing } from "./project";
import { where } from "../where";
import { NotOnBoard, dropWhere, useTriage } from "./triage";
import { IdChip } from "../../shared/kit/avatar";
import { WorkFrame } from "../../shared/kit/work-frame";
import { WorkList, type Sibling } from "../../shared/kit/work-list";

/** The reads in flight, by project: the bar, the project's home and a page
 * all ask for the same list at once, and share the one request. */
const reading = new Map<string, Promise<ProjectBoard[]>>();
/** Each project's list as it was last read, and when: a list opened within
 * `FRESH_MS` of that shares it instead of asking again, and any list starts
 * from it while it reads (Arugula #2043). */
const lastRead = new Map<string, { at: number; list: ProjectBoard[] }>();
const FRESH_MS = 2_000;
function readBoards(project: string): Promise<ProjectBoard[]> {
  const last = lastRead.get(project);
  if (last && Date.now() - last.at < FRESH_MS) return Promise.resolve(last.list);
  let r = reading.get(project);
  if (!r) {
    r = boards.list(project).then((l) => {
      lastRead.set(project, { at: Date.now(), list: l.boards });
      return l.boards;
    });
    reading.set(project, r);
    const done = () => void reading.delete(project);
    r.then(done, done);
  }
  return r;
}

/** The lists on screen, by project: `boardsChanged` tells them to read again. */
const watching = new Map<string, Set<() => void>>();

/** Read `project`'s boards again with `read` when they change. */
function watch(project: string, read: () => void) {
  const at = watching.get(project) ?? new Set();
  at.add(read);
  watching.set(project, at);
}

/** The project's boards moved (a row was added): every `useBoards` of it reads them again, keeping what it shows until they answer. */
export function boardsChanged(project: string): void {
  lastRead.delete(project);
  for (const again of watching.get(project) ?? []) again();
}

/** The project's boards, `null` while they load, none when they can't be
 * read. Asked of no project (`undefined`), it reads nothing. */
export function useBoards(project: string | undefined): ProjectBoard[] | null {
  const kept = (p: string | undefined) => (p ? (lastRead.get(p)?.list ?? null) : null);
  const [list, setList] = useState<ProjectBoard[] | null>(() => kept(project));
  useEffect(() => {
    setList(kept(project));
    if (!project) return;
    let live = true;
    const read = () =>
      readBoards(project).then(
        (l) => live && setList(l),
        () => live && setList((was) => was ?? []),
      );
    void read();
    watch(project, read);
    return () => {
      live = false;
      watching.get(project)?.delete(read);
    };
  }, [project]);
  return list;
}

/** The sort this browser left on, for both lists of boards: Updated until someone chooses Created (Arugula #1369). */
const useBoardSort = () => useListSort<TimeSort>("boards-sort", TIME_SORTS);

/** `boards` newest first by the time they're sorted by. The sort is stable, so equal times keep their order. */
const newest = (boards: ProjectBoard[], by: TimeSort) => [...boards].sort((a, b) => (by === "created" ? b.created_at - a.created_at : b.updated_at - a.updated_at));

/** The filter box above a list of boards (#546): the page's search (`/`). */
function BoardFilter({ q, setQ }: { q: string; setQ: (q: string) => void }) {
  return <SearchField class="board-filter" value={q} onValue={setQ} label="Filter boards" placeholder="Filter boards by title, epic key or goal" slash data-boards-filter />;
}

/** `/boards` and `/boards/:board`, every project's boards on one list
 * until Lift 5a (Go to… finds a board now): kept as addresses (aru-082).
 * `/boards` goes to the current project's Boards (else your first
 * project's) as the address is put right (`movedPage`, ../page); a
 * board's goes to its page, once one of your projects says it's there,
 * and says so when none does. */
export function AllBoardsPage({ board }: { board?: string }) {
  useSubscribe((fn) => session.subscribe(fn));
  const [lost, setLost] = useState(false);
  const ids = session.projects.map((p) => p.id);
  const key = ids.join(",");
  useEffect(() => {
    if (!ids.length || !board) return;
    let live = true;
    setLost(false);
    void Promise.all(ids.map((p) => readBoards(p).then((l) => (l.some((b) => b.id === board) ? p : null), () => null))).then((homes) => {
      const home = homes.find(Boolean);
      if (!live) return;
      if (home) go(pathOf({ page: "board", project: home, board }, names), true);
      else setLost(true);
    });
    return () => void (live = false);
  }, [board, key]);
  if (session.state === "ready" && !ids.length) return <EmptyState where="page" title="No boards yet." why="A board follows a goal across its issues and PRs. Make one on a project's Boards page." />;
  if (lost) return <EmptyState where="page" data-all-boards-missing={board} title="That board isn't here." why="It's in none of your projects, or it's gone." />;
  return <BlockLoading inline what="boards" />;
}

/** `/p/:project/boards`, `/p/:project/boards/:board` (that board's row
 * selected) and `/p/:project/triage` (Not on a board's row selected): one page,
 * so going between them keeps the list as it is. */
export function BoardsPage({ project, board, triage, issues, adding }: { project: string; board?: string; triage?: boolean; issues?: IssueFilter; adding?: boolean }) {
  useSubscribe((fn) => session.subscribe(fn));
  const p = session.project(project);
  if (!p) return <Missing what="That project isn't one of yours (or it's gone)." />;
  return board ? <BoardDesk key={board} p={p} id={board} /> : <BoardList p={p} triage={triage} issues={issues} adding={adding} />;
}

/** The names of the machines of the reader's whose agents can't see the project's boards (#313); none while the grants load or when they can't be read. */
function useBlindMachines(project: string, may: boolean): string[] {
  const [blind, setBlind] = useState<string[]>([]);
  useEffect(() => {
    setBlind([]);
    if (!may) return;
    let live = true;
    void platformFetch("/api/grants", { credentials: "same-origin" })
      .then((r) => (r.ok ? (r.json() as Promise<{ grants: Grant[] }>) : null))
      .then((v) => live && v && setBlind(blindMachines(v.grants, project)))
      .catch(() => {});
    return () => void (live = false);
  }, [project, may]);
  return blind;
}

/** A quiet line under the header when some of the reader's machines have no Boards grant over the project (#313): their agents' first `board_read` would be refused. It only points at Settings → This machine → Agents' grants, where the grant is given. */
function BlindMachines({ project, may }: { project: string; may: boolean }) {
  const line = blindLine(useBlindMachines(project, may));
  if (!line) return null;
  const to = pathOf({ page: "settings", scope: "machine", section: "agents" }, names);
  return (
    <p class="dim" data-boards-blind>
      {line}{" "}
      <a href={to} data-boards-blind-link onClick={(e) => follow(e, to)}>
        Let them
      </a>
    </p>
  );
}

/** Not on a board's row: pinned first in the Boards list (Arugula #1130), whatever the search, while it has any (Lift 5a). */
const LOOSE = { loose: true } as const;
const LOOSE_KEY = "loose";
/** All issues' row, last before Done (Lift 5a): the project's issues, the Issues page that was. */
const ALL = { all: true } as const;
const ALL_KEY = "all";
/** An initiative's urgent row, folded open under it on a phone (Arugula #2117). */
type UrgentRow = { urgent: Urgent; board: string };
type BoardRow = ProjectBoard | typeof LOOSE | typeof ALL | UrgentRow;
const isLoose = (r: BoardRow): r is typeof LOOSE => "loose" in r;
const isAll = (r: BoardRow): r is typeof ALL => "all" in r;
const isUrgent = (r: BoardRow): r is UrgentRow => "urgent" in r;

/** How an urgent row's word is coloured, as the Overview's are. */
const STANDING: Record<RowNeed, string> = { needs: "asks", review: "review", blocked: "failing", doing: "working" };

/** The project's open boards' views, for a phone's initiatives (Arugula
 * #2117): read once the list is, and again as it changes; null until
 * they're read, or from a hub that can't. */
function useViews(project: string, list: ProjectBoard[] | null, on: boolean): BoardView[] | null {
  const [views, setViews] = useState<BoardView[] | null>(() => (on ? (boards.keptViews(project) ?? null) : null));
  useEffect(() => {
    if (!on || list === null) return;
    let live = true;
    void boards.views(project).then(
      (v) => live && v && setViews(v),
      () => {},
    );
    return () => void (live = false);
  }, [project, on, list]);
  return views;
}

/** A project's boards on the list page (Arugula #1128): a row a board, its
 * progress as `13/18` and the lanes' bar, From Plane and Done (folded) as
 * groups; the board itself in the middle. Not on a board is the first row,
 * with its count (Arugula #1130): selected, its issues go in the middle, and
 * one dragged onto a board's row goes on that board. */
function BoardList({ p, triage, issues, adding }: { p: PlatformProject; triage?: boolean; issues?: IssueFilter; adding?: boolean }) {
  const list = useBoards(p.id);
  const [q, setQ] = useState("");
  const [making, setMaking] = useState(false);
  const [unfolded, setUnfolded] = useState(false);
  const [sort, setSort] = useBoardSort();
  // A phone opens on initiatives (Arugula #2117, B1) until you search.
  const b1 = usePhone() && !q.trim();
  const views = useViews(p.id, list, b1);
  const [othersOpen, setOthersOpen] = useState(false);
  const [unfoldedRows, setUnfoldedRows] = useState<ReadonlySet<string>>(new Set());
  const foldRows = (id: string) => setUnfoldedRows((was) => (was.has(id) ? new Set([...was].filter((x) => x !== id)) : new Set([...was, id])));
  const tri = useTriage(p.id, () => boardsChanged(p.id));
  // The boards pinned on the Overview: one pin, shown and changed on both pages (Arugula #2389).
  const { pinned, pin } = useBoardPins(p.id, (why) => toast(`Couldn't pin: ${why}`));
  const pins = new Set(pinned ?? []);
  const all = list ?? [];
  const open = all.filter((b) => b.closed_at == null);
  const matching = newest(all.filter((b) => boardMatches(b, q)), sort);
  // Pinned whatever they're doing, closed ones too, in the order they were pinned (as the Overview has them).
  const pinnedRows = (pinned ?? []).flatMap((id) => matching.filter((b) => b.id === id));
  const shown = matching.filter((b) => !pins.has(b.id));
  const done = shown.filter((b) => b.closed_at != null);
  const live = shown.filter((b) => b.closed_at == null);
  const made = live.filter((b) => !b.source);
  const plane = live.filter((b) => b.source);
  const fromPlane = [...plane.filter((b) => b.source?.started), ...plane.filter((b) => !b.source?.started)];
  const total = tri.whole;
  const home = useIssueHome(p.id);
  // Not on a board is there from the first paint, its count filling in when it's read, so the list keeps its shape (Arugula #2389).
  const loose = { key: LOOSE_KEY, items: [LOOSE] };
  const doneGroup: ListGroup<BoardRow> = { title: "Done", key: "done", items: done, fold: { open: unfolded || !!q.trim(), toggle: () => setUnfolded(!unfolded) }, attrs: { "data-boards-done": "" } };
  // On a phone: the initiatives (boards with a goal), each folding open its urgent rows; the boards with no goal one folded line, then Not on a board, All issues and Done. With no initiative, the boards take their place.
  const tab = boardsTab(all.filter((b) => !pins.has(b.id)), views);
  const lead = tab.initiatives.length ? tab.initiatives : tab.others;
  const rest = tab.initiatives.length ? tab.others : [];
  const stand = new Map([...lead, ...rest].map((i) => [i.board.id, i] as const));
  const restNeeds = rest.filter((i) => i.needs > 0).length;
  const pinnedGroup: ListGroup<BoardRow> = { title: "Pinned", key: "pinned", items: pinnedRows, attrs: { "data-boards-pinned": "" } };
  const groups: ListGroup<BoardRow>[] = b1
    ? [
        pinnedGroup,
        { title: tab.initiatives.length ? "Initiatives" : "Boards", key: "initiatives", n: lead.length, items: lead.flatMap((i) => [i.board, ...(unfoldedRows.has(i.board.id) ? i.urgent.map((urgent) => ({ urgent, board: i.board.id })) : [])]), attrs: { "data-boards-initiatives": "" } },
        { title: "Other boards", key: "others", items: rest.map((i) => i.board), detail: restNeeds ? initiativeSays({ needs: restNeeds, blocked: 0 }) : undefined, fold: { open: othersOpen, toggle: () => setOthersOpen(!othersOpen) }, attrs: { "data-boards-others": "" } },
        loose,
        { key: ALL_KEY, items: [ALL] },
        doneGroup,
      ]
    : [loose, pinnedGroup, { items: made }, { title: "From Plane", key: "plane", items: fromPlane, attrs: { "data-boards-plane": "" } }, { key: ALL_KEY, items: [ALL] }, doneGroup];
  const boardPath = (id: string) => pathOf({ page: "board", project: p.id, board: id }, names);
  const loosePath = pathOf({ page: "triage", project: p.id }, names);
  const allPath = pathOf({ page: "issues", project: p.id }, names);
  // Not on a board's row and All issues' are selected by their own addresses; a board opens on its own page (Lift 5a).
  const select = triage ? LOOSE_KEY : issues ? ALL_KEY : null;
  // An urgent row opens its issue, else its board.
  const urgentPath = (u: UrgentRow) => (u.urgent.row.pointer.kind === "issue" ? pathOf({ page: "issue", project: p.id, issue: u.urgent.row.pointer.id }, names) : boardPath(u.board));
  const pick = (r: BoardRow) => (isLoose(r) ? go(loosePath) : isAll(r) ? go(allPath) : isUrgent(r) ? go(urgentPath(r)) : go(boardPath(r.id)));
  const status =
    list === null ? (
      <BlockLoading inline what="boards" />
    ) : all.length === 0 ? (
      <EmptyState where="page" title="No boards yet." why={`A board follows a goal across its issues and PRs.${mayWrite(p) ? " Make one with New board." : ""}`} />
    ) : matching.length === 0 ? (
      <EmptyLine data-boards-filter-none>No board matches “{q.trim()}”.</EmptyLine>
    ) : undefined;
  return (
    <div class="boards-page" data-boards-page data-boards {...dropWhere(tri, (e) => {
      const el = (e.target as Element | null)?.closest?.<HTMLElement>("[data-board-item]");
      const b = el && open.find((x) => x.id === el.dataset.boardItem);
      return el && b ? { el, board: b } : null;
    })}>
      <ListPage<BoardRow>
        label="Boards"
        splitKey="platform-boards"
        header={
          <>
            <PageHeader
              title="Boards"
              actions={
                mayWrite(p) && (
                  <button type="button" class="secondary small" data-board-new-open onClick={() => setMaking(true)}>
                    New board
                  </button>
                )
              }
            />
            <BlindMachines project={p.id} may={roleIn(p) !== "viewer"} />
            {making && <NewBoard p={p} done={() => setMaking(false)} />}
          </>
        }
        searchLabel="Filter boards by title, epic key or goal"
        query={q}
        setQuery={setQ}
        // Initiatives keep their own order: what needs you first.
        sort={b1 ? undefined : { options: TIME_SORTS, value: sort, onSort: setSort }}
        groups={groups}
        keyOf={(r) => (isLoose(r) ? LOOSE_KEY : isAll(r) ? ALL_KEY : isUrgent(r) ? `${r.board}/${r.urgent.row.id}` : r.id)}
        previewOn="click"
        select={select}
        opened={!!triage || !!issues}
        // The address follows the row, so a board's link is the page with its row selected; from Not on a board, Back returns there.
        onSelect={pick}
        onOpen={pick}
        // Under Not on a board's row, which is always there.
        below={status && <div class="list-status">{status}</div>}
        row={(r): ListRowParts => {
          if (isLoose(r))
            return {
              dense: true,
              name: "Not on a board",
              title: "Not on a board",
              age:
                total !== null ? (
                  <span data-boards-loose-n>{total.toLocaleString()}</span>
                ) : (
                  !tri.error && (
                    <span class="dim" aria-label="Counting" data-boards-loose-counting>
                      …
                    </span>
                  )
                ),
              attrs: { "data-boards-loose": "", ...(total === null && !tri.error ? { "aria-busy": "true" } : {}) },
            };
          if (isAll(r))
            return {
              dense: true,
              name: "All issues",
              title: "All issues",
              age: home && <span data-boards-all-n>{home.native_issues.toLocaleString()}</span>,
              attrs: { "data-boards-all": "" },
            };
          if (isUrgent(r)) return urgentRow(r);
          const i = b1 ? stand.get(r.id) : undefined;
          // The pin beside the tally: not `actions`, which says the row has a menu.
          const withPin = (parts: ListRowParts): ListRowParts => (pinned ? { ...parts, age: <>{parts.age}{pinTarget(r, pins.has(r.id), pin)}</> } : parts);
          if (i) return { ...withPin(initiativeRow(i, unfoldedRows.has(r.id), () => foldRows(r.id))), attrs: { "data-board-item": r.id, "data-initiative": r.id, "data-drop-target": "" } };
          return { ...withPin(boardRow(r)), attrs: { "data-board-item": r.id, ...(r.closed_at == null ? { "data-drop-target": "" } : {}) } };
        }}
        preview={(r) => (isLoose(r) ? <NotOnBoard p={p} tri={tri} open={open} /> : isAll(r) ? <IssueList p={p} filter={issues ?? {}} adding={adding} /> : null)}
      />
    </div>
  );
}

/** A board's pin at its row's end (Arugula #2389): the Overview's, so a
 * board pinned here is pinned there. A row is one option, so this is a
 * target, not a button: a click pins or unpins, and doesn't open the board. */
function pinTarget(b: ProjectBoard, on: boolean, pin: (board: string, on: boolean) => void) {
  return (
    <span
      class="row-more board-pin"
      aria-hidden="true"
      title={on ? "Pinned: first here and on the Overview. Unpin" : "Pin: first here and on the Overview"}
      data-board-pin={b.id}
      data-pinned={on ? "" : undefined}
      onClick={(e) => {
        e.stopPropagation();
        pin(b.id, !on);
      }}
      onDblClick={(e) => e.stopPropagation()}
    >
      <StarIcon on={on} size="xs" />
    </span>
  );
}

/** A board's row, on a project's Boards and on every project's (Arugula
 * #1128, #1131): its title, its progress as `13/18` and the lanes' bar; a
 * Plane epic's not started yet says so. */
function boardRow(b: ProjectBoard): ListRowParts {
  const e = epicLine(b.progress);
  return {
    dense: true,
    name: b.title,
    title: (
      <span data-board-title>
        <IdChip id={b.id} />{b.title}
      </span>
    ),
    tags: b.source && !b.source.started && b.closed_at == null && (
      <span class="dim board-item-waiting" data-board-not-started>
        {NOT_STARTED}
      </span>
    ),
    age: (
      <span title={e.words} data-board-tally>
        {b.progress.done}/{b.progress.total}
      </span>
    ),
    mark: b.progress.total > 0 && (
      <span class="board-bar board-item-bar" role="progressbar" aria-valuemin={0} aria-valuemax={b.progress.total} aria-valuenow={b.progress.done} aria-label={e.words} data-board-progress>
        {e.segments.map((s) => (
          <i key={s.lane} data-lane={s.lane} style={{ width: `${s.pct}%` }} />
        ))}
      </span>
    ),
    attrs: { "data-board-item": b.id },
  };
}

/** An open board on a phone's Boards (Arugula #2117, B1): its row, with its
 * goal's first line, how many rows need you and how many are blocked, and
 * the first that needs you; ▸ at the row's end folds its urgent rows open
 * under it, without opening the board, and the rest opens it (Arugula
 * #2292). */
function initiativeRow(i: Initiative, open: boolean, fold: () => void): ListRowParts {
  const b = i.board;
  const goal = firstLine(b.goal);
  return {
    ...boardRow(b),
    // With nothing to fold, its place stays, so the tallies line up, and a tap there opens the board.
    fold: !i.urgent.length ? (
      <span class="list-row-fold" />
    ) : (
      // A row is one option, so this is a target, not a button: a tap folds, and doesn't open the board.
      <span
        class="row-more list-row-fold"
        aria-hidden="true"
        data-initiative-fold={open ? "open" : "shut"}
        onClick={(e) => {
          e.stopPropagation();
          fold();
        }}
        onDblClick={(e) => e.stopPropagation()}
      >
        <ChevronIcon open={open} size="xs" />
      </span>
    ),
    detail: (
      <>
        {goal && <span data-initiative-line>{goal}</span>}
        {i.read && (
          <span data-initiative-line data-initiative-says>
            <span data-standing={i.needs ? "asks" : i.blocked ? "failing" : undefined}>{initiativeSays(i)}</span>
            {i.top && ` · ${rowWords(i.top.row)}`}
          </span>
        )}
      </>
    ),
  };
}

/** An initiative's urgent row, folded open under it: what it is, and why it's urgent. */
function urgentRow({ urgent: u, board }: UrgentRow): ListRowParts {
  const words = rowWords(u.row);
  return {
    dense: true,
    name: words,
    title: words,
    age: <span data-standing={STANDING[u.need]}>{NEED_WORD[u.need]}</span>,
    attrs: { "data-initiative-row": `${board}/${u.row.id}`, "data-initiative-need": u.need },
  };
}

/** New board: a title, in the page's project, then its row selected. */
function NewBoard({ p, done }: { p: PlatformProject; done: () => void }) {
  const [title, setTitle] = useState("");
  const [busy, setBusy] = useState(false);
  const make = async (e: Event) => {
    e.preventDefault();
    if (!title.trim() || busy) return;
    setBusy(true);
    try {
      const v = await boards.create(p.id, title.trim());
      done();
      boardsChanged(p.id);
      go(pathOf({ page: "board", project: p.id, board: v.board.id }, names));
    } catch (err) {
      toast(`Couldn't make the board: ${(err as Error).message}`);
      setBusy(false);
    }
  };
  return (
    <Modal
      title="New board"
      close={done}
      onSubmit={(e) => void make(e)}
      root={{ "data-board-new-dialog": true }}
      buttons={
        <>
          <button type="button" class="secondary" onClick={done}>
            Cancel
          </button>
          <button type="submit" class="primary" data-board-new disabled={busy || !title.trim()}>
            Make a board
          </button>
        </>
      }
    >
      <input class="field" type="text" value={title} maxLength={120} placeholder="Its title" aria-label="New board's title" data-board-new-title autoFocus onInput={(e) => setTitle(e.currentTarget.value)} />
    </Modal>
  );
}

/** The project's open boards' views, as far as they've been read: for how
 * many of each board's rows want you. */
function useOpenViews(project: string, on: boolean): BoardView[] | null {
  const [views, setViews] = useState<BoardView[] | null>(() => boards.keptViews(project) ?? null);
  useEffect(() => {
    if (!on) return;
    let live = true;
    void boards.views(project).then(
      (v) => live && v && setViews(v),
      () => {},
    );
    return () => void (live = false);
  }, [project, on]);
  return views;
}

/** Beside a board: the project's open boards, the ones with rows that want you first. */
export function BoardSiblings({ project, board }: { project: string; board: string }) {
  const list = useBoards(project);
  const views = useOpenViews(project, list !== null);
  const tab = list ? boardsTab(list, views) : null;
  const items: Sibling[] | null = tab
    ? [...tab.initiatives, ...tab.others].map((i) => ({
        key: i.board.id,
        title: i.board.title,
        href: pathOf({ page: "board", project, board: i.board.id }, names),
        meta: [i.needs ? `${i.needs} need${i.needs === 1 ? "s" : ""} you` : `${i.board.progress.done}/${i.board.progress.total}`],
        need: i.needs > 0,
      }))
    : null;
  return <WorkList label="Boards" all={pathOf({ page: "boards", project }, names)} items={items} current={board} empty="No open boards" go={follow} data-work-list-of="boards" />;
}

/** One board on its own page (Lift 5a): the desk, with the board's Docs as tabs (drawn as the Docs page draws one) and Workers in its ⋯. */
function BoardDesk({ p, id }: { p: PlatformProject; id: string }) {
  // The project's boards beside it (Arugula #2467); its lead is in the desk's own column.
  const phone = usePhone();
  return (
    <WorkFrame class="boards-work" ownFocus list={phone ? undefined : <BoardSiblings project={p.id} board={id} />} agent={null}>
      <div class="boards-board" data-board-page={id}>
        <BoardPanel
          placement="desk"
          id={id}
          write={mayWrite(p)}
          platform={(path) => path}
          keepInUrl
          // Each card's sessions on its row: the Sessions page folded into the board (Arugula #1082).
          cardSessions
          // A board moved to another project (Arugula #972): the page's address goes to its new one.
          onProject={(home) => (home !== p.id ? homes.set(id, home) : where.boardRead())}
          // Closed, reopened, renamed or moved on: the lists of boards and the crumb follow (Arugula #1159).
          onBoard={() => (boardsChanged(p.id), where.boardRead())}
          docTab={(doc, more, pane) => <DocPage project={p.id} doc={doc} more={more} place={pane ? "pane" : "max"} />}
          runTab={(run) => <RunPage project={p.id} run={run} pane />}
          // A tile's body opens its card's page (#1520).
          openCard={(issue) => go(pathOf({ page: "issue", project: p.id, issue }, names))}
          // The swarm is the shell's, on control's page (#466).
          extra={[{ label: "Workers", external: true, hint: "This board's agents in the swarm", run: () => openTab(`${controlOrigin()}/#swarm=board:${id}`), attrs: { "data-board-workers": "" } }]}
        />
      </div>
    </WorkFrame>
  );
}

/** The project home's list of boards (`list`, from `useBoards`): nothing
 * while the flag is off. */
export function ProjectBoards({ p, list }: { p: PlatformProject; list: ProjectBoard[] | null }) {
  const [q, setQ] = useState("");
  if (list === null) return null;
  const all = pathOf({ page: "boards", project: p.id }, names);
  return (
    <>
      <SectionHead title="Boards" all={all} onAll={(e) => follow(e, all)} data="project-boards-link" />
      {list.length === 0 && <EmptyState where="page" title="No boards yet." why="A board follows a goal across its issues and PRs." />}
      {list.length > 0 && <BoardFilter q={q} setQ={setQ} />}
      <BoardItems p={p} list={list} q={q} />
    </>
  );
}

/** One board in a list, a compact card: its title (the whole card is the link), the goal's first line (a closed board has the done note's instead), the bar and its words. A Done board's has no bar. */
function BoardItem({ p, b, waiting }: { p: PlatformProject; b: ProjectBoard; waiting?: boolean }) {
  const to = pathOf({ page: "board", project: p.id, board: b.id }, names);
  const closed = b.closed_at != null;
  const e = epicLine(b.progress);
  const line = firstLine(closed ? b.done_note : b.goal);
  return (
    <Card as="li" data-board-card={b.id}>
      <a href={to} class="card-title" data-board-link={b.id} onClick={(ev) => follow(ev, to)}>
        <IdChip id={b.id} />{b.title}
      </a>
      {waiting && (
        <p class="card-meta" data-board-not-started>
          {NOT_STARTED}
        </p>
      )}
      {line && <p class="card-meta">{line}</p>}
      {!closed && (
        <div class="card-foot" data-board-progress>
          {b.progress.total > 0 && (
            <div class="board-bar" role="progressbar" aria-valuemin={0} aria-valuemax={b.progress.total} aria-valuenow={b.progress.done} aria-label={e.words}>
              {e.segments.map((s) => (
                <i key={s.lane} data-lane={s.lane} style={{ width: `${s.pct}%` }} />
              ))}
            </div>
          )}
          <span>{e.short}</span>
        </div>
      )}
    </Card>
  );
}

/** A project's boards as cards (the project's home, every project's `/boards`): the ones people made, then the open ones that follow a Plane epic under "From Plane" (those whose epic is started first, the rest marked), and the closed ones folded under "Done (N)". */
function BoardItems({ p, list: all, q = "" }: { p: PlatformProject; list: ProjectBoard[]; q?: string }) {
  const list = all.filter((b) => boardMatches(b, q));
  const open = list.filter((b) => b.closed_at == null);
  const done = list.filter((b) => b.closed_at != null);
  const made = open.filter((b) => !b.source);
  const plane = open.filter((b) => b.source);
  const started = plane.filter((b) => b.source?.started);
  const waiting = plane.filter((b) => !b.source?.started);
  return (
    <>
      <ul class="board-list card-grid" data-project-boards>
        {made.map((b) => (
          <BoardItem key={b.id} p={p} b={b} />
        ))}
      </ul>
      {plane.length > 0 && (
        <section class="board-plane-group" aria-labelledby={`plane-boards-${p.id}`} data-boards-plane>
          <h3 id={`plane-boards-${p.id}`}>From Plane</h3>
          <ul class="board-list card-grid">
            {started.map((b) => (
              <BoardItem key={b.id} p={p} b={b} />
            ))}
            {waiting.map((b) => (
              <BoardItem key={b.id} p={p} b={b} waiting />
            ))}
          </ul>
        </section>
      )}
      {done.length > 0 && (
        <details class="board-done-list" data-boards-done open={q.trim() ? true : undefined}>
          <summary>Done ({done.length})</summary>
          <ul class="board-list card-grid">
            {done.map((b) => (
              <BoardItem key={b.id} p={p} b={b} />
            ))}
          </ul>
        </details>
      )}
    </>
  );
}
