//! The multiplexer task: owns the layout (`arugula_core::Mux`), the panes,
//! the connected clients and what's saved to disk. Every client message, API
//! call and pane notice goes through here, so layout changes, pane starts and
//! stops, resizes, attention and saves happen in one order.

mod api_calls;
mod attention;
mod blocks;
mod clients;
mod config;
mod followups;
mod info;
mod machines;
mod notices;
mod outside;
mod readers;
mod who_may;

pub use config::{AtExit, Config};
pub use outside::{
    CardsCall, CardsCx, Conversations, DropWhy, Followups, Notify, PaneCards, PaneGone, People, Tag, Turn, Usage,
};

/// Who answers an invite card: the owner, by any route.
pub const OWNER_ONLY: &str = "only the session's owner sends or declines an invite";

/// Who answers a Doc's share card (#1067): the owner, by any route.
pub const DOC_OWNER_ONLY: &str = "only the owner can share this Doc";

/// ...and closes the block it waits on (its drafts would go with it).
pub const CLOSE_OWNER_ONLY: &str = "only the session's owner closes an invite block";

/// What may be read here (M124): a pane or a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Readable {
    Pane(PaneId),
    Session(SessionId),
}

/// Who may read each pane and session here now (M124): by principal id,
/// each from when (ms; 0 is everything), and whether they only watch (a
/// viewer: they read and don't write). The owner isn't listed: they read
/// everything.
pub type Readers = Vec<(Readable, Vec<(String, u64, bool)>)>;

use self::attention::{TermAsk, Waiter};
use crate::{
    block::{Block, BlockCtx, EditorLink},
    osc::Signal,
    pane::{self, ExecRecord, Kept, Notice, NoticeSink, PaneHandle, Setup, Spawn, Start, Subscriber, ToClient, What},
    provider::Provider,
    store::{PaneLog, PaneMeta, Saved, StateDir, now_ms},
};
use arugula_core::{Intent, Mux, OptionScope, Role};
use arugula_proto::{
    Action, Activity, Attention, BlockType, ClientId, ClientMsg, Driver, Event, EventKind, Machine, MachineId,
    MachineState, Owner, PaneId, Policy, Presence, Reason, ReasonKind, ServerMsg, SessionId, TabId, WorkKind,
    api::{OpenRequest, PaneSummary, RunRequest},
    ask::Ask,
};
use arugula_vt::detect::AgentState;
use std::{
    collections::{BTreeMap, HashMap},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};
use tokio::{
    sync::{broadcast, mpsc, oneshot, watch},
    time::{Instant, sleep_until},
};
use tracing::{info, warn};

/// Layout changes are saved this long after the last one.
const SAVE_DEBOUNCE: Duration = Duration::from_millis(250);
/// Working directories and foreground commands change without layout
/// changes; look at them this often.
const REFRESH: Duration = Duration::from_secs(5);
/// A command that ran at least this long, finishing unwatched, is "done".
const DONE_AFTER_MS: u64 = 5_000;
/// A command that ran at least this long and failed is "failed" (M24);
/// quicker ones you were typing at anyway.
const FAILED_AFTER_MS: u64 = 3_000;
/// Everything else (activity, directories, commands) at most this often.
const TICK: Duration = Duration::from_secs(1);
/// How long a new client has to say what it wants before it's sent its
/// blocks anyway.
const BLOCKS_WAIT: Duration = Duration::from_secs(1);
/// How long the mux waits, before it answers anyone, for the panes it
/// restored to begin (Arugula #2349).
const RESTORED_BEGIN: Duration = Duration::from_secs(10);
/// A driver shows as typing this long after their last keystroke (#118).
const TYPING: Duration = Duration::from_secs(5);
/// A driver who hasn't typed in a pane this long stops driving it, so the
/// next to type drives (#118).
const DRIVER_LAPSE: Duration = Duration::from_secs(10 * 60);

/// [`DRIVER_LAPSE`], or `ARUGULA_DRIVER_LAPSE_MS` (for tests).
fn driver_lapse() -> Duration {
    std::env::var("ARUGULA_DRIVER_LAPSE_MS")
        .ok()
        .and_then(|ms| ms.parse().ok())
        .map(Duration::from_millis)
        .unwrap_or(DRIVER_LAPSE)
}

// `Api` has always been the largest; the lint fires since `Subscriber`
// lost its device certificate (huddles' signatures) and `Connect` shrank.
#[allow(clippy::large_enum_variant)]
pub enum Cmd {
    Connect {
        sub: Subscriber,
    },
    Disconnect {
        client: ClientId,
    },
    Msg {
        client: ClientId,
        msg: ClientMsg,
    },
    /// Typing. `client`: whose, to check (M12); `None` when the caller
    /// already did (the API).
    Input {
        client: Option<ClientId>,
        pane: PaneId,
        data: Vec<u8>,
    },
    Api(Api),
    /// Grants changed (M12): show each client what it may see now, and hang
    /// up on anyone left with nothing.
    AclChanged,
    /// A reset machine's sprite is gone: start its panes again on a new one.
    MachineReset(MachineId),
    /// Checkpoint every pane and save the layout, then reply.
    Shutdown(oneshot::Sender<()>),
}

/// What someone may read of the panes' history and events (M112): each
/// pane, with where a "from now" share (M13) starts for them, and the
/// machines those panes run on.
#[derive(Debug, Clone, Default)]
pub struct Scope {
    pub panes: BTreeMap<PaneId, Floor>,
    pub machines: std::collections::BTreeSet<MachineId>,
    /// The sessions it covers, with when a "from now" share starts (ms):
    /// for a closed pane's stored events (#1035), which no tab has now.
    pub sessions: BTreeMap<SessionId, u64>,
}

/// Where a pane's history starts for someone: its output offset, and when
/// (ms). Both 0 but for a "from now" share.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Floor {
    pub offset: u64,
    pub at_ms: u64,
}

impl Scope {
    /// Whether an event is in it: its pane's, at or after the pane's floor,
    /// or a machine's (no pane) that runs one of its panes.
    pub fn keeps(&self, e: &Event) -> bool {
        match e.pane {
            Some(p) => self.panes.get(&p).is_some_and(|f| e.at_ms >= f.at_ms),
            None => match &e.kind {
                EventKind::Machine { machine, .. } => self.machines.contains(machine),
                _ => false,
            },
        }
    }

    /// Whether a stored lifecycle event (#1035) is in it: as [`Self::keeps`]
    /// says, or, for a pane that has since closed (`closed`) or a machine,
    /// by the session it happened in. A private pane's stays the owner's.
    pub fn keeps_stored(&self, s: &crate::store::SystemEvent, closed: &std::collections::BTreeSet<PaneId>) -> bool {
        if self.keeps(&s.event) {
            return true;
        }
        let gone = s.event.pane.is_none_or(|p| closed.contains(&p) && !self.panes.contains_key(&p));
        gone && !s.private && s.sessions.iter().any(|x| self.sessions.get(x).is_some_and(|at| s.event.at_ms >= *at))
    }
}

/// Requests from the HTTP API and the CLI.
pub enum Api {
    Panes(oneshot::Sender<Vec<PaneSummary>>),
    /// Every session, with its project and work ([`arugula_core::Session`]),
    /// panes or none: what the machine tells control of them.
    Sessions(oneshot::Sender<Vec<arugula_core::Session>>),
    /// Whether a session may still get its project from a pane's linked
    /// repo ([`arugula_core::Session::inferable`]): asked before control is.
    Inferable(SessionId, oneshot::Sender<bool>),
    /// A session's project, from its pane's linked repo (`owner/name`):
    /// set only while it may be ([`arugula_core::Mux::infer_project`]).
    /// Whether it was set.
    InferProject(SessionId, arugula_core::ProjectRef, String, oneshot::Sender<bool>),
    /// The owner's default project, for a session nothing placed
    /// ([`arugula_core::Mux::default_project`]). Whether it was set.
    DefaultProject(SessionId, arugula_core::ProjectRef, oneshot::Sender<bool>),
    /// The repos sessions' inferred projects came from
    /// ([`arugula_core::Mux::project_repos`]).
    ProjectRepos(oneshot::Sender<Vec<String>>),
    /// A repo's project now: the sessions inferred from it follow
    /// ([`arugula_core::Mux::follow_repo`]). The sessions it moved.
    FollowRepo(String, arugula_core::ProjectRef, oneshot::Sender<Vec<SessionId>>),
    /// Control's word on a project: its sessions take its name and team
    /// ([`arugula_core::Mux::project_known`], Arugula #1162). The sessions
    /// it changed.
    ProjectKnown(arugula_core::ProjectRef, oneshot::Sender<Vec<SessionId>>),
    /// The projects the sessions are in, each once.
    SessionProjects(oneshot::Sender<Vec<String>>),
    /// Whether a session may still get its card from a pane's branch
    /// ([`arugula_core::Session::work_inferable`]): asked before control is.
    WorkInferable(SessionId, oneshot::Sender<bool>),
    /// A session's card, from its pane's branch, and its project's name:
    /// set only while it may be ([`arugula_core::Mux::infer_work`]).
    /// Whether it was set.
    InferWork(SessionId, arugula_core::WorkRef, Option<String>, oneshot::Sender<bool>),
    /// A session's work set by hand ([`Intent::SetSessionWork`]), and its
    /// project's name: why not, if it was refused.
    SetSessionWork(SessionId, Option<arugula_core::WorkRef>, Option<String>, oneshot::Sender<Result<(), String>>),
    /// A session's project set by hand ([`Intent::SetSessionProject`]),
    /// as Move to project asks it through control (Arugula #1166): why
    /// not, if it was refused.
    SetSessionProject(SessionId, arugula_core::ProjectRef, oneshot::Sender<Result<(), String>>),
    /// A session's card back to the one its branch gives (Arugula #1019,
    /// [`arugula_core::Mux::unset_work`]): why not, if there's no session.
    UnsetWork(SessionId, oneshot::Sender<Result<(), String>>),
    Run(RunRequest, oneshot::Sender<Result<PaneId, String>>),
    /// [`Api::Run`] for an agent's resume command (Continue here, Arugula
    /// #2075): its shell is interactive too, so what the person's rc files
    /// put on PATH (`~/.zshrc`, `~/.bashrc`) finds the agent.
    RunAgent(RunRequest, oneshot::Sender<Result<PaneId, String>>),
    Pane(PaneId, oneshot::Sender<Option<PaneHandle>>),
    /// The Claude Code conversation running in a terminal now, by its id,
    /// as its hooks said (#512), or its session files when the hooks
    /// haven't spoken.
    Conversation(PaneId, oneshot::Sender<Option<String>>),
    Attention(PaneId, Attention, Option<String>, Option<arugula_proto::AskWhat>, oneshot::Sender<bool>),
    /// Every pane that wants you and why (M24), within what someone may
    /// read (`None`: the owner).
    AttentionList(Option<crate::acl::Principal>, oneshot::Sender<Vec<arugula_proto::api::AttentionItem>>),
    /// Why one pane wants you now, and whether it's a block (else a
    /// terminal).
    Reason(PaneId, oneshot::Sender<Option<(Reason, bool)>>),
    /// Raise attention that belongs to no pane, or count it into the one
    /// with its key (#551).
    RaiseNotice(arugula_proto::Notice, oneshot::Sender<()>),
    /// Take a notice away by its key; whether one was there.
    ClearNotice(String, oneshot::Sender<bool>),
    Close(PaneId, oneshot::Sender<bool>),
    /// Open a block of any type; for a guest (M14), their principal: then
    /// it must be an agent beside a pane they edit, and runs on a VM of
    /// theirs.
    Open(OpenRequest, Option<crate::acl::Principal>, oneshot::Sender<Result<PaneId, String>>),
    /// A non-terminal block, to describe or call.
    Block(PaneId, oneshot::Sender<Option<Arc<dyn Block>>>),
    /// The display blocks an agent block opened, and those they opened,
    /// that closing it closes too (Arugula #1743).
    Opened(PaneId, oneshot::Sender<Vec<PaneId>>),
    Machines(oneshot::Sender<Vec<Machine>>),
    /// The machine a pane runs on.
    MachineOf(PaneId, oneshot::Sender<Option<Machine>>),
    /// Give a pane's machine to its tab.
    ShareMachine(PaneId, oneshot::Sender<Result<(), String>>),
    /// Delete and recreate a machine; its panes restart by policy.
    ResetMachine(MachineId, oneshot::Sender<Result<(), String>>),
    /// A question asked in a terminal (`arugula ask`, from Claude Code's
    /// hook), or on a block (M35: a studio box's agent, through its
    /// follower): shown beside it until answered. The reply carries a
    /// token (for withdrawing exactly this one) and where the answer will
    /// come, with who gave it.
    Ask(PaneId, Box<Ask>, oneshot::Sender<Result<(u64, oneshot::Receiver<Replied>), String>>),
    /// Whether the daemon holds a question open on a pane or block (one
    /// raised through `Ask`), so its answer goes there and not to the
    /// block's own methods.
    Holds(PaneId, oneshot::Sender<bool>),
    /// A client answered a terminal's question (`id`: which; `None`: the
    /// one open). Replies with the question, or why not.
    AskReply(PaneId, Option<String>, AskReply, Option<Driver>, oneshot::Sender<Result<Ask, String>>),
    /// Claude Code's hooks in a terminal (M29: `arugula hook`): a
    /// `PreToolUse` names the tool call a permission card is for; it and
    /// `PostToolUse`, `Stop` and `UserPromptSubmit` close a card the
    /// terminal answered first.
    Hook(PaneId, serde_json::Value),
    /// A tool call ended (#644): a tagged follow-up waiting for the pane, if there is
    /// one and the hook is from its own conversation.
    TakeTagged(PaneId, serde_json::Value, oneshot::Sender<Option<(String, arugula_proto::Driver, Option<u64>)>>),
    /// The hook printed follow-up `id` it was given (#630): it's done.
    FollowUpAck(PaneId, u64, oneshot::Sender<bool>),
    /// The tool each pane's session last ran (#645).
    LastTools(oneshot::Sender<HashMap<PaneId, String>>),
    /// What Claude Code running in a pane says of its session from inside
    /// it (#450, its arugula-live mod), as the agent block's `context`
    /// reads (`PaneInfo.live`); `None` forgets it. With the pid of the
    /// Claude Code that said it (#453), kept while that runs in front of
    /// the pane, through a `tmux` client too; without, while the pane runs
    /// Claude Code itself.
    Live(PaneId, Option<serde_json::Value>, Option<u32>),
    /// `arugula inbox` (Claude Code's background `Stop` hook): wait for a
    /// follow-up. One waiter per pane; a newer one replaces it. The reply
    /// carries a token (to drop exactly this one) and where it will come.
    Inbox(PaneId, serde_json::Value, oneshot::Sender<Result<(u64, oneshot::Receiver<InboxReply>), String>>),
    /// The waiter went away (Claude Code exited, or ended it at its
    /// hook's timeout).
    InboxGone(PaneId, u64),
    /// Whether nothing of Claude Code's hooks in the pane would take a
    /// follow-up queued now (Arugula #2022): see `Mux::deaf`.
    Deaf(PaneId, oneshot::Sender<bool>),
    /// A follow-up for Claude Code in a terminal, from `by`: delivered at
    /// once if it waits, else queued for when it does. `Ok(true)`: it
    /// went straight in. With the tag the binary gave it (#540, #675),
    /// whose turn is reported.
    FollowUp(PaneId, String, Driver, Option<Tag>, oneshot::Sender<Result<bool, String>>),
    /// The owner tapped deliver on a held follow-up (#579): it leaves the
    /// pane's queue and comes back as the text to type, and its turn starts.
    HeldDeliver(PaneId, oneshot::Sender<Result<String, String>>),
    /// The owner dismissed the held follow-ups' card (#579): how many went.
    HeldDrop(PaneId, oneshot::Sender<usize>),
    /// The agent in a pane raised a card on its person (Arugula
    /// #1464): its id (`prp_…`) and one line of what it waits for. The pane
    /// waits on them while it's open. False: no such pane.
    WaitsOn(PaneId, String, String, oneshot::Sender<bool>),
    /// A card was answered or cancelled, by its id: no pane waits
    /// on it now.
    WaitsSettled(String, oneshot::Sender<()>),
    /// Silence tagged follow-ups for a pane, or not (#579). It lasts as
    /// long as the pane. False: no such terminal.
    SilenceTagged(PaneId, bool, oneshot::Sender<bool>),
    /// An agent block's turn for a tagged follow-up started or ended
    /// (#611): the block says so, and it goes to the same [`Followups`] a
    /// terminal's does.
    FollowupTurn(PaneId, Tag, Turn),
    /// The turn that took a block's tagged follow-ups failed (Arugula
    /// #1822): [`Followups::failed`].
    FollowupFailed(PaneId, Vec<Tag>, String),
    /// Someone answered a block's approval or question (M29), for its
    /// card, the pane's history and the audit log: `(id, how, headline)`.
    Answered(PaneId, Driver, String, String, String),
    /// What to call someone (M13), for attribution.
    Who(crate::acl::Principal, oneshot::Sender<Driver>),
    /// The asker gave up (Claude Code interrupted it): close the card.
    /// With a token, only if it's still that registration's.
    AskWithdraw(PaneId, Option<String>, Option<u64>),
    /// Someone's role on the session a pane or block is in (M12), and for
    /// a "from now" share where its output may start for them (M13).
    RoleOn(crate::acl::Principal, PaneId, oneshot::Sender<Option<(Role, Option<u64>)>>),
    /// Whether a guest may type in a pane on this machine (M14).
    MayDrive(crate::acl::Principal, PaneId, oneshot::Sender<Result<(), String>>),
    /// M124: who may read each pane and session here.
    Readers(oneshot::Sender<Readers>),
    /// Where an invite to a session opens (#233): the pane given, if it's
    /// in the session, else the session's first; and the session's name.
    InviteTo(SessionId, Option<PaneId>, oneshot::Sender<Result<(PaneId, String), String>>),
    /// Trust someone (by principal id) with a pane on this machine for so
    /// many minutes (#233: an invite's `drive_minutes`), as the owner's
    /// pane menu does (M14). Nothing on a VM, a block or a team's machine
    /// (false).
    Trust(PaneId, String, u32, oneshot::Sender<bool>),
    /// A notice for whoever (by principal id) is connected.
    Tell(String, String),
    /// Who is trusted with which pane on this machine now (Arugula #681):
    /// each live grant of trust as (pane, principal id, until ms).
    Trusted(oneshot::Sender<Vec<(PaneId, String, u64)>>),
    /// The panes `who` may read the history and events of (M112): every
    /// pane of a session (`Some`), or of every session they reach, that's
    /// readable to them. `None` when there's no such session, or `who` has
    /// no role on it.
    Scope(crate::acl::Principal, Option<SessionId>, oneshot::Sender<Option<Scope>>),
    /// Where each pane of a session's output ends now (a "from now" share
    /// starts there).
    SessionEnds(SessionId, oneshot::Sender<Option<BTreeMap<PaneId, u64>>>),
    /// An MCP client started this pane or block (M16): shown on it, and
    /// what lets an agent block's token drive it.
    StartedBy(PaneId, arugula_proto::StartedBy),
    /// A terminal is an editor block (#1734): the editor it runs, which
    /// it's listed and drawn as whatever its foreground is.
    EditorApp(PaneId, String),
    /// Set a pane's restart policy, but only while it's still `was`: an
    /// editor block keeps its own up to date (#1734), and a policy someone
    /// picked since is theirs. Whether it changed.
    SwapPolicy(PaneId, Policy, Policy, oneshot::Sender<bool>),
    /// The guest (principal id) behind a pane or block, if any: who
    /// started it, or the agent that did, or whose VM it runs on.
    GuestBehind(PaneId, oneshot::Sender<Option<String>>),
    /// Typing by an MCP client (M16): as theirs, in the pane's history.
    InputBy(PaneId, Vec<u8>, String),
    /// An editor joined the swarm (M28): it gets an id of its own.
    EditorJoin(Arc<dyn Block>, oneshot::Sender<PaneId>),
    /// ...and left.
    EditorLeave(PaneId),
    /// The editor running in a terminal (#1730) says it's there: the pane
    /// shows what it reports, and following the pane follows it. With
    /// `replace`, it takes the place of one already there (arugula.nvim
    /// over what the daemon reads from nvim's own socket); without, it's
    /// refused then. `Err`: no such terminal here, or one is there.
    EditorAttach(PaneId, Arc<dyn EditorLink>, bool, oneshot::Sender<Result<(), String>>),
    /// ...and it went away (only if it's still the one there).
    EditorDetach(PaneId, Arc<dyn EditorLink>),
    /// Every terminal on this host and its process's pid, for what looks
    /// for programs in them (an editor, #1730). Not those on a machine.
    Terminals(oneshot::Sender<Vec<(PaneId, Option<u32>)>>),
    /// A call on the cards that make terminals wait (#699), run on the mux
    /// task with what they may do to it. It carries its own reply, if it
    /// has one, and isn't run if there are no cards.
    Cards(CardsCall),
    /// Every editor in the swarm (M28), as `who` may see them.
    Editors(Option<crate::acl::Principal>, oneshot::Sender<Vec<serde_json::Value>>),
    /// A pane in a tab of its own (M37: an issue, before its agent joins
    /// it): taken out of the tab it shares, next to it, and named if the
    /// tab has no name.
    OwnTab(PaneId, Option<String>, oneshot::Sender<Result<(), String>>),
    /// Home and the environment an agent block gets (#111: whether its
    /// adapter can start).
    AgentEnv(oneshot::Sender<(PathBuf, Vec<(String, String)>)>),
    /// An ssh guest with a read-write invite typed (M65). Refused while
    /// someone else drives; the first keys take the pane, and its size, as
    /// `arugula attach` does.
    #[cfg(feature = "labs")]
    GuestInput {
        pane: PaneId,
        client: ClientId,
        by: Driver,
        data: Vec<u8>,
        size: (u16, u16),
        reply: oneshot::Sender<Result<(), String>>,
    },
    /// Their window changed: the pane follows if they drive it.
    #[cfg(feature = "labs")]
    GuestSize {
        pane: PaneId,
        client: ClientId,
        who: String,
        size: (u16, u16),
    },
    /// They left: they drive nothing and size nothing.
    #[cfg(feature = "labs")]
    GuestLeft {
        client: ClientId,
        who: String,
    },
}

/// What a terminal's question got.
#[derive(Debug, Clone, PartialEq)]
pub enum AskReply {
    /// The card's fields (as AskUserQuestion's form names them).
    Answer(serde_json::Value),
    /// Skipped.
    Decline,
    /// "Answer in terminal": let the program show its own picker.
    Terminal,
    /// It went away (its pane closed, or a newer one replaced it).
    Withdrawn,
    /// A permission card (M29) allowed it; with one of Claude Code's
    /// suggestions to keep as a rule.
    Allow { always: Option<serde_json::Value> },
    /// ...or denied it, saying why.
    Deny { message: String },
}

/// What a question's asker gets: the answer, and who gave it (`None`:
/// nobody did; it was withdrawn).
pub type Replied = (AskReply, Option<Driver>);

/// What a follow-up waiter (`arugula inbox`) gets.
#[derive(Debug, Clone, PartialEq)]
pub enum InboxReply {
    FollowUp {
        text: String,
        by: Driver,
        /// What the hook acks once it printed it (#630), if it acks.
        id: Option<u64>,
    },
    /// A newer waiter took its place.
    Replaced,
}

#[derive(Clone)]
pub struct MuxHandle {
    tx: mpsc::UnboundedSender<Cmd>,
    events: broadcast::Sender<Event>,
    /// Bumped whenever who may read what could have changed (`Daemon::access`).
    access: watch::Sender<u64>,
    pub store: StateDir,
    pub provider: Option<Arc<dyn Provider>>,
    /// Tags execs on machines (`ARUGULA_EXEC`; see `mux::exec_tag`).
    pub daemon_id: String,
    /// This host's files, as the `fs` methods may read them.
    pub fs: Arc<crate::fs::Scope>,
    /// The user's shell environment, here and on machines (#74).
    pub shell_env: Arc<crate::shellenv::ShellEnv>,
    /// The block types this build makes.
    pub kinds: Arc<crate::block::BlockKinds>,
    /// The agents configured here, from `chant audit --agents` (#145).
    pub inventory: Arc<crate::inventory::Inventory>,
}

impl MuxHandle {
    pub fn send(&self, cmd: Cmd) {
        let _ = self.tx.send(cmd);
    }

    pub async fn shutdown(&self) {
        let (tx, rx) = oneshot::channel();
        self.send(Cmd::Shutdown(tx));
        let _ = rx.await;
    }

    pub fn events(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }

    /// Changes whenever who may read what could have changed: grants, a
    /// pane made private, the layout. A stream the mux doesn't track (an
    /// HTTP follow) asks again for its reader's role when it does.
    pub fn access_changes(&self) -> watch::Receiver<u64> {
        self.access.subscribe()
    }

    pub async fn api<T>(&self, make: impl FnOnce(oneshot::Sender<T>) -> Api) -> Option<T> {
        let (tx, rx) = oneshot::channel();
        self.send(Cmd::Api(make(tx)));
        rx.await.ok()
    }
}

/// What was last written to layout.json, to skip writing it unchanged.
type SavedParts = (Mux, BTreeMap<PaneId, PaneMeta>, BTreeMap<MachineId, Machine>);

/// A random number for generated names.
fn seed() -> u64 {
    use std::hash::BuildHasher;
    std::collections::hash_map::RandomState::new().hash_one(now_ms())
}

/// The agent a command line runs, seen through wrappers (#145).
fn agent_in(text: &str) -> Option<String> {
    crate::classify::agent(text).map(str::to_owned)
}

/// Tags a pane's execs on machines (`ARUGULA_EXEC`).
pub fn exec_tag(daemon_id: &str, pane: PaneId) -> String {
    format!("{daemon_id}-p{pane}")
}

struct Daemon {
    mux: Mux,
    panes: HashMap<PaneId, PaneHandle>,
    meta: HashMap<PaneId, PaneMeta>,
    /// While an intent's effects run: each pane's session, privacy and
    /// machine from before it, so a pane it closed (or a machine that goes
    /// with it) is stored with where it was (#1035).
    was: HashMap<PaneId, (Option<SessionId>, bool, Option<MachineId>)>,
    /// Panes and sessions that closed, for their threads' readers
    /// (`readers.rs`); saved with the layout.
    closed: crate::store::Closed,
    attention: HashMap<PaneId, Attention>,
    /// Why each pane wants you (M24), as recorded when it started to.
    reasons: HashMap<PaneId, Reason>,
    /// The agent each pane's screen is read for (#145), and what its
    /// screen last said.
    watching: HashMap<PaneId, &'static str>,
    /// Agents with rules whose screens aren't read: not configured on this
    /// machine, says the inventory.
    unread: HashMap<PaneId, &'static str>,
    screen: HashMap<PaneId, AgentState>,
    /// What the programs in each pane say they're doing (OSC 7501, #720),
    /// the attention that last put the pane in, and when it last pushed.
    status: HashMap<PaneId, crate::status::Book>,
    status_shown: HashMap<PaneId, Attention>,
    status_pushed: HashMap<PaneId, Instant>,
    /// Panes typed in since their agent was last idle: its next idle ends
    /// a turn someone started (a spinner at startup doesn't).
    turn_typed: std::collections::HashSet<PaneId>,
    /// Terminals one of Arugula's Claude Code hooks has spoken from, while
    /// Claude Code runs there (`PaneInfo.unhooked`).
    hooked: std::collections::HashSet<PaneId>,
    /// Terminals and agent blocks whose owner silenced tagged follow-ups
    /// (#579, #1070), for as long as the pane lives
    /// (`PaneInfo.mentions_off`).
    tagged_off: std::collections::HashSet<PaneId>,
    /// The session in each pane that heard how a mid-turn follow-up
    /// arrives (#644). Not kept across a restart: until its next
    /// `SessionStart`, a session gets them between turns.
    midturn_told: HashMap<PaneId, String>,
    /// The tool each pane's session last ran (#645).
    last_tools: HashMap<PaneId, String>,
    /// When each terminal's Claude Code was last heard, and whether that
    /// was inside a turn (a prompt, a tool call, a follow-up handed to its
    /// waiter) or its end (`Stop`) (Arugula #2022): a follow-up queued
    /// mid-turn is taken at its next tool call or its end, and a held one's
    /// card says how long the session has been idle.
    turn_heard: HashMap<PaneId, (u64, bool)>,
    /// The card for the follow-ups held on each terminal whose hooks aren't
    /// listening (#579): typed only when the owner taps deliver.
    held: HashMap<PaneId, Reason>,
    /// The cards each pane's agent raised on its person that
    /// are still open (Arugula #1464), and whether the owner dismissed what
    /// they show.
    waits: HashMap<PaneId, attention::Waits>,
    /// What Claude Code in each pane said of its session from inside it
    /// (#450), while it runs there (`PaneInfo.live`).
    live: HashMap<PaneId, serde_json::Value>,
    /// The Claude Code process each pane's `live` came from (#453).
    live_pid: HashMap<PaneId, u32>,
    /// The last link to a PR or an issue each terminal printed
    /// (`PaneInfo.link`).
    links: HashMap<PaneId, String>,
    /// Terminals brought back at startup that didn't keep running across
    /// it (`PaneInfo.restored`).
    restored: std::collections::HashSet<PaneId>,
    clients: HashMap<ClientId, Subscriber>,
    /// The pane each client's focused window is looking at.
    focus: HashMap<ClientId, PaneId>,
    /// Whether each desktop window has the keyboard, as it last said
    /// (#1572). Phones and older clients never say.
    front: HashMap<ClientId, bool>,
    /// When each client was last told it can't type somewhere (once is
    /// enough while it keeps trying).
    refused: HashMap<ClientId, Instant>,
    /// The tab each client shows (M13 presence).
    viewing: HashMap<ClientId, TabId>,
    /// ...and the one pane in it, on a phone.
    zoomed: HashMap<ClientId, PaneId>,
    /// ...and the cell area each client last said it shows a tab in, so a
    /// focus can take the tab for it (#439).
    view_size: HashMap<ClientId, (u16, u16)>,
    /// Blocks some client draws now (M11), as they were last told.
    drawn: std::collections::HashSet<PaneId>,
    /// This host's files, as `/api/fs` serves them.
    fs: Arc<crate::fs::Scope>,
    shell_env: Arc<crate::shellenv::ShellEnv>,
    inventory: Arc<crate::inventory::Inventory>,
    /// The inventory's generation the panes were last watched by.
    inventory_seen: u64,
    /// Who drives each pane (M13), and panes in pair mode.
    drivers: HashMap<PaneId, Driver>,
    pair: std::collections::HashSet<PaneId>,
    /// When each driver last typed in their pane, or took it (#118).
    drove: HashMap<PaneId, Instant>,
    /// Panes whose driver typed in the last `TYPING`.
    typing: std::collections::HashSet<PaneId>,
    /// How long an idle driver keeps a pane.
    lapse: Duration,
    /// Guests trusted to drive a pane on this machine (M14), until when.
    trust: HashMap<(PaneId, String), u64>,
    /// Size each pane was last given.
    sizes: BTreeMap<PaneId, (u16, u16)>,
    config: Config,
    store: StateDir,
    notices: NoticeSink,
    events: broadcast::Sender<Event>,
    /// Non-terminal blocks (terminals are in `panes`).
    blocks: HashMap<PaneId, Arc<dyn Block>>,
    /// The ids of both, for blocks to tell our panes from another daemon's
    /// (#77).
    ids: crate::block::PaneIds,
    /// Questions open in terminals, one per pane (M6c).
    asks: HashMap<PaneId, TermAsk>,
    /// Who answered each pane's last card (M29).
    answered: HashMap<PaneId, arugula_proto::ask::Answered>,
    /// Claude Code's recent `PreToolUse` hook inputs per pane, to match a
    /// permission card to its tool call.
    pre: HashMap<PaneId, std::collections::VecDeque<serde_json::Value>>,
    /// Follow-up waiters (`arugula inbox`), and follow-ups waiting for one.
    inbox: HashMap<PaneId, Waiter>,
    queued: followups::Queue,
    next_ask: u64,
    /// The next block an intent spawns is this type, with this config,
    /// instead of a terminal.
    next_block: Option<(BlockType, serde_json::Value)>,
    /// Why the last block failed to start, for `open_block` to report.
    last_block_error: Option<String>,
    /// The next pane an intent spawns runs this instead of a shell, and
    /// whether it ends in one (an agent's, Arugula #2330).
    next_spawn: Option<(Spawn, Option<String>, bool)>,
    /// ...and runs it on this machine.
    next_host: Option<MachineId>,
    /// ...which belongs to the new pane's tab, not the pane.
    next_owner_tab: bool,
    /// ...and starts its shell here (a directory on its host).
    next_cwd: Option<PathBuf>,
    /// To ourselves, for work finished in the background.
    /// Bumped when grants, privacy or the layout change (`access_moved`).
    access: watch::Sender<u64>,
    tx: mpsc::UnboundedSender<Cmd>,
    machines: BTreeMap<MachineId, Machine>,
    /// Attention that belongs to no pane, by key (#551).
    pane_less: BTreeMap<String, arugula_proto::Notice>,
    /// Panes a restart resumed an agent in, by the script resuming it
    /// ([`crate::resume::script`]): while their process runs it, their
    /// conversation is still running (#2428).
    resuming: HashMap<PaneId, String>,
    next_machine: MachineId,
    save_due: Option<Instant>,
    last_saved: Option<SavedParts>,
    shutting_down: bool,
    // ---- what clients were last sent (M23)
    /// Panes whose details changed since the last flush.
    dirty: Dirty,
    /// Send everyone a whole `State` at the next flush (grants changed).
    full: bool,
    /// When the next flush is due, if a change is waiting.
    flush_due: Option<Instant>,
    /// Per client: what it has, to send it only what changed.
    sent: HashMap<ClientId, Sent>,
    /// Clients that only want summaries (the swarm, the fleet).
    summary: std::collections::HashSet<ClientId>,
    /// Clients just connected, and when, that have yet to be sent their
    /// blocks: a client only says what it wants after its hello.
    blocks_due: HashMap<ClientId, tokio::time::Instant>,
    /// Clients that take agent blocks' states as patches (#713), with the
    /// blocks each has whole, to patch.
    patched: HashMap<ClientId, std::collections::HashSet<PaneId>>,
    /// Each pane's byte count at the last tick, and its activity.
    activity: HashMap<PaneId, (u64, Activity)>,
    last_tick: Instant,
    /// What the OS said each pane runs, and when it was read.
    procs: std::cell::RefCell<HashMap<PaneId, ProcSeen>>,
    /// Who follows each editor (M28).
    follows: HashMap<PaneId, std::collections::HashSet<ClientId>>,
    /// The editor running in each terminal that has one (#1730): its file,
    /// cursor and diagnostics go on the pane, and following the pane
    /// follows it.
    editors: HashMap<PaneId, Arc<dyn EditorLink>>,
    /// What makes terminals wait on you besides the mux itself (#699), and
    /// the card each pane shows from it (set through [`CardsCx::card`]).
    /// `None` while a call on it runs.
    cards: Option<Box<dyn PaneCards>>,
    card_of: HashMap<PaneId, (Reason, arugula_proto::DiffInfo)>,
}

/// Which panes changed.
#[derive(Default)]
enum Dirty {
    #[default]
    Clean,
    Panes(std::collections::HashSet<PaneId>),
    All,
}

/// What one person sees besides panes: machines, and who's here.
type Seen = (Vec<Machine>, Vec<Presence>, Vec<arugula_proto::Notice>);

/// A pane as one client has it.
type PaneJson = serde_json::Map<String, serde_json::Value>;

/// The changed panes as one person sees them (`None`: not any more).
type PaneView = Vec<(PaneId, Option<PaneJson>)>;

/// What one client was last sent.
#[derive(Default)]
struct Sent {
    rev: u64,
    panes: HashMap<PaneId, PaneJson>,
    machines: Vec<Machine>,
    presence: Vec<Presence>,
    notices: Vec<arugula_proto::Notice>,
}

/// A pane's working directory and foreground command, as the OS showed
/// them.
#[derive(Clone)]
struct ProcSeen {
    at: Instant,
    cwd: Option<String>,
    command: Option<String>,
    /// What it's busy with, from `command`, else the pane's own process
    /// (what `arugula run` started has no shell above it).
    work: WorkKind,
}

/// `kept`: pane terminals systemd kept for us across a restart, by FD name.
pub fn start(
    config: Config,
    store: StateDir,
    kept: HashMap<String, Kept>,
    cards: Option<Box<dyn PaneCards>>,
) -> MuxHandle {
    let (tx, rx) = mpsc::unbounded_channel();
    let (notices, notices_rx) = mpsc::unbounded_channel();
    let (events, _) = broadcast::channel(1024);
    let (access, _) = watch::channel(0u64);
    let mut private = config.private.clone();
    private.push(store.root().to_path_buf());
    let fs = Arc::new(crate::fs::Scope::new(config.home.clone(), private));
    // The user's shell environment (#74), resolved in the background.
    let shell_env = crate::shellenv::ShellEnv::new(
        config.shell.clone(),
        config.shell_args.iter().filter(|a| a.starts_with("--") && *a != "--login").cloned().collect(),
        config.home.clone(),
        config
            .env(0)
            .into_iter()
            .filter(|(k, _)| !k.starts_with("ARUGULA_") && !config.shell_env_skip.contains(k))
            .collect(),
        crate::shellenv::TIMEOUT,
    );
    shell_env.start();
    // Which agents are configured here (#145), read in the background.
    let inventory = crate::inventory::Inventory::new(shell_env.clone(), config.home.clone());
    inventory.refresh();
    let kinds = config.kinds.clone();
    let mut d = Daemon {
        mux: Mux::new(),
        panes: HashMap::new(),
        meta: HashMap::new(),
        was: HashMap::new(),
        closed: store.load_closed(),
        attention: HashMap::new(),
        reasons: HashMap::new(),
        watching: Default::default(),
        unread: Default::default(),
        screen: Default::default(),
        status: Default::default(),
        status_shown: Default::default(),
        status_pushed: Default::default(),
        turn_typed: Default::default(),
        hooked: Default::default(),
        tagged_off: Default::default(),
        midturn_told: Default::default(),
        last_tools: Default::default(),
        turn_heard: Default::default(),
        held: Default::default(),
        waits: Default::default(),
        live: HashMap::new(),
        live_pid: HashMap::new(),
        links: Default::default(),
        restored: Default::default(),
        clients: HashMap::new(),
        focus: HashMap::new(),
        front: HashMap::new(),
        refused: HashMap::new(),
        viewing: HashMap::new(),
        zoomed: HashMap::new(),
        view_size: HashMap::new(),
        drawn: Default::default(),
        fs: fs.clone(),
        shell_env: shell_env.clone(),
        inventory: inventory.clone(),
        inventory_seen: 0,
        drivers: HashMap::new(),
        pair: Default::default(),
        drove: HashMap::new(),
        typing: Default::default(),
        lapse: driver_lapse(),
        trust: HashMap::new(),
        sizes: BTreeMap::new(),
        config,
        store: store.clone(),
        notices,
        events: events.clone(),
        blocks: HashMap::new(),
        ids: Default::default(),
        asks: HashMap::new(),
        answered: HashMap::new(),
        pre: HashMap::new(),
        inbox: HashMap::new(),
        queued: followups::Queue::default(),
        next_ask: 1,
        next_block: None,
        last_block_error: None,
        next_spawn: None,
        next_host: None,
        next_owner_tab: false,
        next_cwd: None,
        tx: tx.clone(),
        access: access.clone(),
        machines: BTreeMap::new(),
        pane_less: BTreeMap::new(),
        resuming: HashMap::new(),
        next_machine: 1,
        save_due: None,
        last_saved: None,
        shutting_down: false,
        dirty: Dirty::All,
        full: false,
        flush_due: None,
        sent: HashMap::new(),
        summary: Default::default(),
        blocks_due: Default::default(),
        patched: Default::default(),
        activity: HashMap::new(),
        last_tick: Instant::now(),
        procs: Default::default(),
        follows: HashMap::new(),
        editors: HashMap::new(),
        cards,
        card_of: HashMap::new(),
    };
    if !d.restore(kept) {
        // Something to attach to on first start, marked so the owner's page
        // opens on Your work until it's used (Arugula #2074).
        match d.intent(None, Intent::NewSession { name: None, from_pane: None, project: None }) {
            Ok(()) => {
                let first = d.mux.sessions.last().map(|s| s.id);
                if let Some(s) = first {
                    let mark = Intent::SetOption {
                        scope: OptionScope::Session(s),
                        name: FIRST_START.into(),
                        value: Some("1".into()),
                    };
                    if let Err(e) = d.intent(None, mark) {
                        warn!(error = %e, "could not mark the first session");
                    }
                }
            }
            Err(e) => warn!(error = %e, "could not create the first session"),
        }
    }
    d.restore_followups();
    d.sweep_machines();
    let (provider, daemon_id) = (d.config.provider.clone(), d.config.daemon_id.clone());
    tokio::spawn(d.run(rx, notices_rx));
    MuxHandle { tx, events, access, store, provider, daemon_id, fs, shell_env, kinds, inventory }
}

/// Wait until each restored pane has begun: it replays its history
/// before it adopts what its shim kept, and until then it says it isn't
/// running. A client that connects right after an upgrade is answered
/// once every pane knows (Arugula #2349). The panes replay at once, each
/// on its own thread; one that hasn't begun by [`RESTORED_BEGIN`] is
/// left to finish on its own.
async fn restored_begun(panes: Vec<PaneHandle>) {
    if panes.is_empty() {
        return;
    }
    let started = Instant::now();
    let waited = tokio::task::spawn_blocking(move || {
        let deadline = std::time::Instant::now() + RESTORED_BEGIN;
        panes
            .iter()
            .filter(|h| !h.begun(deadline.saturating_duration_since(std::time::Instant::now())))
            .map(|h| h.id)
            .collect::<Vec<_>>()
    })
    .await;
    match waited {
        Ok(late) if late.is_empty() => info!(took = ?started.elapsed(), "restored panes have begun"),
        Ok(late) => warn!(?late, "restored panes still replaying; answering without them"),
        Err(e) => warn!(error = %e, "can't wait for the restored panes"),
    }
}

/// The session option that marks the session the daemon made on its first
/// start, until a line is entered in it (Arugula #2074): while it's the
/// only session, the owner's page shows Your work instead of its idle shell.
pub const FIRST_START: &str = "@first-start";

/// Whether `data` is nothing but focus reports (`ESC [ I` in, `ESC [ O`
/// out), and if so, whether the last one says focus came in. A terminal
/// sends these for a window, not for anyone typing (#909).
fn focus_report(data: &[u8]) -> Option<bool> {
    if data.is_empty() || !data.len().is_multiple_of(3) {
        return None;
    }
    let mut last = None;
    for r in data.chunks(3) {
        last = Some(match r {
            b"\x1b[I" => true,
            b"\x1b[O" => false,
            _ => return None,
        });
    }
    last
}

/// A reason with nothing but its headline.
fn plain_reason(kind: ReasonKind, headline: &str) -> Reason {
    Reason {
        kind,
        since_ms: now_ms(),
        headline: headline.to_owned(),
        command: None,
        exit: None,
        duration_ms: None,
        bundle: None,
        ask: None,
        gate: None,
        diff: None,
        actions: vec![Action::Dismiss],
    }
}

/// A duration as people say it: 42s, 3m 5s, 1h 2m.
pub fn human_took(ms: u64) -> String {
    let s = ms / 1000;
    match s {
        0..60 => format!("{s}s"),
        60..3600 => format!("{}m {}s", s / 60, s % 60),
        _ => format!("{}h {}m", s / 3600, (s % 3600) / 60),
    }
}

impl Daemon {
    /// Bring back the saved layout and every pane in it. False if there was
    /// nothing (usable) to restore.
    fn restore(&mut self, mut kept: HashMap<String, Kept>) -> bool {
        let saved = match self.store.load_layout() {
            Ok(Some(saved)) => saved,
            Ok(None) => return false,
            Err(e) => {
                let aside = self.store.root().join(format!("layout.json.unreadable-{}", now_ms()));
                warn!(error = %e, aside = %aside.display(), "can't read the saved layout; starting fresh");
                let _ = std::fs::rename(self.store.root().join("layout.json"), aside);
                return false;
            }
        };
        let Saved { mux, panes: meta, machines, next_machine, .. } = saved;
        self.mux = mux;
        self.next_machine = next_machine.max(1);
        // A machine is only kept with what owns it.
        let panes: Vec<PaneId> = self.mux.panes();
        let here = self.config.provider.as_ref().map(|p| p.name().to_owned());
        for (id, m) in machines {
            let owned = match m.owner {
                Owner::Pane(p) => panes.contains(&p),
                Owner::Tab(t) => self.mux.tab(t).is_ok(),
            };
            if !owned {
                continue;
            }
            // One from another provider (wisp's, from before the Sprites
            // adapter was removed) stays with its panes as it was: they
            // say the machine is gone, or that VM panes aren't set up, and
            // a new one is made on this daemon's provider when they're used.
            if !m.provider.is_empty() && here.as_deref() != Some(m.provider.as_str()) {
                warn!(
                    machine = id,
                    provider = %m.provider,
                    sprite = %m.sprite,
                    here = here.as_deref().unwrap_or("none"),
                    "a saved machine is from a provider this daemon doesn't have; its panes are kept, and can't reach it"
                );
            }
            self.machines.insert(id, Machine { state: MachineState::Starting, ..m });
        }
        // Nobody is connected yet; whoever views a tab next sizes it.
        let owners: Vec<ClientId> = self.mux.tabs.values().filter_map(|t| t.owner).collect();
        for o in owners {
            self.mux.release(o);
        }
        let ids = self.mux.panes();
        self.store.remove_strays(&ids);
        let rects = self.mux.pane_rects();
        for id in ids {
            let meta = meta.get(&id).cloned().unwrap_or_default();
            let (cols, rows) = rects.get(&id).map(|r| (r.cols, r.rows)).unwrap_or((80, 24));
            let cwd = meta.cwd.as_ref().map(PathBuf::from).unwrap_or_else(|| self.config.home.clone());
            // Still running on a terminal systemd kept for us: carry on with
            // it. Otherwise restore by policy.
            let record = crate::shim::read_record(&self.store.pane_dir(id).join("process"));
            let mut meta = meta;
            meta.host = meta.host.filter(|m| self.machines.contains_key(m));
            let start = match (kept.remove(&format!("pane-{id}")), meta.host) {
                (Some(master), None) if crate::shim::alive(&record) => Start::Adopt(master),
                // On a machine: reattach to the session if there is one.
                (_, Some(_)) => match ExecRecord::read(&self.store.pane_dir(id)) {
                    Some(r) => Start::Resume {
                        session: r.session,
                        received: r.received,
                        otherwise: Box::new(self.config.restore(id, &meta)),
                    },
                    None => self.config.restore(id, &meta),
                },
                _ => self.config.restore(id, &meta),
            };
            if let Start::Now(spawn) = &start
                && let Some(script) = crate::resume::script(&meta, &spawn.args)
            {
                self.resuming.insert(id, script);
            }
            if meta.kind == BlockType::Remote {
                // A place for a pane on another daemon (#17, removed): the
                // pane is still that daemon's own; this leaf goes, and the
                // rest of the layout stays as it was.
                info!(block = id, "dropped a remote block from the layout: remote blocks were removed");
                self.drop_restored(id, meta.private);
                continue;
            }
            if meta.kind != BlockType::Terminal {
                let config = meta.config.clone().unwrap_or_default();
                // What systemd kept for it (an agent server's pipes).
                let prefix = format!("agent-{id}-");
                let names: Vec<String> = kept.keys().filter(|k| k.starts_with(&prefix)).cloned().collect();
                let mine = names.into_iter().filter_map(|k| kept.remove_entry(&k)).collect();
                let private = meta.private;
                match self.make_block(id, meta.kind, config, meta.host, Some((meta.policy.clone(), mine))) {
                    Ok(()) => {
                        self.meta.insert(id, meta);
                    }
                    Err(e) => {
                        warn!(block = id, error = %e, "can't restore block; dropping it");
                        self.drop_restored(id, private);
                    }
                }
                continue;
            }
            let integrate = meta.integration.unwrap_or(true);
            // Still running what `run` started: keep holding it.
            let hold = meta.hold && matches!(start, Start::Adopt(_) | Start::Resume { .. });
            // Its process went with the old daemon: its policy says what now.
            let fresh = !matches!(start, Start::Adopt(_) | Start::Resume { .. });
            let private = meta.private;
            match self.open_pane(id, cols, rows, true, start, cwd, integrate, hold, meta.host) {
                Ok(()) => {
                    if fresh {
                        self.restored.insert(id);
                    }
                    self.meta.insert(id, meta);
                }
                Err(e) => {
                    warn!(pane = id, error = %e, "can't restore pane; dropping it");
                    self.drop_restored(id, private);
                }
            }
        }
        info!(sessions = self.mux.sessions.len(), panes = self.panes.len(), "restored");
        if self.mux.sessions.is_empty() {
            return false;
        }
        self.machines.retain(|_, m| match m.owner {
            Owner::Pane(p) => self.meta.get(&p).is_some_and(|p| p.host == Some(m.id)),
            Owner::Tab(_) => true,
        });
        self.last_saved = Some((self.mux.clone(), self.meta.clone().into_iter().collect(), self.machines.clone()));
        true
    }

    /// A pane the restore can't bring back leaves the layout: it closed,
    /// as its thread's readers go (`readers.rs`), and so did its session
    /// if it was the last there.
    fn drop_restored(&mut self, id: PaneId, private: bool) {
        if let Some(session) = self.session_of(id) {
            let readers = self.readers_at_close(session, private);
            self.closed.pane(id, session, private, now_ms(), readers);
        }
        let before: Vec<SessionId> = self.mux.sessions.iter().map(|s| s.id).collect();
        let _ = self.mux.apply(Intent::ClosePane { pane: id });
        self.sessions_gone(before);
    }

    /// Of the sessions there `before` a change, those that went: they're
    /// kept as closed with who read them, for their threads' readers, and
    /// then their shares go.
    /// Write `closed.json` if it changed.
    pub(super) fn save_closed(&mut self) {
        if !self.closed.dirty {
            return;
        }
        match self.store.save_closed(&self.closed) {
            Ok(()) => self.closed.dirty = false,
            Err(e) => warn!(error = %e, "can't save the closed panes' readers"),
        }
    }

    pub(super) fn sessions_gone(&mut self, before: Vec<SessionId>) {
        let mut shared = false;
        for gone in before.into_iter().filter(|s| self.mux.session(*s).is_err()) {
            let readers = self.readers_at_close(gone, false);
            self.closed.session(gone, now_ms(), readers);
            shared |= self.config.acl.forget_session(gone);
        }
        // Whoever it was shared with, a link's viewer say, and has nothing
        // else here is hung up on now, as on a revoke.
        if shared {
            self.acl_changed();
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn open_pane(
        &mut self,
        id: PaneId,
        cols: u16,
        rows: u16,
        restore: bool,
        mut start: Start,
        cwd: PathBuf,
        integrate: bool,
        hold: bool,
        machine: Option<MachineId>,
    ) -> std::io::Result<()> {
        let host = match machine {
            None => None,
            Some(m) => {
                let machine = self.machines.get(&m).ok_or_else(|| std::io::Error::other("no such machine"))?;
                match self.config.provider.clone() {
                    Some(provider) => Some(pane::Host {
                        provider,
                        borrowed: machine.borrowed,
                        sprite: machine.sprite.clone(),
                        image: machine.image.clone(),
                        rt: tokio::runtime::Handle::current(),
                    }),
                    // No provider here (or none in this build): the pane
                    // stays in the layout, exited, with its machine and the
                    // reason, for a daemon that has one.
                    None => {
                        let note = crate::labs::vms_unavailable("VM panes aren't set up here: no sandbox provider");
                        start = Start::Unavailable { note };
                        None
                    }
                }
            }
        };
        let shell = match machine {
            Some(m) => self.config.guest_shell(m, integrate, None),
            None => self.config.shell(id, cwd, integrate),
        };
        let log = PaneLog::open(self.store.pane_dir(id))?;
        let h = pane::spawn_pane(Setup {
            id,
            cols,
            rows,
            log,
            restore,
            start,
            shell,
            launch: self.config.launch.clone(),
            hold,
            notices: self.notices.clone(),
            host,
        })?;
        self.panes.insert(id, h);
        self.ids.lock().unwrap().insert(id);
        self.sizes.insert(id, (cols, rows));
        if !restore {
            self.config.usage.pane_opened(machine.is_some(), self.panes.len());
        }
        Ok(())
    }

    /// Make a non-terminal block for `id` and keep it. `restoring`: its
    /// restart policy, and what systemd kept for it.
    fn make_block(
        &mut self,
        id: PaneId,
        kind: BlockType,
        config: serde_json::Value,
        host: Option<MachineId>,
        restoring: Option<(Policy, HashMap<String, Kept>)>,
    ) -> Result<(), String> {
        let sprite = host.and_then(|m| self.machines.get(&m)).map(|m| m.sprite.clone());
        let dir = self.store.pane_dir(id);
        let base = crate::block::BlockEnv {
            notices: self.notices.clone(),
            provider: self.config.provider.clone(),
            launch: self.config.launch.clone(),
            // Claude Code's IDE is for terminals: not an agent block's, nor
            // VS Code's own terminals (M28).
            env: self.config.env(id).into_iter().filter(|(k, _)| k != "CLAUDE_CODE_SSE_PORT").collect(),
            home: self.config.home.clone(),
            fs: self.fs.clone(),
            shell_env: self.shell_env.clone(),
            cmds: Some(self.tx.clone()),
            ids: self.ids.clone(),
            state_dir: self.store.root().to_owned(),
        };
        let is_restore = restoring.is_some();
        let (policy, kept) = restoring.unwrap_or_default();
        let ctx = BlockCtx::new(id, dir, base, sprite, is_restore, policy, kept);
        let new = (!is_restore).then(|| config.clone());
        let b = self.config.kinds.create(kind, ctx, config)?;
        if let Some(config) = new {
            self.config.usage.block_opened(kind, &config);
        }
        self.blocks.insert(id, b);
        self.ids.lock().unwrap().insert(id);
        Ok(())
    }

    fn block_msg(&self, id: PaneId) -> Option<ServerMsg> {
        Some(ServerMsg::Block { block: id, state: self.blocks.get(&id)?.state() })
    }

    /// Every block `client` may see, whole.
    fn send_blocks_to(&self, client: ClientId) {
        let Some(sub) = self.clients.get(&client) else { return };
        for id in self.blocks.keys().filter(|id| self.sees(&sub.principal, **id)) {
            if let Some(msg) = self.block_msg(*id) {
                let _ = sub.ctrl.send(ToClient::Msg(msg));
            }
        }
    }

    /// A client's first message says whether it wants its blocks: a
    /// summaries-only one never reads them (a Doc's text, every PR block's
    /// timeline), and they used to be most of what a page downloaded.
    /// Anything else gets them first, so they still come before whatever
    /// answers the message.
    fn first_message(&mut self, client: ClientId, msg: &ClientMsg) {
        if self.blocks_due.remove(&client).is_some() && !matches!(msg, ClientMsg::Subscribe { summary: true }) {
            self.send_blocks_to(client);
        }
    }

    /// A client that says nothing still gets its blocks (a CLI that only
    /// listens).
    fn tick_blocks_due(&mut self) {
        let waited: Vec<ClientId> =
            self.blocks_due.iter().filter(|(_, at)| at.elapsed() >= BLOCKS_WAIT).map(|(c, _)| *c).collect();
        for client in waited {
            self.blocks_due.remove(&client);
            self.send_blocks_to(client);
        }
    }

    /// A block's new state to everyone who sees it: as a patch to those that
    /// take one and have the rest (#713), else whole. A page is sent an
    /// agent's only while it shows it (#739, [`Daemon::only_shown`]); with
    /// `pages`, only they are sent it.
    fn send_block(&mut self, pane: PaneId, pages: bool) {
        let to: Vec<(ClientId, bool)> = self
            .clients
            .values()
            .map(|c| {
                let only_shown = self.only_shown(c.client, pane);
                let shows = if only_shown { self.shown_by(c.client).contains(&pane) } else { !pages };
                (c.client, !self.summary.contains(&c.client) && self.sees(&c.principal, pane) && shows)
            })
            .collect();
        for (client, _) in to.iter().filter(|(_, send)| !send) {
            // It misses what changes meanwhile: it starts whole again.
            if let Some(h) = self.patched.get_mut(client) {
                h.remove(&pane);
            }
        }
        if !to.iter().any(|(_, send)| *send) {
            // Nobody to tell: not even worth making it.
            return;
        }
        let Some(b) = self.blocks.get(&pane) else { return };
        let (state, at) = match b.state_and_changed() {
            Some((state, at)) => (state, Some(at)),
            None => (b.state(), None),
        };
        let mut patch = None;
        for (client, send) in to {
            if !send {
                continue;
            }
            let based = self.patched.get_mut(&client).is_some_and(|h| !h.insert(pane));
            let state = match at {
                Some(at) if based => {
                    patch.get_or_insert_with(|| arugula_proto::block_patch::to_patch(&state, at)).clone()
                }
                _ => state.clone(),
            };
            if let Some(sub) = self.clients.get(&client) {
                let _ = sub.ctrl.send(ToClient::Msg(ServerMsg::Block { block: pane, state }));
            }
        }
    }

    async fn run(mut self, mut rx: mpsc::UnboundedReceiver<Cmd>, mut notices: mpsc::UnboundedReceiver<Notice>) {
        // The restored sessions' projects say who watches them.
        self.sync_session_teams();
        restored_begun(self.panes.values().cloned().collect()).await;
        let mut refresh = tokio::time::interval(REFRESH);
        let mut tick = tokio::time::interval(TICK);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            let due = self.save_due.unwrap_or_else(|| Instant::now() + Duration::from_secs(3600));
            let flush = self.flush_due.unwrap_or_else(|| Instant::now() + Duration::from_secs(3600));
            tokio::select! {
                cmd = rx.recv() => match cmd {
                    Some(Cmd::Shutdown(done)) => {
                        self.shutdown();
                        let _ = done.send(());
                    }
                    Some(cmd) => {
                        self.handle(cmd);
                        self.save_followups();
                    }
                    None => return,
                },
                Some(n) = notices.recv() => self.notice(n),
                _ = sleep_until(due), if self.save_due.is_some() => {
                    self.save_due = None;
                    self.save();
                }
                _ = refresh.tick() => self.save(),
                _ = sleep_until(flush), if self.flush_due.is_some() => self.flush(),
                _ = tick.tick() => {
                    self.tick_blocks_due();
                    self.tick_activity();
                    self.tick_drivers();
                    self.tick_inventory();
                    self.tick_cards();
                    self.flush();
                }
            }
            self.sync_drawn();
            self.sync_shown();
            // A new layout goes out at once, in order with what follows.
            if self.full
                || self.clients.values().any(|c| self.sent.get(&c.client).is_none_or(|s| s.rev != self.mux.rev))
            {
                self.flush();
            }
        }
    }

    fn emit(&self, pane: Option<PaneId>, kind: EventKind) {
        let event = Event { at_ms: now_ms(), pane, kind, id: String::new() };
        // Lifecycle events are kept, so a read without follow has them
        // with the id the follow stream gave them (#1035).
        if crate::store::SystemEvent::kept(&event.kind) {
            let (sessions, private) = self.where_from(&event);
            let stored = crate::store::SystemEvent { event: event.clone(), sessions, private };
            if let Err(e) = self.store.record_system(&stored) {
                warn!(error = %e, "can't keep a lifecycle event");
            }
        }
        let _ = self.events.send(event);
    }

    /// The sessions an event happened in and whether its pane is private:
    /// its pane's, or for a machine's own event, those of the panes on it.
    fn where_from(&self, e: &Event) -> (Vec<SessionId>, bool) {
        let at = |p: PaneId| {
            let was = self.was.get(&p);
            let session = self.session_of(p).or(was.and_then(|w| w.0));
            let private = self.meta.get(&p).map(|m| m.private).or(was.map(|w| w.1)).unwrap_or(false);
            (session, private)
        };
        match (e.pane, &e.kind) {
            (Some(p), _) => {
                let (s, private) = at(p);
                (s.into_iter().collect(), private)
            }
            (None, EventKind::Machine { machine, .. }) => {
                let on = self.meta.iter().filter(|(_, m)| m.host == Some(*machine)).map(|(p, _)| *p);
                let was_on = self.was.iter().filter(|(_, w)| w.2 == Some(*machine)).map(|(p, _)| *p);
                let mut sessions: Vec<SessionId> =
                    on.chain(was_on).map(at).filter(|(_, private)| !private).filter_map(|(s, _)| s).collect();
                sessions.sort_unstable();
                sessions.dedup();
                (sessions, false)
            }
            (None, _) => (vec![], false),
        }
    }

    fn focused(&self, pane: PaneId) -> bool {
        self.focus.values().any(|p| *p == pane)
    }

    fn notice(&mut self, n: Notice) {
        if self.shutting_down {
            return;
        }
        let pane = n.pane;
        let running_command = || self.panes.get(&pane).is_some_and(|h| h.status().current.is_some());
        match n.what {
            What::Exited { code, close } => {
                // What its programs were doing is over; what ended stays.
                if let Some(b) = self.status.get_mut(&pane) {
                    b.settle();
                }
                let machine_gone = self.machine_of(pane).is_some_and(|m| m.state == MachineState::Gone);
                self.emit(Some(pane), EventKind::Exit { code, machine_gone });
                if close {
                    info!(pane, ?code, "pane exited; closing it");
                    let _ = self.intent(None, Intent::ClosePane { pane });
                    return;
                }
                if !self.focused(pane) {
                    let failed = machine_gone || code.is_some_and(|c| c != 0);
                    let headline = if machine_gone {
                        "its machine went away".to_owned()
                    } else {
                        format!("exited with code {}", code.unwrap_or(-1))
                    };
                    let reason = if failed {
                        Reason {
                            exit: code,
                            bundle: Some(format!("exited:{}", self.machine_key(pane))),
                            command: self.meta.get(&pane).and_then(|m| m.command.clone()),
                            ..plain_reason(ReasonKind::Exited, &headline)
                        }
                    } else {
                        Reason { exit: code, ..plain_reason(ReasonKind::Done, &headline) }
                    };
                    self.set_attention_with(pane, Attention::Done, &headline, Some(reason));
                }
                self.status_apply(pane);
                self.changed();
            }
            What::Machine(up) => {
                let state = if up { MachineState::Running } else { MachineState::Gone };
                let id = self.meta.get(&pane).and_then(|m| m.host);
                if let Some(m) = id.and_then(|id| self.machines.get_mut(&id))
                    && m.state != state
                {
                    m.state = state;
                    let machine = m.id;
                    info!(pane, machine, ?state, "machine");
                    self.emit(Some(pane), EventKind::Machine { machine, state });
                    self.broadcast();
                }
            }
            // Clients told it wasn't running yet hear that it is.
            What::Adopted => self.mark(pane),
            What::BlockChanged => {
                // Its summary (an editor's file) goes at the next tick.
                self.mark(pane);
                // A terminal's editor (#1730) changes only the summary.
                if self.panes.contains_key(&pane) {
                    return;
                }
                // An editor that joined has no renderer: its summary is all.
                if self.blocks.get(&pane).is_some_and(|b| b.detached()) {
                    return;
                }
                self.send_block(pane, false);
                // Its config may have changed with it.
                self.save_due.get_or_insert_with(|| Instant::now() + SAVE_DEBOUNCE);
            }
            // A question raised on a block (M35) still wants an answer,
            // whatever the block says about itself meanwhile (a page that
            // finished loading).
            What::Attention(state, _) if state != Attention::NeedsInput && self.asks.contains_key(&pane) => {}
            What::Attention(state, why) => self.set_attention(pane, state, &why),
            What::Reason(state, reason) => {
                // The same reason again, saying more (the debugger's line,
                // once it's known): the card says that now.
                let same = self.attention.get(&pane) == Some(&state)
                    && self.reasons.get(&pane).is_some_and(|r| r.kind == reason.kind);
                if same {
                    self.reasons.insert(pane, reason);
                    self.emit(Some(pane), EventKind::Attention { state, reason: self.live_reason(pane) });
                    self.touch(pane);
                } else {
                    let why = reason.headline.clone();
                    self.set_attention_with(pane, state, &why, Some(reason));
                }
            }
            #[cfg(feature = "labs")]
            What::Update(reason) => {
                if attention::updates(self.attention.get(&pane).copied(), self.reasons.get(&pane), &reason) {
                    let state = Attention::NeedsInput;
                    self.reasons.insert(pane, reason);
                    self.emit(Some(pane), EventKind::Attention { state, reason: self.live_reason(pane) });
                    self.touch(pane);
                }
            }
            What::Clear(kind) => {
                // A question held on the block still wants you.
                if self.asks.contains_key(&pane) && self.reasons.get(&pane).is_some_and(|r| r.kind == kind) {
                    self.reasons.remove(&pane);
                    self.touch(pane);
                } else if self.reasons.get(&pane).is_some_and(|r| r.kind == kind) {
                    self.set_attention(pane, Attention::Idle, "cleared");
                }
            }
            What::Follow(msg) => {
                let msg = ServerMsg::Follow { pane, msg };
                for c in self.follows.get(&pane).into_iter().flatten() {
                    if let Some(sub) = self.clients.get(c) {
                        let _ = sub.ctrl.send(ToClient::Msg(msg.clone()));
                    }
                }
            }
            What::Event(kind) => self.emit(Some(pane), kind),
            What::Started => {
                // What `run` started is gone; the new program isn't held.
                if let Some(m) = self.meta.get_mut(&pane) {
                    m.hold = false;
                }
                self.set_attention(pane, Attention::Idle, "started");
                self.watch_agent(pane);
                self.changed();
            }
            What::Busy(true) => {
                // An idle agent redrawing itself (a resize, its status line)
                // isn't working; its screen says when it is.
                // A program that reports its status (#720) says when it works.
                if running_command()
                    && !self.has_status(pane)
                    && self.screen.get(&pane) != Some(&AgentState::Idle)
                    && matches!(
                        self.attention.get(&pane).copied().unwrap_or_default(),
                        Attention::Idle | Attention::Done
                    )
                {
                    self.set_attention(pane, Attention::Working, "output");
                }
                self.watch_agent(pane);
            }
            What::Busy(false) => {
                // An agent gone quiet may be thinking, or done, or asking:
                // only its screen (or a hook, or a notification) says it
                // wants you. Quiet alone is idle, unless the screen says
                // it's still working (a long think).
                if running_command()
                    && !self.has_status(pane)
                    && self.looks_like_agent(pane)
                    && self.attention.get(&pane) == Some(&Attention::Working)
                    && self.screen.get(&pane) != Some(&AgentState::Working)
                {
                    self.set_attention(pane, Attention::Idle, "quiet");
                }
            }
            What::Screen(state, headline) => self.agent_screen(pane, state, headline),
            What::Signal(signal) => match signal {
                Signal::Prompt => {
                    self.emit(Some(pane), EventKind::Prompt);
                    self.watch_agent(pane);
                    let reported = self.status_settle(pane);
                    if self.attention.get(&pane) == Some(&Attention::Working) {
                        self.set_attention(pane, Attention::Idle, "prompt");
                    }
                    if reported {
                        self.status_apply(pane);
                    }
                }
                Signal::CommandLine { .. } => {}
                Signal::CommandStart => {
                    let text = self.panes.get(&pane).and_then(|h| h.status().current.and_then(|c| c.text));
                    self.emit(Some(pane), EventKind::CommandStart { text });
                    self.watch_agent(pane);
                    // A question open beside it still wants you (#912): the
                    // shell's preexec comes off the terminal on the pane's
                    // own channel, and can land after the question its
                    // command asked (`arugula ask` from a hook).
                    if !self.asks.contains_key(&pane) {
                        self.set_attention(pane, Attention::Working, "command started");
                    }
                    self.touch(pane);
                }
                Signal::CommandEnd { exit } => {
                    let last = self.panes.get(&pane).and_then(|h| h.status().last);
                    let took_ms = last.as_ref().map(|l| l.ended_ms.unwrap_or(l.started_ms) - l.started_ms).unwrap_or(0);
                    let text = last.and_then(|l| l.text);
                    self.emit(Some(pane), EventKind::CommandEnd { text: text.clone(), exit });
                    // A `git commit` or a checkout shows in its info now.
                    crate::classify::forget_heads();
                    // Its program said how it ended (#720): that's the card.
                    if self.status.get(&pane).is_some_and(|b| b.ended()) {
                        self.status_apply(pane);
                        self.touch(pane);
                        return;
                    }
                    // Something that asked for you still wants you after its
                    // command ends; only input (or a client) clears that.
                    if self.attention.get(&pane) == Some(&Attention::NeedsInput) {
                        self.touch(pane);
                        return;
                    }
                    let failed = exit.is_some_and(|e| e != 0 && e != 130) && took_ms >= FAILED_AFTER_MS;
                    if (failed || took_ms >= DONE_AFTER_MS) && !self.focused(pane) {
                        let name = text.clone().unwrap_or_else(|| "command".into());
                        let (kind, headline, bundle) = if failed {
                            let h =
                                format!("{name} failed (exit {}) after {}", exit.unwrap_or(-1), human_took(took_ms));
                            (ReasonKind::Failed, h, Some(format!("failed:{}", self.machine_key(pane))))
                        } else {
                            let h = match exit {
                                Some(0) | None => format!("{name} finished after {}", human_took(took_ms)),
                                Some(e) => format!("{name} exited {e} after {}", human_took(took_ms)),
                            };
                            (ReasonKind::Done, h, None)
                        };
                        // A failed command can be typed again (M11), if it
                        // was typed (shell integration saw its line).
                        let mut actions = vec![Action::Dismiss];
                        if failed && text.as_deref().is_some_and(|t| crate::fs::rerun_line(t).is_some()) {
                            actions.insert(0, Action::Rerun);
                        }
                        let reason = Reason {
                            command: text.clone(),
                            exit,
                            duration_ms: Some(took_ms),
                            bundle,
                            actions,
                            ..plain_reason(kind, &headline)
                        };
                        self.set_attention_with(pane, Attention::Done, &headline, Some(reason));
                    } else {
                        self.set_attention(pane, Attention::Idle, "command ended");
                    }
                    self.touch(pane);
                }
                Signal::Cwd { path } => {
                    self.emit(Some(pane), EventKind::Cwd { path });
                    self.mark(pane);
                }
                Signal::Notify { title, body } => {
                    self.emit(Some(pane), EventKind::Notify { title: title.clone(), body: body.clone() });
                    let why = if body.is_empty() { title } else { body };
                    self.set_attention(pane, Attention::NeedsInput, &why);
                }
                Signal::Bell => {
                    self.emit(Some(pane), EventKind::Bell);
                    if !self.focused(pane) {
                        self.set_attention(pane, Attention::NeedsInput, "bell");
                    }
                }
                Signal::Status(s) => self.status_report(pane, &s),
                Signal::Reset => self.status_reset(pane),
                Signal::Link { url } => {
                    if self.links.get(&pane) != Some(&url) {
                        self.links.insert(pane, url);
                        self.touch(pane);
                    }
                }
            },
        }
    }

    fn handle(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Connect { sub } => {
                // Its handshake was a moment ago: if access went since, that
                // change's `AclChanged` found no client here to close.
                if !self.config.acl.knows(&sub.principal) {
                    info!(client = sub.client, who = sub.principal.id(), "no access by the time it connected");
                    clients::hang_up(&sub);
                    return;
                }
                let state = self.state_for(&sub.principal);
                let client = sub.client;
                self.clients.insert(client, sub.clone());
                self.send_state(client, state, false, true);
                // Not its blocks yet: it may be about to say it takes
                // summaries only (`first_message`).
                self.blocks_due.insert(client, tokio::time::Instant::now());
                // Everyone else sees them arrive.
                self.soon();
            }
            Cmd::Disconnect { client } => {
                let gone = self.clients.remove(&client).map(|c| c.principal);
                self.unfollow(client, None);
                self.sent.remove(&client);
                self.summary.remove(&client);
                self.blocks_due.remove(&client);
                self.patched.remove(&client);
                self.focus.remove(&client);
                self.front.remove(&client);
                self.refused.remove(&client);
                self.viewing.remove(&client);
                self.zoomed.remove(&client);
                self.view_size.remove(&client);
                // Their last client left: they no longer drive anything.
                if let Some(who) = gone
                    && !self.clients.values().any(|c| c.principal.id() == who.id() && !self.summary.contains(&c.client))
                {
                    self.drivers.retain(|_, d| d.who != who.id());
                }
                if !self.clients.is_empty() {
                    self.broadcast();
                }
                for p in self.panes.values() {
                    p.detach(client);
                }
                if self.mux.release(client) {
                    self.changed();
                }
            }
            Cmd::Input { client, pane, data } => {
                let Some(c) = client else { return self.input(pane, data, None) };
                if let Some(why) = self.cant(c, &[pane], Role::Editor) {
                    return self.tell_once(c, why);
                }
                let Some(who) = self.clients.get(&c).map(|x| x.principal.clone()) else { return };
                if let Err(why) = self.may_drive_here(&who, pane) {
                    return self.tell_once(c, why);
                }
                // One driver per pane, unless it's in pair mode: the first to
                // type drives; anyone else is told how to take over.
                if !self.pair.contains(&pane) {
                    match self.drivers.get(&pane) {
                        Some(d) if d.who != who.id() => {
                            let why = format!("{} is driving this pane: take control (pane menu) or ask them", d.name);
                            return self.tell_once(c, why);
                        }
                        Some(_) => self.typed(pane),
                        None if self.panes.contains_key(&pane) => {
                            self.drive(pane, self.driver_for(c));
                            self.typed(pane);
                            self.broadcast();
                        }
                        None => {}
                    }
                }
                let name = self.driver_for(c).name;
                self.input(pane, data, Some(name))
            }
            Cmd::AclChanged => self.acl_changed(),
            Cmd::Msg { client, msg } => self.message(client, msg),
            Cmd::Api(api) => self.api(api),
            Cmd::MachineReset(id) => self.machine_reset(id),
            Cmd::Shutdown(_) => unreachable!("handled in run"),
        }
    }

    /// Someone typed in a pane: whatever it wanted, it has their attention.
    /// `pane`'s session is used: it loses the first start's mark
    /// ([`FIRST_START`]), for good. Saved, but no change of its own on the
    /// wire: a new rev here would turn the typing's delta into a whole
    /// `State`, which released clients' fixtures don't expect. Clients see
    /// it with the next `State`; a web client typing there already picked
    /// the session, which unmarked it.
    fn first_session_used(&mut self, pane: PaneId) {
        let Some(s) = self.session_of(pane) else { return };
        let Some(o) = self.mux.options.sessions.get_mut(&s) else { return };
        if o.remove(FIRST_START).is_none() {
            return;
        }
        if o.is_empty() {
            self.mux.options.sessions.remove(&s);
        }
        self.save_due.get_or_insert_with(|| Instant::now() + SAVE_DEBOUNCE);
    }

    fn input(&mut self, pane: PaneId, data: Vec<u8>, by: Option<String>) {
        // A line entered (not a terminal's own reply, which has no Enter)
        // is the first session used (Arugula #2074).
        if data.contains(&b'\r') {
            self.first_session_used(pane);
        }
        let Some(p) = self.panes.get(&pane) else { return };
        // A window gaining or losing focus (focus reporting) isn't a turn.
        let focus = focus_report(&data);
        let turn = focus.is_none();
        match by {
            Some(by) => p.input_by(data, by),
            None => p.input(data),
        }
        if turn {
            self.turn_typed.insert(pane);
            // Typed at a prompt read off its screen: the next prompt there
            // wants you again, even straight after this one (#2407).
            if self.screen.get(&pane) == Some(&AgentState::Blocked) {
                p.answered();
            }
        }
        // A question open beside it still wants an answer (typing in Claude
        // Code's prompt box doesn't answer it), and so does a prompt on the
        // agent's screen that was only looked at.
        if self.asks.contains_key(&pane) || (!turn && self.screen.get(&pane) == Some(&AgentState::Blocked)) {
            return;
        }
        // A window losing focus isn't anyone looking: every web client that
        // attaches unfocused sends one, as xterm.js reports its focus when it
        // draws the pane's `CSI ? 1004 h` (#909).
        if focus == Some(false) {
            return;
        }
        if matches!(self.attention.get(&pane), Some(Attention::NeedsInput | Attention::Done)) {
            if self.attention.get(&pane) == Some(&Attention::Done)
                && let Some(b) = self.status.get_mut(&pane)
            {
                b.seen();
            }
            // Looking at it (focus in) starts nothing; typing to what's
            // running does.
            let next = if turn && p.status().current.is_some() { Attention::Working } else { Attention::Idle };
            self.set_attention(pane, next, "input");
        }
    }
}
