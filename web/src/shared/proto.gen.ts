// Generated from crates/proto by `just proto-ts`: don't edit. Change the
// Rust types and run it again; CI checks this file is current.

export type PaneId = number;
export type TabId = number;
export type SessionId = number;
export type NodeId = number;
export type ClientId = number;
export type MachineId = number;

/**
 * One person, team, link or guest that reaches the machine, and as what.
 */
export type AccessRow = { 
/**
 * `owner` (the machine's), `team_owner` (a team's other owner, an
 * owner here), `team_role` (a team member by the roster), `share` (a
 * session share), `team_share` (a member of a team a session was
 * shared with), `link` (a read-only link: to a session, or to one
 * pane), `guest` (an ssh invite), `trust` (minutes to type into one
 * pane).
 */
kind: string, 
/**
 * Whose word: `this_machine` (its own files and memory) or `roster`
 * (the team's signed roster, checked by this machine).
 */
word: string, 
/**
 * What to call them.
 */
who: string, 
/**
 * Their principal id (`account:…`, `tailnet:…`, `team:…`, `link:…`),
 * where there is one.
 */
principal?: string | null, role: Role, 
/**
 * Where they reach: one session, one pane (in `session`), or every
 * session (neither).
 */
session?: number | null, pane?: number | null, 
/**
 * A "from now" share: since when (ms), and nothing before it.
 */
from_ms?: number | null, 
/**
 * When it ends (ms): a link, an invite, trust.
 */
until_ms?: number | null, 
/**
 * A word more: "full use, as an owner" on a hosted machine's editor,
 * how an invite may be used, which team a share came through.
 */
note?: string | null, };

export type AccessSession = { id: number, name: string, };

export type AccessTeam = { id: string, name: string, 
/**
 * Locked: only its owners get in.
 */
locked: boolean, };

/**
 * `GET /api/access` (Arugula #681, the `access.get` operation): who can
 * reach this machine, and as what, from what the machine holds: its owner,
 * the roster it checked itself (team owners as owners, the others by their
 * team role), the session shares in `acl.json` with their floors, links and
 * when they end, ssh guests, and trust live now. The owner's, read-only, and
 * nothing an owner can't read from `GET /api/acl`, `/api/shares`,
 * `/api/guests` and the roster. Each row says whose word it is
 * ([`AccessRow::word`]). This machine's agents' powers are control's word
 * (`GET /api/grants`): the page and `arugula access` add them, labelled so.
 */
export type AccessView = { 
/**
 * `local` (joined to no control), `personal`, `team` or `hosted`.
 */
kind: string, 
/**
 * A hosted machine's purpose: `people` (a workspace), `deploy` (one
 * deploy's box: none of the project's people are admitted, and control
 * routes nobody to it), `snapshot` (a box building a snapshot: its
 * people are admitted, and control routes nobody to it) or `both`.
 */
purpose?: string | null, 
/**
 * The machine's name, and (joined) its device id in control's
 * directory and that control's URL: what its agents' powers are
 * listed under there, and where.
 */
name: string, machine?: string | null, control?: string | null, 
/**
 * A team machine's team, or a hosted machine's project's.
 */
team?: AccessTeam | null, 
/**
 * Guest SSH access: the setting (`None`: this build has no guest ssh).
 */
guest_ssh?: boolean | null, 
/**
 * The sessions, so a row's session has a name.
 */
sessions: Array<AccessSession>, 
/**
 * Who can reach it, the owner first.
 */
rows: Array<AccessRow>, 
/**
 * What holds for the whole machine, in sentences: a locked team, a
 * hosted machine's editors having full use.
 */
notes: Array<string>, };

/**
 * One of this machine's named ACP agents (Arugula #1598): a short name an
 * approval card can start, and the command line it runs. Kept by the
 * daemon in its own settings, owner only.
 */
export type AcpAgent = { 
/**
 * Lowercase `a-z`, `0-9` and `-`, 1 to 32 characters; never `claude`
 * or `codex`.
 */
name: string, 
/**
 * The command line, split on whitespace with simple quotes.
 */
command: string, };

/**
 * `GET /api/agents/acp` (Arugula #1598): this machine's named ACP agents,
 * by name.
 */
export type AcpAgents = { agents: Array<AcpAgent>, };

/**
 * `POST /api/attention/act`: do something about one pane's reason, or
 * several at once ("allow all 3", "dismiss all 11"). Each pane needs
 * editor on its session.
 */
export type ActRequest = { action: Action, pane?: number, panes?: Array<number>, 
/**
 * The ask it answers (`AskRef::id`); without one, whatever the pane
 * asks now.
 */
id?: string, 
/**
 * `answer`: the card's fields.
 */
content?: Record<string, unknown>, 
/**
 * `allow`: `once` (default) or `always`.
 */
option?: string, 
/**
 * `allow` `always` for Claude Code in a terminal (M29): which of its
 * suggestions to keep (default the first).
 */
suggestion?: number, 
/**
 * `deny`: why, for the agent.
 */
message?: string, 
/**
 * `accept` (M28): the file as it should be saved, when someone
 * changed the proposal first.
 */
text?: string, };

export type ActResponse = { results: Array<ActResult>, };

export type ActResult = { pane: number, ok: boolean, error?: string, };

/**
 * Something done about a reason (`POST /api/attention/act`).
 */
export type Action = "allow" | "deny" | "answer" | "dismiss" | "continue" | "accept" | "reject" | "rerun" | "expire" | "deliver";

/**
 * How much a pane prints (M23).
 */
export type Activity = { 
/**
 * Bytes of output a second, over the last second or so.
 */
bps: number, 
/**
 * When it last printed anything (ms since the epoch); 0: not since
 * the daemon started.
 */
last_ms: number, };

/**
 * One line of the card *What your agent can do here*: `GET /api/agent-can`
 * (the `agent_can.get` operation). The daemon's MCP tools each have one,
 * or are part of another's, and only those this machine offers are sent:
 * their Labs flags, a forge login here, control and its grants, as the
 * agent's `capabilities` says.
 */
export type AgentCan = { 
/**
 * The MCP tool it is (`show`, `doc`).
 */
tool: string, 
/**
 * The rest of "Ask it to …".
 */
ask: string, 
/**
 * A prompt to copy.
 */
example: string, };

/**
 * The agent working on an issue, and what it made.
 */
export type AgentLink = { branch: string, 
/**
 * The worktree, absolute.
 */
worktree: string, 
/**
 * What the branch was made from.
 */
base: string, 
/**
 * The agent block.
 */
block: number, 
/**
 * `claude`, `codex`, …
 */
agent: string, at_ms: number, 
/**
 * Its pull request, once there is one (found once).
 */
pr?: number, pr_url?: string, 
/**
 * The PR block opened beside the agent.
 */
pr_block?: number, };

/**
 * What teammates and their agents may learn of this machine's sessions
 * (#577): when an agent asks which ones it can `@machine/name`, and in the
 * strip at the top of a thread (#646). Only with agent mentions on; off,
 * they learn nothing whatever this says.
 */
export type AgentListing = "none" | "names" | "work";

export type Arch = "x86_64" | "aarch64" | "other";

/**
 * The open question or approval behind an `ask` reason.
 */
export type AskRef = { 
/**
 * What `allow`, `deny` and `answer` name (a permission request's id, or
 * a question's).
 */
id: string, 
/**
 * `approve` (allow or deny it) or `question` (answer or skip it).
 */
what: AskWhat, 
/**
 * Who asks: the agent (`claude`, `managoat`, …).
 */
agent: string, 
/**
 * A permission's tool (`Bash`, `Edit`…), when it's known (#857).
 */
tool?: string, 
/**
 * A question's choices (#859): Claude's AskUserQuestion `questions`
 * (`question`, `header`, `multiSelect`, `options`), so a card away from
 * the pane can be answered with them. Boxed: a
 * reason rides in every attention event.
 */
questions?: import("./ask").Question[], };

export type AskWhat = "approve" | "question";

export type AttachPane = { pane: number, 
/**
 * Offset just past the last byte the client has, or `None` for a fresh
 * view.
 */
offset: number | null, 
/**
 * At most this many rows of scrollback in a snapshot: what the client
 * keeps (`None`: all of it). After a [`ServerMsg::Resync`], `0`: the
 * client keeps what it has and needs only the screen.
 */
history?: number, };

/**
 * Whether a pane wants you: the cheap version of an "agent block".
 */
export type Attention = "idle" | "working" | "needs_input" | "done";

/**
 * What a block is; where one runs is its `host`, not its type. All types
 * share one id space (`%N`) and one place in the layout tree.
 */
export type BlockType = "terminal" | "browser" | "agent" | "editor" | "diff" | "file" | "remote" | "workspace" | "app" | "forge" | "invite" | "agents" | "doc" | "chat" | "team_chat" | "board" | "embed";

/**
 * [`BOARD_ENTRIES_MANY`]' body: exactly one of `pointers` (those items) or
 * `untriaged` (everything that matches, but the `except` pointers). More
 * than [`ADD_MANY_MAX`] is refused, 400: narrow the filter.
 */
export type BoardAddMany = { pointers?: Array<BoardPointer>, untriaged?: BoardUntriagedQuery, 
/**
 * With `untriaged`: pointers to leave out.
 */
except?: Array<BoardPointer>, };

/**
 * [`BOARD_ENTRIES_MANY`]' answer.
 */
export type BoardAddedMany = { 
/**
 * Rows made. An item on the board already isn't counted.
 */
added: number, 
/**
 * PRs attached to the row of the issue they close, as a single add does.
 */
attached: number, board: BoardView, };

/**
 * An ask that was answered, or withdrawn, kept in the row's history.
 */
export type BoardAnsweredAsk = { id: string, question: string, answer: string, asked_by: string, answered_by: string, answered_at: number, 
/**
 * An agent's card on the row's issue (Arugula #1469): `todo` (its
 * `question` is what it asked to be done, its `answer` Done or
 * Can't) or `approval` (Approve or Deny); `withdrawn` (Arugula
 * #1627): a board ask taken back unanswered, its `answer`
 * [`ASK_WITHDRAWN`], `answered_by` who took it back (a person, or an
 * agent and its machine) and `note` why.
 * None: a board ask answered.
 */
kind?: string, 
/**
 * A to-do's note, as its record keeps it, for its person alone; a
 * withdrawn ask's, for everyone who reads the row.
 */
note?: string, };

/**
 * A question on a row that a person answers on the board (Arugula #367):
 * asked by a person or an agent, or raised by the board itself from the
 * state of the row's items (`raised`, never stored, and with no answer).
 */
export type BoardAsk = { 
/**
 * `ask_…`; a raised ask has none.
 */
id: string, 
/**
 * The account it is for; empty for a raised ask.
 */
who: string, 
/**
 * Who it is for, as the reader's page names them.
 */
who_name: string, question: string, why?: string, 
/**
 * None: free text.
 */
options: Array<string>, recommend?: string, 
/**
 * It asks for an approval (Arugula #2096): only its person's answer
 * approves it, and a close that clears it approves nothing.
 */
approval?: boolean, 
/**
 * Who asked, as a name: a person, or an agent and its machine. Empty
 * for a raised ask.
 */
asked_by: string, 
/**
 * The board raised it, from its items' state, and it clears with its
 * cause: nobody answers it.
 */
raised: boolean, 
/**
 * It is for the reader (a raised ask is for whoever reads the row).
 */
mine: boolean, 
/**
 * The reader may answer it: the person it names, or an owner or editor.
 */
can_answer: boolean, created_at: number, 
/**
 * Its link on the page (Arugula #1581): posted in a chat thread, it
 * unfurls into the ask, answerable there. None for a raised ask.
 */
link?: string, };

/**
 * What an attachment is for.
 */
export type BoardAttachRole = "work" | "proof";

/**
 * Something attached to a row.
 */
export type BoardAttachment = { 
/**
 * `att_` and 32 hex characters.
 */
id: string, role: BoardAttachRole, pointer: BoardPointer, 
/**
 * The item's state now, when the reader may see it: an item they can't
 * read says nothing, as an unreadable row does.
 */
live?: BoardLive | null, 
/**
 * A `Block` pointer's block as its machine last reported it.
 */
block?: BoardBlockState | null, 
/**
 * A block that a newer agent took the row from (`take`): it is an
 * earlier agent whatever it reports, and holds no claim.
 */
released?: boolean, };

/**
 * What a daemon says of one of its own agent blocks, and all it says
 * (aru-116's second ruling): the state word, the branch, the short HEAD,
 * whether it is pushed, how many files are uncommitted and the diffstat.
 * No message text, no file names, no prompts: the type has no field that
 * could carry them. This is the view, read leniently by a daemon; control
 * refuses a body with another field through [`BlockStateReport`].
 */
export type BoardBlockState = { state: BoardBlockWord, 
/**
 * The name its starter or its person gave the block: a board's chip
 * for it. Never the first words of a prompt.
 */
title?: string | null, branch?: string | null, 
/**
 * HEAD, abbreviated.
 */
head?: string | null, pushed?: boolean | null, 
/**
 * How many files are uncommitted.
 */
uncommitted?: number | null, diffstat?: BoardDiffstat | null, };

/**
 * What an agent block is doing (aru-116's second ruling).
 */
export type BoardBlockWord = "working" | "needs_input" | "idle" | "closed";

/**
 * A board block has no methods but `state`.
 */
export type BoardCall = never;

/**
 * Where an item is in its own life, the same words for every source
 * (Arugula #405): Plane's state groups, which a native issue's and a GitHub
 * issue's open and closed map onto. A lane reads it: `completed` and
 * `canceled` are Done, every other category is not.
 */
export type BoardCategory = "triage" | "backlog" | "unstarted" | "started" | "completed" | "canceled";

/**
 * Where a PR's checks are on its head (Arugula #1570), for GitHub's mark:
 * `none` when it has none, which `LiveState::Open` alone can't tell from
 * passed.
 */
export type BoardChecks = "running" | "passed" | "failed" | "none";

/**
 * A board block's config: which board.
 */
export type BoardConfig = { 
/**
 * The board's id, `brd_…`.
 */
board: string, };

/**
 * A `git diff --stat` summary line as numbers: nothing of the files.
 */
export type BoardDiffstat = { files: number, added: number, removed: number, };

/**
 * One Doc of a board: in its strip, or on one row (a row's [`Row::docs`]).
 */
export type BoardDoc = { 
/**
 * `bdc_` and 32 hex characters.
 */
id: string, 
/**
 * [`Pointer::Doc`] or [`Pointer::MachineDoc`].
 */
pointer: BoardPointer, title: string, sections?: number, written?: number, 
/**
 * A project Doc that was deleted.
 */
missing?: boolean, 
/**
 * A machine Doc's machine, by name.
 */
machine_name?: string, 
/**
 * The account that linked it (the owner, for an agent).
 */
added_by: string, 
/**
 * The machine whose agent linked it, if one did.
 */
agent?: ChatAgent, created_at: number, };

/**
 * Zone (a group, in a database; a lane, on the wire) or row.
 */
export type BoardEntryKind = "zone" | "row";

/**
 * A board's standing grant (Arugula #1415, #1416): what its person approved
 * on its "Run this board" card. Its lead runs on `lead_machine`; its issue
 * agents on that machine or `machines`, at most `cap` at once.
 */
export type BoardGrant = { 
/**
 * `grt_…`.
 */
id: string, 
/**
 * The account that gave it, and its name now.
 */
person: string, person_name: string, lead_machine: GrantMachine, 
/**
 * Every machine its issue agents may use: the lead's first.
 */
machines: Array<GrantMachine>, cap: number, 
/**
 * Its issue agents running now (and tickets not attached yet).
 */
running: number, created_at: number, 
/**
 * When it lapses; absent: when the board closes.
 */
lapses_at?: number, 
/**
 * The reader gave it, so Revoke is theirs.
 */
mine: boolean, };

/**
 * A named, ordered section of a board that its author sets: a phase, a
 * wave, an area. A row belongs to at most one ([`Row::group`]); a group
 * holds no lane, and a row's lane is the same in any group.
 */
export type BoardGroup = { 
/**
 * `zon_…`.
 */
id: string, 
/**
 * Counts changes to its title.
 */
rev: number, title: string, 
/**
 * Its rows with an issue or a PR, counted as a board's are.
 */
progress: BoardProgress, };

/**
 * Where a row is, worked out on every read from the live state of its
 * items and never stored (aru-125). Each is the furthest that applies, in
 * the order `done`, `review`, `doing`, `next`.
 */
export type BoardLane = "next" | "doing" | "review" | "done";

/**
 * A lane a person set on a row ([`Row::lane_set`]). Deprecated with
 * [`BOARD_ROW_LANE`]: nothing sets one, and no board sends one.
 */
export type BoardLaneSet = { 
/**
 * `next`, `doing` or `review`.
 */
lane: BoardLane, 
/**
 * The account that moved the row.
 */
by: string, at: number, };

/**
 * The session that leads a board: the machine it runs on and its name there,
 * as that machine's daemon matches it (#414).
 */
export type BoardLead = { machine: string, 
/**
 * The machine's name now; empty while it can't be told.
 */
machine_name: string, session: string, 
/**
 * The leading session's pane on its machine, the one the lead was taken
 * from: the page finds the pane by it, not by the name, which a renamed
 * conversation or a pane without a title doesn't match. Absent for a
 * lead an older daemon took.
 */
pane?: number, 
/**
 * When the session took the lead.
 */
at: number, 
/**
 * Whether the session is working now (`true`) or idle (`false`), for
 * a board's dot and `@here` (Arugula #1536); `None` while it can't be
 * told (its machine is away, or a server before it).
 */
active?: boolean, 
/**
 * Whether a post on the board's thread reaches it, when that's known
 * not to: `None` means reachable, or not known (Arugula #1492).
 */
reach?: LeadReach, };

export type BoardList = { project: string, boards: Array<ProjectBoard>, };

/**
 * The item a row points at, as it is now: what the page draws beside the
 * row's own status, and the label of its link.
 */
export type BoardLive = { state: BoardLiveState, 
/**
 * `pr` or `issue` (a mirrored one), `native` for a native issue, or
 * `run`.
 */
kind: string, 
/**
 * `OWNER/NAME` of a mirrored item; absent for a native issue.
 */
repo?: string | null, 
/**
 * A run has none: 0.
 */
number: number, 
/**
 * A run's: how it started (`manual run`).
 */
title: string, 
/**
 * Who an issue or PR is assigned to: a mirrored item's logins, a native
 * issue's names. A run has none.
 */
assignees?: Array<string>, 
/**
 * The item's labels (#547): a native issue's, a mirrored item's, a
 * Plane item's. A run has none.
 */
labels?: Array<string>, 
/**
 * `plane` for a tracker's item; absent for GitHub, native issues and runs.
 */
provider?: string | null, 
/**
 * A tracker item's project key (`ARUGU`: the card reads `ARUGU-12`).
 */
identifier?: string | null, 
/**
 * A tracker item's own state (`In Progress`).
 */
state_name?: string | null, 
/**
 * Where a tracker item is, in the tracker.
 */
url?: string | null, 
/**
 * An issue's status category; a PR and a run have none.
 */
category?: BoardCategory, 
/**
 * A closed native issue that a merged PR closed: the PR
 * (`OWNER/NAME#N`), so a wrong close is easy to spot (Arugula #743).
 */
closed_with?: string, 
/**
 * With `closed_with`, the words of the PR that closed it: `"(#12)" in
 * the title`, `"Closes #12" in the body`, `the branch feat/12-x`,
 * `attached to its board row as work`. Absent for a close from before
 * they were kept.
 */
closed_by?: string, 
/**
 * A PR in its branch's merge queue now (Arugula #766). A repo with no
 * queue, a platform from before it and every other kind say false.
 */
queued?: boolean, 
/**
 * With `queued`: when it entered the queue, in milliseconds.
 */
queued_since?: number, 
/**
 * A PR that left the queue unmerged, and why (`ForgeItem::left_queue`).
 */
left_queue?: LeftQueue, 
/**
 * A PR that is a draft (Arugula #1570). Every other kind, and a
 * platform from before it, say false.
 */
draft?: boolean, 
/**
 * An open PR's checks on its head (Arugula #1570); absent for every
 * other kind, a merged or closed PR, and a platform from before it.
 */
checks?: BoardChecks, 
/**
 * A Plane item whose state disagrees with the row's work (Arugula
 * #1857): Plane says started with nothing attached, or a PR merged
 * while Plane still has it open. The cloud works it out; a reader
 * shows it as a muted chip beside the row's note, never in its place.
 */
plane_hint?: BoardPlaneHint, };

/**
 * A row whose merged work an environment runs (Arugula #1769): its
 * environment's commit (or the commit that commit pins) contains the
 * merge of a PR of the row. Worked out on every read; a rollback takes it
 * away.
 */
export type BoardLiveIn = { environment: string, source: LiveSource, 
/**
 * The environment's commit, in full.
 */
commit: string, release?: string, 
/**
 * When the environment's commit was observed, in milliseconds.
 */
observed_at: number, };

/**
 * What a pointer to an item, an issue or a run is now, from data control
 * already has (the forge mirror, the issues and runs tables): a separate fact, never written
 * over the row's stored `status`.
 */
export type BoardLiveState = "open" | "checks_running" | "checks_failed" | "merged" | "closed" | "running" | "succeeded" | "run_failed" | "other";

/**
 * A note on a row that its lane doesn't say, worked out on every read and
 * never stored (aru-125, decisions 7 to 9).
 */
export type BoardMark = { "kind": "merged_not_closed" } | { "kind": "not_finished", reason?: string, merged: boolean, 
/**
 * Who marked it: a login or name, and for an agent "<person>'s
 * agent on <machine>" as the board names an agent.
 */
by?: string, 
/**
 * When, in milliseconds.
 */
at?: number, } | { "kind": "cancelled" } | { "kind": "after", number: number, repo?: string, } | { "kind": "earlier", attachment: string, } | { "kind": "stalled", since: number, } | { "kind": "blocked_by", number?: number, title?: string, repo?: string, 
/**
 * The other board the blocker is a row of, when the reader may read
 * the blocker and it is on a board other than this one.
 */
board?: string, 
/**
 * The session that leads that board, when one does.
 */
lead?: string, } | { "kind": "cycle" };

/**
 * [`BOARD_ENTRY_MOVE`]'s body. A row moves to a group (`zone`) or, with
 * `zone: null`, out of its group; with `zone` absent it stays where it is.
 * It goes before `before` (a row of the place it goes to), last without
 * one. A group moves among groups:
 * `before` is a group, `zone` is absent. A lane is never set (aru-125): a
 * `zone` that is a lane is refused.
 *
 * `seen` is the row ids of the group the row goes to, in the order the
 * caller read them. A row's `rev` doesn't count moves, so this is what a
 * move that mustn't overwrite someone else's checks: if the group's rows
 * aren't those, in that order, nothing moves and the answer is 409
 * `stale_order` with the group's rows as they are now ([`StaleOrder`]).
 * Absent, a move is made whatever the order.
 */
export type BoardMoveEntry = { rev: number | null, 
/**
 * The group the row goes to; `null`: none. Absent: its own. `group`
 * is read as this too.
 */
zone?: string | null, before: string | null, seen?: Array<string>, };

/**
 * A board that lists a project Doc.
 */
export type BoardOfDoc = { board: string, title: string, 
/**
 * In the board's Docs strip.
 */
strip: boolean, 
/**
 * How many rows carry it as a reference.
 */
rows: number, };

/**
 * What a row's Plane item says that its work doesn't (Arugula #1857).
 * `kind` is a string, not an enum, so a reader from before a new kind
 * still reads the board: it shows `text` for a kind it doesn't know.
 */
export type BoardPlaneHint = { 
/**
 * `nothing_attached` or `merged_open`.
 */
kind: string, 
/**
 * The chip: `Plane says In Progress · nothing attached`.
 */
text: string, 
/**
 * Its hover: Plane's state and what's attached, `Plane: In Progress
 * (started). Attached: nothing.`
 */
title: string, };

/**
 * What a row points at. `None` is free text. The ids are the platform's:
 * `fi_…` (a mirrored PR or issue), `iss_…`, `run_…`, `hw_…`, `pdc_…` (a
 * project Doc).
 */
export type BoardPointer = { "kind": "none" } | { "kind": "forge_item", id: string, } | { "kind": "issue", id: string, } | { "kind": "run", id: string, } | { "kind": "workspace", id: string, } | { "kind": "block", machine: string, 
/**
 * The block's pane, as `%N` or `N`; stored as `N`.
 */
pane: string, } | { "kind": "link", url: string, } | { "kind": "doc", id: string, } | { "kind": "machine_doc", machine: string, doc: string, title: string, };

/**
 * A board's work, counted: the rows with a primary item (an issue or a
 * PR; a note row is never counted). `done` is those in the Done lane, and
 * `proven` those of them with a proof; `review` and `doing` are those in
 * the Review and Doing lanes.
 */
export type BoardProgress = { done: number, total: number, proven: number, review: number, doing: number, };

/**
 * The mark on a Done row that is proven. A Done row without one is not
 * proven yet.
 */
export type BoardProof = { by: BoardProofBy, 
/**
 * What proves it: the merged PR, or the evidence attached.
 */
pointer?: BoardPointer, };

/**
 * How a Done row is proven.
 */
export type BoardProofBy = "ci" | "evidence";

/**
 * [`BOARD_ENTRIES`]' body. Without `id` it adds a row, last (`entry` is
 * `row` or absent), or, with `entry: zone`, a group with a `title`, last;
 * with `id` it changes that row or group: what is absent is left as it is,
 * and a change to `pointer`, `note` or a group's `title` names `rev`. A
 * new row's `zone` is the group it goes in. `kind`, and a `zone` that is a
 * lane, are refused, and so is every `status` (aru-125: lanes follow the work;
 * a question for a person is an ask, #367). The row's
 * `pointer` is an issue or a PR (or a link, for a note).
 */
export type BoardPutEntry = { id: string | null, rev: number | null, entry: BoardEntryKind | null, 
/**
 * A new row's group (`zon_…`); `group` is read as this too.
 */
zone: string | null, 
/**
 * A group's title.
 */
title: string | null, 
/**
 * Refused: a group has no kind.
 */
kind: BoardZoneKind | null, 
/**
 * A row's pointer; `{"kind": "none"}` clears it.
 */
pointer: BoardPointer | null, note: string | null, 
/**
 * Refused: ask with a question instead.
 */
status: BoardStatus | null, };

/**
 * The rooms a board's agents talk in (Arugula #1536): the board's channel
 * (its object thread) and its project's #agents.
 */
export type BoardRooms = { 
/**
 * The board's channel, `ob_…`.
 */
channel: string, 
/**
 * The project's #agents, `ob_…`.
 */
agents?: string, };

export type BoardRow = { id: string, rev: number, pointer: BoardPointer, note: string, 
/**
 * Kept for old clients: `needs_input` when the row has an open ask
 * (#367), `none` otherwise. Nothing writes it.
 */
status: BoardStatus, 
/**
 * Where the row is, from the live state of its items.
 */
lane: BoardLane, 
/**
 * Never sent: a row's lane follows its work, and nobody sets it
 * (Arugula #1383). Deprecated with [`BOARD_ROW_LANE`]; a client from
 * 0.70.128 doesn't read it.
 */
lane_set?: BoardLaneSet, 
/**
 * Work and proof attached to the row, oldest first.
 */
attachments: Array<BoardAttachment>, 
/**
 * The Docs linked to the row (#517): its spike or research, in order.
 * They move no lane and prove nothing.
 */
docs?: Array<BoardDoc>, 
/**
 * Set only on a Done row that is proven.
 */
proof?: BoardProof, 
/**
 * The group (`zon_…`) the row belongs to, if any.
 */
group?: string, 
/**
 * What the lane doesn't say, in a fixed order: `not_finished`,
 * `cancelled`, `after`, `blocked_by`, then one `earlier` for each closed block.
 */
marks?: Array<BoardMark>, 
/**
 * The environments that run a merged PR of the row (Arugula #1769),
 * in [`BoardView::environments`]' order. Empty says nothing: no
 * evidence isn't "not live".
 */
live_in?: Array<BoardLiveIn>, 
/**
 * The row's one open question: asked, else raised by the board.
 */
ask?: BoardAsk, 
/**
 * The last [`ASKED_SHOWN`] asks answered, newest first.
 */
asked?: Array<BoardAnsweredAsk>, 
/**
 * The edges of the row's item, both ways, for the drawer.
 */
relations?: Array<BoardRowRelation>, 
/**
 * The agent sessions started on the row's issue, oldest first
 * (Arugula #843). A live one puts the row in Doing.
 */
sessions?: Array<BoardRowSession>, 
/**
 * The session that holds the row's issue (Arugula #765), if one does.
 * Never set on a row whose issue is closed.
 */
held?: SessionHold, 
/**
 * Where the row falls in the board's order (Arugula #762): 1 plus the
 * highest step of the open rows that come before it, worked out on
 * every read and never stored. Absent for a row with no issue or PR,
 * and for a Done row. Doing and Review rows are step 1.
 */
step?: number, 
/**
 * The column the row sits in on the Steps chart (Arugula #824): the
 * same longest-path layout as [`Row::step`], but over every row with an
 * issue or a PR, done ones included, using their ordering edges whether
 * the other end is open or closed. So finishing work never moves a row.
 * Absent for a row with no issue or PR.
 */
place?: number, 
/**
 * A `fi_`, `iss_` or `run_` pointer's state now, when the reader may see the
 * item ([`BoardView`] is read with it; a write's answer has it too).
 */
live?: BoardLive | null, 
/**
 * A `Block` pointer's block as its machine last reported it, when that
 * machine holds `boards.write` over the board's project.
 */
block?: BoardBlockState | null, 
/**
 * The machine whose agent added the row, if one did (it may remove
 * it; nobody else's agent may).
 */
agent?: ChatAgent | null, created_at: number, updated_at: number, };

/**
 * An edge of a row's item, as the reader sees it.
 */
export type BoardRowRelation = { 
/**
 * `rel_…`, to take it off.
 */
id: string, kind: RelationKind, direction: RelationDirection, source: RelationSource, 
/**
 * The item at the other end. Left out when the reader may not read it:
 * the edge is "something you can't see", with no title or number.
 */
other?: BoardLive, 
/**
 * The `iss_` or `fi_` id of the item at the other end, with `other`.
 */
item?: string, 
/**
 * The reader may take it off: an owner or editor, and it was made here.
 */
removable: boolean, };

/**
 * An agent session started on a row's issue (Arugula #843).
 */
export type BoardRowSession = { 
/**
 * `ses_…`, for its thread.
 */
session: string, 
/**
 * Its state as the platform keeps it: `queued`, `working`,
 * `needs_input`, `done`, `failed`, `unresponsive` or `stopped`.
 */
state: string, 
/**
 * Whether it moves the row: it is under way, or done with its PR not
 * yet sent. A session that isn't live is shown dimmed.
 */
live: boolean, 
/**
 * The one ref it may push, `arugula/<8 hex>-<slug>`.
 */
branch: string, 
/**
 * Its PR's link, once its asker sent it.
 */
pr?: string, };

/**
 * [`BOARD_RUN`]'s answer: the card (`prp_…`) and its message in the
 * person's staff room. `again`: it was open already.
 */
export type BoardRunAsked = { ask: string, room: string, seq: number, again: boolean, };

/**
 * [`BOARD_ROW_LANE`]'s body, which is refused. Deprecated with it.
 */
export type BoardSetLane = { lane: BoardLane, reason: string | null, };

/**
 * What a project says about its boards (Arugula #404).
 */
export type BoardSettings = { 
/**
 * A Doing row whose blocks have all been idle for longer than this many
 * minutes (1 to [`STALL_MINUTES_MAX`]) is stalled.
 */
stall_minutes: number, };

/**
 * The epic a board follows: its children are the board's rows, and the
 * connection made the board, not a person.
 */
export type BoardSource = { 
/**
 * `plane`.
 */
provider: string, 
/**
 * The epic's key in the tracker, such as `ARUGU-10`.
 */
key: string, 
/**
 * Where the epic is in the tracker's web app.
 */
url: string, 
/**
 * The connection that made the board, as the project calls it.
 */
connection: string, 
/**
 * How many children the board is too full to show, the oldest done
 * ones first.
 */
left_out: number, 
/**
 * Whether the epic is started in the tracker (Plane's `started` group),
 * read from its mirrored item; not whether the board is open.
 */
started: boolean, };

/**
 * The body of a move refused as `stale_order`: the group's rows now, in
 * order.
 */
export type BoardStaleOrder = { error: string, reason: string, rows: Array<string>, };

/**
 * A board block's state: which board, which the page reads from Arugula
 * cloud as the person looking.
 */
export type BoardState = { board: string, };

/**
 * Where a row stands. `None` says nothing.
 */
export type BoardStatus = "none" | "open" | "working" | "needs_input" | "done" | "failed";

/**
 * Which untriaged items [`AddMany`] adds: a [`WorkQuery`] with `untriaged`
 * set, of the board's own project.
 */
export type BoardUntriagedQuery = { project: string, q?: string, label?: string, };

/**
 * A board with its four lanes, in order (`lane_next`, `lane_doing`,
 * `lane_review`, `lane_done`), each with its rows, and its groups, in
 * order. The rows of a group are those with [`Row::group`] set to its id; a
 * row without one comes after the grouped ones.
 */
export type BoardView = { board: ProjectBoard, zones: Array<BoardZone>, 
/**
 * Empty for a board with none; an old client ignores it.
 */
groups: Array<BoardGroup>, 
/**
 * The Docs strip, in order. Empty for a board with none; an old client
 * ignores it.
 */
docs: Array<BoardDoc>, 
/**
 * The ready set (Arugula #403): the rows (`row_…`) with an issue or a
 * PR as their item that are in Next and have no open blocker.
 */
ready?: Array<string>, 
/**
 * The rows (`row_…`) that have a [`Row::step`], by step, and inside a
 * step by what unblocks the most open rows, then by position (#762).
 */
sequence?: Array<string>, 
/**
 * The longest chain of open rows (`row_…`), first to last; empty when
 * no row waits on another (#762).
 */
chain?: Array<string>, 
/**
 * Every row (`row_…`) as the board stores them: by group, in the
 * groups' order, then by position inside each, those with no group
 * last. A move that names the order it read (`seen`) names a group's
 * rows from here.
 */
order?: Array<string>, 
/**
 * What a write did that the board alone doesn't say: a PR attached to
 * the row of the issue it closes, an item that was there already.
 */
said?: string, 
/**
 * Its live grant to start agents (Arugula #1416), if it has one.
 */
grant?: BoardGrant, 
/**
 * Its channel and its project's #agents (Arugula #1536); `None` from a
 * server before them.
 */
rooms?: BoardRooms, 
/**
 * What runs in each of the project's environments (Arugula #1769),
 * which the rows' [`Row::live_in`] name. Empty when nothing is known.
 */
environments?: Array<LiveEnvironment>, };

/**
 * One thing a row may point at.
 */
export type BoardWorkItem = { 
/**
 * What a row takes as its pointer: `Issue`, `ForgeItem` or `Run`.
 */
pointer: BoardPointer, 
/**
 * `native`, `github`, `plane` or `run`.
 */
source: string, 
/**
 * `issue`, `pr` or `run`.
 */
kind: string, 
/**
 * `OWNER/NAME` of a mirrored item; a tracker project's name.
 */
repo?: string | null, 
/**
 * A tracker item's project key (`ARUGU`).
 */
identifier?: string | null, 
/**
 * A run has none.
 */
number?: number | null, 
/**
 * Where a tracker item is, in the tracker.
 */
url?: string | null, 
/**
 * A run's: how it started (`manual run`).
 */
title: string, 
/**
 * `open`, `closed` or `merged` for an issue or a PR; a run's own state.
 */
state: string, 
/**
 * GitHub logins for a mirrored item; account ids for a native issue.
 */
assignees: Array<string>, 
/**
 * The item's label names: a native issue's, a mirrored GitHub or Plane
 * item's. A run has none.
 */
labels?: Array<string>, updated_at: number, };

/**
 * [`PROJECT_WORK`]'s answer: the newest first, across sources.
 */
export type BoardWorkItems = { project: string, items: Array<BoardWorkItem>, 
/**
 * With `untriaged`: the cursor of the next page, null at the end.
 */
next: string | null, 
/**
 * With `untriaged`: how many items match `q` and `label` in all.
 */
total?: number, 
/**
 * With `untriaged`: the labels of everything that matches `q`, `label`
 * aside (so the chips keep their counts), most items first, then by name.
 */
labels?: Array<BoardWorkLabel>, };

/**
 * A label and how many of a query's matches carry it.
 */
export type BoardWorkLabel = { name: string, count: number, };

/**
 * [`PROJECT_WORK`]'s query.
 */
export type BoardWorkQuery = { 
/**
 * Search words: an issue's title or body, a mirrored item's title or
 * mirrored content, a run's trigger (`manual`).
 */
q: string | null, 
/**
 * `issue`, `pr` or `run`; absent means all.
 */
kind: string | null, 
/**
 * Only open issues (native and GitHub) that no row of any of the
 * project's boards points at.
 */
untriaged: boolean, 
/**
 * At most this many (default 30, at most 100).
 */
limit: number | null, 
/**
 * With `untriaged`: the page after the one that answered this
 * [`WorkItems::next`]. Opaque; it holds its place when items leave the
 * list between pages.
 */
cursor: string | null, 
/**
 * With `untriaged`, `new` (the default) or `old`: by when an item was
 * last updated.
 */
order: string | null, 
/**
 * With `untriaged`: only items with this label.
 */
label: string | null, };

/**
 * One of a board's four lanes as a read answers it, with its rows. The wire
 * and TypeScript still call it a zone (`zones`, `BoardZone`).
 */
export type BoardZone = { id: string, rev: number, title: string, kind?: BoardZoneKind | null, rows: Array<BoardRow>, };

/**
 * A zone's kind: every zone a read answers is a `lane`, one of the four
 * ([`Lane`]). No one makes a zone.
 */
export type BoardZoneKind = "lane";

/**
 * [`PROJECT_DOC_BOARDS`]' answer: the project's boards that list the Doc,
 * open ones first.
 */
export type BoardsOfDoc = { boards: Array<BoardOfDoc>, };

/**
 * A side of a PR: which repository (a fork's, for its head), branch and
 * commit.
 */
export type Branch = { repo: string | null, branch: string, sha: string, };

/**
 * A typed block whose saved config this build can't read (malformed, a
 * failed check, or a newer version): its state, in place of the type's
 * own. The block keeps the config as it was saved, so a build that can
 * read it brings it back.
 */
export type Broken = { 
/**
 * Why, in a sentence.
 */
broken: string, };

/**
 * A character that may be on a room's call (Arugula #2002).
 */
export type CallCharacter = { 
/**
 * Control's handle for it in this room, to add or remove it by. Don't
 * parse it: to anyone but its owner it isn't the `chr_…`.
 */
key: string, 
/**
 * The name it's shown and addressed by on the call ("Chief").
 */
name: string, 
/**
 * Its template's word (`cos`).
 */
template: string, 
/**
 * Its owner's name as people read it.
 */
owner_name: string, 
/**
 * Whether it's the reader's own.
 */
mine: boolean, 
/**
 * Whether it's on the call now.
 */
on: boolean, 
/**
 * Why it can't join now (its machine is offline, or doesn't run
 * talkers); none when it can.
 */
cant?: string, 
/**
 * While it's asked on and not yet on: where its machine is in
 * starting the call's worker, as that machine last said (Arugula
 * #2303). None once it's on or off, or before its machine says.
 */
joining?: CallJoining, };

/**
 * `POST` [`chat_room_call_characters`]: which character to add.
 */
export type CallCharacterAdd = { 
/**
 * Its [`CallCharacter::key`].
 */
character: string, };

/**
 * [`chat_room_call_characters`]' answer: the reader's own first.
 */
export type CallCharacters = { characters: Array<CallCharacter>, };

/**
 * An item a [`CallProposalDone`] links besides its own (Arugula #2248).
 */
export type CallItemLink = { 
/**
 * An issue's `#N`, or an ask's row's.
 */
item: string, 
/**
 * Where it is, for a link.
 */
url?: string, };

/**
 * A character's join as its machine last said ([`CallCharacterJoining`],
 * Arugula #2303).
 */
export type CallJoining = { stage: JoinStage, 
/**
 * The machine's name as people read it ("dust"); "" for one that's
 * gone.
 */
machine_name: string, };

/**
 * One thing done while a call ran (Arugula #2060), in its room or its
 * room's project, as control saw it.
 */
export type CallMade = { kind: CallMadeKind, 
/**
 * An issue's `#N`, or an ask's row's item. None for a post.
 */
item?: string, 
/**
 * A post's seq in the room.
 */
seq?: number, 
/**
 * Where an issue or an ask is, for a link.
 */
url?: string, 
/**
 * An issue's title, an ask's question (and its answer), or a post's
 * text, clipped.
 */
title: string, 
/**
 * Who did it, by name.
 */
by: string, 
/**
 * The agent session that posted a post, by its name (Arugula #2150):
 * a board's lead, say, apart from the person it posts as.
 */
agent?: string, 
/**
 * In ms since the epoch.
 */
at: number, 
/**
 * A tracked issue that's closed (Arugula #2127): done, lately.
 */
closed?: boolean, 
/**
 * A tracked issue that's there because the call named it, its `#N`
 * said or posted in the room while it ran (Arugula #2248), though no
 * board row holds it.
 */
named?: boolean, };

/**
 * What a [`CallMade`] is.
 */
export type CallMadeKind = "issue" | "ask" | "answer" | "post";

/**
 * Who paused or resumed a call's transcription, and when.
 */
export type CallPause = { by: CallSpeaker, name: string, 
/**
 * In ms since the epoch.
 */
at: number, };

/**
 * Where a call's issues go ([`ChatCallSummary::files_in`]).
 */
export type CallProject = { 
/**
 * The project's id, `prj_…`.
 */
id: string, 
/**
 * Its name, as it is when the summary is read.
 */
name: string, };

/**
 * Something said on a call that should be done (Arugula #1923): a
 * person makes it with one click, as themselves, or dismisses it.
 */
export type CallProposal = { 
/**
 * Its id within the summary: `p1`, `p2`…
 */
id: string, kind: CallProposalKind, 
/**
 * An issue's title, or an ask's question.
 */
title: string, 
/**
 * An issue's body, or why the ask is asked.
 */
body: string, 
/**
 * An ask's answers, as the call put them (at most four).
 */
options?: Array<string>, 
/**
 * Whom an ask is for, as the call named them: a name, which the page
 * matches to a member.
 */
who?: string, 
/**
 * Who said it should be done, by name.
 */
said_by?: string, 
/**
 * A to-do's person (Arugula #2133): the account on the call it's
 * for, the one speaker the machine found named `who`. Control keeps it
 * only when they spoke on the call; only they may make it.
 */
person?: string, 
/**
 * When, in ms since the epoch.
 */
at?: number, 
/**
 * Made or dismissed, and by whom: control's, never the machine's,
 * save that a machine may say it was done during the call (`already`,
 * one of its [`CallSummaryTicket::made`], or tracked before it, one of
 * its [`CallSummaryTicket::tracked`]), which control checks.
 */
done?: CallProposalDone, 
/**
 * Whether the reader may make it (Arugula #2067): control's, worked
 * out for each reader as they read it, never kept. An issue: there's a
 * [`ChatCallSummary::files_in`] and they may file issues there. An
 * ask: the room is an issue's thread, that issue is on a board, and
 * they may write in its project. False: it can only be dismissed. None
 * from a control older than this, which didn't say.
 */
makes?: boolean, };

/**
 * What became of a [`CallProposal`].
 */
export type CallProposalDone = { 
/**
 * Made, or dismissed.
 */
made: boolean, 
/**
 * The account that clicked, and its name.
 */
by: string, name: string, 
/**
 * In ms since the epoch.
 */
at: number, 
/**
 * What it made: an issue's `#N`, or the ask's row's.
 */
item?: string, 
/**
 * Where that is, for a link.
 */
url?: string, 
/**
 * It was there already (Arugula #2060), so nothing new was made:
 * done during the call (the summary came with it so), or found when
 * someone clicked Make. `item` and `url` are what was there; `by` is
 * empty when it was done during the call.
 */
already?: boolean, 
/**
 * What was there already was tracked apart from the call (Arugula
 * #2127): an issue or an ask of [`CallSummaryTicket::tracked`], not
 * one the call made. With `already`.
 */
tracked?: boolean, 
/**
 * What was there already was a post in the call's room (Arugula
 * #2150), its seq: an agent saying it did the work while the call
 * ran. With `already`, and no `item`.
 */
seq?: number, 
/**
 * The others that do it together with `item` (Arugula #2248): work
 * several issues cover between them, each one of
 * [`CallSummaryTicket::made`] or [`CallSummaryTicket::tracked`] as
 * `item` is. With `already` and `item`.
 */
also?: Array<CallItemLink>, };

/**
 * What a [`CallProposal`] would make.
 */
export type CallProposalKind = "issue" | "ask" | "todo";

/**
 * Whose a call's join is, as its token's metadata says (`kind` and `id`
 * of [`ChatCallTicket`]'s metadata): `account` and the account, or
 * `character` and the character. LiveKit vouches for it, since the token
 * is control's.
 */
export type CallSpeaker = { kind: string, id: string, };

/**
 * What to summarise.
 */
export type CallSummariseRequest = { 
/**
 * The call's room: a channel, a DM, a staff room or an issue's thread.
 */
room: string, 
/**
 * Its last transcript post to summarise; without it, the room's last.
 */
to?: number, };

/**
 * What came of it.
 */
export type CallSummarised = { 
/**
 * The call's first and last transcript posts.
 */
from: number, to: number, 
/**
 * The summary's post in the room; none when the call was too short to
 * summarise.
 */
seq?: number, };

/**
 * What a machine summarises a call with: control's answer to the call's
 * `last`, `ended` batch ([`CallTranscript::ended`]), carrying the
 * whole call's transcript, whichever machines posted it.
 */
export type CallSummaryTicket = { 
/**
 * Good for one [`CallSummary`] in the room, for a while. Opaque.
 */
ticket: string, 
/**
 * The call's first and last transcript posts.
 */
from: number, to: number, 
/**
 * What was said in them, oldest first, without deleted posts.
 */
items: Array<TranscriptItem>, 
/**
 * What was done while the call ran, oldest first (Arugula #2060), so
 * the summary marks a proposal that's already done, or a question
 * that's answered, instead of proposing it again.
 */
made?: Array<CallMade>, 
/**
 * What was tracked already, apart from the call (Arugula #2127): the
 * open issues on the boards of the projects the call's work went to,
 * the open asks on their rows, and the issues closed there lately, so
 * the summary marks a proposal as already tracked instead of
 * proposing it again. Only [`CallMadeKind::Issue`] and
 * [`CallMadeKind::Ask`].
 */
tracked?: Array<CallMade>, 
/**
 * Control takes [`CallProposalKind::Todo`] proposals (Arugula #2133).
 * Without it (an older control, which refuses the kind), a machine
 * sends none: what would be one goes as an open question.
 */
todos?: boolean, };

/**
 * A person's note asking an agent to change its draft.
 */
export type ChangesAsked = { note: string, by: string, at_ms: number, 
/**
 * When the agent drafted again.
 */
revised_ms?: number, };

/**
 * [`CHARACTER_VOICE`]'s body and answer.
 */
export type CharacterVoice = { 
/**
 * A voice id (`kokoro:af_heart`), or null for its template's.
 */
voice: string | null, };

/**
 * `POST /api/chat/rooms/{id}/members`: a channel's creator or its team's
 * owners add people of the team.
 */
export type ChatAddMembers = { accounts: Array<string>, };

/**
 * The agent that wrote a message (M197): the machine whose grant it acted
 * through, and its name now. The message's author is the machine's owner.
 */
export type ChatAgent = { machine: string, machine_name: string, 
/**
 * The session that posted, as its machine called it then (#429): an
 * agent block's title, or the Claude Code session's name. Display
 * only; never what a permission rests on.
 */
session?: string, };

/**
 * An ask's form (Arugula #214, [`ASK`]): which repo a thread's `@arugula`
 * works in, when the project's workspaces have several and the ask named
 * none.
 */
export type ChatAsk = { room: string, seq: number, 
/**
 * The thread it's in (`None`: the room's own messages, an issue's).
 */
parent: number | null, 
/**
 * `repo`.
 */
kind: string, 
/**
 * Whom it waits on, and their name now.
 */
asker: string, asker_name: string, question: string, 
/**
 * One button each.
 */
choices: Array<string>, 
/**
 * It still waits on its asker: nobody answered it, and no later ask in
 * its thread took its place.
 */
open: boolean, 
/**
 * The reader is its asker, so the buttons are theirs.
 */
mine: boolean, 
/**
 * The session its answer started, once it's answered.
 */
session: string | null, 
/**
 * What an agent session proposes (`ask:prp_…`, Arugula #1278): its
 * choices are [`APPROVE`] and [`DENY`], and a guided session's card's
 * [`DISMISS`] too. None for any other ask.
 */
proposal: ChatProposal | null, };

/**
 * [`ASK`]'s `POST` body: the choice pressed.
 */
export type ChatAskAnswer = { choice: string, 
/**
 * A to-do's (Arugula #1462): the person's note with [`TODO_DONE`] or
 * [`TODO_CANT`], plain text, at most [`TODO_NOTE_MAX`] characters. It
 * is kept on the to-do and never put in an event, a push or chat; one
 * that looks like a secret is refused. Any other ask takes none.
 */
note?: string, 
/**
 * A guided session's card's Approve (Arugula #2243): the rows to
 * file, as edited, and the board. None: every row, on the card's
 * board. Any other card takes none.
 */
guided?: GuidedFile, };

/**
 * [`PROJECT_ASKS`]' answer: what waits on the reader in a project, oldest
 * first. Agents' proposals for now (Arugula #1278).
 */
export type ChatAsks = { asks: Array<ChatAsk>, };

/**
 * `POST /api/chat/presence`: a page's heartbeat, every 15 s while it's
 * open, and the answer is what it shows. `idle`: the page hasn't been
 * used for 10 minutes. `gone`: it's closing (sent as a beacon), so the
 * person shows offline now rather than when the beat goes stale. `mode`
 * sets their choice (absent: leave it). `machines`: whose online state
 * the page wants too (the machines its messages' agents are on).
 */
export type ChatBeat = { idle: boolean, gone: boolean, mode: PresenceMode | null, machines: Array<string>, };

/**
 * A call's item as a page draws it ([`ChatMessage::call`], Arugula
 * #2219). Who's on it now is the room's ([`ChatRoom::call`]) while it's
 * on.
 */
export type ChatCall = { 
/**
 * When the first person joined it, in ms since the epoch.
 */
started_at: number, 
/**
 * When everyone had left it, in ms since the epoch. `None` while it's
 * on.
 */
ended_at?: number, 
/**
 * Everyone who was on it, people then characters, by their names now,
 * each once, in the order they first joined.
 */
people: Array<string>, 
/**
 * Its summary's number ([`SUMMARY_VIA`], in its thread), once it's
 * posted: a proposal is made or dismissed through it.
 */
summary?: number, };

/**
 * A call's summary ([`SUMMARY_VIA`], Arugula #1923): `text` has the same
 * as Markdown, for agents and anything that doesn't draw it.
 */
export type ChatCallSummary = { 
/**
 * The call's transcript posts, first and last
 * ([`CallSummaryTicket`]'s): control sets them from the ticket.
 */
from: number, to: number, 
/**
 * When its first line started and its last ended, in ms since the
 * epoch.
 */
started_at: number, ended_at: number, 
/**
 * Who spoke, by the names their joins were shown by, in the order
 * they first did.
 */
people: Array<string>, 
/**
 * What was decided.
 */
decisions: Array<SummaryPoint>, 
/**
 * What was asked and not settled.
 */
questions: Array<SummaryPoint>, 
/**
 * What someone said should be done: each a write a person on the
 * page may make with one click, or dismiss. Never made by itself.
 */
proposals: Array<CallProposal>, 
/**
 * The project its issues go in (Arugula #2067): control's, never the
 * machine's, set when it's posted. The room's project; in a room with
 * none (a DM), the home project of the character on the call, in the
 * room's zone, else the zone's owner's default project. None when
 * there's none of those.
 */
files_in?: CallProject, };

/**
 * What joins a room's call ([`chat_room_call`]): its LiveKit server and a
 * short-lived token for that one room, microphone only.
 */
export type ChatCallTicket = { 
/**
 * LiveKit's address, `wss://…`.
 */
url: string, 
/**
 * The LiveKit room: one per chat room.
 */
room: string, token: string, 
/**
 * This join's identity in the call, a new one for each join
 * (`account:<account>:<8 hex>`, a character's `character:<chr_…>:<8
 * hex>`), so a person on two tabs or devices is two joins and neither
 * takes the other's place (LiveKit's DUPLICATE_IDENTITY, which #1900's
 * live test hit). Don't parse it: the token's metadata says whose it
 * is, `{"kind": "account" | "character", "id": …}` (with `account`
 * for a person, `owner` for a character), and a page groups joins by
 * that.
 */
identity: string, 
/**
 * The name the join is shown by.
 */
name: string, 
/**
 * When the token stops admitting a join, in ms since the epoch.
 */
expires_at: number, 
/**
 * What's said on the call is transcribed into the room (aru-146): the
 * page says so to everyone who joins.
 */
transcribed: boolean, };

/**
 * A public channel in the browser (#118).
 */
export type ChatChannel = { id: string, name: string, topic: string, 
/**
 * How many of the team are in it.
 */
members: number, 
/**
 * The reader is one.
 */
joined: boolean, archived: boolean, };

/**
 * `GET /api/chat/teams/{team}/channels?q=`: the team's public channels
 * (a private one only shows to its members, in their rooms), by name.
 */
export type ChatChannels = { channels: Array<ChatChannel>, };

/**
 * `PATCH /api/chat/rooms/{id}/messages/{seq}`: the author's new text.
 */
export type ChatEdit = { text: string, };

/**
 * One attached file, as the reader sees it. `url` is control's, for the
 * room's readers only (a session cookie, or an agent's token): the same
 * path with `?download=1` downloads it.
 */
export type ChatFile = { id: string, name: string, 
/**
 * What the bytes were sniffed as, never what the upload said.
 */
mime: string, kind: ChatFileKind, size: number, 
/**
 * An image's size in pixels, when its header gave it.
 */
width?: number, height?: number, url: string, };

/**
 * How a file is shown: `Image`, `Video` and `Audio` inline (only types
 * that are safe to render: never SVG or HTML), anything else as a card
 * that downloads.
 */
export type ChatFileKind = "image" | "video" | "audio" | "file";

/**
 * `POST /api/chat/rooms/{id}/threads/{seq}/follow`: follow the thread, or
 * stop. Answers its first message.
 */
export type ChatFollow = { following: boolean, };

export type ChatFound = { found: Array<ChatHit>, };

export type ChatHit = { room: string, message: ChatMessage, };

/**
 * `GET`/`PUT /api/chat/keywords`: the words that notify this account as a
 * mention does (#114), lowercased, at most [`KEYWORDS_MAX`], each at most
 * [`KEYWORD_CHARS`] long.
 */
export type ChatKeywords = { words: Array<string>, };

/**
 * What a room is.
 */
export type ChatKind = "channel" | "dm" | "pane" | "session" | "archive" | "object";

/**
 * `POST /api/chat/rooms/{id}/level`: the reader's level for the room; none
 * is "use my default".
 */
export type ChatLevel = { level: NotifyLevel | null, };

/**
 * What `GET /api/chat/live` sends, one JSON object per event (no event
 * names). Every event but `hello` has an id, so `EventSource` resumes
 * with `Last-Event-ID` after a drop, on whichever of the platform's
 * machines it reaches; a stream that can't be resumed (it fell too far
 * behind, or missed more events than control keeps) gets `resync`: reload
 * the rooms.
 */
export type ChatLive = { "type": "hello", stream: string, } | { "type": "message", room: string, seq: number, } | { "type": "pinned", room: string, } | { "type": "changed", room: string, seq: number, } | { "type": "reacted", room: string, seq: number, } | { "type": "reply", room: string, parent: number, seq: number, } | { "type": "threadread", room: string, parent: number, seq: number, } | { "type": "room", room: string, } | { "type": "read", room: string, seq: number, } | { "type": "object", room: string, target: string, } | { "type": "session", room: string, ses: string, } | { "type": "typing", room: string, account: string, name: string, } | { "type": "sidebar", } | { "type": "pins", } | { "type": "saved", } | { "type": "github", room: string, seq: number, github: ChatToGithub, } | { "type": "inbox", count: number, by_project: { [key in string]: number }, changed: Array<string>, } | { "type": "layout", place: string, rev: number, } | { "type": "guided", room: string, id: string, rev: number, } | { "type": "agents", machine: string, at: number, } | { "type": "resync", };

/**
 * How far a [`ChatMentionStatus`] has got.
 */
export type ChatMentionState = "sending" | "delivered" | "fell_back" | "waiting" | "queued" | "silenced" | "no_such_session" | "offline" | "mentions_off" | "answered" | "chain" | "stopped" | "working" | "read" | "dropped" | "not_granted";

/**
 * Where a message's `@machine` mention got to (#502), as control knows it:
 * what the machine's daemon said when it was told, and then whether the
 * machine's agent answered in the thread.
 */
export type ChatMentionStatus = { machine: string, 
/**
 * What the machine was called when it was told.
 */
machine_name: string, 
/**
 * The session the message named on the machine, as `@machine/session`
 * spells it, or none for the machine itself. With `machine`, what tells
 * one status line from another: a post can name two sessions of one
 * machine (#875).
 */
for_session?: string, state: ChatMentionState, 
/**
 * The session it went to, when the daemon said.
 */
session?: string, 
/**
 * The session the message named that the daemon couldn't find.
 */
asked?: string, 
/**
 * With `no_such_session`: the names it could have used (#576).
 */
names?: Array<string>, 
/**
 * With `answered`: the number of the agent's reply.
 */
reply?: number, 
/**
 * With `dropped`: why (#613).
 */
why?: DropWhy, };

/**
 * A message as the reader sees it.
 */
export type ChatMessage = { 
/**
 * Its number in the room. Messages brought in from a machine (M124)
 * keep their old numbers, unless the room already had messages of its
 * own: then they're numbered 0 and below, before control's.
 */
seq: number, at: number, 
/**
 * The author's account, and their name now. Both are empty for a
 * deleted account.
 */
author: string, name: string, text: string, 
/**
 * Lines the poster chose from a pane, copied in (decision 1).
 */
quote: string | null, pane: ChatPane | null, 
/**
 * The accounts it mentions, and the agents (`machine:<id>`, M198).
 */
mentions: Array<string>, edited: number | null, 
/**
 * When it was deleted: its text, quote and pane are gone.
 */
deleted: number | null, 
/**
 * Brought in from a machine's own threads (M124): the name it had
 * there. Someone with no account here (a tailnet login, an agent) is
 * shown under the machine's owner, by this name.
 */
imported: string | null, 
/**
 * Written by an agent on the author's machine (M197): shown as
 * "<name>'s agent on <machine_name>".
 */
agent: ChatAgent | null, 
/**
 * Posted for the author by a product (M237): a hud box's name, for a
 * review written there. Shown as "<name> via <via>". [`SYSTEM_VIA`]
 * with no author: a line the platform wrote (#122), shown apart, as
 * plain text; with an agent: its log line ([`ChatPost::line`],
 * Arugula #2091), shown apart likewise, under who wrote it.
 */
via?: string, 
/**
 * Who reacted with which emoji (#104), the first reaction first.
 * Empty for a deleted message and for archives brought in.
 */
reactions: Array<ChatReaction>, 
/**
 * Where each machine's agent mention in it got to (#502), one per
 * machine, by name. Empty for a message that mentions none.
 */
mention_status?: Array<ChatMentionStatus>, 
/**
 * Files and images attached (#107), in the order they were chosen.
 * Empty for a deleted message: its files went with it.
 */
files: Array<ChatFile>, 
/**
 * Pinned (#119).
 */
pinned: boolean, 
/**
 * A call's transcript ([`TRANSCRIPT_VIA`], Arugula #1922): the batch's
 * lines by speaker, and its pauses, for a page to draw. `text` has the
 * same as Markdown. Empty for any other message.
 */
transcript?: Array<TranscriptItem>, 
/**
 * A call's summary ([`SUMMARY_VIA`], Arugula #1923), with its
 * proposals as they are now. `None` for any other message.
 */
summary?: ChatCallSummary, 
/**
 * A call's item ([`CALL_ITEM_VIA`], Arugula #2219): when it started,
 * whether it ended, who was on it and its summary's place. With its
 * summary, once there is one, in `summary`. `None` for any other
 * message.
 */
call?: ChatCall, 
/**
 * Not something said but something that happened (#119): `author` set
 * the topic or pinned a message. Drawn dim and centered; never
 * counted unread, pushed, edited or reacted to.
 */
system?: ChatSystem, 
/**
 * A reply (#106): the number of its thread's first message. The
 * room's list has it only with `also`; the thread has it always.
 */
parent?: number, 
/**
 * A reply that was also sent to the channel.
 */
also: boolean, 
/**
 * The thread of replies this message starts, once it has any.
 */
thread?: ChatThread, 
/**
 * Its tags, in any room (Arugula #1536, #1582).
 */
tags?: Array<ChatTag>, 
/**
 * Who it reached there, as the bus delivered it (Arugula #1536).
 */
reached?: ChatReached, 
/**
 * The slug its poster gave it for watchers ([`signal_check`]'s,
 * Arugula #1538), such as `first_run_ready`, which a page acts on too
 * (Arugula #2451). `None` for a message posted without one.
 */
signal?: string, };

export type ChatMessages = { room: ChatRoom, 
/**
 * Oldest first. With `thread`, its replies.
 */
messages: Array<ChatMessage>, 
/**
 * There are more in the direction asked.
 */
more: boolean, 
/**
 * With `thread`: the message that starts it, deleted or not.
 */
parent?: ChatMessage, };

/**
 * `POST /api/chat/rooms/{id}/mute`: no pushes from this room.
 */
export type ChatMute = { muted: boolean, };

/**
 * `POST /api/chat/teams/{team}/channels`: owners and editors make them.
 */
export type ChatNewChannel = { name: string, 
/**
 * Invite-only and out of the browser (#118); else public.
 */
private: boolean, topic: string, 
/**
 * Everyone who joins the team later joins it too.
 */
auto_join: boolean, };

/**
 * `POST /api/chat/teams/{team}/dms`: the DM with a teammate, or (#117,
 * with `and`) with up to seven more, made the first time: the same people
 * again reopen it.
 */
export type ChatNewDm = { with: string, and: Array<string>, };

/**
 * `POST /api/chat/live/open`: the room a page's stream has open (`None`:
 * none, or the page is hidden). Nobody is pushed for a room they have
 * open. A page with several chat blocks (#123) has several: `room` is the
 * first and `more` the rest.
 */
export type ChatOpen = { stream: string, room: string | null, more?: Array<string>, 
/**
 * The thread open beside the room (#106), by its first message's
 * number: replies in it aren't pushed for.
 */
thread?: number, 
/**
 * The agents whose dots or thread strip the page shows, by room and
 * machine (Arugula #2185, #2286): the stream hears [`ChatLive::Agents`]
 * for those machines. Control keeps a pair only when the machine's
 * agents posted or were told in the room lately; at most
 * [`OPEN_AGENTS_MAX`].
 */
agents?: Array<ChatOpenAgent>, };

/**
 * A machine whose agents' dots a page shows in a room ([`ChatOpen::agents`]).
 */
export type ChatOpenAgent = { room: string, machine: string, };

/**
 * `POST /api/chat/targets`: the thread about a pane or a session, or an
 * object (M196, `machine` empty), made the first time by someone who may
 * read it.
 */
export type ChatOpenTarget = { machine: string, kind: ChatTargetKind, target: string, };

/**
 * A pane a message names, as the reader sees it: whether its chip opens
 * for them (they may reach the machine), and the machine's name.
 */
export type ChatPane = { machine: string, machine_name: string, pane: string, opens: boolean, };

/**
 * A pane a message names, as the poster sends it.
 */
export type ChatPaneRef = { machine: string, pane: string, };

/**
 * Someone, as the reader sees them.
 */
export type ChatPerson = { account: string, name: string, 
/**
 * They've paused their notifications (do not disturb, #115): a moon
 * on their avatar. Only that it's on, never until when or why.
 */
dnd: boolean, 
/**
 * In a thread's repliers: the agent that replied for `account`, so its
 * face is the agent mark, not its person's picture (Arugula #2019). Its
 * person's own replies are a replier of their own. An older control
 * leaves it out, and the replier reads as the person.
 */
agent?: ChatAgent, };

/**
 * One pinned message, in `GET /api/chat/rooms/{id}/pins` (#119).
 */
export type ChatPin = { message: ChatMessage, 
/**
 * Who pinned it, and when.
 */
by: string, by_name: string, at: number, };

/**
 * `GET /api/chat/rooms/{id}/pins`: the room's pins, the newest first,
 * as the reader sees the messages.
 */
export type ChatPins = { pins: Array<ChatPin>, };

/**
 * `POST /api/chat/rooms/{id}/messages`.
 */
export type ChatPost = { text: string, 
/**
 * A pane the message is about: only one on a machine the poster may
 * reach.
 */
pane?: ChatPaneRef, quote?: string, 
/**
 * Files uploaded for this message (ids from `POST .../files`, #107):
 * the poster's own, for this room, not attached before. A message may
 * be only files.
 */
files?: Array<string>, 
/**
 * "Notify anyway" (#115): in a DM, push the other person though they
 * have paused notifications. For this message only; anywhere else it
 * does nothing.
 */
notify_anyway?: boolean, 
/**
 * In a thread (#647): who this wakes, chosen in the composer, in place
 * of the agent it replies to. Agents the text names come too. Empty:
 * nobody. Absent: as before this field. Ignored from an agent, and
 * outside a thread.
 */
to?: Array<ChatPostTarget>, 
/**
 * A reply in the thread of this message (#106): the number of a
 * message of the room that is not itself a reply.
 */
parent?: number, 
/**
 * With `parent`: also send it to the channel, as Slack's checkbox
 * does. The room's list shows it too.
 */
also?: boolean, 
/**
 * An agent's post: the name of the session that wrote it (#429). Kept
 * beside the agent, trimmed and cut short; a person's post ignores it.
 */
session?: string, 
/**
 * An agent's post: the id of its session's Claude Code conversation
 * (Arugula #1563), kept, never shown. A board's lead isn't told its own
 * post by it, whatever the session is called now. A person's post
 * ignores it.
 */
conversation?: string, 
/**
 * An agent's post: the pane on its machine that wrote it (Arugula
 * #1779), kept, never shown. Two blocks of one name on a machine are
 * told apart by it: one's post in the other's thread is not the lead's
 * own. A person's post ignores it.
 */
from_pane?: number, 
/**
 * Its tags, in any room (Arugula #1536, #1582): who it's
 * for, by id. An agent's are read from its text instead (`@<board>`,
 * `@here`, `@channel`, `@cos`).
 */
tags?: Array<ChatTag>, 
/**
 * The poster's own name for this post (Arugula #2032), at most
 * [`POST_KEY_MAX`] characters: sent again with the same key, by the
 * same poster in the same room, it answers the post already made
 * (`again`) instead of making another. A post whose answer was lost (a
 * timeout) can be sent again safely.
 */
key?: string, 
/**
 * An agent's post as a log line (Arugula #2091): kept with `via`
 * [`SYSTEM_VIA`], still its author's and agent's, so it's drawn small
 * and centered, under who wrote it, and is never unread. The chief of
 * staff's "Done alone" lines. A person's post ignores it.
 */
line?: boolean, };

/**
 * An agent a message is for (#647), as [`ChatThreadAgent`] names it.
 */
export type ChatPostTarget = { 
/**
 * The machine's id, or a hosted session's `ses_` id.
 */
id: string, 
/**
 * The session on the machine, when it has a name.
 */
session?: string, };

export type ChatPosted = { seq: number, 
/**
 * The accounts it mentions, and the agents (`machine:<id>`, M198).
 */
mentions: Array<string>, 
/**
 * `@words` that named nobody who sees the room.
 */
unreached: Array<string>, 
/**
 * Why, for an `unreached` word that names a machine of the team (#572).
 */
unreached_why?: Array<ChatUnreachedWhy>, 
/**
 * Whom control pushed (not those with the room open, muted, or pushed
 * for it in the last minute).
 */
pushed: Array<ChatPushed>, 
/**
 * A comment on a native issue that's on GitHub (M205): what became
 * of its copy there, as far as it's known when the post returns. A
 * person's is `sending` then, and its end comes to them on the live
 * stream ([`ChatLive::Github`], Arugula #584). `None` anywhere else.
 */
github?: ChatToGithub, 
/**
 * Where each machine's agent mention in it has got to by now (#571):
 * `sending` for one whose daemon hasn't answered. Empty for a post that
 * mentions none.
 */
mention_status?: Array<ChatMentionStatus>, 
/**
 * The advice when an agent's top-level post mentioned nobody, pushed
 * nobody and went to a room no session leads; `None` otherwise.
 */
nobody?: string, 
/**
 * In any room that tags (Arugula #1536, #1582): who it's for, as its
 * tags resolved when it was posted; the message's own `reached` says
 * whom the bus delivered it to.
 */
reached?: ChatReached, 
/**
 * Its tags as kept, by id: an agent's, read from its text.
 */
tags?: Array<ChatTag>, 
/**
 * In a staff room (Arugula #1784): whom its words named there.
 */
staff?: ChatStaffReach, 
/**
 * A call's `last`, `ended` transcript batch (Arugula #1923): what to
 * summarise it with, when there's a transcript. `None` anywhere else.
 */
call_summary?: CallSummaryTicket, 
/**
 * The post was made before, by a send with the same `key` whose answer
 * was lost (Arugula #2032): `seq` is that one's, and nobody was told
 * again. Only `seq` and `mention_status` are said then.
 */
again?: boolean, 
/**
 * The thread it went in, by its first message's seq (Arugula #2411): a
 * `parent` that named a reply is that reply's thread's first message.
 * `None` for a post in the room.
 */
parent?: number, };

/**
 * Who's around, for one reader: themselves and everyone who shares a team
 * with them (nobody else is named, online or not), and the asked-for
 * machines they may see that are connected. Machines' agents show as
 * their machine, not as a person.
 */
export type ChatPresence = { 
/**
 * The reader's own choice.
 */
mode: PresenceMode, people: Array<ChatPresent>, machines_online: Array<string>, };

/**
 * One teammate's presence.
 */
export type ChatPresent = { account: string, state: PresenceState, };

/**
 * A proposal as its card draws it ([`ChatAsk::proposal`]).
 */
export type ChatProposal = { 
/**
 * `prp_…`.
 */
id: string, 
/**
 * `start`, `close`, `run_board`, `todo`, `dismiss_asks` or
 * `guided_findings` (control's own, as a guided session ends).
 */
action: string, 
/**
 * The session that proposed it, `ses_…`.
 */
by_session: string, 
/**
 * `start`: the issue.
 */
issue: ProposalIssue | null, 
/**
 * `start`: the repo it names, `owner/name`.
 */
repo: string | null, 
/**
 * `start`: what the new session is told (none: to work on the issue).
 */
prompt: string | null, 
/**
 * `close`: the sessions, as they are now.
 */
sessions: Array<ProposalSession>, 
/**
 * Why, in the agent's words.
 */
why: string, 
/**
 * `open`, `approved`, `denied` or `failed` (approved, and doing it
 * didn't work: `outcome` says why); `approving` (Arugula #1829) while a
 * `run_board`'s machine is still making its lead; a to-do's `open`,
 * `done`, `cant` or `cancelled`.
 */
state: string, 
/**
 * Who answered it, by name.
 */
answered_by_name: string | null, 
/**
 * What answering it did, in a line.
 */
outcome: string | null, 
/**
 * `start`, approved: the session it started.
 */
started: string | null, 
/**
 * `run_board`: the board, where its lead runs and what it may start.
 */
run?: ProposalRun, 
/**
 * `todo`: what to do, how, and its receipt.
 */
todo?: ProposalTodo, 
/**
 * `dismiss_asks` (Arugula #1745): the asks it dismisses, as the card
 * says each.
 */
asks: Array<ProposalAsk>, 
/**
 * `start`, `task` and `close` (Arugula #1860): the machine it acts on,
 * by name, when that machine said its remote input was off as the card
 * was raised, so Approve would be refused there. A `run_board`'s
 * machines say it in [`ProposalRun::checkouts`].
 */
remote_input_off?: string, 
/**
 * `guided_findings` (Arugula #2243): the guided session's summary and
 * its proposed rows, and once answered what each row became.
 */
guided?: GuidedCard, };

/**
 * Why control pushed someone.
 */
export type ChatPushWhy = "mention" | "dm" | "keyword" | "message" | "thread" | "agent";

export type ChatPushed = { account: string, why: ChatPushWhy, };

/**
 * Who a post in #agents or a board's channel reached (Arugula #1536), as
 * the bus delivered it: the leads by their boards' ids (one wake for a
 * lead of several, named under each), and the rest.
 */
export type ChatReached = { 
/**
 * The leads it reached, by their boards' ids.
 */
leads: Array<string>, 
/**
 * Every lead: a person's or the chief of staff's post in #agents.
 */
all?: boolean, 
/**
 * Only the active ones (`@here`), whether or not any were (Arugula
 * #1858: an `@here` that found none says so).
 */
active?: boolean, 
/**
 * The chief of staff (`@cos`).
 */
cos?: boolean, 
/**
 * How many chiefs of staff it reached, when more than `@cos`'s one can
 * be: `@here` in #agents reaches every live one (Arugula #1858).
 */
chiefs?: number, 
/**
 * A board channel's workers it reached.
 */
workers?: number, };

/**
 * `POST`/`DELETE /api/chat/rooms/{id}/messages/{seq}/reactions` (and the
 * same under `/api/daemon/chat/` for an agent, see [`agent_reactions`]):
 * add the caller's reaction, or take it back. The emoji is the body of a
 * post and `?emoji=` of a delete. Both answer the message ([`ChatMessage`]),
 * and doing either twice is not an error.
 */
export type ChatReact = { emoji: string, };

/**
 * One emoji on a message, as the reader sees it.
 */
export type ChatReaction = { emoji: string, 
/**
 * All who reacted with it; `who` names the first [`MAX_REACTORS_SHOWN`].
 */
count: number, 
/**
 * How many of `count` are agents' (#632); the rest are people's. An
 * older control leaves it out, and it reads as none.
 */
agents: number, 
/**
 * The reader has: a person's own reaction, or for an agent reading,
 * its own (never the owner's, nor the agent's for the owner).
 */
mine: boolean, who: Array<ChatReactor>, };

/**
 * Someone who reacted: an account, and the machine's agent if it was
 * the agent reacting for them.
 */
export type ChatReactor = { account: string, name: string, agent: ChatAgent | null, };

/**
 * `POST /api/chat/rooms/{id}/read`: read up to here (it only moves
 * forward).
 */
export type ChatRead = { seq: number, };

/**
 * A room as one person sees it.
 */
export type ChatRoom = { id: string, kind: ChatKind, 
/**
 * The team a channel or DM is in.
 */
team: string | null, 
/**
 * A channel's name (without `#`); a pane's or session's room is
 * named `pane 2`, `session 1`.
 */
name: string, 
/**
 * The machine a pane's or session's room is on, and its name.
 */
machine: string | null, machine_name: string | null, 
/**
 * The pane or session id there, or an object thread's global id.
 */
target: string | null, 
/**
 * The project an object thread is in (M196).
 */
project: string | null, 
/**
 * A DM's other person (for a group DM, the first of `others`).
 */
with: ChatPerson | null, 
/**
 * A DM's other people now, in account order (#117): one in a 1:1, and
 * a group DM is named after them unless it was renamed (`name`).
 */
others: Array<ChatPerson>, 
/**
 * An invite-only channel (#118), hidden from the browser.
 */
private: boolean, 
/**
 * The newest message's number, and the reader's read mark.
 */
last: number, read: number, 
/**
 * Messages after the read mark (not the reader's own), and how many
 * of those mention the reader.
 */
unread: number, mentions: number, 
/**
 * How much of `unread` wants the reader: what a count of it says. In
 * an object's thread, its mentions, and on an open native issue
 * assigned to the reader what isn't from their own agents; the rest
 * of `unread` is only a dot on its row. In any other room, `unread`.
 */
wants: number, 
/**
 * The reader turned its pushes off (`level` is `nothing`).
 */
muted: boolean, 
/**
 * What the reader is notified of here: their own choice for the room,
 * else their default for its kind (#113).
 */
level: NotifyLevel, 
/**
 * Whether `level` is the reader's own choice for this room (else it's
 * their default), so the menu can offer "use my default".
 */
level_own: boolean, 
/**
 * A channel its team's owners archived: read, not written.
 */
archived: boolean, 
/**
 * Whether the reader may post here now (a DM whose other person left
 * the team, an archive, an archived channel: no).
 */
writable: boolean, 
/**
 * What people wrote about a channel (#119); empty when nobody has.
 */
topic: string, description: string, 
/**
 * How many messages are pinned.
 */
pins: number, 
/**
 * Whether the reader may set the topic: a team can leave it to its
 * owners.
 */
topic_writable: boolean, 
/**
 * A staff room (Arugula #1275): a DM of one person and their own
 * agents, one per person per project (`project`), the chief of
 * staff's. Only that person and the agents their grants over their
 * DMs reach read it.
 */
staff: boolean, 
/**
 * The session that leads a staff room, or an issue's thread (Arugula
 * #1439): the posts there are delivered to it, never its own, as a
 * board thread's are to the board's lead (#414).
 */
lead?: ChatRoomLead, 
/**
 * The projects whose boards a post here may tag as `@<board>`, each
 * its lead (Arugula #1582): the room's own project, or a team
 * channel's or DM's team's projects. Empty from a server before it.
 */
tag_projects?: Array<string>, 
/**
 * The room's voice call (Arugula #1921, aru-146): present where the
 * reader may start or join one, so a page shows its call button only
 * then. Absent from a server without calls.
 */
call?: ChatRoomCall, };

/**
 * A machine whose agents reach a room through its owner's grant (M197).
 */
export type ChatRoomAgent = { 
/**
 * The owner's account, and their name now.
 */
owner: string, owner_name: string, machine: string, machine_name: string, 
/**
 * What it may do here: `threads.read`, `threads.post`, and on a
 * native issue's thread `issues.write`.
 */
powers: Array<string>, 
/**
 * Whether an `@` of the machine's name reaches it here (#428): control's
 * own check when it routes a mention, not the page's reading of `powers`.
 */
mentionable: boolean, 
/**
 * With `mentionable`: the names of the sessions its agents posted from
 * in this room in the last week, newest first, at most five (#428). Only
 * the room's detail fills it.
 */
sessions: Array<string>, };

/**
 * A room's voice call as the reader sees it ([`ChatRoom::call`]).
 */
export type ChatRoomCall = { 
/**
 * Who's in it now, by account, each once however many tabs or devices
 * they joined from (Arugula #2016). Empty: nobody's on a call here.
 */
people: Array<string>, 
/**
 * The characters in it now (`chr_…`, Arugula #2002, #2016), each once.
 * Never its transcriber. Empty from a server before it.
 */
characters?: Array<string>, 
/**
 * Their names, `people`'s then `characters`', in order, so the call
 * button says who's on before you join. Empty from a server before it.
 */
names?: Array<string>, };

/**
 * `PATCH /api/chat/rooms/{id}`: a channel renamed or archived, by its
 * team's owners; a DM renamed (`name`).
 */
export type ChatRoomChange = { name?: string, archived?: boolean, };

/**
 * `GET /api/chat/rooms/{id}`: a room and who sees it (whom `@` reaches).
 */
export type ChatRoomDetail = { room: ChatRoom, 
/**
 * Who sees the room: a channel's or a group DM's members (#118).
 */
people: Array<ChatPerson>, 
/**
 * The reader may add and remove a channel's members: its creator and
 * its team's owners.
 */
can_manage: boolean, 
/**
 * The agents a live grant lets read or post here (M197), for everyone
 * in the room to see: "Jake's agents on geek can read and post here".
 */
agents: Array<ChatRoomAgent>, };

/**
 * The session leading a room ([`ChatRoom::lead`]): its machine, the
 * machine's name ("" for one that's gone) and the session's name there.
 */
export type ChatRoomLead = { machine: string, machine_name: string, session: string, };

/**
 * `GET /api/chat`: every room the reader sees.
 */
export type ChatRooms = { rooms: Array<ChatRoom>, 
/**
 * Unread replies in the threads the reader follows, and how many
 * mention them (#106): the Threads view's badge, which the rooms'
 * own counts leave out.
 */
threads_unread: number, threads_mentions: number, 
/**
 * The same counts by room, only the rooms with something unread: what
 * a page that lists some rooms adds up for its badge, so the Threads
 * badge counts what its view shows. Empty from a server that doesn't
 * say; then the two totals are all there is.
 */
threads_by_room: Array<ThreadsUnread>, 
/**
 * Chat is off for the reader (Arugula #1935): `rooms` are only those
 * in their own scope, their personal projects' home, which needs no
 * team's chat. Only to a reader who asked with `?home=1`, whose
 * `GET /api/chat/live?home=1` then streams those rooms; to the rest,
 * and from a server from before, chat off is a 403 `chat_off`.
 */
chat_off?: boolean, };

/**
 * `PUT /api/chat/rooms/{id}/messages/{seq}/saved`: save the message for
 * later (again: it changes the reminder, and un-does "done"). `remind_at`
 * (ms since the epoch, in the future, at most [`SAVED_REMIND_MAX_MS`] away)
 * is when to push the reader once.
 */
export type ChatSave = { remind_at: number | null, };

/**
 * `GET /api/chat/saved`: the reader's saved messages in rooms they still
 * see, the ones to do newest saved first, then the done ones.
 */
export type ChatSaved = { items: Array<ChatSavedItem>, };

/**
 * `PATCH .../saved`: mark a saved message done, or not.
 */
export type ChatSavedDone = { done: boolean, };

/**
 * One saved message, with its room (the reader still sees it).
 */
export type ChatSavedItem = { room: string, seq: number, saved_at: number, 
/**
 * When it was marked done.
 */
done: number | null, 
/**
 * When it will push the reader (or did: `reminded`).
 */
remind_at: number | null, reminded: boolean, message: ChatMessage, };

/**
 * A section the account made.
 */
export type ChatSection = { 
/**
 * Made by the page that creates it (`s_` and hex), stable under rename.
 */
id: string, name: string, 
/**
 * Room ids, in the order the person dragged them.
 */
rooms: Array<string>, };

/**
 * `GET /api/chat/sidebar`, and the body of `PUT` (which replaces it).
 */
export type ChatSidebar = { 
/**
 * Starred rooms, in the order they were starred.
 */
starred: Array<string>, 
/**
 * The account's own sections, top to bottom, below Starred.
 */
sections: Array<ChatSection>, 
/**
 * Groups shown shut, by key: `starred`, a section's id, or a built-in
 * group's (`<team>/channels`, `<team>/dms`, `machine/<id>`, `archives`).
 */
collapsed: Array<string>, 
/**
 * Groups not sorted by name, by the same keys.
 */
sorts: { [key in string]: ChatSort }, };

/**
 * How a group's rooms are ordered.
 */
export type ChatSort = "name" | "recent";

/**
 * [`chat_staff_call`]'s answer.
 */
export type ChatStaffCall = { 
/**
 * The staff room, as [`chat_staff_room`] answers it.
 */
room: ChatRoom, 
/**
 * The token to join its call with.
 */
ticket: ChatCallTicket, 
/**
 * The reader's chief of staff, as [`chat_room_call_characters`] shows
 * it: `on` once it's on the call, else `cant` says why it couldn't
 * join (its machine is offline, or doesn't run talkers). None when the
 * reader has no chief of staff whose session runs where the room is.
 */
chief?: CallCharacter, };

/**
 * What a post in a staff room (Arugula #1784) did with the people it
 * named: only the room's person and their agents read it.
 */
export type ChatStaffReach = { 
/**
 * The room's person, by their login.
 */
person: string, 
/**
 * The `@words` of `unreached` that named another person of the
 * project: they can't read the room, so they weren't told.
 */
outside?: Array<string>, 
/**
 * The `@word` that named the room's person, when the post pushed them.
 */
notified?: string, };

/**
 * What a system line tells of (#119).
 */
export type ChatSystem = { 
/**
 * `topic` (its `text` is the new topic, empty when cleared),
 * `description` (likewise), `pin` or `unpin`.
 */
kind: string, 
/**
 * The pinned message's number, for `pin` and `unpin`.
 */
target: number | null, };

/**
 * A tag in a post in #agents or a board's channel (Arugula #1536), as
 * written (`text`, without the `@`) and as meant: a board's is its id,
 * so a rename keeps it.
 */
export type ChatTag = { "kind": "channel", text: string, } | { "kind": "here", text: string, } | { "kind": "cos", text: string, account?: string, } | { "kind": "board", board: string, text: string, } | { "kind": "character", text: string, handle: string, account?: string, };

/**
 * What a daemon's thread is about.
 */
export type ChatTargetKind = "pane" | "session" | "object";

/**
 * `GET`/`PUT /api/chat/teams/{team}/settings`: what a team's owners
 * decide about its chat (#114). Anyone in the team reads it, for the
 * composer; only an owner sets it.
 */
export type ChatTeamSettings = { 
/**
 * `@channel` and `@here` are for owners only.
 */
broadcast_owners: boolean, 
/**
 * Only owners set a channel's topic (#119).
 */
topic_owners: boolean, };

/**
 * The replies to a message, as one reader sees them (#106).
 */
export type ChatThread = { 
/**
 * Replies not deleted, and when the newest was written (ms).
 */
replies: number, last: number, 
/**
 * Who replied, the newest first, at most [`THREAD_REPLIERS`].
 */
repliers: Array<ChatPerson>, 
/**
 * The reader follows the thread. Always false to an agent.
 */
following: boolean, 
/**
 * The reader's mark in the thread (a room number), and the replies
 * after it that aren't theirs (only while they follow), and how many
 * of those mention them.
 */
read: number, unread: number, mentions: number, };

/**
 * One agent in a thread (#645): a session on someone's machine, or a hosted
 * session. Never its output, a tool's arguments or a path (aru-051).
 */
export type ChatThreadAgent = { 
/**
 * The session's name, as its machine called it, or a hosted session's
 * short id. Empty when a machine was told and no session has spoken.
 */
name: string, 
/**
 * The machine's id, or a hosted session's `ses_` id.
 */
id: string, 
/**
 * The machine's name, or the hosted box's.
 */
machine_name: string, 
/**
 * The owner's account and name; a hosted session's asker.
 */
owner: string, owner_name: string, hosted: boolean, state: ChatThreadAgentState, 
/**
 * With the owner's `work`: what it was started on.
 */
working_on?: string, 
/**
 * With the owner's `work`: the name of the tool it last ran.
 */
tool?: string, 
/**
 * The newest message of the thread it has taken in, or written.
 */
read_seq?: number, 
/**
 * Messages told to it that it hasn't taken in yet.
 */
waiting: number, 
/**
 * The agent a message goes to by default (#647): the thread's hosted
 * session, else the agent first in it.
 */
lead: boolean, 
/**
 * A hosted session's ask that its own lead answers first (Arugula
 * #1393, #1469): `state` is `needs_you`, and it waits on that agent,
 * not on a person, until `until`.
 */
with_lead?: WithLead, };

/**
 * What an agent in a thread is doing (#645).
 */
export type ChatThreadAgentState = "working" | "idle" | "needs_you" | "offline" | "failed" | "stopped" | "unknown";

/**
 * [`chat_thread_agents`]' answer: oldest in the thread first.
 */
export type ChatThreadAgents = { agents: Array<ChatThreadAgent>, };

/**
 * One thread the reader follows, in [`ChatThreads`].
 */
export type ChatThreadItem = { room: string, 
/**
 * The message that starts it, with its [`ChatThread`].
 */
parent: ChatMessage, 
/**
 * The newest reply, for the list's preview.
 */
latest: ChatMessage | null, };

/**
 * `POST /api/chat/rooms/{id}/threads/{seq}/read`: read the thread up to
 * here (a room number; it only moves forward). Answers the thread's first
 * message, with its [`ChatThread`].
 */
export type ChatThreadRead = { seq: number, };

/**
 * `GET /api/chat/threads`: the threads the reader follows in rooms they
 * see, the most recently active first (at most [`THREADS_LISTED`]), and
 * all their unread: the badge on the Threads view.
 */
export type ChatThreads = { threads: Array<ChatThreadItem>, unread: number, mentions: number, };

/**
 * A comment on an exported native issue, on its way to GitHub (M205): a
 * person's is sent as them through one of their machines, and waits as a
 * draft when none can; an agent's is a draft that waits for its person.
 * A person's post answers while its send is out (`sending`), and the
 * send's end comes after, on the live stream ([`ChatLive::Github`]).
 */
export type ChatToGithub = { 
/**
 * The draft (`dft_…`) that carries it.
 */
draft: string, 
/**
 * Being sent now, through one of the person's machines: the end comes
 * on the live stream (Arugula #584).
 */
sending: boolean, 
/**
 * On GitHub now.
 */
sent: boolean, 
/**
 * Its comment there, once sent.
 */
url: string | null, 
/**
 * Why it isn't there yet.
 */
why: string | null, };

/**
 * `PUT /api/chat/rooms/{id}/topic`: what a channel's members (or, when
 * the team says so, its owners) write about it. What's left out stays;
 * an empty one clears it. Each change posts a system line. Answers the room.
 */
export type ChatTopicSet = { topic?: string, description?: string, };

/**
 * `POST /api/chat/rooms/{id}/typing`'s body, which may be left out (#111).
 * `warm` (M262): the composer's text asks `@arugula`, so the project's
 * agents box is woken now, before the message is sent. A page sends it
 * once per composing burst. `show` false: only that, not typing (a reply
 * thread's composer, whose typing nobody is shown).
 */
export type ChatTyping = { warm: boolean, show: boolean, };

/**
 * A machine's word that reached nobody (#572): its agents can't read the
 * room, and `reads` are the rooms they do read that the poster also sees.
 */
export type ChatUnreachedWhy = { word: string, machine_name: string, reads: Array<string>, };

/**
 * `POST /api/chat/rooms/{id}/unread`: mark as unread from `seq`: the read
 * mark goes to just before it, backwards if need be (#116). The answer is
 * the room, as the reader now sees it.
 */
export type ChatUnread = { seq: number, };

export type Check = { name: string, source: CheckSource, state: CheckState, allow_failure: boolean, 
/**
 * Absolute (Forgejo's own are relative to the site; the adapter makes
 * them whole).
 */
url: string | null, description: string | null, run: RunRef | null, };

export type CheckSource = "status" | "action" | "check_run" | "pipeline_job";

export type CheckState = "queued" | "running" | "success" | "failure" | "cancelled" | "skipped" | "neutral" | "action_required" | "manual";

export type Child = { weight: number, node: Node, };

/**
 * A branch's open red issue.
 */
export type CiAlertOpen = { branch: string, 
/**
 * The issue's id (`iss_`) and number.
 */
issue: string, number: number, opened_at: number, };

/**
 * A project's CI alerts (native #774): chant's signed CI events open,
 * comment on and close a "main is red" native issue. Never the key.
 */
export type CiAlerts = { 
/**
 * The project's id (`personal` asked is answered with the real one).
 */
project: string, 
/**
 * On: a key is kept and events are taken.
 */
on: boolean, 
/**
 * The URL chant posts to: `ci.green.notify.webhook`'s variable.
 */
url: string, 
/**
 * Who a new red issue mentions (accounts), in order.
 */
people: Array<string>, 
/**
 * They're assigned it as well.
 */
assign: boolean, 
/**
 * Who made the key in use (an account, empty once it's deleted), and
 * when. `None` while off.
 */
key_made_by: string | null, key_made_at: number | null, 
/**
 * When the last signed event arrived.
 */
last_event_at: number | null, 
/**
 * Each branch's open red issue.
 */
open: Array<CiAlertOpen>, };

/**
 * The answer to [`PROJECT_CI_ALERTS_KEY`]: the new key, shown this once,
 * and the alerts as they are now. chant reads it from
 * `ci.green.notify.key`'s variable.
 */
export type CiAlertsKey = { key: string, alerts: CiAlerts, };

/**
 * `PATCH` [`PROJECT_CI_ALERTS`]: whom a new red issue mentions, whether it
 * assigns them, or `on: false` to turn alerts off (the key goes; the
 * issues stay). Each is optional; turning on is [`PROJECT_CI_ALERTS_KEY`].
 */
export type CiAlertsSettings = { on?: boolean, people?: Array<string>, assign?: boolean, };

/**
 * Control messages from a client.
 */
export type ClientMsg = { "type": "attach", panes: Array<AttachPane>, zstd?: boolean, acks?: boolean, 
/**
 * The client encodes keys for the kitty keyboard protocol (M31).
 * Unused since #806: programs asking are told it's there whoever
 * is attached. Kept so older clients and daemons still agree.
 */
kitty_keys?: boolean, } | { "type": "ack", pane: number, offset: number, } | { "type": "detach", panes: Array<number>, } | { "type": "view", tab: number, cols: number, rows: number, zoom: number | null, claim: boolean, typed?: boolean, 
/**
 * The person pressed "Use this window's size" (#1502).
 */
asked?: boolean, } | { "type": "intent", id: number | null, intent: Intent, } | { "type": "pane", pane: number, op: PaneOp, } | { "type": "focus", pane: number | null, 
/**
 * A desktop window says whether it has the keyboard (#1572): the
 * one that has it takes the size from the same person's window
 * that doesn't. Phones and older clients leave it out, and keep
 * #473's rule.
 */
front?: boolean, } | { "type": "dismiss_notice", key: string, } | { "type": "ping", id: number, } | { "type": "subscribe", summary: boolean, } | { "type": "follow", pane: number, on: boolean, } | { "type": "block_patches" } | { "type": "hand", tools: Array<HandTool>, name?: string, } | { "type": "hand_reply", id: number, result?: unknown, error?: string, };

/**
 * A command the shell integration reported.
 */
export type CommandInfo = { text: string | null, cwd: string | null, exit: number | null, started_ms: number, ended_ms: number | null, 
/**
 * Stream offsets of its output: `tail --from start`.
 */
start: number, end: number | null, 
/**
 * Who started it (M13), when someone other than the owner might have.
 */
by?: string, };

/**
 * `POST /api/projects/{project}/trackers`: connect a Plane project. A
 * project's owner or editor may. `project` is Plane's project id or its
 * identifier. Control reads the project with the key first: a key Plane
 * refuses or a project it doesn't know is a 422 and nothing is kept. The
 * key and the webhook secret are sealed and never come back.
 */
export type ConnectTracker = { workspace_slug: string, project: string, api_key: string, webhook_secret: string | null, };

/**
 * `POST /api/conversations/continue`: a Claude Code or Codex conversation
 * going on in a terminal pane, the person's own `claude --resume <id>` (or
 * `codex resume <id>`) in its folder, in a new tab named after it: no
 * adapter to install. The pane
 * or block that has it already, if one of ours does.
 */
export type ContinueConversationRequest = { 
/**
 * Its id, or a unique prefix.
 */
id: string, 
/**
 * Its folder is gone: run it in home instead.
 */
home?: boolean | null, 
/**
 * The new tab's session (name or id). Default: `from_pane`'s, else
 * the first.
 */
session?: string | null, from_pane?: number | null, 
/**
 * It's running in a terminal outside Arugula: stop it there first
 * (Move here; SIGINT, then SIGTERM, never SIGKILL), then continue it.
 * Refused if it won't stop or isn't the owner's.
 */
move_here?: boolean | null, };

/**
 * What continuing a conversation answers: the pane it goes on in
 * (`opened`: made now, not there already), or, with none, that its folder
 * is gone (`folder_gone`: ask again with `home`).
 */
export type ContinueConversationResponse = { pane?: number, opened: boolean, conversation: string, 
/**
 * The folder it runs in, or would have.
 */
cwd: string, folder_gone?: boolean, };

/**
 * A machine's standing with Arugula control (#325): whether and where
 * it's joined, whether control is reachable, or that control dropped it.
 * The page, the tray and `arugula status` all show this.
 */
export type ControlState = { 
/**
 * `not_joined`, `joined` or `dropped`.
 */
state: "not_joined" | "joined" | "dropped", 
/**
 * The control it's (or was) joined to.
 */
url?: string, 
/**
 * Joined: this machine's id in control, its directory's. The desktop
 * app tells control's page which machine is its own, whose channel
 * the app carries as one of the machine's own windows (Arugula #1861).
 */
id?: string, 
/**
 * `account` or `team`.
 */
kind?: "account" | "team", 
/**
 * The team's name, or the account's login (empty until control says).
 */
name?: string, 
/**
 * Joined: reachable through control now (its relay socket is up; for a
 * sandbox behind a provider's proxy, the last refresh worked).
 */
connected: boolean, 
/**
 * When control last answered (ms since the epoch).
 */
seen_ms?: number, 
/**
 * Joined: what last went wrong talking to control, until it works again.
 */
error?: string, 
/**
 * Dropped: what control said ("not an enrolled daemon (left, or
 * revoked?)", or that its key was removed, #330).
 */
said?: string, 
/**
 * Dropped: when this machine first heard it (ms since the epoch).
 */
dropped_ms?: number, 
/**
 * Dropped: a join waiting for approval, its code (a machine whose key
 * was removed asks to join again with a new key by itself, #330; or
 * someone started one), and where a signed-in device approves it.
 */
code?: string, approve?: string, };

/**
 * How the owner keeps Your work on this machine, as it is now.
 */
export type ConversationsView = { folded: boolean, 
/**
 * Hidden folders, in the order they were hidden.
 */
hidden: Array<string>, };

/**
 * `POST /api/conversations/view` (Arugula #2135): how the owner keeps Your
 * work on this machine, for every browser, phone and app that reaches it.
 * Each field left out stays as it was.
 */
export type ConversationsViewRequest = { 
/**
 * Fold Your work to one line, or open it.
 */
folded?: boolean | null, 
/**
 * Hide this folder.
 */
hide?: string | null, 
/**
 * Show this hidden folder again.
 */
show?: string | null, };

/**
 * An editor's debug session.
 */
export type DebugState = { 
/**
 * `running` or `paused`.
 */
state: "running" | "paused", 
/**
 * Why it stopped: `breakpoint`, `exception`, `step`, ...
 */
reason?: string | null, file?: string | null, line?: number | null, };

/**
 * A decision covering a region, as chant's intent read ranks it
 * (`graph --intent <dir>`'s `why.decisions`, #617): chant does the
 * `member:` and `path:` covering and follows supersession.
 */
export type DecisionRef = { id: string, title: string | null, state: string | null, 
/**
 * How it covers the region: `carried`, `path`, `contract`, `issue`,
 * `member`, or `related` (only through supersession or a commit).
 */
relevance: string, 
/**
 * Not superseded.
 */
current: boolean, 
/**
 * In a state its kind closes, such as ratified.
 */
closed: boolean, };

/**
 * Changes to the last [`State`]: each pane in `panes` is `{id, ...}` with
 * only the fields that changed (a field set to `null` went back to its
 * default, absent); `gone` panes left this client's view. `machines` and
 * `presence` are whole when present. Anything else (sessions, tabs, options,
 * roles) changes with a new `State`.
 */
export type Delta = { panes?: Array<{ id: PaneId } & Partial<PaneInfo>>, gone?: Array<number>, machines?: Array<Machine> | null, presence?: Array<Presence> | null, 
/**
 * Whole when present, like `presence` (#551).
 */
notices?: Array<Notice> | null, };

/**
 * Diagnostic counts: errors, warnings, information.
 */
export type Diag = { e: number, w: number, i: number, };

/**
 * An edit an agent proposes, waiting as a diff (M28).
 */
export type DiffInfo = { 
/**
 * What `accept` and `reject` name.
 */
id: string, 
/**
 * The file it changes (whole path), and relative to the pane's
 * directory when it's inside.
 */
file: string, 
/**
 * Lines added and removed.
 */
added: number, removed: number, 
/**
 * The change as a unified diff, cut short when it's long.
 */
text: string, 
/**
 * It makes a new file.
 */
new?: boolean, at_ms: number, 
/**
 * Which IDE shows it: `arugula`, or the one diffs go to.
 */
ide: string, 
/**
 * The terminal whose nvim shows it too, as a vimdiff (#1732): the card
 * says "Also open in nvim (pane %N)".
 */
nvim?: number, };

export type Dir = "row" | "column";

/**
 * `GET /api/docs/ID/assets/NAME` (#608): a picture, as the Doc block's
 * `doc_asset` answers it. The type is what the bytes say.
 */
export type DocAsset = { mime: string, 
/**
 * Base64.
 */
data: string, };

/**
 * `GET /api/docs/ID/content` (#608): the Doc read from its files, without
 * opening it in a block, in the shape the Doc block's state has, so the
 * same renderer draws it.
 */
export type DocContent = { title: string, entries: Array<DocContentEntry>, assets: Array<DocContentAsset>, rev: number, 
/**
 * The Doc's id in the library.
 */
doc?: string | null, 
/**
 * The folder couldn't be read back: what to tell the person.
 */
error?: string | null, };

/**
 * A picture a Doc keeps, as its state lists it; `doc.asset` has the bytes.
 */
export type DocContentAsset = { name: string, mime: string, size: number, rev: number, };

/**
 * One section of a Doc as `GET /api/docs/ID/content` has it: the Doc block's
 * entry. `body` is null while the section is pending.
 */
export type DocContentEntry = { id: string, heading: string, intent: string, body: string | null, rev: number, };

/**
 * How a Doc is laid out: one page (`doc`), its sections as tabs (`tabs`),
 * or a prototype alone (`prototype`). A Doc that doesn't say is `doc`. A
 * layout this build doesn't know (a newer peer's) reads as `doc`, never as
 * an error. A Doc's tabs are its sections; "tab" elsewhere is a session's.
 */
export type DocLayout = "doc" | "tabs" | "prototype";

/**
 * `GET /api/doc-links/ID` (#1066): a shared Doc's URL, with its key.
 */
export type DocLinkUrl = { url: string, };

/**
 * `POST /api/docs/ID/move` (Arugula #863): give a Doc to a team. The team
 * Doc is made from it, and the library keeps only a pointer to it. With no
 * `project`, the current one (the one rule MCP's tools choose by), which
 * must be a team's.
 */
export type DocMoveRequest = { project?: string | null, };

/**
 * Where a Doc went: the team's project and the team Doc there.
 */
export type DocMoved = { 
/**
 * The project's id (`prj_…`) and name.
 */
project: string, name: string, 
/**
 * The team Doc's id (`pdc_…`), and its page on the platform.
 */
id: string, link?: string | null, };

/**
 * `POST /api/docs/open` (#1493): a Doc from the library in a block. Exactly
 * one of `id` and `link` names it.
 */
export type DocOpenRequest = { 
/**
 * The Doc's id (`docs.list` has them).
 */
id?: string | null, 
/**
 * A link's id, as control's Shared Docs lists it (#1494): the Doc that
 * link shares.
 */
link?: string | null, session?: string | null, split?: number | null, };

/**
 * The block that shows the Doc: the one that had it open, or a new one.
 */
export type DocOpened = { pane: number, };

/**
 * `GET /api/docs/ID/preview` (#588): a Doc's first paragraphs, as plain
 * text, without opening it in a block.
 */
export type DocPreview = { opening: Array<string>, };

/**
 * One Doc in the library (#1493): `GET /api/docs`. `open` is the block
 * that shows it now, `shared` its link's dates and id (never its key).
 */
export type DocRow = { id: string, title: string, made: number, updated: number, 
/**
 * Who made it: an agent (`mcp:NAME`), a person's driver name, or
 * `migrated` for a Doc that predates the library.
 */
by: string, open?: number | null, shared?: DocShared | null, 
/**
 * Its opening line, as plain text (#588). Empty until it has one.
 */
summary: string, 
/**
 * Its sections, for the list's picture of its shape and its outline.
 */
sections: Array<DocSectionShape>, 
/**
 * How it is laid out; `doc` for a Doc that never said, and from a
 * daemon from before layouts.
 */
layout: DocLayout, };

/**
 * One section of a Doc, as the Docs list shows it (#588). A fenced block is
 * a figure and not words, or a prototype's code reads as a long essay.
 */
export type DocSectionShape = { heading: string, words: number, figures: number, };

/**
 * `POST /api/docs/ID/share`: `update` makes the Doc's link show it as it is
 * now (it has one already); otherwise the Doc gets a link.
 */
export type DocShareRequest = { update: boolean, };

/**
 * When a Doc was shared with a link, and last updated.
 */
export type DocShared = { made: number, updated: number, 
/**
 * The link's id, as control's list of shared Docs names it (never the
 * key): that list titles its rows from it (UI audit #174).
 */
link: string, };

/**
 * A team's project a Doc can move to.
 */
export type DocTeam = { project: string, name: string, };

/**
 * `GET /api/docs/team` (Arugula #863): the team a Doc here would move to
 * with no project named, so the Docs page can offer Move to <team>. Null
 * when the current project is a personal one, or control can't say (`why`).
 */
export type DocTeams = { team?: DocTeam | null, why?: string | null, };

/**
 * An agent's write, waiting for a person.
 */
export type Draft = { id: string, 
/**
 * Who drafted it (`mcp:claude-code`, `agent`).
 */
by: string, at_ms: number, status: DraftStatus, 
/**
 * Who sent or dropped it, and when.
 */
settled_by?: string, settled_ms?: number, url?: string, 
/**
 * The last send failed: why (it waits again, text kept).
 */
error?: string, } & ({ "method": "comment", body: string, } | { "method": "review", event: ReviewEvent, body?: string, 
/**
 * Line comments sent with it (#1800).
 */
comments?: Array<LineComment>, 
/**
 * The head its line comments were written on (GitHub's `commit_id`).
 */
commit?: string, } | { "method": "merge", style?: string, } | { "method": "rerun_checks" } | { "method": "live", on: boolean, });

export type DraftSent = { draft: ForgeDraft, 
/**
 * `via: "browser"`: GitHub's page to open; the draft isn't sent yet.
 */
authorize: string | null, 
/**
 * How it went: `token` (as the person, through GitHub's authorization)
 * or `machine`.
 */
via: string | null, 
/**
 * The machine's name, when one sent it.
 */
machine: string | null, };

export type DraftStatus = "waiting" | "sent" | "dropped";

/**
 * A pane's driver (M13).
 */
export type Driver = { 
/**
 * Principal id (`owner`, `tailnet:<login>`, `account:<id>`).
 */
who: string, name: string, };

/**
 * Why a mention was dropped (#613).
 */
export type DropWhy = "stopped" | "exited";

/**
 * Where to put something relative to a pane.
 */
export type Edge = "left" | "right" | "top" | "bottom" | "center";

/**
 * What an editor says about itself in summaries (M28, S17's schema):
 * what changes about once in ten seconds, and the cursor's line. The
 * file's text and the cursor's moves are content and go only to followers
 * ([`ServerMsg::Follow`]).
 */
export type EditorInfo = { 
/**
 * `vscode`, `cursor`, `code-server`, `nvim`, ...
 */
app: string, 
/**
 * VS Code's remote: `ssh-remote`, `dev-container`, ... (`None`: local).
 */
remote?: string | null, 
/**
 * The remote's authority (`ssh-remote+geek`), to open the same file
 * from a desktop editor.
 */
authority?: string | null, 
/**
 * The machine it runs on, as it names itself.
 */
hostname?: string | null, 
/**
 * Diagnostics across the workspace.
 */
diag: Diag, 
/**
 * Files with unsaved changes.
 */
dirty: number, debug?: DebugState | null, 
/**
 * A file with merge conflict markers that's open.
 */
conflict?: string | null, 
/**
 * How many people follow it now: the editor says so.
 */
followers: number, 
/**
 * The cursor's line in its file (from 1), for its card.
 */
line?: number | null, 
/**
 * It can't be followed: an nvim the daemon found in a pane and reads
 * over its RPC socket, without arugula.nvim to send a follow stream
 * (#1730).
 */
no_follow?: boolean, 
/**
 * Arugula can add arugula.nvim to this nvim (#1733): the daemon reads
 * it over its socket and found no copy of the plugin anywhere it
 * would load from, so nothing (a plugin manager) owns one. The "Add
 * arugula.nvim" tip (#1735) shows on it and calls
 * `nvim_plugin.install` for the pane.
 */
offer_plugin?: boolean, 
/**
 * The editor's process, when it runs in a terminal pane: nvim's
 * server pid (`vim.fn.getpid()`), the same over its socket (#1730) and
 * from arugula.nvim. A new one is a new nvim, which is what nvim's key
 * tip (#1735) shows on.
 */
pid?: number | null, 
/**
 * Its version, when it says (nvim's `0.11.6`): nvim's key tips that
 * need a newer nvim aren't shown to an older one (#1735).
 */
version?: string | null, };

/**
 * An embed block has no methods but `state`.
 */
export type EmbedCall = never;

/**
 * An embed block's config: the document's own URL, which a provider in
 * [`crate::embed::PROVIDERS`] claims.
 */
export type EmbedConfig = { url: string, };

/**
 * Who made a page an embed block frames.
 */
export type EmbedProvider = "google_docs" | "google_sheets";

/**
 * An embed block's state: what its frame loads, and whose it is.
 */
export type EmbedState = { 
/**
 * The document's own page: where Open goes.
 */
url: string, 
/**
 * What the frame loads: the provider's embed form of `url`.
 */
src: string, provider: EmbedProvider, 
/**
 * What people call the provider: "Google Docs".
 */
provider_name: string, 
/**
 * The host the frame is on, which the block's chrome names.
 */
domain: string, };

/**
 * What a [`GuidedEntry`] is.
 */
export type EntryKind = "started" | "moved" | "passed" | "snagged" | "skipped" | "reopened" | "note" | "question" | "answer" | "recording" | "ended" | "other";

export type Event = { 
/**
 * Provider-prefixed, stable across polls (`fj-1403`).
 */
id: string, at: number, actor: string | null, kind: EventKind, 
/**
 * The forge's own name for it, when it's `other` (or more exact).
 */
what?: string, 
/**
 * Who a request is for.
 */
target?: Reviewer, body?: string, 
/**
 * A push: how many commits, and whether it was forced.
 */
commits?: number, force?: boolean, };

export type EventKind = "commented" | "review_comment" | "reviewed" | "review_requested" | "review_request_removed" | "review_dismissed" | "pushed" | "labeled" | "assigned" | "renamed" | "referenced" | "merged" | "closed" | "reopened" | "branch_deleted" | "milestone" | "mentioned" | "other";

/**
 * A read of the log: its events in `seq` order, as stored (metadata
 * only), and where to read on from.
 */
export type EventsPage = { events: Array<LogEvent>, 
/**
 * The next read's `after`: past every event this one looked at,
 * including those it left out (another project's or type's, or one
 * the agent may not see), so none is read twice.
 */
next_after: number, 
/**
 * The log's newest number when it was read. `next_after` below it:
 * there's more to read.
 */
head: number, 
/**
 * The log no longer keeps the events after `after` numbered below
 * this: they were older than it keeps them, and are gone. None when it
 * had them all.
 */
gone_before?: number | null, 
/**
 * The zone read, `team:…` or `account:…`, when it was asked with
 * [`SCOPE_ZONE`] (Arugula #1912); None for one project's.
 */
zone?: string, 
/**
 * With `zone`: the projects it covered, each event's
 * [`EventScope::project`] one of them.
 */
projects?: Array<ZoneProject>, };

export type ExportedIssue = { issue: NativeIssue, events: Array<IssueEvent>, 
/**
 * Oldest first; deleted ones left out.
 */
comments: Array<IssueComment>, };

/**
 * Someone an export names, with what they're called now.
 */
export type ExportedPerson = { account: string, name: string, };

/**
 * An Arugula tool call that failed: which, and what it said. Never its
 * arguments.
 */
export type FailedCall = { 
/**
 * The tool (`forge_read`) or CLI command (`arugula run`).
 */
tool: string, 
/**
 * Its kind, for a tool that has kinds (`issue`).
 */
kind: string | null, 
/**
 * Its error, at most [`MAX_ERROR`] bytes. Untrusted.
 */
error: string, };

/**
 * A send taken.
 */
export type FeedbackAck = { 
/**
 * `fbk_…` ([`ID_PREFIX`]).
 */
id: string, 
/**
 * What people are shown for it: `F-` and a short form (`F-7K2Q9X`).
 */
shown: string, };

/**
 * The agent that wrote it, as it says: each at most [`MAX_SHORT`].
 * Untrusted.
 */
export type FeedbackAgent = { 
/**
 * `claude-code`, `codex`.
 */
name: string, version: string | null, model: string | null, };

/**
 * The agent writing it, as it says: `FeedbackAgent`'s fields.
 */
export type FeedbackAgentInfo = { name: string, version?: string, model?: string, };

/**
 * Where the sender was. The daemon fills it in for the CLI and MCP, the
 * web client for itself; each field is left out when not known.
 */
export type FeedbackContext = { 
/**
 * Arugula's version: the daemon's, or the web client's.
 */
version: string | null, os: Os | null, arch: Arch | null, 
/**
 * How far through getting started the sender is: a step's name
 * (letters, digits, `-` and `_`).
 */
onboarding: string | null, 
/**
 * The web client's route, without its query or fragment.
 */
route: string | null, 
/**
 * The last Arugula tool call that failed for the sender, if one did.
 */
failed: FailedCall | null, };

/**
 * What it is.
 */
export type FeedbackKind = "bug" | "missing" | "idea" | "praise" | "other";

/**
 * A send refused (the status each reason has is beside it).
 */
export type FeedbackRefused = { 
/**
 * [`RATE_LIMITED`], [`ANONYMOUS_OFF`], [`TOO_LARGE`], [`POW_MISSING`]
 * or [`POW_BAD`]; another is a reason this side doesn't know yet.
 */
error: string, 
/**
 * The difficulty control asks, with [`POW_MISSING`] and [`POW_BAD`].
 */
difficulty: number | null, 
/**
 * When to try again (seconds), with [`RATE_LIMITED`].
 */
retry_after: number | null, };

/**
 * `POST /api/feedback` (the `feedback.send` operation): what the person or
 * agent wrote. Names are `arugula_control_wire::feedback`'s: `kind` is
 * one of `FeedbackKind`'s, `source` of `FeedbackSource`'s and `surface`
 * of `FeedbackSurface`'s. The daemon says `source` and `surface` when the
 * caller doesn't (an MCP call is an agent's, the CLI a person's).
 */
export type FeedbackSendRequest = { kind: FeedbackKind, 
/**
 * At most 200 characters (`MAX_TITLE`).
 */
title: string, 
/**
 * At most 8 KB (`MAX_BODY`).
 */
body: string, contact_ok: boolean, source?: FeedbackSource, surface?: FeedbackSurface, 
/**
 * The agent writing it, when it says.
 */
agent?: FeedbackAgentInfo, 
/**
 * The web client's page when it was written (#1217), without its
 * query or fragment: the daemon cuts it to 200 bytes (`MAX_SHORT`)
 * and passes it on as `FeedbackContext`'s `route`.
 */
route?: string, };

/**
 * What `feedback.send` answers: control's `FeedbackAck`, or, where
 * control couldn't be reached, that it's queued to go later (#1216).
 */
export type FeedbackSent = { 
/**
 * `fbk_…`. Empty while it's queued.
 */
id: string, 
/**
 * What people are shown for it: `F-…`. Empty while it's queued.
 */
shown: string, 
/**
 * Not sent yet: control couldn't be reached, and the daemon sends it
 * when it can.
 */
queued?: boolean, };

export type FeedbackSource = "agent" | "person" | "other";

/**
 * The proof of work for an anonymous send (the module's doc says how).
 */
export type FeedbackStamp = { 
/**
 * The leading zero bits it was solved for.
 */
difficulty: number, nonce: number, };

/**
 * What someone sends.
 */
export type FeedbackSubmit = { kind: FeedbackKind, 
/**
 * At most [`MAX_TITLE`] characters, not empty. Untrusted.
 */
title: string, 
/**
 * At most [`MAX_BODY`] bytes; may be empty. Untrusted.
 */
body: string, 
/**
 * Whether the sender may be contacted about it: a signed-in account
 * by its email, a joined machine by its owner's.
 */
contact_ok: boolean, 
/**
 * Who wrote it.
 */
source: FeedbackSource, 
/**
 * Where it was sent from.
 */
surface: FeedbackSurface, 
/**
 * The agent that wrote it, when an agent did and says.
 */
agent: FeedbackAgent | null, context: FeedbackContext, who: FeedbackWho, };

export type FeedbackSurface = "mcp" | "cli" | "web" | "desktop" | "other";

/**
 * An anonymous send's: an install id and its stamp. Empty on a signed
 * send, whose signature or session says who it's from.
 */
export type FeedbackWho = { 
/**
 * Random, 16 lowercase hex digits, the install's own: telemetry's when
 * it has one.
 */
install: string | null, stamp: FeedbackStamp | null, };

/**
 * A file block's methods.
 */
export type FileCall = { "method": "goto", line?: number, } | { "method": "open", path: string, line?: number, } | { "method": "refresh", };

/**
 * A file block's config: the file, and its marked line.
 */
export type FileConfig = { path: string, line: number | null, };

/**
 * A file block's state.
 */
export type FileState = { 
/**
 * As given; `real` once read (symlinks resolved, `~` expanded).
 */
path: string, real: string | null, name: string, 
/**
 * The marked line (from 1), if any.
 */
line: number | null, 
/**
 * Bumped when someone moves the mark (`goto`, `open`), so clients
 * scroll to it; following edits doesn't.
 */
jump: number, size: number, mtime_ms: number, text: string, 
/**
 * Bumped when the text changes.
 */
rev: number, 
/**
 * More than [`crate::fs::READ_MAX`]: only the start is shown.
 */
truncated: boolean, binary: boolean, loading: boolean, error: string | null, 
/**
 * Following the file now (someone draws it).
 */
watching: boolean, updated_ms: number, };

/**
 * `GET /api/flags`: one row per flag (the `flags.list` operation).
 */
export type FlagInfo = { name: string, 
/**
 * What Developer settings calls it. Absent from a daemon before #665.
 */
title?: string, about: string, 
/**
 * Whether it is on here now.
 */
on: boolean, default: boolean, 
/**
 * Whether this build has what the flag turns on. A build without Labs
 * can set a flag, and nothing follows; Settings says so. Absent from
 * daemons that don't report it, which have it.
 */
built?: boolean, 
/**
 * Where `on` comes from (#347). Absent from a daemon before it, whose
 * flags are all this machine's or their defaults.
 */
source?: FlagSource, 
/**
 * This machine's word on it; absent: it follows control.
 */
local?: boolean, 
/**
 * Control's word for the machine's account, if it has one.
 */
account?: boolean, 
/**
 * Control's word for the machine's team, if it has one.
 */
team?: boolean, 
/**
 * Only this machine sets it; control's word is ignored
 * ([`Flag::local_only`]). Absent: control may set it.
 */
local_only?: boolean, };

/**
 * `PUT /api/flags/{name}`: the body (the `flag.set` operation). `null`
 * takes this machine's word back, so the flag follows control (#347);
 * only a daemon that reports [`FlagInfo::source`] takes it.
 */
export type FlagSetRequest = { on: boolean | null, };

/**
 * Where a flag's state comes from (#347), first match wins: this
 * machine's `flags.json`, control for the machine's account, control for
 * its team, else the flag's default.
 */
export type FlagSource = "default" | "team" | "account" | "machine";

export type FollowChange = { range: [number, number, number, number], text: string, };

export type FollowCursor = { file: string, line: number, col: number, sel?: [number, number, number, number] | null, 
/**
 * The first and last lines in view.
 */
view?: [number, number] | null, 
/**
 * nvim's mode.
 */
mode?: string, };

export type FollowDiagnostic = { range: [number, number, number, number], 
/**
 * `error`, `warning`, `information`, `hint`.
 */
severity: string, message: string, };

export type FollowDiagnostics = { file: string, items: Array<FollowDiagnostic>, };

export type FollowEdit = { file: string, version: number, changes: Array<FollowChange>, };

export type FollowMsg = FollowCursor | { open: FollowOpen, } | { edit: FollowEdit, } | { diagnostics: FollowDiagnostics, } | { gone: true, };

export type FollowOpen = { file: string, version: number, text: string | null, lang?: string, too_big?: boolean, };

export type ForgeContent = { item: string, 
/**
 * `github` (read now, or a few minutes ago) or `mirror`.
 */
from: string, body: ForgeText | null, 
/**
 * Comments, reviews' text and review comments, oldest first. A review
 * comment's thread is the ones whose `reply_to` is its `id`.
 */
comments: Array<ForgeText>, };

export type ForgeDraft = { 
/**
 * The platform's id: `dft_` and 32 hex characters.
 */
id: string, project: string, 
/**
 * `OWNER/NAME`.
 */
repo: string, repo_id: number, number: number | null, 
/**
 * The mirrored item it's on, and its title, when the mirror has it.
 */
item: string | null, item_title: string | null, 
/**
 * `comment`, `review` or `issue`.
 */
kind: string, event: string | null, title: string | null, body: string, 
/**
 * `waiting`, `sending` (a send holds it, M168), `sent`, `discarded`
 * or `failed`.
 */
state: string, 
/**
 * The person it's for: an account id.
 */
author: string, 
/**
 * The agent that wrote it, and the machine it was on (an id, and its
 * name when the machine is still there).
 */
agent: string | null, machine: string | null, machine_name: string | null, created_at: number, updated_at: number, sent_at: number | null, sent_url: string | null, error: string | null, 
/**
 * The native issue it's for (M205): the issue itself (Open on
 * GitHub, `kind` `issue`), or one of its comments (`kind` `comment`).
 */
native_issue?: string, };

export type ForgeDrafts = { drafts: Array<ForgeDraft>, };

/**
 * M40: how the block hears of changes.
 */
export type ForgeLive = "webhook" | "polling";

/**
 * A `tea` login to pick from.
 */
export type ForgeLogin = { name: string, url: string, user: string, };

/**
 * M172: a GitHub block on a repo linked to a project in Arugula control
 * is a pin onto the platform's PR or issue ("The daemon's forge reader
 * stays for unlinked repos; linked repos' blocks are pins", aru-087): it
 * shows what the platform's mirror says, and this machine doesn't read
 * GitHub for it.
 */
export type ForgePin = { kind: ItemKind, 
/**
 * The platform's id for it: `fi_` and 32 hex characters.
 */
global_id: string, 
/**
 * Why the platform couldn't be read just now, while what it said last
 * is shown.
 */
stale?: string, };

/**
 * A forge block's state: the PR or issue, what it wants of you, the agent's
 * drafts, and how it's kept current.
 */
export type ForgeState = { provider: Provider, 
/**
 * M37: `pr` or `issue`.
 */
kind: ItemKind, repo: string, number: number, api: string | null, login: string | null, host: string | null, dir: string | null, loading: boolean, error: string | null, 
/**
 * It can only read, and why (GitLab with no glab login: anonymous).
 */
read_only: string | null, 
/**
 * Logins to pick from, when none (or several) matched.
 */
logins: Array<ForgeLogin>, 
/**
 * "You", on the forge.
 */
me: string | null, pr: Pr | null, 
/**
 * M37: the issue, for `kind: issue`.
 */
issue: Issue | null, 
/**
 * M37: the agent on it.
 */
link: AgentLink | null, 
/**
 * M37: a new issue, before (and after) it went out.
 */
new: NewIssue | null, wants: Array<ForgeWant>, 
/**
 * Whether *Rerun checks* is possible here, and where the failed run
 * is when it isn't (Forgejo).
 */
rerun: Rerun | null, drafts: Array<Draft>, 
/**
 * Line comments held for the next review (#1800), oldest first.
 */
pending?: Array<Pending>, 
/**
 * Files marked viewed (Arugula #1789), each at its blob.
 */
viewed?: Array<Viewed>, updated_ms: number, polls: number, 
/**
 * M40: pokes heard (webhooks through control or straight here).
 */
pokes: number, reads: number, 
/**
 * A client draws it.
 */
watching: boolean, 
/**
 * The last write's result (sent directly), for the client.
 */
said: string | null, 
/**
 * The forge's rate limit and any backing off (M38: GitHub).
 */
rate: RateLimit | null, 
/**
 * M40: webhook (pokes say when to read) or polling, and why.
 */
live: ForgeLive, 
/**
 * Where the pokes come from, when there's a way for them to
 * (`github-app`, `hook`).
 */
live_via: string | null, live_why: string | null, 
/**
 * When it last heard from the webhook path.
 */
live_heard_ms: number | null, 
/**
 * A webhook this daemon made is on the repository.
 */
hook: boolean, 
/**
 * M172: it's the platform's item, read through Arugula control.
 */
pin: ForgePin | null, 
/**
 * The ways this repository lets a pull request be merged, as the
 * `merge` method names them (UI audit #196: GitHub's `allow_*`), so
 * Merge offers only those. None until it has been asked; empty when
 * it isn't known (the forge doesn't say, or says only to someone who
 * can push), and Merge then offers what the forge enforces (#427).
 */
merge_styles?: Array<string>, 
/**
 * The agent that opened the PR is holding its merge (#495).
 */
hold?: Hold, 
/**
 * Opened to review it (Arugula #1789): its Files lead.
 */
review?: boolean, 
/**
 * Why GitHub will or won't merge an open PR, and whether your approval
 * counts (Arugula #1789). None until it's read, and on other forges.
 */
gate?: MergeGate, 
/**
 * Whether its base branch has a merge queue, so Merge joins it
 * (Arugula #1789); None until the forge has said.
 */
merge_queue?: boolean, };

/**
 * A body, a comment, a review's text or a review comment.
 */
export type ForgeText = { 
/**
 * `body`, `comment`, `review` or `review_comment`.
 */
kind: string, 
/**
 * GitHub's id: the PR's or issue's for a body.
 */
id: number, 
/**
 * A GitHub login.
 */
author: string | null, 
/**
 * Markdown, as GitHub has it.
 */
body: string, 
/**
 * A review comment's file and line.
 */
path: string | null, line: number | null, 
/**
 * The review comment it answers.
 */
reply_to: number | null, 
/**
 * GitHub's times, in milliseconds.
 */
created_at: number, updated_at: number, };

/**
 * What it wants of you, as the client draws it.
 */
export type ForgeWant = { kind: ForgeWantKind, why: string, };

/**
 * What a PR or issue wants of you, as the client draws it: its kind.
 */
export type ForgeWantKind = "review" | "failed" | "changes" | "mention" | "done" | "assigned";

/**
 * A gate that waits for someone (M34): an op stopped before a step until
 * a person approves it. The `gate` reason, its bundle on the swarm's rail,
 * the card and the phone's sheet are all made from this, whichever reader
 * found it (`source`).
 */
export type Gate = { 
/**
 * The member (of a workspace) whose op waits.
 */
member: string, op: string, gate: string, env?: string, 
/**
 * When it started waiting, and when it stops (RFC 3339).
 */
since?: string, expires?: string, 
/**
 * Approvals so far, of how many it needs.
 */
approvals: number, needed: number, 
/**
 * The source's own command for approving it, to show.
 */
command?: string, source: GateSource, 
/**
 * A chant gate: the decisions it enforces, its plan and the member's
 * last release (#617).
 */
why?: GateWhy, };

/**
 * A release, from `status`.
 */
export type GateRelease = { component: string, 
/**
 * When (RFC 3339), who and from which commit.
 */
at: string, actor: string | null, git_sha: string | null, };

/**
 * Where a gate was read, which is how it's approved.
 */
export type GateSource = { "kind": "chant", 
/**
 * The workspace's root, and the member's directory, on that host.
 */
root: string, dir: string, 
/**
 * The machine (sprite) it's on; none for this host.
 */
machine?: string, } | { "kind": "hud", 
/**
 * The box's origin, and the app's name in studio.
 */
box_url: string, app: string, } | { "kind": "forge", 
/**
 * The forge's API base (`https://git.example/api/v1`) and its web
 * address for the PR.
 */
api: string, url: string, number: number, } | { "kind": "point", root: string, machine?: string, 
/**
 * The answer record's id, which `points answer` names.
 */
id: string, 
/**
 * The point's name.
 */
point: string, 
/**
 * What it asks: the point's title (or an ad-hoc question's own
 * text) and what it's about.
 */
question: string, 
/**
 * The answers it takes; empty when the points read didn't say.
 */
choices: Array<PointChoice>, 
/**
 * The answer a model proposed (or leaned to, below its
 * threshold), as one of `choices`' values.
 */
proposed?: string, };

/**
 * What someone about to approve a gate wants to know (#617): the
 * decisions it enforces, the plan it binds and the member's last
 * release.
 */
export type GateWhy = { 
/**
 * The decisions covering the gate's member, most relevant first. None
 * until chant has been asked.
 */
decisions: Array<DecisionRef> | null, 
/**
 * Why they couldn't be read.
 */
note: string | null, 
/**
 * The plan the gate was reached for (`status`'s `planDigest`).
 */
plan_digest: string | null, 
/**
 * The member's latest release in the env watched.
 */
last_release: GateRelease | null, };

/**
 * A machine a [`BoardGrant`] names: its id, and its name now (its id while
 * it can't be told).
 */
export type GrantMachine = { id: string, name: string, };

/**
 * An ssh invite to a pane (M65). `token`, `command` and the pinning lines
 * are only in the answer that made it; the daemon keeps a hash.
 */
export type GuestInvite = { id: number, pane: number, rw: boolean, reusable: boolean, label: string, created_ms: number, expires_ms: number, 
/**
 * A single-use invite someone has logged in with.
 */
used: boolean, 
/**
 * Guests connected with it now.
 */
sessions: number, token?: string, 
/**
 * What the guest pastes: `ssh` with the host key pinned.
 */
command?: string, 
/**
 * The pinned key as a known-hosts line, for an OpenSSH older than 8.5
 * (no `KnownHostsCommand`).
 */
known_hosts?: string, 
/**
 * The host key's SHA256 fingerprint.
 */
fingerprint?: string, host?: string, port?: number, 
/**
 * Through control's ssh jump host (the daemon is behind NAT).
 */
relay: boolean, 
/**
 * The jump host, as `host[:port]` (with `command` only).
 */
jump?: string, };

/**
 * `POST /api/guests` (M65): an invite to one terminal pane for someone
 * with only OpenSSH.
 */
export type GuestInviteRequest = { pane: number, 
/**
 * They may type (one driver per pane still applies).
 */
rw?: boolean | null, 
/**
 * Good for any number of logins until it ends; else the first spends it.
 */
reusable?: boolean | null, 
/**
 * Seconds until it expires [default: an hour; at most a day, or two
 * hours with `rw`].
 */
ttl_secs?: number | null, 
/**
 * What to call them, on their input [default: `guest`].
 */
label?: string | null, 
/**
 * The address to put in the command [default: the daemon's
 * `--guest-ssh-host`, else its hostname].
 */
host?: string | null, 
/**
 * Through control's ssh jump host (`true`), or straight to this
 * machine (`false`) [default: through control when the daemon is
 * joined to one that has a jump host and no address is named].
 */
relay?: boolean | null, };

/**
 * Who did something to a guided session.
 */
export type GuidedBy = { 
/**
 * `account` (a person on the page), `agent` (a machine's agent, as
 * its owner), `character` (a talker on the call) or `arugula` (control
 * itself: it ended as its call ended, Arugula #2243). As a speaker
 * ([`GuidedEntry::speaker`]), also `guest` (a guest's join on the
 * call).
 */
kind: string, 
/**
 * The account, the character (`chr_…`) or the guest's join. Empty for
 * a speaker whose account isn't known.
 */
id: string, 
/**
 * As people read it.
 */
name: string, };

/**
 * What a guided session's card shows and files (`sessions::ChatProposal::guided`).
 */
export type GuidedCard = { 
/**
 * The guided session, `gds_…`.
 */
session: string, 
/**
 * The room whose call it was on.
 */
room: string, title: string, started_at: number, ended_at: number, summary: GuidedSummary, 
/**
 * The proposed rows, in the order they were said.
 */
rows: Array<GuidedRow>, 
/**
 * Snags and notes past [`ROWS_MAX`], left out of `rows`.
 */
more?: number, 
/**
 * The board its rows go on: the guided session's findings board.
 * None: the person picks one of `boards`.
 */
board?: GuidedPlace, 
/**
 * The boards of the project its person may add rows to, to file on
 * another: open ones, newest first. Control's, set when it's drawn.
 */
boards: Array<GuidedPlace>, 
/**
 * The findings issue its summary is posted on.
 */
issue?: GuidedPlace, 
/**
 * Its times are in the recording (one was marked), not the session.
 */
recording?: boolean, 
/**
 * Once it was answered: the board its rows went on.
 */
filed_on?: GuidedPlace, 
/**
 * The recording's clips as they come from its machine (Arugula
 * #2244), each by the log entry it's around ([`GuidedClip::seq`]),
 * oldest entry first: a row's are its marks' ([`GuidedCard::clips_of`]).
 */
clips?: Array<GuidedClip>, 
/**
 * Why the recording's machine made no clips, as it said
 * ([`crate::guided::GuidedClipsNote`]).
 */
clips_note?: string, };

/**
 * A guided session's card, as its session names it.
 */
export type GuidedCardRef = { 
/**
 * The card, `prp_…`.
 */
ask: string, 
/**
 * Whose it is: the account that answers it.
 */
person: string, 
/**
 * The staff room it's in, and its message there.
 */
room: string, seq: number, 
/**
 * How many rows it proposes.
 */
rows: number, 
/**
 * `open`, `approved` (rows filed), `denied`, `dismissed` (nothing filed
 * or posted, Arugula #2355) or `failed`.
 */
state: string, };

/**
 * A clip of the recording around a snag or a note (Arugula #2244), made
 * on the machine that holds the recording.
 */
export type GuidedClip = { 
/**
 * The machine holding it, by id.
 */
machine: string, 
/**
 * Its span in the recording, in ms from its start.
 */
from_ms: number, to_ms: number, 
/**
 * Where the clip is, once made: its chat file's link on control
 * (`/api/chat/rooms/…/files/…`, for the card's readers).
 */
video?: string, 
/**
 * A still frame at the entry's time, as `video`.
 */
still?: string, 
/**
 * The log entry it's around, by its `seq`.
 */
seq?: number, 
/**
 * The entry's time in the recording, in ms: where the still is.
 */
at_ms?: number, };

/**
 * One line of a guided session's log.
 */
export type GuidedEntry = { 
/**
 * Its place in the log, from 1.
 */
seq: number, 
/**
 * When it was said or done, in ms since the epoch.
 */
at: number, 
/**
 * The step it's about.
 */
step?: string, kind: EntryKind, 
/**
 * A note's, a snag's, a question's or an answer's words; empty for a
 * move.
 */
text: string, 
/**
 * Who made the move: on a call, the talker.
 */
by: GuidedBy, 
/**
 * Who said it on the call, when the move was someone's words there
 * (Arugula #2258): the transcript's speaker, as the move gave it.
 */
speaker?: GuidedBy, };

/**
 * Approve's answer to a guided session's card: which rows, as edited, and
 * where.
 */
export type GuidedFile = { 
/**
 * The board, `brd_…`. Default: the card's.
 */
board?: string, 
/**
 * The rows to file, in order; a row left out isn't filed. None: every
 * row, as proposed.
 */
rows?: Array<GuidedRowEdit>, };

/**
 * What filing a row did.
 */
export type GuidedFiled = { 
/**
 * The native issue it became, `iss_…`, and its number.
 */
issue?: string, number?: number, 
/**
 * Why it wasn't filed, or wasn't put on the board.
 */
error?: string, };

/**
 * Where what a guided session finds goes: the summary and its rows.
 */
export type GuidedFindings = { 
/**
 * The issue its summary is posted on, `iss_…`.
 */
issue?: string, 
/**
 * The board its rows are filed on, `brd_…`.
 */
board?: string, };

/**
 * One log entry a row is from, and where it is in the recording.
 */
export type GuidedMark = { 
/**
 * The entry's `seq`.
 */
seq: number, step?: string, 
/**
 * When, in ms since the epoch.
 */
at: number, 
/**
 * How far in, in ms: into the recording when `in_recording`, else
 * into the guided session.
 */
offset_ms: number, in_recording?: boolean, 
/**
 * Who said it (Arugula #2258): the entry's speaker on the call when
 * it has one, else who made the move ([`GuidedEntry::said_by`]).
 */
by?: GuidedBy, };

/**
 * `POST` [`chat_room_guided_moves`]: one move.
 */
export type GuidedMove = { 
/**
 * The move's own name, at most [`KEY_MAX`] characters: made again
 * with the same key, control answers what it did the first time
 * (`again`) and changes nothing, so a move whose answer was lost can
 * be made again safely. A talker names one by the line it heard.
 */
key?: string, 
/**
 * When it was said, in ms since the epoch: a talker's heard line's
 * start, so a note keeps its time on the call, not its arrival's.
 * Kept between [`GuidedSession::started_at`] and now. Default: now.
 */
at?: number, 
/**
 * Who said it, when the move is someone's words on a call (Arugula
 * #2258): a talker's heard line's speaker, by their join's `kind` and
 * `id` and the name they're shown by. Kept on each entry the move
 * logs ([`GuidedEntry::speaker`]); the move is still `by` its maker.
 * Control keeps an `account`'s id only when that account joined the
 * room's call, and names it; a name is cut to [`SPEAKER_NAME_MAX`].
 */
speaker?: GuidedBy, } & ({ "op": "go", step: string, } | { "op": "next", from?: string, } | { "op": "back", from?: string, } | { "op": "mark", step?: string, state: StepState, text?: string, next?: boolean, } | { "op": "log", step?: string, kind: EntryKind, text: string, } | { "op": "recording", recording: GuidedRecording, } | { "op": "end", });

/**
 * What a [`GuidedMove`] did.
 */
export type GuidedMoved = { 
/**
 * The guided session as it is now, its `log` empty: the move's own
 * are `entries`, and a page that wants more reads after its last.
 */
session: GuidedSession, 
/**
 * The entries the move logged: none for one that changed nothing (a
 * `next` from a step that's no longer current).
 */
entries: Array<GuidedEntry>, 
/**
 * The move's key was used already: nothing changed, and `entries` are
 * what it logged the first time.
 */
again?: boolean, };

/**
 * A board or an issue a card names.
 */
export type GuidedPlace = { 
/**
 * `brd_…` or `iss_…`.
 */
id: string, title: string, 
/**
 * An issue's number.
 */
number?: number, };

/**
 * What [`chat_room_guided_one`] reads.
 */
export type GuidedQuery = { 
/**
 * Only the log entries after this `seq`. Default: all of them.
 */
after?: number, };

/**
 * What [`chat_room_guided_record`] takes: the machine recording the
 * screen, by id: one of the person's own.
 */
export type GuidedRecordStart = { machine: string, };

/**
 * A machine that can record a guided session's screen.
 */
export type GuidedRecorder = { id: string, name: string, };

/**
 * What [`chat_room_guided_record`] answers a `GET`.
 */
export type GuidedRecorders = { machines: Array<GuidedRecorder>, };

/**
 * A screen recording made alongside a guided session.
 */
export type GuidedRecording = { 
/**
 * The machine holding it, by id.
 */
machine: string, 
/**
 * When it started, in ms since the epoch: an entry is `at - this`
 * into the video.
 */
at: number, 
/**
 * Where it is on that machine, when it's known.
 */
path?: string, };

/**
 * One proposed row: a snag or a note (or several, merged).
 */
export type GuidedRow = { 
/**
 * `r1`, `r2`…: its place on the card.
 */
id: string, 
/**
 * `snagged` or `note`: its first mark's.
 */
kind: EntryKind, 
/**
 * The issue's title: the step and the tester's first words.
 */
title: string, 
/**
 * What the tester said, as they said it. Empty for a snag marked with
 * no words.
 */
words: string, 
/**
 * When it's done: the step's "you should see", unless edited.
 */
done_when: string, 
/**
 * The log entries it's from, oldest first.
 */
marks: Array<GuidedMark>, 
/**
 * A clip of the recording around its first mark, with a still: the
 * first of [`GuidedCard::clips_of`] it, as control last set it. Read
 * the card's `clips` for all of a merged row's.
 */
clip?: GuidedClip, 
/**
 * Once filed: the issue it became, or why it wasn't.
 */
filed?: GuidedFiled, };

/**
 * One row to file, by its id, with what the person changed.
 */
export type GuidedRowEdit = { id: string, title?: string, words?: string, done_when?: string, 
/**
 * Other rows folded into this one (their marks join its own; their
 * words are the person's to add): they aren't filed on their own.
 */
merged?: Array<string>, };

/**
 * Who runs a guided session: whose talker carries its script on the call,
 * and whose Needs you gets what it found.
 */
export type GuidedRunner = { kind: RunnerKind, 
/**
 * A chief of staff's owner, an account. Default: whoever starts it.
 */
account?: string, 
/**
 * A lead's board, `brd_…`.
 */
board?: string, 
/**
 * As people read it ("Jake's chief of staff", "Guided sessions'
 * lead"): control's, set when it starts.
 */
name: string, };

/**
 * Where a guided session's steps came from: a project Doc's section.
 */
export type GuidedScript = { 
/**
 * The Doc, `pdc_…`.
 */
doc: string, 
/**
 * Its project, `prj_…`.
 */
project: string, 
/**
 * The section's id (`s2`).
 */
section: string, 
/**
 * The section's heading, as it was when the guided session started.
 */
heading: string, };

/**
 * A guided session as it is now.
 */
export type GuidedSession = { 
/**
 * `gds_…`.
 */
id: string, 
/**
 * The room whose call it's on.
 */
room: string, 
/**
 * The room's project, when it has one.
 */
project?: string, 
/**
 * What it's called: [`GuidedStart::title`], else its section's
 * heading.
 */
title: string, 
/**
 * Where its steps came from. None when they were given outright.
 */
script?: GuidedScript, 
/**
 * The steps, in order.
 */
steps: Array<GuidedStep>, 
/**
 * The current step's id. None once every step is past the last.
 */
current?: string, 
/**
 * The clock: when it started, in ms since the epoch (control's).
 */
started_at: number, 
/**
 * When it ended. None while it runs.
 */
ended_at?: number, runner: GuidedRunner, findings: GuidedFindings, 
/**
 * The screen recording made with it, once someone marks its start.
 */
recording?: GuidedRecording, 
/**
 * The earlier guided session this one is the next run of
 * ([`GuidedStart::continues`]).
 */
continues?: string, 
/**
 * Who started it.
 */
started_by: GuidedBy, 
/**
 * Once it ended (Arugula #2243): the card its runner answers, with
 * its summary and proposed rows. None while it runs, and for a
 * moment after it ends while control makes the card.
 */
card?: GuidedCardRef, 
/**
 * One more for each change: a page with this `rev` has it all.
 */
rev: number, 
/**
 * Its log, oldest first: all of it, or what came after
 * [`GuidedQuery::after`].
 */
log: Array<GuidedEntry>, };

/**
 * `POST` [`chat_room_guided`]: start a guided session on the room's call.
 * Its steps come from `doc`'s `section`, or are `steps`; one or the other.
 */
export type GuidedStart = { 
/**
 * The Doc, `pdc_…`.
 */
doc?: string, 
/**
 * The Doc's project. Default: the room's.
 */
project?: string, 
/**
 * The section: its id (`s2`) or its heading, any case.
 */
section?: string, 
/**
 * Or the steps themselves (their `state` and `at` are ignored).
 */
steps?: Array<GuidedStep>, 
/**
 * What to call it. Default: the section's heading.
 */
title?: string, 
/**
 * Who runs it. Default: the starter's chief of staff.
 */
runner: GuidedRunner, findings: GuidedFindings, 
/**
 * The next run of an earlier guided session that ended (`gds_…`, one
 * whose room the starter reads), instead of `doc` or `steps`: its
 * script and steps are copied with their states, as context, and it
 * starts at the first step still open or skipped. Its title, runner
 * and findings are the earlier one's unless given.
 */
continues?: string, };

/**
 * One step of a guided session's script.
 */
export type GuidedStep = { 
/**
 * Its id, unique in the script: the script's own (`a1`), else its
 * place (`1`, `2`…).
 */
id: string, 
/**
 * What to do, or the question to ask. Markdown.
 */
title: string, 
/**
 * What you should see. Markdown; empty when the script doesn't say.
 */
see: string, 
/**
 * What counts as a snag. Markdown; empty when the script doesn't say.
 */
snag_if: string, 
/**
 * How long it should take, in seconds: the script's Budget, Time or
 * Min column (or a list item's `Budget:` line). None when it doesn't
 * say. A step over its budget is a snag even if nothing went wrong.
 */
budget?: number, 
/**
 * The heading it's under in the script ("Step (a): own conversation
 * in a pane"), when it's under one.
 */
group?: string, state: StepState, 
/**
 * When its state last changed, in ms since the epoch. None while it's
 * never been marked.
 */
at?: number, };

/**
 * One step's state and time, for a summary.
 */
export type GuidedStepTime = { id: string, title: string, state: StepState, 
/**
 * How long it was the current step, in ms: 0 when it never was.
 */
spent_ms: number, 
/**
 * Its budget, in ms.
 */
budget_ms?: number, };

/**
 * How a guided session went.
 */
export type GuidedSummary = { passed: number, snagged: number, skipped: number, 
/**
 * Steps never marked: still open, to run next time.
 */
not_run: number, 
/**
 * From its start to its end, in ms.
 */
took_ms: number, 
/**
 * Its steps' budgets added up, in ms, when any step has one.
 */
budget_ms?: number, 
/**
 * Each step, in order.
 */
steps: Array<GuidedStepTime>, };

/**
 * A tool a hand offers (S33).
 */
export type HandTool = { name: string, description: string, 
/**
 * Its arguments, as a JSON Schema object.
 */
schema: unknown, };

/**
 * An agent's hold on a PR block (#495): the merge waits for the agent to
 * say it's ready. It's a nudge on this machine's block, not a lock and not
 * on the forge: the person can still merge.
 */
export type Hold = { 
/**
 * The holding agent block's title, for "Held by …".
 */
by: string, 
/**
 * The holder's pane, to focus it. The hold ends when it closes.
 */
pane: number, reason: string, 
/**
 * When it lapses on its own.
 */
until_ms: number, };

/**
 * The optional parts of a machine, as `GET /api/host` reports them.
 */
export type HostFeatures = { 
/**
 * Some Labs flag is on here (see [`crate::flags`]). Absent from older
 * daemons, and pages treat that as off. Daemons from before each
 * feature had a flag (#665) say only this, so a page reads it for
 * every flag where `flags` is missing.
 */
labs: boolean, 
/**
 * The owner has asked for Developer settings here
 * ([`crate::flags::unlocked`]), so the page offers them.
 */
dev?: boolean, 
/**
 * Browser blocks on ports and editor blocks, on the daemon's own block
 * sites (`--block-listen`): what the daemon's own page can show.
 */
blocks: boolean, 
/**
 * The same blocks through Arugula control's block origins (M50): the
 * daemon is joined to a control with a block domain. Control's page
 * offers blocks when either is on; the daemon's own page only with
 * `blocks`. Older daemons leave it out.
 */
block_channels?: boolean, 
/**
 * A block's frame may open its channel with a block grant the hub
 * signs (#1001), not only one a device signed: a page with no device
 * key can show blocks. Older daemons leave it out, and a page then
 * signs with its device key if it has one.
 */
block_grants?: boolean, 
/**
 * VM tabs and panes and *Sandboxes…*: a sandbox provider (loam).
 */
vms: boolean, 
/**
 * A studio is linked (`arugula studio login`).
 */
studio: boolean, 
/**
 * Guest SSH access is on here (a sharing setting, native #205), in a
 * build that has it: the owner may invite a guest over ssh. Absent
 * from a daemon before it, where the `guest-ssh` flag in `flags`
 * says.
 */
guest_ssh?: boolean, 
/**
 * Whether people who reach this machine through control may type here
 * ([`crate::sharing::remote_input`]), which the machine menu shows.
 * Set only on the machine. Absent from a daemon before it.
 */
remote_input?: boolean, 
/**
 * `start_agent` starts a chief of staff here (`recipe: chief-of-staff`,
 * Arugula #1338), through `POST /api/mcp/call`: the Overview's Start
 * offers this machine (Arugula #1341). Absent from a daemon before it.
 */
chief_of_staff?: boolean, 
/**
 * The names of the Labs flags that are on, whatever else each needs
 * (a login, a provider). `None` from a daemon before #665: see `labs`.
 */
flags?: Array<string>, };

/**
 * `GET /api/host`: who this daemon is. Someone other than the owner gets
 * the name, version, protocol and features; the rest is left out.
 */
export type HostInfo = { name: string, version: string, 
/**
 * The app↔daemon protocol it speaks ([`crate::PROTOCOL`], #390).
 * Absent from daemons older than the number, which speak
 * [`crate::PROTOCOL_BASELINE`].
 */
protocol?: number, 
/**
 * Where `tailscale serve` puts the app, when tailscaled told us this
 * node's name (#109): `https://NAME.TAILNET.ts.net`.
 */
tailnet_url?: string, 
/**
 * The owner has come in over the tailnet since the daemon started:
 * serve works (#110).
 */
tailnet_seen?: boolean, 
/**
 * The control this daemon joined, if any (#110).
 */
control?: string, 
/**
 * The team it joined as, if one (#110).
 */
team?: string, 
/**
 * What this machine is set up for (#171, #180): the menus offer only
 * these, or say how to turn them on. Absent from older daemons.
 */
features?: HostFeatures, };

export type Inbox = { 
/**
 * Today's list, unchanged, for apps released before `items` (One
 * Inbox, Arugula #1428): removed once the oldest supported app reads
 * `items`.
 */
entries: Array<InboxEntry>, 
/**
 * The one count (Arugula #1430): the open items whose `counts` is
 * true. Every client shows this number and adds nothing to it. Seen
 * doesn't lower it: an item counts until it clears. 0 from a server
 * before it.
 */
count: number, 
/**
 * The one list: what needs the reader or names them, ranked by group
 * ([`INBOX_GROUPS`]: Decide, then Names you, then Chat), oldest first
 * within a group. One item per thing: a mention in a thread is its
 * `mention` item, never also the thread's `thread_news`.
 */
items: Array<InboxItem>, 
/**
 * How many asks agents are handling among themselves (Arugula #1393):
 * the reader's agents' asks that the agent that started them answers
 * first, for ten minutes. Shown as a line, never counted.
 */
handled: number, 
/**
 * `count`, by project (Arugula #1433): the rail's project marks. Each
 * counted item under its subject's project; one with no project (a
 * DM) is in `count` alone, and a project with none isn't listed.
 * Empty from a server before it.
 */
by_project: { [key in string]: number }, };

/**
 * How to answer an item in place. `via` is `attention_act`,
 * `session_action`, `card` (an `approval`), `todo`, `board_answer`,
 * `deploy` or `chat_reply`; `options` only where the server holds them (a
 * board ask's, an approval's and a to-do's). An approval or a to-do is
 * answered with `POST /api/inbox/{id}` and [`InboxMark`]'s `choice` (and
 * a to-do's `note`), as its staff card is.
 */
export type InboxAnswer = { via: string, options: Array<string>, };

export type InboxEntry = { 
/**
 * The item: `fi_` and 32 hex characters, a native issue's `iss_` id
 * (M202), or a run's `run_` id (M215).
 */
item: string, 
/**
 * One of [`INBOX_REASONS`].
 */
reason: string, 
/**
 * `OWNER/NAME`; a native issue's or a run's project's name.
 */
repo: string, 
/**
 * 0 for a run.
 */
number: number, 
/**
 * `pr`, `issue` or `run`.
 */
kind: string, 
/**
 * `open`, `closed` or `merged`; a run's state.
 */
state: string, title: string, 
/**
 * A GitHub login; a native issue's author's name.
 */
author: string | null, 
/**
 * The item on GitHub; a native issue's or a run's path on the
 * platform page (`/issues/<id>`, `/runs/<id>`).
 */
url: string, 
/**
 * A native issue's or a run's project (M202, M215); a mirrored
 * item's, the project its repo is linked in (Arugula #1433).
 */
project: string | null, 
/**
 * A `thread_mention`'s room: the thread on the item (M202).
 */
room: string | null, 
/**
 * When it came into the inbox, and when the item last changed.
 */
created_at: number, updated_at: number, seen_at: number | null, done_at: number | null, };

/**
 * Who an item is from: a person, or an agent and its machine.
 */
export type InboxFrom = { account?: string, 
/**
 * A person's or a GitHub login's name, as the list shows it.
 */
name?: string, 
/**
 * An agent session's id.
 */
agent?: string, machine?: string, };

/**
 * One item of the one Inbox (Arugula #1430): a thing that needs the
 * reader or names them, until its source no longer does.
 */
export type InboxItem = { 
/**
 * Stable and unique for the reader, and a push's tag: `prp_…` (an
 * agent's card: an approval or a to-do), `ask_…` (a board ask), `dep_…`
 * (a deploy), `ses_…:<since>` (a hosted session's open ask, Arugula
 * #1393), `room:<id>` (a DM, a thread or a chat mention), or an entry's
 * item and reason (`fi_…:review_requested`, `iss_…:mentioned`,
 * `run_…:run_failed`). `POST /api/inbox/{id}` marks it, and answers an
 * approval or a to-do.
 */
id: string, 
/**
 * One of [`INBOX_KINDS`].
 */
kind: string, 
/**
 * One of [`INBOX_GROUPS`].
 */
group: string, 
/**
 * Whether it's in `count`: false for `turn_finished`, for an alert
 * (`checks_failed`, `run_failed`: not asks, Arugula #1393), and for an
 * item `for` someone else.
 */
counts: boolean, 
/**
 * The account it waits on (Arugula #1393): the reader, or a teammate
 * whose ask the reader sees folded ("2 asks for Jake ›"), never
 * counted for them. `None`: the reader's, as before it. An item
 * counts only when `counts` is true and `for` is the reader or absent.
 */
for?: string, 
/**
 * An agent's ask that another agent was to answer, and didn't within
 * ten minutes: it reached its person, and says so (Arugula #1393).
 */
escalated?: boolean, 
/**
 * One line: the PR's title, the question, "Approve deploy v0.70.105".
 */
title: string, 
/**
 * The message, for a DM, a thread or a chat mention. Never an agent's
 * question, which stays on its machine.
 */
snippet?: string, 
/**
 * The card's decision lines, as plain text (Arugula #1467): what its
 * staff card says, by the same words, so a client shows the expanded
 * row without reading the card. An `approval`'s are its terms (a Run
 * this board's lead, its issue agents' machines, the cap, the lapse
 * and what each machine said of its clone; a close's blocks; a start's
 * repo and prompt), then `Why: …`. A `todo`'s are `Why: …`, then its
 * how when it has one: its steps as written, in one line with its
 * newlines, for the mono well. Never a secret, never a to-do's note.
 */
lines?: Array<string>, 
/**
 * Who asks or wrote. An agent's card is from its agent (`agent`, the
 * session's id or a machine's agent's name, and `machine`); a chief of
 * staff's `name` is `Chief of staff · <the project's name>`.
 */
from: InboxFrom, 
/**
 * What it's about, and where Open goes.
 */
subject: InboxSubject, 
/**
 * How to answer it in place, when it can be.
 */
answer?: InboxAnswer, 
/**
 * When it started waiting on the reader (ms): it ranks the list.
 */
since: number, seen_at?: number, done_at?: number, 
/**
 * A guided session's card (an `approval`, Arugula #2243): its summary
 * and proposed rows, so Needs you draws and files them in place. Its
 * answer is `POST /api/inbox/{id}` with [`InboxMark::guided`].
 */
guided?: GuidedCard, };

/**
 * Mark an item's entries: `true` sets seen or done (now, if it wasn't),
 * `false` clears it, and one not given stays as it is.
 */
export type InboxMark = { 
/**
 * Only this reason's entry; all of the item's when `None`.
 */
reason: string | null, seen: boolean | null, done: boolean | null, 
/**
 * Answers an `approval` or a `todo` (Arugula #1467) with one of its
 * `answer.options`, as its staff card's buttons do, and by the same
 * path: only its person, once. `seen` and `done` are then ignored.
 */
choice?: string, 
/**
 * A to-do's answer's note: kept on the to-do for its person, never in
 * an item, a push or a live event. One that looks like a secret is
 * refused. Only with `choice`, and only a to-do's.
 */
note?: string, 
/**
 * A guided session's card's Approve (Arugula #2243): the rows to
 * file, as edited, and the board, as `sessions::ChatAskAnswer::guided`.
 */
guided?: GuidedFile, };

export type InboxMarked = { item: string, 
/**
 * How many entries it changed.
 */
marked: number, };

/**
 * What an item is about. `type` is `pane`, `session`, `proposal`,
 * `board_row`, `deploy`, `pr`, `issue`, `run`, `room`, `doc` or `tab`; `url` is
 * where Open goes (a path on the platform's page, or the item on GitHub).
 */
export type InboxSubject = { type: string, id: string, url: string, project?: string, 
/**
 * The asker's machine: an agent's card's is the machine its agent
 * asked from, never what it would act on (a close's blocks are in
 * `lines`).
 */
machine?: string, 
/**
 * The asker's block on `machine`, as `%N`.
 */
pane?: string, 
/**
 * The chat room it's in: a proposal's card, a thread, a DM.
 */
room?: string, 
/**
 * The message in `room`: a proposal's card, the first unread.
 */
seq?: number, 
/**
 * A board ask's board.
 */
board?: string, 
/**
 * The native issue it's about (`iss_…`, Arugula #1469): an agent's
 * card's, a hosted session's work item. A board and its card draw it
 * on that issue's row.
 */
issue?: string, 
/**
 * The place an agent put it in front of the reader (`board:brd_…`,
 * `overview:prj_…`; Arugula #1496), and its tab there: Open goes to
 * that tab. A `for_you` item's, and a pane's ask an agent showed there.
 */
place?: string, tab?: string, 
/**
 * A PR's state, for its GitHub mark (Arugula #1629): `open`, `draft`,
 * `queued`, `merged` or `closed`. Only a `pr` subject's, from a
 * platform that sends it.
 */
pr_state?: string, 
/**
 * A PR's checks on its head, for its mark: `running`, `passed` or
 * `failed`; none when it has none.
 */
checks?: string, };

export type Intent = { "op": "new_session", name: string | null, from_pane: number | null, project?: ProjectRef, } | { "op": "rename_session", session: number, name: string, } | { "op": "set_session_project", session: number, project: ProjectRef | null, } | { "op": "set_session_work", session: number, work: WorkRef | null, project_name?: string, } | { "op": "close_session", session: number, } | { "op": "new_tab", session: number, from_pane: number | null, cwd?: string, } | { "op": "rename_tab", tab: number, name: string | null, } | { "op": "close_tab", tab: number, } | { "op": "move_tab", tab: number, session: number, index: number, } | { "op": "split", pane: number, edge: Edge, local?: boolean, cwd?: string, } | { "op": "close_pane", pane: number, } | { "op": "move_pane", pane: number, target: number, edge: Edge, } | { "op": "break_pane", pane: number, session: number, index: number | null, } | { "op": "dock_tab", tab: number, target: number, edge: Edge, } | { "op": "resize_split", split: number, weights: Array<number>, } | { "op": "arrange", tab: number, preset: Preset, main?: number, } | { "op": "focus", tab: number, pane: number | null, } | { "op": "pop_out", pane: number, out: boolean, } | { "op": "set_option", scope: OptionScope, name: string, value: string | null, };

/**
 * How an invite's push went: `sent` once a subscription took it,
 * `pending` while control can't reach them yet, else `unreachable`.
 */
export type InviteDelivery = "sent" | "pending" | "unreachable";

/**
 * What an invite granted: the role they hold now, and whether this invite
 * gave it (`false`: they held it already).
 */
export type InviteGrant = { session: number, principal: string, name: string, role: Role, granted: boolean, };

/**
 * `POST /api/invite`: share a session with someone and tell them, and only
 * them (#233; the owner's).
 */
export type InviteRequest = { session: number, 
/**
 * `tailnet:<login>`, `account:<id>`, or a name: someone shared with,
 * or in a checked roster.
 */
who: string, role?: Role | null, note?: string | null, 
/**
 * Where it opens (default: the session's first pane).
 */
pane?: number | null, 
/**
 * With history (default: from now on), for a new grant.
 */
history?: boolean | null, 
/**
 * An editor may also type on this machine's pane for so long (M14).
 */
drive_minutes?: number | null, 
/**
 * For an `account:` no grant or pin vouches for: their root device,
 * whose fingerprint the owner checked with them.
 */
root?: string | null, 
/**
 * Their window follows the inviter's: to watch (#1473). Opening the
 * invite starts following whichever of the owner's windows is there.
 */
follow?: boolean | null, };

/**
 * What an invite answers.
 */
export type Invited = { invite: string, grant: InviteGrant, pane: number, delivery: InviteDelivery, 
/**
 * Why it isn't `sent`.
 */
reason: string | null, 
/**
 * Whether they may drive (`drive_minutes`), when that was asked.
 */
drive: boolean | null, };

/**
 * An issue, read whole (M37): the item (no branches), its newest events,
 * and the pull requests that refer to it.
 */
export type Issue = { item: Item, events: Array<Event>, linked: Array<Linked>, };

/**
 * [`ISSUE_AGENT`]'s answer: the issue's thread and the message that asked,
 * and the session it started, if it did (else the thread says why, or
 * asks which box or repo).
 */
export type IssueAgent = { room: string, seq: number, session: string | null, };

/**
 * A comment on an issue: a message in its thread.
 */
export type IssueComment = { 
/**
 * Its number in the thread.
 */
seq: number, 
/**
 * The account that wrote it, or "": a deleted account's, or one
 * nobody here wrote (then `via` says who did).
 */
author: string, agent: ChatAgent | null, at: number, text: string, 
/**
 * Lines it quoted from a pane.
 */
quote: string | null, edited: number | null, 
/**
 * As its message's [`via`](crate::chat::ChatMessage::via): with no
 * author, Arugula's own post (`system`, a session's card or ask),
 * GitHub's (`github:<login>`), CI's (`ci:<source>`) or what an agent
 * session said (`said:<ses>`) (Arugula #626).
 */
via?: string, };

/**
 * An event on an issue's timeline.
 */
export type IssueEvent = { 
/**
 * Orders an issue's events.
 */
id: number, 
/**
 * `opened`, `edited`, `closed`, `reopened`, `labelled`, `unlabelled`,
 * `assigned`, `unassigned` or `exported`.
 */
kind: string, 
/**
 * The account that did it (an agent's owner's), or "" once it's
 * deleted.
 */
actor: string, agent: ChatAgent | null, at: number, 
/**
 * `edited`: `title` (the old one) and/or `body: true`; `closed`:
 * `reason`; `labelled`/`unlabelled`: `label`;
 * `assigned`/`unassigned`: `assignee`; `exported`: `repo`, `number`.
 */
detail: Record<string, unknown>, };

export type IssueEvents = { issue: string, 
/**
 * Oldest first.
 */
events: Array<IssueEvent>, };

/**
 * Every issue in a project, by number, with its timeline and comments.
 */
export type IssueExport = { project: string, project_name: string, exported_at: number, issues: Array<ExportedIssue>, 
/**
 * Everyone it names (authors, actors, assignees, commenters).
 */
people: Array<ExportedPerson>, 
/**
 * The comments were left out: they're in chat, which is off for the
 * reader (Arugula #746). Absent when they're there.
 */
comments_in_chat?: boolean, };

/**
 * `GET /api/projects/{project}/issues/export?format=`: `json` (when not
 * given) or `md`.
 */
export type IssueExportQuery = { format: string | null, };

/**
 * Where an issue was exported to on GitHub (M205).
 */
export type IssueGithub = { 
/**
 * `owner/name`.
 */
repo: string, number: number, };

/**
 * Where a project's "new issue" goes.
 */
export type IssueHome = { project: string, 
/**
 * The project's name (an older control sends none).
 */
name: string, 
/**
 * `native` (the platform's own issues) or `github` (its linked repo).
 */
home: string, 
/**
 * Someone chose it; otherwise it's the default: `github` while the
 * project has a linked repo, `native` when it has none.
 */
chosen: boolean, 
/**
 * The project's linked repos (`owner/name`).
 */
repos: Array<string>, 
/**
 * How many native issues it has.
 */
native_issues: number, 
/**
 * It has issues in both places: native ones and a linked repo. The
 * page says so.
 */
both: boolean, 
/**
 * Every label on its native issues, open or closed, sorted: what the
 * label menus offer (UI audit #163).
 */
labels: Array<string>, 
/**
 * A team's project, not its owner's personal one: where a team's Docs
 * live (Arugula #862). An older control sends none, which a machine
 * reads as not a team's.
 */
team: boolean, 
/**
 * Whose project it is: a team's or a person's own. It replaces `team`
 * as the test of a team's project; an older control sends none, and a
 * machine reads `team` then. `team` stays for a release, for older
 * machines.
 */
owner?: ProjectOwner, 
/**
 * Which step chose the project, for [`AGENT_ISSUE_HOME`]. An older
 * control sends none; the machine then says its own.
 */
rule?: IssueHomeRule, };

/**
 * `PUT /api/projects/{project}/issue-home`: `native`, `github` (only with
 * a linked repo), or `None` for the default again.
 */
export type IssueHomeChange = { home: string | null, };

/**
 * The steps that choose an agent's project, in order: the first that has
 * one answers.
 */
export type IssueHomeRule = "explicit" | "block" | "session" | "repo" | "default";

export type IssueList = { 
/**
 * The project's id (`personal` resolved).
 */
project: string, 
/**
 * Newest (highest number) first.
 */
issues: Array<NativeIssue>, 
/**
 * There are more past the last one (`before` its number).
 */
more: boolean, };

/**
 * A change to an issue's labels or assignees: the whole list, or some
 * added or taken off.
 */
export type IssueListEdit = { "set": Array<string> } | { "add": Array<string> } | { "remove": Array<string> };

/**
 * `PATCH /api/issues/{id}`: what's given changes.
 */
export type IssuePatch = { title: string | null, body: string | null, 
/**
 * `open` or `closed`.
 */
state: string | null, 
/**
 * Why it's closed (with `state: closed`): `completed` (when not
 * given), `not_planned` or `duplicate`.
 */
reason: string | null, 
/**
 * What the closer went with for the issue's open ask (with `state:
 * closed`): one of its options, or words of its own. Stored on the ask
 * as it clears, and the line telling its person says it instead of the
 * recommendation (Arugula #1871).
 */
picked?: string, labels: IssueListEdit | null, assignees: IssueListEdit | null, };

/**
 * What a patch made of the issue, and the events it wrote (none when
 * nothing changed).
 */
export type IssuePatched = { issue: NativeIssue, events: Array<IssueEvent>, 
/**
 * What the patch did that the issue alone doesn't say (Arugula #2096):
 * the open asks its close cleared unanswered. None from a server
 * before it.
 */
said?: string, };

/**
 * `GET /api/projects/{project}/issues`'s query. Each that's given narrows
 * the list.
 */
export type IssueQuery = { 
/**
 * `open` (when not given), `closed` or `all`.
 */
state: string | null, 
/**
 * Labels, comma-separated: issues with every one.
 */
labels: string | null, assignee: string | null, author: string | null, 
/**
 * Search words, in the title or the body: each one (`dep*`: a word
 * starting with `dep`).
 */
q: string | null, 
/**
 * Issues numbered below this: the next page.
 */
before: number | null, 
/**
 * At most this many (default 50, at most 200).
 */
limit: number | null, };

export type Item = { kind: ItemKind, number: number, url: string, title: string, body: string, 
/**
 * The author's login.
 */
author: string, state: ItemState, draft: boolean, labels: Array<string>, assignees: Array<string>, base: Branch, head: Branch, 
/**
 * `refs/pull/N/head`: what `diff` and `checkout` fetch (never the
 * head's branch: AGit PRs have none).
 */
head_ref: string, merge_base: string | null, 
/**
 * `None` while the forge works it out.
 */
mergeable: boolean | null, 
/**
 * The forge says branch protection blocks a merge (GitHub only;
 * Forgejo can't tell, so false).
 */
blocked: boolean, 
/**
 * Review requests still pending (Forgejo's `requested_reviewers` also
 * keeps whoever already reviewed: see `forge::forgejo`).
 */
requested: Array<Reviewer>, comments: number, updated_at: number, merged_at: number | null, merged_by: string | null, 
/**
 * An open PR in its branch's merge queue (GitHub only; Arugula #878).
 */
queued?: boolean, };

export type ItemKind = "pr" | "issue";

export type ItemState = "open" | "closed" | "merged";

/**
 * Where a machine is in starting a call's worker for a character
 * (Arugula #2303).
 */
export type JoinStage = "warming" | "building" | "starting";

export type Layout = { panes: Array<[number, Rect]>, splits: Array<SplitRect>, };

/**
 * Who opened or changed something: a person, or (with `machine`) an agent
 * on that machine acting for them.
 */
export type LayoutBy = { account: string, 
/**
 * The agent's machine; `None` for the person.
 */
machine: string | null, };

/**
 * `POST` [`LAYOUT`] (or [`AGENT_LAYOUT`]): one change. An agent may only
 * show, and close or move a pane an agent opened that the person hasn't
 * touched; the rest is the person's (403).
 */
export type LayoutChange = { "op": "show", pane: LayoutNewPane, intent: LayoutIntent, tab: string | null, in_place_of: string | null, beside?: string, edge?: LayoutEdge, } | { "op": "place", pane: string, target: string, edge: LayoutEdge, } | { "op": "weights", tab: string, panes: Array<string>, weights: Array<number>, } | { "op": "rename_tab", tab: string, title: string, } | { "op": "move_tab", tab: string, index: number, } | { "op": "move", pane: string, tab: string | null, index: number | null, } | { "op": "resize", pane: string, size: number, } | { "op": "maximise", pane: string, } | { "op": "close", pane: string, } | { "op": "close_tab", tab: string, } | { "op": "seen", tab: string, } | { "op": "reopen", pane: string, } | { "op": "reset", } | { "op": "retarget", pane: string, target: string, } | { "op": "pin", board: string, on: boolean, };

/**
 * What a change answers.
 */
export type LayoutChanged = { layout: PlaceLayout, 
/**
 * The pane shown or reopened, and the tab it's in.
 */
pane: string | null, tab: string | null, 
/**
 * Panes the change closed to make room: the oldest untouched agent
 * pane past [`AGENT_PANES`].
 */
closed: Array<LayoutPane>, 
/**
 * The person's layout prefs (Arugula #1531), for the agent to follow:
 * [`LayoutPrefs::on`]. `None` from a server before it.
 */
prefs?: LayoutPrefs, };

/**
 * Who changed the home tab last, and when (ms).
 */
export type LayoutChangedBy = { by: LayoutBy, at: number, };

/**
 * One child of a split.
 */
export type LayoutChild = { 
/**
 * Its share of the split, in thousandths.
 */
weight: number, node: LayoutNode, };

/**
 * How a split lays out its children.
 */
export type LayoutDir = "row" | "column";

/**
 * Where a pane goes beside another.
 */
export type LayoutEdge = "left" | "right" | "top" | "bottom" | "center";

/**
 * Where a shown pane goes.
 */
export type LayoutIntent = "beside" | "for_you";

/**
 * A pane to show.
 */
export type LayoutNewPane = { kind: LayoutPaneKind, ref: string, title: string, machine: string | null, state: string | null, };

/**
 * A tab's tree, or a part of it.
 */
export type LayoutNode = { "type": "pane", pane: string, } | { "type": "split", dir: LayoutDir, children: Array<LayoutChild>, };

/**
 * One pane of a tab.
 */
export type LayoutPane = { 
/**
 * `pan_…`.
 */
id: string, kind: LayoutPaneKind, 
/**
 * What it shows, by its kind ([`PaneKind`]).
 */
ref: string, title: string, 
/**
 * The machine its source is on (a terminal, a preview, a prompt, a block).
 */
machine: string | null, 
/**
 * Its last state, one line, as it was last shown: what a page shows
 * while `machine` is offline.
 */
state: string | null, opened_by: LayoutBy, 
/**
 * When it was opened (ms).
 */
opened_at: number, 
/**
 * The person moved, resized or maximised it: it's theirs now, and no
 * agent moves or closes it.
 */
touched: boolean, 
/**
 * The default pane it stands in place of (its name), for a while.
 */
in_place_of: string | null, 
/**
 * Its share of the tab's width, in thousandths; `None` for an even
 * share.
 */
size: number | null, 
/**
 * Answered by a read, never kept: `machine` isn't connected, so this
 * is its last state.
 */
offline: boolean, };

/**
 * What a pane shows.
 */
export type LayoutPaneKind = "doc" | "pr" | "preview" | "run" | "terminal" | "card" | "prompt" | "room" | "board" | "issue" | "inbox" | "block" | "other";

/**
 * A person's layout prefs: each of [`PREFS`]' keys on or off; a key left
 * out is off.
 */
export type LayoutPrefs = { prefs: { [key in string]: boolean }, };

/**
 * One tab of a place.
 */
export type LayoutTab = { 
/**
 * [`HOME_TAB`], or `tab_…`.
 */
id: string, 
/**
 * Empty for the home tab, which is the place's.
 */
title: string, 
/**
 * Who opened it; the person for the home tab.
 */
opened_by: LayoutBy, opened_at: number, 
/**
 * It waits on the person ([`Intent::ForYou`]): the Inbox has a row
 * pointing at it until it closes or they look at it
 * ([`LayoutChange::Seen`]).
 */
for_you: boolean, 
/**
 * Its opened panes, in order. The home tab's defaults aren't here.
 */
panes: Array<LayoutPane>, 
/**
 * How its panes sit (Arugula #1589): leaves are `panes`' ids and, in
 * the home tab, default panes by name. A default the tree lacks sits
 * on its left; `None` (a record from before it) reads as one row.
 */
root?: LayoutNode, };

/**
 * Why a board's lead can't be reached (Arugula #1492).
 */
export type LeadReach = "offline" | "lost";

/**
 * A work lease, from `status`'s `leases` (#618): who holds a work item.
 */
export type Lease = { 
/**
 * The work item's id.
 */
item: string, holder: string, 
/**
 * `active`, or `expired` (it can be claimed again).
 */
state: string, expires_at: string | null, 
/**
 * The member whose ledger holds it; none for the workspace's own.
 */
member: string | null, 
/**
 * The fencing token, which a run under the lease names.
 */
token: string | null, 
/**
 * The Arugula agent pane holding it, when a run of one names its token
 * (or, running, its agent session is the holder).
 */
pane: number | null, };

/**
 * A PR's last unmerged exit from its merge queue (Arugula #766).
 */
export type LeftQueue = { 
/**
 * GitHub's `reason` as it came, in upper case: `CHECKS_TIMED_OUT`,
 * `CHECKS_FAILED`, `MERGE_CONFLICT`, `MANUAL`, `BRANCH_PROTECTIONS`,
 * `GIT_TREE_INVALID`, `INVALID_MERGE_COMMIT`, `UNKNOWN_REMOVAL_REASON`.
 * One GitHub adds later is kept as it is.
 */
reason: string, 
/**
 * When the platform heard it, in milliseconds.
 */
at: number, };

/**
 * A comment on one line of a pull request's diff (#1800): its file, the
 * line's number on that side, and the text. It goes out with a review.
 */
export type LineComment = { 
/**
 * The file, from the repository's top (`src/lib.rs`).
 */
path: string, 
/**
 * The line's number in that side's file.
 */
line: number, 
/**
 * `right` (the default): the head's line; `left`: a removed line.
 */
side: Side, body: string, };

/**
 * `POST /api/projects/{project}/repos`: link `OWNER/NAME`. A project
 * member who is an admin or maintainer of it on GitHub may. When the
 * GitHub App isn't installed where it lives, the answer is a 409 with
 * `reason: "install_app"` and `install_url`, GitHub's page to install it,
 * which brings them back to the project's settings.
 */
export type LinkRepo = { repo: string, };

/**
 * M37: a pull request that refers to an issue (from the issue's
 * timeline), or one found by its head branch.
 */
export type Linked = { number: number, title: string, state: ItemState, url: string, 
/**
 * Its head branch, when the forge said.
 */
head?: string, };

/**
 * A repo linked to a project, or unlinked and waiting for the purge.
 */
export type LinkedRepo = { 
/**
 * GitHub's id for it.
 */
repo_id: number, 
/**
 * `OWNER/NAME`.
 */
full_name: string, private: boolean, 
/**
 * Who linked it (an account id), when that account is still there.
 */
linked_by: string | null, linked_at: number, 
/**
 * When it was unlinked: nothing is read from GitHub for it since.
 */
unlinked_at: number | null, 
/**
 * When its rows go, unless it's linked again first.
 */
purge_after: number | null, 
/**
 * The project mirrors its PRs' and issues' bodies and comments (M166).
 */
mirror_content: boolean, };

export type LinkedRepos = { 
/**
 * The project's id (`personal` asked is answered with the real one).
 */
project: string, repos: Array<LinkedRepo>, };

/**
 * One TCP port something listens on, reachable from loopback.
 */
export type ListeningPort = { port: number, 
/**
 * The program listening (`node`), when it can be read.
 */
process?: string, 
/**
 * Started from the pane asked about (it or a process under it).
 */
pane?: boolean, };

/**
 * What runs in one of a project's environments now, and how that is known
 * (Arugula #1769): worked out on every read and never stored. Not the
 * latest successful deploy: the newest apply decides it, and one that
 * failed or is running leaves it unknown. No environment at all says
 * nothing, never "not live".
 */
export type LiveEnvironment = { 
/**
 * Its name: `production`.
 */
environment: string, source: LiveSource, 
/**
 * The deploy (`dep_…`) it read, for [`LiveSource::Deploy`].
 */
deploy?: string, 
/**
 * The full commit it runs; absent while it's unknown.
 */
commit?: string, 
/**
 * The commit's repo, `OWNER/NAME`.
 */
repo?: string, 
/**
 * The release's name, when it has one: `server-412`.
 */
release?: string, 
/**
 * The commits `commit` pins (the open repo at `open/`), when they're
 * known.
 */
pins?: Array<LivePin>, 
/**
 * When this was observed, in milliseconds: the server's start, or the
 * deploy's end.
 */
observed_at: number, 
/**
 * Why the commit isn't known, when it isn't: `its last deploy failed`,
 * `the server's build doesn't say`.
 */
unknown?: string, };

/**
 * A commit another commit pins: the open repo at a cloud commit's `open/`
 * gitlink.
 */
export type LivePin = { 
/**
 * The gitlink's path: `open`.
 */
path: string, 
/**
 * `OWNER/NAME`.
 */
repo: string, 
/**
 * The full commit id.
 */
commit: string, };

/**
 * How an environment's commit is known (Arugula #1769).
 */
export type LiveSource = "running_server" | "deploy" | "other";

/**
 * Who did what an event says.
 */
export type LogActor = { kind: LogActorKind, 
/**
 * The account's or agent session's id; for an external actor, its id
 * at the source.
 */
id: string, 
/**
 * Their login as people read it, when they have one. An external
 * one's is what the source said, untrusted.
 */
login: string | null, };

/**
 * What kind of actor.
 */
export type LogActorKind = "account" | "agent" | "external" | "other";

/**
 * One event in the log.
 */
export type LogEvent = { 
/**
 * `evt_…`.
 */
id: string, 
/**
 * Its place in the log, in commit order: a reader by `seq` misses
 * none.
 */
seq: number, 
/**
 * Its type, a name in the catalog (`issue.closed`), or one this side
 * doesn't know yet.
 */
type: string, 
/**
 * The version of its type's `data`, from 1.
 */
v: number, 
/**
 * Who it came from: [`SOURCE_ARUGULA`], [`SOURCE_GITHUB`],
 * [`SOURCE_PLANE`], or another adapter's name.
 */
source: string, scope: LogEventScope, 
/**
 * What it's about, as a ref Arugula already reads: `iss_…`,
 * `owner/repo#12`, `run_…`, `dep_…`, `ses_…`, a pane's id, or a room
 * and thread (`room_…#12`).
 */
subject: string, 
/**
 * Who did it, when anyone did.
 */
actor: LogActor | null, 
/**
 * When it happened, as its source says, in ms since the epoch.
 */
at_ms: number, 
/**
 * When the log took it, in ms since the epoch.
 */
recorded_ms: number, 
/**
 * The type's fields: metadata only, at most [`DATA_MAX_BYTES`]
 * ([`data_check`]). Null when it has none.
 */
data: Record<string, unknown> | null, 
/**
 * Its identity for deduplication: a second event with the same key is
 * dropped (a webhook's delivery id, `issue.closed:iss_…:3`).
 */
key: string, };

/**
 * Where an event belongs: who may see it is decided from here.
 */
export type LogEventScope = { 
/**
 * The team's id.
 */
team: string, 
/**
 * The project's id (`prj_…`), when it's in one.
 */
project: string | null, };

/**
 * A machine that blocks can run on instead of this host: a throwaway
 * sandbox from the provider (a loam microVM) owned by one pane or tab,
 * and deleted when that closes.
 */
export type Machine = { id: number, 
/**
 * Who runs it: `loam`.
 */
provider: string, 
/**
 * The provider's name for it.
 */
sprite: string, 
/**
 * What to call it ("drifting cedar", M7): a display name for the
 * machines we make. The sprite keeps its own name.
 */
name?: string | null, image: string | null, 
/**
 * What it belongs to; the machine goes when that closes.
 */
owner: Owner, state: MachineState, 
/**
 * Someone else's sandbox, borrowed for a shell (M4b): never created or
 * deleted by us; closing its owner only ends our sessions on it.
 */
borrowed?: boolean, 
/**
 * Made for a guest (M14): their principal id, for their quota.
 */
by?: string | null, };

export type MachineState = "starting" | "running" | "gone";

/**
 * Why a member is the way it is, and who works on it (#618): read when
 * its card is opened, kept until the fingerprint moves.
 */
export type MemberWhy = { 
/**
 * The decisions covering it, most relevant first (the gate card's
 * read). None while reading, or when it couldn't be read.
 */
decisions: Array<DecisionRef> | null, 
/**
 * Commits that changed it while no decision constrained it.
 */
undecided: number | null, 
/**
 * Why the decisions couldn't be read.
 */
note: string | null, 
/**
 * Its recent agent runs, newest first: those of the agent sessions the
 * declaration binds to it, and those that made commits in it.
 */
runs: Array<WorkspaceRun>, 
/**
 * Why the runs couldn't be read.
 */
runs_note: string | null, 
/**
 * How long chant's intent read took.
 */
ms: number | null, };

/**
 * What stands between an open PR and its merge, as GitHub's GraphQL says
 * (Arugula #1789): the review decision, the merge state, the approvals
 * the base branch's rules ask for (branch protection or rulesets), and
 * whether the reader's approval would count toward them.
 */
export type MergeGate = { 
/**
 * GitHub's `reviewDecision`. None when no review is required.
 */
decision?: ReviewDecision, 
/**
 * GitHub's `mergeStateStatus`, lowercase: `behind`, `blocked`,
 * `clean`, `dirty`, `draft`, `has_hooks`, `unknown` or `unstable`.
 */
state: string, 
/**
 * The approvals the rules ask for, the most any rule does; None when
 * the reader can't see the rules (or there are none).
 */
needed?: number, 
/**
 * The approvals it has that count: the latest from people who can
 * write to the repository.
 */
approvals: number, 
/**
 * The rules ask a code owner's approval.
 */
code_owners?: boolean, 
/**
 * The code owners still asked: logins, and teams as `org/slug`.
 */
owners?: Array<string>, 
/**
 * Whether the reader's approval would count.
 */
yours: YourApproval, };

/**
 * `POST` [`PROJECT_DOC_MOVE`]: move a Doc written on the platform to `to`.
 */
export type MoveProjectDoc = { 
/**
 * The team project (`prj_…`) it moves to.
 */
to: string, };

export type NativeIssue = { 
/**
 * `iss_` and 32 hex characters.
 */
id: string, project: string, 
/**
 * Its number in the project.
 */
number: number, title: string, body: string, 
/**
 * `open` or `closed`.
 */
state: string, 
/**
 * A closed one's: `completed`, `not_planned` or `duplicate`.
 */
close_reason: string | null, 
/**
 * The account that opened it (an agent's owner's), or "" once it's
 * deleted, or for one an agent session opened.
 */
author: string, 
/**
 * The agent that opened it for its owner; or the agent session that
 * opened it as itself (aru-115), its `machine` the session's id
 * (`ses_…`) and its name `Agent session <id>`.
 */
agent: ChatAgent | null, labels: Array<string>, 
/**
 * Accounts.
 */
assignees: Array<string>, github: IssueGithub | null, created_at: number, updated_at: number, closed_at: number | null, 
/**
 * Who closed a closed one (an agent's owner's account), as its latest
 * `closed` event says: a list's row names them (UI audit #163).
 */
closed_by?: string, 
/**
 * The agent that closed it for its owner.
 */
closed_by_agent?: ChatAgent, };

export type NewBoard = { title: string, 
/**
 * What the board is for; left out: none.
 */
goal?: string, 
/**
 * With an agent's write: the session that makes it leads the new board
 * (#414). A person's write ignores it.
 */
lead_session?: string, 
/**
 * The pane of `lead_session` on its machine, the one it leads from.
 */
lead_pane?: number, 
/**
 * The id of `lead_session`'s Claude Code conversation (Arugula #1563):
 * its lead is told by it, whatever the session is called then.
 */
lead_conversation?: string, 
/**
 * Whether `lead_session` runs in an agent block (Arugula #2139): its
 * lead is then a room of its owner's `lead` character
 * ([`BoardView::lead_character`]). A terminal's session isn't.
 */
lead_block?: boolean, };

/**
 * A new issue, before and after it reached the forge.
 */
export type NewIssue = { title: string, body: string, 
/**
 * Who asked for it: a person, `mcp:<client>`, or `an agent`.
 */
by: string, 
/**
 * An agent's: a draft, until a person sends it.
 */
agent: boolean, at_ms: number, status: DraftStatus, settled_by?: string, url?: string, 
/**
 * The last try failed: why.
 */
error?: string, 
/**
 * The agent's pane, where *Ask for changes* sends a person's note.
 */
pane?: number, 
/**
 * The last note asking the agent for changes: it's revising until it
 * drafts again (`revised_ms`).
 */
asked?: ChangesAsked, };

export type NewNativeIssue = { title: string, body: string, labels: Array<string>, 
/**
 * Accounts, each a member of the project.
 */
assignees: Array<string>, };

/**
 * `POST` [`PROJECT_DOCS`]: make a Doc.
 */
export type NewProjectDoc = { title: string, sections: Array<NewProjectDocSection>, 
/**
 * `doc`, `tabs` or `prototype`; missing is `doc`.
 */
layout?: string, 
/**
 * A machine moving one of its Docs here (Arugula #863), over
 * [`AGENT_PROJECT_DOCS`]: kept as the Doc's [`Doc::moved_from`]. Its
 * `machine` must be the one signing; a person never sends it.
 */
moved_from?: ProjectDocMovedFrom, 
/**
 * The name of the agent session that made it (#1258), over
 * [`AGENT_PROJECT_DOCS`]: kept as its [`Doc::agent`]'s `session`, so a
 * comment on the Doc can mention that session. A person's is ignored.
 */
session?: string, 
/**
 * That session's Claude Code conversation (Arugula #1933), over
 * [`AGENT_PROJECT_DOCS`]: kept with the Doc, so a comment on it reaches
 * the pane holding that conversation whatever its session is called by
 * then, as a board's lead is reached (Arugula #1563). A person's is
 * ignored.
 */
conversation?: string, };

/**
 * A new Doc's section: a heading, and its Markdown now or an intent for
 * later.
 */
export type NewProjectDocSection = { heading: string, intent: string, markdown: string | null, };

export type Node = { "type": "pane", pane: number, } | { "type": "split", id: number, dir: Dir, children: Array<Child>, };

/**
 * Attention that belongs to no pane (#551): the machine wants its owner for
 * something no pane can show (a teammate's mention that no session took).
 * Kept in the mux beside the panes' attention; the owner's `State` and
 * `Delta`s carry it, and the web and the phone draw a card from it.
 */
export type Notice = { 
/**
 * One card per key: `mention:<room>`. Raised again, it updates.
 */
key: string, kind: NoticeKind, 
/**
 * When it was first raised.
 */
since_ms: number, 
/**
 * One line, for the latest: "<who> mentioned this machine in #room: <first line>".
 */
headline: string, 
/**
 * How many times it was raised since it last went ("2 mentions in #agents").
 */
count: number, 
/**
 * `mention`: the room to open (its id), and its name.
 */
room?: string, room_name?: string, 
/**
 * `grant_ask` (#578): what the owner's Grant is a request for.
 */
grant?: NoticeGrant, };

/**
 * What a `grant_ask` card grants (#578): `threads.read` to `machine`'s
 * agents over a scope, as `POST /api/grants` says it. The grant is the
 * owner's, made from their own control session; the machine never makes it.
 */
export type NoticeGrant = { 
/**
 * This machine's id in control, and its name.
 */
machine: string, machine_name: string, 
/**
 * `project` (with `scope_id`) or `account`.
 */
scope_kind: string, scope_id: string, 
/**
 * What the scope is called, for the card ("Acme", "your DMs"); empty
 * when the grant would be over just the room.
 */
scope_name: string, };

export type NoticeKind = "mention" | "grant_ask";

/**
 * How much of a room reaches the reader's pushes, and how its unread shows
 * (#113).
 */
export type NotifyLevel = "all" | "mentions" | "nothing";

/**
 * What "needs you" notifications someone other than the owner gets (M29):
 * agents in these sessions, or everything they may edit here ("this team's
 * agents" on a team daemon). The owner always is.
 */
export type NotifyPref = { all: boolean, sessions: Array<number>, };

/**
 * `GET /api/notify/prefs`: the account's notification settings.
 */
export type NotifyPrefs = { 
/**
 * Levels for rooms with none of their own (#113).
 */
channels: NotifyLevel, dms: NotifyLevel, 
/**
 * Replies in the threads the person follows (#106).
 */
threads: NotifyLevel, 
/**
 * Snoozed until (ms since the epoch), while that's ahead.
 */
snooze_until: number | null, 
/**
 * IANA name; the schedule is read in it.
 */
tz: string, quiet: Array<QuietHours>, 
/**
 * Do not disturb holds back every push, not only chat's.
 */
all_notices: boolean, 
/**
 * Do not disturb is on now: snoozed, or inside quiet hours.
 */
paused: boolean, };

/**
 * `POST /api/notify`: opt in or out of a session's agents, or all of them.
 */
export type NotifyRequest = { 
/**
 * One session; none: everything you may edit here.
 */
session?: number, on: boolean, };

/**
 * `POST /api/notify/prefs`: what's given changes, the rest stays.
 */
export type NotifySet = { channels?: NotifyLevel, dms?: NotifyLevel, threads?: NotifyLevel, 
/**
 * Snooze until this time (ms); 0 ends a snooze.
 */
snooze_until?: number, tz?: string, quiet?: Array<QuietHours>, all_notices?: boolean, };

export type NvimBlockOpened = { pane: number, };

/**
 * `POST /api/panes/N/nvim-block` (#1734): "New editor block" with nvim,
 * beside pane N: a terminal typed as an editor, running nvim with
 * arugula.nvim and the page's colors, in a folder or at a file and line.
 */
export type NvimBlockRequest = { 
/**
 * The folder it opens in (none: the file's, else pane N's).
 */
dir?: string | null, 
/**
 * A file to open: whole, or relative to the folder.
 */
file?: string | null, 
/**
 * Its line, from 1.
 */
line?: number | null, 
/**
 * On this host even when pane N's tab is a machine's (a VM tab).
 */
local?: boolean | null, };

/**
 * `POST /api/panes/N/nvim/help` (#1735): the `:help` tag to open in the
 * pane's nvim, exactly as `:help` takes it (`gv`, `CTRL-O`, `]<Space>`).
 */
export type NvimHelpRequest = { tag: string, };

/**
 * One highlight group: colors as `#rrggbb`, or a link to another group.
 */
export type NvimHl = { fg?: string | null, bg?: string | null, sp?: string | null, link?: string | null, bold?: boolean | null, italic?: boolean | null, underline?: boolean | null, undercurl?: boolean | null, reverse?: boolean | null, };

/**
 * `POST /api/panes/N/nvim` (#1731): Open in editor, with the Editor
 * preference nvim. A file at its line in the nvim already running in pane
 * N, else in another pane of its tab, else in a new pane beside N running
 * `nvim +LINE FILE` in the file's directory, on N's machine. No file: the
 * nvim already there, else a new one in N's directory.
 */
export type NvimOpenRequest = { 
/**
 * The file: whole, or relative to the pane's directory.
 */
file?: string | null, 
/**
 * Its line, from 1.
 */
line?: number | null, };

/**
 * Where Open in editor put the file, for the page to show that pane.
 */
export type NvimOpened = { 
/**
 * The pane whose nvim has it.
 */
pane: number, how: NvimWhere, };

/**
 * `GET /api/nvim-plugin` (#1733): the copies of arugula.nvim this daemon
 * installed, and the version it carries now.
 */
export type NvimPluginCopies = { 
/**
 * The version stamp the daemon would install now.
 */
version: string, copies: Array<NvimPluginCopy>, };

/**
 * One copy of arugula.nvim that Arugula installed.
 */
export type NvimPluginCopy = { dir: string, 
/**
 * The version stamp its marker file says.
 */
version: string, };

/**
 * `POST /api/panes/N/nvim-plugin` (#1733): what installing arugula.nvim
 * into the nvim a pane runs did.
 */
export type NvimPluginInstalled = { 
/**
 * Where it is: `stdpath("data")/site/pack/arugula/start/arugula.nvim`
 * of that nvim, on the pane's machine.
 */
dir: string, 
/**
 * The copy's version stamp: the daemon's release and its files' hash.
 */
version: string, 
/**
 * The plugin loaded and joined as the pane within a few seconds. When
 * it didn't, the copy is still there and nvim loads it next start.
 */
joined: boolean, };

/**
 * `DELETE /api/nvim-plugin` (#1733): the copies Arugula installed that
 * it deleted. A copy without Arugula's marker file is never touched.
 */
export type NvimPluginRemoved = { removed: Array<string>, };

/**
 * `POST /api/nvim/theme` (#1734): the page's palette as nvim's colors,
 * for every nvim block on this machine, now and when one starts. The
 * latest wins, as with an editor block's VS Code colors.
 */
export type NvimTheme = { 
/**
 * `background` is `light`.
 */
light: boolean, 
/**
 * Highlight groups by name (`Normal`, `@string`), as `nvim_set_hl`
 * takes them.
 */
groups: { [key in string]: NvimHl }, 
/**
 * `g:terminal_color_0` to `_15`.
 */
terminal: Array<string>, };

export type NvimThemed = { 
/**
 * The nvim blocks it went to now (the rest get it when they start).
 */
blocks: number, };

/**
 * Which nvim [`NvimOpened`] went to.
 */
export type NvimWhere = "pane" | "tab" | "new";

/**
 * A board with a row an agent block is attached to.
 */
export type OnBoard = { project: string, board: string, title: string, row: string, };

/**
 * The issue a block was started on, and the boards with a row it is
 * attached to (#372).
 */
export type OnIssue = { 
/**
 * As its starter wrote it (`#N`, `owner/repo#N` or `IDENT-N`).
 */
issue: string, 
/**
 * The project it's in (`prj_…`), when known.
 */
project?: string, boards?: Array<OnBoard>, };

/**
 * `POST /api/conversations/open` (M33): a Claude Code conversation as an
 * agent block.
 */
export type OpenConversationRequest = { 
/**
 * Its id, or a unique prefix.
 */
id: string, 
/**
 * Then `continue` or `fork` it.
 */
then?: string | null, session?: string | null, split?: number | null, from_pane?: number | null, 
/**
 * With `then` `continue` (Arugula #1466): the first prompt it goes on
 * with. An older daemon ignores it and only continues.
 */
prompt?: string | null, };

/**
 * What opening a conversation answers: its block (`opened`: made now, not
 * there already), and why `then` didn't go through, if it didn't.
 */
export type OpenConversationResponse = { block: number, opened: boolean, conversation: string, error?: string, };

/**
 * `POST /api/blocks`: open a block of any type.
 */
export type OpenRequest = { type: BlockType, 
/**
 * What the type needs to make it (a URL, an agent command).
 */
config?: Record<string, unknown>, 
/**
 * Session name or id, as for `run`.
 */
session?: string | null, 
/**
 * Split this block instead of opening a tab.
 */
split?: number | null, from_pane?: number | null, 
/**
 * Run it on a new throwaway machine of its own.
 */
vm?: boolean | null, 
/**
 * The new machine's image.
 */
image?: string | null, 
/**
 * Run it on this machine [default: the tab's, when splitting in a VM
 * tab; else this host].
 */
host?: number | null, 
/**
 * On this host, even split in a VM tab.
 */
local?: boolean | null, 
/**
 * The project it works in (`prj_…`): an agent's own, else its
 * session's ([`crate::Session::work`]).
 */
project?: string | null, 
/**
 * The card it works on (`#N` in `project`, or `iss_…`): an agent's
 * own (`config.work`'s `issue`), else its session's.
 */
issue?: string | null, };

/**
 * What opening a block answers.
 */
export type OpenResponse = { block: number, };

/**
 * Where an option lives, as in tmux: the server, a session, a window (tab)
 * or a pane.
 */
export type OptionScope = { "kind": "global" } | { "kind": "session", "id": number } | { "kind": "tab", "id": number } | { "kind": "pane", "id": number };

/**
 * Opaque named strings that clients keep with the layout (tmux's `@user`
 * options: iTerm2's tab grouping and attach guard, `@affinities`). Saved
 * with the layout; an entry goes when what it belongs to does. Only the
 * tmux front end set them, and it was removed (DECISIONS.md "The TUI and
 * tmux -CC are removed"); they stay in the protocol and the saved layout so
 * a layout and an older client still load. The web's places mark a shell
 * they started with the pane option `@place` (Arugula #1863): closing its
 * pane there ends it.
 */
export type Options = { global?: { [key in string]: string }, sessions?: Array<[number, { [key in string]: string }]>, tabs?: Array<[number, { [key in string]: string }]>, panes?: Array<[number, { [key in string]: string }]>, };

export type Os = "linux" | "macos" | "windows" | "other";

/**
 * The head a person's Overview of a project last showed them.
 */
export type OverviewSeen = { 
/**
 * The log's number they had seen up to: 0 when they never looked.
 */
seq: number, 
/**
 * When it was kept, in ms since the epoch: 0 when they never looked.
 */
at_ms: number, };

/**
 * `PUT`: the head the Overview showed. A number past the log's head is
 * kept as the head, and one below what's kept leaves it as it was, so
 * two tabs never move it back.
 */
export type OverviewSeenPut = { seq: number, };

/**
 * A machine's owner: one pane (M3b), or a tab whose panes share it (M3c).
 * JSON `{"pane": 3}` or `{"tab": 2}`; a bare number (M3b's layout.json) is
 * a pane.
 */
export type Owner = { "pane": number } | { "tab": number };

/**
 * `GET /api/panes/N/conversation` (Arugula #1591): the Claude Code
 * conversation a terminal pane runs, read from its transcript file, as an
 * agent block's Markdown (`capture --text`'s). `session` is None when no
 * conversation was found, and `why` says why.
 */
export type PaneConversation = { session: string | null, 
/**
 * What it was read at: the same rev, the same Markdown.
 */
rev: string, 
/**
 * None when it's the rev asked for (or none was found).
 */
markdown?: string | null, 
/**
 * The same conversation as an agent block's entries (its state's
 * `entries`), with the Markdown: the agent panel draws them as the
 * block does (Arugula #1793).
 */
entries?: unknown[], why?: string | null, };

export type PaneInfo = { id: number, 
/**
 * Identifies this pane's output stream. Offsets are only meaningful
 * within one epoch; a client holding an offset from another epoch (an
 * earlier daemon) must attach with `None`.
 */
epoch: number, 
/**
 * The pane process's working directory, when known.
 */
cwd: string | null, 
/**
 * The foreground command, when it isn't the shell itself.
 */
command: string | null, 
/**
 * Whether a process is running (false while a restored pane waits for
 * Enter).
 */
running: boolean, policy: Policy, 
/**
 * Running now, per the shell integration.
 */
current: CommandInfo | null, 
/**
 * The last command that finished.
 */
last: CommandInfo | null, attention: Attention, 
/**
 * Why it wants you (M24), when it does.
 */
reason?: Reason | null, 
/**
 * Shell integration for shells started in this pane.
 */
integration: boolean, type: BlockType, 
/**
 * The machine it runs on; `None` is this host.
 */
host: number | null, 
/**
 * A question open in a terminal (Claude Code's AskUserQuestion, through
 * its hook), drawn as a card beside it (M6c).
 */
ask?: import("./ask").Ask | null, 
/**
 * Who answered its last question or approval, and how (M29), until
 * it asks again. For agent blocks too.
 */
answered?: import("./ask").Answered | null, 
/**
 * An edit Claude Code in this terminal proposes, waiting as a diff
 * (M28: arugulad as its IDE).
 */
diff?: DiffInfo | null, 
/**
 * Claude Code in this terminal is connected to arugulad as its IDE
 * (M28): lines can be mentioned to it from a followed editor.
 */
claude_ide?: boolean, 
/**
 * Claude Code in this terminal waits for a follow-up (its `arugula
 * inbox` hook, M29): one sent now goes straight in.
 */
inbox?: boolean, 
/**
 * Claude Code runs in this terminal and none of Arugula's hooks has
 * spoken from it: its questions and permission prompts stay on its
 * screen, not on cards or the phone (`arugula hooks install`, or
 * Getting started's "Use Claude Code with Arugula").
 */
unhooked?: boolean, 
/**
 * The owner silenced teammates' agents' mentions for this session
 * (#579): `arugula mentions off %N`. It lasts as long as the pane.
 */
mentions_off?: boolean, 
/**
 * What Claude Code running in it says of its session from inside it
 * (#450, the arugula-live mod, through `arugula session-signal`): the
 * agent block's `context` shape, with `source: live`, its versions and
 * Claude Code's own cost. Only while Claude Code runs there.
 */
live?: import("./context").AgentContext | null, 
/**
 * The last link to a pull request or an issue it printed (`gh pr
 * create`'s), by its shape (`arugula_mux::osc::forge_link`): the web
 * client's hint that a click opens it as a block.
 */
link?: string | null, 
/**
 * The daemon brought it back when it started, and its process didn't
 * survive the restart (a reboot): its restart policy ran. For as long
 * as this daemon runs.
 */
restored?: boolean, 
/**
 * Who is driving it (M13): only their typing reaches it, unless it's
 * in pair mode. `None`: nobody yet (the next to type drives).
 */
driver?: Driver | null, 
/**
 * Its driver typed in it in the last few seconds (#118).
 */
typing?: boolean, 
/**
 * Pair mode: every editor types at once.
 */
pair?: boolean, 
/**
 * Never shown to anyone but the owner (M14).
 */
private?: boolean, 
/**
 * Guests trusted to drive this pane, though it runs on the owner's
 * machine (M14): principal id and until when (ms).
 */
trusted?: Array<[string, number]>, 
/**
 * What it's busy with (M23); `None` for blocks other than terminals
 * and agents.
 */
kind?: WorkKind | null, 
/**
 * What a restart resumes (#146): the agent conversation running in
 * it, as "Claude Code conversation <title>", when its policy says to.
 */
resumes?: string | null, 
/**
 * The git repo it works in, if any (M23). Named `project` on the
 * wire from before projects; the Arugula project is `session_project`.
 */
project?: Project | null, 
/**
 * The Arugula project its session is in ([`Session::project`]), if
 * it's in one.
 */
session_project?: ProjectRef | null, 
/**
 * Its repository's checked-out branch, or a short commit when HEAD is
 * detached (M109).
 */
branch?: string | null, 
/**
 * The commit its repository's HEAD is at, short: a commit or a
 * checkout in it moves it (the web client's hint for Changes).
 */
head?: string | null, 
/**
 * Output rate (M23).
 */
activity?: Activity | null, 
/**
 * The title its program set (OSC 0/2), if any.
 */
title?: string | null, 
/**
 * The name an agent block's session goes by apart from its title
 * (Arugula #1457): a chief of staff's, by its character or project's
 * id. A room's lead is named by it, so the page finds the lead's pane
 * by it, whatever the block is titled (Arugula #2444).
 */
agent_session?: string | null, 
/**
 * The file an editor block shows (M27), relative to its folder.
 */
file?: string | null, 
/**
 * What started it, when that wasn't you: an MCP client (M16).
 */
started_by?: StartedBy | null, 
/**
 * A person moved, resized, focused or docked it since an agent opened
 * it (`started_by`, #1589): it's theirs now, and Machines' Reset
 * leaves it.
 */
touched?: boolean, 
/**
 * An editor's own report (M28): an editor block's, or someone's
 * editor elsewhere (VS Code, Cursor, nvim) that joined the swarm.
 */
editor?: EditorInfo | null, 
/**
 * A terminal that's an editor block (#1734): the editor it was made to
 * run (`nvim`). It's an editor whatever its foreground is, and keeps
 * this across restarts.
 */
app?: string | null, 
/**
 * The issue an agent block was started on, and the boards it is on
 * (#372): the chip on its sidebar row and its swarm card. A block
 * without its own, and a terminal, has its session's card
 * ([`Session::work`]), read when asked.
 */
on_issue?: OnIssue | null, 
/**
 * The git worktree an agent block owns, absolute (start_agent with a
 * worktree, or an agent on an issue): where its work is.
 */
worktree?: string | null, };

export type PaneOp = { "op": "set_policy", policy: Policy, } | { "op": "purge" } | { "op": "set_integration", on: boolean, } | { "op": "attention", state: Attention, } | { "op": "take_control" } | { "op": "request_control" } | { "op": "give_control", to: string, } | { "op": "release_control" } | { "op": "set_pair", on: boolean, } | { "op": "request_trust" } | { "op": "grant_trust", to: string, minutes: number, } | { "op": "revoke_trust", to: string, } | { "op": "set_private", on: boolean, };

/**
 * A line comment held on the block until the next review sends it
 * (`line_comment`), with who wrote it.
 */
export type Pending = { id: string, by?: string, at_ms: number, 
/**
 * The PR's head when it was written: the review goes against it.
 */
head?: string, 
/**
 * The last review couldn't send it, and why: it's still held.
 */
error?: string, 
/**
 * The file, from the repository's top (`src/lib.rs`).
 */
path: string, 
/**
 * The line's number in that side's file.
 */
line: number, 
/**
 * `right` (the default): the head's line; `left`: a removed line.
 */
side: Side, body: string, };

/**
 * A pinned file against the tree read (chant's asset `state`).
 */
export type PinState = "pinned" | "drifted" | "missing" | "stale";

/**
 * A person's layout of a place.
 */
export type PlaceLayout = { place: string, 
/**
 * Counts changes: a page drops a [`crate::chat::ChatLive::Layout`] at
 * or below the rev it has.
 */
rev: number, 
/**
 * The home tab first.
 */
tabs: Array<LayoutTab>, 
/**
 * The home tab's default panes the person closed, by name, until
 * Reset.
 */
closed_defaults: Array<string>, 
/**
 * The home tab's default panes the person sized, by name, in
 * thousandths.
 */
default_sizes: { [key in string]: number }, 
/**
 * What was closed, newest first, at most [`CLOSED_MAX`]: the closed
 * list, which Reopen takes from.
 */
closed: Array<LayoutPane>, 
/**
 * While the home tab differs from the default: who changed it last.
 */
changed: LayoutChangedBy | null, 
/**
 * An Overview's boards the person pinned (`brd_…`, Arugula #1607),
 * oldest first, at most [`PINNED_MAX`]: its Boards pane keeps them in
 * view whatever they're doing. `None` from a server before it, and
 * for a place that isn't an Overview.
 */
pinned?: Array<string>, };

/**
 * The signed-in person, as the hub knows them.
 */
export type PlatformMe = { 
/**
 * Control's id for the account.
 */
account: string, 
/**
 * Its sign-in login (GitHub's), or "".
 */
login: string, 
/**
 * The name it chose, else its login, else "".
 */
name: string, };

export type PlatformProject = { 
/**
 * `prj_` and 32 hex characters.
 */
id: string, name: string, 
/**
 * The team it's the default project of; `None` for the person's own.
 */
team: ProjectTeam | null, 
/**
 * Whose it is: a team's or a person's own. An older control sends
 * none, and a reader goes by `team` then.
 */
owner?: ProjectOwner, 
/**
 * Its short name in links, unique among its owner's projects. An older
 * control sends none.
 */
slug?: string, 
/**
 * Its owner archived it. Its issues, Docs and boards stay.
 */
archived?: boolean, };

export type PlatformProjects = { me: PlatformMe, projects: Array<PlatformProject>, 
/**
 * Hosted workspaces are open to this person (M179's allowlist): only
 * then does the shell offer to delegate a project to control (M178).
 * A platform from before leaves it out.
 */
hosted: boolean, };

/**
 * One answer a decision point's question takes (#621), from `points
 * --open`: what `points answer --answer` is given, how to show it (`yes`
 * and `no` for a yes-or-no point) and what the points file says it means.
 */
export type PointChoice = { value: string, label: string, means: string | null, };

/**
 * What a pane does when the daemon restores it. Its scrollback always comes
 * back; this decides what runs in it.
 */
export type Policy = { "kind": "none" } | { "kind": "shell" } | { "kind": "rerun", confirm: boolean, } | { "kind": "hook", command: string, } | { "kind": "resume" };

/**
 * `GET /api/panes/N/ports` (#150): what listens on the machine a port
 * would open on, the pane's own first, then by number.
 */
export type Ports = { ports: Array<ListeningPort>, };

/**
 * A pull request, read whole.
 */
export type Pr = { item: Item, reviews: Array<Review>, checks: Array<Check>, rollup: CheckState | null, 
/**
 * The newest events, oldest first.
 */
events: Array<Event>, };

/**
 * One file a pull request changes, as the diff block draws it (#1800,
 * `files`): its hunks are `[kind, old line, new line, text]` per line.
 */
export type PrFile = { path: string, old?: string, 
/**
 * `modified`, `added`, `deleted` or `renamed`.
 */
status: string, add: number, del: number, 
/**
 * The forge sent no patch: binary, or too big.
 */
big?: boolean, hunks: Array<PrHunk>, 
/**
 * Its blob at the head (Arugula #1789): a push that changes the file
 * changes it, so Viewed lets go.
 */
sha?: string, };

/**
 * `files`: what the pull request changes, at its head.
 */
export type PrFiles = { files: Array<PrFile>, 
/**
 * The forge lists at most this many files: more weren't shown.
 */
truncated: boolean, };

export type PrHunk = { at: string, lines: Array<[string, number, number, string]>, };

/**
 * Someone looking at the daemon (M13): one per connected client.
 */
export type Presence = { client: number, 
/**
 * Principal id: one person's clients share it.
 */
who: string, name: string, pic?: string, 
/**
 * The tab it shows, and the pane it's focused on.
 */
tab?: number, pane?: number, };

/**
 * What a person chose for their own presence: `auto` (as their pages
 * say), `away` (shown away while a page is open) or `offline` (shown
 * offline always).
 */
export type PresenceMode = "auto" | "away" | "offline";

/**
 * How a person's presence shows to the teammates who see it: `active` (a
 * page of theirs is open and was used in the last 10 minutes), `away`
 * (open but idle, or set by hand) or `offline` (no page, or they chose to
 * appear so).
 */
export type PresenceState = "active" | "away" | "offline";

/**
 * A whole-tab arrangement for [`Intent::Arrange`].
 */
export type Preset = "columns" | "grid" | "main_stack";

/**
 * The git repo a pane's working directory is in (M23); not an Arugula
 * project, which is a [`ProjectRef`].
 */
export type Project = { 
/**
 * The repository's top directory.
 */
root: string, 
/**
 * Its name: the repository its origin names, else its folder's.
 */
name: string, };

export type ProjectBoard = { id: string, project: string, title: string, 
/**
 * The account that made it; empty once that account is deleted. When an
 * agent made it, the account it acted for.
 */
created_by: string, 
/**
 * The machine whose agent made it, if one did.
 */
created_by_agent?: ChatAgent, created_at: number, updated_at: number, 
/**
 * What the board is for, in a paragraph; empty means none.
 */
goal: string, 
/**
 * What was done, written when the board was closed; kept when it is
 * opened again. Empty before it was ever closed.
 */
done_note: string, 
/**
 * When it was closed; absent while it is open.
 */
closed_at?: number, 
/**
 * The account that closed it; empty once that account is deleted. When
 * an agent closed it, the account it acted for.
 */
closed_by: string, 
/**
 * The machine whose agent closed it, if one did.
 */
closed_by_agent?: ChatAgent, 
/**
 * How many of its issues are closed.
 */
progress: BoardProgress, 
/**
 * The tracker's epic it follows, when it was made from one (Plane's,
 * #483); absent for a board a person made.
 */
source?: BoardSource, 
/**
 * The session that leads the board (#414): a post on the board's thread
 * reaches it. Absent when no session does.
 */
lead?: BoardLead, };

/**
 * One member character of a project: its row as the owner's machine knows
 * it from `AGENT_CHARACTERS` (Arugula #1907), the same fields by the same
 * names, and whose it is. Never its home room: that's a DM of its owner's.
 */
export type ProjectCharacter = { 
/**
 * `chr_…`, to its owner alone (`mine`); empty to anyone else, as a
 * project's Access view keeps a character's id from a viewer. Key a
 * row by its `session`.
 */
id: string, 
/**
 * Its template's word (`cos`): its title is the template's.
 */
template: string, 
/**
 * The zone its session for this project serves: the project's owner,
 * `team:…` or `account:…`.
 */
zone: string, 
/**
 * The project asked about.
 */
project: string, 
/**
 * Its session's name for this zone, as stored: `Chief of staff ·
 * prj_…` for a chief of staff from before rows.
 */
session: string, 
/**
 * Its owner: `account:…` or `team:…`.
 */
owner: string, 
/**
 * Its owner's name as people read it: a person's, or a team's.
 */
owner_name: string, 
/**
 * Whether it's the reader's own.
 */
mine: boolean, 
/**
 * Its owner's pick of its voice ([`CHARACTER_VOICE`], Arugula #2008),
 * a voice id (`kokoro:af_heart`); none for its template's.
 */
voice?: string, };

/**
 * [`PROJECT_CHARACTERS`]' answer: the reader's own first, then by
 * template and owner.
 */
export type ProjectCharacters = { characters: Array<ProjectCharacter>, };

/**
 * `POST /api/projects` (Arugula #892): a new project. Only a team's owners
 * make one for the team; anyone makes their own. Who may read and write it
 * is its owner's: a team's roles, or only its person.
 */
export type ProjectCreate = { name: string, owner: ProjectOwnerRef, 
/**
 * Its short name in links; when not given, control makes one from the
 * name. Refused if the owner has a project with it already.
 */
slug?: string, };

/**
 * A Doc, without its sections: a list's row, and a view's head.
 */
export type ProjectDoc = { 
/**
 * `pdc_` and 32 hex characters.
 */
id: string, project: string, title: string, 
/**
 * The account that made it (an agent's owner's, for one a machine's
 * agent made), or "" once it's deleted, or for one an agent session made.
 */
author: string, 
/**
 * The agent session that made it as itself (aru-115): its `machine`
 * the session's id (`ses_…`), its name `Agent session <id>`; or the
 * machine whose agent made it for `author` (Arugula #862), its
 * `machine` and `machine_name` the machine's.
 */
agent: ChatAgent | null, 
/**
 * How many sections it has, and how many are written.
 */
sections: number, written: number, 
/**
 * Counts its changes.
 */
rev: number, created_at: number, updated_at: number, 
/**
 * How the Doc is laid out: `doc`, `tabs` or `prototype`. Sent only when
 * it isn't `doc`: absent, or a name the reader doesn't know, is `doc`,
 * and an older page ignores it and draws the column.
 */
layout?: string, 
/**
 * For a team Doc a machine moved here (Arugula #863): the machine and
 * its Doc's id there. Absent for any other Doc, and from an older
 * platform.
 */
moved_from?: ProjectDocMovedFrom, };

/**
 * One picture of a Doc, without its bytes: the shape a machine Doc's
 * state gives (`DocState.assets`).
 */
export type ProjectDocAsset = { name: string, 
/**
 * `image/png`, `image/jpeg`, `image/gif` or `image/webp`: what the
 * bytes say.
 */
mime: string, size: number, 
/**
 * Changes whenever the name is written with other bytes: clients cache
 * a picture by `name/rev`.
 */
rev: number, };

/**
 * `GET` [`PROJECT_DOCS`]: a project's Docs, the latest changed first.
 */
export type ProjectDocList = { project: string, docs: Array<ProjectDoc>, 
/**
 * Whether the reader may make one.
 */
writer: boolean, };

/**
 * Where a Doc a machine moved to a team was (Arugula #863).
 */
export type ProjectDocMovedFrom = { 
/**
 * The machine's id in control: the one that signs the call.
 */
machine: string, 
/**
 * The Doc's id in that machine's library (16 hex digits).
 */
doc: string, };

/**
 * A team Doc's public link (Arugula #871). The platform keeps its key with
 * the Doc, and gives it only to those who read the Doc; control holds the
 * ciphertext and never the key. The URL is `<viewer>/<id>#k=<key>`, the
 * viewer being `/control.json`'s `doc_viewer`.
 */
export type ProjectDocPublic = { 
/**
 * The link's id at control: 32 lower-case hex digits.
 */
id: string, 
/**
 * The link's key, base64url without padding: 32 bytes.
 */
key: string, 
/**
 * The version control serves; 0 while the first one isn't uploaded.
 */
ver: number, 
/**
 * When the served version was made (ms); 0 while there is none.
 */
updated_at: number, 
/**
 * The Doc changed since the served version was sealed.
 */
behind: boolean, 
/**
 * The address anyone can open, `<viewer>/<id>#k=<key>`; empty when this
 * control keeps no shared Docs, or from an older platform. The platform
 * page can't read `/control.json` (the platform's host answers none of
 * the hub's), so the platform says where the viewer is.
 */
url: string, };

/**
 * One section: pending (`body` null) until it's written.
 */
export type ProjectDocSection = { 
/**
 * The Doc's own: `s1`, `s2`, … in the order they were added.
 */
id: string, heading: string, 
/**
 * One line on what it will hold, shown while it's pending.
 */
intent: string, 
/**
 * Its Markdown (the machine Doc's: `chart` and `svg` fences draw).
 */
body: string | null, 
/**
 * Counts the writes to its body.
 */
rev: number, };

/**
 * `GET` [`PROJECT_DOCS_TRASH`]: a project's trashed Docs, the latest
 * deleted first.
 */
export type ProjectDocTrash = { project: string, docs: Array<ProjectDocTrashed>, 
/**
 * How many days a Doc waits ([`TRASH_DAYS`]).
 */
days: number, };

/**
 * One trashed Doc: its head, who deleted it and when.
 */
export type ProjectDocTrashed = { doc: ProjectDoc, 
/**
 * When it was deleted (ms).
 */
trashed_at: number, 
/**
 * The account that deleted it, or "" once that account is deleted.
 * The page names it from the team's members, as it does a Doc's
 * `author`.
 */
trashed_by: string, 
/**
 * Whether the reader may restore it.
 */
restorable: boolean, };

/**
 * `GET` [`PROJECT_DOC`]: a Doc with its sections, in order.
 */
export type ProjectDocView = { doc: ProjectDoc, sections: Array<ProjectDocSection>, 
/**
 * Its pictures, by name.
 */
assets: Array<ProjectDocAsset>, 
/**
 * Whether the reader may write it.
 */
writer: boolean, 
/**
 * Whether the reader may delete it: a person who writes in the
 * project. An older platform sends none; the page then takes `writer`.
 */
deleter: boolean, 
/**
 * The Doc's page on the platform's page, which the team opens. An older
 * platform sends none.
 */
link: string | null, 
/**
 * The Doc's public link, when it has one (Arugula #871). Left out for
 * an agent session, which is never given the key.
 */
public?: ProjectDocPublic, };

/**
 * `PUT` [`PROJECT_DOC`]: what changes. `title` renames it, `layout` lays it out. With `section`,
 * that section's body becomes `markdown` (and its heading `heading`, when
 * given); with no `section` but a `heading`, a section is added at the
 * end, written when `markdown` is given and pending otherwise.
 */
export type ProjectDocWrite = { title: string | null, section: string | null, heading: string | null, intent: string | null, markdown: string | null, 
/**
 * Sets the layout (`doc`, `tabs` or `prototype`); omitted leaves it as
 * it is.
 */
layout?: string, 
/**
 * With `heading` and no `section`: put the new section before this
 * section (its id) instead of at the end. Not with `after`; an unknown
 * id or both is a 4xx. An older platform ignores it and appends.
 */
before?: string, 
/**
 * Likewise, after this section (its id).
 */
after?: string, };

export type ProjectMember = { account: string, 
/**
 * What the roster calls them.
 */
name: string, role: string, };

/**
 * Whose a project is. The web client has another `Owner` (a pane's), so
 * this one is named for what it owns.
 */
export type ProjectOwner = { "kind": "team", id: string, name: string, } | { "kind": "personal", account: string, };

/**
 * An owner named by what it is, without its name: a team by its id, or
 * the reader's own account.
 */
export type ProjectOwnerRef = { "kind": "team", id: string, } | { "kind": "personal" };

/**
 * `PATCH /api/projects/{project}` (Arugula #892): what changes, the rest
 * as it was. Anyone who may write the project renames it. Only its owner
 * archives it or moves it: a team's owners, or its person for their own;
 * a move needs the same of the new owner. Access stays the owner's, so a
 * move gives it to the new one's people. Its issues keep their numbers,
 * and its Docs, boards, linked repos and workspaces go with it.
 */
export type ProjectPatch = { name?: string, 
/**
 * Archive it, or bring it back.
 */
archived?: boolean, 
/**
 * Move it to this owner.
 */
owner?: ProjectOwnerRef, };

/**
 * A project in Arugula control, as a session keeps it: its id, and its
 * name when it was set, to show without asking control.
 */
export type ProjectRef = { 
/**
 * `prj_…`.
 */
id: string, name: string, 
/**
 * The team whose project it is, as control said (Arugula #1162):
 * that team's members watch the session on a machine of the team.
 * None for a person's own project, and until control says (an older
 * control never does): then no team sees it.
 */
team?: string, };

export type ProjectTeam = { id: string, name: string, 
/**
 * The reader's role in it: `owner`, `editor` or `viewer`.
 */
role: string, members: Array<ProjectMember>, };

/**
 * One ask or card a `dismiss_asks` card dismisses ([`ChatProposal::asks`],
 * Arugula #1745), as it was when the card was raised.
 */
export type ProposalAsk = { 
/**
 * `ask_…`, or a card's `prp_…`.
 */
id: string, 
/**
 * The ask's question, or the card's title.
 */
question: string, 
/**
 * Its row's item, `#811`; a card's issue, or empty.
 */
item: string, 
/**
 * Its board's title; for a card, who asked (`from Chief of staff`).
 */
board: string, 
/**
 * Why it's no longer wanted, in the agent's words.
 */
why?: string, };

/**
 * [`ChatProposal::issue`].
 */
export type ProposalIssue = { 
/**
 * `iss_…`; a Plane item's (`ident`) is its mirror's `fi_…`.
 */
id: string, 
/**
 * The native issue's number; a Plane item's is its sequence number
 * in its Plane project (2212 of `ALL-2212`).
 */
number: number, title: string, 
/**
 * A Plane item (Arugula #1857): its `IDENT-N`, such as `ALL-2212`,
 * which the card shows and the started agent works on. None: a
 * native issue.
 */
ident?: string, };

/**
 * A "Lead this board" card's lines ([`ChatProposal::run`]).
 */
export type ProposalRun = { 
/**
 * `brd_…`, and its title now.
 */
board: string, board_title: string, 
/**
 * Where its lead runs.
 */
lead_machine: GrantMachine, 
/**
 * Who leads there (Arugula #1829): a running session, by name; none, a
 * new session.
 */
session?: string, 
/**
 * The board's lead now, when this card makes another session its lead:
 * `name on machine`.
 */
replaces?: string, 
/**
 * Where its issue agents may run: the lead's machine first.
 */
machines: Array<GrantMachine>, 
/**
 * How many issue agents at once.
 */
cap: number, 
/**
 * None: until the board closes.
 */
lapse_days?: number, 
/**
 * The board's repo (Arugula #1458, #2274): the one its lead works in,
 * the card's own or the first its rows are in, else the project's only
 * linked repo. None: the project links none, and agents start in their
 * machine's home.
 */
repo?: string, 
/**
 * What each machine said when the card was raised: the first of the
 * project's repos it has a clone of, or none. A machine that isn't here
 * couldn't be asked (offline, or its Arugula is too old).
 */
checkouts: Array<RunCheckout>, 
/**
 * Its issue agents on Cloud workspaces open their pull requests as the
 * person, through their machines, with no Send (Arugula #1869): one of
 * `machines` is a Cloud workspace. Approving the card grants that.
 */
sends_prs?: boolean, };

/**
 * One of [`ChatProposal::sessions`].
 */
export type ProposalSession = { 
/**
 * `ses_…`.
 */
id: string, 
/**
 * What it works on: its branch's slug, or its issue's title.
 */
title: string, 
/**
 * Its state now (`working`, `done`, `stopped`, …).
 */
state: string, };

/**
 * A to-do's lines ([`ChatProposal::todo`], Arugula #1462): plain text, as
 * the agent wrote it. Its why is [`ChatProposal::why`], whom it's for the
 * card's asker, and who answered [`ChatProposal::answered_by_name`].
 */
export type ProposalTodo = { what: string, 
/**
 * The steps, shown as written in a mono well.
 */
how: string, 
/**
 * A machine's agent's: the machine, by id, and its conversation.
 */
machine?: string, conversation?: TodoConversation, 
/**
 * When it was answered (or cancelled), ms.
 */
answered_at?: number, 
/**
 * The person's note with their answer: only they read it here.
 */
note?: string, };

/**
 * Which forge.
 */
export type Provider = "forgejo" | "github" | "gitlab";

/**
 * Quiet hours on some weekdays: from `from` to `to`, in minutes after
 * midnight in the account's time zone. A window that ends at or before it
 * starts runs past midnight, into the next day (its weekday is the day it
 * starts on).
 */
export type QuietHours = { 
/**
 * ISO weekdays: 1 Monday … 7 Sunday.
 */
days: Array<number>, from: number, to: number, };

/**
 * GitHub's rate limit as last heard, and any backing off (M38).
 */
export type RateLimit = { limit: number | null, remaining: number | null, used: number | null, 
/**
 * When the window resets (epoch seconds).
 */
reset: number | null, requests: number, not_modified: number, 
/**
 * Why it's polling slowly, if it is.
 */
backoff: string | null, };

/**
 * Why a pane wants you (M24): what happened, not just "needs you", so a
 * client can explain it, bundle it with others and act on it. Every
 * `needs_input` and `done` pane has one.
 */
export type Reason = { kind: ReasonKind, 
/**
 * When it started wanting you.
 */
since_ms: number, 
/**
 * One line: the question, the command that failed, what finished.
 */
headline: string, command?: string, exit?: number, 
/**
 * `done` and `failed`: how long the command ran.
 */
duration_ms?: number, 
/**
 * Reasons with the same key are one card on a "needs you" rail ("11
 * failed on build-03"): `failed:<machine>`, `exited:<machine>`,
 * `ask:<project>:<agent>`, [`WAITS_BUNDLE`]`<project>`. `None` never
 * bundles.
 */
bundle?: string, 
/**
 * `ask`: what is asked, and how to answer it.
 */
ask?: AskRef, 
/**
 * `gate`: the gate that waits (the first, if several do), which
 * `allow` approves (M34).
 */
gate?: Gate, 
/**
 * `diff`: the edit that waits (#887), so a card away from the pane (the
 * attention drawer's) can show it and accept it by its id. Boxed: a reason
 * rides in every attention event. A pane's own info leaves it out (its
 * `diff` has it).
 */
diff?: DiffInfo, 
/**
 * What [`api::ActRequest`] can do about it here.
 */
actions: Array<Action>, };

export type ReasonKind = "ask" | "input" | "failed" | "exited" | "done" | "paused" | "errors" | "conflict" | "diff" | "gate";

/**
 * An option chosen or turned down.
 */
export type RecordChoice = { option: string, 
/**
 * The option's label, from the record's options.
 */
label: string | null, 
/**
 * Why it was chosen, or turned down.
 */
why: string | null, };

/**
 * One entry of a record's evidence.
 */
export type RecordEvidence = { title: string | null, 
/**
 * A link.
 */
url?: string, 
/**
 * A workspace file pinned by the hash of its bytes, and how it stands
 * now.
 */
path?: string, pin?: PinState, };

export type Rect = { x: number, y: number, cols: number, rows: number, };

/**
 * Which end of an edge a row's item is.
 */
export type RelationDirection = "out" | "in";

/**
 * What an edge between two work items says (Arugula #403). Only `blocks`
 * gates: it keeps the blocked item's row out of the ready set until the
 * blocker is closed. `before` (#761) says an order and gates nothing; it
 * can't close a cycle with `blocks` edges.
 */
export type RelationKind = "blocks" | "relates" | "duplicate_of" | "discovered_from" | "before";

/**
 * Who made an edge. `plane` and `github` edges are read from there, and
 * Arugula doesn't change them.
 */
export type RelationSource = "person" | "agent" | "plane" | "github";

/**
 * One remote session: a channel's open paired with its close.
 */
export type RemoteSession = { 
/**
 * The account, as control named it.
 */
account: string, 
/**
 * Its login, to show.
 */
name: string, 
/**
 * What it could do: `owner`, `editor`, `viewer` or `guest`, or
 * `device` for a channel opened with a device key.
 */
role: string, 
/**
 * `relay` (through control) or `direct`.
 */
path: string, 
/**
 * How it got in: `token`, `device`, `window` (a token from one of the
 * machine's own windows) or `link` (a read-only link's key).
 */
by: string, 
/**
 * A token's sign-in, by the short id the account's list of sign-ins
 * shows, when the token named one.
 */
sid?: string, 
/**
 * How that sign-in came in: `browser`, `cli`, `app` (the desktop
 * app's window), `phone`, or `other`, when the token said.
 */
via?: string, 
/**
 * When it opened, in ms since the epoch.
 */
opened_ms: number, 
/**
 * When it closed, in ms since the epoch. Absent while it's open, and
 * when the daemon stopped before it could write the close.
 */
closed_ms?: number, 
/**
 * Still open now.
 */
open: boolean, };

/**
 * `GET /api/remote-sessions` (the `remote_sessions.list` operation,
 * Arugula #1094): who reached this machine through control, from its own
 * log (`remote-sessions.jsonl` in the state dir, aru-141), and whether they
 * may type here now. The owner's alone.
 */
export type RemoteSessions = { 
/**
 * [`remote_input`]: whether people who come through control may type.
 */
remote_input: boolean, 
/**
 * The newest first, at most [`REMOTE_SESSIONS_SHOWN`].
 */
sessions: Array<RemoteSession>, };

/**
 * `PATCH /api/projects/{project}/repos/{owner}/{name}` (M166): a linked
 * repo's settings; the answer is its [`LinkedRepo`]. `mirror_content`
 * on keeps its PRs' and issues' bodies and comments on the platform
 * (search finds their text); off deletes them at once. Turning it on
 * takes what linking takes: a member who maintains the repo on GitHub.
 */
export type RepoSettings = { mirror_content: boolean, };

/**
 * What the failed checks' rerun is: through the API (`api`: GitLab, as
 * `rerun_checks`), or on a forge with none (or no login), the run's page.
 */
export type Rerun = { api: boolean, url: string | null, note: string, 
/**
 * GitHub: how many workflow runs it reruns.
 */
runs?: number, 
/**
 * GitLab: the pipeline's id, `null` when no check says. Absent
 * (outer `None`) for the others.
 */
pipeline?: string | null, };

export type Review = { id: string, author: string | null, state: ReviewState, commit: string | null, 
/**
 * Made on an older head.
 */
stale: boolean, at: number | null, body: string | null, url: string | null, };

/**
 * A comment in a pull request's review threads (Arugula #1789): on a line
 * of its diff, or replying to one that is.
 */
export type ReviewComment = { id: number, path: string, 
/**
 * Its line on `side` at the head; None when a later push moved the
 * line away (outdated).
 */
line: number | null, side: Side, author: string | null, body: string, 
/**
 * When it was written (ms).
 */
at: number, 
/**
 * The thread's first comment, for a reply.
 */
reply_to?: number, url: string, };

/**
 * GitHub's `reviewDecision` on a pull request.
 */
export type ReviewDecision = "approved" | "changes_requested" | "review_required";

export type ReviewEvent = "approve" | "request_changes" | "comment";

export type ReviewState = "approved" | "changes_requested" | "commented" | "dismissed" | "pending";

/**
 * `threads`: a pull request's review comments, oldest first.
 */
export type ReviewThreads = { comments: Array<ReviewComment>, 
/**
 * The forge lists at most this many: older ones weren't shown.
 */
truncated: boolean, };

/**
 * Who a review request is for: a person, or a team (`Org/Name`, or just
 * `Name` when the forge doesn't say).
 */
export type Reviewer = { "user": string } | { "team": string };

/**
 * Ordered: an owner can do anything an editor can, and so on.
 */
export type Role = "viewer" | "editor" | "owner";

/**
 * Something a run left behind (M213).
 */
export type RunArtifactView = { name: string, size: number, digest: string, created_at: number, };

/**
 * One machine's clone, for a "Run this board" card (Arugula #1458).
 */
export type RunCheckout = { 
/**
 * The machine, by id.
 */
machine: string, 
/**
 * The first of the project's repos it has a clone of (where its agents
 * start); none: it has none, and no agent starts there.
 */
repo?: string, 
/**
 * Its remote input was off (Arugula #1860): no agent starts there
 * through Arugula cloud until `arugulad sharing remote-input on` there.
 */
remote_input_off?: boolean, };

/**
 * The deploy a deploy's run applies (M219, UI audit #145): which, to
 * which environment, of what.
 */
export type RunDeployView = { 
/**
 * `dep_…`.
 */
id: string, 
/**
 * Its environment's name.
 */
environment: string, 
/**
 * `commit` or `artifact`.
 */
source_kind: string, 
/**
 * The commit's sha or the artifact's digest.
 */
reference: string, };

/**
 * One change of a run's state.
 */
export type RunEventView = { seq: number, from: string | null, to: string, at: number, 
/**
 * What its reporter said (an exit code, a reason, the pane).
 */
detail: Record<string, unknown>, 
/**
 * The machine that reported it, signed; none when control did.
 */
daemon: string | null, };

/**
 * [`PROJECT_RUNS`]' answer.
 */
export type RunList = { project: string, runs: Array<RunView>, };

/**
 * A page of a run's durable log (M213: hosted workspaces only, kept 30
 * days).
 */
export type RunLogPage = { run: string, 
/**
 * Whether the platform keeps a log for it. Until it does, the run's
 * pane is where its output is.
 */
kept: boolean, text: string, offset: number, next_offset: number, 
/**
 * The run has ended and this page reaches the end of its log.
 */
end: boolean, 
/**
 * Why there's no log, or what to do for the rest.
 */
note: string | null, };

/**
 * What a rerun would act on: an Actions run (its number in the repo) and
 * job.
 */
export type RunRef = { id: string, job: string | null, };

/**
 * `POST /api/run`: a new terminal pane.
 */
export type RunRequest = { 
/**
 * Run with the pane's shell (`$SHELL -l -c COMMAND`); none for just a
 * shell.
 */
command?: string | null, 
/**
 * Run it on a new throwaway machine owned by the pane.
 */
vm?: boolean | null, 
/**
 * In a new tab whose panes all share a new throwaway machine.
 */
vm_tab?: boolean | null, 
/**
 * The machine's image (the provider's default if none).
 */
image?: string | null, 
/**
 * On a sandbox that already exists (the provider's name for it), over
 * a plain exec with no daemon there ("open shell", M4b). The sandbox
 * isn't ours: closing the pane leaves it be.
 */
sandbox?: string | null, 
/**
 * Session name or id; created if no session has that name. Default: the
 * session of `from_pane`, else the first.
 */
session?: string | null, 
/**
 * Split this pane instead of opening a tab.
 */
split?: number | null, 
/**
 * With `split`: the new pane runs where the split pane does (its tab's
 * machine, or the sandbox it has a shell on) instead of this host.
 */
join?: boolean | null, 
/**
 * Where it starts. On a machine, a directory there.
 */
cwd?: string | null, policy?: Policy | null, 
/**
 * Where the request comes from (`$ARUGULA_PANE`): the default session
 * and working directory.
 */
from_pane?: number | null, 
/**
 * The project its session works in (`prj_…`; [`crate::Session::work`]).
 * With `issue` and none, the session's own project.
 */
project?: string | null, 
/**
 * The card its session works on: `#N` in `project`, or `iss_…`.
 */
issue?: string | null, };

export type RunResponse = { pane: number, };

/**
 * A run, as the CLI and a machine's agents read it.
 */
export type RunView = { id: string, project: string, 
/**
 * The hosted workspace (`hw_…`) it runs on.
 */
workspace: string | null, 
/**
 * `manual`, `schedule` or `event`.
 */
trigger: string, 
/**
 * Which spec, schedule or event: what an event's payload said is
 * untrusted text, for showing.
 */
source: Record<string, unknown>, 
/**
 * The S37 operation it runs (`arugula op v1`), and its SHA-256.
 */
op: string, op_hash: string, 
/**
 * The machine it runs on.
 */
daemon: string, 
/**
 * S37's: `pending`, `approved`, `running`, `succeeded`, `failed`,
 * `denied`, `canceled` or `expired`.
 */
state: string, 
/**
 * The account that started it (an agent's owner's), or the schedule's
 * or rule's id.
 */
started_by: string, 
/**
 * The machine whose agent started it.
 */
started_by_agent: string | null, 
/**
 * The standing grant it runs under; without one it waits for an
 * approval.
 */
grant: string | null, last_seq: number, created_at: number, started_at: number | null, ended_at: number | null, exit_code: number | null, 
/**
 * A release's entry in chant's ledger (M220, aru-098): a link to its
 * line on GitHub, which the platform checked is one.
 */
chant_ledger?: string | null, 
/**
 * The pane it runs in on its machine (its `running` event says): its
 * live view, which the project's people watch.
 */
pane: number | null, 
/**
 * Its hosted workspace's name, deleted or not (UI audit #145): pages
 * show it, with the `hw_…` id beside it.
 */
workspace_name?: string, 
/**
 * The deploy a deploy's run applies (M219), as pages name it.
 */
deploy?: RunDeployView, 
/**
 * Its timeline, oldest first (left out of a list).
 */
events?: Array<RunEventView>, artifacts?: Array<RunArtifactView>, };

/**
 * What kind of runner.
 */
export type RunnerKind = "chief_of_staff" | "lead";

export type SendDraft = { 
/**
 * `browser` or `machine` (the default).
 */
via: string | null, 
/**
 * For `browser`: the platform page's path to come back to.
 */
back: string | null, };

/**
 * Control messages from the server.
 */
export type ServerMsg = { "type": "hello", version: string, client: number, state: State, } | { "type": "state", state: State, } | { "type": "size", pane: number, cols: number, rows: number, } | { "type": "resync", pane: number, } | { "type": "error", id: number | null, message: string, } | { "type": "block", block: number, state: unknown, } | { "type": "pong", id: number, } | { "type": "notice", message: string, } | { "type": "control_request", pane: number, who: string, name: string, } | { "type": "trust_request", pane: number, who: string, name: string, } | { "type": "delta", delta: Delta, } | { "type": "follow", pane: number, msg: FollowMsg, } | { "type": "hand_call", id: number, tool: string, args: Record<string, unknown>, from: string, };

export type Session = { id: number, name: string, tabs: Array<number>, 
/**
 * The project it's in (Arugula projects RFC): inferred from the repo
 * of the first pane whose clone is linked to one
 * ([`Mux::infer_project`]), following that repo when it moves to
 * another project ([`Mux::follow_repo`]), or set by hand
 * ([`Intent::SetSessionProject`], or with [`Intent::NewSession`]),
 * which nothing moves. Else the owner's personal project
 * ([`Mux::default_project`]). A layout from before has none, and an
 * older daemon drops it.
 */
project?: ProjectRef, 
/**
 * Its project was set by hand, or taken away ([`Intent::SetSessionProject`]):
 * nothing infers one after, even while it has none.
 */
project_by_hand?: boolean, 
/**
 * What it's working on (Arugula inversion): a project and, maybe, a
 * card in it. Its panes' card unless a block has its own. Inferred
 * from a pane's branch ([`Mux::infer_work`]), or set by hand
 * ([`Intent::SetSessionWork`]). Its project is the session's
 * `project` too.
 */
work?: WorkRef, 
/**
 * Its work was set by hand, or taken away: nothing infers it after.
 */
work_by_hand?: boolean, 
/**
 * The GitHub repo (`owner/name`) an inferred project came from: it
 * follows that repo's project. `None` when set by hand (or moved by
 * work set by hand), or inferred before it was kept (that one stays
 * put).
 */
project_repo?: string, 
/**
 * Its project is the owner's default (Arugula #1163), there because
 * nothing else placed it ([`Mux::default_project`]): it counts as
 * inferred, so a pane's linked repo or branch still moves it. An
 * older daemon drops the mark, and the project stays put.
 */
project_default?: boolean, };

/**
 * [`SESSION_ACTIONS`]'s body: what to ask of the session's box.
 */
export type SessionAct = { 
/**
 * `answer`, `approve`, `deny` or `cancel`.
 */
kind: string, 
/**
 * The open request it answers (the card's `open.request`).
 */
request?: string, 
/**
 * `answer`'s: the question card's answer (`question_<n>`).
 */
answer?: Record<string, unknown>, 
/**
 * `approve`'s: one of the permission's options.
 */
option?: string, 
/**
 * `deny`'s: why.
 */
reason?: string, };

/**
 * An answer to what's open, on its way to the box.
 */
export type SessionAnswered = { by: string, name: string, 
/**
 * `answer`, `approve` or `deny`.
 */
kind: string, at: number, };

/**
 * A session as its card shows it.
 */
export type SessionCard = { session: string, project: string, 
/**
 * Its thread: the room and the message it hangs off.
 */
room: string, parent: number, 
/**
 * `queued`, `working`, `needs_input`, `done`, `failed`,
 * `unresponsive` or `stopped`.
 */
state: string, 
/**
 * An `unresponsive` one's state before its box went quiet.
 */
was: string | null, 
/**
 * Who asked, and their name now ("" once they're gone).
 */
asker: string, asker_name: string, 
/**
 * Who started it, when it was its asker's agent and not the asker by
 * hand (aru-121, a `sessions.start` grant): "<asker>'s agent on
 * <machine>", by their names now. The asker is still the asker.
 */
started_by: string | null, 
/**
 * The hosted workspace it runs on, and its name ("" once it's gone).
 */
workspace: string, workspace_name: string, repo: string | null, branch: string, created_at: number, updated_at: number, 
/**
 * When the platform last heard from its box.
 */
heard_at: number | null, 
/**
 * When it last stopped running (done, failed, stopped): the clock
 * stops there. `None` while a turn is under way or queued.
 */
ended_at: number | null, 
/**
 * Done and parked (Arugula #215): idle long enough that its box
 * closed its agent, keeping its checkout and conversation. A reply
 * opens it again.
 */
parked: boolean, last_tool: string | null, last_error: string | null, 
/**
 * Why it failed or stopped, or why it's queued again (its box was
 * rebuilt).
 */
reason: string | null, 
/**
 * What its latest turn left.
 */
turn: SessionTurn | null, 
/**
 * What it asks, while it waits on a person.
 */
open: SessionOpen | null, 
/**
 * While `open` waits on its lead, not its person (Arugula #1469).
 */
with_lead?: WithLead, 
/**
 * The answer to it that its box hasn't taken yet.
 */
answered: SessionAnswered | null, 
/**
 * Someone asked its box to cancel the turn, and it hasn't yet.
 */
cancelling: boolean, 
/**
 * Its box and agent block there, once the box took it: Open goes there.
 */
machine: string | null, block: string | null, 
/**
 * Its workspace's dev servers (Preview), the public ones with their
 * URL.
 */
ports: Array<SessionPort>, 
/**
 * The PR its asker sent (M259): its URL.
 */
pr: string | null, 
/**
 * When its PR merged (M265): the thread is done, and the session ends
 * once a turn under way does. Its card says "merged ✓".
 */
merged_at: number | null, 
/**
 * A turn pushed its branch: its asker may draft its PR.
 */
pushed: boolean, 
/**
 * How many CI rounds went back to it (M260), of at most `ci_max`.
 */
ci_rounds: number, ci_max: number, 
/**
 * CI failed again after its last round, and nobody in its thread has
 * prompted it since: it needs a person.
 */
needs_person: boolean, 
/**
 * What it is (M264): `thread` (the thread's own, `@arugula`), `try` (a
 * Try 3's sibling of `parent_session`) or `review` (`@codex review`
 * of `parent_session`).
 */
role: string, parent_session: string | null, 
/**
 * The agent asked for (`claude`, `codex`), and the one its box ran
 * it on, once it took it (`claude` when the other isn't there).
 */
harness: string, ran: string | null, 
/**
 * The model it was asked to use (Arugula #215): its ask's word ("use
 * sonnet"), else its project's setting, else `None` (the strongest).
 */
model_asked: string | null, 
/**
 * The model its agent runs on, as its box last said (`Opus 5.5`).
 */
model: string | null, 
/**
 * A Try 3's sessions, on its parent's card: the parent first, then its
 * siblings, oldest first. Empty for every other session.
 */
tries: Array<SessionTry>, 
/**
 * The one of [`SessionCard::tries`] kept, once one is picked; on a
 * sibling, its parent's pick.
 */
picked: string | null, 
/**
 * Where Move to… may send it (Arugula #214): its project's other
 * workspaces that have its repo, by name. Empty unless the reader may
 * move it (its asker, an owner or an editor) and it's queued or done.
 */
moves: Array<SessionPlace>, 
/**
 * The issue it was started on, with the first board that has a row for
 * it (#372).
 */
work: SessionIssueLink | null, };

/**
 * A turn's finish step (M261): the command, whether it passed, and when
 * it failed, the last of its output. A failed one isn't pushed.
 */
export type SessionFinish = { ok: boolean, command: string, output_tail: string, };

/**
 * The session that holds an issue's row (Arugula #765): the one that last
 * started an agent on it, or took it. It is the issue's, so a row on two
 * boards shows the same holder, and it lasts until the issue closes or the
 * session lets it go. The same shape as [`BoardLead`].
 */
export type SessionHold = { machine: string, 
/**
 * The machine's name now; empty while it can't be told.
 */
machine_name: string, 
/**
 * The session's name, as its machine's daemon matches it.
 */
session: string, 
/**
 * When the session took the row.
 */
at: number, };

/**
 * The issue a session works on.
 */
export type SessionIssue = { id: string, number: number, title: string, labels: Array<string>, 
/**
 * `open` or `closed`.
 */
state: string, };

/**
 * The issue a session was started on, as its header's chip shows it:
 * `#N · ‹board›`, linking to the board's row.
 */
export type SessionIssueLink = { 
/**
 * The issue (`iss_…`) and its number.
 */
issue: string, number: number, 
/**
 * The board that has a row for it, when boards are on for the reader,
 * its title and the row.
 */
board: string | null, board_title: string | null, row: string | null, };

/**
 * One entry of a session's history, in words.
 */
export type SessionLine = { seq: number, 
/**
 * `state`, `error` or `turn`.
 */
kind: string, from: string | null, to: string, at: number, 
/**
 * Its box reported it, signed (else control recorded it).
 */
signed: boolean, 
/**
 * What it says, in a line.
 */
text: string, };

/**
 * One row of `GET /api/links`: a read-only link to a session that still
 * works. Its key stays out: the private half never reached the machine, so
 * a link can't be read back from here, only ended.
 */
export type SessionLink = { 
/**
 * What `DELETE /api/links/ID` takes: the hash in its `link:<hash>`
 * principal.
 */
id: string, session: number, made_ms: number, expires_ms: number, };

/**
 * [`SESSION_MOVE`]'s body: the workspace it goes to.
 */
export type SessionMove = { workspace: string, };

/**
 * What a session waits on a person for.
 */
export type SessionOpen = { 
/**
 * The request's id, as its box named it.
 */
request: string | null, 
/**
 * `permission` or `question` (`None`: the box didn't say).
 */
ask: string | null, 
/**
 * The words shown.
 */
question: string | null, 
/**
 * A permission's option ids, or a question's choices, by their labels
 * (Arugula #214: a button each; its own words still go too).
 */
options: Array<string>, at: number, };

/**
 * [`SESSION_PICK`]'s body: the session kept, one of the Try 3's.
 */
export type SessionPick = { session: string, };

/**
 * One pinned session.
 */
export type SessionPin = { 
/**
 * The machine's id in control's directory.
 */
machine: string, 
/**
 * The session's id on that machine.
 */
session: number, };

/**
 * `GET /api/sessions/pins`, and the body of `PUT` (which replaces it).
 */
export type SessionPins = { 
/**
 * In the order they were pinned, oldest first; each once, at most
 * [`MAX_PINS`].
 */
pins: Array<SessionPin>, };

/**
 * One of a project's workspaces, as Move to… lists it.
 */
export type SessionPlace = { workspace: string, name: string, 
/**
 * Its box is up now (ready and online).
 */
awake: boolean, 
/**
 * How many of its project's sessions are going there: queued, or a
 * turn under way. Not done or parked ones, which only wait, nor one
 * left from before its box was rebuilt.
 */
busy: number, };

/**
 * One of a workspace's dev servers.
 */
export type SessionPort = { port: number, label: string, 
/**
 * Its public preview's URL, while it's public.
 */
url: string | null, };

/**
 * A session's pull request, as its asker drafts it ([`SESSION_PR`]).
 */
export type SessionPr = { session: string, 
/**
 * `pdr_…`, once it's kept.
 */
id: string | null, 
/**
 * `owner/name`.
 */
repo: string, 
/**
 * The session's branch, which the PR is from.
 */
head: string, 
/**
 * The branch it goes into: the repo's default, unless its asker says.
 */
base: string, title: string, body: string, 
/**
 * Opened as a draft PR on GitHub.
 */
draft: boolean, 
/**
 * `new` (not kept yet: prefilled), `waiting`, `sending`, `sent` or
 * `failed`.
 */
state: string, 
/**
 * Why the last send didn't get there.
 */
error: string | null, 
/**
 * The PR, once sent.
 */
url: string | null, number: number | null, 
/**
 * The repo's PR template the body started from, by its path.
 */
template: string | null, };

/**
 * [`SESSION_PR`]'s `PUT` body: what its asker wrote.
 */
export type SessionPrEdit = { title: string, body: string, draft?: boolean, base?: string, };

/**
 * [`SESSION_PR_SEND`]'s body: what to send (kept first, when given), and
 * how: `browser` (GitHub's authorization in this browser, coming back to
 * `back`, a path on the platform page) or `machine` (one of the asker's
 * own).
 */
export type SessionPrSend = { edit?: SessionPrEdit, via?: string, back?: string, };

/**
 * [`SESSION_PR_SEND`]'s answer: the PR draft now, and GitHub's
 * authorization page to go to when the send goes through the browser.
 */
export type SessionPrSent = { pr: SessionPr, authorize: string | null, 
/**
 * `token` or `machine`, once sent.
 */
via: string | null, 
/**
 * The machine that sent it.
 */
machine: string | null, };

/**
 * A session as a wave lists it.
 */
export type SessionRow = { session: string, project: string, 
/**
 * Its thread: the room and the message it hangs off.
 */
room: string, parent: number, 
/**
 * As [`SessionCard::state`].
 */
state: string, 
/**
 * Its turn has finished: it isn't queued or working, and no prompt
 * waits for its next turn (or it ended, or it waits on a person).
 */
settled: boolean, 
/**
 * `thread`, `try` or `review`, as [`SessionCard::role`].
 */
role: string, issue: SessionIssue | null, asker: string, asker_name: string, 
/**
 * As [`SessionCard::started_by`]: "<asker>'s agent on <machine>".
 */
started_by: string | null, 
/**
 * The machine whose agents started it, by id.
 */
agent: string | null, 
/**
 * Its box: the workspace and its name.
 */
workspace: string, workspace_name: string, repo: string | null, branch: string, 
/**
 * HEAD after its latest turn, and when a turn last pushed the branch.
 */
head: string | null, pushed_at: number | null, 
/**
 * What waits on the reader, in a few words ("its question", "a
 * permission", "CI failed again", "its PR to send"), if anything.
 */
waiting: string | null, 
/**
 * What it asks, while it waits on a person.
 */
question: string | null, pr: string | null, merged_at: number | null, 
/**
 * Why it failed or stopped.
 */
reason: string | null, 
/**
 * The latest error its box reported since a turn last pushed its
 * branch, such as a failed push (Arugula #859).
 */
error?: string | null, created_at: number, updated_at: number, };

/**
 * [`PROJECT_SESSION_SETTINGS`]: "agents use model …" (Arugula #215), one
 * of [`crate::work::MODELS`], or `None` for the strongest. An ask's own
 * word ("use sonnet") wins for its session.
 */
export type SessionSettings = { model: string | null, 
/**
 * What it may be, in a `GET`'s answer: [`crate::work::MODELS`].
 */
models: Array<string>, };

/**
 * [`PROJECT_SESSION_STATS`]'s answer: of the project's sessions asked for
 * in the last [`STATS_DAYS`] days, how many led to a PR (sent by its
 * asker, or opened from its branch by hand) and how many merged, and the
 * median time from the `@` to the PR.
 */
export type SessionStats = { days: number, sessions: number, prs_opened: number, prs_merged: number, 
/**
 * `None` until one led to a PR.
 */
median_to_pr_ms: number | null, };

/**
 * One of a Try 3's sessions, as its parent's compare view shows it.
 */
export type SessionTry = { session: string, state: string, branch: string, harness: string, ran: string | null, 
/**
 * What its latest turn left: its diffstat and how its finish step went.
 */
turn: SessionTurn | null, pushed: boolean, 
/**
 * Why it failed or stopped.
 */
reason: string | null, updated_at: number, 
/**
 * Queued with no slot on its box for it yet (the box runs three
 * sessions, done ones not yet parked too, or holds six).
 */
no_slot: boolean, };

/**
 * [`SESSION_TRY`]'s body: the harnesses of the two siblings, `claude`
 * or `codex` each (`["claude", "codex"]` when it's left out; a box
 * without Codex runs Claude Code in its place).
 */
export type SessionTryAsk = { harnesses?: Array<string>, };

/**
 * What a session's turn left, as its box reported it.
 */
export type SessionTurn = { at: number, pushed: boolean, head: string | null, 
/**
 * `"SHA subject"`, newest first.
 */
commits: Array<string>, 
/**
 * `git diff --stat`, shortened.
 */
diffstat: string | null, uncommitted: number | null, 
/**
 * What the workspace's finish step did after it (M261), when it has
 * one.
 */
finish: SessionFinish | null, };

/**
 * [`SESSION`]'s answer.
 */
export type SessionView = { card: SessionCard, 
/**
 * The reader may stop it and answer it: an owner or editor of its
 * project.
 */
may: boolean, 
/**
 * The reader asked for it: only they send its PR.
 */
asked: boolean, 
/**
 * The platform's clock when it answered, so the page can tell a box
 * that went quiet whatever its own clock says.
 */
now: number, 
/**
 * Its history, oldest first.
 */
events: Array<SessionLine>, };

/**
 * [`PROJECT_SESSIONS`]' answer: the wave, newest first, and what narrows
 * it.
 */
export type SessionWave = { project: string, sessions: Array<SessionRow>, 
/**
 * The project's issue labels, to narrow by.
 */
labels: Array<string>, 
/**
 * Who asked for the sessions listed, `[account, name]`, by name.
 */
askers: Array<[string, string]>, 
/**
 * The tracker it's narrowed to, when it is.
 */
tracker: SessionIssue | null, 
/**
 * More matched than it lists.
 */
more: boolean, };

/**
 * [`PROJECT_SESSIONS`]' query: each that's set narrows the wave.
 */
export type SessionWaveQuery = { 
/**
 * Sessions on an issue with this label.
 */
label?: string, 
/**
 * Sessions on a tracker's issues, by its number: the tracker, the
 * issues its body names (`#N`), and those whose body names it.
 */
tracker?: number, 
/**
 * Sessions this account asked for (by hand or through its agents);
 * `me`, the reader (a machine's agents': its owner).
 */
asker?: string, 
/**
 * Sessions this machine's agents started (aru-121); `me`, for a
 * machine's agents, their own machine.
 */
agent?: string, 
/**
 * Only ones going (not failed, stopped or merged).
 */
going?: boolean, 
/**
 * At most this many (default 50, at most [`WAVE_MAX`]).
 */
limit?: number, };

/**
 * A read-only share of one pane. `token`, `path` and `url` are only in the
 * answer that minted it; the daemon keeps a hash.
 */
export type Share = { id: number, pane: number, created_ms: number, expires_ms: number, token?: string, 
/**
 * `/share/<token>`, on this daemon.
 */
path?: string, 
/**
 * The whole link, on this daemon's tailnet name when it has one.
 */
url?: string, };

/**
 * `POST /api/shares`: a read-only link to one terminal pane.
 */
export type ShareRequest = { pane: number, 
/**
 * Seconds until it expires [default: an hour; at most a week].
 */
ttl_secs?: number | null, };

/**
 * `GET /api/sharing` (the `sharing.get` operation), and what `sharing.set`
 * answers: the machine's sharing settings.
 */
export type Sharing = { 
/**
 * Guest SSH access: its owner may invite a guest to a pane over plain
 * ssh. Off by default.
 */
guest_ssh: boolean, 
/**
 * Agent mentions (Arugula #394): teammates' messages in a thread
 * reach this machine's agents (`@<machine>`, or a reply to one of
 * them). On by default; the owner turns it off here.
 */
agent_mentions?: boolean, 
/**
 * What teammates and their agents may learn of this machine's sessions
 * (#577). `work` by default, since a thread's strip shows it (Jake,
 * 2026-11-03, aru-133).
 */
agent_sessions?: AgentListing, 
/**
 * Agents may send feedback to Arugula (Arugula #1216): this machine's
 * agents' `feedback` tool and their `arugula feedback`. On by default;
 * off (here, or `ARUGULA_FEEDBACK=off`), agents get no tool and their
 * sends are refused. People may still send.
 */
agent_feedback?: boolean, 
/**
 * The chief of staff acts alone (Arugula #1771): closes the agents its
 * own cards started, reads any pane here and reruns failed checks with
 * no card, within its daily budget, each logged in the staff room. On
 * by default; off pauses it, and it asks with a card again.
 */
chief_alone?: boolean, 
/**
 * Whether this build has guest ssh. A build without Labs keeps the
 * setting, and nothing follows. Absent: it has.
 */
built?: boolean, };

/**
 * `PUT /api/sharing` (the `sharing.set` operation): the settings to
 * change; one left out stays as it is.
 */
export type SharingSetRequest = { guest_ssh?: boolean, agent_mentions?: boolean, agent_sessions?: AgentListing, agent_feedback?: boolean, chief_alone?: boolean, };

/**
 * Which side of a diff a line comment is on: the base's lines (`left`,
 * removed) or the head's (`right`, added or unchanged), as GitHub names
 * them.
 */
export type Side = "left" | "right";

/**
 * A split's area and how long each child is along the split's direction,
 * so a client can turn a divider drag into new weights.
 */
export type SplitRect = { id: number, dir: Dir, rect: Rect, extents: Array<number>, };

/**
 * Who started a pane or block through MCP (M16).
 */
export type StartedBy = { 
/**
 * `mcp:<client>`, as the pane and history show it.
 */
by: string, 
/**
 * The agent block whose token it came with, if any: that block may
 * drive and close it.
 */
block?: number, 
/**
 * The pane the caller runs in, by its own word (`x-arugula-pane`)
 * where it isn't an agent block: a Claude Code terminal that started
 * an agent, so the Overview can say who did (Arugula #1441). Display
 * only, never a credential: what may drive it is `block`'s alone.
 */
from?: number, 
/**
 * The opening pane's session name, as it was then (Arugula #1507): who
 * to ask about it. A name is no authority.
 */
session?: string, 
/**
 * The board (`brd_…`) the call named, when it did.
 */
board?: string, 
/**
 * The issue the call named, when it did.
 */
issue?: string, };

/**
 * Everything a client needs to draw: sessions in order, each tab's tree
 * and the cell rectangles the server computed for it, and pane details.
 */
export type State = { rev: number, sessions: Array<Session>, tabs: Array<TabView>, panes: Array<PaneInfo>, 
/**
 * Machines that blocks run on, other than this host.
 */
machines: Array<Machine>, 
/**
 * Clients' named options (tmux `@` options), per scope. Kept for older
 * clients since the tmux front end was removed; the web's places mark
 * the shells they start with the pane option `@place` (Arugula #1863).
 */
options: Options, 
/**
 * For someone who isn't the daemon's owner (M12): their role in each
 * session they see, as `[[session, role], ...]` (JSON object keys
 * can't come back as numbers inside a tagged message). Absent for the
 * owner, who owns everything.
 */
roles?: Array<[number, Role]> | null, 
/**
 * Who else is here and where they're looking (M13), within what this
 * client sees.
 */
presence?: Array<Presence>, 
/**
 * Attention that belongs to no pane (#551): the owner's alone.
 */
notices?: Array<Notice>, };

/**
 * Where a step is.
 */
export type StepState = "open" | "passed" | "snagged" | "skipped";

/**
 * One decision or open question in a [`ChatCallSummary`].
 */
export type SummaryPoint = { text: string, 
/**
 * When it was said, in ms since the epoch: the line it came from.
 */
at?: number, 
/**
 * An open question that something done during the call answered
 * (Arugula #2060), or a decision recorded on an issue or an ask
 * (Arugula #2127): that, for a link. An open question already asked
 * on a row links that ask. Control keeps it only when it's one of its
 * [`CallSummaryTicket::made`] or [`CallSummaryTicket::tracked`].
 */
answered?: CallMade, };

export type TabView = { id: number, name: string | null, root: Node, cols: number, rows: number, owner: number | null, zoom: number | null, 
/**
 * The pane filling the tab (focus mode, M109), if any: its holder's
 * view, ended by another client's claim of the tab (#439). `layout`
 * already shows it.
 */
focus: number | null, 
/**
 * Panes shown in a window of their own (Arugula #497): their place in
 * `layout` holds a placeholder.
 */
popped?: Array<number>, layout: Layout, };

/**
 * `GET` and `POST /api/team-pins`: the teams pinned here, and those whose
 * rosters this machine checked.
 */
export type TeamPins = { pins: { [key in string]: string }, checked: Array<string>, };

/**
 * `POST /api/team-pins`: the teams the owner's browser pinned, and those
 * it left (#233; the owner's). Their rosters are checked against these.
 */
export type TeamPinsRequest = { 
/**
 * Team id to `<founder device>.<founder's root>`, as the owner's
 * browser pinned it.
 */
pins: { [key in string]: string }, 
/**
 * Teams pinned here that the owner's account is no longer in: their
 * members stop being nameable.
 */
drop: Array<string>, };

/**
 * `GET /api/telemetry` (the `telemetry.get` operation).
 */
export type TelemetryInfo = { on: boolean, why: TelemetryWhy, 
/**
 * When the owner answered (ms), if they have.
 */
asked?: number, via?: string, install?: string, 
/**
 * Where reports go.
 */
url: string, 
/**
 * Reports are signed as this machine: it's joined to the control they
 * go to.
 */
signed: boolean, 
/**
 * The next report, exactly as it would be sent now (an
 * `arugula_control_wire::telemetry::Report`). While it's off, what a
 * yes would send first: no counts, a placeholder for the install id,
 * and `"preview_only": true`. A daemon from M101 always gives one.
 */
preview?: unknown, };

/**
 * `POST /api/telemetry/note` (the `telemetry.note` operation, M103): what
 * the web client counted since its last note, for the day's counts. Views
 * by `arugula_control_wire::telemetry::View`'s names (one it doesn't know
 * counts as `other`), and how many errors our code hit. Counts only.
 */
export type TelemetryNoteRequest = { views: { [key in string]: number }, web_errors: number, };

/**
 * `PUT /api/telemetry` (the `telemetry.set` operation): the owner's answer,
 * and where they gave it (`web` when not said).
 */
export type TelemetrySetRequest = { on: boolean, via?: string, };

/**
 * Why telemetry is on or off here.
 */
export type TelemetryWhy = "yes" | "not_asked" | "no" | "do_not_track" | "env" | "ci" | "test";

/**
 * A room's unread followed-thread replies, and how many mention the reader
 * ([`ChatRooms::threads_by_room`]).
 */
export type ThreadsUnread = { room: string, unread: number, mentions: number, };

/**
 * The conversation a machine's agent's to-do is for (Arugula #1462): its
 * harness and its id there, so an answer can find it again once its block
 * is gone. The machine is the one that asked. Any card's or board ask's
 * answer wakes it (Arugula #1465): [`MachinePropose::conversation`],
 * `boards::NewAsk::conversation`.
 */
export type TodoConversation = { 
/**
 * `claude` or `codex`.
 */
agent: string, id: string, };

/**
 * How a tracker item is closed.
 */
export type TrackerClose = "completed" | "cancelled";

/**
 * A tracker project connected to a project, or disconnected and waiting
 * for the purge. Never the key or the webhook secret.
 */
export type TrackerConnection = { 
/**
 * `tc_` and hex.
 */
id: string, 
/**
 * `plane`.
 */
provider: string, workspace_slug: string, 
/**
 * The tracker's own id for the project (Plane's uuid).
 */
source_project_id: string, 
/**
 * The project's short key, such as `ARUGU`.
 */
identifier: string, name: string, 
/**
 * A summary for a client that predates `write_policy`: `allow` if every
 * kind of agent write is allowed, else `approve`. Read-only.
 */
agent_writes: string, 
/**
 * Which kinds of agent write go at once and which wait for a person.
 */
write_policy: TrackerWritePolicy, 
/**
 * What a write's footer says: `full`, `short` or `none`.
 */
attribution: string, 
/**
 * A webhook secret is kept for it.
 */
has_webhook_secret: boolean, 
/**
 * The payload URL to give Plane's webhook for it.
 */
webhook_url: string, 
/**
 * When a signed delivery from Plane last arrived.
 */
last_delivery_at: number | null, 
/**
 * Who connected it (an account id), when that account is still there.
 */
linked_by: string | null, created_at: number, 
/**
 * When it was disconnected: nothing is read from the tracker for it since.
 */
unlinked_at: number | null, 
/**
 * When its rows go, unless it's connected again first.
 */
purge_after: number | null, 
/**
 * When the first read of its items finished.
 */
backfilled_at: number | null, 
/**
 * How many of its items the platform holds.
 */
items: number, 
/**
 * Agents' writes waiting for a person to approve.
 */
waiting_writes: number, 
/**
 * Moves to Done Arugula gave up on after a merged PR (#441), which a
 * person may retry ([`TRACKER_MOVE_RETRY`]).
 */
failed_moves: number, 
/**
 * Whether each open epic has a board that follows it (#483). On unless
 * turned off; off, the boards stay and stop following.
 */
epics_as_boards: boolean, 
/**
 * Whether a merged PR that names an item moves it to Done (#852). On
 * unless turned off.
 */
close_on_merge: boolean, };

export type TrackerConnections = { 
/**
 * The project's id (`personal` asked is answered with the real one).
 */
project: string, connections: Array<TrackerConnection>, };

/**
 * One change in a [`TrackerHistory`].
 */
export type TrackerEvent = { 
/**
 * When it happened.
 */
at: number, 
/**
 * `moved` (a merged PR moved an item to Done), `move_failed` (it gave
 * up: in `failed`), or an agent's write a person decided: `sent`, `dropped` or
 * `write_failed`.
 */
kind: string, 
/**
 * What happened, in a sentence.
 */
line: string, 
/**
 * Who decided it, for a write.
 */
by: string | null, 
/**
 * Why it failed.
 */
error: string | null, 
/**
 * A failed move's job, for the retry.
 */
job: string | null, };

/**
 * What Arugula changed in a connection's Plane project: the newest changes
 * and the moves that failed.
 */
export type TrackerHistory = { 
/**
 * The newest 20 changes, newest first, other than a failed move.
 */
entries: Array<TrackerEvent>, 
/**
 * The connection's failed moves (`move_failed`), newest first, up to 100:
 * each has its `job` for a retry.
 */
failed: Array<TrackerEvent>, };

/**
 * A write waiting for a person, as the Triage page shows it.
 */
export type TrackerPendingWrite = { 
/**
 * `tw_` and hex.
 */
id: string, connection: string, 
/**
 * `waiting`, `sent`, `dropped` or `failed`.
 */
state: string, 
/**
 * The write, as it will be sent (without the footer).
 */
write: TrackerWrite, 
/**
 * `IDENT-N` of the item it targets, or none for a new item.
 */
target: string | null, 
/**
 * Whose agent, and on which machine.
 */
person: string, machine: string, machine_name: string, 
/**
 * Why it failed, in a sentence.
 */
error: string | null, created_at: number, };

export type TrackerPendingWrites = { project: string, writes: Array<TrackerPendingWrite>, };

/**
 * `PATCH /api/projects/{project}/trackers/{connection}`: which kinds of
 * agent write wait for a person (`write_policy`), what their footer says
 * (`attribution`: `full`, `short` or `none`), the older `agent_writes`
 * (`approve` or `allow`, which sets every kind), and the webhook secret;
 * any of them, the answer is its
 * [`TrackerConnection`]. A webhook secret is sealed like the key and never
 * shown back; an empty one removes it.
 */
export type TrackerSettings = { agent_writes: string | null, write_policy: TrackerWritePolicy | null, attribution: string | null, webhook_secret: string | null, 
/**
 * Whether each open epic has a board that follows it.
 */
epics_as_boards: boolean | null, 
/**
 * Whether a merged PR moves the items it names to Done.
 */
close_on_merge: boolean | null, };

/**
 * A write to a tracker's work item, the same for people and agents. `item`
 * is the mirror's `fi_` id, or `IDENT-N` (the connection's identifier and
 * the item's number). Assignees are not here: a tracker's members aren't
 * Arugula's people.
 */
export type TrackerWrite = { "kind": "create", connection: string | null, tracker: string | null, title: string, body: string | null, state: string | null, module: string | null, parent: string | null, type: string | null, labels: Array<string>, } | { "kind": "comment", item: string, text: string, } | { "kind": "close", item: string, as: TrackerClose, } | { "kind": "reopen", item: string, } | { "kind": "edit", item: string, title: string | null, body: string | null, state: string | null, module: string | null, parent: string | null, type: string | null, labels: Array<string>, labels_remove: Array<string>, };

/**
 * What a write came to: it landed (`sent`, with the item's `fi_` id), or
 * it waits for a person (`waiting`, with its `tw_` id).
 */
export type TrackerWriteDone = { 
/**
 * `sent` or `waiting`.
 */
state: string, 
/**
 * The waiting write's id (`tw_` and hex).
 */
write: string | null, 
/**
 * The mirror row the write reached or made (`fi_` and hex), and its
 * `IDENT-N`.
 */
item: string | null, reference: string | null, 
/**
 * A sentence for whoever asked.
 */
text: string, };

/**
 * What an agent's write to a tracker does, per kind: `allow` sends it at
 * once, `approve` keeps it for a person. An edit that is several kinds goes
 * at once only if every one of them allows.
 */
export type TrackerWritePolicy = { 
/**
 * A new work item, whatever fields it carries.
 */
create: string, comment: string, 
/**
 * An edit of the title or the body.
 */
edit: string, 
/**
 * A close, a reopen, or an edit naming a state.
 */
state: string, 
/**
 * An edit naming a module, parent, type or labels.
 */
fields: string, };

/**
 * One thing in a call's transcript ([`CallTranscript`]).
 */
export type TranscriptItem = { "kind": "line" } & TranscriptLine | { "kind": "paused" } & CallPause | { "kind": "resumed" } & CallPause;

/**
 * A turn on a call ([`TranscriptItem::Line`]).
 */
export type TranscriptLine = { speaker: CallSpeaker, 
/**
 * The name their join was shown by.
 */
name: string, text: string, 
/**
 * When the turn started and ended, in ms since the epoch.
 */
at: number, end: number, };

/**
 * A file of a PR marked viewed (Arugula #1789), at the blob it was.
 */
export type Viewed = { path: string, sha: string, };

/**
 * One watch as a teammate sees it (Arugula #1036): whose agent waits, on
 * what, and until when. The session's name only as its owner's
 * `agent_sessions` setting shows it, asked of its machine (aru-133).
 */
export type WatchShown = { 
/**
 * `wch_…`.
 */
id: string, 
/**
 * The account whose agent made it, and its name as people read it.
 */
owner: string, owner_name: string, 
/**
 * The session's name, when its owner shows it; else none, and it's
 * "their agent".
 */
session?: string, 
/**
 * What it waits for here, in words: "merged", "checks_failed", "a
 * reply from Ada".
 */
waits: string, 
/**
 * When it ends without firing, in ms since the epoch.
 */
expires_ms: number, 
/**
 * Whether it's the reader's own, which they may cancel.
 */
yours: boolean, };

/**
 * The live watches on a PR or a thread, the soonest to expire first.
 */
export type WatchesOn = { watches: Array<WatchShown>, };

/**
 * An agent's ask that its lead answers first (Arugula #1393, #1469): the
 * agent that started the session, live, has until `until` (ms) before the
 * ask reaches its person. Never a question's words.
 */
export type WithLead = { 
/**
 * The lead, as its machine names it: "<session> on <machine>".
 */
name: string, until: number, };

/**
 * What a pane is busy with (M23), for drawing and grouping it without
 * attaching: from the foreground process's command line, else the
 * command the shell integration reported.
 */
export type WorkKind = "shell" | "build" | "test" | "agent" | "server" | "logs" | "editor" | "app" | "pr" | "issue" | "managoat";

/**
 * What a session works on: a project and, maybe, its card.
 */
export type WorkRef = { 
/**
 * `prj_…`.
 */
project: string, 
/**
 * The card: a native issue, `#N` in the project or `iss_…`.
 */
item?: string, };

/**
 * One current record of a kind the declaration names: a decision, a work
 * item, a session.
 */
export type WorkspaceRecord = { 
/**
 * The kind's name (`decision`, `work`).
 */
kind: string, id: string, title: string | null, state: string | null, 
/**
 * A work item: whether nothing blocks it.
 */
ready: boolean | null, blocked_by: Array<string>, 
/**
 * PinState drift and the like.
 */
warnings: Array<string>, valid: boolean, 
/**
 * What a decision answers.
 */
question?: string, 
/**
 * What it constrains, as the record writes it: `member:<name>`,
 * `path:<path>`.
 */
constrains: Array<string>, 
/**
 * The option chosen, and why. None while proposed.
 */
choice?: RecordChoice, 
/**
 * The options turned down, each with why.
 */
rejected: Array<RecordChoice>, 
/**
 * The records this one replaces, and the one that replaced it (chant
 * derives that from the other's link).
 */
supersedes: Array<string>, superseded_by?: string, 
/**
 * Records that fix this one's consequences without replacing it.
 */
remediated_by: Array<string>, 
/**
 * A work item: the decisions it carries out.
 */
implements: Array<string>, 
/**
 * Who decided, and when (a date); who proposed it.
 */
decided_by?: string, decided_on?: string, proposed_by?: string, 
/**
 * What it cites: links, and workspace files pinned by hash.
 */
evidence: Array<RecordEvidence>, 
/**
 * Whether its author's seal verifies: none when nothing here can say
 * (no seal and no signers file).
 */
attested?: boolean, 
/**
 * How far the commit behind it is trusted: `attested`,
 * `attested-unverifiable-here`, `adopted`, `unattested`.
 */
provenance?: string, 
/**
 * The record's file, from the repository root.
 */
path?: string, };

/**
 * An agent run, from `chant workspace runs` (#618). `WorkspaceRun` in
 * TypeScript, which has a `RunRef` already.
 */
export type WorkspaceRun = { 
/**
 * The `Chant-Run` trailer's value.
 */
id: string, 
/**
 * `running` or `ended`.
 */
state: string | null, 
/**
 * The agent session it ran as, and who it worked for.
 */
agent: string | null, by: string | null, started_at: string | null, ended_at: string | null, 
/**
 * How it ended: done, not_done, failed, cancelled.
 */
outcome: string | null, 
/**
 * The work item it worked on.
 */
unit: string | null, 
/**
 * The lease token it worked under.
 */
lease: string | null, 
/**
 * `<kind>/<id>` of each decision it carried out.
 */
decisions: Array<string>, 
/**
 * The Arugula agent pane that ran it (an Arugula run's id names its
 * block: `arugula-<pane>-<ms>`). The client links it while that pane
 * is open.
 */
pane: number | null, };

/**
 * Whether the reader's approval counts toward a PR's merge (Arugula #1789).
 */
export type YourApproval = "counts" | "not_owner" | "given" | "author" | "cant_write" | "unknown";

/**
 * A project a zone read covered (Arugula #1912): its id and name, so each
 * line can say whose it is, and in a digest what runs in its
 * environments.
 */
export type ZoneProject = { 
/**
 * `prj_…`.
 */
id: string, 
/**
 * Its name as people read it.
 */
name: string, 
/**
 * In a digest: what runs in each of its environments now, as
 * [`Digest::live`] says for one project's read.
 */
live?: Array<LiveEnvironment>, };

/** Each operation's method and path (`arugula_proto::op`), by name. */
export const OPS = {
  "access.get": { method: "GET", path: "/api/access" },
  "acl.get": { method: "GET", path: "/api/acl" },
  "acl.set": { method: "POST", path: "/api/acl" },
  "acp_agent.add": { method: "POST", path: "/api/agents/acp" },
  "acp_agent.remove": { method: "DELETE", path: "/api/agents/acp/{name}" },
  "acp_agents.list": { method: "GET", path: "/api/agents/acp" },
  "adapter.install": { method: "POST", path: "/api/agents/adapters/{kind}/install" },
  "adapters.list": { method: "GET", path: "/api/agents/adapters" },
  "agent_can.get": { method: "GET", path: "/api/agent-can" },
  "agents.get": { method: "GET", path: "/api/hosts/self/agents" },
  "agents.refresh": { method: "POST", path: "/api/hosts/self/agents/refresh" },
  "calls.summarise": { method: "POST", path: "/api/calls/summary" },
  "claude_login.cancel": { method: "DELETE", path: "/api/hosted/claude-login" },
  "claude_login.finish": { method: "POST", path: "/api/hosted/claude-login/code" },
  "claude_login.start": { method: "POST", path: "/api/hosted/claude-login" },
  "conversation.continue": { method: "POST", path: "/api/conversations/continue" },
  "conversation.open": { method: "POST", path: "/api/conversations/open" },
  "conversation.session_signal": { method: "POST", path: "/api/conversations/session-signal" },
  "conversations.list": { method: "GET", path: "/api/conversations" },
  "conversations.view": { method: "POST", path: "/api/conversations/view" },
  "doc.asset": { method: "GET", path: "/api/docs/{id}/assets/{name}" },
  "doc.delete": { method: "DELETE", path: "/api/docs/{id}" },
  "doc.move": { method: "POST", path: "/api/docs/{id}/move" },
  "doc.open": { method: "POST", path: "/api/docs/open" },
  "doc.preview": { method: "GET", path: "/api/docs/{id}/preview" },
  "doc.read": { method: "GET", path: "/api/docs/{id}/content" },
  "doc.share": { method: "POST", path: "/api/docs/{id}/share" },
  "doc_link.delete": { method: "DELETE", path: "/api/doc-links/{id}" },
  "doc_link.get": { method: "GET", path: "/api/doc-links/{id}" },
  "docs.list": { method: "GET", path: "/api/docs" },
  "docs.team": { method: "GET", path: "/api/docs/team" },
  "feedback.send": { method: "POST", path: "/api/feedback" },
  "flag.set": { method: "PUT", path: "/api/flags/{name}" },
  "flags.list": { method: "GET", path: "/api/flags" },
  "fs.list": { method: "GET", path: "/api/fs/list" },
  "fs.recent": { method: "GET", path: "/api/fs/recent" },
  "fs.stat": { method: "GET", path: "/api/fs/stat" },
  "guest.mint": { method: "POST", path: "/api/guests" },
  "guest.revoke": { method: "DELETE", path: "/api/guests/{id}" },
  "guests.list": { method: "GET", path: "/api/guests" },
  "host.add": { method: "POST", path: "/api/hosts" },
  "host.get": { method: "GET", path: "/api/host" },
  "host.remove": { method: "DELETE", path: "/api/hosts/{name}" },
  "hosted_setup.get": { method: "GET", path: "/api/hosted/setup" },
  "hosts.list": { method: "GET", path: "/api/hosts" },
  "ide.get": { method: "GET", path: "/api/ide" },
  "ide.mention": { method: "POST", path: "/api/ide/mention" },
  "ide.set": { method: "PUT", path: "/api/ide" },
  "invite.send": { method: "POST", path: "/api/invite" },
  "link.mint": { method: "POST", path: "/api/links" },
  "link.revoke": { method: "DELETE", path: "/api/links/{id}" },
  "links.list": { method: "GET", path: "/api/links" },
  "machine.reset": { method: "POST", path: "/api/machines/{id}/reset" },
  "machines.list": { method: "GET", path: "/api/machines" },
  "mcp_token.mint": { method: "POST", path: "/api/mcp/tokens" },
  "mcp_token.revoke": { method: "DELETE", path: "/api/mcp/tokens/{name}" },
  "mcp_tokens.list": { method: "GET", path: "/api/mcp/tokens" },
  "notify.get": { method: "GET", path: "/api/notify" },
  "notify.set": { method: "POST", path: "/api/notify" },
  "nvim_block.open": { method: "POST", path: "/api/panes/{id}/nvim-block" },
  "nvim_block.theme": { method: "POST", path: "/api/nvim/theme" },
  "nvim_plugin.get": { method: "GET", path: "/api/nvim-plugin" },
  "nvim_plugin.install": { method: "POST", path: "/api/panes/{id}/nvim-plugin" },
  "nvim_plugin.remove": { method: "DELETE", path: "/api/nvim-plugin" },
  "pane.ask": { method: "POST", path: "/api/panes/{id}/ask" },
  "pane.ask_withdraw": { method: "POST", path: "/api/panes/{id}/ask/withdraw" },
  "pane.attention": { method: "POST", path: "/api/panes/{id}/attention" },
  "pane.cd": { method: "POST", path: "/api/panes/{id}/cd" },
  "pane.close": { method: "POST", path: "/api/panes/{id}/close" },
  "pane.conversation": { method: "GET", path: "/api/panes/{id}/conversation" },
  "pane.detection": { method: "GET", path: "/api/panes/{id}/detection" },
  "pane.diff": { method: "GET", path: "/api/panes/{id}/diff" },
  "pane.drivers": { method: "GET", path: "/api/panes/{id}/drivers" },
  "pane.followup": { method: "POST", path: "/api/panes/{id}/followup" },
  "pane.followup_ack": { method: "POST", path: "/api/panes/{id}/followup-ack" },
  "pane.inbox": { method: "POST", path: "/api/panes/{id}/inbox" },
  "pane.keys": { method: "POST", path: "/api/panes/{id}/keys" },
  "pane.mentions": { method: "POST", path: "/api/panes/{id}/mentions" },
  "pane.mouse": { method: "POST", path: "/api/panes/{id}/mouse" },
  "pane.nvim_help": { method: "POST", path: "/api/panes/{id}/nvim/help" },
  "pane.nvim_open": { method: "POST", path: "/api/panes/{id}/nvim" },
  "pane.permit": { method: "POST", path: "/api/panes/{id}/permit" },
  "pane.ports": { method: "GET", path: "/api/panes/{id}/ports" },
  "pane.process": { method: "GET", path: "/api/panes/{id}/process" },
  "pane.prompt": { method: "POST", path: "/api/panes/{id}/prompt" },
  "pane.restart_agent": { method: "POST", path: "/api/panes/{id}/restart-agent" },
  "pane.send": { method: "POST", path: "/api/panes/{id}/send" },
  "pane.session_signal": { method: "POST", path: "/api/panes/{id}/session-signal" },
  "pane.wait": { method: "GET", path: "/api/panes/{id}/wait" },
  "panes.list": { method: "GET", path: "/api/panes" },
  "push.key": { method: "GET", path: "/api/push/key" },
  "push.subscribe": { method: "POST", path: "/api/push/subscribe" },
  "push.test": { method: "POST", path: "/api/push/test" },
  "remote_sessions.list": { method: "GET", path: "/api/remote-sessions" },
  "rule.forget": { method: "DELETE", path: "/api/rules/{index}" },
  "rules.forget_all": { method: "DELETE", path: "/api/rules" },
  "rules.list": { method: "GET", path: "/api/rules" },
  "sandboxes.list": { method: "GET", path: "/api/sandboxes" },
  "setup.agent": { method: "POST", path: "/api/setup/agents/{kind}" },
  "setup.claude": { method: "POST", path: "/api/setup/claude" },
  "setup.control": { method: "POST", path: "/api/setup/control" },
  "setup.get": { method: "GET", path: "/api/setup" },
  "setup.hooks": { method: "POST", path: "/api/setup/hooks" },
  "setup.tailscale": { method: "POST", path: "/api/setup/tailscale" },
  "share.mint": { method: "POST", path: "/api/shares" },
  "share.revoke": { method: "DELETE", path: "/api/shares/{id}" },
  "shares.list": { method: "GET", path: "/api/shares" },
  "sharing.get": { method: "GET", path: "/api/sharing" },
  "sharing.set": { method: "PUT", path: "/api/sharing" },
  "shell_env.get": { method: "GET", path: "/api/hosts/self/shell-env" },
  "shell_env.refresh": { method: "POST", path: "/api/hosts/self/shell-env/refresh" },
  "signin_link.get": { method: "GET", path: "/api/signin-link" },
  "studio.apps": { method: "GET", path: "/api/studio/apps" },
  "studio.follow": { method: "PUT", path: "/api/studio/followers/{app}" },
  "studio.get": { method: "GET", path: "/api/studio" },
  "studio.login": { method: "POST", path: "/api/studio" },
  "studio.logout": { method: "DELETE", path: "/api/studio" },
  "studio.unfollow": { method: "DELETE", path: "/api/studio/followers/{app}" },
  "team_pins.get": { method: "GET", path: "/api/team-pins" },
  "team_pins.set": { method: "POST", path: "/api/team-pins" },
  "telemetry.get": { method: "GET", path: "/api/telemetry" },
  "telemetry.note": { method: "POST", path: "/api/telemetry/note" },
  "telemetry.set": { method: "PUT", path: "/api/telemetry" },
} as const;

export type OpName = keyof typeof OPS;

/** The Labs flags (`arugula_proto::flags::FLAGS`), in order. */
export const FLAGS = [
  { name: "sandbox-providers", title: "External sandbox providers", about: "VM tabs and panes, machines and the sandboxes page, from your own sandbox provider. Cloud workspaces don't need it.", default: false, local_only: false },
  { name: "studio", title: "Studio apps", about: "Studio app blocks. Needs a linked studio.", default: false, local_only: false },
  { name: "chant-workspaces", title: "Chant workspaces", about: "Chant workspace blocks: a workspace's members, relationships and gates.", default: false, local_only: false },
  { name: "agent-delegation", title: "Local agent delegation", about: "Agent recipes, offering them from this machine, your team's agent catalog and tasks between machines.", default: false, local_only: true },
  { name: "call-transcriber", title: "Call transcriber", about: "Transcribe the voice calls you join, on this machine, with local Whisper. Needs uv; the first call downloads the model.", default: false, local_only: true },
] as const;

/** Renamed Labs flags (`arugula_proto::flags::ALIASES`, aru-117): the old
 * name, then the new. A daemon from before the rename reports the old. */
export const FLAG_ALIASES = [
  ["vms", "sandbox-providers"],
  ["workspaces", "chant-workspaces"],
  ["agents", "agent-delegation"],
] as const;

/** What each block type is (`arugula_proto::block_kind::KINDS`): its word, its glyph,
 * how the fleet groups it, its Labs flag, and the pane a place shows it in. */
export const KINDS = {
  "terminal": { word: "shell", glyph: "terminal", work: "shell", view: false, closes_with_agent: false, only_shown: false, flag: null, place: "terminal" },
  "browser": { word: "web", glyph: "browser", work: "server", view: true, closes_with_agent: false, only_shown: false, flag: null, place: "preview" },
  "agent": { word: "agent", glyph: "agent", work: "agent", view: false, closes_with_agent: false, only_shown: true, flag: null, place: "prompt" },
  "editor": { word: "editor", glyph: "editor", work: "shell", view: false, closes_with_agent: false, only_shown: false, flag: null, place: null },
  "diff": { word: "changes", glyph: "diff", work: "shell", view: true, closes_with_agent: true, only_shown: false, flag: null, place: "block" },
  "file": { word: "file", glyph: "file", work: "shell", view: true, closes_with_agent: true, only_shown: false, flag: null, place: "block" },
  "remote": { word: "remote", glyph: "remote", work: "shell", view: false, closes_with_agent: false, only_shown: false, flag: null, place: null },
  "workspace": { word: "workspace", glyph: "workspace", work: "shell", view: true, closes_with_agent: false, only_shown: false, flag: "chant-workspaces", place: null },
  "app": { word: "app", glyph: "app", work: "app", view: false, closes_with_agent: false, only_shown: false, flag: "studio", place: null },
  "forge": { word: "forge", glyph: "pr", work: "pr", view: true, closes_with_agent: true, only_shown: false, flag: null, place: "block" },
  "invite": { word: "invite", glyph: "invite", work: "shell", view: false, closes_with_agent: false, only_shown: false, flag: null, place: null },
  "agents": { word: "agents", glyph: "agents", work: "shell", view: true, closes_with_agent: false, only_shown: false, flag: "agent-delegation", place: null },
  "doc": { word: "doc", glyph: "doc", work: "shell", view: true, closes_with_agent: true, only_shown: true, flag: null, place: "doc" },
  "chat": { word: "chat", glyph: "chat", work: "shell", view: false, closes_with_agent: false, only_shown: true, flag: null, place: "prompt" },
  "team_chat": { word: "chat", glyph: "team_chat", work: "shell", view: true, closes_with_agent: false, only_shown: false, flag: null, place: "room" },
  "board": { word: "board", glyph: "board", work: "shell", view: true, closes_with_agent: false, only_shown: true, flag: null, place: "block" },
  "embed": { word: "embed", glyph: "embed", work: "shell", view: true, closes_with_agent: false, only_shown: false, flag: null, place: "block" },
} as const satisfies Record<BlockType, { word: string; glyph: string; work: WorkKind; view: boolean; closes_with_agent: boolean; only_shown: boolean; flag: string | null; place: LayoutPaneKind | null }>;

/** What each character template is (`arugula_proto::characters`): its title, its
 * `@handle`, what it does, who may own one, what a machine needs to run it, its voice, and the grants it needs (Arugula #2189). */
export const CHARACTERS = {
  "cos": { title: "Chief of staff", handle: "cos", about: "Watches the project and tells you what matters.", owner: ["person"], speaks_for_owner: true, features: ["chief_of_staff"], voice: "kokoro:af_heart", grants: { project: ["threads.read", "threads.post", "issues.write", "docs.write", "boards.read", "boards.write"], dms: ["threads.read", "threads.post"] } },
  "lead": { title: "Board lead", handle: "lead", about: "Leads one of your boards, and answers for it on a call.", owner: ["person"], speaks_for_owner: false, features: [], voice: "kokoro:am_michael", grants: { project: [], dms: [] } },
} as const satisfies Record<string, { title: string; handle: string; about: string; owner: readonly ("person" | "team")[]; speaks_for_owner: boolean; features: readonly string[]; voice: string; grants: { project: readonly string[]; dms: readonly string[] } }>;

/** The voices an owner picks a character's from (`arugula_proto::characters::KOKORO_VOICES`, Arugula #2008): each id, and how it reads. */
export const VOICES = [
  { id: "kokoro:af_alloy", label: "Alloy · American, female" },
  { id: "kokoro:af_aoede", label: "Aoede · American, female" },
  { id: "kokoro:af_bella", label: "Bella · American, female" },
  { id: "kokoro:af_heart", label: "Heart · American, female" },
  { id: "kokoro:af_jessica", label: "Jessica · American, female" },
  { id: "kokoro:af_kore", label: "Kore · American, female" },
  { id: "kokoro:af_nicole", label: "Nicole · American, female" },
  { id: "kokoro:af_nova", label: "Nova · American, female" },
  { id: "kokoro:af_river", label: "River · American, female" },
  { id: "kokoro:af_sarah", label: "Sarah · American, female" },
  { id: "kokoro:af_sky", label: "Sky · American, female" },
  { id: "kokoro:am_adam", label: "Adam · American, male" },
  { id: "kokoro:am_echo", label: "Echo · American, male" },
  { id: "kokoro:am_eric", label: "Eric · American, male" },
  { id: "kokoro:am_fenrir", label: "Fenrir · American, male" },
  { id: "kokoro:am_liam", label: "Liam · American, male" },
  { id: "kokoro:am_michael", label: "Michael · American, male" },
  { id: "kokoro:am_onyx", label: "Onyx · American, male" },
  { id: "kokoro:am_puck", label: "Puck · American, male" },
  { id: "kokoro:am_santa", label: "Santa · American, male" },
  { id: "kokoro:bf_alice", label: "Alice · British, female" },
  { id: "kokoro:bf_emma", label: "Emma · British, female" },
  { id: "kokoro:bf_isabella", label: "Isabella · British, female" },
  { id: "kokoro:bf_lily", label: "Lily · British, female" },
  { id: "kokoro:bm_daniel", label: "Daniel · British, male" },
  { id: "kokoro:bm_fable", label: "Fable · British, male" },
  { id: "kokoro:bm_george", label: "George · British, male" },
  { id: "kokoro:bm_lewis", label: "Lewis · British, male" },
] as const satisfies readonly { id: string; label: string }[];

/** Each typed block type's config, state and calls (`arugula_proto::block_wire`), by
 * its wire name. */
export type BlockWire = {
  "board": { config: BoardConfig; state: BoardState; call: BoardCall };
  "file": { config: FileConfig; state: FileState; call: FileCall };
  "embed": { config: EmbedConfig; state: EmbedState; call: EmbedCall };
};
