//! An agent session's status card (M257, thread = session, Arugula #129):
//! what control's page draws for a session, live, in the thread it was
//! asked in and on its own page (`/p/:project/sessions/:ses`), and what
//! people do from it.
//!
//! - **The card's message.** When a session is made the platform posts one
//!   message for it in its thread, with no author and `via`
//!   `session:<ses>` ([`card_via`]): the one card a chat timeline shows
//!   (aru-115). The message stays one row; the card is drawn from the
//!   session as it is now ([`SESSION`]), and read again whenever the
//!   session changes ([`crate::chat::ChatLive::Session`]).
//! - **Who:** any member of the session's project reads it; its owners and
//!   editors stop it, cancel its turn and answer what it asks
//!   ([`SessionView::may`]).
//!
//! | Route | Who |
//! |---|---|
//! | `GET` [`SESSION`]: [`SessionView`] | its project's members |
//! | `POST` [`SESSION_STOP`]: [`SessionView`] | owners and editors |
//! | `POST` [`SESSION_ACTIONS`] [`SessionAct`]: [`SessionView`] | owners and editors |
//! | `GET` [`SESSION_PR`]: [`SessionPr`] | its asker |
//! | `PUT` [`SESSION_PR`] [`SessionPrEdit`]: [`SessionPr`] | its asker |
//! | `POST` [`SESSION_PR_SEND`] [`SessionPrSend`]: [`SessionPrSent`] | its asker, as a person |
//! | `POST` [`SESSION_TRY`] [`SessionTryAsk`]: [`SessionView`] | owners and editors who may start one |
//! | `POST` [`SESSION_PICK`] [`SessionPick`]: [`SessionView`] | owners and editors |
//! | `GET` [`PROJECT_SESSION_STATS`]: [`SessionStats`] | the project's members |
//! | `GET` [`PROJECT_SESSION_SETTINGS`]: [`SessionSettings`] | the project's members |
//! | `PUT` [`PROJECT_SESSION_SETTINGS`] [`SessionSettings`]: [`SessionSettings`] | owners and editors |
//! | `POST` [`ISSUE_AGENT`]: [`IssueAgent`] | the project's owners and editors, as `@arugula` |
//! | `POST` [`SESSION_MOVE`] [`SessionMove`]: [`SessionView`] | its asker, owners and editors |
//! | `GET` [`ASK`]: [`ChatAsk`] | whoever reads its room |
//! | `POST` [`ASK`] [`ChatAskAnswer`]: [`ChatAsk`] | its asker |
//! | `GET` [`PROJECT_ASKS`]: [`ChatAsks`] | the project's members, their own |
//! | `POST` [`AGENT_SESSIONS`] [`AgentSessionStart`]: [`AgentSessionStarted`] | a machine's agents, with `sessions.start` |
//! | `POST` [`AGENT_SESSION_REPLY`] [`AgentSessionReply`]: [`AgentSessionReplied`] | a machine's agents, with `sessions.reply` |
//! | `POST` [`AGENT_SESSION_STOP`] [`AgentSessionStop`]: [`SessionView`] | a machine's agents, with `sessions.start` or `sessions.reply`, for a session their owner asked |
//! | `GET` [`PROJECT_SESSIONS`] [`SessionWaveQuery`]: [`SessionWave`] | the project's members |
//! | `GET` [`AGENT_PROJECT_SESSIONS`] [`SessionWaveQuery`]: [`SessionWave`] | a machine's agents, with a session or thread read |
//! | `GET` [`AGENT_SESSION`]: [`AgentSessionRead`] | a machine's agents, with a session or thread read |
//! | `POST` [`AGENT_SESSIONS_WAIT`] [`AgentSessionWait`]: [`AgentSessionsWaited`] | a machine's agents, with a session or thread read |
//!
//! **A person's agent** (Fleet 3, aru-121). The agents on a machine whose
//! owner gave it `sessions.start` over a project start sessions there as
//! the owner (MCP's `session_start`: the agent's `@arugula`, posted as
//! "<owner>'s agent on <machine>"), and with `sessions.reply` answer a
//! session's question or prompt it (`session_reply`: its reply in the
//! session's thread). The asker, and the bill, are the owner's; the card
//! says who started it ([`SessionCard::started_by`]).
//!
//! **A wave** (Fleet 5). A project's sessions in one list, newest first
//! ([`SessionWave`]): each one's state, box, branch, last push, and what
//! waits on the reader. Narrowed by its issue's label, by a tracker (an
//! issue: the issues its body names, `#N`, and those whose body names it),
//! or by who asked. A machine's agents read the same list, a session with
//! its last answer whole ([`AgentSessionRead`]: the thread gets only its
//! end), and wait for any of a wave's turns to finish
//! ([`AGENT_SESSIONS_WAIT`]), with `sessions.start`, `sessions.reply` or
//! `threads.read` over the project: any of them.
//!
//! **Which box** (Arugula #214). The project's "agents run on" setting, or
//! its only workspace; with several and none chosen, the session picks
//! one of those with the repo: awake with a free slot first, then the
//! least busy, then by name. Its card says which ([`SessionCard::moves`]),
//! and **Move to…** sends a queued or done session to another of them:
//! its next turn starts there from the thread.
//!
//! **What its agent said** (Arugula #215). A turn's answer and a review
//! are the session's own messages in its thread: no author, `via`
//! `said:<ses>` ([`said_via`]), drawn with the session's look (its short
//! id, its harness, a link to its page), apart from people's. They're
//! nobody's words: never a prompt, never a mention, never the asker's.
//! A turn someone typed in the session's block itself gets the platform's
//! line in the thread, saying who asked what there.
//!
//! **Which model** (Arugula #215). The ask's own word ("use sonnet"), else
//! the project's "agents use model" setting ([`SessionSettings`]), else the
//! strongest: Opus for Claude Code. The card says which its box runs it on
//! ([`SessionCard::model`]).
//!
//! **Asks** (Arugula #214). What still needs the asker is a message in the
//! thread, also sent to the channel, that mentions them, so it's an unread
//! mention and a push, until it's answered: `via` `ask:repo` for which
//! repo ([`ASK`]'s form), `ask:<ses>` for what the session's agent asks
//! (its card's form), `ask:prp_…` for what an agent session proposes
//! ([`Proposal`], Arugula #1278). Its buttons answer it where it is.
//!
//! **Try 3** (M264). From a session's card, two siblings of it start: new
//! sessions under it (`parent_session`), on the same thread, box and repo,
//! each re-running its first prompt in a slot of its own, on the harness
//! asked for (`claude`, `codex`). The card's compare view lists the three,
//! the session first ([`SessionCard::tries`]): each one's diffstat, how its
//! turn finished, and its page. **Pick** keeps one: the others stop, "not
//! picked". A picked sibling is the thread's session from then on, with
//! its own card in the thread.
//!
//! **Done when its PR merges** (M265). A PR from the session's branch
//! merging (whoever opened it) ends the session, `stopped` saying
//! `merged`, once a turn under way is done; its card says "merged ✓"
//! ([`SessionCard::merged_at`]), and its thread leaves the Threads view.
//!
//! **Agent on this** ([`ISSUE_AGENT`]) writes `@arugula` in a native
//! issue's thread as the person who pressed it: everything after is what
//! that mention does (which box, which repo, the session and its card).
//!
//! **Its pull request** (M259). Once a turn pushed the session's branch,
//! its asker drafts the PR from the card: the title and body come
//! prefilled from the repo's PR template and what the turns left (commits,
//! diffstat), and they edit both before sending. Only the asker sends it,
//! as themselves ("agents draft, people send", aru-041): with a one-use
//! user token through GitHub's authorization (`via: "browser"`, as a
//! forge draft's send), else through one of their own machines. A machine
//! never sends. Once sent, the session's card links the PR, and the PR's
//! thread gets a line that links back to the session.

use serde::{Deserialize, Serialize};

/// `GET`: a session's card and history.
pub const SESSION: &str = "/api/sessions/{ses}";
/// `POST`: stop it (control's `stopped`; its box stops the agent).
pub const SESSION_STOP: &str = "/api/sessions/{ses}/stop";
/// `POST` [`SessionAct`]: ask its box to answer, approve, deny or cancel
/// (`arugula_control_wire::work::SessionAction`).
pub const SESSION_ACTIONS: &str = "/api/sessions/{ses}/actions";
/// `GET`: its PR as its asker drafts it; `PUT` [`SessionPrEdit`]: keep it.
pub const SESSION_PR: &str = "/api/sessions/{ses}/pr";
/// `POST` [`SessionPrSend`]: send it, as its asker.
pub const SESSION_PR_SEND: &str = "/api/sessions/{ses}/pr/send";
/// `POST` [`SessionTryAsk`]: Try 3, two siblings beside it (M264).
pub const SESSION_TRY: &str = "/api/sessions/{ses}/try";
/// `POST` [`SessionPick`]: keep one of a Try 3's sessions; the others stop.
pub const SESSION_PICK: &str = "/api/sessions/{ses}/pick";

/// `GET`: a project's agent sessions in numbers ([`SessionStats`], M265).
pub const PROJECT_SESSION_STATS: &str = "/api/projects/{project}/sessions/stats";
/// `GET` [`SessionSettings`]: what a project's sessions use (Arugula
/// #215); `PUT` [`SessionSettings`]: change it, for its owners and editors.
pub const PROJECT_SESSION_SETTINGS: &str = "/api/projects/{project}/sessions/settings";
/// `POST`: "Agent on this" on a native issue ([`IssueAgent`], M265).
pub const ISSUE_AGENT: &str = "/api/issues/{issue}/agent";

/// `POST` [`SessionMove`]: Move to… another of its project's workspaces,
/// while it's queued or done (Arugula #214).
pub const SESSION_MOVE: &str = "/api/sessions/{ses}/move";
/// `GET`: an ask's form ([`ChatAsk`], Arugula #214), by its message;
/// `POST` [`ChatAskAnswer`]: answer it.
pub const ASK: &str = "/api/chat/rooms/{room}/asks/{seq}";
/// `GET`: what waits on the reader in a project ([`ChatAsks`]): agents'
/// proposals to them (Arugula #1278), for Needs you.
pub const PROJECT_ASKS: &str = "/api/projects/{project}/asks";

/// `POST` [`AgentSessionStart`]: a machine's agent starts a session as its
/// owner (`sessions.start`, aru-121), signed by the machine.
pub const AGENT_SESSIONS: &str = "/api/daemon/sessions";
/// `POST` [`AgentSessionReply`]: a machine's agent replies in a session's
/// thread (`sessions.reply`, aru-121): an answer to its question, or a
/// prompt.
pub const AGENT_SESSION_REPLY: &str = "/api/daemon/sessions/{ses}/reply";
/// `POST` [`AgentSessionStop`]: a machine's agent stops a session its
/// owner asked for (`sessions.start` or `sessions.reply`), as the card's
/// Stop does. Answers the session's [`SessionView`].
pub const AGENT_SESSION_STOP: &str = "/api/daemon/sessions/{ses}/stop";

/// `GET` [`SessionWaveQuery`]: a project's sessions, a wave view's rows
/// ([`SessionWave`], Fleet 5).
pub const PROJECT_SESSIONS: &str = "/api/projects/{project}/sessions";
/// [`PROJECT_SESSIONS`] for a machine's agents.
pub const AGENT_PROJECT_SESSIONS: &str = "/api/daemon/projects/{project}/sessions";
/// `GET`: a session for a machine's agents, with its last answer whole
/// ([`AgentSessionRead`]).
pub const AGENT_SESSION: &str = "/api/daemon/sessions/{ses}";
/// `POST` [`AgentSessionWait`]: answers once any of the sessions' turns
/// has finished ([`SessionRow::settled`]), or after the wait.
pub const AGENT_SESSIONS_WAIT: &str = "/api/daemon/sessions/wait";

/// The longest [`AGENT_SESSIONS_WAIT`] holds, in seconds: well inside a
/// daemon's request timeout, as a run's wait.
pub const SESSION_WAIT_MAX: u64 = 15;
/// The most sessions one wait or one wave holds.
pub const WAVE_MAX: u32 = 100;

/// [`AGENT_PROJECT_SESSIONS`] for `project`.
pub fn agent_project_sessions(project: &str) -> String {
    AGENT_PROJECT_SESSIONS.replace("{project}", project)
}

/// [`AGENT_SESSION`] for session `ses`.
pub fn agent_session(ses: &str) -> String {
    AGENT_SESSION.replace("{ses}", ses)
}

/// [`AGENT_SESSION_REPLY`] for session `ses`.
pub fn agent_session_reply(ses: &str) -> String {
    AGENT_SESSION_REPLY.replace("{ses}", ses)
}

/// [`AGENT_SESSION_STOP`] for session `ses`.
pub fn agent_session_stop(ses: &str) -> String {
    AGENT_SESSION_STOP.replace("{ses}", ses)
}

/// The longest [`AgentSessionStop::reason`], in characters.
pub const STOP_REASON_MAX: usize = 280;

/// What an ask's message has for `via`, before what it asks of: `repo`,
/// or the session's id.
pub const ASK_VIA: &str = "ask:";

/// The `via` of an ask about `of`: `repo`, or a session's id.
pub fn ask_via(of: &str) -> String {
    format!("{ASK_VIA}{of}")
}

/// What an ask's `via` asks of (`repo`, a session's id, or a proposal's),
/// if it's one.
pub fn ask_of(via: &str) -> Option<&str> {
    via.strip_prefix(ASK_VIA).filter(|s| *s == "repo" || s.starts_with("ses_") || s.starts_with(PROPOSAL_PREFIX))
}

/// How many days [`SessionStats`] looks back.
pub const STATS_DAYS: u32 = 30;

/// What a card's message has for `via`, before the session's id.
pub const CARD_VIA: &str = "session:";

/// The `via` of session `ses`'s card message.
pub fn card_via(ses: &str) -> String {
    format!("{CARD_VIA}{ses}")
}

/// The session a message's `via` is the card of, if it's one.
pub fn card_of(via: &str) -> Option<&str> {
    via.strip_prefix(CARD_VIA).filter(|s| s.starts_with("ses_"))
}

/// What a session's own message (its agent's answer, a review) has for
/// `via`, before the session's id (Arugula #215).
pub const SAID_VIA: &str = "said:";

/// The `via` of a message session `ses`'s agent said.
pub fn said_via(ses: &str) -> String {
    format!("{SAID_VIA}{ses}")
}

/// The session whose agent said a message, by its `via`, if it's one.
pub fn said_of(via: &str) -> Option<&str> {
    via.strip_prefix(SAID_VIA).filter(|s| s.starts_with("ses_"))
}

/// An agent's ask that its lead answers first (Arugula #1393, #1469): the
/// agent that started the session, live, has until `until` (ms) before the
/// ask reaches its person. Never a question's words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct WithLead {
    /// The lead, as its machine names it: "<session> on <machine>".
    pub name: String,
    pub until: u64,
}

/// A session as its card shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SessionCard {
    pub session: String,
    pub project: String,
    /// Its thread: the room and the message it hangs off.
    pub room: String,
    pub parent: u64,
    /// `queued`, `working`, `needs_input`, `done`, `failed`,
    /// `unresponsive` or `stopped`.
    pub state: String,
    /// An `unresponsive` one's state before its box went quiet.
    pub was: Option<String>,
    /// Who asked, and their name now ("" once they're gone).
    pub asker: String,
    pub asker_name: String,
    /// Who started it, when it was its asker's agent and not the asker by
    /// hand (aru-121, a `sessions.start` grant): "<asker>'s agent on
    /// <machine>", by their names now. The asker is still the asker.
    #[serde(default)]
    pub started_by: Option<String>,
    /// The hosted workspace it runs on, and its name ("" once it's gone).
    pub workspace: String,
    pub workspace_name: String,
    pub repo: Option<String>,
    pub branch: String,
    pub created_at: u64,
    pub updated_at: u64,
    /// When the platform last heard from its box.
    pub heard_at: Option<u64>,
    /// When it last stopped running (done, failed, stopped): the clock
    /// stops there. `None` while a turn is under way or queued.
    pub ended_at: Option<u64>,
    /// Done and parked (Arugula #215): idle long enough that its box
    /// closed its agent, keeping its checkout and conversation. A reply
    /// opens it again.
    #[serde(default)]
    pub parked: bool,
    pub last_tool: Option<String>,
    pub last_error: Option<String>,
    /// Why it failed or stopped, or why it's queued again (its box was
    /// rebuilt).
    pub reason: Option<String>,
    /// What its latest turn left.
    pub turn: Option<SessionTurn>,
    /// What it asks, while it waits on a person.
    pub open: Option<SessionOpen>,
    /// While `open` waits on its lead, not its person (Arugula #1469).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub with_lead: Option<WithLead>,
    /// The answer to it that its box hasn't taken yet.
    pub answered: Option<SessionAnswered>,
    /// Someone asked its box to cancel the turn, and it hasn't yet.
    pub cancelling: bool,
    /// Its box and agent block there, once the box took it: Open goes there.
    pub machine: Option<String>,
    pub block: Option<String>,
    /// Its workspace's dev servers (Preview), the public ones with their
    /// URL.
    pub ports: Vec<SessionPort>,
    /// The PR its asker sent (M259): its URL.
    pub pr: Option<String>,
    /// When its PR merged (M265): the thread is done, and the session ends
    /// once a turn under way does. Its card says "merged ✓".
    #[serde(default)]
    pub merged_at: Option<u64>,
    /// A turn pushed its branch: its asker may draft its PR.
    pub pushed: bool,
    /// How many CI rounds went back to it (M260), of at most `ci_max`.
    #[serde(default)]
    pub ci_rounds: u32,
    #[serde(default)]
    pub ci_max: u32,
    /// CI failed again after its last round, and nobody in its thread has
    /// prompted it since: it needs a person.
    #[serde(default)]
    pub needs_person: bool,
    /// What it is (M264): `thread` (the thread's own, `@arugula`), `try` (a
    /// Try 3's sibling of `parent_session`) or `review` (`@codex review`
    /// of `parent_session`).
    pub role: String,
    pub parent_session: Option<String>,
    /// The agent asked for (`claude`, `codex`), and the one its box ran
    /// it on, once it took it (`claude` when the other isn't there).
    pub harness: String,
    pub ran: Option<String>,
    /// The model it was asked to use (Arugula #215): its ask's word ("use
    /// sonnet"), else its project's setting, else `None` (the strongest).
    #[serde(default)]
    pub model_asked: Option<String>,
    /// The model its agent runs on, as its box last said (`Opus 5.5`).
    #[serde(default)]
    pub model: Option<String>,
    /// A Try 3's sessions, on its parent's card: the parent first, then its
    /// siblings, oldest first. Empty for every other session.
    pub tries: Vec<SessionTry>,
    /// The one of [`SessionCard::tries`] kept, once one is picked; on a
    /// sibling, its parent's pick.
    pub picked: Option<String>,
    /// Where Move to… may send it (Arugula #214): its project's other
    /// workspaces that have its repo, by name. Empty unless the reader may
    /// move it (its asker, an owner or an editor) and it's queued or done.
    #[serde(default)]
    pub moves: Vec<SessionPlace>,
    /// The issue it was started on, with the first board that has a row for
    /// it (#372).
    #[serde(default)]
    pub work: Option<SessionIssueLink>,
}

/// The issue a session was started on, as its header's chip shows it:
/// `#N · ‹board›`, linking to the board's row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SessionIssueLink {
    /// The issue (`iss_…`) and its number.
    pub issue: String,
    pub number: u64,
    /// The board that has a row for it, when boards are on for the reader,
    /// its title and the row.
    #[serde(default)]
    pub board: Option<String>,
    #[serde(default)]
    pub board_title: Option<String>,
    #[serde(default)]
    pub row: Option<String>,
}

/// One of a project's workspaces, as Move to… lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SessionPlace {
    pub workspace: String,
    pub name: String,
    /// Its box is up now (ready and online).
    pub awake: bool,
    /// How many of its project's sessions are going there: queued, or a
    /// turn under way. Not done or parked ones, which only wait, nor one
    /// left from before its box was rebuilt.
    pub busy: u32,
}

/// [`SESSION_MOVE`]'s body: the workspace it goes to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SessionMove {
    pub workspace: String,
}

/// An ask's form (Arugula #214, [`ASK`]): which repo a thread's `@arugula`
/// works in, when the project's workspaces have several and the ask named
/// none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatAsk {
    pub room: String,
    pub seq: i64,
    /// The thread it's in (`None`: the room's own messages, an issue's).
    pub parent: Option<i64>,
    /// `repo`.
    pub kind: String,
    /// Whom it waits on, and their name now.
    pub asker: String,
    pub asker_name: String,
    pub question: String,
    /// One button each.
    pub choices: Vec<String>,
    /// It still waits on its asker: nobody answered it, and no later ask in
    /// its thread took its place.
    pub open: bool,
    /// The reader is its asker, so the buttons are theirs.
    pub mine: bool,
    /// The session its answer started, once it's answered.
    pub session: Option<String>,
    /// What an agent session proposes (`ask:prp_…`, Arugula #1278): its
    /// choices are [`APPROVE`] and [`DENY`], and a guided session's card's
    /// [`DISMISS`] too. None for any other ask.
    #[serde(default)]
    pub proposal: Option<ChatProposal>,
}

/// [`ASK`]'s `POST` body: the choice pressed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatAskAnswer {
    pub choice: String,
    /// A to-do's (Arugula #1462): the person's note with [`TODO_DONE`] or
    /// [`TODO_CANT`], plain text, at most [`TODO_NOTE_MAX`] characters. It
    /// is kept on the to-do and never put in an event, a push or chat; one
    /// that looks like a secret is refused. Any other ask takes none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub note: Option<String>,
    /// A guided session's card's Approve (Arugula #2243): the rows to
    /// file, as edited, and the board. None: every row, on the card's
    /// board. Any other card takes none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub guided: Option<crate::guided_card::GuidedFile>,
}

/// A proposal's choice that does what it proposes, as the person pressing it.
pub const APPROVE: &str = "Approve";
/// A proposal's choice that drops it.
pub const DENY: &str = "Deny";
/// A guided session's card's third choice (Arugula #2355): it closes the
/// card, filing nothing and posting no summary.
pub const DISMISS: &str = "Dismiss";
/// What a proposal's id starts with: its ask's `via` is `ask:prp_…`.
pub const PROPOSAL_PREFIX: &str = "prp_";
/// The longest [`Proposal`]'s `why`, in characters.
pub const PROPOSAL_WHY_MAX: usize = 500;
/// The longest [`Proposal::Start`]'s `prompt`, in characters.
pub const PROPOSAL_PROMPT_MAX: usize = 4000;
/// The most sessions one [`Proposal::Close`] names.
pub const PROPOSAL_CLOSE_MAX: usize = 10;
/// The most board asks one [`Proposal::DismissAsks`] card dismisses
/// (Arugula #1745).
pub const PROPOSAL_DISMISS_MAX: usize = 30;
/// The most proposals one session keeps open at once.
pub const PROPOSALS_OPEN_MAX: usize = 5;
/// A [`Proposal::RunBoard`]'s cap when it names none: issue agents at once.
pub const RUN_BOARD_CAP: u32 = 3;
/// The largest cap one card grants.
pub const RUN_BOARD_CAP_MAX: u32 = 20;
/// The most machines one card names for its issue agents.
pub const RUN_BOARD_MACHINES_MAX: usize = 10;
/// The longest lapse one card grants, in days.
pub const RUN_BOARD_LAPSE_DAYS_MAX: u32 = 365;
/// A [`Proposal::RunBoard`]'s `session` for a new lead session (Arugula
/// #1829): a restart, with the old lead's schedules moved over.
pub const RUN_BOARD_NEW: &str = "new";
/// A to-do's choice (Arugula #1462): its person did it.
pub const TODO_DONE: &str = "Done";
/// A to-do's choice: its person can't do it.
pub const TODO_CANT: &str = "Can't";
/// The longest [`Proposal::Todo`]'s `what`, in characters: one line.
pub const TODO_WHAT_MAX: usize = 120;
/// The longest [`Proposal::Todo`]'s `how`, in characters.
pub const TODO_HOW_MAX: usize = 4000;
/// The longest note a to-do's person answers with, in characters.
pub const TODO_NOTE_MAX: usize = 1000;

/// What a chief of staff's session name starts with (Arugula #1457).
pub const CHIEF_OF_STAFF: &str = "Chief of staff";

/// A chief of staff's session's name (Arugula #1457): by its project's id,
/// `Chief of staff · prj_…`, so its person's staff posts reach it however
/// the project is named.
pub fn chief_session(project: &str) -> String {
    format!("{CHIEF_OF_STAFF} · {project}")
}

/// The template every legacy character session name is of: only the chief
/// of staff's was named before characters had rows.
pub const LEGACY_TEMPLATE: &str = "cos";

/// A character's session named before characters had rows (Arugula
/// #1906): `Chief of staff · prj_…`, a chief of staff's, by its project.
/// Its template's word ([`LEGACY_TEMPLATE`]) and its project, or `None`
/// for any other session's name (web's `chiefProject`). Cloud backfilled
/// a row for each (#1903), so such a name maps to that row's character.
pub fn legacy_character(session: &str) -> Option<(&'static str, &str)> {
    let p = session.strip_prefix(CHIEF_OF_STAFF)?.strip_prefix(" · ")?;
    let id = p.strip_prefix("prj_")?;
    (!id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric())).then_some((LEGACY_TEMPLATE, p))
}

/// A character's row as its owner's machine starts it (Arugula #1907,
/// aru-145): `POST` an [`AgentCharacterOpen`], through the owner's grant
/// over their DMs as `chat::agent_staff_room` is, answered an
/// [`AgentCharacter`]. The owner's live character of the template is found,
/// or made the first time, with its home in the project, as the staff room
/// is made for a chief of staff.
pub const AGENT_CHARACTERS: &str = "/api/daemon/characters";

/// [`AGENT_CHARACTERS`]' body: the template (`cos`) and the project it
/// starts for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AgentCharacterOpen {
    pub template: String,
    pub project: String,
}

/// [`AGENT_CHARACTERS`]' answer: the character's row, what the daemon keys
/// its session by, and the room it leads for the project, with its lead.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AgentCharacter {
    /// `chr_…`.
    pub id: String,
    /// Its template's word.
    pub template: String,
    /// The zone the room serves: its project's owner, `team:…` or
    /// `account:…`.
    pub zone: String,
    /// The project its room is in.
    pub project: String,
    /// Its session's name there, as stored: `Chief of staff · prj_…` for a
    /// chief of staff.
    pub session: String,
    pub room: crate::chat::AgentRoom,
    /// Its owner's pick of its voice ([`CHARACTER_VOICE`], Arugula #2008);
    /// none for its template's. The talker speaks with
    /// `Template::voice_of(voice)`. None from a control before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<String>,
}

/// A character's credential (Arugula #1910, aru-145): a short-lived token
/// for one (character, zone), so the platform checks the character's
/// grants on its session's calls, not the machine's. The machine that
/// leads the character's room in the zone, under the session's name,
/// `POST`s a [`CharacterCredentialAsk`], signed as itself, and is answered
/// a [`CharacterCredential`]. One is live per (character, zone, session):
/// a new one revokes the one before, wherever it was minted, so a session
/// that moved leaves the old machine nothing, while the character's other
/// sessions in the zone (Arugula #1914) keep theirs.
pub const CHARACTER_CREDENTIALS: &str = "/api/daemon/characters/credentials";

/// Revoke a (character, zone)'s live credential, minted for this machine:
/// `POST` a [`CharacterCredentialRevoke`]. Its session stood down or
/// closed. Again changes nothing.
pub const CHARACTER_CREDENTIALS_REVOKE: &str = "/api/daemon/characters/credentials/revoke";

/// The header a character's session's calls to control carry its
/// credential in. It's only good on a request signed by the machine it was
/// minted for, and control refuses a bad one ([`CHARACTER_REFUSED`]): it
/// never falls back to the machine's grants.
pub const CHARACTER_HEADER: &str = "x-arugula-character";

/// Why control refused a call's character credential (401): unknown,
/// expired, revoked, or minted for another machine. Mint again.
pub const CHARACTER_REFUSED: &str = "character_credential";

/// [`CHARACTER_CREDENTIALS`]' body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CharacterCredentialAsk {
    /// `chr_…`.
    pub character: String,
    /// The zone its session serves: `team:…` or `account:…`.
    pub zone: String,
    /// Its session's name, as its row has it: this machine leads the
    /// character's room in the zone by it. For a call's talker
    /// (`call`), a name of its own that leads no room (`Chief · call`).
    pub session: String,
    /// A call's talker's credential (Arugula #2003): the room (or the
    /// object, `iss_…`, whose thread it is) whose call the character
    /// joins. It may only read what the character may read in the zone,
    /// post in that room alone, and ask for that room's call token; every
    /// other call is refused ([`CHARACTER_READ_ONLY`]). It's minted for
    /// the machine running one of the character's sessions in the zone.
    /// None: a session's own credential, as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call: Option<String>,
}

/// Why control refused a call's talker (Arugula #2003): its credential
/// only reads, and posts in its call's room. 403; the reason says what it
/// may do instead (hand the work to the character's session in the
/// call's thread).
pub const CHARACTER_READ_ONLY: &str = "character_read_only";

/// [`CHARACTER_CREDENTIALS`]' answer. The token is shown once: control
/// keeps its hash.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CharacterCredential {
    /// `chc_…`: what [`CHARACTER_HEADER`] carries.
    pub token: String,
    /// When it stops, in ms since the epoch.
    pub expires_at: u64,
}

/// Never the token itself, in a log or a panic.
impl std::fmt::Debug for CharacterCredential {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CharacterCredential").field("token", &"chc_…").field("expires_at", &self.expires_at).finish()
    }
}

/// [`CHARACTER_CREDENTIALS_REVOKE`]' body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CharacterCredentialRevoke {
    pub character: String,
    pub zone: String,
    /// The session that stood down or closed (Arugula #1914): only its
    /// credential goes. None from a daemon from before: the (character,
    /// zone)'s that this machine holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
}

/// A character's claim on a piece of work (Arugula #1914, aru-145): when it
/// runs as several sessions in one zone, sharing its notes, one claims a
/// thing (an issue, a PR, a board, a post) before it acts on it, so two of
/// them never act on the same thing. `POST` a [`CharacterClaimAsk`] with the
/// session's character credential ([`CHARACTER_HEADER`]), answered a
/// [`CharacterClaim`]. Keyed by (character, key): the first session to
/// claim it holds it until it lapses or lets it go, and the same session
/// claiming again renews it. A call that isn't a character's is refused.
pub const CHARACTER_CLAIMS: &str = "/api/daemon/characters/claims";

/// The longest key a claim takes, in bytes.
pub const CLAIM_KEY_MAX: usize = 200;

/// How long a claim holds unless told: an hour.
pub const CLAIM_FOR_DEFAULT_MS: u64 = 60 * 60 * 1000;

/// The longest a claim holds: a day.
pub const CLAIM_FOR_MAX_MS: u64 = 24 * 60 * 60 * 1000;

/// [`CHARACTER_CLAIMS`]' body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CharacterClaimAsk {
    /// What it claims, trimmed, at most [`CLAIM_KEY_MAX`] bytes: the thing
    /// itself, as `#12`, `owner/repo#34`, `brd_…` or a post's room and seq.
    pub key: String,
    /// How long it holds, in ms: [`CLAIM_FOR_DEFAULT_MS`] unless given, at
    /// most [`CLAIM_FOR_MAX_MS`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub for_ms: Option<u64>,
    /// Let go of the session's own claim instead. Another session's is
    /// left as it is.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub release: bool,
}

/// [`CHARACTER_CLAIMS`]' answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CharacterClaim {
    pub key: String,
    /// Whether the calling session holds it now: claimed or renewed. False
    /// when another holds it, and after a release.
    pub claimed: bool,
    /// The session that holds it, the caller's own included; none once
    /// it's let go.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<crate::chat::ChatRoomLead>,
    /// When the claim lapses, in ms since the epoch; 0 when none holds it.
    #[serde(default)]
    pub until: u64,
}

/// A claim's `for_ms`, as control holds it: the default when none is
/// given, at least a minute and at most [`CLAIM_FOR_MAX_MS`].
pub fn claim_for_ms(asked: Option<u64>) -> u64 {
    asked.unwrap_or(CLAIM_FOR_DEFAULT_MS).clamp(60_000, CLAIM_FOR_MAX_MS)
}

/// A claim's `for` as an agent says it: a number and m or h, like `30m`,
/// from a minute to [`CLAIM_FOR_MAX_MS`].
pub fn claim_for_word(word: &str) -> Result<u64, String> {
    let w = word.trim();
    let (n, unit) = w.split_at(w.find(|c: char| !c.is_ascii_digit()).unwrap_or(w.len()));
    let n: u64 = n.parse().map_err(|_| format!("for {w}: a number and m or h, like 30m"))?;
    let ms = match unit.trim() {
        "m" => n * 60_000,
        "h" => n * 3_600_000,
        _ => return Err(format!("for {w}: a number and m or h, like 30m")),
    };
    match ms {
        ms if ms < 60_000 => Err(format!("for {w}: at least 1m")),
        ms if ms > CLAIM_FOR_MAX_MS => Err(format!("for {w}: at most 24h")),
        ms => Ok(ms),
    }
}

/// A claim's key as control keeps it: trimmed, not empty, at most
/// [`CLAIM_KEY_MAX`] bytes, or why not.
pub fn claim_key(key: &str) -> Result<&str, String> {
    match key.trim() {
        "" => Err("give key: what you claim, as #12, owner/repo#34, brd_… or a room and seq".into()),
        k if k.len() > CLAIM_KEY_MAX => Err(format!("key is {} bytes: at most {CLAIM_KEY_MAX}", k.len())),
        k => Ok(k),
    }
}

/// The characters that are members of a project (Arugula #1908, aru-145):
/// `GET` answers a [`ProjectCharacters`], each a character that holds live
/// grants over the project, to anyone who reads it. The Overview's tabs,
/// the fleet's rows and a session's label read it, so none of them parses
/// a session's name.
pub const PROJECT_CHARACTERS: &str = "/api/projects/{project}/characters";

/// [`PROJECT_CHARACTERS`]' answer: the reader's own first, then by
/// template and owner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ProjectCharacters {
    pub characters: Vec<ProjectCharacter>,
}

/// One member character of a project: its row as the owner's machine knows
/// it from `AGENT_CHARACTERS` (Arugula #1907), the same fields by the same
/// names, and whose it is. Never its home room: that's a DM of its owner's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ProjectCharacter {
    /// `chr_…`, to its owner alone (`mine`); empty to anyone else, as a
    /// project's Access view keeps a character's id from a viewer. Key a
    /// row by its `session`.
    pub id: String,
    /// Its template's word (`cos`): its title is the template's.
    pub template: String,
    /// The zone its session for this project serves: the project's owner,
    /// `team:…` or `account:…`.
    pub zone: String,
    /// The project asked about.
    pub project: String,
    /// Its session's name for this zone, as stored: `Chief of staff ·
    /// prj_…` for a chief of staff from before rows.
    pub session: String,
    /// Its owner: `account:…` or `team:…`.
    pub owner: String,
    /// Its owner's name as people read it: a person's, or a team's.
    pub owner_name: String,
    /// Whether it's the reader's own.
    #[serde(default)]
    pub mine: bool,
    /// Its owner's pick of its voice ([`CHARACTER_VOICE`], Arugula #2008),
    /// a voice id (`kokoro:af_heart`); none for its template's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub voice: Option<String>,
}

/// A character's voice, as its owner picks it (Arugula #2008): `PUT` a
/// [`CharacterVoice`] to set it, `voice` null for its template's again,
/// answered the same with what it is now. Only the character's owner, a
/// person or a team's owners; a voice id `characters::voice` refuses is a
/// 422 with its reason. `{id}` is its `chr_…`, which [`ProjectCharacter`]
/// gives its owner.
pub const CHARACTER_VOICE: &str = "/api/characters/{id}/voice";

/// [`CHARACTER_VOICE`]'s body and answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CharacterVoice {
    /// A voice id (`kokoro:af_heart`), or null for its template's.
    pub voice: Option<String>,
}

/// A session's name as people read it (web's `sessionLabel`): a chief of
/// staff's by its project's name, when `project_name` knows it; any other
/// as it is. Display only: match and route by the name itself.
pub fn session_label(session: &str, project_name: impl FnOnce(&str) -> Option<String>) -> String {
    let name = legacy_character(session).and_then(|(_, p)| project_name(p));
    match name.as_deref().map(str::trim) {
        Some(n) if !n.is_empty() => format!("{CHIEF_OF_STAFF} · {n}"),
        _ => session.to_owned(),
    }
}

/// What an agent session asks its asker to approve (Arugula #1278): it
/// does nothing itself. The proposal is an ask in their staff room
/// (`via` `ask:prp_…`) that mentions them, so it's under Needs you and
/// pushed to their phone; **Approve** does it as them, through the same
/// path their own press would take, and **Deny** drops it. Either way
/// `ask.answered` tells the session. Chat never approves it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Proposal {
    /// An agent session on one of the project's native issues, as
    /// **Agent on this** starts one: on the box the project's pool picks,
    /// in `repo` when it's given, told `prompt` (by default, to work on
    /// the issue). Or (Arugula #1857) on a Plane item of the project,
    /// named by `item`.
    Start {
        /// The native issue, `#N`. 0 with `item`: a control from before
        /// `item` finds no #0 and refuses the card, so it never starts on
        /// another issue.
        number: u64,
        /// What control finds instead of `number` (Arugula #1857): a Plane
        /// item, as `IDENT-N` in capitals (`ALL-2212`) or its `fi_…` id, or
        /// a native issue by its `iss_…` id. None: the native issue
        /// `number`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        item: Option<String>,
        #[serde(default)]
        prompt: Option<String>,
        #[serde(default)]
        repo: Option<String>,
        /// `claude` (none: Claude), `codex` (Arugula #1586) or (Arugula
        /// #1598) the name of an ACP agent set up in the machine's
        /// Settings. Never a command line.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agent: Option<String>,
        #[serde(default)]
        why: String,
    },
    /// A prompt-only task (Arugula #1586) a machine's agent asks for, with
    /// no issue: one agent block on its own machine, in a worktree of the
    /// asking agent's repo, in mode `auto`. A second model's take on a Doc, a short
    /// piece of research. It says its result where its asker sees it.
    Task {
        /// What the agent is told: not empty, at most [`PROPOSAL_PROMPT_MAX`].
        prompt: String,
        /// `claude` (none: Claude), `codex` or the name of an ACP agent set
        /// up in the machine's Settings (Arugula #1598).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agent: Option<String>,
        /// A board it is for (`brd_…`): it posts its result in its thread.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        board: Option<String>,
        /// A Doc it is for (`pdc_…`, or a local Doc's id).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        doc: Option<String>,
        #[serde(default)]
        why: String,
    },
    /// Stop these sessions of the project (`ses_…`), as their cards'
    /// **Stop** does. A machine's agent (Arugula #1417) names agent blocks
    /// on its own machine instead (`blocks`, by pane), and no sessions.
    Close {
        #[serde(default)]
        sessions: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        blocks: Vec<u32>,
        #[serde(default)]
        why: String,
    },
    /// "Lead this board" (Arugula #1416, #1829): make `session` on
    /// `machine` the board's lead, and grant it issue agents on that machine
    /// and `machines`, `cap` at once, until the board closes or `lapse_days`
    /// pass. Approve writes the board's grant (replacing any it had) and
    /// makes the lead there, in one step, whether or not the board has one
    /// already. A machine's agent's only: `machine` is a machine of its
    /// person's, by name or id. A machine's agent names its own when it was
    /// asked for none (Arugula #1855); none from an older one: the asking
    /// machine, or the board's lead's.
    RunBoard {
        /// `brd_…`.
        board: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        machine: Option<String>,
        /// Who leads (Arugula #1829): a session running on `machine`, by
        /// name (the asker's own, say), or [`RUN_BOARD_NEW`] for a new one.
        /// None: the board's lead stays, with the grant; a board with no
        /// lead gets a new one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        session: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        machines: Vec<String>,
        /// None: [`RUN_BOARD_CAP`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cap: Option<u32>,
        /// None: when the board closes.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lapse_days: Option<u32>,
        /// What the lead is told; none: to run the board.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        prompt: Option<String>,
        /// The repo a new lead works in (Arugula #2274): one of the
        /// project's linked repos, `owner/name`. None: the repos the
        /// board's rows are in, else the project's only one; a board with
        /// none and a project with several refuses the card, never picking
        /// one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        repo: Option<String>,
        #[serde(default)]
        why: String,
    },
    /// A to-do (Arugula #1462): work its person does outside Arugula (an
    /// approval on GitHub, a script with their credentials, a secret put
    /// somewhere) and reports back on. Its card's choices are [`TODO_DONE`]
    /// and [`TODO_CANT`], with a note; nothing is done on Approve, and the
    /// agent may cancel it. `what`, `why` and `how` are plain text, shown
    /// as written (no Markdown): `what` one line, `how` the steps,
    /// commands verbatim. It's for the person the agent works for (a
    /// session's asker, a machine's owner): the agent doesn't name them.
    Todo {
        what: String,
        #[serde(default)]
        why: String,
        #[serde(default)]
        how: String,
        /// Its card: one of the project's native issues, by number.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        issue: Option<u64>,
        /// A machine's agent's conversation, which the answer is for.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        conversation: Option<TodoConversation>,
    },
    /// Dismiss these of its person's Needs you items (Arugula #1745), as
    /// the chief of staff judged them no longer wanted (answered in chat,
    /// decided elsewhere): open board asks, and agents' approval cards and
    /// to-dos. **Approve** takes each back as the person, with its `why`
    /// kept: an ask as #1627's withdraw does, a card cancelled; never as an
    /// answer. One already closed is left. 1 to [`PROPOSAL_DISMISS_MAX`].
    DismissAsks {
        asks: Vec<DismissAsk>,
        #[serde(default)]
        why: String,
    },
}

/// One ask or card a [`Proposal::DismissAsks`] card dismisses, and why
/// that one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DismissAsk {
    /// A board ask's `ask_…`, or an approval card's or to-do's `prp_…`.
    pub ask: String,
    /// Why it's no longer wanted, on one line, at most
    /// `boards::ASK_NOTE_MAX` characters: kept as the withdrawn ask's note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub why: Option<String>,
}

impl Proposal {
    /// The agent's why, as it wrote it.
    pub fn why(&self) -> &str {
        match self {
            Proposal::Start { why, .. }
            | Proposal::Task { why, .. }
            | Proposal::Close { why, .. }
            | Proposal::RunBoard { why, .. }
            | Proposal::Todo { why, .. }
            | Proposal::DismissAsks { why, .. } => why,
        }
    }
}

/// The conversation a machine's agent's to-do is for (Arugula #1462): its
/// harness and its id there, so an answer can find it again once its block
/// is gone. The machine is the one that asked. Any card's or board ask's
/// answer wakes it (Arugula #1465): [`MachinePropose::conversation`],
/// `boards::NewAsk::conversation`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TodoConversation {
    /// `claude` or `codex`.
    pub agent: String,
    pub id: String,
}

/// The route a machine's agent cancels its to-do by (Arugula #1462),
/// `POST`, signed as the machine, a [`MachineCancel`] answered a
/// [`ProposalCancelled`]: only the machine and agent that asked, while it's
/// open. `ask.answered` follows with `answer` `cancelled`.
pub fn agent_proposal_cancel(project: &str, ask: &str) -> String {
    format!("/api/daemon/projects/{project}/proposals/{ask}/cancel")
}

/// [`agent_proposal_cancel`]'s body: the agent that asked, by its session's
/// name on the machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct MachineCancel {
    pub session: String,
}

/// A to-do cancelled by its agent: [`agent_proposal_cancel`]'s answer, and
/// a session's `ProposalCancel`'s.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ProposalCancelled {
    pub ask: String,
}

/// The route a machine's agent proposes by (Arugula #1417), `POST`, signed
/// as the machine, a [`MachinePropose`] answered a [`MachineProposed`]:
/// the chief of staff on one of its person's machines asks them to approve
/// what only they may do. Control checks it as its post in their staff
/// room is checked (`threads.post`), and the card is a hosted session's
/// card (`via` `ask:prp_…`). **Approve** sends the machine
/// `agents.approved` ([`crate::forge::AskApproved`]), which does it there
/// as the person, and `ask.answered` follows as for a session's.
pub fn agent_proposals(project: &str) -> String {
    format!("/api/daemon/projects/{project}/proposals")
}

/// [`agent_proposals`]' body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct MachinePropose {
    pub proposal: Proposal,
    /// The proposing agent's session, by its name on the machine.
    pub session: String,
    /// Its block, by pane: a start works in its repo.
    pub pane: u32,
    /// Its conversation (Arugula #1465), whatever the card: the answer is
    /// told to it, as a follow-up, with no watch. A to-do's
    /// [`Proposal::Todo`] `conversation` says the same; this one wins. An
    /// older control ignores it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation: Option<TodoConversation>,
    /// A close's blocks as the machine sees them now, for the card: `id`
    /// is `%N`, `title` the block's, `state` its agent's.
    #[serde(default)]
    pub blocks: Vec<ProposalSession>,
    /// An open card of this agent's (`prp_…`) that this one replaces
    /// (Arugula #1513): control withdraws it, so two cards for one ask
    /// can't start two agents. An older control refuses the field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supersedes: Option<String>,
}

/// [`agent_proposals`]' answer: the card (`prp_…`, what `ask.answered`
/// matches as `ask`), and its message in the person's staff room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct MachineProposed {
    pub ask: String,
    /// A personal project has no staff room: `""`, and `seq` 0.
    pub room: String,
    pub seq: i64,
    /// Where the person answers it: the card's page, or their Inbox for a
    /// personal project (Arugula #1513). An older control sends none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// The cards [`MachinePropose::supersedes`] withdrew.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub withdrew: Vec<String>,
}

/// A proposal as its card draws it ([`ChatAsk::proposal`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatProposal {
    /// `prp_…`.
    pub id: String,
    /// `start`, `close`, `run_board`, `todo`, `dismiss_asks` or
    /// `guided_findings` (control's own, as a guided session ends).
    pub action: String,
    /// The session that proposed it, `ses_…`.
    pub by_session: String,
    /// `start`: the issue.
    pub issue: Option<ProposalIssue>,
    /// `start`: the repo it names, `owner/name`.
    pub repo: Option<String>,
    /// `start`: what the new session is told (none: to work on the issue).
    pub prompt: Option<String>,
    /// `close`: the sessions, as they are now.
    pub sessions: Vec<ProposalSession>,
    /// Why, in the agent's words.
    pub why: String,
    /// `open`, `approved`, `denied` or `failed` (approved, and doing it
    /// didn't work: `outcome` says why); `approving` (Arugula #1829) while a
    /// `run_board`'s machine is still making its lead; a to-do's `open`,
    /// `done`, `cant` or `cancelled`.
    pub state: String,
    /// Who answered it, by name.
    pub answered_by_name: Option<String>,
    /// What answering it did, in a line.
    pub outcome: Option<String>,
    /// `start`, approved: the session it started.
    pub started: Option<String>,
    /// `run_board`: the board, where its lead runs and what it may start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub run: Option<ProposalRun>,
    /// `todo`: what to do, how, and its receipt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub todo: Option<ProposalTodo>,
    /// `dismiss_asks` (Arugula #1745): the asks it dismisses, as the card
    /// says each.
    #[serde(default)]
    pub asks: Vec<ProposalAsk>,
    /// `start`, `task` and `close` (Arugula #1860): the machine it acts on,
    /// by name, when that machine said its remote input was off as the card
    /// was raised, so Approve would be refused there. A `run_board`'s
    /// machines say it in [`ProposalRun::checkouts`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub remote_input_off: Option<String>,
    /// `guided_findings` (Arugula #2243): the guided session's summary and
    /// its proposed rows, and once answered what each row became.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub guided: Option<Box<crate::guided_card::GuidedCard>>,
}

/// One ask or card a `dismiss_asks` card dismisses ([`ChatProposal::asks`],
/// Arugula #1745), as it was when the card was raised.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ProposalAsk {
    /// `ask_…`, or a card's `prp_…`.
    pub id: String,
    /// The ask's question, or the card's title.
    pub question: String,
    /// Its row's item, `#811`; a card's issue, or empty.
    pub item: String,
    /// Its board's title; for a card, who asked (`from Chief of staff`).
    pub board: String,
    /// Why it's no longer wanted, in the agent's words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub why: Option<String>,
}

/// A to-do's lines ([`ChatProposal::todo`], Arugula #1462): plain text, as
/// the agent wrote it. Its why is [`ChatProposal::why`], whom it's for the
/// card's asker, and who answered [`ChatProposal::answered_by_name`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ProposalTodo {
    pub what: String,
    /// The steps, shown as written in a mono well.
    pub how: String,
    /// A machine's agent's: the machine, by id, and its conversation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub machine: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub conversation: Option<TodoConversation>,
    /// When it was answered (or cancelled), ms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub answered_at: Option<u64>,
    /// The person's note with their answer: only they read it here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub note: Option<String>,
}

/// A "Lead this board" card's lines ([`ChatProposal::run`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ProposalRun {
    /// `brd_…`, and its title now.
    pub board: String,
    pub board_title: String,
    /// Where its lead runs.
    pub lead_machine: crate::boards::GrantMachine,
    /// Who leads there (Arugula #1829): a running session, by name; none, a
    /// new session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub session: Option<String>,
    /// The board's lead now, when this card makes another session its lead:
    /// `name on machine`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub replaces: Option<String>,
    /// Where its issue agents may run: the lead's machine first.
    pub machines: Vec<crate::boards::GrantMachine>,
    /// How many issue agents at once.
    pub cap: u32,
    /// None: until the board closes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub lapse_days: Option<u32>,
    /// The board's repo (Arugula #1458, #2274): the one its lead works in,
    /// the card's own or the first its rows are in, else the project's only
    /// linked repo. None: the project links none, and agents start in their
    /// machine's home.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub repo: Option<String>,
    /// What each machine said when the card was raised: the first of the
    /// project's repos it has a clone of, or none. A machine that isn't here
    /// couldn't be asked (offline, or its Arugula is too old).
    #[serde(default)]
    pub checkouts: Vec<RunCheckout>,
    /// Its issue agents on Cloud workspaces open their pull requests as the
    /// person, through their machines, with no Send (Arugula #1869): one of
    /// `machines` is a Cloud workspace. Approving the card grants that.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>", optional))]
    pub sends_prs: bool,
}

/// One machine's clone, for a "Run this board" card (Arugula #1458).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RunCheckout {
    /// The machine, by id.
    pub machine: String,
    /// The first of the project's repos it has a clone of (where its agents
    /// start); none: it has none, and no agent starts there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub repo: Option<String>,
    /// Its remote input was off (Arugula #1860): no agent starts there
    /// through Arugula cloud until `arugulad sharing remote-input on` there.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>", optional))]
    pub remote_input_off: bool,
}

/// [`ChatProposal::issue`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ProposalIssue {
    /// `iss_…`; a Plane item's (`ident`) is its mirror's `fi_…`.
    pub id: String,
    /// The native issue's number; a Plane item's is its sequence number
    /// in its Plane project (2212 of `ALL-2212`).
    pub number: u64,
    pub title: String,
    /// A Plane item (Arugula #1857): its `IDENT-N`, such as `ALL-2212`,
    /// which the card shows and the started agent works on. None: a
    /// native issue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub ident: Option<String>,
}

/// One of [`ChatProposal::sessions`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ProposalSession {
    /// `ses_…`.
    pub id: String,
    /// What it works on: its branch's slug, or its issue's title.
    pub title: String,
    /// Its state now (`working`, `done`, `stopped`, …).
    pub state: String,
}

/// [`PROJECT_ASKS`]' answer: what waits on the reader in a project, oldest
/// first. Agents' proposals for now (Arugula #1278).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChatAsks {
    pub asks: Vec<ChatAsk>,
}

/// One of a Try 3's sessions, as its parent's compare view shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SessionTry {
    pub session: String,
    pub state: String,
    pub branch: String,
    pub harness: String,
    pub ran: Option<String>,
    /// What its latest turn left: its diffstat and how its finish step went.
    pub turn: Option<SessionTurn>,
    pub pushed: bool,
    /// Why it failed or stopped.
    pub reason: Option<String>,
    pub updated_at: u64,
    /// Queued with no slot on its box for it yet (the box runs three
    /// sessions, done ones not yet parked too, or holds six).
    pub no_slot: bool,
}

/// [`SESSION_TRY`]'s body: the harnesses of the two siblings, `claude`
/// or `codex` each (`["claude", "codex"]` when it's left out; a box
/// without Codex runs Claude Code in its place).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SessionTryAsk {
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub harnesses: Option<Vec<String>>,
}

/// [`SESSION_PICK`]'s body: the session kept, one of the Try 3's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SessionPick {
    pub session: String,
}

/// What a session's turn left, as its box reported it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SessionTurn {
    pub at: u64,
    pub pushed: bool,
    pub head: Option<String>,
    /// `"SHA subject"`, newest first.
    pub commits: Vec<String>,
    /// `git diff --stat`, shortened.
    pub diffstat: Option<String>,
    pub uncommitted: Option<u32>,
    /// What the workspace's finish step did after it (M261), when it has
    /// one.
    pub finish: Option<SessionFinish>,
}

/// A turn's finish step (M261): the command, whether it passed, and when
/// it failed, the last of its output. A failed one isn't pushed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SessionFinish {
    pub ok: bool,
    pub command: String,
    pub output_tail: String,
}

/// What a session waits on a person for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SessionOpen {
    /// The request's id, as its box named it.
    pub request: Option<String>,
    /// `permission` or `question` (`None`: the box didn't say).
    pub ask: Option<String>,
    /// The words shown.
    pub question: Option<String>,
    /// A permission's option ids, or a question's choices, by their labels
    /// (Arugula #214: a button each; its own words still go too).
    pub options: Vec<String>,
    pub at: u64,
}

/// An answer to what's open, on its way to the box.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SessionAnswered {
    pub by: String,
    pub name: String,
    /// `answer`, `approve` or `deny`.
    pub kind: String,
    pub at: u64,
}

/// One of a workspace's dev servers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SessionPort {
    pub port: u16,
    pub label: String,
    /// Its public preview's URL, while it's public.
    pub url: Option<String>,
}

/// One entry of a session's history, in words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SessionLine {
    pub seq: u64,
    /// `state`, `error` or `turn`.
    pub kind: String,
    pub from: Option<String>,
    pub to: String,
    pub at: u64,
    /// Its box reported it, signed (else control recorded it).
    pub signed: bool,
    /// What it says, in a line.
    pub text: String,
}

/// [`SESSION`]'s answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SessionView {
    pub card: SessionCard,
    /// The reader may stop it and answer it: an owner or editor of its
    /// project.
    pub may: bool,
    /// The reader asked for it: only they send its PR.
    pub asked: bool,
    /// The platform's clock when it answered, so the page can tell a box
    /// that went quiet whatever its own clock says.
    pub now: u64,
    /// Its history, oldest first.
    pub events: Vec<SessionLine>,
}

/// [`SESSION_ACTIONS`]'s body: what to ask of the session's box.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SessionAct {
    /// `answer`, `approve`, `deny` or `cancel`.
    pub kind: String,
    /// The open request it answers (the card's `open.request`).
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub request: Option<String>,
    /// `answer`'s: the question card's answer (`question_<n>`).
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional, type = "Record<string, unknown>"))]
    pub answer: Option<serde_json::Value>,
    /// `approve`'s: one of the permission's options.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub option: Option<String>,
    /// `deny`'s: why.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub reason: Option<String>,
}

/// A session's pull request, as its asker drafts it ([`SESSION_PR`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SessionPr {
    pub session: String,
    /// `pdr_…`, once it's kept.
    pub id: Option<String>,
    /// `owner/name`.
    pub repo: String,
    /// The session's branch, which the PR is from.
    pub head: String,
    /// The branch it goes into: the repo's default, unless its asker says.
    pub base: String,
    pub title: String,
    pub body: String,
    /// Opened as a draft PR on GitHub.
    pub draft: bool,
    /// `new` (not kept yet: prefilled), `waiting`, `sending`, `sent` or
    /// `failed`.
    pub state: String,
    /// Why the last send didn't get there.
    pub error: Option<String>,
    /// The PR, once sent.
    pub url: Option<String>,
    pub number: Option<u64>,
    /// The repo's PR template the body started from, by its path.
    pub template: Option<String>,
}

/// [`SESSION_PR`]'s `PUT` body: what its asker wrote.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SessionPrEdit {
    pub title: String,
    pub body: String,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub draft: Option<bool>,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub base: Option<String>,
}

/// [`SESSION_PR_SEND`]'s body: what to send (kept first, when given), and
/// how: `browser` (GitHub's authorization in this browser, coming back to
/// `back`, a path on the platform page) or `machine` (one of the asker's
/// own).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SessionPrSend {
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub edit: Option<SessionPrEdit>,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub via: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub back: Option<String>,
}

/// [`SESSION_PR_SEND`]'s answer: the PR draft now, and GitHub's
/// authorization page to go to when the send goes through the browser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SessionPrSent {
    pub pr: SessionPr,
    pub authorize: Option<String>,
    /// `token` or `machine`, once sent.
    pub via: Option<String>,
    /// The machine that sent it.
    pub machine: Option<String>,
}

/// [`PROJECT_SESSION_SETTINGS`]: "agents use model …" (Arugula #215), one
/// of [`crate::work::MODELS`], or `None` for the strongest. An ask's own
/// word ("use sonnet") wins for its session.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SessionSettings {
    #[serde(default)]
    pub model: Option<String>,
    /// What it may be, in a `GET`'s answer: [`crate::work::MODELS`].
    #[serde(default)]
    pub models: Vec<String>,
}

/// [`PROJECT_SESSION_STATS`]'s answer: of the project's sessions asked for
/// in the last [`STATS_DAYS`] days, how many led to a PR (sent by its
/// asker, or opened from its branch by hand) and how many merged, and the
/// median time from the `@` to the PR.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SessionStats {
    pub days: u32,
    pub sessions: u32,
    pub prs_opened: u32,
    pub prs_merged: u32,
    /// `None` until one led to a PR.
    pub median_to_pr_ms: Option<u64>,
}

/// [`ISSUE_AGENT`]'s answer: the issue's thread and the message that asked,
/// and the session it started, if it did (else the thread says why, or
/// asks which box or repo).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct IssueAgent {
    pub room: String,
    pub seq: i64,
    pub session: Option<String>,
}

/// [`AGENT_SESSIONS`]'s body: where to ask, and what. On a native issue
/// (`issue`: its id, `iss_…`; or `number` in `project`), or in a project's
/// channel (`room`), in the thread of one of its messages (`thread`, its
/// seq) or as a message of its own.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AgentSessionStart {
    #[serde(default)]
    pub issue: Option<String>,
    #[serde(default)]
    pub number: Option<u64>,
    #[serde(default)]
    pub project: Option<String>,
    #[serde(default)]
    pub room: Option<String>,
    #[serde(default)]
    pub thread: Option<i64>,
    /// What `@arugula` is asked: it may name the repo (`owner/name`) and a
    /// model, as a person's ask does. On an issue, by default, to work on
    /// it.
    #[serde(default)]
    pub prompt: Option<String>,
    /// The agent block on the signing machine that asked (its pane), when
    /// an agent block did (Arugula #1393): the session's asks go to it
    /// first while it's live, and reach its person after ten minutes
    /// without an answer. Ignored by a control from before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block: Option<String>,
    /// A board's start ticket for an issue agent on a Cloud workspace
    /// (`ladder::StartTicket`, aru-143, Arugula #1804), from the board's
    /// lead: the session runs on the workspace the ticket is for, on the
    /// ticket's issue, under the board's grant. It's the work of that
    /// issue's row and counts against the grant's cap until it's stopped. A
    /// control from before it ignores it, and says no `workspace`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ticket: Option<String>,
}

/// [`AGENT_SESSIONS`]'s answer: the ask's message (`room`, `seq`), and the
/// session it started; with none, the platform's lines since in its thread
/// (why not, or which repo it asks the owner).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AgentSessionStarted {
    pub room: String,
    pub seq: i64,
    /// The thread it's in: its first message's seq (0: an issue's thread).
    pub thread: i64,
    pub session: Option<String>,
    pub said: Vec<String>,
    /// With a `ticket`: the Cloud workspace the session runs on, by name
    /// (Arugula #1804).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
}

/// [`AGENT_SESSION_REPLY`]'s body.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AgentSessionReply {
    pub text: String,
}

/// [`AGENT_SESSION_REPLY`]'s answer: the reply's message, and what it did:
/// `answered` (the session's open question), `queued` (its next prompt,
/// `prompt`; `permission` when it waits on a person's approval first),
/// `refused` (`why`) or `chat` (its owner only views the project).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AgentSessionReplied {
    pub session: String,
    pub room: String,
    pub seq: i64,
    pub did: String,
    #[serde(default)]
    pub prompt: Option<String>,
    #[serde(default)]
    pub permission: bool,
    #[serde(default)]
    pub why: Option<String>,
}

/// [`AGENT_SESSION_STOP`]'s body.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AgentSessionStop {
    /// Why, in at most [`STOP_REASON_MAX`] characters: the thread's note
    /// says it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// [`PROJECT_SESSIONS`]' query: each that's set narrows the wave.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SessionWaveQuery {
    /// Sessions on an issue with this label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub label: Option<String>,
    /// Sessions on a tracker's issues, by its number: the tracker, the
    /// issues its body names (`#N`), and those whose body names it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub tracker: Option<u64>,
    /// Sessions this account asked for (by hand or through its agents);
    /// `me`, the reader (a machine's agents': its owner).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub asker: Option<String>,
    /// Sessions this machine's agents started (aru-121); `me`, for a
    /// machine's agents, their own machine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub agent: Option<String>,
    /// Only ones going (not failed, stopped or merged).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub going: bool,
    /// At most this many (default 50, at most [`WAVE_MAX`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub limit: Option<u32>,
}

/// The issue a session works on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SessionIssue {
    pub id: String,
    pub number: u64,
    pub title: String,
    pub labels: Vec<String>,
    /// `open` or `closed`.
    pub state: String,
}

/// A session as a wave lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SessionRow {
    pub session: String,
    pub project: String,
    /// Its thread: the room and the message it hangs off.
    pub room: String,
    pub parent: u64,
    /// As [`SessionCard::state`].
    pub state: String,
    /// Its turn has finished: it isn't queued or working, and no prompt
    /// waits for its next turn (or it ended, or it waits on a person).
    pub settled: bool,
    /// `thread`, `try` or `review`, as [`SessionCard::role`].
    pub role: String,
    pub issue: Option<SessionIssue>,
    pub asker: String,
    pub asker_name: String,
    /// As [`SessionCard::started_by`]: "<asker>'s agent on <machine>".
    pub started_by: Option<String>,
    /// The machine whose agents started it, by id.
    pub agent: Option<String>,
    /// Its box: the workspace and its name.
    pub workspace: String,
    pub workspace_name: String,
    pub repo: Option<String>,
    pub branch: String,
    /// HEAD after its latest turn, and when a turn last pushed the branch.
    pub head: Option<String>,
    pub pushed_at: Option<u64>,
    /// What waits on the reader, in a few words ("its question", "a
    /// permission", "CI failed again", "its PR to send"), if anything.
    pub waiting: Option<String>,
    /// What it asks, while it waits on a person.
    pub question: Option<String>,
    pub pr: Option<String>,
    pub merged_at: Option<u64>,
    /// Why it failed or stopped.
    pub reason: Option<String>,
    /// The latest error its box reported since a turn last pushed its
    /// branch, such as a failed push (Arugula #859).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub created_at: u64,
    pub updated_at: u64,
}

/// [`PROJECT_SESSIONS`]' answer: the wave, newest first, and what narrows
/// it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SessionWave {
    pub project: String,
    pub sessions: Vec<SessionRow>,
    /// The project's issue labels, to narrow by.
    pub labels: Vec<String>,
    /// Who asked for the sessions listed, `[account, name]`, by name.
    pub askers: Vec<(String, String)>,
    /// The tracker it's narrowed to, when it is.
    pub tracker: Option<SessionIssue>,
    /// More matched than it lists.
    pub more: bool,
}

/// [`AGENT_SESSION`]'s answer: its row, its last answer whole (the
/// thread's copy keeps only its end), and what its latest turn left.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AgentSessionRead {
    pub session: SessionRow,
    pub answer: Option<SessionAnswer>,
    pub turn: Option<SessionTurn>,
    pub open: Option<SessionOpen>,
    /// How many turns it has finished.
    pub turns: u32,
}

/// A turn's answer: the agent's last message, as its box sent it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SessionAnswer {
    pub at: u64,
    pub text: String,
    /// Its box cut its start ([`crate::work::REPLY_MAX`]): it starts `…`.
    pub cut: bool,
}

/// [`AGENT_SESSIONS_WAIT`]'s body.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AgentSessionWait {
    pub sessions: Vec<String>,
    /// Seconds, at most [`SESSION_WAIT_MAX`]; 0 answers at once.
    #[serde(default)]
    pub wait: u64,
}

/// [`AGENT_SESSIONS_WAIT`]'s answer: each session asked of, in order, and
/// those of them whose turn has finished.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AgentSessionsWaited {
    pub sessions: Vec<SessionRow>,
    pub settled: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_claim_holds_a_minute_to_a_day() {
        assert_eq!(claim_for_ms(None), CLAIM_FOR_DEFAULT_MS);
        assert_eq!(claim_for_ms(Some(1)), 60_000);
        assert_eq!(claim_for_ms(Some(u64::MAX)), CLAIM_FOR_MAX_MS);
        assert_eq!(claim_for_word(" 30m "), Ok(30 * 60_000));
        assert_eq!(claim_for_word("24h"), Ok(CLAIM_FOR_MAX_MS));
        assert!(claim_for_word("25h").is_err());
        assert!(claim_for_word("0m").is_err());
        assert!(claim_for_word("2d").is_err());
        assert_eq!(claim_key("  #12 "), Ok("#12"));
        assert!(claim_key(" ").is_err());
        assert!(claim_key(&"x".repeat(CLAIM_KEY_MAX + 1)).is_err());
        // A release says only what it lets go.
        let ask = CharacterClaimAsk { key: "#12".into(), for_ms: None, release: false };
        assert_eq!(serde_json::to_value(&ask).unwrap(), serde_json::json!({ "key": "#12" }));
    }

    /// As `web/src/shared/chief-of-staff.ts` reads it.
    #[test]
    fn a_chief_of_staff_shows_by_its_projects_name() {
        let named = |id: &str| (id == "prj_1").then(|| "Launch crew".to_owned());
        assert_eq!(chief_session("prj_1"), "Chief of staff · prj_1");
        assert_eq!(legacy_character("Chief of staff · prj_1"), Some(("cos", "prj_1")));
        assert_eq!(session_label("Chief of staff · prj_1", named), "Chief of staff · Launch crew");
        assert_eq!(session_label("Chief of staff · prj_2", named), "Chief of staff · prj_2", "a name it doesn't know");
        for other in ["Chief of staff", "Chief of staff · Launch crew", "Chief of staff · prj_", "board lead", "prj_1"]
        {
            assert_eq!(legacy_character(other), None, "{other}");
            assert_eq!(session_label(other, named), other);
        }
    }

    #[test]
    fn a_card_message_names_its_session() {
        assert_eq!(card_via("ses_ab"), "session:ses_ab");
        assert_eq!(card_of("session:ses_ab"), Some("ses_ab"));
        for not in ["system", "hud box", "session:", "session:run_1"] {
            assert_eq!(card_of(not), None, "{not}");
        }
    }

    #[test]
    fn what_a_session_said_names_it_apart_from_its_card() {
        assert_eq!(said_via("ses_ab"), "said:ses_ab");
        assert_eq!(said_of("said:ses_ab"), Some("ses_ab"));
        assert_eq!(card_of(&said_via("ses_ab")), None, "not its card");
        assert_eq!(said_of(&card_via("ses_ab")), None);
        for not in ["system", "said:", "said:run_1", "ask:ses_ab"] {
            assert_eq!(said_of(not), None, "{not}");
        }
    }

    /// Arugula #2274: a run_board's `repo` is optional both ways. A daemon
    /// from before sends none, which reads as none, and one that names none
    /// sends what it always did; a control from before reads a card that
    /// names one as it read cards before, as a run_board takes fields it
    /// doesn't know.
    #[test]
    fn a_run_boards_repo_is_optional_to_old_daemons_and_old_controls() {
        let old = serde_json::json!({ "action": "run_board", "board": "brd_1", "session": "new", "why": "ready" });
        let p: Proposal = serde_json::from_value(old.clone()).unwrap();
        assert!(matches!(&p, Proposal::RunBoard { repo: None, .. }), "{p:?}");
        assert_eq!(serde_json::to_value(&p).unwrap(), old, "no repo, the same card as before");
        let mut named = old.clone();
        named["repo"] = "acme/site".into();
        let p: Proposal = serde_json::from_value(named.clone()).unwrap();
        assert!(matches!(&p, Proposal::RunBoard { repo: Some(r), .. } if r == "acme/site"), "{p:?}");
        assert_eq!(serde_json::to_value(&p).unwrap(), named);
        let mut newer = named;
        newer["a_field_from_later"] = true.into();
        assert_eq!(serde_json::from_value::<Proposal>(newer).unwrap(), p, "fields it doesn't know are left");
    }

    /// Arugula #1278: a proposal names its action, and a session's agent
    /// may leave out all but what it's about.
    #[test]
    fn a_proposal_says_what_it_would_do() {
        let p: Proposal = serde_json::from_value(serde_json::json!({ "action": "start", "number": 1392 })).unwrap();
        assert_eq!(
            p,
            Proposal::Start { number: 1392, item: None, prompt: None, repo: None, agent: None, why: String::new() }
        );
        assert_eq!(serde_json::to_value(&p).unwrap().get("item"), None, "a native start says no item");
        // Arugula #1857: a Plane item's start, number 0 for a control that
        // reads no item.
        let plane = Proposal::Start {
            number: 0,
            item: Some("ALL-2212".into()),
            prompt: None,
            repo: None,
            agent: None,
            why: "next".into(),
        };
        let v = serde_json::to_value(&plane).unwrap();
        assert_eq!((v["number"].as_u64(), v["item"].as_str()), (Some(0), Some("ALL-2212")));
        assert_eq!(serde_json::from_value::<Proposal>(v).unwrap(), plane);
        let p: Proposal =
            serde_json::from_value(serde_json::json!({ "action": "close", "sessions": ["ses_a"], "why": "idle" }))
                .unwrap();
        assert_eq!(p, Proposal::Close { sessions: vec!["ses_a".into()], blocks: vec![], why: "idle".into() });
        // A machine's agent's close (Arugula #1417): its blocks, by pane.
        let m: Proposal =
            serde_json::from_value(serde_json::json!({ "action": "close", "blocks": [4, 9], "why": "done" })).unwrap();
        assert_eq!(m, Proposal::Close { sessions: vec![], blocks: vec![4, 9], why: "done".into() });
        assert_eq!(serde_json::to_value(&p).unwrap().get("blocks"), None, "a session's says none");
        let op = crate::work::SessionIssuesOp::Propose { proposal: p };
        let v = serde_json::to_value(&op).unwrap();
        assert_eq!((v["op"].as_str(), v["proposal"]["action"].as_str()), (Some("propose"), Some("close")));
        assert!(serde_json::from_value::<Proposal>(serde_json::json!({ "action": "spend" })).is_err());
    }

    /// Arugula #1462: a to-do is a proposal of its own, plain text, with its
    /// card and a machine's conversation when it has them; a note goes with
    /// an answer, and is left out when there's none.
    #[test]
    fn a_todo_says_what_why_and_how() {
        let v = serde_json::json!({ "action": "todo", "what": "Approve the deploy", "why": "only you may",
            "how": "1. Open it\n```\ngh run view\n```", "issue": 983,
            "conversation": { "agent": "claude", "id": "c-1" } });
        let p: Proposal = serde_json::from_value(v.clone()).unwrap();
        assert_eq!(
            p,
            Proposal::Todo {
                what: "Approve the deploy".into(),
                why: "only you may".into(),
                how: "1. Open it\n```\ngh run view\n```".into(),
                issue: Some(983),
                conversation: Some(TodoConversation { agent: "claude".into(), id: "c-1".into() }),
            }
        );
        assert_eq!(p.why(), "only you may");
        assert_eq!(serde_json::to_value(&p).unwrap(), v);
        let bare: Proposal = serde_json::from_value(serde_json::json!({ "action": "todo", "what": "x" })).unwrap();
        assert_eq!(serde_json::to_value(&bare).unwrap().get("issue"), None);
        let a: ChatAskAnswer = serde_json::from_value(serde_json::json!({ "choice": TODO_DONE })).unwrap();
        assert_eq!(a.note, None);
        assert_eq!(serde_json::to_value(&a).unwrap(), serde_json::json!({ "choice": "Done" }));
        let op = crate::work::SessionIssuesOp::ProposalCancel { ask: "prp_1".into() };
        assert_eq!(serde_json::to_value(&op).unwrap(), serde_json::json!({ "op": "proposal_cancel", "ask": "prp_1" }));
        assert_eq!(agent_proposal_cancel("prj_1", "prp_1"), "/api/daemon/projects/prj_1/proposals/prp_1/cancel");
        // An older control's answer has no link and withdrew nothing.
        let old: MachineProposed =
            serde_json::from_value(serde_json::json!({ "ask": "prp_1", "room": "r", "seq": 3 })).unwrap();
        assert_eq!((old.link, old.withdrew), (None, vec![]));
    }

    #[test]
    fn an_ask_message_names_what_it_asks_of() {
        assert_eq!(ask_via("repo"), "ask:repo");
        assert_eq!(ask_of("ask:repo"), Some("repo"));
        assert_eq!(ask_of(&ask_via("ses_ab")), Some("ses_ab"));
        assert_eq!(ask_of(&ask_via("prp_ab")), Some("prp_ab"));
        for not in ["system", "session:ses_ab", "ask:", "ask:box"] {
            assert_eq!(ask_of(not), None, "{not}");
        }
    }
}
