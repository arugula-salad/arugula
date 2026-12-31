//! Agent blocks (M6b): an agent run as structured UI, driven over the Agent
//! Client Protocol (JSON-RPC 2.0 on the agent server's stdio).
//!
//! The block is an ACP client. It starts an agent server (Claude Code
//! through `claude-agent-acp`, Codex through `codex-acp`, or any ACP
//! command; see [`defs`]), opens a session, and turns `session/update`s into
//! a transcript: your prompts, the agent's messages and thoughts, and tool
//! calls with their commands' output. Permission requests become cards with
//! approve and deny. A Managoat conversation, from before daemon-side
//! Managoat was removed, comes back archived: its transcript, read from its
//! log, and nothing that starts or reaches it.
//!
//! **The log is the JSON-RPC stream.** Every frame in either direction is a
//! line in the block's log (`{"t":ms,"d":"in"|"out","m":frame}`), plus notes
//! of our own (`"d":"note"`: the server started or stopped, a denial's
//! reason). Everything else (the transcript, open permission requests, our
//! outstanding requests and next id, cost) is rebuilt from it by the same
//! code that handles frames live, so a restarted daemon picks up exactly
//! where the last one was.
//!
//! **Turn state** comes from the protocol: `working` while our
//! `session/prompt` is outstanding, `needs-input` while a permission request
//! is open (which pushes to the phone), `done` or `idle` from the stop
//! reason.
//!
//! **Permissions.** "Always allow" is a rule in the block's config, answered
//! by the block itself: it never picks the agent's `allow_always`, which
//! `claude-agent-acp` writes into your repo's `.claude/settings.local.json`.
//! A standing rule (#166, [`crate::rules`]) is "always" kept by the daemon
//! for a directory or every block; blocks check those after their own.
//! Cancelling a turn answers open requests `cancelled`; a card goes when its
//! tool call ends.
//!
//! **Questions and forms** (M6c). The block declares form and URL
//! elicitation, so Claude's AskUserQuestion arrives as `elicitation/create`
//! (without the capability the adapter disables the tool). One whose
//! `toolCallId` is an AskUserQuestion tool call becomes a question card
//! (its questions from the tool call's `rawInput`); any other form is drawn
//! from its schema, and a URL elicitation is a card with a link. They are
//! open requests like permissions: `needs-input`, in the log, answered by
//! id (`answer`, `decline`). Stop is `session/cancel` alone: the agent
//! withdraws its own request with `$/cancel_request`.
//!
//! **Restarts.** A local agent server keeps running through a daemon
//! restart (its own scope; its pipes in the FD store; see [`link`]). After a
//! reboot, and on Windows after any restart (#1178), the block starts it
//! again and reopens the session with `session/resume` (no replay; the
//! transcript is ours) or `session/load` (whose replay is merged in). The restart policy decides whether that
//! happens by itself (`none` and `rerun-ask` wait for "Resume").
//!
//! **What the daemon reaches** (#232): the block types (`agent` and `chat`)
//! and the conversations' operations through `features`, MCP's kinds for
//! them through `mcp::registry`, and what it asks of open blocks and the
//! conversations on this machine through `agent::Agents` ([`register`]).
//! What the rest of the daemon shares with the block stays in `agent`: the
//! agents and their adapters, the hosted gate, pictures, the transcript, a
//! worn recipe and its secrets.
//!
//! This is the crate `arugulad-agent` (#232), with the conversations
//! ([`conversations`]): the binary calls [`register`] before
//! `arugulad_base::main`.

mod background;
pub mod chant;
pub mod conversations;
mod link;
mod mcp_auth;
pub mod ops;
#[cfg(test)]
mod tests;
mod turnwork;

// What the code here names as `crate::…`: the mux's modules and the daemon's,
// as it named them when it was the daemon's.
use arugula_mux::{acl, block, mux, pane, paths, perm, procinfo, provider, shellenv, shim, store, sys, sys::home};
#[cfg(unix)]
use arugulad_base::upload;
use arugulad_base::{
    agent, agent_mentions, agent_mentions::MentionTag, api, board_attach, features, lab_hooks, mcp, review, rules,
    server, task, telemetry, work, worktree,
};

use std::{
    collections::{BTreeMap, VecDeque},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use arugula_proto::{
    Attention, BlockType, Policy,
    api::HistoryKind,
    ask::{self, Ask, AskKind},
};
use futures_util::future::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tracing::{info, warn};

use self::link::{FromAgent, Link, Sink};
use crate::{
    agent::{
        WOKEN, Worn, adapters,
        defs::{self, Def, Kind},
        hosted, images, scrub,
        transcript::{self, Applied, Entry, Transcript},
    },
    block::{Block, BlockCtx, BlockKind, Secrets, no_method},
    review::Runner,
    store::{Event, PaneLog, now_ms},
};

/// Arugula #2426: how long an adapter's install runs before the block says
/// it's still at it.
const STILL_INSTALLING: Duration = Duration::from_secs(15);

/// Entries in the state clients get (the rest are in `capture --text`).
const ENTRIES_IN_STATE: usize = 400;
/// Clients get the new state at most this often while the agent streams.
const PUBLISH_EVERY: Duration = Duration::from_millis(120);

/// An autonomous cycle (the adapter waking the agent for a finished
/// background task) that has sent nothing for this long, and never closed, is
/// over: the block mustn't sit at working forever (#681). `ARUGULA_AUTONOMOUS_QUIET_MS`
/// overrides it, for tests.
fn autonomous_quiet() -> Duration {
    static QUIET: std::sync::OnceLock<Duration> = std::sync::OnceLock::new();
    *QUIET.get_or_init(|| {
        let ms = std::env::var("ARUGULA_AUTONOMOUS_QUIET_MS").ok().and_then(|v| v.parse().ok());
        Duration::from_millis(ms.unwrap_or(60_000))
    })
}
/// How long the agent server may say nothing while a request that opens
/// its session (`session/new`, `load`, `resume` or `fork`) is unanswered:
/// one that never answers mustn't leave the block starting for good
/// (https://app.arugula.io/issues/iss_dbc1393e26549eaa3413372b47da2b2d).
/// It's silence, not the whole wait: a `session/load` of a long
/// conversation replays it before it answers.
const OPEN_WITHIN: Duration = Duration::from_secs(30);
/// The same for `initialize`, which can be slow while an adapter installs.
const INIT_WITHIN: Duration = Duration::from_secs(120);
/// [`INIT_WITHIN`] or [`OPEN_WITHIN`]; `ARUGULA_ACP_STARTUP_MS` sets both,
/// for tests.
fn open_within(init: bool) -> Duration {
    static WITHIN: std::sync::OnceLock<Option<Duration>> = std::sync::OnceLock::new();
    let set = *WITHIN.get_or_init(|| {
        let ms = std::env::var("ARUGULA_ACP_STARTUP_MS").ok().and_then(|v| v.parse().ok());
        ms.map(Duration::from_millis)
    });
    set.unwrap_or(if init { INIT_WITHIN } else { OPEN_WITHIN })
}
/// What the transcript says when the earlier conversation couldn't be
/// reopened and a new one was started in its place.
const RESUME_LOST: &str = "Couldn't resume the earlier conversation; started a new one.";
/// When an agent says "retry shortly".
const RETRY_AFTER: Duration = Duration::from_secs(5);
const MAX_RETRIES: u32 = 12;
/// How often an opened conversation's transcript and holder are checked
/// (M33).
const FOLLOW_EVERY: Duration = Duration::from_secs(1);

/// The tool an agent block's approvals allow without asking (#963): `doc`
/// writes only the Doc's own folder.
const DOC_TOOL: &str = "mcp__arugula__doc";

/// What makes the block again (`layout.json`). Nothing secret.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Config {
    #[serde(flatten)]
    pub def: Def,
    /// Where it works (on its machine, for a VM agent).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// A name the person gave the block (`--title`, `set_title`), shown
    /// instead of the session's own title (#629).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The name its session goes by instead of its title (Arugula #1457):
    /// a chief of staff's, by its project's id, so staff posts reach it
    /// whatever the block or the project is called.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// The character it is, by the row its start was given (Arugula #1910):
    /// `{id, template, zone, project}`, so its calls to control carry the
    /// character's credential after a restart too. No secret.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub character: Option<Value>,
    /// The character it is on calls only (Arugula #2140): a board's lead's
    /// `lead` character, `{id, template, zone, project, session, board,
    /// name}`, which control answered its taking the lead with. Its talker
    /// goes by it; its own calls stay the machine's. No secret.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_character: Option<Value>,
    /// Which recipe a character's block runs now (Arugula #2167): a mark of
    /// the text its first prompt or a later wake gave it, so a wake knows
    /// when Arugula's is newer. Set by the daemon, never a viewer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recipe_mark: Option<String>,
    /// The name a ladder start's answer gave it before its title named it
    /// (Arugula #1788). An @mention by it still reaches the block; it is
    /// shown to no one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
    /// The ACP session, once there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    /// MCP servers the session gets, as ACP takes them (`{name, command,
    /// args, env}` for a stdio one). Their forms and sign-in links come as
    /// questions (M6c).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mcp_servers: Vec<Value>,
    /// What "always allow" allowed; the block answers these itself.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allow: Vec<Rule>,
    /// The first prompt, sent once the session is open (not kept).
    #[serde(default, skip_serializing)]
    pub prompt: Option<String>,
    /// A Claude Code conversation this block opened (M33).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub import: Option<Import>,
    /// Fork the session before reopening it (M33): set by `fork`, cleared
    /// when the fork is made.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fork: bool,
    /// Following a conversation that exists: it's loaded, or the block
    /// stops with the reason. Never a new session. Set by M45b's runner
    /// view (gone with Managoat's runners); kept so a block saved with it
    /// still never starts a new conversation.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub follow: bool,
    /// Started from a chant workspace member (#304): it runs as the
    /// member's agent session and writes a run record per turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chant: Option<chant::Chant>,
    /// Said to a Claude agent after its system prompt: how an A2A task's
    /// work is to be delivered (a pull request, say).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brief: Option<String>,
    /// The git worktree this block owns (AR-2, #1476): closing the block
    /// removes it only if nothing would be lost.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree: Option<crate::worktree::Owned>,
    /// The issue it was started on, and the boards it is on (#372): its
    /// header's chip. Kept, so a restart keeps them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work: Option<board_attach::Work>,
    /// A hosted session's agent (M255): it runs as this session user, never
    /// as the daemon's, and so does the daemon's git in its directory. It
    /// gets no `/mcp`: the daemon's port is closed to it. It gets
    /// `mcp::session`'s server, its project's issues and nothing else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_as: Option<hosted::AsUser>,
}

/// Where an opened conversation came from (M33). Until it's continued the
/// block shows its transcript, read again as it grows; continuing freezes
/// what it had into the block (`imported.json`) and resumes the session.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Import {
    /// Its transcript.
    pub path: String,
    /// `terminal`, `desktop`, `vscode` or `other`.
    #[serde(default)]
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The model of its last reply, set again after resuming (a resume
    /// resets it, S20).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

/// A request this block approves without asking: a tool (by name, else
/// kind), and the exact title (the command line) unless any is fine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub tool: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// The agent server is starting, or the session opening.
    Starting,
    /// Waiting for you.
    Ready,
    /// A turn is running.
    Working,
    /// Not running (after a restart with policy `none`, until "Resume").
    Stopped,
    /// The agent server went away.
    Exited,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Opt {
    pub id: String,
    pub name: String,
    pub kind: String,
}

/// An open `session/request_permission`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Perm {
    /// Its JSON-RPC id, as a string: what `approve`/`deny` take.
    pub id: String,
    #[serde(skip)]
    rpc: Value,
    pub tool_call_id: String,
    pub tool: String,
    pub title: String,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    pub options: Vec<Opt>,
    pub at_ms: u64,
}

/// An open `elicitation/create`.
#[derive(Debug, Clone, PartialEq)]
pub struct Elicit {
    pub ask: Ask,
    rpc: Value,
    /// A URL elicitation's id, which `elicitation/complete` names.
    elicitation_id: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct TurnStat {
    /// Its prompt's first [`TURN_PROMPT_SHOWN`] characters, or [`WOKEN`].
    pub prompt: String,
    pub started_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stop: Option<String>,
    /// This turn's share of the session's cumulative cost.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tokens: Option<Value>,
    /// Its run in the chant workspace's run ledger (#304).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// Whose prompt it was, when that isn't the block's owner (M29): a
    /// hosted session credits a turn typed in its block to them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    #[serde(skip)]
    cost_base: Option<f64>,
}

/// A prompt waiting for the agent: its text, images (M71) by name in the
/// block's folder, and whose it is when that isn't the block's owner
/// (M29): the transcript says so when it's sent, not when it's queued, so
/// a follow-up queued mid-turn is credited to its own author (M255). A
/// mention (#611) carries its tag, so its turn reports `working` when it is
/// sent and `read` when it ends (#540). The replies of one thread that wait
/// together are one prompt (#580), with every one's tag, and so is what
/// woke the block together (#1339), whatever its threads.
#[derive(Debug, Clone, Default)]
pub struct Queued {
    /// The block's handle on it while it waits (Arugula #2279: Send now),
    /// numbered as the log queues it, so a restart numbers it the same;
    /// 0 until it's queued. Not what it is: equality leaves it out.
    pub id: u64,
    pub text: String,
    pub images: Vec<String>,
    pub by: Option<String>,
    pub mention: Vec<MentionTag>,
    /// Who sent it, as a principal (`owner`, `account:…`), when a person
    /// did through the API: only they may send it now (Arugula #2279).
    pub who: Option<String>,
}

impl PartialEq for Queued {
    fn eq(&self, o: &Self) -> bool {
        (&self.text, &self.images, &self.by, &self.mention) == (&o.text, &o.images, &o.by, &o.mention)
    }
}

impl Queued {
    /// Whether `sent` (a `session/prompt` as the log has it, which names
    /// nobody) is this prompt.
    fn is(&self, sent: &Queued) -> bool {
        self.text == sent.text && self.images == sent.images
    }

    /// What the block shows of it while it waits.
    fn label(&self) -> String {
        match self.images.len() {
            0 => self.text.clone(),
            1 => format!("{} [image]", self.text).trim_start().to_owned(),
            n => format!("{} [{n} images]", self.text).trim_start().to_owned(),
        }
    }
}

/// Why we sent a request, for when its answer comes.
#[derive(Debug, Clone, PartialEq)]
enum Purpose {
    Init,
    New,
    /// `merge`: we already have a transcript; fold the replay into it.
    Load {
        merge: bool,
    },
    Resume,
    /// `session/fork` (M33): reopen the new session when it answers.
    Fork,
    SetModel,
    SetMode(String),
    Prompt,
    Other,
}

/// What handling a frame asks for, live (nothing happens while rebuilding
/// from the log).
#[derive(Debug, Clone, PartialEq)]
enum Effect {
    /// The server is initialized: open (or reopen) the session.
    OpenSession,
    /// The session is open (`fresh`: just made).
    SessionOpen { fresh: bool },
    /// Reopening failed: make a new session instead.
    SessionLost(String),
    /// Starting the agent or its session failed: it stops, saying why.
    StartFailed(String),
    /// A turn ended: send what's queued.
    TurnEnded,
    /// A cycle the agent woke for by itself ended: send what's queued
    /// (#716).
    WokenEnded,
    /// A permission request came: answer it if a rule allows it.
    Permission(String),
    /// An agent request we don't serve.
    Unsupported(Value, String),
    /// A tool call finished (for history).
    ToolFinished(String),
    /// The agent said to try the prompt again shortly.
    Retry(Queued),
}

struct Inner {
    cfg: Config,
    t: Transcript,
    /// A `session/load` replay being collected, to merge when it ends.
    replay: Option<Transcript>,
    status: Status,
    error: Option<String>,
    pending: Vec<Perm>,
    /// Open questions and forms.
    asks: Vec<Elicit>,
    ours: BTreeMap<u64, Purpose>,
    next_id: u64,
    agent_info: Value,
    caps: Value,
    /// The session's own title, as the adapter last said it. The person's is
    /// `cfg.title`, which outranks it.
    title: Option<String>,
    prompt_id: Option<u64>,
    /// The turn's result has come (claude-agent-acp's closing `usage_update`,
    /// the only one with a cost) but its `session/prompt` has not been
    /// answered: the adapter holds it open for background subagents.
    result_in: bool,
    /// The last out-of-turn frame of a cycle the agent started itself, woken
    /// by a finished background task; it ends with an autonomous
    /// `usage_update`, a prompt of ours, or [`autonomous_quiet`].
    autonomous_at: Option<std::time::Instant>,
    /// Our prompt is out, and the agent's last word was a cycle's result
    /// that isn't its own (a task notification's): claude-agent-acp took
    /// the turn's result for that cycle's and won't answer the prompt
    /// (#1455). Quiet past [`autonomous_quiet`], the turn is let go.
    stray_at: Option<std::time::Instant>,
    /// The turn was let go that way: the `cancelled` that answers it is its
    /// end, not a stop.
    let_go: bool,
    /// When the agent last sent anything, for how long a turn has said
    /// nothing (#1455).
    heard_ms: Option<u64>,
    /// The last request that starts the agent or opens its session, and
    /// when it went or the agent last sent anything since: silent past
    /// [`open_within`], it's given up on.
    opening: Option<(u64, u64)>,
    /// What it left running in the background (#606): it carries on when
    /// they end, so `wait --idle` waits.
    background: background::Background,
    queue: VecDeque<Queued>,
    /// The last queued message's id ([`Queued::id`]).
    queued_ids: u64,
    /// The mentions whose turn is running (#611), told `read` when it ends.
    mention_turn: Vec<MentionTag>,
    /// The error the last turn's `session/prompt` was answered with, if it
    /// failed (Arugula #1822): "Internal error: Credit balance is too low".
    turn_error: Option<String>,
    /// A failed turn was told to its mentions' rooms (Arugula #1822), and no
    /// turn has ended well since: the streak's next failures say nothing.
    failing: bool,
    cost: Option<f64>,
    currency: Option<String>,
    turns: Vec<TurnStat>,
    last_stop: Option<String>,
    /// A turn was outstanding when the server we followed went away.
    interrupted: bool,
    /// The daemon restarted under a turn (or a question) that was
    /// outstanding (#680): the block asks whether to go on, until someone
    /// sends the agent anything.
    cut: bool,
    /// Someone restarted it (Arugula #2289): the server that starts next
    /// is that restart's, which the transcript has said already.
    restarting: bool,
    log: Option<PaneLog>,
    link: Option<Link>,
    /// A VM agent's MCP relay (#59); it lasts as long as the block.
    relay: Option<crate::mcp::relay::Relay>,
    /// Bumped for each server started, so a dead one's last words are
    /// ignored.
    generation: u64,
    pid: Option<u32>,
    reported: Option<Attention>,
    /// How many turns had started when the attention was last reported.
    reported_turns: usize,
    /// The transcript window clients were last sent, as where it starts and
    /// a hash of each entry (#713): the next state goes as what changed.
    sent: (usize, Vec<u64>),
    closing: bool,
    /// While rebuilding from the log, effects aren't acted on.
    live: bool,
    /// An imported conversation was frozen into the block (M33).
    frozen: bool,
    /// Who else holds an imported conversation now (M33).
    held: Option<crate::conversations::Live>,
    /// The transcript's size and mtime when last read.
    import_stamp: Option<(u64, std::time::SystemTime)>,
    /// The transcript as read so far (#80).
    follow: crate::conversations::convert::Follow,
    /// The transcript of a session this block runs, read for its context
    /// window only (#397), with where it is and when it was last looked for.
    live_ctx: crate::conversations::convert::Follow,
    live_ctx_path: Option<PathBuf>,
    live_ctx_looked: u32,
    live_ctx_stamp: Option<(u64, std::time::SystemTime)>,
    /// Its session's subagents' transcripts, followed for what they cost
    /// (#398).
    subagents: crate::conversations::spend::Subagents,
    /// The session's `configOptions` (for choosing a model).
    config_options: Value,
    /// The permission modes the session offers (`modes.availableModes`'
    /// ids), from `session/new`, `load` and `resume`.
    modes: Vec<String>,
    /// Why the permission mode asked for isn't the one it's in (Arugula
    /// #1584): a warning on the block, not an error. A turn that ends is
    /// done whatever mode it ran in.
    mode_warning: Option<String>,
    /// The model the agent says it answers with (claude-agent-acp's
    /// `usage_update` `_meta` `_claude/model`), once it has (Arugula #215).
    served_model: Option<String>,
    /// The context window claude-agent-acp says the session has (#444),
    /// from a turn's result: what the transcript can't say.
    engine_window: Option<u64>,
    /// The agent answered the switch to the block's own model (`def.model`):
    /// until then, the model it's on isn't the one it'll answer with.
    model_settled: bool,
    /// Its adapter isn't installed, or has no Node (#111): what to show
    /// (`adapters::Status::json`), until it starts.
    adapter: Option<Value>,
    /// M44: the Managoat agent it wears, once put on (in memory only: its
    /// MCP servers' values may be secrets). Put on again after a restart.
    worn: Option<Arc<dyn Worn>>,
    /// Putting it on now.
    wearing: bool,
    /// #161: waiting for this host's shell environment before spawning.
    awaiting_shell: bool,
    /// Arugula #2426: installing its missing adapter before it starts.
    installing: bool,
    /// Its start just installed the adapter: still missing, it says so.
    adapter_installed: bool,
    /// #128: Arugula's own MCP token, when it goes by reference (a local
    /// Claude Code), to keep out of logs too.
    token: Option<String>,
    /// #379: which login its Claude Code uses and how to log in to it,
    /// said when a turn fails on authentication.
    login: Option<String>,
    /// #1821: the credential its Claude Code signs in with, "Claude login"
    /// or "API key", said where it starts.
    credential: Option<String>,
    /// #304: the chant run ledger's writer, for an agent started from a
    /// workspace member.
    runs: Option<mpsc::UnboundedSender<chant::Write>>,
    /// #304: the run of a prompt the agent asked to retry, for when it goes
    /// again.
    carry_run: Option<String>,
    /// #590: the run id picked for the prompt just sent (its trailer is in
    /// the prompt), for its `runs start`.
    next_run: Option<String>,
    /// M185, on a hosted box: the platform's turn for the prompt out now,
    /// whether the next one is being asked about, and the actor's own
    /// channel, for the answer.
    hosted_turn: Option<String>,
    gating: bool,
    /// A thread session's next turn is being checked against the project's
    /// standing grant (`work::session_turn`).
    checking_turn: bool,
    /// Until when that check's yes holds.
    turn_allowed: Option<std::time::Instant>,
    to_self: Option<mpsc::UnboundedSender<Msg>>,
    /// The kind of credential its last turn ran on, which it's started
    /// holding (else the box's last Claude turn's).
    hosted_auth: Option<hosted::Auth>,
    /// Arugula #2392: its MCP servers as Claude Code last listed them (a
    /// turn's `system/init`).
    mcp_seen: Vec<mcp_auth::Server>,
    /// Arugula #2414: the servers it asked to sign in to (it called Claude
    /// Code's sign-in stub for each), by their tools' name: shown even when
    /// hidden, until they're signed in to.
    mcp_needed: Vec<String>,
    /// Servers from your settings it reopened its session with to sign in
    /// to them (their configs, so in memory only).
    sign_in: Vec<Value>,
    /// The ones asked for whose sign-in hasn't come back as a link yet.
    signing: Vec<String>,
    /// Sign in waits for the turn (and what it left running) to end: the
    /// reopen starts Claude Code's query again.
    sign_in_waiting: bool,
}

enum Msg {
    /// A frame from the agent: its generation, and when it was logged.
    Frame(u64, Value, u64),
    Closed(u64, String),
    /// Something changed outside the actor (a method call).
    Changed,
    /// M185: what the platform said about the next turn on a hosted box:
    /// its turn, or why it can't run.
    Gated(Result<hosted::Given, String>),
    TurnChecked(Result<(), String>),
}

/// Whose the agent block's operations are (`impl Handle<AgentBlock> for
/// ConversationsList`), and what it registers.
pub struct AgentBlock;

/// Puts the agent and chat blocks in the daemon, with the conversations'
/// operations and MCP's kinds for them. Call it before `main`.
pub fn register() {
    crate::features::register(Box::new(AgentBlock));
    crate::agent::install(Box::new(AgentBlock));
    ops::register();
}

impl crate::features::Feature for AgentBlock {
    fn kinds(&self, kinds: &mut crate::block::BlockKinds, cx: &crate::features::KindsCx) {
        let agent = AgentKind { mcp: cx.mcp.clone(), secrets: cx.secrets.clone(), rules: cx.rules.clone() };
        kinds.add(BlockType::Agent, agent);
        kinds.add(BlockType::Chat, ChatKind { rules: cx.rules.clone() });
    }

    fn routes(&self, r: axum::Router<Arc<crate::server::App>>) -> axum::Router<Arc<crate::server::App>> {
        use arugula_proto::op::ops::{
            ConversationContinue, ConversationOpen, ConversationSessionSignal, ConversationsList, ConversationsViewSet,
            PaneConversationOf, PaneRestartAgent, PaneSessionSignal,
        };
        use arugulad_base::ops::OpRoutes;
        r.op_of::<ConversationsList, AgentBlock>()
            .op_of::<ConversationOpen, AgentBlock>()
            .op_of::<ConversationContinue, AgentBlock>()
            .op_of::<ConversationsViewSet, AgentBlock>()
            .op_of::<PaneSessionSignal, AgentBlock>()
            .op_of::<ConversationSessionSignal, AgentBlock>()
            .op_of::<PaneConversationOf, AgentBlock>()
            .op_of::<PaneRestartAgent, AgentBlock>()
    }
}

impl crate::agent::Agents for AgentBlock {
    fn open_transcripts(&self) -> Vec<arugulad_base::hosted::archive::Closed> {
        open_transcripts()
    }

    fn sessions(&self) -> Arc<dyn crate::mux::Conversations> {
        Arc::new(crate::conversations::ClaudeConversations)
    }

    fn conversation_titles(&self, ids: &[String]) -> std::collections::HashMap<String, String> {
        let all = crate::conversations::Index::global().lock().unwrap().scan();
        all.into_iter().filter(|c| ids.contains(&c.id)).map(|c| (c.id, c.title)).collect()
    }

    fn continue_with<'a>(
        &'a self,
        app: &'a crate::server::App,
        id: &'a str,
        prompt: &'a str,
    ) -> futures_util::future::BoxFuture<'a, Result<arugula_proto::PaneId, String>> {
        Box::pin(ops::continue_with(app, id, prompt))
    }
}

/// The agent type's kind: what an agent block is given beside what every
/// block is, so the daemon's core never carries it.
pub struct AgentKind {
    /// How an agent reaches the daemon's MCP server (M16).
    pub mcp: Option<crate::mcp::Link>,
    /// Where agents in VMs get their credentials from.
    pub secrets: Secrets,
    /// Standing permission rules (#166).
    pub rules: Arc<crate::rules::Rules>,
}

impl BlockKind for AgentKind {
    fn create(&self, ctx: BlockCtx, config: Value) -> Result<Arc<dyn Block>, String> {
        if config["chat"] == true {
            return Err("a chat is a block of its own: open a chat block".into());
        }
        let new = !ctx.restoring;
        // What it runs, for telemetry's count (M101): its kind and command.
        let agent = config["agent"].as_str().unwrap_or("claude").to_owned();
        let command: Vec<String> = match &config["command"] {
            Value::String(c) => defs::split_command(c),
            v => serde_json::from_value(v.clone()).unwrap_or_default(),
        };
        let ctx =
            AgentCtx { block: ctx, mcp: self.mcp.clone(), secrets: self.secrets.clone(), rules: self.rules.clone() };
        let made = Agent::create(ctx, config)?;
        if new {
            crate::telemetry::agent_started(crate::telemetry::runtime(&agent, &command));
        }
        Ok(made)
    }

    fn stored_text(&self, dir: &Path) -> Option<String> {
        transcript_of(dir)
    }
}

/// The chat type's kind: a plain conversation with a model, run by the
/// agent block's code as Claude Code with every tool off ([`defs::chat_meta`]),
/// in a folder of the block's own, with no MCP servers (not Arugula's
/// either). Its stored text is [`AgentKind`]'s (the folder says `chat`).
pub struct ChatKind {
    pub rules: Arc<crate::rules::Rules>,
}

/// The folder a chat's session works in: the block's own, which nothing
/// else uses (no repo, no project).
const CHAT_DIR: &str = "chat";

impl BlockKind for ChatKind {
    fn create(&self, ctx: BlockCtx, config: Value) -> Result<Arc<dyn Block>, String> {
        if ctx.sprite.is_some() {
            return Err("a chat runs on a machine's own daemon, not in a VM".into());
        }
        let config = chat_config(&ctx.dir, &config, ctx.restoring)?;
        let ctx = AgentCtx { block: ctx, mcp: None, secrets: Secrets::default(), rules: self.rules.clone() };
        Agent::create(ctx, config)
    }
}

/// A chat's config, from what it was opened (or saved) with: Claude Code,
/// its model, title, first prompt and login, and, when it's restored, its
/// session. Everything that gives an agent tools or a place to work is
/// left out, and its directory is always the block's own.
fn chat_config(dir: &Path, c: &Value, restoring: bool) -> Result<Value, String> {
    if !matches!(c["agent"].as_str(), None | Some("claude")) {
        return Err(defs::CHAT_CLAUDE_ONLY.into());
    }
    let cwd = dir.join(CHAT_DIR);
    std::fs::create_dir_all(&cwd).map_err(|e| format!("the chat's folder: {e}"))?;
    let mut out = json!({ "agent": "claude", "chat": true, "cwd": cwd.display().to_string() });
    let keep: &[&str] = if restoring {
        &["model", "title", "claude_config_dir", "session_id"]
    } else {
        &["model", "title", "prompt", "claude_config_dir"]
    };
    for k in keep {
        if let Some(v) = c.get(*k).filter(|v| !v.is_null()) {
            out[*k] = v.clone();
        }
    }
    Ok(out)
}

/// What an agent block gets: the block's own, and what its kind holds.
#[derive(Clone)]
struct AgentCtx {
    block: BlockCtx,
    mcp: Option<crate::mcp::Link>,
    secrets: Secrets,
    rules: Arc<crate::rules::Rules>,
}

impl std::ops::Deref for AgentCtx {
    type Target = BlockCtx;
    fn deref(&self) -> &BlockCtx {
        &self.block
    }
}

pub struct Agent {
    ctx: AgentCtx,
    inner: Arc<Mutex<Inner>>,
    tx: mpsc::UnboundedSender<Msg>,
    /// A chat block ([`ChatKind`]), for good.
    chat: bool,
}

/// Every agent block made, for [`open_transcripts`]: a block the mux let go
/// of is gone from it.
static OPEN: Mutex<Vec<std::sync::Weak<Agent>>> = Mutex::new(Vec::new());

/// What each open agent block would leave if it closed now (Arugula #209):
/// a hosted box archives these before a rebuild takes it.
pub fn open_transcripts() -> Vec<arugulad_base::hosted::archive::Closed> {
    let open: Vec<Arc<Agent>> = {
        let mut all = OPEN.lock().unwrap();
        all.retain(|a| a.strong_count() > 0);
        all.iter().filter_map(std::sync::Weak::upgrade).collect()
    };
    open.iter().filter(|a| !a.inner.lock().unwrap().closing).map(|a| a.transcript()).collect()
}

/// Every open agent block says its state again (Arugula #2414: the hidden
/// servers changed).
fn everyone_changed() {
    let open: Vec<Arc<Agent>> = OPEN.lock().unwrap().iter().filter_map(std::sync::Weak::upgrade).collect();
    for a in open {
        a.changed();
    }
}

fn is_finished_stop(s: &str) -> bool {
    !matches!(s, "cancelled")
}

fn rpc_key(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        v => v.to_string(),
    }
}

impl Inner {
    fn new(cfg: Config, log: Option<PaneLog>) -> Self {
        Self {
            cfg,
            t: Transcript::default(),
            replay: None,
            status: Status::Starting,
            error: None,
            pending: vec![],
            asks: vec![],
            ours: BTreeMap::new(),
            next_id: 1,
            agent_info: Value::Null,
            caps: Value::Null,
            title: None,
            prompt_id: None,
            result_in: false,
            autonomous_at: None,
            stray_at: None,
            let_go: false,
            heard_ms: None,
            opening: None,
            mcp_seen: vec![],
            mcp_needed: vec![],
            sign_in: vec![],
            signing: vec![],
            sign_in_waiting: false,
            background: Default::default(),
            queue: VecDeque::new(),
            mention_turn: vec![],
            queued_ids: 0,
            turn_error: None,
            failing: false,
            cost: None,
            currency: None,
            turns: vec![],
            last_stop: None,
            interrupted: false,
            cut: false,
            restarting: false,
            log,
            link: None,
            relay: None,
            generation: 0,
            pid: None,
            reported: None,
            reported_turns: 0,
            sent: (0, Vec::new()),
            closing: false,
            live: false,
            frozen: false,
            held: None,
            import_stamp: None,
            follow: Default::default(),
            live_ctx: crate::conversations::convert::Follow::context_only(),
            live_ctx_path: None,
            live_ctx_looked: 0,
            live_ctx_stamp: None,
            subagents: Default::default(),
            config_options: Value::Null,
            modes: vec![],
            mode_warning: None,
            served_model: None,
            engine_window: None,
            model_settled: false,
            adapter: None,
            worn: None,
            wearing: false,
            awaiting_shell: false,
            installing: false,
            adapter_installed: false,
            token: None,
            login: None,
            credential: None,
            runs: None,
            carry_run: None,
            next_run: None,
            hosted_turn: None,
            gating: false,
            checking_turn: false,
            turn_allowed: None,
            to_self: None,
            hosted_auth: None,
        }
    }

    /// Log a frame at `at`: the time it's taken at live too, so a
    /// transcript rebuilt from the log has the same times as the live one.
    fn write_log(&mut self, d: &str, m: &Value, at: u64) {
        if let Some(log) = self.log.as_mut() {
            let mut line = json!({ "t": at, "d": d, "m": m }).to_string().into_bytes();
            line.push(b'\n');
            if let Err(e) = log.append(&line) {
                warn!(error = %e, "can't write the agent log");
            }
        }
    }

    fn note(&mut self, e: Value) {
        let at = now_ms();
        self.write_log("note", &e, at);
        self.on_note(&e, at);
    }

    /// Queue a prompt for the agent. It's in the log, so a prompt queued
    /// while the agent is down survives a daemon restart; sending it takes
    /// it off (see `session/prompt` in `on_out`).
    fn enqueue(&mut self, q: &Queued, front: bool) {
        let mut e = json!({ "e": "queue", "text": q.text, "images": q.images, "front": front });
        if let Some(by) = &q.by {
            e["by"] = json!(by);
        }
        if let Some(who) = &q.who {
            e["who"] = json!(who);
        }
        match q.mention.as_slice() {
            [] => {}
            [m] => e["mention"] = m.to_json(),
            // A wake's (#1339).
            all => e["mentions"] = all.iter().map(MentionTag::to_json).collect(),
        }
        self.note(e);
    }

    /// Send `q` as a turn's prompt, `blocks` its content. Whose it is goes
    /// in the transcript first (M29), now that it's this turn's (M255).
    fn send_prompt(&mut self, q: &Queued, blocks: Vec<Value>) {
        if let Some(by) = &q.by {
            self.note(json!({ "e": "from", "by": by }));
        }
        let session = self.session();
        self.request("session/prompt", json!({ "sessionId": session, "prompt": blocks }));
    }

    /// The MCP servers a session gets: the block's own, and Arugula's
    /// (M16), scoped to the block's tab. Over HTTP on loopback when the
    /// agent takes it, else `arugula mcp` on stdio with the token in its
    /// environment. A VM's agent can't reach the host, so it gets a client
    /// for the relay the daemon opens into its VM (#59).
    fn servers(&self, ctx: &AgentCtx) -> Vec<Value> {
        // A chat has no tools, and no MCP servers to bring any.
        if self.cfg.def.chat {
            return vec![];
        }
        let mut list = self.cfg.mcp_servers.clone();
        // A worn recipe's (M76; M44 for Managoat agents), values resolved.
        if let Some(w) = &self.worn {
            let extra: Vec<Value> =
                w.servers().iter().filter(|s| !list.iter().any(|o| o["name"] == s["name"])).cloned().collect();
            list.extend(extra);
        }
        // Arugula #2392: a server from your settings it's signing in to.
        let signing: Vec<Value> =
            self.sign_in.iter().filter(|s| !list.iter().any(|o| o["name"] == s["name"])).cloned().collect();
        list.extend(signing);
        // A hosted session's agent (only those have `run_as`) gets no
        // `/mcp`, which drives panes as the daemon: it gets the session
        // server, two tools for its project's issues, which says who is
        // calling by the socket it calls from, so there's no token to
        // leak onto a command line. Over HTTP only.
        if self.cfg.run_as.is_some() {
            let taken = list.iter().any(|s| s["name"] == crate::mcp::SERVER_NAME);
            list.extend(crate::mcp::session::entry(self.caps["mcpCapabilities"]["http"] == true && !taken));
            return list;
        }
        let Some(link) = ctx.mcp.as_ref() else { return list };
        if list.iter().any(|s| s["name"] == crate::mcp::SERVER_NAME) {
            return list;
        }
        if ctx.sprite.is_some() {
            list.push(crate::mcp::relay::server_entry(ctx.id));
            return list;
        }
        // #128: the SDK puts Claude Code's MCP config on its command line,
        // which anyone on the machine can read; Claude Code expands `${…}`
        // there itself (M44), so a local Claude Code gets a reference, and
        // the token is in its adapter's environment ([`MCP_TOKEN_ENV`]).
        // Other agents get the token itself, as before.
        let token = if by_reference(&self.cfg.def, ctx) {
            format!("${{{MCP_TOKEN_ENV}}}")
        } else {
            link.tokens.block_token(ctx.id)
        };
        list.push(if self.caps["mcpCapabilities"]["http"] == true {
            json!({
                "type": "http",
                "name": crate::mcp::SERVER_NAME,
                "url": link.url,
                "headers": [{ "name": "Authorization", "value": format!("Bearer {token}") }],
            })
        } else {
            json!({
                "name": crate::mcp::SERVER_NAME,
                "command": link.cli.display().to_string(),
                "args": ["mcp", "--socket", link.socket.display().to_string()],
                "env": [{ "name": "ARUGULA_MCP_TOKEN", "value": token }],
            })
        });
        list
    }

    /// The MCP servers this agent is started with, by name, and whether
    /// Arugula's own is among them; when it isn't, why (Arugula #836).
    /// No values: a token or a header never leaves in it.
    fn mcp_report(&self, ctx: &AgentCtx) -> Value {
        let servers: Vec<String> =
            self.servers(ctx).iter().filter_map(|s| s["name"].as_str().map(str::to_owned)).collect();
        let arugula = servers.iter().any(|n| n == crate::mcp::SERVER_NAME);
        let note = if arugula {
            None
        } else if self.cfg.def.chat {
            Some("A chat has no tools, so none of Arugula's MCP server: it can't reach issues, boards or threads")
        } else if self.cfg.run_as.is_some() {
            Some("This session's agent gets Arugula's MCP only over HTTP, and this agent or box doesn't offer it")
        } else {
            Some("Arugula's MCP server isn't given to this agent: it has no tools to reach issues, boards or threads")
        };
        json!({ "servers": servers, "arugula": arugula, "note": note })
    }

    /// Arugula #2392: each MCP server that needs a sign-in, for the block's
    /// strip: `needs` (Sign in), `after_turn` (asked for while it works),
    /// `starting` (its session reopening), `open` (its link has come:
    /// `url`, answered as `ask`) or `opened` (the link was opened; it
    /// finishes when the server connects). A claude.ai connector signs in
    /// on claude.ai (`claude_ai`), and an agent on a VM can't. `machine`
    /// is where the sign-in page must be finished: its callback is on
    /// localhost here. Arugula #2414: one `hidden` on this machine
    /// is left off the strip unless the agent `needed` it.
    fn mcp_auth(&self, ctx: &AgentCtx) -> Value {
        let mut servers = vec![];
        let hidden = mcp_auth::hidden(&ctx.state_dir);
        for s in self.mcp_seen.iter().filter(|s| s.status == "needs-auth") {
            let ask = self.asks.iter().find(|a| Self::oauth_of(a) == Some(s.name.as_str()));
            let (phase, url) = match ask {
                Some(a) if a.ask.accepted => ("opened", a.ask.url.clone()),
                Some(a) => ("open", a.ask.url.clone()),
                None if self.signing.contains(&s.name) && self.sign_in_waiting => ("after_turn", None),
                None if self.signing.contains(&s.name) => ("starting", None),
                None => ("needs", None),
            };
            let claude_ai = s.source.as_deref() == Some("claudeai");
            servers.push(json!({
                "name": s.name,
                "source": s.source,
                "phase": phase,
                "url": if claude_ai { Some(mcp_auth::CLAUDE_AI_CONNECTORS.to_owned()) } else { url },
                "ask": ask.map(|a| &a.ask.id),
                "claude_ai": claude_ai,
                "why_not": (ctx.sprite.is_some() && !claude_ai).then_some("Its Claude Code runs on a VM, which a sign-in page can't call back to"),
                "hidden": hidden.contains(&s.name),
                "needed": self.mcp_needed.contains(&mcp_auth::tool_name(&s.name)),
            }));
        }
        if servers.is_empty() {
            return Value::Null;
        }
        json!({ "servers": servers, "machine": arugulad_base::hostname() })
    }

    /// What never goes into the log or the transcript: a worn agent's
    /// secrets, and Arugula's own token where it went by reference.
    fn secrets(&self) -> Vec<String> {
        let mut out: Vec<String> = self.worn.as_ref().map(|w| w.secrets().to_vec()).unwrap_or_default();
        out.extend(self.token.clone());
        out.extend(self.sign_in.iter().flat_map(mcp_auth::secrets_of));
        out
    }

    /// Send a frame: log it, account for it, then write it.
    fn out(&mut self, frame: Value) {
        let secrets = self.secrets();
        let at = now_ms();
        self.write_log("out", &without_images(&redacted(&frame, &secrets)), at);
        self.on_out(&frame, at);
        if let Some(link) = &self.link {
            link.send(frame.to_string().into_bytes());
        }
    }

    fn request(&mut self, method: &str, params: Value) -> u64 {
        let id = self.next_id;
        self.out(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        id
    }

    fn notify(&mut self, method: &str, params: Value) {
        self.out(json!({ "jsonrpc": "2.0", "method": method, "params": params }));
    }

    /// #163: put the session in the permission mode it was asked for.
    /// Again on each reopen: a resumed session starts in its default.
    /// M76: else the mode a recipe asks for.
    fn put_in_mode(&mut self) {
        let mode = self
            .cfg
            .def
            .permission_mode
            .clone()
            .or_else(|| self.worn.as_ref().and_then(|w| w.permission_mode()).map(str::to_owned));
        let Some(mode) = mode else { return };
        match agent_mode(self.cfg.def.agent, &mode, &self.modes) {
            Ok(id) => {
                let session = self.session();
                self.request("session/set_mode", json!({ "sessionId": session, "modeId": id }));
            }
            Err(why) => self.note(json!({ "e": "mode_unavailable", "mode": mode, "why": why })),
        }
    }

    fn session(&self) -> Value {
        self.cfg.session_id.clone().map(Value::String).unwrap_or(Value::Null)
    }

    // ---- frames, live or from the log -----------------------------------

    fn on_note(&mut self, e: &Value, at: u64) {
        match e["e"].as_str().unwrap_or("") {
            "queue" => {
                let mut q = Queued {
                    id: 0,
                    text: e["text"].as_str().unwrap_or_default().to_owned(),
                    images: strings(&e["images"]),
                    by: e["by"].as_str().map(str::to_owned),
                    mention: mentions_of(e),
                    who: e["who"].as_str().map(str::to_owned),
                };
                self.queued_ids += 1;
                q.id = self.queued_ids;
                match e["front"].as_bool() {
                    Some(true) => self.queue.push_front(q),
                    _ => {
                        // #580: a reply to a thread that has replies waiting
                        // joins them, oldest first; both live and in a log's
                        // replay, so the queue comes out the same.
                        let joined = match (q.mention.as_slice(), q.images.is_empty()) {
                            ([tag], true) => self.queue.iter_mut().any(|w| {
                                w.images.is_empty() && agent_mentions::absorb(&mut w.text, &mut w.mention, tag)
                            }),
                            _ => false,
                        };
                        if !joined {
                            self.queue.push_back(q)
                        }
                    }
                }
            }
            "queue_clear" => self.queue.clear(),
            // Arugula #2392: Sign in on a server, now or after the turn.
            "mcp_sign_in" if e["after_turn"] == true => {
                let server = e["server"].as_str().unwrap_or("the server");
                self.t.note(format!("Signs in to {server} after this turn{}", by_of(e)), at);
            }
            "mcp_sign_in" => {
                let server = e["server"].as_str().unwrap_or("the server");
                self.t.note(format!("Signing in to {server}{}", by_of(e)), at);
            }
            "mcp_sign_in_start" => {
                self.t.note("Claude Code starts again on this conversation, with the server to sign in to", at);
            }
            // #1455: the agent's turn ended but its prompt was never
            // answered, so it was let go (`session/cancel`).
            "let_go" => {
                self.let_go = true;
                self.t.note("The turn ended without Claude Code saying so; Arugula closed it", at);
            }
            // Arugula #2279: Send now, on a queued message: it goes first,
            // and the turn that was running was stopped for it.
            "interrupt" => {
                if let Some(i) = self.queue.iter().position(|q| Some(q.id) == e["id"].as_u64())
                    && let Some(q) = self.queue.remove(i)
                {
                    self.queue.push_front(q);
                }
                if e["stopped"] == true {
                    self.t.note("Interrupted to send a queued message now", at);
                }
            }
            "login" => self.login = e["login"].as_str().map(str::to_owned),
            // Arugula #2426: its missing adapter installed by its start.
            "installing" => {
                self.status = Status::Starting;
                self.error = None;
                self.adapter = None;
                self.t.note(format!("Installing {}'s adapter…", e["label"].as_str().unwrap_or("its agent")), at);
            }
            "still_installing" => self.t.note(
                format!(
                    "Still installing {}'s adapter: npm can take a few minutes (it gives up after {} s)",
                    e["label"].as_str().unwrap_or("its agent"),
                    e["secs"].as_u64().unwrap_or_default()
                ),
                at,
            ),
            "installed" => self.t.note(
                format!(
                    "Installed {}'s adapter {}",
                    e["label"].as_str().unwrap_or("its agent"),
                    e["version"].as_str().unwrap_or_default()
                )
                .trim_end()
                .to_owned(),
                at,
            ),
            // #1821: said once, and again only when it changes.
            "credential" => {
                let c = e["credential"].as_str().map(str::to_owned);
                if c.is_some() && c != self.credential {
                    let how = match c.as_deref() {
                        Some("API key") => "an API key (ANTHROPIC_API_KEY), billed to its API account",
                        _ => "your Claude login",
                    };
                    self.t.note(format!("Claude Code signs in with {how}"), at);
                }
                self.credential = c;
            }
            // #1584: a mode this agent hasn't, said and not sent.
            "mode_unavailable" => {
                let text = format!(
                    "Permission mode {} isn't available for this agent: {}",
                    e["mode"].as_str().unwrap_or("?"),
                    e["why"].as_str().unwrap_or("it didn't offer it"),
                );
                self.t.note(text.clone(), at);
                self.mode_warning = Some(text);
            }
            "spawn" => {
                // A new server: nothing outstanding carries over. (An old
                // Managoat block's turn wasn't cut: it went on there.)
                self.background.clear();
                self.close_woken(at);
                let cut_now = e["fountain"] != true
                    && (self.prompt_id.is_some() || !self.pending.is_empty() || !self.asks.is_empty());
                if cut_now {
                    self.interrupted = true;
                    self.cut = true;
                }
                self.ours.clear();
                self.pending.clear();
                self.asks.clear();
                self.prompt_id = None;
                self.replay = None;
                self.status = Status::Starting;
                self.error = None;
                self.mode_warning = None;
                self.adapter = None;
                let just_continued =
                    matches!(self.t.entries.last(), Some(Entry::Note { text, .. }) if text == "Continued in Arugula");
                // A block opened on a session it has no transcript of (a
                // followed conversation) didn't start before: it loads the
                // session, which replays it.
                let restarted = std::mem::take(&mut self.restarting);
                if e["resume"].as_bool() == Some(true) && !just_continued && !restarted && !self.t.entries.is_empty() {
                    self.t.note("Started the agent again", at);
                    if cut_now {
                        self.t.note("The daemon restarted during this turn", at);
                    }
                }
            }
            "exit" | "stopped" | "restart" => {
                self.background.clear();
                self.signing.clear();
                self.sign_in_waiting = false;
                self.close_woken(at);
                if self.prompt_id.is_some() {
                    self.interrupted = true;
                }
                self.ours.clear();
                self.pending.clear();
                self.asks.clear();
                self.prompt_id = None;
                self.replay = None;
                let why = e["why"].as_str().unwrap_or("stopped").to_owned();
                if e["e"] == "restart" {
                    // Arugula #2289: what it was doing is cut off, and the
                    // same conversation reopens; what's queued is sent then.
                    let cut = if e["working"] == true { ", cutting its turn off" } else { "" };
                    self.t.note(format!("Restarted the agent{}{cut}", by_of(e)), at);
                    self.restarting = true;
                    self.cut = false;
                    self.status = Status::Stopped;
                    self.error = None;
                    self.adapter = None;
                } else if e["e"] == "exit" && e["closing"].as_bool() != Some(true) {
                    self.t.note(format!("The agent {why}"), at);
                    self.status = Status::Exited;
                    self.error = Some(format!("the agent {why}"));
                    self.adapter = e.get("adapter").filter(|a| !a.is_null()).cloned();
                } else {
                    self.status = Status::Stopped;
                }
            }
            "deny" => {
                let title = e["title"].as_str().unwrap_or("that");
                let by = by_of(e);
                match e["reason"].as_str().filter(|r| !r.is_empty()) {
                    Some(r) => self.t.note(format!("Denied {title}{by}: {r}"), at),
                    None => self.t.note(format!("Denied {title}{by}"), at),
                }
            }
            "from" => {
                let who = e["by"].as_str().unwrap_or("someone");
                self.t.note(format!("A follow-up from {who}"), at);
            }
            "approve" => {
                let title = e["title"].as_str().unwrap_or("that");
                let how = e["how"].as_str().unwrap_or("once");
                let text = match how {
                    "rule" => format!("Allowed {title} (always allowed)"),
                    "standing" => format!("Allowed {title} (standing rule: {})", e["rule"].as_str().unwrap_or("?")),
                    "builtin" => format!("Allowed {title} (allowed by Arugula)"),
                    "session" => format!("Allowed {title} (a session on its box)"),
                    "always" => format!("Allowed {title}, and always from now on"),
                    "standing-new" => {
                        format!("Allowed {title}, and from now on: {}", e["rule"].as_str().unwrap_or("?"))
                    }
                    _ => format!("Allowed {title}"),
                };
                self.t.note(format!("{text}{}", by_of(e)), at);
            }
            // An old Managoat block's Wake and Terminate. (`remote` and
            // `remote_done`, from before those, are ignored.)
            "fountain" => {
                let text = e["text"].as_str().unwrap_or_default();
                self.t.note(format!("{text}{}", by_of(e)), at);
            }
            "answered" => {
                let text = e["summary"].as_str().unwrap_or("");
                self.t.note(format!("Answered{}: {text}", by_of(e)), at);
            }
            "skipped" => {
                let what = e["question"].as_str().unwrap_or("the question");
                self.t.note(format!("Skipped{}: {what}", by_of(e)), at);
            }
            "dismissed" => {
                let key = e["id"].as_str().unwrap_or_default();
                self.asks.retain(|a| a.ask.id != key);
            }
            "imported" => {
                // What the conversation had before it was continued here.
                let entries = e["file"]
                    .as_str()
                    .and_then(|f| std::fs::read(f).ok())
                    .and_then(|b| serde_json::from_slice::<Vec<Entry>>(&b).ok())
                    .unwrap_or_default();
                self.t = Transcript::from_entries(entries);
                self.frozen = true;
                // No longer following whoever else has it.
                self.held = None;
                self.follow = Default::default();
                self.status = Status::Stopped;
                self.t.note("Continued in Arugula", at);
            }
            // A request that starts it, given up on after [`open_within`]:
            // a late answer is ignored.
            "unanswered" => {
                let purpose = e["id"].as_u64().and_then(|id| self.ours.remove(&id));
                if matches!(purpose, Some(Purpose::Load { .. } | Purpose::Resume)) {
                    self.replay = None;
                    if !self.cfg.follow {
                        self.t.note(RESUME_LOST, at);
                    }
                }
            }
            "error" => {
                let msg = e["message"].as_str().unwrap_or("error").to_owned();
                self.t.note(msg.clone(), at);
                self.error = Some(msg);
            }
            // #304: the turn's run in the chant workspace's ledger.
            "run" => {
                if let Some(t) = self.turns.last_mut().filter(|t| t.run.is_none()) {
                    t.run = e["id"].as_str().map(str::to_owned);
                }
            }
            "run_failed" => {
                let verb = if e["verb"] == "end" { "the end of" } else { "" };
                let what = format!("{verb} run {}", e["id"].as_str().unwrap_or("?"));
                let why = e["message"].as_str().unwrap_or("?");
                self.t.note(format!("Couldn't record {} in chant: {why}", what.trim()), at);
            }
            _ => {}
        }
    }

    fn on_out(&mut self, m: &Value, at: u64) {
        let method = m["method"].as_str();
        match (m.get("id"), method) {
            (Some(id), Some(method)) => {
                let Some(id) = id.as_u64() else { return };
                self.next_id = self.next_id.max(id + 1);
                let purpose = match method {
                    "initialize" => Purpose::Init,
                    "session/new" => Purpose::New,
                    "session/load" => {
                        let merge = !self.t.entries.is_empty();
                        self.replay = Some(Transcript::default());
                        Purpose::Load { merge }
                    }
                    "session/resume" => Purpose::Resume,
                    "session/fork" => Purpose::Fork,
                    "session/set_config_option" => Purpose::SetModel,
                    "session/set_mode" => Purpose::SetMode(m["params"]["modeId"].as_str().unwrap_or("").to_owned()),
                    "session/prompt" => {
                        // An image (or, to an agent that takes none, its
                        // path) is named in its block's `_meta` (M71); the
                        // turn's run trailers (#590) are for the agent only.
                        let blocks = m["params"]["prompt"].as_array().map(Vec::as_slice).unwrap_or_default();
                        let image = |c: &Value| c["_meta"][images::META].as_str().map(str::to_owned);
                        let text: String = blocks
                            .iter()
                            .filter(|c| image(c).is_none() && c["_meta"].get(chant::RUN_META).is_none())
                            .filter_map(|c| c["text"].as_str())
                            .collect::<Vec<_>>()
                            .join("\n");
                        let sent = Queued {
                            id: 0,
                            text,
                            images: blocks.iter().filter_map(image).collect(),
                            by: None,
                            mention: vec![],
                            who: None,
                        };
                        let mut by = None;
                        if self.queue.front().is_some_and(|q| q.is(&sent)) {
                            by = self.queue.pop_front().and_then(|q| q.by);
                        }
                        let Queued { text, images, .. } = sent;
                        self.t.user(&text, images, at);
                        self.prompt_id = Some(id);
                        self.result_in = false;
                        self.stray_at = None;
                        self.let_go = false;
                        if self.autonomous_at.take().is_some() {
                            self.end_woken(at);
                        }
                        self.status = Status::Working;
                        self.error = None;
                        self.last_stop = None;
                        self.interrupted = false;
                        self.cut = false;
                        self.turns.push(TurnStat {
                            prompt: text.chars().take(TURN_PROMPT_SHOWN).collect(),
                            started_ms: at,
                            cost_base: self.cost,
                            run: self.carry_run.take(),
                            by,
                            ..Default::default()
                        });
                        Purpose::Prompt
                    }
                    _ => Purpose::Other,
                };
                if matches!(
                    purpose,
                    Purpose::Init | Purpose::New | Purpose::Load { .. } | Purpose::Resume | Purpose::Fork
                ) {
                    self.opening = Some((id, at));
                }
                self.ours.insert(id, purpose);
            }
            // Our answer to one of the agent's requests.
            (Some(id), None) => {
                let key = rpc_key(id);
                self.pending.retain(|p| p.id != key);
                // A link that was opened stays until the agent says it's done.
                let opened = m["result"]["action"] == "accept";
                self.asks.retain_mut(|a| {
                    if a.ask.id != key {
                        return true;
                    }
                    if a.ask.kind == AskKind::Url && opened {
                        a.ask.accepted = true;
                        return true;
                    }
                    false
                });
            }
            _ => {}
        }
    }

    /// What the turn that just ended tells its mentions' rooms (Arugula
    /// #1822): why it failed, without the adapter's "Internal error: ", the
    /// first time in a streak of failed turns that took a mention. A turn
    /// that ended well ends the streak.
    fn failure_to_tell(&mut self, mentions: bool) -> Option<String> {
        let Some(why) = self.turn_error.take() else {
            self.failing = false;
            return None;
        };
        if !mentions || self.failing {
            return None;
        }
        self.failing = true;
        let why = why.strip_prefix("Internal error: ").unwrap_or(&why).trim();
        Some(if why.is_empty() || why == "Internal error" { "its turn failed".to_owned() } else { why.to_owned() })
    }

    fn on_in(&mut self, m: &Value, at: u64) -> Vec<Effect> {
        let mut fx = vec![];
        // Hearing from it at all (a replay's updates, say) means it's busy.
        if let Some((_, since)) = &mut self.opening {
            *since = at;
        }
        let method = m["method"].as_str();
        if method.is_some() {
            self.heard_ms = Some(at);
            // Work, or a request: the turn goes on (#1455).
            let work = matches!(
                m["params"]["update"]["sessionUpdate"].as_str(),
                Some("agent_message_chunk" | "agent_thought_chunk" | "tool_call" | "tool_call_update" | "plan")
            );
            // An SDK message (a turn's init) isn't the turn going on.
            if work || !matches!(method, Some("session/update" | mcp_auth::SDK_MESSAGE)) {
                self.stray_at = None;
            }
        }
        match (m.get("id"), method) {
            // An answer to one of ours.
            (Some(id), None) => {
                let Some(purpose) = id.as_u64().and_then(|id| self.ours.remove(&id)) else { return fx };
                if matches!(purpose, Purpose::SetModel) {
                    self.model_settled = true;
                }
                let error = m.get("error").map(|e| e["message"].as_str().unwrap_or("error").to_owned());
                // #379: say whose login failed, and how to log in to it.
                let login = match (m.get("error"), &self.login) {
                    (Some(e), Some(l)) if auth_failed(e) => format!(". {l} Then send the prompt again."),
                    _ => String::new(),
                };
                let r = &m["result"];
                match (purpose, error) {
                    (Purpose::Init, None) => {
                        self.caps = r["agentCapabilities"].clone();
                        self.agent_info = r["agentInfo"].clone();
                        fx.push(Effect::OpenSession);
                    }
                    (Purpose::New, None) => {
                        self.config_options = r["configOptions"].clone();
                        self.modes = mode_ids(r);
                        self.cfg.session_id = r["sessionId"].as_str().map(str::to_owned);
                        fx.push(Effect::SessionOpen { fresh: true });
                    }
                    (Purpose::Load { merge }, None) => {
                        self.config_options = r["configOptions"].clone();
                        self.modes = mode_ids(r);
                        if let Some(mut replay) = self.replay.take() {
                            // #590: the prompt as the person wrote it.
                            chant::strip_notes(&mut replay);
                            if merge {
                                self.t.merge(replay);
                            } else {
                                self.t = replay;
                            }
                        }
                        fx.push(Effect::SessionOpen { fresh: false });
                    }
                    (Purpose::Resume, None) => {
                        self.config_options = r["configOptions"].clone();
                        self.modes = mode_ids(r);
                        fx.push(Effect::SessionOpen { fresh: false });
                    }
                    (Purpose::Fork, None) => {
                        // The fork isn't open yet (S20): reopen it as ours.
                        self.cfg.session_id = r["sessionId"].as_str().map(str::to_owned);
                        self.cfg.fork = false;
                        let sid = self.cfg.session_id.clone().unwrap_or_default();
                        self.t.note(format!("Forked into a new session ({sid}); the original is left as it was"), at);
                        fx.push(Effect::OpenSession);
                    }
                    (Purpose::Fork, Some(e)) => {
                        self.cfg.fork = false;
                        self.t.note(format!("Couldn't fork the session: {e}"), at);
                        self.error = Some(format!("couldn't fork: {e}"));
                    }
                    (Purpose::Load { .. } | Purpose::Resume, Some(e)) => {
                        self.replay = None;
                        if !self.cfg.follow {
                            self.t.note(RESUME_LOST, at);
                        }
                        fx.push(Effect::SessionLost(e));
                    }
                    // An agent that's still provisioning: "retry shortly".
                    // The prompt goes again, as if this one hadn't happened.
                    (Purpose::Prompt, Some(e)) if e.contains("retry") => {
                        self.prompt_id = None;
                        self.result_in = false;
                        self.status = Status::Ready;
                        // Its run goes on with the prompt sent again.
                        self.carry_run = self.turns.pop().and_then(|t| t.run);
                        if let Some(Entry::User { text, images, .. }) = self.t.entries.last().cloned() {
                            self.t.entries.pop();
                            // Whose it is was said as it went the first time.
                            fx.push(Effect::Retry(Queued {
                                id: 0,
                                text,
                                images,
                                by: None,
                                mention: vec![],
                                who: None,
                            }));
                        }
                    }
                    (Purpose::Prompt, result) => {
                        self.prompt_id = None;
                        self.result_in = false;
                        if self.status == Status::Working {
                            self.status = Status::Ready;
                        }
                        let stop = match &result {
                            // A turn let go (#1455) had ended.
                            None if self.let_go && r["stopReason"] == "cancelled" => "end_turn".to_owned(),
                            None => r["stopReason"].as_str().unwrap_or("end_turn").to_owned(),
                            Some(_) => "error".to_owned(),
                        };
                        self.let_go = false;
                        self.stray_at = None;
                        if let Some(t) = self.turns.last_mut() {
                            t.ended_ms = Some(at);
                            t.stop = Some(stop.clone());
                            if r["usage"].is_object() {
                                t.tokens = Some(r["usage"].clone());
                            }
                        }
                        if let Some(e) = &result {
                            self.t.note(format!("The turn failed: {e}{login}"), at);
                            self.error = Some(format!("{e}{login}"));
                        }
                        self.turn_error = result;
                        self.last_stop = Some(stop);
                        // Requests the turn left open are moot; a server's
                        // sign-in isn't the turn's (Arugula #2392).
                        self.pending.clear();
                        self.asks.retain(|a| Self::oauth_of(a).is_some());
                        fx.push(Effect::TurnEnded);
                    }
                    (Purpose::SetModel, None) if r["configOptions"].is_array() => {
                        self.config_options = r["configOptions"].clone();
                    }
                    (Purpose::SetModel, Some(e)) => {
                        self.t.note(format!("Couldn't switch the model: {e}"), at);
                    }
                    (Purpose::SetMode(mode), Some(e)) => {
                        // A warning, not `error`: that reads as needs_input
                        // after every turn that follows (Arugula #1584).
                        let text = format!("Couldn't switch to permission mode {mode}: {e}");
                        self.t.note(text.clone(), at);
                        self.mode_warning = Some(text);
                    }
                    // The agent stops, saying why (its exit's note).
                    (Purpose::Init | Purpose::New, Some(e)) => {
                        fx.push(Effect::StartFailed(format!("couldn't start a session: {e}{login}")));
                    }
                    (_, Some(e)) => warn!(error = e, "agent request failed"),
                    _ => {}
                }
            }
            (None, Some("session/update")) => {
                let u = &m["params"]["update"];
                match u["sessionUpdate"].as_str().unwrap_or("") {
                    "usage_update" => {
                        if let Some(m) = u["_meta"]["_claude/model"].as_str().filter(|m| !m.is_empty()) {
                            self.served_model = Some(m.to_owned());
                        }
                        // A user turn's result: claude-agent-acp sends it before it
                        // answers the prompt, and holds the answer while background
                        // subagents live. An autonomous cycle's names its origin.
                        let origin = u["_meta"]["_claude/origin"]["kind"].as_str().unwrap_or("human");
                        let claude = self.agent_info["name"].as_str().is_some_and(|n| n.contains("claude-agent-acp"));
                        if claude
                            && self.replay.is_none()
                            && self.prompt_id.is_some()
                            && u["cost"].is_object()
                            && origin == "human"
                        {
                            self.result_in = true;
                        }
                        // #1455: a cycle's result, not the prompt's, with the
                        // prompt out. Its own may never come.
                        if claude
                            && self.replay.is_none()
                            && self.live
                            && self.prompt_id.is_some()
                            && !self.result_in
                            && u["cost"].is_object()
                            && origin != "human"
                        {
                            self.stray_at = Some(std::time::Instant::now());
                        }
                        // An autonomous cycle's close.
                        if claude && self.replay.is_none() && origin != "human" && self.autonomous_at.take().is_some() {
                            self.end_woken(at);
                            fx.push(Effect::WokenEnded);
                        }
                        // #444: the window claude-agent-acp learned from the
                        // turn's result (the SDK's `modelUsage`), which the
                        // transcript never says. Its other updates may carry
                        // a guess.
                        if claude
                            && u["cost"].is_object()
                            && let Some(size) = u["size"].as_u64().filter(|s| *s > 0)
                        {
                            self.engine_window = Some(size);
                        }
                        if let Some(amount) = u["cost"]["amount"].as_f64() {
                            self.cost = Some(amount);
                            self.currency = u["cost"]["currency"].as_str().map(str::to_owned);
                            if let Some(t) = self.turns.last_mut() {
                                t.cost = Some(amount - t.cost_base.unwrap_or(0.0));
                            }
                        }
                    }
                    // A mode's or model's change, as the agent says it.
                    "config_option_update" if u["configOptions"].is_array() => {
                        self.config_options = u["configOptions"].clone();
                    }
                    "session_info_update" => {
                        if let Some(title) = u["title"].as_str() {
                            self.title = Some(title.to_owned());
                        }
                    }
                    // Your prompts come from what we sent; an agent echoing
                    // them live would say them twice. (A replay's count.)
                    "user_message_chunk" if self.replay.is_none() => {}
                    kind => {
                        // The agent waking itself: output with no prompt outstanding.
                        if matches!(
                            kind,
                            "agent_message_chunk" | "agent_thought_chunk" | "tool_call" | "tool_call_update"
                        ) && self.replay.is_none()
                            && self.prompt_id.is_none()
                            && self.status == Status::Ready
                            && self.agent_info["name"].as_str().is_some_and(|n| n.contains("claude-agent-acp"))
                        {
                            if self.autonomous_at.is_none() {
                                // #700: a turn of its own, counted like one.
                                self.turns.push(TurnStat {
                                    prompt: WOKEN.into(),
                                    started_ms: at,
                                    cost_base: self.cost,
                                    ..Default::default()
                                });
                            }
                            self.autonomous_at = Some(std::time::Instant::now());
                        }
                        if self.replay.is_none() && self.live {
                            self.background.saw(u, std::time::Instant::now());
                        }
                        // Arugula #2414: the agent asked to sign in to a server.
                        if kind == "tool_call" && self.replay.is_none() {
                            let tool = u["_meta"]["claudeCode"]["toolName"].as_str().or(u["title"].as_str());
                            if let Some(server) = tool.and_then(mcp_auth::stub_server)
                                && !self.mcp_needed.iter().any(|n| n == server)
                            {
                                self.mcp_needed.push(server.to_owned());
                            }
                        }
                        let applied = match self.replay.as_mut() {
                            Some(r) => r.apply(u, at),
                            None => self.t.apply(u, at),
                        };
                        if let Applied::ToolFinished(id) = applied {
                            // Its card is moot (Managoat's refusal says only this).
                            self.pending.retain(|p| p.tool_call_id != id);
                            self.asks.retain(|a| a.ask.tool_call_id.as_deref() != Some(id.as_str()));
                            if self.replay.is_none() {
                                fx.push(Effect::ToolFinished(id));
                            }
                        }
                    }
                }
            }
            (Some(id), Some("session/request_permission")) => {
                let key = rpc_key(id);
                if self.pending.iter().any(|p| p.id == key) {
                    return fx;
                }
                let p = &m["params"];
                let tc = &p["toolCall"];
                let tool_call_id = tc["toolCallId"].as_str().unwrap_or("").to_owned();
                // What the transcript knows about it, for a card that makes sense.
                let known = self.t.tool(&tool_call_id).cloned();
                let tool = tc["name"]
                    .as_str()
                    .or(tc["_meta"]["claudeCode"]["toolName"].as_str())
                    .or(tc["kind"].as_str())
                    .or(known.as_ref().map(|k| k.kind.as_str()))
                    .unwrap_or("tool")
                    .to_owned();
                let title = tc["title"]
                    .as_str()
                    .or(p["_meta"]["permission"]["title"].as_str())
                    .map(str::to_owned)
                    .or(known.as_ref().map(|k| k.title.clone()))
                    .unwrap_or_else(|| tool.clone());
                let command = tc["rawInput"]["command"].as_str().map(str::to_owned).or(known.and_then(|k| k.command));
                let options = p["options"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|o| Opt {
                        id: o["optionId"].as_str().unwrap_or("").to_owned(),
                        name: o["name"].as_str().unwrap_or("").to_owned(),
                        kind: o["kind"].as_str().unwrap_or("").to_owned(),
                    })
                    .collect();
                self.pending.push(Perm {
                    id: key.clone(),
                    rpc: id.clone(),
                    tool_call_id,
                    tool,
                    title,
                    kind: tc["kind"].as_str().unwrap_or("").to_owned(),
                    command,
                    options,
                    at_ms: at,
                });
                fx.push(Effect::Permission(key));
            }
            (Some(id), Some("elicitation/create")) => {
                let key = rpc_key(id);
                if self.asks.iter().any(|a| a.ask.id == key) {
                    return fx;
                }
                let e = self.elicit(key, id, &m["params"], at);
                // Arugula #2392: a server's sign-in link has come.
                if let Some(server) = Self::oauth_of(&e) {
                    self.signing.retain(|n| n != server);
                }
                self.asks.push(e);
            }
            // The agent withdrew a request of its own (after `session/cancel`).
            (None, Some("$/cancel_request")) => {
                let key = rpc_key(&m["params"]["requestId"]);
                if self.asks.iter().any(|a| a.ask.id == key) {
                    self.asks.retain(|a| a.ask.id != key);
                    self.t.note("The question was withdrawn", at);
                }
                self.pending.retain(|p| p.id != key);
            }
            (None, Some("elicitation/complete")) => {
                let done = m["params"]["elicitationId"].as_str();
                // Arugula #2392: a sign-in's ends when its server connects.
                let signed: Option<String> = self
                    .asks
                    .iter()
                    .filter(|a| a.elicitation_id.is_some() && a.elicitation_id.as_deref() == done)
                    .find_map(|a| Self::oauth_of(a).map(str::to_owned));
                if let Some(name) = signed {
                    for s in self.mcp_seen.iter_mut().filter(|s| s.name == name) {
                        s.status = "connected".into();
                    }
                    self.t.note(format!("Signed in to {name}"), at);
                }
                self.asks.retain(|a| a.elicitation_id.is_none() || a.elicitation_id.as_deref() != done);
            }
            // Arugula #2392: Claude Code's MCP servers, at a turn's start.
            (None, Some(mcp_auth::SDK_MESSAGE)) => {
                if let Some(list) = mcp_auth::servers_of(m) {
                    // One signed in to isn't needed any more.
                    self.mcp_needed.retain(|n| {
                        list.iter().any(|s| s.status == "needs-auth" && mcp_auth::tool_name(&s.name) == *n)
                    });
                    self.mcp_seen = list;
                    // By now a sign-in that went has its link, or needs none;
                    // one waiting for a turn to end still waits.
                    if !self.sign_in_waiting {
                        self.signing.clear();
                    }
                }
            }
            (Some(id), Some(method)) => fx.push(Effect::Unsupported(id.clone(), method.to_owned())),
            _ => {}
        }
        fx
    }

    /// An `elicitation/create` as a card: AskUserQuestion's questions (by its
    /// tool call), a link, or a generic form.
    fn elicit(&self, key: String, rpc: &Value, p: &Value, at: u64) -> Elicit {
        let message = p["message"].as_str().unwrap_or_default().to_owned();
        let tool_call_id = p["toolCallId"].as_str().map(str::to_owned);
        let tool = tool_call_id.as_deref().and_then(|id| self.t.tool(id));
        let mut ask = Ask {
            id: key,
            kind: AskKind::Form,
            message,
            questions: None,
            schema: None,
            url: None,
            accepted: false,
            tool_call_id,
            source: "agent".into(),
            agent: None,
            at_ms: at,
            tool: None,
            input: None,
            suggestions: None,
            session: None,
        };
        if p["mode"] == "url" {
            ask.kind = AskKind::Url;
            // A web page to open, never another scheme (the card's button
            // opens it, and in the desktop app the system does).
            ask.url = p["url"].as_str().filter(|u| web_link(u)).map(str::to_owned);
            let elicitation_id = p["elicitationId"].as_str().map(str::to_owned);
            return Elicit { ask, rpc: rpc.clone(), elicitation_id };
        }
        let schema = p["requestedSchema"].clone();
        if let Some(t) = tool.filter(|t| t.is_question()) {
            ask.questions = t.questions.clone().or_else(|| ask::questions_from_schema(&ask.message, &schema));
            if ask.questions.is_some() {
                ask.kind = AskKind::Questions;
            }
        }
        ask.schema = Some(schema);
        Elicit { ask, rpc: rpc.clone(), elicitation_id: None }
    }

    /// The server an open ask signs in to: claude-agent-acp's MCP OAuth
    /// link (Arugula #2392).
    fn oauth_of(a: &Elicit) -> Option<&str> {
        (a.ask.kind == AskKind::Url).then_some(())?;
        mcp_auth::oauth_server(a.elicitation_id.as_deref(), &a.ask.message)
    }

    /// The question waiting for an answer (not a link already opened).
    fn open_ask(&self) -> Option<&Elicit> {
        self.asks.iter().find(|a| !a.ask.accepted)
    }

    /// Replay a log line.
    fn rebuild_line(&mut self, line: &[u8]) {
        let Ok(v) = serde_json::from_slice::<Value>(line) else { return };
        let at = v["t"].as_u64().unwrap_or(0);
        match v["d"].as_str() {
            Some("in") => {
                self.on_in(&v["m"], at);
            }
            Some("out") => self.on_out(&v["m"], at),
            Some("note") => self.on_note(&v["m"], at),
            _ => {}
        }
    }

    // ---- what clients see -------------------------------------------------

    fn attention(&self) -> (Attention, String) {
        if let Some(p) = self.pending.first() {
            return (Attention::NeedsInput, format!("wants to run {}", p.title));
        }
        if let Some(a) = self.open_ask() {
            return (Attention::NeedsInput, a.ask.headline());
        }
        if self.cut && self.queue.is_empty() && matches!(self.status, Status::Starting | Status::Ready) {
            return (Attention::NeedsInput, CUT_OFF.into());
        }
        match self.status {
            Status::Exited => (Attention::NeedsInput, self.error.clone().unwrap_or_else(|| "the agent stopped".into())),
            Status::Working if self.result_in && self.queue.is_empty() => {
                (Attention::Idle, "waiting on a background task".into())
            }
            Status::Ready if self.autonomous_at.is_some() => {
                (Attention::Working, "working on a background task's result".into())
            }
            Status::Working => (Attention::Working, "working".into()),
            Status::Starting | Status::Ready if !self.queue.is_empty() => (Attention::Working, "starting".into()),
            Status::Ready | Status::Starting if self.error.is_some() => {
                (Attention::NeedsInput, self.error.clone().unwrap_or_default())
            }
            Status::Ready => match self.last_stop.as_deref() {
                Some(s) if is_finished_stop(s) => (Attention::Done, self.done_text()),
                _ => (Attention::Idle, "idle".into()),
            },
            _ => (Attention::Idle, "idle".into()),
        }
    }

    /// The attention to report now, in order: none when it's what was
    /// last reported. A whole turn between two publishes (a quick agent:
    /// its answer came in before the block was next published, #277) is
    /// working, then where it ended, or whoever waits for a turn to start
    /// (`ops::prompt`) never sees it begin. `first`: after a restart, a
    /// finished turn isn't news.
    fn news(&mut self, first: bool) -> Vec<(Attention, String)> {
        let (a, why) = self.attention();
        let mut news = vec![];
        let turns = self.turns.len();
        if !first && turns > self.reported_turns && a != Attention::Working && self.reported != Some(Attention::Working)
        {
            self.reported = Some(Attention::Working);
            news.push((Attention::Working, "working".to_owned()));
        }
        self.reported_turns = turns;
        if self.reported != Some(a) {
            self.reported = Some(a);
            news.push((if first && a == Attention::Done { Attention::Idle } else { a }, why));
        }
        news
    }

    /// A tool call of this turn has started and not finished (#1455): the
    /// turn is busy, however quiet.
    fn tool_in_flight(&self) -> bool {
        self.t
            .entries
            .iter()
            .rev()
            .take_while(|e| !matches!(e, Entry::User { .. }))
            .any(|e| matches!(e, Entry::Tool(t) if !t.finished()))
    }

    /// The server it was woken on went away: so did its cycle, which no
    /// longer holds back what's queued (#716).
    fn close_woken(&mut self, at: u64) {
        if self.autonomous_at.take().is_some() {
            self.end_woken(at);
        }
    }

    /// A woken cycle ended (#700): its turn did.
    fn end_woken(&mut self, at: u64) {
        if let Some(t) = self.turns.last_mut().filter(|t| t.prompt == WOKEN && t.ended_ms.is_none()) {
            t.ended_ms = Some(at);
            t.stop = Some("end_turn".into());
        }
    }

    fn done_text(&self) -> String {
        self.t
            .entries
            .iter()
            .rev()
            .find_map(|e| match e {
                Entry::Agent { text, .. } => Some(text.trim().chars().take(140).collect::<String>()),
                _ => None,
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "finished".into())
    }

    /// What the block is called: the person's title, else the session's.
    fn shown_title(&self) -> Option<String> {
        self.cfg.title.clone().or_else(|| self.title.clone()).or_else(|| self.first_words())
    }

    /// A chat's first message, cut short: what it's called until Claude
    /// Code names the session (after its first turn), as the chat apps do.
    fn first_words(&self) -> Option<String> {
        if !self.cfg.def.chat {
            return None;
        }
        let text = self.t.entries.iter().find_map(|e| match e {
            Entry::User { text, .. } => Some(text.split_whitespace().collect::<Vec<_>>().join(" ")),
            _ => None,
        })?;
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        const MAX: usize = 48;
        if text.chars().count() <= MAX {
            return Some(text.to_owned());
        }
        let cut: String = text.chars().take(MAX).collect();
        let cut = cut.rsplit_once(' ').map(|(a, _)| a).filter(|a| a.len() > MAX / 2).unwrap_or(&cut);
        Some(format!("{}…", cut.trim_end()))
    }

    /// The models the session offers (its `model` config option), and the
    /// one it's on, for a picker.
    fn models(&self) -> (Value, Value) {
        let Some(opt) = self.config_options.as_array().and_then(|o| o.iter().find(|o| o["id"] == "model")) else {
            return (json!([]), Value::Null);
        };
        let list: Vec<Value> = opt["options"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|o| {
                let value = o["value"].as_str()?;
                Some(json!({ "value": value, "name": o["name"].as_str().unwrap_or(value), "description": o["description"] }))
            })
            .collect();
        (json!(list), opt["currentValue"].clone())
    }

    /// The model it's on, in words (Arugula #215): its current option's
    /// name (`Opus 5.5`); for the adapter's `default`, the model the agent
    /// says it answers with, else what the option says it is. Nothing
    /// while a switch is on its way: the one it's leaving isn't news.
    fn model_name(&self) -> Option<String> {
        if self.ours.values().any(|p| matches!(p, Purpose::SetModel))
            || (self.cfg.def.model.is_some() && !self.model_settled)
        {
            return None;
        }
        let opt = self.config_options.as_array().and_then(|o| o.iter().find(|o| o["id"] == "model"));
        let now = opt.and_then(|o| {
            let v = o["currentValue"].as_str()?;
            o["options"].as_array()?.iter().find(|x| x["value"] == v).map(|x| (v, x))
        });
        let text = |v: &Value| v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
        match now {
            Some(("default", x)) => {
                self.served_model.clone().or_else(|| text(&x["description"])).or_else(|| text(&x["name"]))
            }
            Some((_, x)) => text(&x["name"]),
            None => self.served_model.clone(),
        }
    }

    /// Its state, and the first entry that changed since the last time
    /// this was asked (#713).
    fn state_and_changed(&mut self, ctx: &AgentCtx) -> (Value, u64) {
        let state = self.state(ctx);
        let from = state["entries_from"].as_u64().unwrap_or(0) as usize;
        let hashes: Vec<u64> =
            state["entries"].as_array().map(|es| es.iter().map(|e| hash(&e.to_string())).collect()).unwrap_or_default();
        let (was_from, was) = &self.sent;
        let start = from.max(*was_from);
        let same = (start..)
            .take_while(|i| {
                let now = hashes.get(i - from);
                now.is_some() && now == i.checked_sub(*was_from).and_then(|j| was.get(j))
            })
            .count();
        // A window that moved back (it can't) is all new.
        let changed = if from < *was_from { from } else { start + same };
        self.sent = (from, hashes);
        (state, changed as u64)
    }

    /// What the block has spent: `cost {total, currency, last_turn}` (null
    /// when the agent reports none: codex-acp sends tokens only) and
    /// `tokens {total, last_turn}`.
    fn spend(&self) -> (Value, Value) {
        let total: u64 = self.turns.iter().filter_map(|t| t.tokens.as_ref()?["totalTokens"].as_u64()).sum();
        let cost = self.cost.map(
            |c| json!({ "total": c, "currency": self.currency, "last_turn": self.turns.last().and_then(|t| t.cost) }),
        );
        (json!(cost), json!({ "total": total, "last_turn": self.turns.last().and_then(|t| t.tokens.clone()) }))
    }

    fn state(&self, ctx: &AgentCtx) -> Value {
        let (from, entries) = self.t.for_state(ENTRIES_IN_STATE);
        let (attention, _) = self.attention();
        let (cost, tokens) = self.spend();
        // Each with its id and its sender, for Send now (Arugula #2279).
        let queue: Vec<Value> = self
            .queue
            .iter()
            .map(|q| json!({ "id": q.id, "text": q.label(), "by": q.by, "who": q.who, "mention": !q.mention.is_empty() }))
            .collect();
        let mut state = json!({
            "agent": self.cfg.def.agent,
            "label": self.cfg.def.label(),
            "title": self.shown_title(),
            "cwd": self.cfg.cwd,
            "vm": ctx.sprite.is_some(),
            "session_id": self.cfg.session_id,
            "server": self.agent_info,
            "status": self.status,
            "pid": self.pid,
            "attention": attention,
            "error": self.error,
            "adapter": self.adapter,
            "last_stop": self.last_stop,
            "current_tool": self.t.current_tool().map(|t| json!({ "id": t.id, "title": t.title, "kind": t.kind })),
            "pending": self.pending,
            "asks": self.asks.iter().map(|a| &a.ask).collect::<Vec<_>>(),
            "queued": self.queue.iter().map(Queued::label).collect::<Vec<_>>(),
            "cost": cost,
            "tokens": tokens,
            "turns": self.turns.len(),
            "recent_turns": self.turns.iter().rev().take(20).collect::<Vec<_>>(),
            "allow": self.cfg.allow,
            "permission_mode": self.cfg.def.permission_mode,
            "user_settings": self.cfg.def.user_settings,
            // What it wears (nothing secret), or that it's putting it on;
            // `as_fountain` (M44, retired) only on a block saved wearing one.
            "as_fountain": self.cfg.def.as_managoat,
            "worn": self.worn.as_ref().map(|w| w.info()),
            "wearing": self.wearing,
            "import": self.cfg.import.as_ref().map(|i| json!({
                "source": i.source,
                "path": i.path,
                "title": i.title,
                "continued": self.frozen,
                "held": self.held.as_ref().map(|l| json!({ "pid": l.pid, "pane": l.pane, "block": l.block, "entrypoint": l.entrypoint, "status": l.status, "place": l.place() })),
            })),
            "entries_from": from,
            "entries": entries,
        });
        state["queue"] = Value::Array(queue);
        // Arugula #2426: installing its missing adapter before it starts.
        state["installing"] = json!(self.installing);
        // M76: the recipe it wears, by name.
        state["recipe"] = json!(self.cfg.def.recipe);
        // #372: the issue it was started on, and the boards it is on.
        state["work"] = json!(self.cfg.work);
        // #836: the MCP servers it has, and whether Arugula's is one.
        state["mcp"] = self.mcp_report(ctx);
        // Arugula #2392: the ones that want a sign-in, and how far each is.
        state["mcp_auth"] = self.mcp_auth(ctx);
        state["worktree"] = json!(self.cfg.worktree.as_ref().map(|w| &w.path));
        // What it may switch to, and what it's on.
        let (models, model) = self.models();
        state["models"] = models;
        // #1584: why the permission mode asked for isn't the one it's in.
        state["permission_mode_warning"] = json!(self.mode_warning);
        // #1821: "Claude login" or "API key".
        state["credential"] = json!(self.credential);
        state["model"] = model;
        // #397: the model, the window's fill and the compactions, from the
        // transcript.
        let transcript = if self.cfg.import.is_some() && !self.frozen { &self.follow } else { &self.live_ctx };
        state["context"] = transcript.context_with(self.engine_window).unwrap_or(Value::Null);
        // #398: what the session and its subagents cost, estimated from
        // their transcripts' tokens at API list prices.
        state["estimate"] =
            crate::conversations::spend::estimate(&transcript.spend(), &self.subagents).unwrap_or(Value::Null);
        state["model_name"] = json!(self.model_name());
        state["served_model"] = json!(self.served_model);
        // #606: it will carry on by itself (its turn held for background
        // work, or tasks it left running): `wait --idle` waits.
        state["held"] = json!(self.status == Status::Working && self.result_in);
        state["background"] = json!(self.background.ids());
        // #1455: when it last sent anything, for how long a turn has been
        // quiet.
        state["heard_ms"] = json!(self.heard_ms);
        // #1473: when the running turn began, for how long it has run.
        state["turn_started_ms"] = json!(self.prompt_id.and_then(|_| self.turns.last()).map(|t| t.started_ms));
        state
    }
}

impl Agent {
    fn create(ctx: AgentCtx, config: Value) -> Result<Arc<dyn Block>, String> {
        let mut config = config;
        // A command line as one string is split into words.
        if let Some(c) = config["command"].as_str() {
            config["command"] = json!(defs::split_command(c));
        }
        // An MCP server as `NAME=COMMAND LINE` (the CLI's `--mcp`).
        if let Some(list) = config.get_mut("mcp_servers").and_then(Value::as_array_mut) {
            for m in list.iter_mut() {
                let Some(spec) = m.as_str() else { continue };
                let (name, line) = spec.split_once('=').ok_or_else(|| format!("--mcp {spec}: want NAME=COMMAND"))?;
                let mut argv = defs::split_command(line);
                if argv.is_empty() {
                    return Err(format!("--mcp {spec}: no command"));
                }
                let command = argv.remove(0);
                *m = json!({ "name": name, "command": command, "args": argv, "env": [] });
            }
        }
        let mut cfg: Config = serde_json::from_value(config).map_err(|e| format!("agent config: {e}"))?;
        // #379: "" is the CLI saying it has none (the default login).
        cfg.def.claude_config_dir = cfg.def.claude_config_dir.take().filter(|d| !d.trim().is_empty());
        // A Managoat block from before daemon-side Managoat was removed
        // comes back archived ([`Agent::begin`]); a new one is refused.
        if !(ctx.restoring && cfg.def.agent == Kind::Managoat) {
            cfg.def.check()?;
        }
        // Wearing a Managoat agent here (M44) was retired: refused for a new
        // block; a saved one comes back with its transcript and says why it
        // won't start (`wear`).
        if !ctx.restoring && cfg.def.as_managoat.is_some() {
            return Err(defs::AS_MANAGOAT_GONE.into());
        }
        let vm = ctx.sprite.is_some();
        if vm && ctx.provider.is_none() {
            return Err("VM agents need a sandbox provider (VM panes aren't set up)".into());
        }
        // Fail now, with a clear reason, rather than in the VM later.
        if vm && cfg.def.agent == Kind::Claude && !ctx.restoring {
            secret_env(&ctx)?;
        }
        if vm && cfg.def.recipe.is_some() {
            return Err("a recipe runs on this host (with your skills and servers), not in a VM".into());
        }
        let log = ctx.log().map_err(|e| format!("agent log: {e}"))?;
        let kind = if cfg.def.chat { "chat\n" } else { "agent\n" };
        let _ = std::fs::write(ctx.dir.join("kind"), kind);
        let mut inner = Inner::new(cfg, None);
        // Everything it did before, from its log.
        if ctx.restoring
            && let Ok((_, bytes)) = log.read_from(log.start())
        {
            for line in bytes.split(|b| *b == b'\n') {
                inner.rebuild_line(line);
            }
        }
        inner.log = Some(log);
        inner.live = true;
        if by_reference(&inner.cfg.def, &ctx)
            && let Some(link) = &ctx.mcp
        {
            inner.token = Some(link.tokens.block_token(ctx.id));
        }
        let (tx, rx) = mpsc::unbounded_channel();
        inner.to_self = Some(tx.clone());
        let member = inner.cfg.chant.clone();
        let chat = inner.cfg.def.chat;
        let agent = Arc::new(Agent { ctx: ctx.clone(), inner: Arc::new(Mutex::new(inner)), tx, chat });
        OPEN.lock().unwrap().push(Arc::downgrade(&agent));
        // #304: its run records, written in order, each noted in its log.
        if let Some(c) = member {
            let (inner, tx) = (Arc::downgrade(&agent.inner), agent.tx.clone());
            let runs = chant::writer(&ctx, c, move |e| {
                if let Some(inner) = inner.upgrade() {
                    inner.lock().unwrap().note(e);
                    let _ = tx.send(Msg::Changed);
                }
            });
            agent.inner.lock().unwrap().runs = Some(runs);
        }
        agent.begin();
        let actor =
            Agent { ctx: agent.ctx.clone(), inner: agent.inner.clone(), tx: agent.tx.clone(), chat: agent.chat };
        crate::task::spawn_on(&ctx.rt, run(actor, rx));
        Ok(agent)
    }

    /// What it leaves for its project's archive (M184): its text as it
    /// is now.
    fn transcript(&self) -> arugulad_base::hosted::archive::Closed {
        let text = self.text();
        let g = self.inner.lock().unwrap();
        arugulad_base::hosted::archive::Closed {
            block: self.ctx.id.into(),
            agent: serde_json::to_value(g.cfg.def.agent)
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_default(),
            title: g.shown_title().unwrap_or_else(|| g.cfg.def.label()),
            cwd: g.cfg.cwd.clone(),
            started_at: block_made(&self.ctx.dir),
            text,
        }
    }

    /// Start, adopt, or (by policy) wait.
    fn begin(&self) {
        let mut inner = self.inner.lock().unwrap();
        if inner.cfg.def.agent == Kind::Managoat {
            inner.status = Status::Stopped;
            inner.error = Some(defs::CLOUD_MIGRATION.into());
            return;
        }
        if let Some(p) = inner.cfg.prompt.take() {
            inner.enqueue(&Queued { id: 0, text: p, images: vec![], by: None, mention: vec![], who: None }, false);
        }
        if inner.cfg.import.is_some() {
            if let Some(t) = inner.cfg.import.as_ref().and_then(|i| i.title.clone()) {
                inner.title.get_or_insert(t);
            }
            // Opened, not continued: its transcript, read as it grows, and
            // nothing running (M33).
            if !inner.frozen {
                inner.status = Status::Stopped;
                refresh_import(&self.ctx, &mut inner);
                return;
            }
        }
        if self.ctx.restoring {
            // M44: a worn agent is put on again before anything it says is
            // read (its secrets to scrub, its _meta and servers for a new
            // session), then taken over.
            if inner.cfg.def.wears() && inner.worn.is_none() {
                self.wear(&mut inner, true);
                return;
            }
            self.take_over(&mut inner);
            return;
        }
        self.spawn(&mut inner);
    }

    /// After a restart: carry on with the agent server still running from
    /// before it, else (by policy) start it again or wait.
    fn take_over(&self, inner: &mut Inner) {
        {
            // Still running from before the restart: carry on with it. One
            // an older daemon started without Arugula's token in its
            // environment (#128), or with it only under illogical's name,
            // can't use the references it'd get now: it starts again (its
            // session is reopened).
            let stale = by_reference(&inner.cfg.def, &self.ctx)
                && self.ctx.mcp.is_some()
                && !std::fs::read_to_string(self.ctx.dir.join(TOKEN_IN_ENV)).is_ok_and(|s| s.trim() == MCP_TOKEN_ENV);
            if self.adopt(inner) {
                if stale {
                    info!(block = self.ctx.id, "agent server from an older daemon: starting it again (#128)");
                    if let Some(l) = inner.link.take() {
                        l.stop();
                    }
                    if let Some(pid) = inner.pid.take() {
                        link::kill_group(pid, self.ctx.dir.clone());
                    }
                    self.spawn(inner);
                    return;
                }
                if inner.status == Status::Starting && inner.cfg.session_id.is_some() && inner.ours.is_empty() {
                    inner.status = Status::Ready;
                }
                return;
            }
            // It's gone. Kill a straggler we can't talk to.
            if let Some(pid) = link::alive_pid(&self.ctx.dir) {
                link::kill_group(pid, self.ctx.dir.clone());
            }
            let wait = matches!(self.ctx.policy, Policy::None | Policy::Rerun { confirm: true });
            if wait && inner.cfg.session_id.is_some() {
                inner.note(json!({ "e": "stopped" }));
                return;
            }
        }
        self.spawn(inner);
    }

    fn sink(&self, generation: u64) -> Sink {
        let (inner, tx) = (Arc::downgrade(&self.inner), self.tx.clone());
        Arc::new(move |f| match f {
            FromAgent::Line(line) => {
                let inner = inner.upgrade();
                let mut g = inner.as_ref().map(|i| i.lock().unwrap());
                // M44: a worn agent's secrets never get past here (into the
                // log, the transcript, clients).
                let secrets = g.as_ref().map(|g| g.secrets()).unwrap_or_default();
                let line = if secrets.is_empty() {
                    line
                } else {
                    let text = String::from_utf8_lossy(&line);
                    match scrub(&text, &secrets) {
                        Some(t) => t.into_bytes(),
                        None => line,
                    }
                };
                let v: Value = match serde_json::from_slice(&line) {
                    Ok(v) => v,
                    Err(_) => {
                        info!(line = %String::from_utf8_lossy(&line), "agent said something that isn't JSON");
                        return;
                    }
                };
                // Arugula #2392: only an SDK message's MCP servers are kept.
                let v = mcp_auth::trimmed(&v).unwrap_or(v);
                // Logged before it's taken off the pipe, at the time it's
                // taken at.
                let at = now_ms();
                if let Some(g) = g.as_mut()
                    && g.generation == generation
                {
                    g.write_log("in", &v, at);
                }
                drop(g);
                let _ = tx.send(Msg::Frame(generation, v, at));
            }
            FromAgent::Closed(why) => {
                let _ = tx.send(Msg::Closed(generation, why));
            }
        })
    }

    fn adopt(&self, inner: &mut Inner) -> bool {
        match &self.ctx.sprite {
            None => {
                let mut kept = self.ctx.kept.lock().unwrap();
                inner.generation += 1;
                let sink = self.sink(inner.generation);
                match link::adopt_local(self.ctx.id, &self.ctx.dir, &mut kept, self.ctx.launch.fd_store, sink) {
                    Some((l, pid)) => {
                        inner.link = Some(l);
                        inner.pid = Some(pid);
                        true
                    }
                    None => false,
                }
            }
            Some(sprite) => {
                let Some(rec) = link::ExecRecord::read(&self.ctx.dir) else { return false };
                let Some(provider) = self.ctx.provider.clone() else { return false };
                inner.generation += 1;
                let sink = self.sink(inner.generation);
                let begin = link::VmBegin::Resume(rec);
                inner.link = Some(link::spawn_vm(
                    &self.ctx.rt,
                    provider.clone(),
                    sprite.clone(),
                    self.ctx.dir.clone(),
                    begin,
                    sink,
                ));
                self.relay(inner, provider, sprite);
                true
            }
        }
    }

    /// A VM agent's way to Arugula's MCP server (#59): a relay into its
    /// VM, opened once and kept for the block's life (an agent that
    /// restarts connects again).
    fn relay(&self, inner: &mut Inner, provider: Arc<dyn crate::provider::Provider>, sprite: &str) {
        let Some(mcp) = &self.ctx.mcp else { return };
        if inner.relay.as_ref().is_some_and(|r| !r.finished()) {
            return;
        }
        let r = crate::mcp::relay::start(&self.ctx.rt, provider, sprite.to_owned(), self.ctx.id, mcp.serve.clone());
        inner.relay = Some(r);
    }

    /// Start the agent server and initialize it.
    fn spawn(&self, inner: &mut Inner) {
        if let Some(old) = inner.link.take() {
            old.stop();
        }
        // Put the recipe on first (its bundle, its servers'
        // secrets), then start.
        if inner.cfg.def.wears() && inner.worn.is_none() {
            self.wear(inner, false);
            return;
        }
        // #161: a local agent runs with the user's shell environment, which
        // is still being resolved just after the daemon starts.
        // #1821: an rc file changed since it was read (an export taken out
        // of `.zshrc`): read it again, as a new pane would.
        if self.ctx.sprite.is_none() {
            self.ctx.shell_env.refresh_if_changed();
        }
        if self.ctx.sprite.is_none() && self.ctx.shell_env.local_now().is_none() {
            self.await_shell_env(inner);
            return;
        }
        let vm = self.ctx.sprite.is_some();
        let launch = match inner.cfg.def.launch(&self.ctx.home, vm) {
            Ok(l) => l,
            Err(e) => return self.failed(inner, e),
        };
        let resume = inner.cfg.session_id.is_some();
        inner.note(json!({ "e": "spawn", "argv": launch.argv, "resume": resume }));
        inner.generation += 1;
        let sink = self.sink(inner.generation);
        match &self.ctx.sprite {
            None => {
                let cwd = inner.cfg.cwd.clone().map(PathBuf::from).unwrap_or_else(|| self.ctx.home.clone());
                // #161: the user's shell environment over the daemon's, as a
                // pane gets it, so the adapter finds the user's node (nvm,
                // Homebrew), not only what a launchd or systemd PATH has.
                let shell = self.ctx.shell_env.local_now().unwrap_or_default();
                let mut env = crate::shellenv::merge(&self.ctx.env, &shell, self.ctx.launch.exe.parent());
                env.extend(launch.env.iter().cloned());
                // #304: the member's agent session, which chant judges its
                // writes by.
                env.extend(session_env(&inner.cfg));
                // Arugula #771: the `arugula issue` it runs looks in its
                // issue's project, as its MCP calls do.
                if let Some(p) = inner.cfg.work.as_ref().and_then(|w| w.project.clone()) {
                    env.retain(|(n, _)| n != board_attach::PROJECT_ENV);
                    env.push((board_attach::PROJECT_ENV.to_owned(), p));
                }
                // M44 and #128: what the session's `${…}`s stand for, in the
                // adapter's environment (its own and its children's: never
                // on a command line).
                if let Some(w) = &inner.worn {
                    env.extend(w.env().iter().cloned());
                }
                // M185: on a hosted box, a placeholder for its provider's
                // key, which the egress proxy fills in. Never the key.
                let mut remove = launch.remove.clone();
                if hosted::gate().is_some() {
                    let auth = inner.hosted_auth.unwrap_or_else(hosted::claude_auth);
                    for k in hosted::unset(inner.cfg.def.agent, auth) {
                        env.retain(|(n, _)| n != k);
                        remove.push((*k).to_owned());
                    }
                    env.extend(hosted::env(inner.cfg.def.agent, auth));
                    let _ = std::fs::write(self.ctx.dir.join(AUTH_IN_ENV), auth.as_str());
                }
                let marker = self.ctx.dir.join(TOKEN_IN_ENV);
                if by_reference(&inner.cfg.def, &self.ctx)
                    && inner.cfg.run_as.is_none()
                    && let Some(link) = &self.ctx.mcp
                {
                    let token = link.tokens.block_token(self.ctx.id);
                    env.push((MCP_TOKEN_ENV.to_owned(), token.clone()));
                    inner.token = Some(token);
                    let _ = std::fs::write(&marker, MCP_TOKEN_ENV);
                } else {
                    let _ = std::fs::remove_file(&marker);
                }
                // Claude Code's and Codex's adapters: say what's missing,
                // and how to install it, rather than fail to run it (#111).
                if inner.cfg.def.command.is_empty()
                    && let Some(a) = adapters::of(inner.cfg.def.agent)
                {
                    let st = adapters::status(a, &self.ctx.home, &env);
                    // Arugula #2426: a missing one is installed, as
                    // `arugula setup` does, then it starts (once a start:
                    // an install that left it missing says so).
                    let installed = std::mem::take(&mut inner.adapter_installed);
                    if st.state == adapters::State::Missing && !installed && inner.cfg.run_as.is_none() {
                        let path = adapters::node_path(&self.ctx.home, &env);
                        return self.install_adapter(inner, a, path);
                    }
                    if !st.ok() {
                        // #520: Node installed since the shell was read is
                        // only in its rc files: read them again, so
                        // starting the block again finds it.
                        if matches!(st.state, adapters::State::NoNode { .. }) && self.ctx.sprite.is_none() {
                            self.ctx.shell_env.refresh();
                        }
                        return self.failed_with(inner, cant_start(&st, None), Some(st.json()));
                    }
                }
                adapters::with_node_on_path(&mut env, &self.ctx.home);
                if says_login(&inner.cfg.def) {
                    // #1821: a hosted box's credential is the placeholder's.
                    if hosted::gate().is_none() {
                        let c = pick_credential(&mut env, &mut remove, &self.ctx.home);
                        inner.note(json!({ "e": "credential", "credential": c.as_str() }));
                    }
                    inner.note(json!({ "e": "login", "login": local_login(&env, &remove) }));
                }
                // M255: a hosted session's agent, as its session user, with
                // an empty environment but for the adapter's own and the
                // placeholder (nothing secret: it's on sudo's command line).
                let argv = match &inner.cfg.run_as {
                    // Only ever a hosted box's session users, whoever asked
                    // for the block.
                    Some(u) if !crate::work::sessions::is_slot(u) => {
                        return self.failed(inner, format!("{} isn't one of this box's session users", u.user));
                    }
                    Some(u) => {
                        let mut theirs = launch.env.clone();
                        if hosted::gate().is_some() {
                            let auth = inner.hosted_auth.unwrap_or_else(hosted::claude_auth);
                            theirs.extend(hosted::env(inner.cfg.def.agent, auth));
                        }
                        u.wrap(&theirs, &hosted::AsUser::reachable(&launch.argv))
                    }
                    None => launch.argv.clone(),
                };
                let spawn = link::LocalSpawn {
                    id: self.ctx.id,
                    dir: &self.ctx.dir,
                    argv: &argv,
                    cwd: &cwd,
                    env: &env,
                    remove: &remove,
                    launch: &self.ctx.launch,
                };
                match link::spawn_local(spawn, sink) {
                    Ok((l, pid)) => {
                        inner.link = Some(l);
                        inner.pid = Some(pid);
                    }
                    Err(e) => return self.failed(inner, e.to_string()),
                }
            }
            Some(sprite) => {
                let Some(provider) = self.ctx.provider.clone() else {
                    return self.failed(inner, "VM agents need a sandbox provider".into());
                };
                let mut secret = match inner.cfg.def.agent {
                    Kind::Claude => match secret_env(&self.ctx) {
                        Ok(s) => s,
                        Err(e) => return self.failed(inner, e),
                    },
                    _ => vec![],
                };
                secret.extend(launch.env.iter().cloned());
                if inner.cfg.def.agent == Kind::Claude {
                    inner.note(json!({ "e": "login", "login": vm_login(&self.ctx) }));
                }
                secret.extend(session_env(&inner.cfg));
                let begin = link::VmBegin::New {
                    npm: launch.npm.map(str::to_owned),
                    cwd: inner.cfg.cwd.clone().unwrap_or_else(|| "/home/sprite".into()),
                    argv: launch.argv.clone(),
                    secret_env: secret,
                };
                link::ExecRecord::clear(&self.ctx.dir);
                inner.link = Some(link::spawn_vm(
                    &self.ctx.rt,
                    provider.clone(),
                    sprite.clone(),
                    self.ctx.dir.clone(),
                    begin,
                    sink,
                ));
                self.relay(inner, provider, sprite);
            }
        }
        self.initialize(inner);
    }

    fn initialize(&self, inner: &mut Inner) {
        inner.request(
            "initialize",
            json!({
                "protocolVersion": 1,
                // Zed's extension: command output on the tool call. No client
                // fs or terminals: no adapter uses them (S7).
                "clientCapabilities": {
                    "fs": { "readTextFile": false, "writeTextFile": false },
                    "terminal": false,
                    "_meta": { "terminal_output": true },
                    // Questions and forms (M6c). Objects, not booleans: the
                    // ACP SDK drops `true`, and the adapter then disables
                    // AskUserQuestion (S13).
                    "elicitation": { "form": {}, "url": {} },
                },
                "clientInfo": { "name": "arugula", "version": arugula_core::version::get() },
            }),
        );
    }

    /// #161: spawn once this host's shell environment is resolved.
    fn await_shell_env(&self, inner: &mut Inner) {
        if inner.awaiting_shell {
            return;
        }
        inner.awaiting_shell = true;
        inner.status = Status::Starting;
        inner.error = None;
        let agent = Agent { ctx: self.ctx.clone(), inner: self.inner.clone(), tx: self.tx.clone(), chat: self.chat };
        crate::task::spawn_on(&self.ctx.rt, async move {
            agent.ctx.shell_env.local().await;
            let mut g = agent.inner.lock().unwrap();
            g.awaiting_shell = false;
            if g.closing {
                return;
            }
            agent.spawn(&mut g);
            drop(g);
            agent.changed();
        });
    }

    /// Arugula #2426: install its missing adapter (`path`: the PATH, with
    /// the Node it'd run on), the install `arugula setup` runs, then start
    /// it; or say why it couldn't be.
    fn install_adapter(&self, inner: &mut Inner, a: &'static adapters::Adapter, path: String) {
        if inner.installing {
            return;
        }
        inner.installing = true;
        inner.note(json!({ "e": "installing", "label": a.label, "package": a.package }));
        let agent = Agent { ctx: self.ctx.clone(), inner: self.inner.clone(), tx: self.tx.clone(), chat: self.chat };
        crate::task::spawn_on(&self.ctx.rt, async move {
            let home = agent.ctx.home.clone();
            let env = vec![("PATH".to_owned(), path.clone())];
            let _one = adapters::INSTALLING.lock().await;
            // Another start, or `arugula setup`, may have installed it.
            let (h, e) = (home.clone(), env.clone());
            let there = crate::task::spawn_blocking(move || adapters::status(a, &h, &e).ok()).await.unwrap_or(false);
            let done = if there {
                Ok(())
            } else {
                // A slow npm is said on the block while it runs, until it
                // ends or times out (`adapters::npm_timeout`).
                let install = adapters::install(a, &home, &path);
                tokio::pin!(install);
                tokio::select! {
                    done = &mut install => done,
                    _ = tokio::time::sleep(STILL_INSTALLING) => {
                        let secs = adapters::npm_timeout().as_secs();
                        agent.inner.lock().unwrap().note(json!({ "e": "still_installing", "label": a.label, "secs": secs }));
                        agent.changed();
                        install.await
                    }
                }
            };
            let st = crate::task::spawn_blocking(move || adapters::status(a, &home, &env)).await.ok();
            let mut g = agent.inner.lock().unwrap();
            g.installing = false;
            if g.closing {
                return;
            }
            match (done, st) {
                (Ok(()), Some(st)) if st.ok() => {
                    let version = match &st.state {
                        adapters::State::Installed { version, .. } => version.clone(),
                        _ => None,
                    };
                    if !there {
                        g.note(json!({ "e": "installed", "label": a.label, "version": version }));
                    }
                    g.adapter_installed = true;
                    agent.spawn(&mut g);
                }
                (done, st) => {
                    let st = st.unwrap_or(adapters::Status {
                        adapter: a,
                        state: adapters::State::Missing,
                        npm: a.npm(&adapters::shown_dir(&agent.ctx.home)),
                        node_bin: None,
                    });
                    let failed = done.err().unwrap_or(adapters::InstallFailed::Npm("it isn't there after it".into()));
                    let why = cant_start(&st, Some(&failed));
                    agent.failed_with(&mut g, why, Some(st.json()));
                }
            }
            drop(g);
            agent.changed();
        });
    }

    /// Put on the recipe (M76) it wears, then start it; or say why it can't
    /// be (a Managoat agent, M44, no longer can).
    fn wear(&self, inner: &mut Inner, take_over: bool) {
        if inner.wearing {
            return;
        }
        inner.wearing = true;
        inner.status = Status::Starting;
        inner.error = None;
        let def = inner.cfg.def.clone();
        let cwd = inner.cfg.cwd.clone();
        let agent = Agent { ctx: self.ctx.clone(), inner: self.inner.clone(), tx: self.tx.clone(), chat: self.chat };
        crate::task::spawn_on(&self.ctx.rt, async move {
            let which = def.as_managoat.clone().or_else(|| def.recipe.clone()).unwrap_or_default();
            let worn = match Runner::user(&agent.ctx).await {
                // Saved wearing a Managoat agent (M44, retired).
                _ if def.as_managoat.is_some() => Err(defs::AS_MANAGOAT_GONE.to_owned()),
                Ok(runner) => {
                    let cwd = cwd.map(std::path::PathBuf::from).unwrap_or_else(|| agent.ctx.home.clone());
                    crate::lab_hooks::labs().wear_recipe(&runner, &agent.ctx.state_dir, &cwd, &which).await
                }
                Err(e) => Err(e),
            };
            let mut g = agent.inner.lock().unwrap();
            g.wearing = false;
            if g.closing {
                return;
            }
            match worn {
                Ok(w) => {
                    g.worn = Some(w);
                    if take_over {
                        agent.take_over(&mut g);
                    } else {
                        agent.spawn(&mut g);
                    }
                }
                Err(e) => {
                    // One left running from before can't be followed unworn.
                    if take_over && let Some(pid) = link::alive_pid(&agent.ctx.dir) {
                        link::kill_group(pid, agent.ctx.dir.clone());
                    }
                    agent.failed(&mut g, format!("can't wear {which}: {e}"))
                }
            }
            drop(g);
            agent.changed();
        });
    }

    /// It couldn't start: said once, as "the agent couldn't start: …".
    fn failed(&self, inner: &mut Inner, why: String) {
        self.failed_with(inner, why, None)
    }

    fn failed_with(&self, inner: &mut Inner, why: String, adapter: Option<Value>) {
        warn!(block = self.ctx.id, why, "agent failed to start");
        inner.note(json!({ "e": "exit", "why": format!("couldn't start: {why}"), "adapter": adapter }));
    }
}

/// #379: whether a block's failed authentication says which login it was:
/// Claude Code's, and an ACP command that runs its adapter by hand.
fn says_login(def: &Def) -> bool {
    def.agent == Kind::Claude
        || (def.agent == Kind::Acp
            && def.command.iter().any(|w| w.rsplit('/').next().is_some_and(|n| n.starts_with("claude"))))
}

/// #379: the login a local adapter uses: what it's given over the daemon's
/// own environment, less what's taken out.
fn local_login(env: &[(String, String)], remove: &[String]) -> String {
    const KEYS: [&str; 4] =
        [defs::CLAUDE_CONFIG_DIR, "ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "CLAUDE_CODE_OAUTH_TOKEN"];
    let mut seen: Vec<(String, String)> = KEYS
        .iter()
        .filter(|k| !remove.iter().any(|r| r == *k))
        .filter_map(|k| std::env::var(k).ok().map(|v| (k.to_string(), v)))
        .collect();
    seen.extend(env.iter().filter(|(k, _)| KEYS.contains(&k.as_str())).cloned());
    defs::login_hint(&seen)
}

/// #1821: the credential a local Claude Code uses, as interactive Claude
/// Code would pick it ([`defs::claude_credential`]): an `ANTHROPIC_API_KEY`
/// it would get (from the shell's rc files or the daemon's own environment)
/// is taken out where there's a Claude login.
fn pick_credential(env: &mut Vec<(String, String)>, remove: &mut Vec<String>, home: &Path) -> defs::Credential {
    const KEY: &str = "ANTHROPIC_API_KEY";
    let get = |env: &[(String, String)], k: &str| {
        let given = env.iter().rev().find(|(e, _)| e == k).map(|(_, v)| v.clone());
        given
            .or_else(|| (!remove.iter().any(|r| r == k)).then(|| std::env::var(k).ok()).flatten())
            .filter(|v| !v.is_empty())
    };
    let login = defs::ClaudeLogin::read(
        home,
        get(env, defs::CLAUDE_CONFIG_DIR).as_deref(),
        get(env, "CLAUDE_CODE_OAUTH_TOKEN").is_some(),
    );
    let (c, drop) =
        defs::claude_credential(get(env, KEY).as_deref(), get(env, "ANTHROPIC_AUTH_TOKEN").is_some(), &login);
    if drop {
        env.retain(|(k, _)| k != KEY);
        remove.push(KEY.to_owned());
    }
    c
}

/// #379: the login an agent in a VM uses (see [`secret_env`]).
fn vm_login(ctx: &AgentCtx) -> String {
    let has = |p: &Path| std::fs::metadata(p).is_ok_and(|m| m.len() > 0);
    if has(&ctx.secrets.anthropic_key) {
        format!("It used the API key in {}: put a working one there.", ctx.secrets.anthropic_key.display())
    } else {
        format!(
            "It used the token in {}: put a fresh one from `claude setup-token` there.",
            ctx.secrets.claude_token.display()
        )
    }
}

/// #379: an ACP error that is about logging in: `authRequired` (-32000),
/// or a message that says so.
fn auth_failed(e: &Value) -> bool {
    let m = e["message"].as_str().unwrap_or_default().to_lowercase();
    e["code"].as_i64() == Some(-32000)
        || ["authenticat", "/login", "oauth", "not logged in", "invalid api key"].iter().any(|w| m.contains(w))
}

/// Arugula #2426: why an agent whose adapter can't run doesn't start, in
/// plain words with what to do: no Node it runs on, or (`failed`) the
/// install its start ran didn't work.
fn cant_start(st: &adapters::Status, failed: Option<&adapters::InstallFailed>) -> String {
    let (label, kind) = (st.adapter.label, st.adapter.dir);
    let node = "Install Node (nodejs.org, or `mise use -g node@22`), then start it again";
    match (&st.state, failed) {
        (adapters::State::NoNode { found: Some(v) }, _) => {
            format!("{label} needs Node {}+ on this machine, which has {v}. {node}", adapters::NODE_MAJOR)
        }
        (adapters::State::NoNode { found: None }, _) => {
            format!("{label} needs Node {}+ on this machine. {node}", adapters::NODE_MAJOR)
        }
        (_, Some(adapters::InstallFailed::NoNpm)) => {
            format!("{label}'s adapter couldn't be installed: there's no npm next to this machine's Node. {node}")
        }
        (_, Some(f)) => format!(
            "{label}'s adapter couldn't be installed ({}). Run `arugula setup {kind}` (or `{}`), then start it again",
            f.said(),
            st.npm
        ),
        _ => st.why(),
    }
}

/// How to get a block whose adapter is missing going (#335), for its text
/// (`tail`, `capture`): the page has *Install* for it.
fn adapter_fix(adapter: &Value, block: arugula_proto::PaneId) -> Option<String> {
    let kind = adapter["kind"].as_str()?;
    let npm = adapter["npm"].as_str().unwrap_or_default();
    Some(match adapter["state"].as_str()? {
        "no_node" => format!(
            "**To start it:** install Node {}+ (`mise use -g node@22`, or nodejs.org), then `arugula setup {kind}` \
             (or `{npm}`), then `arugula call %{block} resume`.\n\n",
            adapter["node_major"].as_u64().unwrap_or(adapters::NODE_MAJOR as u64)
        ),
        "missing" => format!(
            "**To start it:** `arugula setup {kind}` installs the adapter (or `{npm}`), then \
             `arugula call %{block} resume`.\n\n"
        ),
        _ => return None,
    })
}

/// The credentials an agent in a VM gets in its environment: an Anthropic
/// API key if there's one, else a Claude Code token.
fn secret_env(ctx: &AgentCtx) -> Result<Vec<(String, String)>, String> {
    let read = |p: &Path| std::fs::read_to_string(p).ok().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
    if let Some(k) = read(&ctx.secrets.anthropic_key) {
        return Ok(vec![("ANTHROPIC_API_KEY".into(), k)]);
    }
    if let Some(t) = read(&ctx.secrets.claude_token) {
        return Ok(vec![("CLAUDE_CODE_OAUTH_TOKEN".into(), t)]);
    }
    Err(format!(
        "Claude Code in a VM needs credentials: put a token from `claude setup-token` in {} (or an API key in {})",
        ctx.secrets.claude_token.display(),
        ctx.secrets.anthropic_key.display()
    ))
}

/// The block's task: frames from the agent server, and publishing.
async fn run(agent: Agent, mut rx: mpsc::UnboundedReceiver<Msg>) {
    let (ctx, inner) = (agent.ctx.clone(), agent.inner.clone());
    let mut tick = tokio::time::interval(PUBLISH_EVERY);
    let mut dirty = true;
    let mut machine_up = false;
    let (mut retry_at, mut retries): (Option<tokio::time::Instant>, u32) = (None, 0);
    let mut follow_at = tokio::time::Instant::now() + FOLLOW_EVERY;
    let mut prune_at = tokio::time::Instant::now();
    // What it was before a restart, for the "needs you" list.
    publish(&ctx, &inner, true);
    loop {
        tokio::select! {
            m = rx.recv() => {
                let Some(m) = m else { return };
                // A method call (approve, send, set_title) has a person waiting.
                let at_once = matches!(m, Msg::Changed);
                let mut fx = vec![];
                {
                    let mut g = inner.lock().unwrap();
                    if g.closing {
                        return;
                    }
                    match m {
                        Msg::Frame(generation, v, at) if generation == g.generation => {
                            fx = g.on_in(&v, at);
                            // Hearing from it means its machine is up.
                            if ctx.sprite.is_some() && !machine_up {
                                machine_up = true;
                                ctx.machine(true);
                            }
                        }
                        Msg::Gated(given) => {
                            g.gating = false;
                            match given {
                                // Claude Code holds the placeholder as the
                                // kind of credential the turn runs on: one
                                // started holding the other starts again on
                                // its session, and the prompt goes once
                                // that's open.
                                Ok(given)
                                    if g.cfg.def.agent == Kind::Claude
                                        && ctx.sprite.is_none()
                                        && held_auth(&ctx) != given.auth =>
                                {
                                    info!(block = ctx.id, auth = given.auth.as_str(), "hosted: Claude Code starts again on its turn's credential");
                                    g.hosted_turn = Some(given.turn);
                                    g.hosted_auth = Some(given.auth);
                                    agent.spawn(&mut g);
                                }
                                Ok(given) => {
                                    g.hosted_turn = Some(given.turn);
                                    g.hosted_auth = Some(given.auth);
                                    send_next(&ctx, &mut g);
                                }
                                // Not sent: said in its place, and what was
                                // queued waits for the person.
                                Err(why) => {
                                    g.note(json!({ "e": "queue_clear" }));
                                    g.note(json!({ "e": "error", "message": why }));
                                }
                            }
                        }
                        Msg::TurnChecked(answer) => {
                            g.checking_turn = false;
                            match answer {
                                Ok(()) => {
                                    g.turn_allowed = Some(std::time::Instant::now() + TURN_ALLOWED_FOR);
                                    send_next(&ctx, &mut g);
                                }
                                // Not sent: said in its place, and nothing
                                // that was queued goes.
                                Err(why) => {
                                    info!(block = ctx.id, why, "hosted: a session's turn wasn't started");
                                    end_hosted_turn(&ctx, &mut g);
                                    for tag in g.queue.iter().flat_map(|q| q.mention.clone()) {
                                        ctx.followup_turn(tag.to_tag(), mux::Turn::Dropped(mux::DropWhy::Stopped));
                                    }
                                    g.note(json!({ "e": "queue_clear" }));
                                    g.note(json!({ "e": "error", "message": why }));
                                }
                            }
                        }
                        Msg::Closed(generation, why) if generation == g.generation => {
                            end_hosted_turn(&ctx, &mut g);
                            g.link = None;
                            g.pid = None;
                            // #613: a turn cut off by the exit never ends
                            // with `TurnEnded`: its mention is dropped.
                            for tag in std::mem::take(&mut g.mention_turn) {
                                ctx.followup_turn(tag.to_tag(), mux::Turn::Dropped(mux::DropWhy::Exited));
                            }
                            info!(block = ctx.id, why, "agent server stopped");
                            g.note(json!({ "e": "exit", "why": why }));
                            if ctx.sprite.is_some() && why.contains("machine is gone") {
                                machine_up = false;
                                ctx.machine(false);
                            }
                        }
                        _ => {}
                    }
                    for f in fx.drain(..) {
                        if let Effect::Retry(q) = &f {
                            retries += 1;
                            if retries > MAX_RETRIES {
                                g.note(json!({ "e": "error", "message": "The agent kept asking to retry; send it again later" }));
                            } else {
                                g.enqueue(q, true);
                                retry_at = Some(tokio::time::Instant::now() + RETRY_AFTER);
                            }
                            continue;
                        }
                        if f == Effect::TurnEnded {
                            retries = 0;
                        }
                        act(&ctx, &mut g, f);
                    }
                }
                dirty = true;
                // A frame is drawn at the next tick: each publish sends the whole
                // state to every client (#713).
                if at_once && rx.is_empty() {
                    publish(&ctx, &inner, false);
                }
            }
            _ = tick.tick() => {
                {
                    let mut g = inner.lock().unwrap();
                    if give_up_opening(&ctx, &mut g) {
                        dirty = true;
                    }
                    if g.autonomous_at.is_some_and(|t| t.elapsed() >= autonomous_quiet()) {
                        g.autonomous_at = None;
                        g.end_woken(now_ms());
                        send_next(&ctx, &mut g);
                        dirty = true;
                    }
                    // Not while a tool runs: a quiet one (a long build) is
                    // work, and its end or the result after it is news.
                    if g.stray_at.is_some_and(|t| t.elapsed() >= autonomous_quiet()) && !g.tool_in_flight() {
                        g.stray_at = None;
                        dirty |= let_go(&mut g);
                    }
                    // Arugula #2392: a sign-in waiting on what it left running.
                    if g.sign_in_waiting && sign_in_idle(&g) {
                        start_sign_in(&ctx, &mut g);
                        dirty = true;
                    }
                    // #606: what it left running, checked on this host only.
                    if ctx.sprite.is_some() {
                        g.background.clear();
                    } else if !g.background.tasks.is_empty()
                        && tokio::time::Instant::now() >= prune_at
                    {
                        prune_at = tokio::time::Instant::now() + Duration::from_secs(1);
                        dirty |= g.background.prune(std::time::Instant::now());
                    }
                }
                if dirty {
                    dirty = false;
                    publish(&ctx, &inner, false);
                }
                if tokio::time::Instant::now() >= follow_at {
                    follow_at = tokio::time::Instant::now() + FOLLOW_EVERY;
                    let mut g = inner.lock().unwrap();
                    if g.cfg.import.is_some() && !g.frozen && refresh_import(&ctx, &mut g) {
                        dirty = true;
                    }
                    if (g.cfg.import.is_none() || g.frozen) && refresh_context(&mut g) {
                        dirty = true;
                    }
                    if refresh_subagents(&mut g) {
                        dirty = true;
                    }
                }
                if retry_at.is_some_and(|t| tokio::time::Instant::now() >= t) {
                    retry_at = None;
                    send_next(&ctx, &mut inner.lock().unwrap());
                    dirty = true;
                }
            }
        }
    }
}

/// How many follow ticks between looks for a session's transcript.
const CONTEXT_LOOK_EVERY: u32 = 5;

/// A session this block runs: its transcript read for the context window
/// (#397), once it exists. True if what it says changed.
fn refresh_context(g: &mut Inner) -> bool {
    let Some(sid) = g.cfg.session_id.clone() else { return false };
    if g.live_ctx_path.is_none() {
        g.live_ctx_looked += 1;
        if g.live_ctx_looked % CONTEXT_LOOK_EVERY != 1 {
            return false;
        }
        g.live_ctx_path = crate::conversations::transcript_of(&crate::conversations::Dirs::from_env(), &sid);
    }
    let Some(path) = g.live_ctx_path.clone() else { return false };
    let stamp = std::fs::metadata(&path).ok().and_then(|m| Some((m.len(), m.modified().ok()?)));
    if stamp.is_none() || stamp == g.live_ctx_stamp {
        return false;
    }
    g.live_ctx_stamp = stamp;
    g.live_ctx.read(&path).unwrap_or(false)
}

/// The subagents of the session whose transcript this block reads, for
/// what they cost (#398). True if what they say changed.
fn refresh_subagents(g: &mut Inner) -> bool {
    let transcript = match &g.cfg.import {
        Some(imp) if !g.frozen => Some(PathBuf::from(&imp.path)),
        _ => g.live_ctx_path.clone(),
    };
    transcript.is_some_and(|t| g.subagents.refresh(&t))
}

/// An opened conversation, read again if its transcript changed; and who
/// holds it now. True if anything changed.
fn refresh_import(ctx: &AgentCtx, g: &mut Inner) -> bool {
    let Some(imp) = g.cfg.import.clone() else { return false };
    let held = g.cfg.session_id.as_deref().and_then(|sid| {
        crate::conversations::Index::global().lock().unwrap().live_for(sid).filter(|l| l.block != Some(ctx.id))
    });
    // A scope can name another daemon's pane (#77).
    let held = held.map(|l| l.ours(|p| ctx.ours(p)));
    let mut changed = held != g.held;
    if changed {
        // Whether a tool call without a result was cut off depends on it.
        g.import_stamp = None;
    }
    g.held = held;
    let stamp = std::fs::metadata(&imp.path).ok().and_then(|m| Some((m.len(), m.modified().ok()?)));
    if stamp.is_some() && stamp != g.import_stamp {
        // Only what was appended since (#80); a held change rereads none.
        if let Ok(new) = g.follow.read(Path::new(&imp.path)) {
            if new || g.import_stamp.is_none() {
                // Its prompts' images, kept for clients to show (M71).
                for bytes in g.follow.take_images() {
                    if let Err(e) = images::keep(&ctx.dir, &bytes) {
                        warn!(block = ctx.id, error = %e, "can't keep an imported image");
                    }
                }
                g.t = Transcript::from_entries(g.follow.entries(g.held.is_none()));
                changed = true;
            }
            g.import_stamp = stamp;
        }
    } else if stamp.is_none() && g.t.entries.is_empty() {
        g.t.note(format!("Its transcript ({}) is gone", imp.path), now_ms());
        changed = true;
    }
    changed
}

fn publish(ctx: &AgentCtx, inner: &Arc<Mutex<Inner>>, first: bool) {
    let mut g = inner.lock().unwrap();
    for (a, why) in g.news(first) {
        if why == CUT_OFF {
            ctx.reason(a, cut_reason(why));
        } else {
            ctx.attention(a, why);
        }
    }
    drop(g);
    ctx.changed();
}

/// How much of each turn's prompt the block's state keeps: as much as a
/// hosted session says in its thread of one typed in its block (Arugula
/// #215).
pub(crate) const TURN_PROMPT_SHOWN: usize = arugula_control_wire::work::TYPED_MAX;

/// Why a block whose turn the daemon's restart cut off needs you (#680).
const CUT_OFF: &str = "the daemon restarted and cut its turn off";

/// What `continue` sends the agent after a restart cut its turn.
const CUT_PROMPT: &str = "Arugula restarted while you were working and your last turn was cut off. Check what you had started (background shells may still be running), then carry on.";

/// The reason for [`CUT_OFF`]: a card with a Continue action.
fn cut_reason(headline: String) -> arugula_proto::Reason {
    arugula_proto::Reason {
        kind: arugula_proto::ReasonKind::Input,
        since_ms: now_ms(),
        headline,
        command: None,
        exit: None,
        duration_ms: None,
        bundle: None,
        ask: None,
        gate: None,
        diff: None,
        actions: vec![arugula_proto::Action::Continue, arugula_proto::Action::Dismiss],
    }
}

/// Where a block's git commands run: its directory.
fn work_dir(ctx: &AgentCtx, g: &Inner) -> String {
    g.cfg.cwd.clone().unwrap_or_else(|| match ctx.sprite {
        Some(_) => "/home/sprite".into(),
        None => ctx.home.display().to_string(),
    })
}

/// Act on what a frame asked for.
fn act(ctx: &AgentCtx, g: &mut Inner, f: Effect) {
    match f {
        Effect::OpenSession => {
            let cwd = g.cfg.cwd.clone().unwrap_or_else(|| match ctx.sprite {
                Some(_) => "/home/sprite".into(),
                None => ctx.home.display().to_string(),
            });
            let resume = g.caps["sessionCapabilities"]["resume"].is_object();
            let load = g.caps["loadSession"].as_bool() == Some(true);
            let fork = g.caps["sessionCapabilities"]["fork"].is_object();
            let with_meta = |mut p: Value, g: &Inner| {
                // #127: an ordinary block's too, so a reopened Claude
                // session keeps `settingSources: []`.
                let m = imported_meta(g).or_else(|| worn_meta(ctx, g)).or_else(|| launch_meta(ctx, g));
                if let Some(m) = m {
                    p["_meta"] = m;
                }
                if says_mcp_status(g) {
                    mcp_auth::ask_for_init(&mut p["_meta"]);
                }
                p
            };
            match &g.cfg.session_id {
                Some(sid) if g.cfg.fork && fork => {
                    let sid = sid.clone();
                    let mcp = g.servers(ctx);
                    let p = with_meta(json!({ "sessionId": sid, "cwd": cwd, "mcpServers": mcp }), g);
                    g.request("session/fork", p);
                }
                Some(_) if g.cfg.fork => {
                    g.cfg.fork = false;
                    g.note(json!({ "e": "error", "message": "This agent can't fork sessions" }));
                }
                Some(sid) if resume && !g.t.entries.is_empty() => {
                    let sid = sid.clone();
                    let mcp = g.servers(ctx);
                    let p = with_meta(json!({ "sessionId": sid, "cwd": cwd, "mcpServers": mcp }), g);
                    g.request("session/resume", p);
                }
                Some(sid) if load => {
                    let sid = sid.clone();
                    let mcp = g.servers(ctx);
                    let p = with_meta(json!({ "sessionId": sid, "cwd": cwd, "mcpServers": mcp }), g);
                    g.request("session/load", p);
                }
                _ if g.cfg.follow => {
                    let why = if g.cfg.session_id.is_none() {
                        "it has no conversation to follow".to_owned()
                    } else {
                        "this agent can't load a conversation (no loadSession)".to_owned()
                    };
                    follow_failed(g, &why);
                }
                _ => new_session(ctx, g, &cwd),
            }
        }
        Effect::SessionLost(why) if g.cfg.follow => {
            follow_failed(g, &format!("couldn't load the conversation ({why})"));
        }
        Effect::SessionLost(why) => {
            info!(block = ctx.id, why, "couldn't reopen the session; starting a new one");
            g.cfg.session_id = None;
            let cwd = g.cfg.cwd.clone().unwrap_or_else(|| ctx.home.display().to_string());
            new_session(ctx, g, &cwd);
        }
        Effect::StartFailed(why) => start_failed(ctx, g, &why),
        Effect::SessionOpen { fresh: _ } => {
            // An imported conversation goes on with the model it had (a
            // resume resets it to the adapter's default, S20).
            let model = g.cfg.def.model.as_deref().map(|m| model_value(&g.config_options, m)).or_else(|| {
                let want = g.cfg.import.as_ref()?.model.clone()?;
                crate::conversations::model_option(&g.config_options, &want)
            });
            if let Some(model) = model {
                let session = g.session();
                g.request(
                    "session/set_config_option",
                    json!({ "sessionId": session, "configId": "model", "value": model }),
                );
            }
            // #163: after the model, which decides whether `auto` is there.
            g.put_in_mode();
            if g.status == Status::Starting {
                g.status = Status::Ready;
            }
            send_next(ctx, g);
        }
        Effect::WokenEnded => send_next(ctx, g),
        Effect::TurnEnded => {
            end_hosted_turn(ctx, g);
            let mentions = std::mem::take(&mut g.mention_turn);
            for tag in &mentions {
                ctx.followup_turn(tag.to_tag(), mux::Turn::Ended);
            }
            // Arugula #1822: a failed turn says so in its mentions' rooms.
            if let Some(why) = g.failure_to_tell(!mentions.is_empty()) {
                ctx.followup_failed(mentions.iter().map(MentionTag::to_tag).collect(), why);
            }
            // In history as an entry of its own: the prompt. Not a command
            // and no exit code: a turn that stopped early isn't a failure of
            // anything that ran.
            if let Some(t) = g.turns.last().cloned() {
                // #304: and the end of its run in the chant ledger.
                if let (Some(runs), Some(id)) = (&g.runs, t.run.clone()) {
                    let fields = chant::end_fields(&t, g.currency.as_deref(), &chant::harness(&g.cfg.def));
                    let _ = runs.send(chant::Write::End { id, fields });
                }
                let cwd = g.cfg.cwd.clone();
                let label = format!("{}: {}", g.cfg.def.label(), t.prompt.lines().next().unwrap_or(""));
                if let Some(log) = g.log.as_mut() {
                    let at = log.end();
                    let kind = HistoryKind::Agent;
                    let _ =
                        log.record(at, Event::Command { at_ms: t.started_ms, text: Some(label), cwd, by: None, kind });
                    let _ = log.record(at, Event::End { at_ms: t.ended_ms.unwrap_or(t.started_ms), exit: None });
                }
            }
            send_next(ctx, g)
        }
        Effect::Permission(key) => {
            let Some(p) = g.pending.iter().find(|p| p.id == key).cloned() else { return };
            // A chat has no tools: anything that asks is turned down unseen.
            if g.cfg.def.chat {
                let reject = p
                    .options
                    .iter()
                    .find(|o| o.kind == "reject_once")
                    .or(p.options.iter().find(|o| o.kind.starts_with("reject")));
                let outcome = match reject {
                    Some(o) => json!({ "outcome": "selected", "optionId": o.id }),
                    None => json!({ "outcome": "cancelled" }),
                };
                g.note(json!({ "e": "deny", "title": p.title, "reason": "a chat has no tools" }));
                g.out(json!({ "jsonrpc": "2.0", "id": p.rpc, "result": { "outcome": outcome } }));
                return;
            }
            let allowed = g
                .cfg
                .allow
                .iter()
                .any(|r| crate::mcp::same_tool(&r.tool, &p.tool) && r.title.as_ref().is_none_or(|t| *t == p.title));
            // #166: then the daemon's standing rules, as they are now.
            let standing = (!allowed)
                .then(|| {
                    let what = p.command.as_deref().unwrap_or(&p.title);
                    ctx.rules.allowing(&p.tool, what, g.cfg.cwd.as_deref(), ctx.sprite.as_deref())
                })
                .flatten();
            // #963: building a Doc writes only the Doc's own folder, and an
            // agent block has no settings or hooks to allow it with.
            let builtin = crate::mcp::same_tool(&p.tool, DOC_TOOL);
            // A hosted thread session's block (the daemon's word, not the
            // block's config) runs in bypassPermissions, and what still
            // asks is allowed too: the box is the blast radius (aru-115),
            // and nobody watches each call. Questions aren't permissions:
            // they come as elicitations, and still go to its card.
            let session = crate::work::sessions::session_of(ctx.id).is_some();
            if (allowed || standing.is_some() || builtin || session)
                && let Some(opt) = p.options.iter().find(|o| o.kind == "allow_once")
            {
                match standing {
                    Some(r) => {
                        g.note(json!({ "e": "approve", "title": p.title, "how": "standing", "rule": r.describe() }))
                    }
                    None if allowed => g.note(json!({ "e": "approve", "title": p.title, "how": "rule" })),
                    None if builtin => g.note(json!({ "e": "approve", "title": p.title, "how": "builtin" })),
                    None => g.note(json!({ "e": "approve", "title": p.title, "how": "session" })),
                }
                let opt = opt.id.clone();
                g.out(json!({ "jsonrpc": "2.0", "id": p.rpc, "result": { "outcome": { "outcome": "selected", "optionId": opt } } }));
            }
        }
        Effect::Unsupported(id, method) => {
            g.out(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("{method} isn't supported") } }));
        }
        Effect::ToolFinished(id) => {
            let Some(t) = g.t.tool(&id).cloned() else { return };
            // Its question and answer are in history from `answer`.
            if t.is_question() {
                return;
            }
            let cwd = g.cfg.cwd.clone();
            if let Some(log) = g.log.as_mut() {
                let at = log.end();
                // A shell command has its own exit code (none when it was
                // stopped); a Read, an Edit or a Monitor isn't one, and a
                // failed call isn't a failed command.
                let (kind, exit) = match &t.command {
                    Some(_) => (HistoryKind::Command, t.exit.or((t.status == "completed").then_some(0))),
                    None => (HistoryKind::Agent, None),
                };
                let _ =
                    log.record(at, Event::Command { at_ms: t.started_ms, text: Some(t.label()), cwd, by: None, kind });
                let _ = log.record(at, Event::End { at_ms: t.ended_ms.unwrap_or(t.started_ms), exit });
            }
        }
        Effect::Retry(_) => {}
    }
}

/// The ids of the permission modes a session's result offers.
fn mode_ids(result: &Value) -> Vec<String> {
    let modes = result["modes"]["availableModes"].as_array().map(Vec::as_slice).unwrap_or_default();
    modes.iter().filter_map(|m| m["id"].as_str().map(str::to_owned)).collect()
}

/// The mode id to send the agent for the permission mode Arugula was asked
/// for (Arugula #1584). Claude Code's names go through as they are. Codex
/// has modes of its own (codex-acp 2.1.0: `read-only`, `workspace-write`,
/// `agent`, `agent-full-access`), so `auto` is the one that asks least and
/// keeps its sandbox: `agent`, which asks only for what its reviewer finds
/// unsafe. `auto` is never `agent-full-access`: a grant from here doesn't
/// lift a restriction of Codex's. `full-access`, which only a person or a
/// hosted session asks for (`start_agent` refuses it, #163), is Codex's
/// `agent-full-access`. A mode it doesn't offer isn't sent blind: the block
/// says so.
fn agent_mode(agent: Kind, mode: &str, offered: &[String]) -> Result<String, String> {
    if agent != Kind::Codex {
        return Ok(mode.to_owned());
    }
    let id = match mode {
        "auto" => "agent",
        // What a hosted session asks for (its box is the limit): the one
        // way here to Codex's full access, past the refusal for an agent.
        "full-access" => "agent-full-access",
        _ => mode,
    };
    if offered.iter().any(|m| m == id) {
        Ok(id.to_owned())
    } else if offered.is_empty() {
        Err("it offered no modes".to_owned())
    } else {
        Err(format!("it offers {}", offered.join(", ")))
    }
}

/// The model option that `want` names (Arugula #215): one whose value it
/// is, else one whose name starts with it (`fable` for `Fable 5.1`), else
/// a Claude model id's (`claude-opus-5-5`); else `want` itself, for the
/// agent to take or refuse.
pub(crate) fn model_value(config_options: &Value, want: &str) -> String {
    let opts = config_options
        .as_array()
        .and_then(|o| o.iter().find(|o| o["id"] == "model"))
        .and_then(|o| o["options"].as_array())
        .map_or(&[][..], Vec::as_slice);
    let w = want.trim().to_lowercase();
    let found = opts.iter().find(|o| o["value"] == want).or_else(|| {
        opts.iter().find(|o| {
            o["value"].as_str().is_some_and(|v| v.to_lowercase() == w)
                || o["name"].as_str().is_some_and(|n| n.to_lowercase().split_whitespace().next() == Some(w.as_str()))
        })
    });
    match found.and_then(|o| o["value"].as_str()) {
        Some(v) => v.to_owned(),
        None => crate::conversations::model_option(config_options, want).unwrap_or_else(|| want.to_owned()),
    }
}

/// A frame as the log keeps it: without Arugula's MCP token (M16), and
/// (M44) without a worn recipe's secrets: its servers' headers and
/// env, and any of `secrets` anywhere else.
/// A prompt as the log keeps it: an image we kept (M71) by its name in the
/// block's folder, not its data.
fn without_images<'a>(frame: &'a Value) -> std::borrow::Cow<'a, Value> {
    use std::borrow::Cow;
    let kept = |c: &Value| c["_meta"][images::META].is_string() && c.get("data").is_some();
    if !frame["params"]["prompt"].as_array().is_some_and(|p| p.iter().any(kept)) {
        return Cow::Borrowed(frame);
    }
    let mut f = frame.clone();
    for c in f["params"]["prompt"].as_array_mut().into_iter().flatten().filter(|c| kept(c)) {
        if let Some(o) = c.as_object_mut() {
            o.remove("data");
        }
    }
    Cow::Owned(f)
}

fn redacted<'a>(frame: &'a Value, secrets: &[String]) -> std::borrow::Cow<'a, Value> {
    use std::borrow::Cow;
    let ours = |s: &Value| s["name"] == crate::mcp::SERVER_NAME;
    let servers = frame["params"]["mcpServers"].as_array();
    if !servers.is_some_and(|l| l.iter().any(ours)) && secrets.is_empty() {
        return Cow::Borrowed(frame);
    }
    let mut f = frame.clone();
    for s in f["params"]["mcpServers"].as_array_mut().into_iter().flatten().filter(|s| ours(s) || !secrets.is_empty()) {
        for key in ["headers", "env"] {
            for kv in s.get_mut(key).and_then(Value::as_array_mut).into_iter().flatten() {
                kv["value"] = json!("<redacted>");
            }
        }
    }
    if !secrets.is_empty()
        && let Some(text) = scrub(&f.to_string(), secrets)
    {
        f = serde_json::from_str(&text).unwrap_or_else(|_| json!({ "redacted": true, "method": frame["method"] }));
    }
    Cow::Owned(f)
}

/// A worn recipe's `_meta` (M76, as M44's): Claude's, dressed as the agent.
fn worn_meta(ctx: &AgentCtx, g: &Inner) -> Option<Value> {
    let w = g.worn.as_ref()?;
    let mut meta = g.cfg.def.launch(&ctx.home, ctx.sprite.is_some()).map(|l| l.meta).unwrap_or_default();
    w.dress(&mut meta);
    Some(meta)
}

/// An imported conversation's `_meta` (M33): your settings, skills and
/// `CLAUDE.md`, as it had where it started, with every hook off.
fn imported_meta(g: &Inner) -> Option<Value> {
    (g.cfg.import.is_some() && g.cfg.def.agent == Kind::Claude).then(defs::user_settings_meta)
}

/// A followed conversation that can't be loaded: the agent stops, saying
/// why, and nothing new is started.
fn follow_failed(g: &mut Inner, why: &str) {
    warn!(why, "following a conversation");
    if let Some(l) = g.link.take() {
        l.stop();
    }
    // Its process's own exit (the signal) isn't news: this is why it stopped.
    g.generation += 1;
    g.note(json!({ "e": "exit", "why": format!("stopped: {why}; Follow never starts a new conversation") }));
}

/// The agent didn't start, or didn't open its session: it stops, saying
/// why with the last of its stderr, rather than leave the block starting.
fn start_failed(ctx: &AgentCtx, g: &mut Inner, why: &str) {
    warn!(block = ctx.id, why, "the agent didn't start");
    if let Some(l) = g.link.take() {
        l.stop();
    }
    // Its process's own exit (the signal) isn't news: this is why it stopped.
    g.generation += 1;
    let why = match link::stderr_tail(&ctx.dir) {
        Some(tail) => format!("{why}. Its stderr: {tail}"),
        None => why.to_owned(),
    };
    g.note(json!({ "e": "exit", "why": why }));
}

/// The request that starts the agent or opens its session, if it has gone
/// unanswered while the agent said nothing for [`open_within`]: it's given
/// up on, and the block opens a new session in its place (for a reopened
/// one) or stops.
fn give_up_opening(ctx: &AgentCtx, g: &mut Inner) -> bool {
    let Some((id, at)) = g.opening else { return false };
    let Some(purpose) = g.ours.get(&id).cloned() else { return false };
    let within = open_within(purpose == Purpose::Init);
    // A VM's agent is sent `initialize` while its machine starts.
    if now_ms().saturating_sub(at) < within.as_millis() as u64 || (ctx.sprite.is_some() && purpose == Purpose::Init) {
        return false;
    }
    let method = match purpose {
        Purpose::Init => "initialize",
        Purpose::New => "session/new",
        Purpose::Load { .. } => "session/load",
        Purpose::Resume => "session/resume",
        Purpose::Fork => "session/fork",
        _ => return false,
    };
    g.opening = None;
    g.note(json!({ "e": "unanswered", "id": id, "method": method }));
    let why = format!("didn't answer {method}, and said nothing for {} s", within.as_secs_f64());
    match purpose {
        Purpose::Load { .. } | Purpose::Resume => act(ctx, g, Effect::SessionLost(why)),
        _ => start_failed(ctx, g, &why),
    }
    true
}

/// The agent's own `_meta` (Claude's `settingSources: []`), if it has one.
fn launch_meta(ctx: &AgentCtx, g: &Inner) -> Option<Value> {
    let m = g.cfg.def.launch(&ctx.home, ctx.sprite.is_some()).ok()?.meta;
    m.as_object().is_some_and(|o| !o.is_empty()).then_some(m)
}

/// The adapter's environment variable that holds Arugula's MCP token
/// (#128).
pub const MCP_TOKEN_ENV: &str = "ARUGULA_MCP_BLOCK_TOKEN";

/// Whether this block's MCP credentials go by reference (#128, M44): a
/// local Claude Code (its own adapter or another command), which expands
/// `${…}` in its MCP config itself. Codex and other ACP agents aren't
/// known to, so they get values.
fn by_reference(def: &Def, ctx: &AgentCtx) -> bool {
    def.agent == Kind::Claude && ctx.sprite.is_none()
}

/// In the block's directory while its agent server has the token in its
/// environment (#128), holding the variable's name: one started by an
/// older daemon hasn't, and is started again when taken over.
const TOKEN_IN_ENV: &str = "mcp-token-env";

/// On a hosted box, the kind of credential the running agent server was
/// given (`hosted::Auth::as_str`): none, from before there were two, is a
/// key.
const AUTH_IN_ENV: &str = "hosted-auth";

/// The kind of credential the block's agent server holds, on a hosted box.
fn held_auth(ctx: &AgentCtx) -> hosted::Auth {
    hosted::Auth::parse(std::fs::read_to_string(ctx.dir.join(AUTH_IN_ENV)).ok().as_deref().map(str::trim))
}

fn new_session(ctx: &AgentCtx, g: &mut Inner, cwd: &str) {
    // A worn agent never opens a plain session (M44).
    if g.cfg.def.wears() && g.worn.is_none() {
        g.note(json!({ "e": "error", "message": "The agent it wears isn't put on yet: no session opened" }));
        return;
    }
    let meta = session_meta(ctx, g);
    let mcp = g.servers(ctx);
    g.request("session/new", json!({ "cwd": cwd, "mcpServers": mcp, "_meta": meta }));
}

/// A new session's `_meta`: the agent's own, its brief appended to
/// Claude's system prompt.
fn session_meta(ctx: &AgentCtx, g: &Inner) -> Value {
    let mut meta = imported_meta(g)
        .or_else(|| worn_meta(ctx, g))
        .unwrap_or_else(|| g.cfg.def.launch(&ctx.home, ctx.sprite.is_some()).map(|l| l.meta).unwrap_or_default());
    // #304: Claude is told the chant session it runs as, for its commits.
    if g.cfg.def.agent == Kind::Claude
        && let Some(say) = g.cfg.chant.as_ref().and_then(chant::system_prompt)
    {
        if !meta.is_object() {
            meta = json!({});
        }
        let had = meta["systemPrompt"]["append"].as_str().map(|a| format!("{a}\n\n")).unwrap_or_default();
        meta["systemPrompt"]["append"] = json!(format!("{had}{say}"));
    }
    // An A2A task's delivery (a pull request), after the rest.
    if g.cfg.def.agent == Kind::Claude
        && let Some(b) = g.cfg.brief.as_deref().map(str::trim).filter(|b| !b.is_empty())
    {
        if !meta.is_object() {
            meta = json!({});
        }
        let had = meta["systemPrompt"]["append"].as_str().map(|a| format!("{a}\n\n")).unwrap_or_default();
        meta["systemPrompt"]["append"] = json!(format!("{had}{b}"));
    }
    if says_mcp_status(g) {
        mcp_auth::ask_for_init(&mut meta);
    }
    meta
}

/// Arugula #2392: whether its agent says its MCP servers' status (Claude
/// Code's `system/init`, through claude-agent-acp): not a chat's, which
/// has none.
fn says_mcp_status(g: &Inner) -> bool {
    g.cfg.def.agent == Kind::Claude && !g.cfg.def.chat
}

/// Arugula #2392: nothing is running that reopening the session would cut
/// off: no turn, no cycle it woke for, nothing it left running, and the
/// session isn't opening.
fn sign_in_idle(g: &Inner) -> bool {
    g.status == Status::Ready
        && g.prompt_id.is_none()
        && g.autonomous_at.is_none()
        && g.pending.is_empty()
        && g.background.tasks.is_empty()
        && g.link.is_some()
        && g.cfg.session_id.is_some()
        && !g
            .ours
            .values()
            .any(|p| matches!(p, Purpose::Init | Purpose::New | Purpose::Load { .. } | Purpose::Resume | Purpose::Fork))
}

/// Arugula #2392: reopen the session on the same conversation with the
/// servers to sign in to added: claude-agent-acp rebuilds its query, finds
/// them needing a sign-in, and sends each one's link.
fn start_sign_in(ctx: &AgentCtx, g: &mut Inner) {
    g.sign_in_waiting = false;
    let Some(sid) = g.cfg.session_id.clone() else { return };
    let cwd = g.cfg.cwd.clone().unwrap_or_else(|| ctx.home.display().to_string());
    let servers: Vec<String> = g.signing.clone();
    g.note(json!({ "e": "mcp_sign_in_start", "servers": servers }));
    let meta = session_meta(ctx, g);
    let mcp = g.servers(ctx);
    g.request("session/resume", json!({ "sessionId": sid, "cwd": cwd, "mcpServers": mcp, "_meta": meta }));
}

/// #304: `CHANT_AGENT` for an agent started from a workspace member whose
/// declaration binds it a session.
fn session_env(cfg: &Config) -> Option<(String, String)> {
    let a = cfg.chant.as_ref()?.agent.clone()?;
    Some((chant::AGENT_ENV.into(), a))
}

/// #304: the start of a turn's run in the chant ledger, once its prompt has
/// gone (not again for a prompt sent again after "retry").
fn start_run(ctx: &AgentCtx, g: &mut Inner, prompt: &str) {
    let picked = g.next_run.take();
    let (Some(c), Some(t)) = (g.cfg.chant.clone(), g.turns.last()) else { return };
    if g.runs.is_none() || t.run.is_some() {
        return;
    }
    let id = picked.unwrap_or_else(|| chant::run_id(ctx.id, t.started_ms));
    let fields = chant::start_fields(
        &c,
        &id,
        t.started_ms,
        &chant::harness(&g.cfg.def),
        chant::model(&g.config_options).as_deref(),
        prompt,
    );
    g.note(json!({ "e": "run", "id": id }));
    if let Some(runs) = &g.runs {
        let _ = runs.send(chant::Write::Start { id, fields });
    }
}

/// M185: say the platform's turn for the prompt that was out ended.
fn end_hosted_turn(ctx: &AgentCtx, g: &mut Inner) {
    if let (Some(turn), Some(gate)) = (g.hosted_turn.take(), hosted::gate()) {
        crate::task::spawn_on(&ctx.rt, async move { gate.end(turn).await });
    }
}

/// How long a session's turn may wait for its agent after its grant checked
/// out, before it's checked again: an agent starting over on the turn's
/// credential, say.
const TURN_ALLOWED_FOR: Duration = Duration::from_secs(5);

/// #1455: the agent's last word, a quiet period ago, was a cycle's result
/// that wasn't its prompt's, which claude-agent-acp then never answers:
/// its turn is over, so the block would show working, holding what's
/// queued, for good. `session/cancel` gets the answer (as `cancelled`, the
/// adapter's backstop sees to it), which ends the turn as it ended. Not
/// with a card open, which it waits on, or a tool call running.
fn let_go(g: &mut Inner) -> bool {
    if g.prompt_id.is_none() || g.result_in || !g.pending.is_empty() || !g.asks.is_empty() || g.tool_in_flight() {
        return false;
    }
    g.note(json!({ "e": "let_go" }));
    let session = g.session();
    g.notify("session/cancel", json!({ "sessionId": session }));
    true
}

/// Send the next queued prompt, if the agent can take it. Not while it
/// works on a cycle it woke for by itself (#716): claude-agent-acp folds a
/// prompt that comes then into that cycle and never answers it, so the
/// block would wait on it for good. It goes when the cycle ends.
fn send_next(ctx: &AgentCtx, g: &mut Inner) {
    if g.status != Status::Ready || g.prompt_id.is_some() || g.cfg.session_id.is_none() || g.autonomous_at.is_some() {
        return;
    }
    // Arugula #2392: a sign-in that waited for the turn goes before the
    // next prompt; its session's reopening sends that.
    if g.sign_in_waiting && sign_in_idle(g) {
        start_sign_in(ctx, g);
        return;
    }
    let Some(q) = g.queue.front().cloned() else { return };
    // M185: on a hosted box, the platform says whose key the turn runs on
    // first (a prompt the agent asked to retry is still that turn).
    if g.hosted_turn.is_none()
        && let (Some(gate), Some(agent)) = (hosted::gate(), hosted::agent_of(g.cfg.def.agent))
    {
        if !g.gating
            && let Some(tx) = g.to_self.clone()
        {
            g.gating = true;
            // A thread session's block (the daemon's own word, not the
            // block's config): its turns are its asker's (aru-115).
            let session = crate::work::sessions::session_of(ctx.id);
            crate::task::spawn_on(&ctx.rt, async move {
                let _ = tx.send(Msg::Gated(gate.start(agent, session).await));
            });
        }
        return;
    }
    // A thread session's turn runs under the project's standing grant
    // (aru-115, as amended): checked here, the last thing before the agent
    // has the prompt, whatever queued it (the session's follow-up, a mention,
    // a person in the block, what was queued when a restart cut in).
    if g.turn_allowed.take().is_none_or(|until| std::time::Instant::now() >= until)
        && let Some(session) = crate::work::sessions::session_of(ctx.id)
    {
        if !g.checking_turn
            && let Some(tx) = g.to_self.clone()
        {
            g.checking_turn = true;
            crate::task::spawn_on(&ctx.rt, async move {
                let _ = tx.send(Msg::TurnChecked(crate::work::session_turn(session).await));
            });
        }
        return;
    }
    let mut prompt = vec![];
    if !q.text.is_empty() {
        prompt.push(json!({ "type": "text", "text": q.text }));
    }
    // M71: images as image blocks to an agent that takes them; to one that
    // doesn't, their paths (on this host) for it to read.
    let takes = g.caps["promptCapabilities"]["image"] == true;
    for name in &q.images {
        let block = match images::block(&ctx.dir, name) {
            Ok(b) if takes => b,
            Ok(_) => json!({
                "type": "text",
                "text": images::path(&ctx.dir, name).map(|p| p.display().to_string()).unwrap_or_default(),
                "_meta": { images::META: name },
            }),
            Err(e) => {
                warn!(block = ctx.id, image = %name, error = %e, "can't read a queued image");
                json!({ "type": "text", "text": format!("[image {name}: gone]"), "_meta": { images::META: name } })
            }
        };
        prompt.push(block);
    }
    // #590: the turn's run, picked now so the prompt can name its trailer
    // (the same run when a prompt goes again after "retry"). A slash
    // command goes as it was typed.
    if let (Some(c), Some(_), true) = (&g.cfg.chant, &g.runs, chant::takes_note(&q.text)) {
        let run = g.carry_run.clone().unwrap_or_else(|| chant::run_id(ctx.id, now_ms()));
        prompt.push(chant::turn_block(c, &run));
        g.next_run = g.carry_run.is_none().then_some(run);
    }
    g.send_prompt(&q, prompt);
    // #611: a mention's turn starts as it is sent, not as it is queued.
    for tag in &q.mention {
        ctx.followup_turn(tag.to_tag(), mux::Turn::Started);
    }
    g.mention_turn = q.mention.clone();
    start_run(ctx, g, &q.text);
}

/// The mention a `send` or a logged queue entry carries (#611).
fn mention_of(v: &Value) -> Option<MentionTag> {
    MentionTag::from_json(v)
}

/// The mentions a `send` or a logged queue entry carries: its `mention`, or
/// the `mentions` of a wake (#1339), which are one prompt.
fn mentions_of(v: &Value) -> Vec<MentionTag> {
    let many = v["mentions"].as_array().map(Vec::as_slice).unwrap_or_default();
    mention_of(&v["mention"]).into_iter().chain(many.iter().filter_map(mention_of)).collect()
}

impl Agent {
    fn changed(&self) {
        let _ = self.tx.send(Msg::Changed);
    }

    fn find(g: &Inner, id: &Value) -> Result<Perm, String> {
        let key = match id {
            Value::Null => return g.pending.first().cloned().ok_or_else(|| "nothing is waiting for approval".into()),
            v => rpc_key(v),
        };
        g.pending
            .iter()
            .find(|p| p.id == key || p.tool_call_id == key)
            .cloned()
            .ok_or_else(|| format!("no open request {key} (it was answered, or its tool call ended)"))
    }

    fn approve(&self, args: &Value, by: Option<&str>) -> Result<Value, String> {
        let mut g = self.inner.lock().unwrap();
        let p = Self::find(&g, &args["id"])?;
        let option = args["option"].as_str().unwrap_or("once");
        let chosen = match option {
            "once" | "always" | "always_tool" => p.options.iter().find(|o| o.kind == "allow_once"),
            id => p.options.iter().find(|o| o.id == id),
        }
        .ok_or_else(|| {
            format!(
                "{option}: not an option here ({})",
                p.options.iter().map(|o| o.id.as_str()).collect::<Vec<_>>().join(", ")
            )
        })?
        .clone();
        if chosen.kind == "allow_always" {
            // It would write a rule into the agent's repo (S7); ours is in
            // the block instead.
            return Err("use option \"always\": the block remembers it, not the agent".into());
        }
        // #166: "always" for this block (its config), or a standing rule
        // the daemon keeps for this directory or every block. Those are the
        // owner's to make, and they allow the whole tool unless given a
        // prefix.
        let scope = args["scope"].as_str().unwrap_or("block");
        let standing = match scope {
            "block" => None,
            "cwd" | "everywhere" if !option.starts_with("always") => {
                return Err(format!("scope {scope} goes with option \"always\""));
            }
            "cwd" | "everywhere" if by.is_some() => {
                return Err("only the owner makes standing rules".into());
            }
            "cwd" | "everywhere" => {
                let cwd = match scope {
                    "cwd" => Some(g.cfg.cwd.clone().ok_or("this block has no directory: use scope everywhere")?),
                    _ => None,
                };
                let prefix = args["prefix"].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
                Some(crate::rules::Standing {
                    tool: p.tool.clone(),
                    prefix,
                    sprite: cwd.as_ref().and(self.ctx.sprite.clone()),
                    cwd,
                    at_ms: 0,
                    from: Some(p.title.clone()),
                })
            }
            s => return Err(format!("scope {s}: block, cwd or everywhere")),
        };
        if let Some(r) = &standing {
            self.ctx.rules.add(r.clone()).map_err(|e| format!("couldn't keep the rule: {e}"))?;
        } else if option.starts_with("always") {
            let rule = Rule { tool: p.tool.clone(), title: (option == "always").then(|| p.title.clone()) };
            if !g.cfg.allow.contains(&rule) {
                g.cfg.allow.push(rule);
            }
        }
        match &standing {
            Some(r) => g.note(
                json!({ "e": "approve", "title": p.title, "how": "standing-new", "rule": r.describe(), "by": by }),
            ),
            None => {
                let how = if option.starts_with("always") { "always" } else { "once" };
                g.note(json!({ "e": "approve", "title": p.title, "how": how, "by": by }));
            }
        }
        g.out(json!({ "jsonrpc": "2.0", "id": p.rpc, "result": { "outcome": { "outcome": "selected", "optionId": chosen.id } } }));
        drop(g);
        self.changed();
        Ok(json!({ "approved": p.id, "option": chosen.id }))
    }

    fn deny(&self, args: &Value, by: Option<&str>) -> Result<Value, String> {
        let mut g = self.inner.lock().unwrap();
        let p = Self::find(&g, &args["id"])?;
        let reason = args["reason"].as_str().unwrap_or("");
        let reject = p
            .options
            .iter()
            .find(|o| o.kind == "reject_once")
            .or(p.options.iter().find(|o| o.kind.starts_with("reject")));
        let outcome = match reject {
            Some(o) => json!({ "outcome": "selected", "optionId": o.id }),
            None => json!({ "outcome": "cancelled" }),
        };
        g.note(json!({ "e": "deny", "title": p.title, "reason": reason, "by": by }));
        g.out(json!({ "jsonrpc": "2.0", "id": p.rpc, "result": { "outcome": outcome } }));
        drop(g);
        self.changed();
        Ok(json!({ "denied": p.id }))
    }

    fn find_ask(g: &Inner, id: &Value) -> Result<Elicit, String> {
        match id {
            Value::Null => g.open_ask().cloned().ok_or_else(|| "no question is waiting for an answer".into()),
            v => {
                let key = rpc_key(v);
                g.asks
                    .iter()
                    .find(|a| a.ask.id == key || a.ask.tool_call_id.as_deref() == Some(key.as_str()))
                    .cloned()
                    .ok_or_else(|| format!("no open question {key} (it was answered, or withdrawn)"))
            }
        }
    }

    /// Record a question and its answer in history (live only).
    fn ask_history(g: &mut Inner, a: &Ask, text: String, exit: i32, by: Option<&str>) {
        let cwd = g.cfg.cwd.clone();
        if let Some(log) = g.log.as_mut() {
            let at = log.end();
            let _ = log.record(
                at,
                Event::Command {
                    at_ms: a.at_ms,
                    text: Some(text),
                    cwd,
                    by: by.map(str::to_owned),
                    kind: HistoryKind::Answer,
                },
            );
            let _ = log.record(at, Event::End { at_ms: now_ms(), exit: Some(exit) });
        }
    }

    /// `answer {id?, content}`: submit a question card or form (`content` is
    /// its fields; without a `content` key, the arguments are), or open a
    /// link.
    fn answer(&self, args: &Value, by: Option<&str>) -> Result<Value, String> {
        let mut g = self.inner.lock().unwrap();
        let e = Self::find_ask(&g, &args["id"])?;
        if e.ask.accepted {
            return Err("that link was already opened; it closes when the agent says it's done".into());
        }
        let content = match args.get("content") {
            Some(c) if c.is_object() => c.clone(),
            _ => {
                let mut c = args.as_object().cloned().unwrap_or_default();
                c.remove("id");
                Value::Object(c)
            }
        };
        let summary = ask::summary(&e.ask, &content);
        g.note(json!({ "e": "answered", "id": e.ask.id, "summary": summary, "by": by }));
        let result = match e.ask.kind {
            AskKind::Url => json!({ "action": "accept" }),
            _ => json!({ "action": "accept", "content": content }),
        };
        g.out(json!({ "jsonrpc": "2.0", "id": e.rpc, "result": result }));
        Self::ask_history(&mut g, &e.ask, format!("{} → {summary}", e.ask.headline()), 0, by);
        drop(g);
        self.changed();
        Ok(json!({ "answered": e.ask.id }))
    }

    /// `decline {id?}`: skip a question or form; for a link already opened,
    /// just close its card.
    fn decline(&self, args: &Value, by: Option<&str>) -> Result<Value, String> {
        let mut g = self.inner.lock().unwrap();
        let e = Self::find_ask(&g, &args["id"])?;
        if e.ask.accepted {
            g.note(json!({ "e": "dismissed", "id": e.ask.id }));
        } else {
            g.note(json!({ "e": "skipped", "id": e.ask.id, "question": e.ask.headline(), "by": by }));
            g.out(json!({ "jsonrpc": "2.0", "id": e.rpc, "result": { "action": "decline" } }));
            Self::ask_history(&mut g, &e.ask, format!("{} → skipped", e.ask.headline()), 1, by);
        }
        drop(g);
        self.changed();
        Ok(json!({ "declined": e.ask.id }))
    }

    fn cancel(&self) -> Result<Value, String> {
        let mut g = self.inner.lock().unwrap();
        // A held turn's work is done (#606): stopping it is to get on to
        // what's queued, not to drop it.
        if !g.result_in {
            // #613: a mention in it is told it was dropped. The running
            // turn's own is not: it ends with `cancelled`, and `TurnEnded`
            // reports it `read`.
            for tag in g.queue.iter().flat_map(|q| q.mention.clone()) {
                self.ctx.followup_turn(tag.to_tag(), mux::Turn::Dropped(mux::DropWhy::Stopped));
            }
            g.note(json!({ "e": "queue_clear" }));
        }
        // Open questions aren't answered: the agent withdraws them itself
        // (`$/cancel_request`), and answering `cancel` would only fail the
        // tool and let the turn carry on (S13).
        let open: Vec<Value> = g.pending.iter().map(|p| p.rpc.clone()).collect();
        if g.prompt_id.is_none() && open.is_empty() {
            drop(g);
            self.changed();
            return Ok(json!({ "cancelled": false }));
        }
        let session = g.session();
        g.notify("session/cancel", json!({ "sessionId": session }));
        // The spec: open requests are answered `cancelled`.
        for rpc in open {
            g.out(json!({ "jsonrpc": "2.0", "id": rpc, "result": { "outcome": { "outcome": "cancelled" } } }));
        }
        drop(g);
        self.changed();
        Ok(json!({ "cancelled": true }))
    }

    /// `turn_result` (AR-1, #1475): the last turn's final message and the
    /// work it left, as a [`arugula_proto::api::TurnResult`]; `null` while a
    /// turn runs, before the first, or when it said nothing.
    fn turn_result(&self) -> BoxFuture<'static, Result<Value, String>> {
        let (message, started_ms, cwd, worktree) = {
            let g = self.inner.lock().unwrap();
            let done = g.turns.last().is_some_and(|t| t.ended_ms.is_some()) && g.prompt_id.is_none();
            let message = if done { g.t.last_message() } else { None };
            (
                message,
                g.turns.last().map(|t| t.started_ms),
                work_dir(&self.ctx, &g),
                g.cfg.worktree.as_ref().map(|w| w.path.clone()),
            )
        };
        let block = self.ctx.block.clone();
        let run_as = self.inner.lock().unwrap().cfg.run_as.clone();
        Box::pin(async move {
            let Some(message) = message else { return Ok(Value::Null) };
            // Git trouble is no work to report, not an error. A hosted
            // session's checkout is its session user's (M255).
            let runner = match run_as {
                Some(u) => Ok(crate::review::Runner::As(u)),
                None => crate::review::Runner::user(&block).await,
            };
            let mut r = match runner {
                Ok(runner) => turnwork::result(&runner, &cwd, started_ms, message).await,
                Err(_) => arugula_proto::api::TurnResult { message, work: None },
            };
            if let Some(w) = r.work.as_mut() {
                w.worktree = worktree;
            }
            serde_json::to_value(r).map_err(|e| e.to_string())
        })
    }

    /// `interrupt {id}` (Arugula #2279): Send now, on a queued message. It
    /// goes first in the queue, and the turn that's running is stopped
    /// (`session/cancel`, open requests answered `cancelled`, as `cancel`),
    /// so its end sends it, as Esc does in Claude Code; what else was queued
    /// stays, in order, after it. With no turn running it's sent as soon as
    /// the agent can take it.
    fn interrupt(&self, args: &Value) -> Result<Value, String> {
        let id = args["id"].as_u64().ok_or("interrupt takes a queued message's id")?;
        let mut g = self.inner.lock().unwrap();
        let Some(q) = g.queue.iter().find(|q| q.id == id) else {
            return Err("that message isn't queued any more".into());
        };
        // Only its sender's: not a mention's, an agent's or another person's.
        if !q.mention.is_empty() || q.who.is_none() || q.who.as_deref() != args["by_who"].as_str() {
            return Err("only whoever sent it can send it now".into());
        }
        let stop = g.prompt_id.is_some() && g.link.is_some();
        g.note(json!({ "e": "interrupt", "id": id, "stopped": stop }));
        if stop {
            let session = g.session();
            g.notify("session/cancel", json!({ "sessionId": session }));
            let open: Vec<Value> = g.pending.iter().map(|p| p.rpc.clone()).collect();
            for rpc in open {
                g.out(json!({ "jsonrpc": "2.0", "id": rpc, "result": { "outcome": { "outcome": "cancelled" } } }));
            }
        } else {
            send_next(&self.ctx, &mut g);
        }
        drop(g);
        self.changed();
        Ok(json!({ "interrupted": stop }))
    }

    /// `send {text, files?}`: the next prompt. `files` (M71) are paths M70's
    /// upload route answered for this block.
    fn send(&self, args: &Value, by: Option<&str>) -> Result<Value, String> {
        let text = args["text"].as_str().map(str::trim).unwrap_or_default();
        let files = strings(&args["files"]);
        if text.is_empty() && files.is_empty() {
            return Err("send needs {\"text\": …}".into());
        }
        // A follow-up from someone (M29): the transcript says whose as it's
        // sent (`send_prompt`).
        let mention = mentions_of(args);
        let who = args["by_who"].as_str().map(str::to_owned);
        let mut q = Queued { id: 0, text: text.to_owned(), images: vec![], by: by.map(str::to_owned), mention, who };
        attach(&self.ctx, &mut q, &files)?;
        let mut g = self.inner.lock().unwrap();
        if matches!(g.status, Status::Exited | Status::Stopped) {
            self.continue_import(&mut g)?;
        }
        g.enqueue(&q, false);
        g.error = None;
        match g.status {
            Status::Exited | Status::Stopped => self.spawn(&mut g),
            _ => send_next(&self.ctx, &mut g),
        }
        let answer = json!({ "status": g.status, "queued": g.queue.len() });
        drop(g);
        self.changed();
        Ok(answer)
    }

    /// An opened conversation, about to run here (M33): refused while
    /// another process holds it (two writers lose one side's turns, S20
    /// Q5), else what it had is frozen into the block.
    fn continue_import(&self, g: &mut Inner) -> Result<(), String> {
        if g.cfg.import.is_none() || g.frozen {
            return Ok(());
        }
        refresh_import(&self.ctx, g);
        if let Some(l) = &g.held {
            return Err(format!("it's {}: fork it instead, or continue once that's closed", l.place()));
        }
        self.freeze(g)
    }

    fn freeze(&self, g: &mut Inner) -> Result<(), String> {
        if g.cfg.import.is_none() || g.frozen {
            return Ok(());
        }
        // A desktop session's scratch folder goes with it: make it again.
        if let Some(cwd) = &g.cfg.cwd
            && !Path::new(cwd).is_dir()
        {
            std::fs::create_dir_all(cwd).map_err(|e| format!("can't make {cwd}: {e}"))?;
        }
        let file = self.ctx.dir.join("imported.json");
        let bytes = serde_json::to_vec(&g.t.entries).map_err(|e| e.to_string())?;
        crate::store::write_atomic(&file, &bytes).map_err(|e| format!("can't keep the transcript: {e}"))?;
        g.note(json!({ "e": "imported", "file": file.display().to_string() }));
        Ok(())
    }

    /// `fork`: a new session with this one's history, then on in that
    /// (M33). The original is left as it was, whoever holds it.
    fn fork(&self) -> Result<Value, String> {
        let mut g = self.inner.lock().unwrap();
        if g.link.is_some() && !matches!(g.status, Status::Exited | Status::Stopped) {
            return Err("it's running: fork it once it's stopped".into());
        }
        if g.cfg.session_id.is_none() {
            return Err("there's no session to fork yet".into());
        }
        if g.cfg.import.is_some() && !g.frozen {
            refresh_import(&self.ctx, &mut g);
            self.freeze(&mut g)?;
        }
        g.cfg.fork = true;
        self.spawn(&mut g);
        drop(g);
        self.changed();
        Ok(json!({}))
    }

    /// A restart cut a turn off, and the agent is back to be told so.
    fn cut_off(&self) -> bool {
        let g = self.inner.lock().unwrap();
        g.cut && matches!(g.status, Status::Starting | Status::Ready)
    }

    /// Switch the model (one of `state.models`): now, if the session is
    /// open, and again whenever it's reopened.
    fn set_model(&self, args: &Value) -> Result<Value, String> {
        let model = args["model"].as_str().map(str::trim).filter(|m| !m.is_empty()).ok_or("set_model takes a model")?;
        let mut g = self.inner.lock().unwrap();
        let (models, _) = g.models();
        if models.as_array().is_some_and(|l| !l.is_empty() && !l.iter().any(|m| m["value"] == model)) {
            return Err(format!("{model} isn't one of this agent's models"));
        }
        g.cfg.def.model = Some(model.to_owned());
        if g.cfg.session_id.is_some() && g.link.is_some() {
            let session = g.session();
            g.request(
                "session/set_config_option",
                json!({ "sessionId": session, "configId": "model", "value": model }),
            );
        }
        drop(g);
        self.changed();
        Ok(json!({}))
    }

    /// Keep the boards this block is on (`start_agent` with an `issue`): its
    /// chip. The issue is the block's from its start; only the boards come
    /// later, with control's answer. An `issue` makes the block's own: for one
    /// found from its branch, once a row is, or one attached by hand
    /// (`board_write attach`); `project` is the one it's in.
    fn set_work(&self, args: &Value) -> Result<Value, String> {
        let boards: Vec<board_attach::WorkBoard> =
            serde_json::from_value(args["boards"].clone()).map_err(|e| format!("set_work takes boards: {e}"))?;
        let mut g = self.inner.lock().unwrap();
        if let Some(issue) = args["issue"].as_str() {
            g.cfg.work.get_or_insert_with(Default::default).issue = issue.to_owned();
        }
        let work =
            g.cfg.work.as_mut().filter(|w| !w.issue.is_empty()).ok_or("this block wasn't started on an issue")?;
        if let Some(p) = args["project"].as_str().filter(|p| !p.is_empty()) {
            work.project = Some(p.to_owned());
        }
        work.boards = boards;
        drop(g);
        self.changed();
        Ok(json!({}))
    }

    /// `restart` (Arugula #2289): its agent server stopped, whatever it's
    /// doing (a stuck turn too), and started again in this block on the
    /// same conversation (`session/resume`, else `session/load`), with its
    /// directory, worktree, mode and rules, which are the block's. What's
    /// queued stays, and is sent once the conversation is open again.
    fn restart(&self, by: Option<&str>) -> Result<Value, String> {
        let mut g = self.inner.lock().unwrap();
        self.continue_import(&mut g)?;
        let working = g.prompt_id.is_some() && !g.result_in;
        // What the old server's exit would have said, had it been let finish
        // (its `Closed` is the old generation's, and ignored).
        end_hosted_turn(&self.ctx, &mut g);
        for tag in std::mem::take(&mut g.mention_turn) {
            self.ctx.followup_turn(tag.to_tag(), mux::Turn::Dropped(mux::DropWhy::Stopped));
        }
        if let Some(l) = g.link.take() {
            l.stop();
        }
        g.pid = None;
        let mut e = json!({ "e": "restart", "working": working });
        if let Some(by) = by {
            e["by"] = json!(by);
        }
        g.note(e);
        self.spawn(&mut g);
        drop(g);
        self.changed();
        Ok(json!({}))
    }

    /// Arugula #2414: hide `servers` from the strip of every agent block on
    /// this machine, for good.
    fn mcp_hide(&self, args: &Value) -> Result<Value, String> {
        let names: Vec<&str> = args["servers"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        if names.is_empty() {
            return Err("mcp_hide takes servers".into());
        }
        let mut set = mcp_auth::hidden(&self.ctx.state_dir);
        set.extend(names.into_iter().map(str::to_owned));
        mcp_auth::set_hidden(&self.ctx.state_dir, set)?;
        everyone_changed();
        Ok(json!({}))
    }

    /// Arugula #2414: show every hidden server again.
    fn mcp_show(&self) -> Result<Value, String> {
        mcp_auth::set_hidden(&self.ctx.state_dir, Default::default())?;
        everyone_changed();
        Ok(json!({}))
    }

    /// Arugula #2392: sign in to an MCP server of its that needs it, in
    /// the person's browser: the session reopens with it (after the turn,
    /// if one is running), and its link comes as the block's ask.
    fn mcp_sign_in(&self, args: &Value, by: Option<&str>) -> Result<Value, String> {
        let Some(name) = args["server"].as_str().map(str::trim).filter(|n| !n.is_empty()) else {
            return Err("mcp_sign_in takes a server".into());
        };
        let mut g = self.inner.lock().unwrap();
        if !says_mcp_status(&g) {
            return Err("only a Claude Code agent's MCP servers sign in from its block".into());
        }
        let Some(seen) = g.mcp_seen.iter().find(|s| s.name == name).cloned() else {
            return Err(format!("{name} isn't one of its MCP servers"));
        };
        if seen.status != "needs-auth" {
            return Err(format!("{name} doesn't need a sign-in (it's {})", seen.status));
        }
        if seen.source.as_deref() == Some("claudeai") {
            return Err(format!(
                "{name} is a claude.ai connector: sign in to it at {}",
                mcp_auth::CLAUDE_AI_CONNECTORS
            ));
        }
        if self.ctx.sprite.is_some() {
            return Err("its Claude Code runs on a VM, which a sign-in page can't call back to".into());
        }
        let started = g.signing.iter().any(|n| n == name) || g.asks.iter().any(|a| Inner::oauth_of(a) == Some(name));
        if started {
            return Ok(json!({ "server": name, "after_turn": g.sign_in_waiting }));
        }
        // Where its Claude Code reads its settings: as its environment has
        // it (the block's, else the daemon's).
        let dir = g
            .cfg
            .def
            .claude_config_dir
            .clone()
            .or_else(|| self.ctx.env.iter().rev().find(|(k, _)| k == defs::CLAUDE_CONFIG_DIR).map(|(_, v)| v.clone()))
            .or_else(|| std::env::var(defs::CLAUDE_CONFIG_DIR).ok());
        let file = mcp_auth::config_file(&self.ctx.home, dir.as_deref());
        let server = mcp_auth::config(&file, g.cfg.cwd.as_deref(), name, seen.source.as_deref())?;
        g.sign_in.retain(|s| s["name"] != name);
        g.sign_in.push(server);
        g.signing.push(name.to_owned());
        let wait = g.sign_in_waiting || !sign_in_idle(&g);
        let mut e = json!({ "e": "mcp_sign_in", "server": name, "after_turn": wait });
        if let Some(by) = by {
            e["by"] = json!(by);
        }
        g.note(e);
        if wait {
            g.sign_in_waiting = true;
        } else {
            start_sign_in(&self.ctx, &mut g);
        }
        drop(g);
        self.changed();
        Ok(json!({ "server": name, "after_turn": wait }))
    }

    fn start(&self) -> Result<Value, String> {
        let mut g = self.inner.lock().unwrap();
        if g.link.is_some() && !matches!(g.status, Status::Exited | Status::Stopped) {
            return Err("it's already running".into());
        }
        self.continue_import(&mut g)?;
        self.spawn(&mut g);
        drop(g);
        self.changed();
        Ok(json!({}))
    }
}

/// When a block's directory was made (ms), or now.
fn block_made(dir: &Path) -> u64 {
    std::fs::metadata(dir)
        .and_then(|m| m.created().or_else(|_| m.modified()))
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or_else(arugula_e2e::now_ms, |d| d.as_millis() as u64)
}

impl Block for Agent {
    fn kind(&self) -> BlockType {
        if self.chat { BlockType::Chat } else { BlockType::Agent }
    }

    fn config(&self) -> Value {
        serde_json::to_value(&self.inner.lock().unwrap().cfg).unwrap_or_default()
    }

    fn summary(&self) -> crate::block::Summary {
        let g = self.inner.lock().unwrap();
        // A stopped agent isn't running (UI audit #154).
        let stopped = matches!(g.status, Status::Exited | Status::Stopped);
        // A project alone is no card: its session's is shown.
        let on_issue = g.cfg.work.as_ref().filter(|w| !w.issue.is_empty()).map(|w| arugula_proto::OnIssue {
            issue: w.issue.clone(),
            project: w.project.clone(),
            boards: w
                .boards
                .iter()
                .map(|b| arugula_proto::OnBoard {
                    project: b.project.clone(),
                    board: b.board.clone(),
                    title: b.title.clone(),
                    row: b.row.clone(),
                })
                .collect(),
        });
        let worktree = g.cfg.worktree.as_ref().map(|w| w.path.clone());
        let session = g.cfg.session.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
        crate::block::Summary { title: g.shown_title(), session, on_issue, worktree, stopped, ..Default::default() }
    }

    fn state(&self) -> Value {
        self.inner.lock().unwrap().state(&self.ctx)
    }

    fn state_and_changed(&self) -> Option<(Value, u64)> {
        Some(self.inner.lock().unwrap().state_and_changed(&self.ctx))
    }

    #[cfg(feature = "labs")]
    fn wrote_run(&self, id: &str) -> bool {
        self.inner.lock().unwrap().turns.iter().any(|t| t.run.as_deref() == Some(id))
    }

    fn text(&self) -> String {
        let g = self.inner.lock().unwrap();
        let mut head = format!("# {}", g.shown_title().unwrap_or_else(|| g.cfg.def.label()));
        if let Some(cwd) = &g.cfg.cwd {
            head.push_str(&format!(" in {cwd}"));
        }
        if let Some(w) = &g.worn {
            head.push_str(&format!("\n\n_{}_", w.text()));
        }
        let mut out = format!("{head}\n\n{}", g.t.markdown());
        for p in &g.pending {
            out.push_str(&format!("**Waiting for approval:** `{}` (`approve {}`)\n\n", p.title, p.id));
        }
        for a in g.asks.iter().filter(|a| !a.ask.accepted) {
            out.push_str(&format!("**Waiting for your answer:** {} (`answer {}`)\n\n", a.ask.headline(), a.ask.id));
        }
        if let Some(fix) = g.adapter.as_ref().and_then(|a| adapter_fix(a, self.ctx.id)) {
            out.push_str(&fix);
        }
        out
    }

    fn messages(&self) -> Option<Vec<String>> {
        Some(self.inner.lock().unwrap().t.messages())
    }

    fn call(&self, method: &str, args: Value) -> BoxFuture<'static, Result<Value, String>> {
        self.call_by(method, args, None)
    }

    fn call_by(&self, method: &str, args: Value, by: Option<&str>) -> BoxFuture<'static, Result<Value, String>> {
        if self.inner.lock().unwrap().cfg.def.agent == Kind::Managoat
            && !matches!(method, "state" | "image" | "set_title" | "set_work")
        {
            return Box::pin(async { Err(defs::CLOUD_MIGRATION.into()) });
        }
        let result = match method {
            "send" => self.send(&args, by),
            "interrupt" => self.interrupt(&args),
            "approve" => self.approve(&args, by),
            "deny" => self.deny(&args, by),
            "answer" => self.answer(&args, by),
            "decline" => self.decline(&args, by),
            "cancel" => self.cancel(),
            // After a restart cut a turn off, Continue sends the agent on
            // (#680); otherwise it starts a stopped agent.
            // Continue with a first prompt (Arugula #1466): sending it is
            // what continues a stopped one.
            "continue" if args["text"].as_str().is_some_and(|t| !t.trim().is_empty()) => self.send(&args, by),
            "continue" if self.cut_off() => {
                self.inner.lock().unwrap().cut = false;
                self.send(&json!({ "text": CUT_PROMPT }), by)
            }
            "start" | "resume" | "continue" => self.start(),
            "restart" => self.restart(by),
            "mcp_sign_in" => self.mcp_sign_in(&args, by),
            "mcp_hide" => self.mcp_hide(&args),
            "mcp_show" => self.mcp_show(),
            "fork" => self.fork(),
            "forget" => {
                let mut g = self.inner.lock().unwrap();
                let before = g.cfg.allow.len();
                match args["index"].as_u64() {
                    Some(i) if (i as usize) < before => {
                        g.cfg.allow.remove(i as usize);
                    }
                    Some(_) => return Box::pin(async { Err("no such rule".into()) }),
                    None => g.cfg.allow.clear(),
                }
                drop(g);
                self.changed();
                Ok(json!({}))
            }
            "set_title" => {
                let t = args["title"].as_str().map(str::trim).filter(|t| !t.is_empty());
                self.inner.lock().unwrap().cfg.title = t.map(str::to_owned);
                self.changed();
                Ok(self.state())
            }
            "set_work" => self.set_work(&args),
            "set_model" => self.set_model(&args),
            // Arugula #2140: its lead character's row, or null to let it go.
            "set_call_character" if args.is_object() || args.is_null() => {
                self.inner.lock().unwrap().cfg.call_character = Some(args).filter(|a| !a.is_null());
                self.changed();
                Ok(json!({}))
            }
            "set_call_character" => Err("set_call_character takes a character's row, or null".into()),
            // Arugula #2167: the recipe it was given last.
            "set_recipe_mark" => match args["mark"].as_str().map(str::trim).filter(|m| !m.is_empty()) {
                Some(m) => {
                    self.inner.lock().unwrap().cfg.recipe_mark = Some(m.to_owned());
                    self.changed();
                    Ok(json!({}))
                }
                None => Err("set_recipe_mark takes a mark".into()),
            },
            "state" => Ok(self.state()),
            "spend" => {
                let (cost, tokens) = self.inner.lock().unwrap().spend();
                Ok(json!({ "cost": cost, "tokens": tokens }))
            }
            "turn_result" => return self.turn_result(),
            "image" => images::read(&self.ctx.dir, args["name"].as_str().unwrap_or_default()),
            m => Err(no_method(self.kind(), m)),
        };
        Box::pin(async move { result })
    }

    fn close(&self) {
        // M184: on a hosted machine, its transcript goes to the project.
        arugulad_base::hosted::archive::closed(&self.ctx.rt, self.transcript());
        let mut g = self.inner.lock().unwrap();
        // Arugula #1910: a character's credential goes with its session.
        arugulad_base::acting::closed(&self.ctx.rt, g.cfg.session.as_deref());
        g.closing = true;
        // #662: the run loop stops at `closing`, before `Msg::Closed` could
        // tell its mentions. The running turn's is dropped, unless its
        // answer is already in (#606's held turn); what's queued never goes.
        let ran = if g.result_in { mux::Turn::Ended } else { mux::Turn::Dropped(mux::DropWhy::Exited) };
        for tag in std::mem::take(&mut g.mention_turn) {
            self.ctx.followup_turn(tag.to_tag(), ran);
        }
        for tag in g.queue.iter().flat_map(|q| q.mention.clone()) {
            self.ctx.followup_turn(tag.to_tag(), mux::Turn::Dropped(mux::DropWhy::Exited));
        }
        if let Some(l) = g.link.take() {
            l.stop();
        }
        if let Some(r) = g.relay.take() {
            r.stop();
        }
        if self.ctx.sprite.is_none() {
            link::forget_fds(self.ctx.id);
        }
        g.note(json!({ "e": "exit", "why": "closed", "closing": true }));
    }

    fn push_extra(&self) -> Option<Value> {
        let g = self.inner.lock().unwrap();
        if let Some(p) = g.pending.first() {
            return Some(json!({ "approve": { "id": p.id, "title": p.title } }));
        }
        let choice = g.open_ask()?.ask.push_choice()?;
        Some(json!({ "ask": choice }))
    }

    fn pid(&self) -> Option<u32> {
        self.inner.lock().unwrap().pid
    }

    fn waiting(&self) -> Option<crate::block::Waiting> {
        use arugula_proto::AskWhat;
        let g = self.inner.lock().unwrap();
        let agent = serde_json::to_value(g.cfg.def.agent).ok().and_then(|v| v.as_str().map(str::to_owned));
        let agent = agent.unwrap_or_else(|| "agent".into());
        let cwd = g.cfg.cwd.clone();
        if let Some(p) = g.pending.first() {
            let headline = format!("wants to run {}", p.title);
            return Some(crate::block::Waiting {
                id: p.id.clone(),
                what: AskWhat::Approve,
                headline,
                agent,
                cwd,
                at_ms: p.at_ms,
                questions: None,
            });
        }
        let e = g.open_ask()?;
        Some(crate::block::Waiting {
            id: e.ask.id.clone(),
            what: AskWhat::Question,
            headline: e.ask.headline(),
            agent,
            cwd,
            at_ms: e.ask.at_ms,
            questions: e.ask.questions.clone().filter(|_| e.ask.kind == arugula_proto::ask::AskKind::Questions),
        })
    }
}

/// A list of strings, skipping anything else.
/// An entry's fingerprint, to tell what changed since clients last saw it.
fn hash(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(|s| s.as_str().map(str::to_owned)).collect()
}

/// A prompt's files (M71), uploaded for this block with M70's route: an
/// image is kept in the block's folder (and its upload goes); anything else
/// goes as its path.
fn attach(ctx: &AgentCtx, q: &mut Queued, files: &[String]) -> Result<(), String> {
    #[cfg(unix)]
    for f in files {
        let path = crate::upload::take(ctx.id, f).map_err(|e| format!("{f}: {e}"))?;
        let bytes = std::fs::read(&path).map_err(|e| format!("{f}: {e}"))?;
        if images::sniff(&bytes).is_some() {
            q.images.push(images::keep(&ctx.dir, &bytes).map_err(|e| format!("can't keep {f}: {e}"))?);
            let _ = std::fs::remove_file(&path);
        } else {
            let sep = if q.text.is_empty() { "" } else { "\n\n" };
            q.text = format!("{}{sep}{}", q.text, path.display());
        }
    }
    #[cfg(not(unix))]
    if !files.is_empty() {
        let _ = (ctx, q);
        return Err("files can't be attached on this host yet".into());
    }
    Ok(())
}

/// " by Sam", when a note says who (M29).
fn by_of(e: &Value) -> String {
    e["by"].as_str().map(|b| format!(" by {b}")).unwrap_or_default()
}

/// An agent block's transcript from its directory alone (for search over
/// closed blocks too).
pub fn transcript_of(dir: &Path) -> Option<String> {
    if !matches!(std::fs::read_to_string(dir.join("kind")).ok()?.trim(), "agent" | "chat") {
        return None;
    }
    let log = PaneLog::open(dir.to_owned()).ok()?;
    let (_, bytes) = log.read_from(log.start()).ok()?;
    let mut inner = Inner::new(Config::default(), None);
    for line in bytes.split(|b| *b == b'\n') {
        inner.rebuild_line(line);
    }
    Some(inner.t.markdown())
}

/// `url` is an `http:` or `https:` address.
fn web_link(url: &str) -> bool {
    let head = url.get(..8).unwrap_or(url).to_ascii_lowercase();
    head.starts_with("https://") || head.starts_with("http://")
}
