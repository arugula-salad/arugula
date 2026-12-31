//! What MCP's server's own tools answer with (#448): one type per result,
//! serialized to the JSON agents see. `done` adds the `summary` sentence.
//! The results the base's operations and the other feature crates answer
//! with too are the base's `mcp::results` (#232).
//!
//! They live here, not in proto, because only agents read them: no Rust or
//! TypeScript client deserializes them, so they derive `Serialize`, and
//! `JsonSchema` where a tool lists them as its `outputSchema` (#580: the
//! tools that always answer with one of them; see `output_schema`).
//! Where a result is an API type already (`PromptResult`,
//! `ForgeWant`, `Draft`, `Ask`, `AppInfo`…) it is that type, so the tool and
//! the API can't drift. The JSON of each is what the old `json!` literal
//! wrote: a field is skipped only where the old code left the key out, and an
//! absent value is `null`, as before. Each is tested against that literal.
//!
//! A few fields stay `serde_json::Value`: what a block's untyped state or a
//! device handed back (`DiffFile`, `Member`, `DeviceCalled::result`), which
//! the tool passes through.

use arugula_proto::{
    Attention, PaneId,
    api::HistoryKind,
    ask::Ask,
    forge::{Draft, ForgeWant},
};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

use crate::mcp::results::{CloudReach, ForgeSignIn, PaneEntry, RunsReach, ThreadsReach, TrackersReach};

/// Only the pane: closed, answered, or sent a prompt.
#[derive(Debug, Serialize, JsonSchema)]
pub struct PaneOnly {
    pub pane: PaneId,
}

/// A file pasted into a terminal (`attach` pastes only on Unix).
#[cfg(unix)]
#[derive(Debug, Serialize)]
pub struct Pasted {
    pub pane: PaneId,
    pub path: String,
}

/// Keys typed into a terminal: where its output from here starts.
#[derive(Debug, Serialize)]
pub struct Typed {
    pub pane: PaneId,
    pub next_offset: u64,
}

/// A prompt sent to an app block's agent.
#[derive(Debug, Serialize)]
pub struct Prompted {
    pub pane: PaneId,
    pub tab: String,
    /// The app's own answer (`out["chat"]`, `out["position"]`).
    pub chat: Value,
    pub position: Value,
}

/// A command's pane, by what it's doing (`state`).
#[derive(Debug, Serialize, JsonSchema)]
#[serde(tag = "state")]
pub enum RunState {
    #[serde(rename = "started")]
    Started { pane: PaneId },
    #[serde(rename = "still running")]
    StillRunning { pane: PaneId, command: Option<String>, next_offset: u64, last_lines: String },
    #[serde(rename = "done")]
    Done {
        pane: PaneId,
        command: Option<String>,
        exit: Option<i32>,
        output_offset: u64,
        next_offset: u64,
        last_lines: String,
    },
    #[serde(rename = "exited")]
    Exited { pane: PaneId, exit: Option<i32>, last_lines: String },
    #[serde(rename = "matched")]
    Matched {
        pane: PaneId,
        #[serde(rename = "match")]
        matched: String,
        offset: u64,
        next_offset: u64,
    },
}

/// `wait` until idle or needs_input: where the agent got (its `state` is the
/// attention itself, so it isn't a [`RunState`]).
#[derive(Debug, Serialize)]
pub struct Attended {
    pub pane: PaneId,
    pub state: Attention,
    pub ask: Option<Box<Ask>>,
    /// An agent block's finished turn: what it said and left (AR-1, #1475).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub turn: Option<arugula_proto::api::TurnResult>,
}

/// The command `read_output` was asked about (`last_command`).
#[derive(Debug, Serialize)]
pub struct OutputCommand {
    pub text: Option<String>,
    pub exit: Option<i32>,
    pub running: bool,
}

/// A page of a terminal's output.
#[derive(Debug, Serialize)]
pub struct Output {
    pub pane: PaneId,
    pub offset: u64,
    pub next_offset: u64,
    pub more: bool,
    pub command: Option<OutputCommand>,
    pub text: String,
}

/// A page of a block's text (an agent's transcript), paged by character.
#[derive(Debug, Serialize)]
pub struct Page {
    pub pane: PaneId,
    pub offset: usize,
    pub next_offset: usize,
    pub more: bool,
    pub text: String,
}

/// A page of an agent block's messages, paged by message.
#[derive(Debug, Serialize)]
pub struct Messages {
    pub pane: PaneId,
    pub offset: usize,
    pub next_offset: usize,
    pub total: usize,
    pub more: bool,
    pub text: String,
}

/// A pane's screen.
#[derive(Debug, Serialize)]
pub struct Screen {
    pub pane: PaneId,
    pub text: String,
}

/// `wait` on pull requests: the ones that met what's waited for (`state`
/// `met`), or every one's state as it stands (`still running`).
#[derive(Debug, Serialize)]
pub struct PrsWaited {
    pub state: &'static str,
    /// The `OWNER/REPO#N` of each that met it.
    pub met: Vec<String>,
    pub prs: Vec<crate::forge_wait::PrVerdict>,
}

/// The `arugula://block/N` resource: the pane, and the block's state.
#[derive(Debug, Serialize)]
pub struct BlockResource {
    pub pane: PaneEntry,
    pub state: Value,
}

/// One command in `history`.
#[derive(Debug, Serialize)]
pub struct CommandEntry {
    pub pane: PaneId,
    pub open: bool,
    pub command: Option<String>,
    pub cwd: Option<String>,
    pub exit: Option<i32>,
    pub started_ms: u64,
    pub started: String,
    pub seconds: Option<u64>,
    pub by: Option<String>,
    pub kind: HistoryKind,
    pub output_offset: u64,
}

/// `history`.
#[derive(Debug, Serialize)]
pub struct Commands {
    pub commands: Vec<CommandEntry>,
    pub total: usize,
}

/// One line in `history` kind output.
#[derive(Debug, Serialize)]
pub struct Hit {
    pub pane: PaneId,
    pub open: bool,
    pub offset: u64,
    pub command: Option<String>,
    pub line: String,
    /// A line of a Doc in the library (doc list has them): the Doc's id.
    /// `pane` is the block that shows it, or 0.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub doc: Option<String>,
}

/// `history` kind output.
#[derive(Debug, Serialize)]
pub struct Hits {
    pub hits: Vec<Hit>,
}

/// A browser block on a port.
#[derive(Debug, Serialize)]
pub struct PortOpened {
    pub block: PaneId,
    pub port: u16,
}

/// A block opened, with nothing more to say: a file, a started agent.
#[derive(Debug, Serialize, JsonSchema)]
pub struct BlockOnly {
    pub block: PaneId,
}

/// A started agent block, and, when it was started on an issue, what became
/// of its row (#372). Without an issue it is [`BlockOnly`]. A board's issue
/// agent on a Cloud workspace is an agent session, not a block (Arugula
/// #1878): no `block`, and `agent_session` instead.
#[derive(Debug, Serialize, JsonSchema)]
pub struct StartedAgent {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub block: Option<PaneId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issue: Option<StartedOn>,
    /// A chief of staff (`recipe` chief-of-staff): whether it leads the
    /// staff room.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chief_of_staff: Option<StartedChief>,
    /// The MCP servers it was started with and the grants this machine
    /// holds for its project (Arugula #836).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mcp: Option<StartedMcp>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent_session: Option<StartedSession>,
}

/// A board's issue agent started as an agent session on a Cloud workspace
/// (Arugula #1804, #1878): its `ses_…` (none: it didn't start, and `said`
/// says why), the Cloud workspace's name, the row it's on (`board`, `issue`), the
/// issue's thread (`room`), and how to follow it (`follow`).
#[derive(Debug, Serialize, JsonSchema)]
pub struct StartedSession {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    pub cloud_workspace: String,
    pub board: String,
    pub issue: String,
    pub room: String,
    pub said: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub follow: Option<String>,
}

/// A chief of staff just started (Arugula #1338): its project, the name of
/// its session, and whether that session leads the person's staff room in
/// the project, said.
#[derive(Debug, Serialize, JsonSchema)]
pub struct StartedChief {
    /// Its character's `chr_…` (Arugula #1907), when Arugula cloud gave its
    /// row.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub character: Option<String>,
    pub project: String,
    pub session: String,
    pub lead: bool,
    pub said: String,
    /// Why it doesn't lead, when it doesn't (Arugula #2426): control's
    /// refusal, for the tab to say once nothing leads.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lead_why: Option<String>,
    /// The session that led the staff room before (Arugula #1340), and what
    /// became of it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub moved_from: Option<MovedFrom>,
    /// Agent blocks on this machine closed once it started (Arugula #1340,
    /// #1501): the one that led, and any other going by this one's name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub closed: Vec<PaneId>,
    /// The grants its template needs that this machine doesn't hold
    /// (Arugula #2168): only its person gives them, on the chief of
    /// staff's tab. Empty when it has them all, or control couldn't say.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing_grants: Vec<MissingGrant>,
}

/// A grant a character needs and its machine doesn't hold: a power, over
/// `project` (`id` its id) or `account` (its person's DMs), and the
/// scope's name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct MissingGrant {
    pub power: String,
    pub scope: String,
    /// The project's id; empty for the DMs.
    pub id: String,
    pub name: String,
}

/// The chief of staff a new one took over from (Arugula #1340): its
/// machine's name (empty for a hosted session or this machine), its session,
/// and `how` it stood down: `told` (a block on another machine, to hand over
/// its place in the log in staff), `not_told`, `stopped` (a hosted session),
/// `not_stopped`, or `here` (this machine's: its block is closed, and its
/// notes Doc is the new one's); said.
#[derive(Debug, Serialize, JsonSchema)]
pub struct MovedFrom {
    pub machine_name: String,
    pub session: String,
    pub how: String,
    pub said: String,
}

/// What a started agent can reach: its MCP servers by name, whether
/// Arugula's own is one, and the powers this machine's grants give over
/// projects (issues, boards, trackers, threads; never a value or a key).
#[derive(Debug, Serialize, JsonSchema)]
pub struct StartedMcp {
    pub servers: Vec<String>,
    pub arugula: bool,
    /// Why not, when Arugula's MCP isn't given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// `project: power, power` lines; empty when there is no control or no grant.
    pub grants: Vec<String>,
    /// Why `grants` is empty or partial, when control couldn't say.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grants_note: Option<String>,
}

/// The issue a block was started on, the boards whose row it is attached
/// to (none when it wasn't attached), and a sentence saying why not.
#[derive(Debug, Serialize, JsonSchema)]
pub struct StartedOn {
    pub issue: String,
    pub boards: Vec<StartedBoard>,
    pub said: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct StartedBoard {
    pub board: String,
    pub title: String,
    pub row: String,
}

/// A file of a diff block. The fields are the block's own, passed through.
#[derive(Debug, Serialize)]
pub struct DiffFile {
    pub path: Value,
    pub old: Value,
    pub status: Value,
    pub add: Value,
    pub del: Value,
    pub binary: Value,
    pub big: Value,
}

/// A diff block opened.
#[derive(Debug, Serialize)]
pub struct DiffOpened {
    pub block: PaneId,
    pub repo: Value,
    pub files: Vec<DiffFile>,
}

/// A member of a workspace block. The fields are the block's own.
#[derive(Debug, Serialize)]
pub struct Member {
    pub name: Value,
    pub dir: Value,
    pub kind: Value,
    pub errors: Value,
    pub gates: Value,
}

/// A workspace block opened.
#[derive(Debug, Serialize)]
pub struct WorkspaceOpened {
    pub block: PaneId,
    pub root: Value,
    pub members: Vec<Member>,
    pub gates: Value,
}

/// A new issue drafted in a forge block, waiting for the user.
#[derive(Debug, Serialize)]
pub struct ForgeDrafted {
    pub block: PaneId,
    pub status: &'static str,
    pub text: String,
}

/// A PR or issue block opened.
#[derive(Debug, Serialize)]
pub struct ForgeOpened {
    pub block: PaneId,
    pub text: String,
    pub wants: Vec<ForgeWant>,
}

/// `capabilities` (#229): what this daemon offers the agent asking.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Capabilities {
    /// arugulad's version.
    pub version: String,
    /// The Labs flags on here (Developer settings): what a stranger's
    /// machine doesn't have.
    pub flags: Vec<String>,
    /// The blocks you can put in front of the user here, and the call that
    /// opens each.
    pub blocks: Vec<BlockOffer>,
    /// The tools listed for you.
    pub tools: Vec<String>,
    /// A line for each tool (or `show` kind) the daemon offers that you
    /// can't use yet, and why; left out when every one works.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_status: Vec<ToolStatus>,
    /// The forges PR and issue blocks reach, and whether the user is
    /// signed in to each here (what they send from a `draft` goes with
    /// that login).
    pub forges: Vec<ForgeSignIn>,
    /// Whether Claude Code's hooks are live in your pane.
    pub hooks: HooksLive,
    /// This machine's standing with Arugula control, and its teams.
    pub control: ControlJoined,
}

/// A tool (`board_read`) or a kind of one (`show {kind: board}`) that isn't
/// usable in this session (#370).
#[derive(Debug, Serialize, JsonSchema)]
pub struct ToolStatus {
    pub tool: String,
    pub status: ToolState,
    /// Why, and what to do.
    pub note: String,
}

/// Why a tool isn't usable yet. (`loaded` is every tool not listed here.)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ToolState {
    /// Allowed now, but not in the list this session got: a flag came on
    /// after it started.
    Reconnect,
    /// Needs a grant over a project that this machine's owner hasn't given.
    NotGranted,
    /// Needs a grant, and Arugula control didn't answer whether this
    /// machine has it: try again shortly.
    Unreachable,
}

/// One kind of block.
#[derive(Debug, Serialize, JsonSchema)]
pub struct BlockOffer {
    pub kind: String,
    /// The call that opens one (`show {kind: "port"}`, `run`).
    pub open: String,
    pub about: String,
}

/// Claude Code's hooks in the caller's pane.
#[derive(Debug, Serialize, JsonSchema)]
pub struct HooksLive {
    /// The pane asked about: yours (`None`: Arugula doesn't know it).
    pub pane: Option<PaneId>,
    /// Whether they reach Arugula from it (`None`: can't tell, or they
    /// don't apply).
    pub live: Option<bool>,
    /// How long ago the last hook arrived from it, in seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heard_secs_ago: Option<u64>,
    /// Its `arugula inbox` hook waits for a follow-up now.
    pub inbox: bool,
    pub note: String,
}

/// Arugula control, as this machine knows it.
#[derive(Debug, Serialize, JsonSchema)]
pub struct ControlJoined {
    /// `not_joined`, `joined` or `dropped`.
    pub state: String,
    /// `account` or `team`: whose machine it is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// The account's login, or the team's name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Reachable through control now.
    pub connected: bool,
    /// The teams whose rosters this machine holds (its own, on a team's
    /// machine, and those shared with it), by name.
    pub teams: Vec<String>,
    /// Whether you can drive the user's Cloud workspaces from here.
    pub cloud: CloudReach,
    /// Whether you can read and post in the user's conversations from here
    /// (M198).
    pub threads: ThreadsReach,
    /// Whether you can start and read runs on the user's projects from
    /// here (M216).
    pub runs: RunsReach,
    /// Whether you can write to a project's connected Plane project from
    /// here (#359).
    pub trackers: TrackersReach,
}

/// `read_forge`.
#[derive(Debug, Serialize, JsonSchema)]
pub struct ForgeRead {
    /// The block read; none for a native issue.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub block: Option<PaneId>,
    pub text: String,
    pub wants: Vec<ForgeWant>,
    pub drafts: Vec<Draft>,
    pub error: Option<String>,
    /// On a repo linked in Arugula control (M169): the platform's item,
    /// its events and its waiting drafts, as forge_read's pr or issue.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub platform: Option<serde_json::Value>,
    /// A native issue in Arugula control (M200): it, its timeline and its
    /// newest comments.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub native: Option<serde_json::Value>,
}

/// `prompt_agent`: what prompting came to, with the pane.
#[derive(Debug, Serialize)]
pub struct PromptedAgent {
    #[serde(flatten)]
    pub result: arugula_proto::api::PromptResult,
    pub pane: PaneId,
}

/// `read_file`.
#[derive(Debug, Serialize, JsonSchema)]
pub struct FileRead {
    pub path: String,
    pub size: u64,
    pub offset: u64,
    pub next_offset: u64,
    pub more: bool,
    pub text: String,
}

/// `list` kind devices. Each is `hand.rs`'s own object, passed through.
#[derive(Debug, Serialize)]
pub struct Devices {
    pub devices: Vec<Value>,
}

/// `device_call`. `result` is whatever the device answered.
#[derive(Debug, Serialize, JsonSchema)]
pub struct DeviceCalled {
    pub device: String,
    pub name: String,
    pub result: Value,
    pub woke_ms: Option<u64>,
    pub answer_ms: u64,
}

#[cfg(test)]
mod tests {
    use arugula_proto::BlockType;
    use serde_json::json;

    use super::*;
    use crate::mcp::tools::output_schema;

    fn same(got: impl Serialize, want: Value) {
        assert_eq!(serde_json::to_value(got).unwrap(), want);
    }

    /// The same, and the JSON fits the `outputSchema` of the tool that
    /// answers with it, `summary` added as `done` does (#580): a client may
    /// check `structuredContent` against the schema.
    fn shaped<T: Serialize + JsonSchema + 'static>(got: T, want: Value) {
        let mut sent = serde_json::to_value(&got).unwrap();
        assert_eq!(sent, want);
        sent["summary"] = Value::String("said".into());
        let schema = Value::Object((*output_schema::<T>()).clone());
        if let Err(e) = arugula_testkit::schema::conforms(&sent, &schema) {
            panic!("{sent} doesn't fit its schema: {e}\n{schema:#}");
        }
    }

    #[test]
    fn a_pane_alone_and_the_small_ones() {
        shaped(PaneOnly { pane: 7 }, json!({ "pane": 7 }));
        #[cfg(unix)]
        same(Pasted { pane: 7, path: "/tmp/a.png".into() }, json!({ "pane": 7, "path": "/tmp/a.png" }));
        same(Typed { pane: 7, next_offset: 120 }, json!({ "pane": 7, "next_offset": 120 }));
        same(
            Prompted { pane: 7, tab: "its tab".into(), chat: json!("c1"), position: Value::Null },
            json!({ "pane": 7, "tab": "its tab", "chat": "c1", "position": null }),
        );
        shaped(BlockOnly { block: 9 }, json!({ "block": 9 }));
        shaped(
            StartedAgent { block: Some(9), issue: None, chief_of_staff: None, mcp: None, agent_session: None },
            json!({ "block": 9 }),
        );
        same(PortOpened { block: 9, port: 3000 }, json!({ "block": 9, "port": 3000 }));
        same(Screen { pane: 7, text: "hi".into() }, json!({ "pane": 7, "text": "hi" }));
        shaped(
            FileRead { path: "/a".into(), size: 10, offset: 0, next_offset: 10, more: false, text: "x".into() },
            json!({ "path": "/a", "size": 10, "offset": 0, "next_offset": 10, "more": false, "text": "x" }),
        );
        same(
            Page { pane: 7, offset: 0, next_offset: 5, more: true, text: "x".into() },
            json!({ "pane": 7, "offset": 0, "next_offset": 5, "more": true, "text": "x" }),
        );
    }

    #[test]
    fn the_states_of_a_command() {
        shaped(RunState::Started { pane: 7 }, json!({ "pane": 7, "state": "started" }));
        shaped(
            RunState::StillRunning { pane: 7, command: None, next_offset: 9, last_lines: String::new() },
            json!({ "pane": 7, "state": "still running", "command": null, "next_offset": 9, "last_lines": "" }),
        );
        shaped(
            RunState::StillRunning { pane: 7, command: Some("make".into()), next_offset: 9, last_lines: "x".into() },
            json!({ "pane": 7, "state": "still running", "command": "make", "next_offset": 9, "last_lines": "x" }),
        );
        shaped(
            RunState::Done {
                pane: 7,
                command: None,
                exit: None,
                output_offset: 1,
                next_offset: 2,
                last_lines: "l".into(),
            },
            json!({ "pane": 7, "state": "done", "command": null, "exit": null, "output_offset": 1,
                "next_offset": 2, "last_lines": "l" }),
        );
        shaped(
            RunState::Done {
                pane: 7,
                command: Some("ls".into()),
                exit: Some(2),
                output_offset: 1,
                next_offset: 2,
                last_lines: "l".into(),
            },
            json!({ "pane": 7, "state": "done", "command": "ls", "exit": 2, "output_offset": 1,
                "next_offset": 2, "last_lines": "l" }),
        );
        shaped(
            RunState::Exited { pane: 7, exit: None, last_lines: "bye".into() },
            json!({ "pane": 7, "state": "exited", "exit": null, "last_lines": "bye" }),
        );
        shaped(
            RunState::Matched { pane: 7, matched: "ready".into(), offset: 3, next_offset: 8 },
            json!({ "pane": 7, "state": "matched", "match": "ready", "offset": 3, "next_offset": 8 }),
        );
        same(
            Attended { pane: 7, state: Attention::Done, ask: None, turn: None },
            json!({ "pane": 7, "state": Attention::Done, "ask": null }),
        );
    }

    #[test]
    fn output_with_and_without_its_command() {
        same(
            Output { pane: 7, offset: 0, next_offset: 4, more: false, command: None, text: "abc\n".into() },
            json!({ "pane": 7, "offset": 0, "next_offset": 4, "more": false, "command": null, "text": "abc\n" }),
        );
        same(
            Output {
                pane: 7,
                offset: 0,
                next_offset: 4,
                more: true,
                command: Some(OutputCommand { text: Some("ls".into()), exit: None, running: true }),
                text: String::new(),
            },
            json!({ "pane": 7, "offset": 0, "next_offset": 4, "more": true,
                "command": { "text": "ls", "exit": null, "running": true }, "text": "" }),
        );
    }

    #[test]
    fn a_block_resource_is_its_pane_and_state() {
        let pane = PaneEntry {
            pane: 3,
            kind: BlockType::Terminal,
            session: "main".into(),
            tab: 1,
            tab_name: None,
            machine: None,
            cwd: None,
            command: None,
            title: None,
            running: false,
            attention: Attention::Done,
            why: None,
            current: None,
            last: None,
            started_by: None,
            opened_by: None,
            worktree: None,
            project: None,
            card: None,
            you: None,
        };
        let want = serde_json::to_value(&pane).unwrap();
        same(BlockResource { pane, state: Value::Null }, json!({ "pane": want, "state": null }));
    }

    #[test]
    fn history_and_search_rows() {
        same(
            Commands {
                commands: vec![CommandEntry {
                    pane: 2,
                    open: true,
                    command: None,
                    cwd: None,
                    exit: None,
                    started_ms: 5,
                    started: "1m ago".into(),
                    seconds: None,
                    by: None,
                    kind: HistoryKind::Command,
                    output_offset: 0,
                }],
                total: 1,
            },
            json!({ "commands": [{ "pane": 2, "open": true, "command": null, "cwd": null, "exit": null,
                "started_ms": 5, "started": "1m ago", "seconds": null, "by": null, "kind": "command",
                "output_offset": 0 }], "total": 1 }),
        );
        same(
            Hits {
                hits: vec![Hit {
                    pane: 2,
                    open: false,
                    offset: 4,
                    command: Some("ls".into()),
                    line: "l".into(),
                    doc: None,
                }],
            },
            json!({ "hits": [{ "pane": 2, "open": false, "offset": 4, "command": "ls",
                "line": "l" }] }),
        );
    }

    #[test]
    fn blocks_that_were_opened() {
        same(
            DiffOpened {
                block: 4,
                repo: json!("/r"),
                files: vec![DiffFile {
                    path: json!("a"),
                    old: Value::Null,
                    status: json!("M"),
                    add: json!(1),
                    del: json!(2),
                    binary: json!(false),
                    big: json!(false),
                }],
            },
            json!({ "block": 4, "repo": "/r", "files": [{ "path": "a", "old": null, "status": "M", "add": 1,
                "del": 2, "binary": false, "big": false }] }),
        );
        same(
            WorkspaceOpened {
                block: 4,
                root: json!("/w"),
                members: vec![Member {
                    name: json!("m"),
                    dir: json!("/w/m"),
                    kind: json!("rust"),
                    errors: json!(0),
                    gates: json!([]),
                }],
                gates: json!([]),
            },
            json!({ "block": 4, "root": "/w", "members": [{ "name": "m", "dir": "/w/m", "kind": "rust",
                "errors": 0, "gates": [] }], "gates": [] }),
        );
    }

    #[test]
    fn forge_results() {
        same(
            ForgeDrafted { block: 5, status: "waiting", text: "t".into() },
            json!({ "block": 5, "status": "waiting", "text": "t" }),
        );
        same(
            ForgeOpened { block: 5, text: "t".into(), wants: vec![] },
            json!({ "block": 5, "text": "t", "wants": [] }),
        );
        shaped(
            ForgeRead {
                block: Some(5),
                text: "t".into(),
                wants: vec![],
                drafts: vec![],
                error: None,
                platform: None,
                native: None,
            },
            json!({ "block": 5, "text": "t", "wants": [], "drafts": [], "error": null }),
        );
        shaped(
            ForgeRead {
                block: Some(5),
                text: "t".into(),
                wants: vec![],
                drafts: vec![],
                error: Some("no".into()),
                platform: None,
                native: None,
            },
            json!({ "block": 5, "text": "t", "wants": [], "drafts": [], "error": "no" }),
        );
    }

    #[test]
    fn prompting_threads_and_devices() {
        use arugula_proto::api::PromptResult;
        same(
            PromptedAgent { result: PromptResult::Done { turn: None }, pane: 7 },
            json!({ "result": "done", "pane": 7 }),
        );
        same(
            PromptedAgent { result: PromptResult::Stalled { why: "w".into(), screen: "s".into() }, pane: 7 },
            json!({ "result": "stalled", "why": "w", "screen": "s", "pane": 7 }),
        );
        same(
            PromptedAgent { result: PromptResult::NeedsInput { question: None, ask: None }, pane: 7 },
            json!({ "result": "needs_input", "pane": 7 }),
        );
        same(Devices { devices: vec![] }, json!({ "devices": [] }));
        shaped(
            DeviceCalled {
                device: "d".into(),
                name: "Phone".into(),
                result: json!({ "ok": true }),
                woke_ms: None,
                answer_ms: 40,
            },
            json!({ "device": "d", "name": "Phone", "result": { "ok": true }, "woke_ms": null, "answer_ms": 40 }),
        );
    }
}
