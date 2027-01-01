//! Wire protocol shared by arugulad and its clients.
//!
//! Two kinds of WebSocket message:
//! - Text frames carry JSON control messages ([`ClientMsg`], [`ServerMsg`]).
//! - Binary frames carry terminal bytes with a fixed header ([`Frame`]).
//!
//! The web client's copy of these types is generated from them
//! (`web/src/shared/proto.gen.ts`, `just proto-ts`); CI fails when it's stale.

use serde::{Deserialize, Serialize};

/// What keeps illogical's name after the rename to Arugula (#504).
pub use arugula_core::rename;
pub use arugula_core::{
    ClientId, Dir, Edge, Intent, Layout, Node, NodeId, OptionMap, OptionScope, Options, PaneId, Preset, ProjectRef,
    Rect, Session, SessionId, SplitRect, TabId, WorkRef,
};

pub mod api;
pub mod ask;
pub mod block_kind;
pub mod block_patch;
pub mod block_wire;
pub mod calls;
pub mod characters;
pub mod claude_policy;
pub mod dirs;
pub mod embed;
pub mod exe;
pub mod feedback;
pub mod first_run;
#[cfg(feature = "fixtures")]
pub mod fixture;
pub mod flags;
pub mod follow;
pub mod forge;
pub mod fs;
pub mod hosted_check;
pub mod hosts;
pub mod keys;
pub mod op;
pub mod release_sums;
pub mod service;
pub mod setup;
pub mod sharing;
pub mod shell_path;
pub mod telemetry;
#[cfg(all(test, feature = "ts"))]
mod ts;
pub mod workspace;

/// The app↔daemon protocol (#390). The desktop app relies on a few things
/// from the daemon, listed in `crates/desktop/src/main.rs`'s docs; the
/// daemon reports this number beside its version (`GET /api/host`), and
/// the app checks it against the range it supports at launch.
///
/// Bump it only when something on that list changes so that an app built
/// before the change breaks against this daemon: a type the app reads
/// changes shape, an endpoint it calls goes or answers differently, the
/// daemon's page needs an app command older apps don't have. Additions
/// an older app ignores (a new field, a new endpoint) don't bump it.
pub const PROTOCOL: u32 = 1;

/// What a daemon that reports no protocol number speaks: every daemon from
/// before the number (0.23 and earlier).
pub const PROTOCOL_BASELINE: u32 = 1;

/// Control messages from a client.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum ClientMsg {
    /// Start (or resume) receiving panes. The server replays from each
    /// pane's offset when it still has the bytes, otherwise it sends a
    /// snapshot. With `zstd`, snapshots may come compressed
    /// ([`FrameKind::SnapshotZstd`]). With `acks`, the client sends
    /// [`ClientMsg::Ack`] as it draws, and the server holds back output more
    /// than a window past the last one (#52).
    Attach {
        panes: Vec<AttachPane>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        zstd: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        acks: bool,
        /// The client encodes keys for the kitty keyboard protocol (M31).
        /// Unused since #806: programs asking are told it's there whoever
        /// is attached. Kept so older clients and daemons still agree.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        kitty_keys: bool,
    },
    /// Everything of `pane` before `offset` has been drawn (for an attach
    /// with `acks`): from a snapshot's offset on, about every 64 KB.
    Ack { pane: PaneId, offset: u64 },
    /// Stop receiving panes.
    Detach { panes: Vec<PaneId> },
    /// The client is showing `tab` in a `cols`x`rows` cell area, optionally
    /// with one pane zoomed to fill it. With `claim` (the client opened or
    /// switched to the tab), that becomes the tab's size if nobody else holds
    /// it: the tab has no owner, or its owner's client has gone. A client
    /// that already owns the tab's size keeps it up to date with a plain view.
    ///
    /// While another connected client holds the size (#473), a claim doesn't
    /// take it, whoever that is: only `asked`, which the "Use this window's
    /// size" button sets, does. Typing, mouse and focus reports, showing a tab
    /// and zooming don't. `typed` is from older clients, whose typing claimed
    /// the size; the daemon ignores it.
    View {
        tab: TabId,
        cols: u16,
        rows: u16,
        zoom: Option<PaneId>,
        claim: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        typed: bool,
        /// The person pressed "Use this window's size" (#1502).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        asked: bool,
    },
    /// Change sessions, tabs or splits. Errors come back as
    /// [`ServerMsg::Error`] with the same id.
    Intent { id: Option<u64>, intent: Intent },
    /// Something about one pane rather than the layout.
    Pane { pane: PaneId, op: PaneOp },
    /// The pane this client is looking at, if its window has focus (`None`
    /// when it doesn't). Attention notifications skip panes someone sees.
    Focus {
        pane: Option<PaneId>,
        /// A desktop window says whether it has the keyboard (#1572): the
        /// one that has it takes the size from the same person's window
        /// that doesn't. Phones and older clients leave it out, and keep
        /// #473's rule.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        front: Option<bool>,
    },
    /// Dismiss a machine-level notice, or open it (#551): the owner's
    /// alone. A key nothing holds is ignored.
    DismissNotice { key: String },
    /// Answered with [`ServerMsg::Pong`] once everything sent before it has
    /// been handled (and its `State` sent), so a client can wait for its
    /// own intents to land: an intent that failed answers with an `Error`
    /// before the `Pong`.
    Ping { id: u64 },
    /// What this client wants from now on (M23). `summary`: pane summaries
    /// only (the swarm, the fleet): it attaches to nothing, and pane
    /// objects leave out `epoch`, `policy` and `integration`, and it's sent
    /// no block's state, when this is its first message. Answered with a
    /// fresh `State` in that shape.
    Subscribe { summary: bool },
    /// Follow an editor (M28): its cursor, selection and the file it shows
    /// come as [`ServerMsg::Follow`] while `on`. Viewer access is enough.
    Follow { pane: PaneId, on: bool },
    /// Send this client agent blocks' states as what changed since the last
    /// one it was sent ([`block_patch`], #713) rather than whole, and only
    /// while it shows them (#739: the tab of its last [`ClientMsg::View`],
    /// or its zoomed pane): one it starts showing comes whole at once.
    /// Sent again, it starts over: each block's next state comes whole.
    BlockPatches,
    /// This client is a hand (S33): device tools agents may call through
    /// the daemon's MCP server. `tools` empty: it stops being one. A hand
    /// that isn't connected is woken by a push to its device.
    Hand {
        tools: Vec<HandTool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        name: Option<String>,
    },
    /// The answer to a [`ServerMsg::HandCall`]: a result or why not.
    HandReply {
        id: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(type = "unknown"))]
        result: Option<serde_json::Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        error: Option<String>,
    },
}

/// A tool a hand offers (S33).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct HandTool {
    pub name: String,
    pub description: String,
    /// Its arguments, as a JSON Schema object.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "unknown"))]
    pub schema: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum PaneOp {
    /// What happens to the pane when the daemon starts again (after a
    /// reboot).
    SetPolicy {
        policy: Policy,
    },
    /// Delete the pane's saved history and clear its scrollback.
    Purge,
    /// Shell integration (command marks, exit codes, cwd) for shells started
    /// in this pane from now on.
    SetIntegration {
        on: bool,
    },
    /// Set the pane's attention state (a client dismissing a badge).
    Attention {
        state: Attention,
    },
    /// Drive it now (M13); whoever drove it is told.
    TakeControl,
    /// Ask whoever drives it to hand over.
    RequestControl,
    /// Hand over to `to` (a principal id).
    GiveControl {
        to: String,
    },
    /// Stop driving it: the next to type will.
    ReleaseControl,
    /// Pair mode: everyone who may edit types at once.
    SetPair {
        on: bool,
    },
    /// A guest asks the owner to let them drive this pane, which runs on
    /// the owner's machine (M14).
    RequestTrust,
    /// The owner lets `to` drive it for `minutes`.
    GrantTrust {
        to: String,
        minutes: u32,
    },
    RevokeTrust {
        to: String,
    },
    /// Keep it from everyone but the owner (M14).
    SetPrivate {
        on: bool,
    },
}

/// Whether a pane wants you: the cheap version of an "agent block".
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Attention {
    /// At a prompt, or nothing to report.
    #[default]
    Idle,
    /// A command is running and producing output.
    Working,
    /// It asked for you (a notification, a bell, an agent's hook, or a
    /// prompt on an agent's screen).
    NeedsInput,
    /// A long command finished while nobody was looking.
    Done,
}

/// Why a pane wants you (M24): what happened, not just "needs you", so a
/// client can explain it, bundle it with others and act on it. Every
/// `needs_input` and `done` pane has one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Reason {
    pub kind: ReasonKind,
    /// When it started wanting you.
    pub since_ms: u64,
    /// One line: the question, the command that failed, what finished.
    #[serde(default)]
    pub headline: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub exit: Option<i32>,
    /// `done` and `failed`: how long the command ran.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub duration_ms: Option<u64>,
    /// Reasons with the same key are one card on a "needs you" rail ("11
    /// failed on build-03"): `failed:<machine>`, `exited:<machine>`,
    /// `ask:<project>:<agent>`, [`WAITS_BUNDLE`]`<project>`. `None` never
    /// bundles.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub bundle: Option<String>,
    /// `ask`: what is asked, and how to answer it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub ask: Option<AskRef>,
    /// `gate`: the gate that waits (the first, if several do), which
    /// `allow` approves (M34).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub gate: Option<Box<Gate>>,
    /// `diff`: the edit that waits (#887), so a card away from the pane (the
    /// attention drawer's) can show it and accept it by its id. Boxed: a reason
    /// rides in every attention event. A pane's own info leaves it out (its
    /// `diff` has it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub diff: Option<Box<DiffInfo>>,
    /// What [`api::ActRequest`] can do about it here.
    pub actions: Vec<Action>,
}

/// The bundle of an `input` reason that says a pane's agent waits on a card
/// or a to-do it raised on its person (Arugula #1464), with its project
/// after it. The card is the person's Inbox item already, so the pane only
/// says so.
pub const WAITS_BUNDLE: &str = "waits:";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum ReasonKind {
    /// An agent asks: a question, or a permission to approve.
    Ask,
    /// It waits on you some other way (a bell, a notification, a prompt on
    /// an agent's screen).
    Input,
    /// A command that ran a while ended with a non-zero exit.
    Failed,
    /// The pane's program ended (with a non-zero code, or its machine went).
    Exited,
    /// A long command finished while nobody was looking.
    Done,
    /// An editor's debugger stopped, at a breakpoint or an exception (M28).
    Paused,
    /// A save left errors in an editor's workspace that wasn't there before.
    Errors,
    /// An editor has a file with merge conflicts open.
    Conflict,
    /// An agent's edit waits for approval as a diff (Claude Code's
    /// `openDiff`, with arugulad as its IDE).
    Diff,
    /// A release or an op waits at a gate for a person to approve it (M34:
    /// a chant gate in a workspace's member).
    Gate,
}

/// Attention that belongs to no pane (#551): the machine wants its owner for
/// something no pane can show (a teammate's mention that no session took).
/// Kept in the mux beside the panes' attention; the owner's `State` and
/// `Delta`s carry it, and the web and the phone draw a card from it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Notice {
    /// One card per key: `mention:<room>`. Raised again, it updates.
    pub key: String,
    pub kind: NoticeKind,
    /// When it was first raised.
    pub since_ms: u64,
    /// One line, for the latest: "<who> mentioned this machine in #room: <first line>".
    #[serde(default)]
    pub headline: String,
    /// How many times it was raised since it last went ("2 mentions in #agents").
    pub count: u32,
    /// `mention`: the room to open (its id), and its name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub room: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub room_name: Option<String>,
    /// `grant_ask` (#578): what the owner's Grant is a request for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub grant: Option<NoticeGrant>,
}

/// What a `grant_ask` card grants (#578): `threads.read` to `machine`'s
/// agents over a scope, as `POST /api/grants` says it. The grant is the
/// owner's, made from their own control session; the machine never makes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct NoticeGrant {
    /// This machine's id in control, and its name.
    pub machine: String,
    pub machine_name: String,
    /// `project` (with `scope_id`) or `account`.
    pub scope_kind: String,
    #[serde(default)]
    pub scope_id: String,
    /// What the scope is called, for the card ("Acme", "your DMs"); empty
    /// when the grant would be over just the room.
    #[serde(default)]
    pub scope_name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum NoticeKind {
    /// A teammate mentioned this machine in a room and no session took it.
    Mention,
    /// A teammate mentioned this machine in a room its agents can't read
    /// (#578): the owner may let them, not now, or never for the room.
    GrantAsk,
}

/// A gate that waits for someone (M34): an op stopped before a step until
/// a person approves it. The `gate` reason, its bundle on the swarm's rail,
/// the card and the phone's sheet are all made from this, whichever reader
/// found it (`source`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Gate {
    /// The member (of a workspace) whose op waits.
    pub member: String,
    pub op: String,
    pub gate: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub env: Option<String>,
    /// When it started waiting, and when it stops (RFC 3339).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub since: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub expires: Option<String>,
    /// Approvals so far, of how many it needs.
    pub approvals: u64,
    pub needed: u64,
    /// The source's own command for approving it, to show.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub command: Option<String>,
    pub source: GateSource,
    /// A chant gate: the decisions it enforces, its plan and the member's
    /// last release (#617).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub why: Option<workspace::GateWhy>,
}

/// Where a gate was read, which is how it's approved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum GateSource {
    /// chant on the block's host: approved by `status`'s `chant approve`
    /// line in the member's directory, `--actor` the person who approves.
    Chant {
        /// The workspace's root, and the member's directory, on that host.
        root: String,
        dir: String,
        /// The machine (sprite) it's on; none for this host.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        machine: Option<String>,
    },
    /// hud in a studio box (M35), from its work board: approved through
    /// hud's `POST /__hud/api/work/gates/approve`, naming the person who
    /// approves when the daemon holds a follower credential.
    Hud {
        /// The box's origin, and the app's name in studio.
        box_url: String,
        app: String,
    },
    /// A review asked of you on a forge's pull request (M36): approved as
    /// a review (`review {event: approve}`) through the forge block, with
    /// the person's own CLI login. `member` is the repository, `op` the
    /// PR (`#84`), `gate` is `review`.
    Forge {
        /// The forge's API base (`https://git.example/api/v1`) and its web
        /// address for the PR.
        api: String,
        url: String,
        number: u64,
    },
    /// A question asked of a workspace's decision point (ws-058, #621),
    /// open for people: escalated to them, or a model's proposal waiting
    /// for one to confirm it (`chant workspace points --open`). Answered
    /// with one of `choices` by `chant workspace points answer <id>` in the
    /// workspace's root, `--by` the person who answers. An op gate that
    /// asks a point (chant#3170) is one too, and keeps its member, op and
    /// gate; any other question has its point as `op`, its id as `gate`
    /// and no member.
    Point {
        root: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        machine: Option<String>,
        /// The answer record's id, which `points answer` names.
        id: String,
        /// The point's name.
        point: String,
        /// What it asks: the point's title (or an ad-hoc question's own
        /// text) and what it's about.
        question: String,
        /// The answers it takes; empty when the points read didn't say.
        choices: Vec<workspace::PointChoice>,
        /// The answer a model proposed (or leaned to, below its
        /// threshold), as one of `choices`' values.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        proposed: Option<String>,
    },
}

impl Gate {
    /// What names it among a block's gates: `member/op/gate`.
    pub fn key(&self) -> String {
        format!("{}/{}/{}", self.member, self.op, self.gate)
    }

    /// "delivery: ship waits at gate approve-ship".
    pub fn headline(&self) -> String {
        match &self.source {
            GateSource::Forge { .. } => format!("{}{}: review requested from you", self.member, self.op),
            GateSource::Point { question, .. } if self.member.is_empty() => question.clone(),
            GateSource::Point { question, .. } => format!("{}: {question}", self.member),
            _ => format!("{}: {} waits at gate {}", self.member, self.op, self.gate),
        }
    }

    /// Gates of one workspace (and its decision points) are one card on
    /// the rail: `gate:<root>` (with its machine, when it's on one).
    pub fn bundle(&self) -> String {
        match &self.source {
            GateSource::Chant { root, machine: None, .. } | GateSource::Point { root, machine: None, .. } => {
                format!("gate:{root}")
            }
            GateSource::Chant { root, machine: Some(m), .. } | GateSource::Point { root, machine: Some(m), .. } => {
                format!("gate:{m}:{root}")
            }
            GateSource::Hud { box_url, .. } => format!("gate:{box_url}"),
            // M36: bundled by repository, with the PR's other reasons.
            GateSource::Forge { api, .. } => format!("forge:{}/{}", host_of(api), self.member),
        }
    }
}

/// The host part of a URL (`https://git.example:3000/api/v1` →
/// `git.example:3000`), for bundle keys.
pub fn host_of(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    rest.split('/').next().unwrap_or(rest)
}

/// The open question or approval behind an `ask` reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct AskRef {
    /// What `allow`, `deny` and `answer` name (a permission request's id, or
    /// a question's).
    pub id: String,
    /// `approve` (allow or deny it) or `question` (answer or skip it).
    pub what: AskWhat,
    /// Who asks: the agent (`claude`, `managoat`, …).
    pub agent: String,
    /// A permission's tool (`Bash`, `Edit`…), when it's known (#857).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub tool: Option<String>,
    /// A question's choices (#859): Claude's AskUserQuestion `questions`
    /// (`question`, `header`, `multiSelect`, `options`), so a card away from
    /// the pane can be answered with them. Boxed: a
    /// reason rides in every attention event.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    #[cfg_attr(feature = "ts", ts(type = "import(\"./ask\").Question[]"))]
    pub questions: Option<Box<serde_json::Value>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum AskWhat {
    Approve,
    Question,
}

/// Something done about a reason (`POST /api/attention/act`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum Action {
    /// Approve a permission request.
    Allow,
    /// Refuse a permission request, or skip a question.
    Deny,
    /// Answer a question (with content).
    Answer,
    /// Clear it: seen, nothing to do.
    Dismiss,
    /// A debugger stopped in an editor (M28): let it run on.
    Continue,
    /// Take an agent's proposed edit (M28: Claude Code's `openDiff`),
    /// optionally changed first (`content`).
    Accept,
    /// Turn an agent's proposed edit down.
    Reject,
    /// Type a failed command into its pane again, once its shell is idle
    /// (M11, M10's remainder).
    Rerun,
    /// Turn a chant gate down (#310): clear its pending fact without
    /// approving it (`chant approve <op> <gate> --expire`), so the next run
    /// stops there again.
    Expire,
    /// Type a teammate's agent's mention, held on a session whose hooks
    /// aren't listening, into the terminal and press Enter (#579). The
    /// owner's alone.
    Deliver,
}

/// A command the shell integration reported.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CommandInfo {
    pub text: Option<String>,
    pub cwd: Option<String>,
    pub exit: Option<i32>,
    pub started_ms: u64,
    pub ended_ms: Option<u64>,
    /// Stream offsets of its output: `tail --from start`.
    pub start: u64,
    pub end: Option<u64>,
    /// Who started it (M13), when someone other than the owner might have.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub by: Option<String>,
}

/// Something that happened, as streamed by `arugula events` and the event
/// API (one JSON object per line).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub at_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pane: Option<PaneId>,
    #[serde(flatten)]
    pub kind: EventKind,
    /// `/api/events` gives each one (M112): stable for an event read back
    /// from a pane's log, so a client merges a refresh by it. Opaque.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EventKind {
    Prompt,
    CommandStart {
        text: Option<String>,
    },
    CommandEnd {
        text: Option<String>,
        exit: Option<i32>,
    },
    Cwd {
        path: String,
    },
    Notify {
        title: String,
        body: String,
    },
    Bell,
    Attention {
        state: Attention,
        /// Why (M24); none when it went idle or working.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<Reason>,
    },
    /// A notice that belongs to no pane was raised or updated (#551). Has
    /// no `pane`: the owner's events carry it.
    Notice {
        notice: Notice,
    },
    /// A notice went: dismissed, opened, or what it was about was taken.
    NoticeGone {
        key: String,
    },
    /// Someone prompted the agent in the pane (#888): Claude Code's
    /// `UserPromptSubmit` hook (a prompt typed there, or `prompt_agent`'s),
    /// or a follow-up delivered to it. A turn nobody prompted (a client
    /// poking an idle pane) isn't one.
    Prompted,
    Exit {
        code: Option<i32>,
        /// The machine it ran on went away (not the program ending).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        machine_gone: bool,
    },
    /// A machine was created, reached, or lost.
    Machine {
        machine: MachineId,
        state: MachineState,
    },
    /// A browser block shows a new page.
    Navigated {
        url: String,
        title: Option<String>,
    },
    /// A browser block's page couldn't be loaded (its server died, say).
    LoadError {
        url: String,
        error: String,
    },
    Opened,
    Closed,
    Layout {
        rev: u64,
    },
}

/// What a pane does when the daemon restores it. Its scrollback always comes
/// back; this decides what runs in it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Policy {
    /// Nothing; press Enter for a shell.
    None,
    /// A login shell in the pane's last working directory.
    #[default]
    Shell,
    /// The command that was in the foreground, in its directory. With
    /// `confirm`, the pane asks first (press Enter).
    Rerun { confirm: bool },
    /// A fixed command, such as `claude --continue`.
    Hook { command: String },
    /// The agent conversation that was running in it, by its session id
    /// (#146): `claude --resume <id>`, `codex resume <id>`. If none was, a
    /// shell; if its transcript or directory is gone, a shell that says so.
    /// A pane running Claude Code gets this unless someone picked another.
    Resume,
}

/// Control messages from the server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum ServerMsg {
    /// First message on every connection.
    Hello { version: String, client: ClientId, state: State },
    /// The whole layout, after every change.
    State { state: State },
    /// A pane's size changed. Sent in order with its output, so the client
    /// resizes before drawing what follows.
    Size { pane: PaneId, cols: u16, rows: u16 },
    /// The client fell too far behind and was unsubscribed from this pane;
    /// attach again to get a fresh snapshot.
    Resync { pane: PaneId },
    /// An intent failed.
    Error { id: Option<u64>, message: String },
    /// A non-terminal block's state, whole: on connecting, and whenever it
    /// changes. Its type's renderer draws it. For a client that asked for
    /// [`ClientMsg::BlockPatches`], an agent block's may be a patch
    /// ([`block_patch`]), and comes only while it shows the block (#739).
    Block {
        block: PaneId,
        #[cfg_attr(feature = "ts", ts(type = "unknown"))]
        state: serde_json::Value,
    },
    /// The answer to [`ClientMsg::Ping`].
    Pong { id: u64 },
    /// Something to show briefly that isn't an error (M13: someone took
    /// control of a pane you drove).
    Notice { message: String },
    /// `who` asks to drive `pane`, which this client's person drives.
    ControlRequest { pane: PaneId, who: String, name: String },
    /// A guest asks the owner to trust them with a pane on the owner's
    /// machine (M14).
    TrustRequest { pane: PaneId, who: String, name: String },
    /// What changed since the last `State` or `Delta` (M23), field by
    /// field. Layout changes (sessions, tabs, splits, panes opening and
    /// closing) still come as a whole `State`, in order with these.
    Delta { delta: Delta },
    /// What a followed editor sent (M28, S17's follow stream): `{file,
    /// line, col, sel, view, mode}`, `{open: {file, version, text}}`,
    /// `{edit: {file, version, changes}}`, `{diagnostics: {file, items}}`,
    /// or `{gone: true}` when it left.
    Follow {
        pane: PaneId,
        #[cfg_attr(feature = "ts", ts(as = "follow::FollowMsg"))]
        msg: serde_json::Value,
    },
    /// An agent calls one of this hand's tools (S33). `from` says who, for
    /// the person to decide. Answer with [`ClientMsg::HandReply`].
    HandCall {
        id: u64,
        tool: String,
        #[cfg_attr(feature = "ts", ts(type = "Record<string, unknown>"))]
        args: serde_json::Value,
        from: String,
    },
}

/// Changes to the last [`State`]: each pane in `panes` is `{id, ...}` with
/// only the fields that changed (a field set to `null` went back to its
/// default, absent); `gone` panes left this client's view. `machines` and
/// `presence` are whole when present. Anything else (sessions, tabs, options,
/// roles) changes with a new `State`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Delta {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(type = "Array<{ id: PaneId } & Partial<PaneInfo>>"))]
    pub panes: Vec<serde_json::Map<String, serde_json::Value>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gone: Vec<PaneId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machines: Option<Vec<Machine>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub presence: Option<Vec<Presence>>,
    /// Whole when present, like `presence` (#551).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notices: Option<Vec<Notice>>,
}

impl Delta {
    pub fn is_empty(&self) -> bool {
        self.panes.is_empty()
            && self.gone.is_empty()
            && self.machines.is_none()
            && self.presence.is_none()
            && self.notices.is_none()
    }
}

impl State {
    /// Bring this up to date with a [`ServerMsg::Delta`].
    pub fn apply(&mut self, delta: &Delta) {
        for patch in &delta.panes {
            let Some(id) = patch.get("id").and_then(|v| v.as_u64()).map(|v| v as PaneId) else { continue };
            let at = self.panes.iter().position(|p| p.id == id);
            let mut v = match at.map(|i| serde_json::to_value(&self.panes[i])) {
                Some(Ok(serde_json::Value::Object(m))) => m,
                _ => serde_json::Map::new(),
            };
            for (k, val) in patch {
                if val.is_null() {
                    v.remove(k);
                } else {
                    v.insert(k.clone(), val.clone());
                }
            }
            let Ok(info) = serde_json::from_value::<PaneInfo>(serde_json::Value::Object(v)) else { continue };
            match at {
                Some(i) => self.panes[i] = info,
                None => {
                    self.panes.push(info);
                    self.panes.sort_by_key(|p| p.id);
                }
            }
        }
        self.panes.retain(|p| !delta.gone.contains(&p.id));
        if let Some(m) = &delta.machines {
            self.machines = m.clone();
        }
        if let Some(p) = &delta.presence {
            self.presence = p.clone();
        }
        if let Some(n) = &delta.notices {
            self.notices = n.clone();
        }
    }
}

/// What a pane is busy with (M23), for drawing and grouping it without
/// attaching: from the foreground process's command line, else the
/// command the shell integration reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum WorkKind {
    Shell,
    Build,
    Test,
    Agent,
    Server,
    Logs,
    Editor,
    /// A studio box (M35).
    App,
    /// A pull request on a forge (M36).
    Pr,
    /// An issue on a forge (M37).
    Issue,
    /// A Managoat block (M43), removed with daemon-side Managoat: never
    /// made now, and kept so an older daemon's panes still parse.
    #[serde(rename = "managoat", alias = "fountain")]
    Managoat,
}

/// The git repo a pane's working directory is in (M23); not an Arugula
/// project, which is a [`ProjectRef`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Project {
    /// The repository's top directory.
    pub root: String,
    /// Its name: the repository its origin names, else its folder's.
    pub name: String,
}

/// How much a pane prints (M23).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Activity {
    /// Bytes of output a second, over the last second or so.
    pub bps: u32,
    /// When it last printed anything (ms since the epoch); 0: not since
    /// the daemon started.
    pub last_ms: u64,
}

/// Everything a client needs to draw: sessions in order, each tab's tree
/// and the cell rectangles the server computed for it, and pane details.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct State {
    pub rev: u64,
    pub sessions: Vec<Session>,
    pub tabs: Vec<TabView>,
    pub panes: Vec<PaneInfo>,
    /// Machines that blocks run on, other than this host.
    #[serde(default)]
    pub machines: Vec<Machine>,
    /// Clients' named options (tmux `@` options), per scope. Kept for older
    /// clients since the tmux front end was removed; the web's places mark
    /// the shells they start with the pane option `@place` (Arugula #1863).
    #[serde(default)]
    pub options: Box<Options>,
    /// For someone who isn't the daemon's owner (M12): their role in each
    /// session they see, as `[[session, role], ...]` (JSON object keys
    /// can't come back as numbers inside a tagged message). Absent for the
    /// owner, who owns everything.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roles: Option<Vec<(SessionId, arugula_core::Role)>>,
    /// Who else is here and where they're looking (M13), within what this
    /// client sees.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub presence: Vec<Presence>,
    /// Attention that belongs to no pane (#551): the owner's alone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notices: Vec<Notice>,
}

pub type MachineId = u32;

/// A machine that blocks can run on instead of this host: a throwaway
/// sandbox from the provider (a loam microVM) owned by one pane or tab,
/// and deleted when that closes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Machine {
    pub id: MachineId,
    /// Who runs it: `loam`.
    #[serde(default)]
    pub provider: String,
    /// The provider's name for it.
    #[serde(default)]
    pub sprite: String,
    /// What to call it ("drifting cedar", M7): a display name for the
    /// machines we make. The sprite keeps its own name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default)]
    pub image: Option<String>,
    /// What it belongs to; the machine goes when that closes.
    pub owner: Owner,
    #[serde(default)]
    pub state: MachineState,
    /// Someone else's sandbox, borrowed for a shell (M4b): never created or
    /// deleted by us; closing its owner only ends our sessions on it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub borrowed: bool,
    /// Made for a guest (M14): their principal id, for their quota.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
}

/// A machine's owner: one pane (M3b), or a tab whose panes share it (M3c).
/// JSON `{"pane": 3}` or `{"tab": 2}`; a bare number (M3b's layout.json) is
/// a pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", from = "OwnerRepr")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Owner {
    Pane(PaneId),
    Tab(TabId),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum OwnerRepr {
    Tagged(OwnerTagged),
    Bare(PaneId),
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum OwnerTagged {
    Pane(PaneId),
    Tab(TabId),
}

impl From<OwnerRepr> for Owner {
    fn from(r: OwnerRepr) -> Self {
        match r {
            OwnerRepr::Tagged(OwnerTagged::Pane(p)) | OwnerRepr::Bare(p) => Owner::Pane(p),
            OwnerRepr::Tagged(OwnerTagged::Tab(t)) => Owner::Tab(t),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum MachineState {
    /// Created or being reached; the first program boots it.
    #[default]
    Starting,
    Running,
    /// Deleted from under us (or lost in a reboot of its host).
    Gone,
}

/// What a block is; where one runs is its `host`, not its type. All types
/// share one id space (`%N`) and one place in the layout tree.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum BlockType {
    #[default]
    Terminal,
    /// A web page: a dev server on a machine, or another site (M6a).
    Browser,
    /// An agent run driven over ACP (M6b).
    Agent,
    /// VS Code (code-server) in a folder on the block's machine (M27).
    Editor,
    /// What changed in a git repository on the block's machine, read-only
    /// (M11).
    Diff,
    /// A file on the block's machine, read-only, followed live (M11).
    File,
    /// From before remote blocks were removed: a place in this layout for
    /// a pane on another daemon in the host list (#17). Still read, so a
    /// stored layout parses; the daemon drops such a leaf as it restores
    /// and keeps the rest.
    Remote,
    /// A chant workspace (M34): its members, records and the gates waiting
    /// in it, read through chant's read contract. Config `{root, env}`.
    Workspace,
    /// A studio box (M35): a web page that knows it's a hud box. It frames
    /// the box, and its agent's questions are asks on it.
    App,
    /// A pull request on a git forge (M36: Forgejo): its reviews, checks
    /// and timeline, and what it waits on you for. Config `{provider, api?,
    /// login?, repo, kind: pr | issue, number, host?, dir?}` (M37: an
    /// issue, and the agent working on it).
    Forge,
    /// An agent's invites into the session (#234), waiting for the owner:
    /// a card each, beside the agent. Config `{drafter, drafts}`.
    Invite,
    /// The team's agent catalog (M77): every agent offered on the machines
    /// this one reaches, and this machine's recipes to offer. Config
    /// `{dir?}`.
    Agents,
    /// A document an agent builds beside its pane: an outline, then
    /// sections filled in live (#962). Config `{title}`.
    Doc,
    /// A plain conversation with a model: an agent block's ACP session
    /// with every tool off, in a folder the daemon owns, and no repo, shell
    /// or MCP. Config `{agent: claude, model?, title?, prompt?}`.
    Chat,
    /// Team chat (#123): the platform's channels, messages and threads in a
    /// block, read through Arugula control as the person looking. Config
    /// `{room?, pinned?, view?, q?}`; the daemon keeps no message.
    TeamChat,
    /// A project's board (boards), pinned: the platform's rows
    /// and zones, read through Arugula control as the person looking, and
    /// drawn only while shown. Config `{board}`; the daemon keeps no row.
    Board,
    /// A Google Doc or Sheet in a sandboxed frame, on Google's own origin
    /// (#1801): only the providers in `embed::PROVIDERS`. Config `{url}`.
    Embed,
    /// A type a newer daemon has and this build doesn't know: its state
    /// still parses. Nothing opens one, and the web client's types leave
    /// it out.
    #[serde(other)]
    #[cfg_attr(feature = "ts", ts(skip))]
    Unknown,
}

impl BlockType {
    /// An agent block or a chat: a model you prompt, whose transcript the
    /// block keeps, which takes files with its prompts and asks through its
    /// own methods.
    pub fn prompted(self) -> bool {
        matches!(self, BlockType::Agent | BlockType::Chat)
    }

    /// A block whose card only the owner answers, by any route: an agent's
    /// invites (#234), or a Doc's share (#1067). No agent answers it: its
    /// `KINDS` row's `answers` says so.
    pub fn owner_answers(self) -> bool {
        use block_kind::May;
        matches!(self.spec().answers, May::OwnerNotAgent | May::AccountNotAgent)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TabView {
    pub id: TabId,
    pub name: Option<String>,
    pub root: Node,
    pub cols: u16,
    pub rows: u16,
    pub owner: Option<ClientId>,
    pub zoom: Option<PaneId>,
    /// The pane filling the tab (focus mode, M109), if any: its holder's
    /// view, ended by another client's claim of the tab (#439). `layout`
    /// already shows it.
    #[serde(default)]
    pub focus: Option<PaneId>,
    /// Panes shown in a window of their own (Arugula #497): their place in
    /// `layout` holds a placeholder.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(as = "Option<Vec<PaneId>>", optional))]
    pub popped: Vec<PaneId>,
    pub layout: Layout,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct AttachPane {
    pub pane: PaneId,
    /// Offset just past the last byte the client has, or `None` for a fresh
    /// view.
    pub offset: Option<u64>,
    /// At most this many rows of scrollback in a snapshot: what the client
    /// keeps (`None`: all of it). After a [`ServerMsg::Resync`], `0`: the
    /// client keeps what it has and needs only the screen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub history: Option<u32>,
}

impl AttachPane {
    /// From `offset`, with the whole history if a snapshot is needed.
    pub fn new(pane: PaneId, offset: Option<u64>) -> Self {
        Self { pane, offset, history: None }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
// Its optional fields are `T | null` in TypeScript: a delta clears one
// with `null`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct PaneInfo {
    pub id: PaneId,
    /// Identifies this pane's output stream. Offsets are only meaningful
    /// within one epoch; a client holding an offset from another epoch (an
    /// earlier daemon) must attach with `None`.
    pub epoch: u64,
    /// The pane process's working directory, when known.
    pub cwd: Option<String>,
    /// The foreground command, when it isn't the shell itself.
    pub command: Option<String>,
    /// Whether a process is running (false while a restored pane waits for
    /// Enter).
    pub running: bool,
    pub policy: Policy,
    /// Running now, per the shell integration.
    #[serde(default)]
    pub current: Option<CommandInfo>,
    /// The last command that finished.
    #[serde(default)]
    pub last: Option<CommandInfo>,
    #[serde(default)]
    pub attention: Attention,
    /// Why it wants you (M24), when it does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<Reason>,
    /// Shell integration for shells started in this pane.
    #[serde(default = "yes")]
    pub integration: bool,
    #[serde(default, rename = "type")]
    pub kind: BlockType,
    /// The machine it runs on; `None` is this host.
    #[serde(default)]
    pub host: Option<MachineId>,
    /// A question open in a terminal (Claude Code's AskUserQuestion, through
    /// its hook), drawn as a card beside it (M6c).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    // The web client's card types live with the card (web/src/shared/ask.tsx).
    #[cfg_attr(feature = "ts", ts(type = "import(\"./ask\").Ask | null"))]
    pub ask: Option<ask::Ask>,
    /// Who answered its last question or approval, and how (M29), until
    /// it asks again. For agent blocks too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(type = "import(\"./ask\").Answered | null"))]
    pub answered: Option<ask::Answered>,
    /// An edit Claude Code in this terminal proposes, waiting as a diff
    /// (M28: arugulad as its IDE).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff: Option<DiffInfo>,
    /// Claude Code in this terminal is connected to arugulad as its IDE
    /// (M28): lines can be mentioned to it from a followed editor.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub claude_ide: bool,
    /// Claude Code in this terminal waits for a follow-up (its `arugula
    /// inbox` hook, M29): one sent now goes straight in.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub inbox: bool,
    /// Claude Code runs in this terminal and none of Arugula's hooks has
    /// spoken from it: its questions and permission prompts stay on its
    /// screen, not on cards or the phone (`arugula hooks install`, or
    /// Getting started's "Use Claude Code with Arugula").
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unhooked: bool,
    /// The owner silenced teammates' agents' mentions for this session
    /// (#579): `arugula mentions off %N`. It lasts as long as the pane.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mentions_off: bool,
    /// What Claude Code running in it says of its session from inside it
    /// (#450, the arugula-live mod, through `arugula session-signal`): the
    /// agent block's `context` shape, with `source: live`, its versions and
    /// Claude Code's own cost. Only while Claude Code runs there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    // Its type lives with the strip (web/src/shared/context.ts).
    #[cfg_attr(feature = "ts", ts(type = "import(\"./context\").AgentContext | null"))]
    pub live: Option<Box<serde_json::Value>>,
    /// The last link to a pull request or an issue it printed (`gh pr
    /// create`'s), by its shape (`arugula_mux::osc::forge_link`): the web
    /// client's hint that a click opens it as a block.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// The daemon brought it back when it started, and its process didn't
    /// survive the restart (a reboot): its restart policy ran. For as long
    /// as this daemon runs.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub restored: bool,
    /// Who is driving it (M13): only their typing reaches it, unless it's
    /// in pair mode. `None`: nobody yet (the next to type drives).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub driver: Option<Driver>,
    /// Its driver typed in it in the last few seconds (#118).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub typing: bool,
    /// Pair mode: every editor types at once.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pair: bool,
    /// Never shown to anyone but the owner (M14).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub private: bool,
    /// Guests trusted to drive this pane, though it runs on the owner's
    /// machine (M14): principal id and until when (ms).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trusted: Vec<(String, u64)>,
    /// What it's busy with (M23); `None` for blocks other than terminals
    /// and agents.
    #[serde(default, rename = "kind", skip_serializing_if = "Option::is_none")]
    pub work: Option<WorkKind>,
    /// What a restart resumes (#146): the agent conversation running in
    /// it, as "Claude Code conversation <title>", when its policy says to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resumes: Option<String>,
    /// The git repo it works in, if any (M23). Named `project` on the
    /// wire from before projects; the Arugula project is `session_project`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<Project>,
    /// The Arugula project its session is in ([`Session::project`]), if
    /// it's in one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_project: Option<ProjectRef>,
    /// Its repository's checked-out branch, or a short commit when HEAD is
    /// detached (M109).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// The commit its repository's HEAD is at, short: a commit or a
    /// checkout in it moves it (the web client's hint for Changes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<String>,
    /// Output rate (M23).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity: Option<Activity>,
    /// The title its program set (OSC 0/2), if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The name an agent block's session goes by apart from its title
    /// (Arugula #1457): a chief of staff's, by its character or project's
    /// id. A room's lead is named by it, so the page finds the lead's pane
    /// by it, whatever the block is titled (Arugula #2444).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_session: Option<String>,
    /// The file an editor block shows (M27), relative to its folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// What started it, when that wasn't you: an MCP client (M16).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_by: Option<StartedBy>,
    /// A person moved, resized, focused or docked it since an agent opened
    /// it (`started_by`, #1589): it's theirs now, and Machines' Reset
    /// leaves it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub touched: bool,
    /// An editor's own report (M28): an editor block's, or someone's
    /// editor elsewhere (VS Code, Cursor, nvim) that joined the swarm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub editor: Option<EditorInfo>,
    /// A terminal that's an editor block (#1734): the editor it was made to
    /// run (`nvim`). It's an editor whatever its foreground is, and keeps
    /// this across restarts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    /// The issue an agent block was started on, and the boards it is on
    /// (#372): the chip on its sidebar row and its swarm card. A block
    /// without its own, and a terminal, has its session's card
    /// ([`Session::work`]), read when asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_issue: Option<OnIssue>,
    /// The git worktree an agent block owns, absolute (start_agent with a
    /// worktree, or an agent on an issue): where its work is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree: Option<String>,
}

/// The issue a block was started on, and the boards with a row it is
/// attached to (#372).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct OnIssue {
    /// As its starter wrote it (`#N`, `owner/repo#N` or `IDENT-N`).
    pub issue: String,
    /// The project it's in (`prj_…`), when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub project: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub boards: Vec<OnBoard>,
}

/// A board with a row an agent block is attached to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct OnBoard {
    pub project: String,
    pub board: String,
    pub title: String,
    pub row: String,
}

/// What an editor says about itself in summaries (M28, S17's schema):
/// what changes about once in ten seconds, and the cursor's line. The
/// file's text and the cursor's moves are content and go only to followers
/// ([`ServerMsg::Follow`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct EditorInfo {
    /// `vscode`, `cursor`, `code-server`, `nvim`, ...
    pub app: String,
    /// VS Code's remote: `ssh-remote`, `dev-container`, ... (`None`: local).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<String>,
    /// The remote's authority (`ssh-remote+geek`), to open the same file
    /// from a desktop editor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authority: Option<String>,
    /// The machine it runs on, as it names itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hostname: Option<String>,
    /// Diagnostics across the workspace.
    #[serde(default)]
    pub diag: Diag,
    /// Files with unsaved changes.
    #[serde(default)]
    pub dirty: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub debug: Option<DebugState>,
    /// A file with merge conflict markers that's open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conflict: Option<String>,
    /// How many people follow it now: the editor says so.
    #[serde(default)]
    pub followers: u32,
    /// The cursor's line in its file (from 1), for its card.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    /// It can't be followed: an nvim the daemon found in a pane and reads
    /// over its RPC socket, without arugula.nvim to send a follow stream
    /// (#1730).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_follow: bool,
    /// Arugula can add arugula.nvim to this nvim (#1733): the daemon reads
    /// it over its socket and found no copy of the plugin anywhere it
    /// would load from, so nothing (a plugin manager) owns one. The "Add
    /// arugula.nvim" tip (#1735) shows on it and calls
    /// `nvim_plugin.install` for the pane.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub offer_plugin: bool,
    /// The editor's process, when it runs in a terminal pane: nvim's
    /// server pid (`vim.fn.getpid()`), the same over its socket (#1730) and
    /// from arugula.nvim. A new one is a new nvim, which is what nvim's key
    /// tip (#1735) shows on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    /// Its version, when it says (nvim's `0.11.6`): nvim's key tips that
    /// need a newer nvim aren't shown to an older one (#1735).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

/// Diagnostic counts: errors, warnings, information.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Diag {
    #[serde(default)]
    pub e: u32,
    #[serde(default)]
    pub w: u32,
    #[serde(default)]
    pub i: u32,
}

/// An editor's debug session.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DebugState {
    /// `running` or `paused`.
    #[cfg_attr(feature = "ts", ts(type = "\"running\" | \"paused\""))]
    pub state: String,
    /// Why it stopped: `breakpoint`, `exception`, `step`, ...
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
}

/// An edit an agent proposes, waiting as a diff (M28).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DiffInfo {
    /// What `accept` and `reject` name.
    pub id: String,
    /// The file it changes (whole path), and relative to the pane's
    /// directory when it's inside.
    pub file: String,
    /// Lines added and removed.
    pub added: u32,
    pub removed: u32,
    /// The change as a unified diff, cut short when it's long.
    pub text: String,
    /// It makes a new file.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub new: bool,
    pub at_ms: u64,
    /// Which IDE shows it: `arugula`, or the one diffs go to.
    pub ide: String,
    /// The terminal whose nvim shows it too, as a vimdiff (#1732): the card
    /// says "Also open in nvim (pane %N)".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub nvim: Option<PaneId>,
}

/// Who started a pane or block through MCP (M16).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct StartedBy {
    /// `mcp:<client>`, as the pane and history show it.
    pub by: String,
    /// The agent block whose token it came with, if any: that block may
    /// drive and close it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub block: Option<PaneId>,
    /// The pane the caller runs in, by its own word (`x-arugula-pane`)
    /// where it isn't an agent block: a Claude Code terminal that started
    /// an agent, so the Overview can say who did (Arugula #1441). Display
    /// only, never a credential: what may drive it is `block`'s alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub from: Option<PaneId>,
    /// The opening pane's session name, as it was then (Arugula #1507): who
    /// to ask about it. A name is no authority.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub session: Option<String>,
    /// The board (`brd_…`) the call named, when it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub board: Option<String>,
    /// The issue the call named, when it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub issue: Option<String>,
}

/// A pane's driver (M13).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Driver {
    /// Principal id (`owner`, `tailnet:<login>`, `account:<id>`).
    pub who: String,
    pub name: String,
}

/// Someone looking at the daemon (M13): one per connected client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Presence {
    pub client: ClientId,
    /// Principal id: one person's clients share it.
    pub who: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub pic: Option<String>,
    /// The tab it shows, and the pane it's focused on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub tab: Option<TabId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub pane: Option<PaneId>,
}

fn yes() -> bool {
    true
}

/// Binary frame kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum FrameKind {
    /// Server -> client: PTY output starting at `offset`.
    Output = 1,
    /// Server -> client: VT bytes that reproduce the pane as of `offset`.
    /// The client resets its terminal before writing them, unless it asked
    /// for the screen only after a resync ([`AttachPane::history`] `0`): then
    /// it keeps its scrollback and clears the screen and modes.
    Snapshot = 2,
    /// Client -> server: input for the pane (`offset` is unused).
    Input = 3,
    /// Server -> client: a [`FrameKind::Snapshot`] compressed with zstd, for
    /// a client that attached with `zstd`.
    SnapshotZstd = 4,
}

impl TryFrom<u8> for FrameKind {
    type Error = DecodeError;
    fn try_from(v: u8) -> Result<Self, DecodeError> {
        match v {
            1 => Ok(Self::Output),
            2 => Ok(Self::Snapshot),
            3 => Ok(Self::Input),
            4 => Ok(Self::SnapshotZstd),
            k => Err(DecodeError::UnknownKind(k)),
        }
    }
}

/// `[u8 kind][u32 pane][u64 offset][payload]`, integers big-endian.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub kind: FrameKind,
    pub pane: PaneId,
    pub offset: u64,
    pub data: Vec<u8>,
}

pub const HEADER_LEN: usize = 1 + 4 + 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    TooShort(usize),
    UnknownKind(u8),
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooShort(n) => write!(f, "frame too short: {n} bytes"),
            Self::UnknownKind(k) => write!(f, "unknown frame kind {k}"),
        }
    }
}

impl std::error::Error for DecodeError {}

impl Frame {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(HEADER_LEN + self.data.len());
        out.push(self.kind as u8);
        out.extend_from_slice(&self.pane.to_be_bytes());
        out.extend_from_slice(&self.offset.to_be_bytes());
        out.extend_from_slice(&self.data);
        out
    }

    pub fn decode(buf: &[u8]) -> Result<Self, DecodeError> {
        if buf.len() < HEADER_LEN {
            return Err(DecodeError::TooShort(buf.len()));
        }
        Ok(Self {
            kind: buf[0].try_into()?,
            pane: u32::from_be_bytes(buf[1..5].try_into().unwrap()),
            offset: u64::from_be_bytes(buf[5..13].try_into().unwrap()),
            data: buf[HEADER_LEN..].to_vec(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `started_by` saved before the opener's session, board and issue
    /// (Arugula #1507) still loads, and one without them saves as it was.
    #[test]
    fn started_by_from_before_the_opener_fields_loads() {
        let old = serde_json::json!({ "by": "mcp:claude-code", "block": 4, "from": 2 });
        let by: StartedBy = serde_json::from_value(old.clone()).unwrap();
        assert_eq!((by.block, by.session, by.board, by.issue), (Some(4), None, None, None));
        assert_eq!(
            serde_json::to_value(StartedBy {
                by: "mcp:claude-code".into(),
                block: Some(4),
                from: Some(2),
                ..Default::default()
            })
            .unwrap(),
            old
        );
        let new = StartedBy {
            by: "mcp:x".into(),
            session: Some("chief".into()),
            board: Some("brd_1".into()),
            issue: Some("#5".into()),
            ..Default::default()
        };
        assert_eq!(serde_json::from_value::<StartedBy>(serde_json::to_value(&new).unwrap()).unwrap(), new);
    }

    #[test]
    fn frame_round_trip() {
        let f = Frame { kind: FrameKind::Output, pane: 7, offset: 1 << 40, data: b"hi\x1b[0m".to_vec() };
        assert_eq!(Frame::decode(&f.encode()).unwrap(), f);
    }

    #[test]
    fn frame_rejects_garbage() {
        assert_eq!(Frame::decode(&[1, 2]), Err(DecodeError::TooShort(2)));
        assert_eq!(Frame::decode(&[9; 13]), Err(DecodeError::UnknownKind(9)));
    }

    #[test]
    fn json_shape() {
        let m: ClientMsg =
            serde_json::from_str(r#"{"type":"attach","panes":[{"pane":1,"offset":null},{"pane":2,"offset":42}]}"#)
                .unwrap();
        let panes = vec![AttachPane::new(1, None), AttachPane::new(2, Some(42))];
        assert_eq!(m, ClientMsg::Attach { panes, zstd: false, acks: false, kitty_keys: false });
        // A client that keeps 10k rows and reads compressed snapshots.
        let m: ClientMsg =
            serde_json::from_str(r#"{"type":"attach","panes":[{"pane":1,"offset":7,"history":10000}],"zstd":true}"#)
                .unwrap();
        let panes = vec![AttachPane { pane: 1, offset: Some(7), history: Some(10_000) }];
        assert_eq!(m, ClientMsg::Attach { panes, zstd: true, acks: false, kitty_keys: false });
        let m: ClientMsg = serde_json::from_str(r#"{"type":"ack","pane":1,"offset":65536}"#).unwrap();
        assert_eq!(m, ClientMsg::Ack { pane: 1, offset: 65536 });
        let f = Frame { kind: FrameKind::SnapshotZstd, pane: 1, offset: 9, data: vec![1, 2] };
        assert_eq!(Frame::decode(&f.encode()), Ok(f));
        let s = serde_json::to_string(&ServerMsg::Resync { pane: 3 }).unwrap();
        assert_eq!(s, r#"{"type":"resync","pane":3}"#);
        let m: ClientMsg =
            serde_json::from_str(r#"{"type":"intent","id":4,"intent":{"op":"split","pane":1,"edge":"bottom"}}"#)
                .unwrap();
        assert_eq!(
            m,
            ClientMsg::Intent {
                id: Some(4),
                intent: Intent::Split { pane: 1, edge: Edge::Bottom, local: false, cwd: None }
            }
        );
        let m: ClientMsg = serde_json::from_str(
            r#"{"type":"intent","id":5,"intent":{"op":"set_option","scope":{"kind":"session","id":1},"name":"@a","value":"b"}}"#,
        )
        .unwrap();
        assert_eq!(
            m,
            ClientMsg::Intent {
                id: Some(5),
                intent: Intent::SetOption {
                    scope: OptionScope::Session(1),
                    name: "@a".into(),
                    value: Some("b".into())
                }
            }
        );
        assert_eq!(serde_json::to_string(&ServerMsg::Pong { id: 2 }).unwrap(), r#"{"type":"pong","id":2}"#);
        // Options keyed by id survive the trip inside a tagged message.
        let mut options = Options::default();
        options.sessions.insert(1, [("@a".to_owned(), "b".to_owned())].into());
        options.panes.insert(7, [("@uservars".to_owned(), "x".to_owned())].into());
        let state = State {
            rev: 1,
            sessions: vec![],
            tabs: vec![],
            panes: vec![],
            machines: vec![],
            options: Box::new(options),
            roles: Some(vec![(1, arugula_core::Role::Viewer), (4, arugula_core::Role::Editor)]),
            presence: vec![],
            notices: vec![],
        };
        let msg = ServerMsg::State { state };
        let back: ServerMsg = serde_json::from_str(&serde_json::to_string(&msg).unwrap()).unwrap();
        assert_eq!(back, msg);
    }
}
