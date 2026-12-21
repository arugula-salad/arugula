//! A hosted session's MCP (aru-115, amended): the tools a session's agent
//! has for its project's native issues and Docs (aru-118), on a listener of
//! their own.
//!
//! A session's agent runs as one of the box's session users, behind the
//! firewall that keeps it off the daemon's ports (`work::firewall`), and
//! gets none of `/mcp`'s tools: those start and drive panes as the daemon.
//! What it gets instead is this: a loopback listener that serves only
//! [`READ`], [`COMMENT`], [`CREATE`], [`CREATE_DOC`], [`FILL_DOC`] and
//! [`READ_DOC`], [`READ_THREAD`] and [`POST_THREAD`] (Arugula #1276) and
//! [`BOARD_READ`] (Arugula #1381), each a
//! call to control's `POST /api/hosted/work/session/issues` for the agent's
//! session, and [`WATCH`]
//! (Arugula #1035), its `POST /api/hosted/work/session/watch`.
//!
//! - **Who is calling is the socket's owner, not a secret.** The listener
//!   finds the uid that owns the client end of the connection
//!   (`/proc/net/tcp`), and the session that user runs in the ledger
//!   (`crate::work::sessions`). A token would sit on the command line of
//!   the agent's `sudo env -i …`, which the box's other users can read, and
//!   they are other sessions, asked by other people. A caller that is no
//!   session's user (the run user, the daemon's) is refused.
//! - **The session is the authority, not this listener.** Control checks
//!   the session is this box's and live, takes the project from it, and
//!   acts as its asker: here the session id is all that is sent, with an
//!   issue's number or a Doc's id in the project, never a project.
//! - **Not `/mcp`.** The main server keeps refusing a session's agent (its
//!   port is fenced, and its block token isn't given out); this one has no
//!   other tools to add to by accident.
//!
//! It starts only on a box that takes sessions, and its address is
//! [`url`].

use std::{
    net::{SocketAddr, SocketAddrV4},
    sync::Arc,
};

use arugula_control_wire::{
    chat::MAX_FILES,
    events::{READ_LIMIT_MAX, page_text, read_types},
    project_docs::{DocView, DocWrite, NewDoc, NewSection},
    quote::quoted,
    sessions::{PROPOSAL_CLOSE_MAX, PROPOSAL_PROMPT_MAX, PROPOSAL_WHY_MAX, Proposal},
    watch::{
        EventTarget, TARGET_TYPES, WatchState, WatchTarget, Watcher, event_target, event_types, expires_ms,
        until_word_parse,
    },
    work::{
        SESSION_FILE_MAX, SessionIssuesAsk, SessionIssuesGiven, SessionIssuesOp, SessionWatchAsk, SessionWatchGiven,
        SessionWatchOp, WORK_SESSION_FILE, WORK_SESSION_ISSUES, WORK_SESSION_WATCH,
    },
};
use axum::{
    Json, Router,
    extract::{ConnectInfo, Request, State},
    http::StatusCode,
    middleware::{self, Next},
    response::{IntoResponse, Response},
};
use base64::Engine as _;
use rmcp::{
    ErrorData as McpError, RoleServer, ServerHandler,
    handler::server::common::schema_for_type,
    model::{
        CacheScope, CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
        ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool, ToolAnnotations,
    },
    service::RequestContext,
    transport::streamable_http_server::{
        StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
    },
};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use tracing::{info, warn};

use crate::agent::hosted::AsUser;
use crate::mcp::{
    session::{
        ASK_APPROVAL, BOARD_READ, COMMENT, CREATE, CREATE_DOC, FILL_DOC, POST_THREAD, READ, READ_DOC, READ_THREAD,
        WATCH,
    },
    tools::{Out, done, parse},
};
use crate::server::App;

/// Said in place of an issue's comments when chat is off for the asker.
const COMMENTS_IN_CHAT: &str =
    "its comments are in chat, which is off for the person who asked you, so they aren't shown";

const INSTRUCTIONS: &str = "You are an agent session of an Arugula project. read_session_issues lists the project's own (native) issues, or reads one with its timeline and newest comments; comment_session_issue comments on one (mention a person by @login when you need them to decide or answer: a comment that names nobody reaches no one's inbox); create_session_issue opens one and returns its link. create_session_doc makes a Doc in the project (a title and its sections, each a heading and its markdown, or an intent for later) and returns its link; fill_session_doc writes a section of a Doc you made, or adds one; read_project_doc lists the project's Docs or reads one. read_session_thread reads a room (staff, the asker's own room with their agents, or one of the project's: a board's thread, a channel), and post_session_thread posts there as the asker's agent, with files from your checkout if you give their paths (a screenshot shows in the room): a board's lead hears a post on its board's thread, and the asker is told of one in their staff room. board_read lists the project's boards, each with its lead and progress, or reads one (by brd_ id or title) with its lead, its rows and who is working each: read it to find who leads a board, never guess. ask_approval asks the person who asked you to approve something only they may do: start an agent session on an issue, or stop sessions. It puts a card with Approve and Deny in their staff room and on their phone; you never do it yourself, and chat never approves it. Their answer comes as your next prompt, with no watch. When someone asks for a native Doc, make one with create_session_doc and post its link. They act with the rights of the person who asked you, in this project only, and a comment, issue or Doc you make is this session's own; an issue is its number, #N, and a Doc its id, pdc_ and 32 hex digits. watch wakes this session later, when a PR merges or its checks get somewhere, another session settles, a thread gets a reply, or a run or deploy ends: create one, end your turn, and Arugula sends you what happened as your next prompt, once.";

#[derive(Deserialize, JsonSchema)]
pub struct ReadArgs {
    /// An issue to read, as #N or N: it, its timeline and its newest
    /// comments. Without it: a list of the project's issues, newest first.
    #[serde(default)]
    pub issue: Option<String>,
    /// For a list: open (the default), closed or all.
    #[serde(default)]
    pub state: Option<String>,
    /// For a list: issues with each of these labels.
    #[serde(default)]
    pub labels: Vec<String>,
    /// For a list: words in the title or body (dep*: a word starting with dep).
    #[serde(default)]
    pub q: Option<String>,
    /// For a list: at most this many (default 50, at most 200).
    #[serde(default)]
    pub limit: Option<u32>,
    /// For a list: issues numbered below this, the next page.
    #[serde(default)]
    pub before: Option<u64>,
}

#[derive(Deserialize, JsonSchema)]
pub struct CommentArgs {
    /// The issue, as #N or N.
    pub issue: String,
    /// The comment, in markdown.
    pub text: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct CreateArgs {
    /// The issue's title: one line, at most 256 characters.
    pub title: String,
    /// Its body, in markdown (at most 64 KB).
    #[serde(default)]
    pub body: String,
    /// Labels, each one the project's issues already have (a label that isn't is refused, with the ones there are).
    #[serde(default)]
    pub labels: Vec<String>,
}

/// One section of a new Doc.
#[derive(Deserialize, JsonSchema)]
pub struct DocSection {
    /// The section's heading.
    pub heading: String,
    /// One line on what it will hold, shown while it's pending.
    #[serde(default)]
    pub intent: String,
    /// Its body now, in Markdown (at most 64 KB): headings, lists, tables, ```chart and ```svg fences, as a Doc's. Leave it out to fill it later with fill_session_doc.
    #[serde(default)]
    pub markdown: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct CreateDocArgs {
    /// The Doc's title: one line.
    pub title: String,
    /// Every section, in order (at most 40; the Doc at most 1 MiB).
    #[serde(default)]
    pub sections: Vec<DocSection>,
}

#[derive(Deserialize, JsonSchema)]
pub struct FillDocArgs {
    /// The Doc's id (pdc_...), one this session made.
    pub doc: String,
    /// The section's id (s1, s2, ...): its body is replaced. Leave it out, and give heading, to add a section at the end.
    #[serde(default)]
    pub section: Option<String>,
    /// A new section's heading, or a new heading for the section.
    #[serde(default)]
    pub heading: Option<String>,
    /// The section's body, in Markdown (at most 64 KB).
    #[serde(default)]
    pub markdown: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct ReadThreadArgs {
    /// staff (the asker's own room with their agents, in this project), or a
    /// room of this project by its id: a board's thread, an issue's, a
    /// channel.
    pub room: String,
    /// The replies under this message (its seq) instead of the room; a
    /// reply's seq, as a chat.reply or chat.posted event names it, reads
    /// the thread it's in.
    #[serde(default)]
    pub thread: Option<i64>,
    /// Messages after this seq, oldest first (a previous read's next_after).
    /// Without it: the newest page.
    #[serde(default)]
    pub after: Option<i64>,
    /// At most this many (default 50, at most 200).
    #[serde(default)]
    pub limit: Option<u32>,
}

#[derive(Deserialize, JsonSchema)]
pub struct PostThreadArgs {
    /// staff, or a room of this project by its id, as read_session_thread
    /// takes.
    pub room: String,
    /// The message, in markdown; @login mentions a person. May be empty
    /// when it carries files.
    #[serde(default)]
    pub text: String,
    /// Reply in the thread of this message (its seq).
    #[serde(default)]
    pub parent: Option<i64>,
    /// A short word a watcher can wake on, like `pr_ready` or `blocked`:
    /// lowercase letters, digits, `_` and `-`, starting with a letter, at
    /// most 40 characters.
    #[serde(default)]
    pub signal: Option<String>,
    /// Files to attach (a screenshot, a log): paths in your checkout,
    /// relative to it, each up to 10 MB, at most 10. Pictures show in the
    /// room; the rest as file cards.
    #[serde(default)]
    pub files: Vec<String>,
}

/// What a hosted `post_thread` asks control once its files are kept
/// (`ids`): a signal is checked as the machine's `post_thread` checks it,
/// before anything is sent.
fn post_op(a: PostThreadArgs, ids: Vec<String>) -> Result<SessionIssuesOp, String> {
    post_check(&a)?;
    Ok(SessionIssuesOp::ThreadPost { room: a.room, text: a.text, parent: a.parent, signal: a.signal, files: ids })
}

/// What's refused before a file is read or anything sent.
fn post_check(a: &PostThreadArgs) -> Result<(), String> {
    if a.text.trim().is_empty() && a.files.is_empty() {
        return Err("say something, or attach files".into());
    }
    if a.files.len() > MAX_FILES {
        return Err(format!("a message carries at most {MAX_FILES} files"));
    }
    if let Some(s) = &a.signal {
        arugula_control_wire::chat::signal_check(s)?;
    }
    Ok(())
}

/// `args` run as the session's user `as_` (Arugula #1932): sudo's `-u`, so
/// a session gets only what its own user may read, never another session's
/// files or the daemon's.
fn as_user(as_: &AsUser, args: &[&str]) -> Vec<String> {
    [AsUser::sudo().as_str(), "-n", "-u", &as_.user, "--"].iter().chain(args).map(|w| (*w).to_owned()).collect()
}

/// Where `path` points from the session's `checkout`: a relative path is
/// the checkout's. Nothing is resolved yet.
fn joined(checkout: &str, path: &str) -> Result<String, String> {
    let path = path.trim();
    if path.is_empty() {
        return Err("a file's path is empty".into());
    }
    Ok(match path.starts_with('/') {
        true => path.to_owned(),
        false => format!("{}/{path}", checkout.trim_end_matches('/')),
    })
}

/// Whether `resolved`, a path with every link followed, is inside the
/// checkout (`root`, resolved the same way).
fn inside(root: &str, resolved: &str) -> bool {
    let root = root.trim_end_matches('/');
    resolved.strip_prefix(root).is_some_and(|rest| rest.starts_with('/'))
}

/// Runs `args` as the session's user: its output, or why not, with `path`.
async fn run_as(as_: &AsUser, args: &[&str], path: &str) -> Result<Vec<u8>, String> {
    let cmd = as_user(as_, args);
    let out = tokio::process::Command::new(&cmd[0])
        .args(&cmd[1..])
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|e| format!("{path}: couldn't read it: {e}"))?;
    if !out.status.success() {
        let said = String::from_utf8_lossy(&out.stderr);
        let said = said.trim().rsplit(": ").next().filter(|s| !s.is_empty()).unwrap_or("couldn't read it");
        return Err(format!("{path}: {said}"));
    }
    Ok(out.stdout)
}

/// One file, read as the session's user (Arugula #1932): its name and
/// bytes. Its links are followed first, as that user: a file outside the
/// session's checkout (a link to another session's file, `..`, an absolute
/// path elsewhere) is refused, and so is one over [`SESSION_FILE_MAX`],
/// before a byte of it is read. Each path goes after `--`, so one that
/// starts with `-` is never an option.
async fn read_as(as_: &AsUser, checkout: &str, path: &str) -> Result<(String, Vec<u8>), String> {
    let full = joined(checkout, path)?;
    let resolved = run_as(as_, &["realpath", "-e", "--", checkout, &full], path).await?;
    let resolved = String::from_utf8_lossy(&resolved);
    let [root, file] = resolved.lines().collect::<Vec<_>>()[..] else {
        return Err(format!("{path}: couldn't resolve it"));
    };
    if !inside(root, file) {
        return Err(format!("{path} is outside your checkout: attach a file from your checkout"));
    }
    let size = run_as(as_, &["stat", "-L", "-c", "%s", "--", file], path).await?;
    let size: u64 = String::from_utf8_lossy(&size).trim().parse().map_err(|_| format!("{path}: no size"))?;
    if size > SESSION_FILE_MAX as u64 {
        return Err(format!("{path} is {size} bytes: a file a session posts is at most {SESSION_FILE_MAX}"));
    }
    let most = (SESSION_FILE_MAX + 1).to_string();
    let bytes = run_as(as_, &["head", "-c", &most, "--", file], path).await?;
    if bytes.len() > SESSION_FILE_MAX {
        return Err(format!("{path} grew past {SESSION_FILE_MAX} bytes as it was read"));
    }
    if bytes.is_empty() {
        return Err(format!("{path} is empty"));
    }
    let name = file.rsplit('/').next().unwrap_or(file).to_owned();
    Ok((name, bytes))
}

#[derive(Deserialize, JsonSchema)]
pub struct BoardReadArgs {
    /// The board: its id (brd_…), or an open board's exact title. Without
    /// it: the project's boards, each with its lead and progress.
    #[serde(default)]
    pub board: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct AskApprovalArgs {
    /// start (an agent session on an issue) or close (stop sessions).
    pub action: String,
    /// start: the issue, as #N or N.
    #[serde(default)]
    pub issue: Option<String>,
    /// start: what the new session is told, at most 4000 characters.
    /// Without it: to work on the issue.
    #[serde(default)]
    pub prompt: Option<String>,
    /// start: the repo it works in, owner/name, when the project has several.
    #[serde(default)]
    pub repo: Option<String>,
    /// close: the sessions to stop (ses_…), at most 10.
    #[serde(default)]
    pub sessions: Vec<String>,
    /// Why, in a line or two (at most 500 characters): the card shows it.
    pub why: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct ReadDocArgs {
    /// The Doc's id (pdc_...). Without it: a list of the project's Docs.
    #[serde(default)]
    pub doc: Option<String>,
}

/// One id, or several.
#[derive(Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Ids {
    One(String),
    Many(Vec<String>),
}

#[derive(Deserialize, JsonSchema)]
pub struct WatchArgs {
    /// create (the default), list, cancel, types (the event types event
    /// takes), or events (this project's event log).
    #[serde(default)]
    pub kind: Option<String>,
    /// create: a pull request, OWNER/REPO#N or its link, or several.
    #[serde(default)]
    pub pr: Option<Ids>,
    /// create, with pr: merged (the default), closed, checks_done,
    /// checks_failed (a merge-group run's failure counts for a queued PR),
    /// dequeued (left the merge queue without merging) or ready.
    #[serde(default)]
    pub until: Option<String>,
    /// create: another agent session (ses_…), or several: until it settles.
    #[serde(default)]
    pub agent_session: Option<Ids>,
    /// create: a run (run_…) or a deploy (dep_…), or several: until it ends.
    #[serde(default)]
    pub run: Option<Ids>,
    /// create: a chat room's id: until a reply in it that you didn't write.
    #[serde(default)]
    pub room: Option<String>,
    /// create, with room: only under this thread (its root message's number).
    #[serde(default)]
    pub parent: Option<i64>,
    /// create, with room: only a reply by this person (login or name).
    #[serde(default)]
    pub from: Option<String>,
    /// create: an event type (kind types lists them): fires when an event
    /// of it happens that has every match field given.
    #[serde(default)]
    pub event: Option<String>,
    /// create, with event: field and value pairs the event must have, from
    /// the type's match fields ({"issue": "#12"}, this project's #12).
    #[serde(default, rename = "match")]
    pub matches: Option<serde_json::Map<String, Value>>,
    /// create: why you watch, at most 200 characters: it comes back when the
    /// watch fires or expires.
    #[serde(default)]
    pub note: Option<String>,
    /// create: how long before it ends without firing: 30m, 6h, 3d. Default
    /// 24h, at most 7d.
    #[serde(default)]
    pub expires: Option<String>,
    /// cancel: the watch's id (wch_…).
    #[serde(default)]
    pub id: Option<String>,
    /// cancel: all of this session's watches.
    #[serde(default)]
    pub all: bool,
    /// events: those numbered after this: 0 for the oldest kept, or the
    /// last read's next_after.
    #[serde(default)]
    pub after: u64,
    /// events: only these types (kind types lists them), or one.
    #[serde(default)]
    pub types: Option<Ids>,
    /// events: at most this many (default 50, at most 200).
    #[serde(default)]
    pub limit: Option<u32>,
}

/// What `watch create` asks for, from its arguments: its targets and its
/// event target, checked as the machine's `watch` checks them.
fn watch_create(a: WatchArgs) -> Result<SessionWatchOp, String> {
    let targets = watch_targets(&a)?;
    // The session's project is control's to say, here as everywhere.
    if a.matches.as_ref().is_some_and(|m| m.contains_key("project")) {
        return Err("match project: a session watches its own project's events, and #N is its issue".into());
    }
    let EventTarget { event, matches, note } = event_target(Watcher::HostedSession, a.event, a.matches, a.note)?;
    if targets.is_empty() && event.is_none() {
        return Err("watch create needs something to watch: pr, agent_session, run, room or event".into());
    }
    let expires_in_ms = a.expires.as_deref().map(expires_ms).transpose()?;
    Ok(SessionWatchOp::Create { targets, expires_in_ms, event, matches, note })
}

/// What `watch` asks control for, from its arguments: every kind but
/// types, which is the session's own to answer.
fn watch_op(a: WatchArgs) -> Result<SessionWatchOp, String> {
    let kind = a.kind.clone().unwrap_or_default();
    Ok(match kind.trim() {
        "" | "create" => watch_create(a)?,
        "list" => SessionWatchOp::List,
        "cancel" => {
            let id = a.id.as_deref().map(str::trim).filter(|i| !i.is_empty()).map(str::to_owned);
            if id.is_none() && !a.all {
                return Err("cancel needs an id (wch_…), or all".into());
            }
            SessionWatchOp::Cancel { id, all: a.all }
        }
        "events" => {
            let types = match &a.types {
                None => vec![],
                Some(Ids::One(t)) => read_types([t.as_str()])?,
                Some(Ids::Many(ts)) => read_types(ts.iter().map(String::as_str))?,
            };
            SessionWatchOp::Events { after: a.after, types, limit: a.limit.map(|l| l.clamp(1, READ_LIMIT_MAX)) }
        }
        k => return Err(format!("watch kind {k}: create, list, cancel, types or events")),
    })
}

/// What `watch create` waits for besides an event, from its arguments.
fn watch_targets(a: &WatchArgs) -> Result<Vec<WatchTarget>, String> {
    let until = until_word_parse(a.until.as_deref())?;
    let ids = |i: &Option<Ids>| match i {
        None => vec![],
        Some(Ids::One(s)) => vec![s.trim().to_owned()],
        Some(Ids::Many(v)) => v.iter().map(|s| s.trim().to_owned()).collect(),
    };
    let mut out = vec![];
    for p in ids(&a.pr) {
        let r = arugulad_base::forge_wait::PrRef::parse(&p)
            .filter(|r| r.host == "github.com")
            .ok_or_else(|| format!("pr {p}: OWNER/REPO#N, or its link on github.com"))?;
        out.push(WatchTarget::Pr { repo: r.repo, number: r.number, until, head: None });
    }
    for id in ids(&a.agent_session) {
        if !id.starts_with("ses_") {
            return Err(format!("agent_session {id}: an agent session's id, ses_…"));
        }
        out.push(WatchTarget::Session { id });
    }
    for id in ids(&a.run) {
        if !id.starts_with("run_") && !id.starts_with("dep_") {
            return Err(format!("run {id}: a run's id (run_…) or a deploy's (dep_…)"));
        }
        out.push(WatchTarget::Run { id });
    }
    match a.room.as_deref().map(str::trim).filter(|r| !r.is_empty()) {
        Some(room) => out.push(WatchTarget::Thread { room: room.to_owned(), parent: a.parent, from: a.from.clone() }),
        None if a.parent.is_some() || a.from.is_some() => return Err("parent and from go with a room".into()),
        None => {}
    }
    Ok(out)
}

pub(crate) fn tools() -> Vec<Tool> {
    let read = ToolAnnotations::with_title("Read the project's issues").read_only(true).open_world(false);
    let comment =
        ToolAnnotations::with_title("Comment on an issue").read_only(false).destructive(false).open_world(false);
    let create = ToolAnnotations::with_title("Open an issue").read_only(false).destructive(false).open_world(false);
    let create_doc = ToolAnnotations::with_title("Make a Doc").read_only(false).destructive(false).open_world(false);
    let fill_doc =
        ToolAnnotations::with_title("Write a section of a Doc").read_only(false).destructive(false).open_world(false);
    let read_doc = ToolAnnotations::with_title("Read the project's Docs").read_only(true).open_world(false);
    let read_thread = ToolAnnotations::with_title("Read a room").read_only(true).open_world(false);
    let post_thread =
        ToolAnnotations::with_title("Post in a room").read_only(false).destructive(false).open_world(false);
    let board_read = ToolAnnotations::with_title("Read the project's boards").read_only(true).open_world(false);
    let ask_approval =
        ToolAnnotations::with_title("Ask for approval").read_only(false).destructive(false).open_world(false);
    let watch = ToolAnnotations::with_title("Watch for something to happen")
        .read_only(false)
        .destructive(false)
        .open_world(true);
    vec![
        Tool::new(
            READ,
            "List this project's own (native) issues in Arugula, newest first, or read one (issue: #N) with its timeline and newest comments. Only this project's.",
            schema_for_type::<ReadArgs>(),
        )
        .with_title("Read the project's issues")
        .with_annotations(read),
        Tool::new(
            COMMENT,
            "Comment on one of this project's issues (issue: #N). It lands at once as this agent session's own comment, with the rights of the person who asked you. You can't edit, label or close issues.",
            schema_for_type::<CommentArgs>(),
        )
        .with_title("Comment on an issue")
        .with_annotations(comment),
        Tool::new(
            CREATE,
            "Open a new issue in this project (title, a markdown body, labels the project already uses). It is this agent session's own issue, made with the rights of the person who asked you; nobody is assigned or notified. Returns its number and link, to post.",
            schema_for_type::<CreateArgs>(),
        )
        .with_title("Open an issue")
        .with_annotations(create),
        Tool::new(
            CREATE_DOC,
            "Make a Doc in this project, a report, plan or write-up that its members read on Arugula's page: a title and every section in order, each a heading with its markdown, or an intent to fill later. It is this agent session's own Doc, made with the rights of the person who asked you. Returns its id, its sections' ids and its link, to post.",
            schema_for_type::<CreateDocArgs>(),
        )
        .with_title("Make a Doc")
        .with_annotations(create_doc),
        Tool::new(
            FILL_DOC,
            "Write one section of a Doc this session made (doc: pdc_..., section: s1, s2, ..., markdown): filling a section again replaces it. With no section and a heading, add a section at the end. You can't write other people's Docs, or delete one.",
            schema_for_type::<FillDocArgs>(),
        )
        .with_title("Write a section of a Doc")
        .with_annotations(fill_doc),
        Tool::new(
            READ_DOC,
            "List this project's Docs, the latest changed first, or read one (doc: pdc_...) as markdown. Only this project's.",
            schema_for_type::<ReadDocArgs>(),
        )
        .with_title("Read the project's Docs")
        .with_annotations(read_doc),
        Tool::new(
            READ_THREAD,
            "Read a room in this project as the person who asked you may: staff (their own room with their agents, made the first time) or a room's id (a board's thread, an issue's, a channel). Oldest first after a seq (after), or the newest page; thread reads the replies under one message (a reply's seq reads its thread). Returns the messages (seq, who, text) and next_after.",
            schema_for_type::<ReadThreadArgs>(),
        )
        .with_title("Read a room")
        .with_annotations(read_thread),
        Tool::new(
            POST_THREAD,
            "Post in a room read_session_thread reads (staff, or a room of this project), as the asker's agent, labelled with this session: parent replies in a thread; signal (like pr_ready) is what a watch on chat.reply matches; files attaches files from your checkout (paths relative to it, 10 MB each, at most 10), so a screenshot shows in the room. It reaches whom an agent's post there reaches: the asker, in their staff room; a board's lead, on its board's thread; an issue's lead, on its issue's thread; a person named by @login. Returns its seq.",
            schema_for_type::<PostThreadArgs>(),
        )
        .with_title("Post in a room")
        .with_annotations(post_thread),
        Tool::new(
            BOARD_READ,
            "Read this project's boards as the person who asked you may. Without board: each board's title, id, progress and the session that leads it (its lead hears a post on the board's thread). With board (brd_…, or an open board's exact title): that board as text, its goal and lead, then its rows by lane, each with its item, its note and who works it (the session that holds it, agent sessions and blocks on it). Only this project's; you can't change a board.",
            schema_for_type::<BoardReadArgs>(),
        )
        .with_title("Read the project's boards")
        .with_annotations(board_read),
        Tool::new(
            ASK_APPROVAL,
            "Ask the person who asked you to approve something only they may do: start an agent session on one of this project's issues (action start: issue #N, prompt, repo), or stop sessions of this project (action close: sessions, ses_…). Say why. It puts a card with Approve and Deny in their staff room and under Needs you, and pushes it to their phone; Approve does it as them, Deny drops it. You never do it yourself, and nothing said in chat approves it. Returns the card's id (prp_…). Their answer comes as your next prompt, no watch needed: end your turn or go on with other work.",
            schema_for_type::<AskApprovalArgs>(),
        )
        .with_title("Ask for approval")
        .with_annotations(ask_approval),
        Tool::new(
            WATCH,
            "Wake this session later, when something happens, without polling or holding your turn open: create a watch (kind create), then end your turn; what happened (ids and states only) comes as your next prompt, from Arugula, once. Targets, any of which fires it: pr (OWNER/REPO#N, in a repo linked to Arugula's GitHub App) until merged, closed, checks_done, checks_failed (a merge-group run's failure counts for a queued PR), dequeued (left the merge queue without merging) or ready; agent_session (another ses_) until it settles; run (run_ or dep_) until it ends; room (a chat room's id, with parent for one thread and from for one person) until a reply you didn't write; event (a type from kind types, like issue.closed) with match (some of the type's match fields, like {\"issue\": \"#12\"}, this project's #12). note (any target: why you watch, at most 200 characters) comes back when it fires or expires. It expires after 24 hours unless you say (expires, at most 7d), and then you're told it ended without firing. If it has happened already, create says so and makes none. kind list shows this session's watches; kind cancel takes one by id, or all; kind types lists the event types and their match fields; kind events reads this project's event log after a number (after), as you could watch it, and says where to read on.",
            schema_for_type::<WatchArgs>(),
        )
        .with_title("Watch for something to happen")
        .with_annotations(watch),
    ]
}

/// `#12` or `12`.
fn number(s: &str) -> Result<u64, String> {
    s.trim().trim_start_matches('#').parse().map_err(|_| format!("an issue is #N, not {s:?}"))
}

#[derive(Clone)]
struct Server {
    app: Arc<App>,
}

/// The session whose agent is calling, found by its socket.
#[derive(Clone)]
struct Caller(String);

impl Server {
    /// `watch`: make, list or cancel this session's watches, list the
    /// event types, or read the project's event log.
    async fn watch(&self, session: &str, args: Value) -> Out {
        let a: WatchArgs = parse(args)?;
        // A hosted session's box has joined: every cloud type is
        // watchable, and no machine's own.
        if a.kind.as_deref().map(str::trim) == Some("types") {
            let text = format!("{}\n{TARGET_TYPES}", event_types(Watcher::HostedSession, true));
            return done(text.clone(), json!({ "types": text }));
        }
        let op = watch_op(a)?;
        let ask = SessionWatchAsk { session: session.to_owned(), op };
        let got: SessionWatchGiven = self
            .app
            .control
            .post_signed_for_agent(WORK_SESSION_WATCH, &ask)
            .await
            .map_err(|e| format!("asking Arugula cloud: {e:#}"))?;
        match got {
            SessionWatchGiven::Refused { why } => Err(why),
            SessionWatchGiven::Made { made } => {
                let text = match (made.state, &made.id) {
                    (WatchState::AlreadyMet, _) => {
                        format!("It has already happened: {}. No watch was made.", made.met.as_deref().unwrap_or("met"))
                    }
                    (_, Some(id)) => format!(
                        "Watch {id} is live. End your turn now: what happens comes as your next prompt, or word that it ended without firing."
                    ),
                    (_, None) => "Arugula cloud made no watch, and said nothing of why".into(),
                };
                done(text, made)
            }
            SessionWatchGiven::List { list } => {
                let lines: Vec<String> =
                    list.watches.iter().map(|w| format!("{}: {}", w.id, w.targets.join(" or "))).collect();
                let text = match lines.len() {
                    0 => "No live watches".to_owned(),
                    n => format!("{n} live watch{}:\n{}", if n == 1 { "" } else { "es" }, lines.join("\n")),
                };
                done(text, list)
            }
            SessionWatchGiven::Cancelled { cancelled } => {
                let text = match cancelled.cancelled.as_slice() {
                    [] => "No live watch of this session's was cancelled".to_owned(),
                    ids => format!("Cancelled {}", ids.join(", ")),
                };
                done(text, cancelled)
            }
            SessionWatchGiven::Events { page } => done(page_text(&page), page),
        }
    }

    async fn ask(&self, session: &str, op: SessionIssuesOp) -> Result<SessionIssuesGiven, String> {
        self.ask_at(WORK_SESSION_ISSUES, session, op).await
    }

    /// [`Server::ask`] at `path`: a file goes to [`WORK_SESSION_FILE`], the
    /// one route that takes one (Arugula #1932).
    async fn ask_at(&self, path: &str, session: &str, op: SessionIssuesOp) -> Result<SessionIssuesGiven, String> {
        let ask = SessionIssuesAsk { session: session.to_owned(), op };
        let got: SessionIssuesGiven = self
            .app
            .control
            .post_signed_for_agent(path, &ask)
            .await
            .map_err(|e| format!("asking Arugula cloud: {e:#}"))?;
        match got {
            SessionIssuesGiven::Refused { why } => Err(why),
            g => Ok(g),
        }
    }

    async fn read(&self, session: &str, args: Value) -> Out {
        let a: ReadArgs = parse(args)?;
        let Some(issue) = a.issue.as_deref().filter(|i| !i.trim().is_empty()) else {
            let query = arugula_control_wire::issues::IssueQuery {
                state: a.state,
                labels: (!a.labels.is_empty()).then(|| a.labels.join(",")),
                q: a.q,
                before: a.before,
                limit: a.limit,
                ..Default::default()
            };
            let SessionIssuesGiven::List { list } = self.ask(session, SessionIssuesOp::List { query }).await? else {
                return Err("control answered something else".into());
            };
            let issues = serde_json::to_value(&list.issues).map_err(|e| e.to_string())?;
            let text = list.issues.iter().map(|i| crate::mcp::issues::line(&json!(i))).collect::<Vec<_>>().join("\n");
            let summary = format!(
                "{} issue(s) in project {}{}",
                list.issues.len(),
                list.project,
                if list.more { " (more: before the last number)" } else { "" }
            );
            return done(summary, json!({ "issues": issues, "more": list.more, "text": text }));
        };
        let number = number(issue)?;
        let SessionIssuesGiven::Shown { issue, events, comments, more_comments, comments_in_chat } =
            self.ask(session, SessionIssuesOp::Show { number }).await?
        else {
            return Err("control answered something else".into());
        };
        let (issue, events, comments) = (json!(issue), json!(events), json!(comments));
        let events_v = events.as_array().cloned().unwrap_or_default();
        let comments_v = comments.as_array().cloned().unwrap_or_default();
        let mut text = crate::mcp::issues::text(&issue, &events_v, &comments_v);
        let summary = if comments_in_chat {
            text.push_str(&format!("\n{COMMENTS_IN_CHAT}\n"));
            format!(
                "Native issue {}: {} event(s); {COMMENTS_IN_CHAT}",
                crate::mcp::issues::line(&issue),
                events_v.len()
            )
        } else {
            format!(
                "Native issue {}: {} event(s), {} comment(s){}",
                crate::mcp::issues::line(&issue),
                events_v.len(),
                comments_v.len(),
                if more_comments { " (the newest)" } else { "" }
            )
        };
        done(
            summary,
            json!({ "issue": issue, "events": events, "comments": comments, "more_comments": more_comments,
                    "comments_in_chat": comments_in_chat, "text": text }),
        )
    }

    async fn comment(&self, session: &str, args: Value) -> Out {
        let a: CommentArgs = parse(args)?;
        let number = number(&a.issue)?;
        match self.ask(session, SessionIssuesOp::Comment { number, text: a.text }).await? {
            SessionIssuesGiven::Commented { seq } => {
                done(format!("Commented on #{number} (message {seq})"), json!({ "issue": number, "seq": seq }))
            }
            _ => Err("control answered something else".into()),
        }
    }

    async fn create(&self, session: &str, args: Value) -> Out {
        let a: CreateArgs = parse(args)?;
        let op = SessionIssuesOp::Create { title: a.title, body: a.body, labels: a.labels };
        match self.ask(session, op).await? {
            SessionIssuesGiven::Created { issue, url } => done(
                format!("Opened #{}: {} ({url})", issue.number, issue.title),
                json!({ "issue": issue.number, "id": issue.id, "url": url }),
            ),
            _ => Err("control answered something else".into()),
        }
    }

    async fn create_doc(&self, session: &str, args: Value) -> Out {
        let a: CreateDocArgs = parse(args)?;
        let sections = a
            .sections
            .into_iter()
            .map(|s| NewSection { heading: s.heading, intent: s.intent, markdown: s.markdown })
            .collect();
        let doc =
            NewDoc { title: a.title, sections, layout: None, moved_from: None, session: None, conversation: None };
        let (view, url) = self.doc(session, SessionIssuesOp::DocCreate { doc }).await?;
        doc_done("Made", &view, &url)
    }

    async fn fill_doc(&self, session: &str, args: Value) -> Out {
        let a: FillDocArgs = parse(args)?;
        let write = DocWrite { section: a.section, heading: a.heading, markdown: a.markdown, ..Default::default() };
        let (view, url) = self.doc(session, SessionIssuesOp::DocWrite { id: a.doc, write }).await?;
        doc_done("Wrote", &view, &url)
    }

    async fn read_doc(&self, session: &str, args: Value) -> Out {
        let a: ReadDocArgs = parse(args)?;
        if let Some(id) = a.doc.filter(|d| !d.trim().is_empty()) {
            let (view, url) = self.doc(session, SessionIssuesOp::DocRead { id: Some(id) }).await?;
            let text = doc_text(&view);
            let sections = json!(view.sections);
            return done(
                format!("Doc {} ({} sections), {url}", view.doc.title, view.sections.len()),
                json!({ "doc": view.doc.id, "title": view.doc.title, "url": url, "writer": view.writer, "sections": sections, "text": text }),
            );
        }
        let SessionIssuesGiven::Docs { list } = self.ask(session, SessionIssuesOp::DocRead { id: None }).await? else {
            return Err("control answered something else".into());
        };
        let text = list
            .docs
            .iter()
            .map(|d| format!("{} {} ({} of {} sections written)", d.id, d.title, d.written, d.sections))
            .collect::<Vec<_>>()
            .join("\n");
        done(
            format!("{} Doc(s) in project {}", list.docs.len(), list.project),
            json!({ "docs": json!(list.docs), "text": text }),
        )
    }

    async fn read_thread(&self, session: &str, args: Value) -> Out {
        let a: ReadThreadArgs = parse(args)?;
        let op = SessionIssuesOp::ThreadRead { room: a.room, thread: a.thread, after: a.after, limit: a.limit };
        let SessionIssuesGiven::Thread { room, messages, next_after } = self.ask(session, op).await? else {
            return Err("control answered something else".into());
        };
        let text = messages.iter().map(message_line).collect::<Vec<_>>().join("\n");
        let after = next_after.map_or(String::new(), |n| format!(", next_after {n}"));
        done(
            format!("{} message(s) in room {room}{after}", messages.len()),
            json!({ "room": room, "messages": messages, "next_after": next_after, "text": text, "session": session }),
        )
    }

    async fn post_thread(&self, session: &str, args: Value) -> Out {
        let a: PostThreadArgs = parse(args)?;
        post_check(&a)?;
        let mut ids = vec![];
        if !a.files.is_empty() {
            // Read as the session's own user, from its ledger (Arugula #1932).
            let state = self.app.control.state_dir();
            let ledger = crate::work::sessions::live(state)
                .into_iter()
                .find(|l| l.session == session)
                .ok_or("this session isn't live on this box")?;
            for path in &a.files {
                let (name, bytes) = read_as(&ledger.user, &ledger.checkout, path).await?;
                let data = base64::engine::general_purpose::STANDARD.encode(&bytes);
                let op = SessionIssuesOp::ThreadFile { room: a.room.clone(), name, data };
                match self.ask_at(WORK_SESSION_FILE, session, op).await.map_err(|e| format!("{path}: {e}"))? {
                    SessionIssuesGiven::FileKept { id, .. } => ids.push(id),
                    _ => return Err("control answered something else".into()),
                }
            }
        }
        let n = ids.len();
        match self.ask(session, post_op(a, ids)?).await? {
            SessionIssuesGiven::Posted { room, seq } => {
                let with = if n == 0 { String::new() } else { format!(", with {n} file(s)") };
                done(
                    format!("Posted in room {room} (message {seq}){with}"),
                    json!({ "room": room, "seq": seq, "session": session, "files": n }),
                )
            }
            _ => Err("control answered something else".into()),
        }
    }

    async fn board_read(&self, session: &str, args: Value) -> Out {
        let a: BoardReadArgs = parse(args)?;
        let board = a.board.map(|b| b.trim().to_owned()).filter(|b| !b.is_empty());
        match self.ask(session, SessionIssuesOp::BoardRead { board }).await? {
            SessionIssuesGiven::Boards { list } => {
                let text = list.boards.iter().map(board_line).collect::<Vec<_>>().join("\n");
                let summary = match list.boards.len() {
                    0 => format!("Project {} has no boards", list.project),
                    n => format!("{n} board(s) in project {}; board_read with board reads one:\n{text}", list.project),
                };
                done(summary, json!({ "project": list.project, "boards": list.boards, "text": text }))
            }
            SessionIssuesGiven::Board { view } => {
                let text = arugula_control_wire::boards::text(&view);
                let lead = view.board.lead.as_ref().map(lead_label);
                done(
                    format!("{}\n{text}", board_line(&view.board)),
                    json!({ "board": view.board.id, "title": view.board.title, "lead": lead, "text": text }),
                )
            }
            _ => Err("control answered something else".into()),
        }
    }

    async fn ask_approval(&self, session: &str, args: Value) -> Out {
        machine_fields(&args)?;
        let proposal = proposal(parse(args)?)?;
        match self.ask(session, SessionIssuesOp::Propose { proposal }).await? {
            SessionIssuesGiven::Proposed { ask, room, seq } => done(
                format!(
                    "Asked for approval: card {ask} (message {seq} in room {room}). Their answer comes as your next prompt, no watch needed: end your turn or go on with other work."
                ),
                json!({ "ask": ask, "room": room, "seq": seq }),
            ),
            _ => Err("control answered something else".into()),
        }
    }

    async fn doc(&self, session: &str, op: SessionIssuesOp) -> Result<(DocView, String), String> {
        match self.ask(session, op).await? {
            SessionIssuesGiven::Doc { view, url } => Ok((view, url)),
            _ => Err("control answered something else".into()),
        }
    }
}

/// Arugula #1586: a machine's agent's card fields, not a session's: refused
/// here, not dropped, so no one thinks the card says them.
fn machine_fields(args: &Value) -> Result<(), String> {
    match ["agent", "board", "doc"].into_iter().find(|f| args.get(f).is_some_and(|v| !v.is_null())) {
        Some(f) => Err(format!(
            "{f} is for an agent on a machine (action task, or start with agent): a hosted session's start starts a hosted session on the pool"
        )),
        None => Ok(()),
    }
}

/// What `ask_approval` proposes, from its arguments, checked here as
/// control checks them again.
fn proposal(a: AskApprovalArgs) -> Result<Proposal, String> {
    let why = a.why.trim().to_owned();
    if why.is_empty() {
        return Err("say why: the card shows it".into());
    }
    if why.chars().count() > PROPOSAL_WHY_MAX {
        return Err(format!("why: at most {PROPOSAL_WHY_MAX} characters"));
    }
    let trimmed = |o: Option<String>| o.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
    match a.action.trim() {
        "start" => {
            if !a.sessions.is_empty() {
                return Err("sessions go with close".into());
            }
            let number = number(a.issue.as_deref().ok_or("start needs issue: #N")?)?;
            let prompt = trimmed(a.prompt);
            if prompt.as_ref().is_some_and(|p| p.chars().count() > PROPOSAL_PROMPT_MAX) {
                return Err(format!("prompt: at most {PROPOSAL_PROMPT_MAX} characters"));
            }
            Ok(Proposal::Start { number, item: None, prompt, repo: trimmed(a.repo), agent: None, why })
        }
        "close" => {
            if a.issue.is_some() || a.prompt.is_some() || a.repo.is_some() {
                return Err("issue, prompt and repo go with start".into());
            }
            let mut sessions: Vec<String> = a.sessions.iter().map(|s| s.trim().to_owned()).collect();
            sessions.dedup();
            match sessions.iter().find(|s| !s.starts_with("ses_")) {
                Some(s) => return Err(format!("sessions: {s:?} isn't an agent session's id, ses_…")),
                None if sessions.is_empty() => return Err("close needs sessions: ses_…".into()),
                None if sessions.len() > PROPOSAL_CLOSE_MAX => {
                    return Err(format!("at most {PROPOSAL_CLOSE_MAX} sessions on one card"));
                }
                None => {}
            }
            Ok(Proposal::Close { sessions, blocks: vec![], why })
        }
        "task" => Err("task is for an agent on a machine: a hosted session starts agents on issues (start)".into()),
        a => Err(format!("action {a}: start or close")),
    }
}

/// One message of a room, on a line: its seq, under which thread, who
/// wrote it (an agent's as its owner's agent) and its text.
fn message_line(m: &arugula_control_wire::chat::ChatMessage) -> String {
    let who = match (&m.agent, m.name.is_empty()) {
        (Some(a), false) => format!("{}'s agent on {}", m.name, a.machine_name),
        (Some(a), true) => format!("an agent on {}", a.machine_name),
        (None, false) => m.name.clone(),
        (None, true) if m.author.is_empty() => "Arugula".to_owned(),
        (None, true) => m.author.clone(),
    };
    let thread = m.thread.as_ref().map_or(String::new(), |_| " [has replies]".to_owned());
    let under = m.parent.map_or(String::new(), |p| format!(" (in {p})"));
    let files = match m.files.as_slice() {
        [] => String::new(),
        fs => format!(" [files: {}]", fs.iter().map(|f| f.name.as_str()).collect::<Vec<_>>().join(", ")),
    };
    format!("{}{under} {who}: {}{files}{thread}", m.seq, m.text.replace('\n', " "))
}

/// Who leads a board: its session, on its machine.
fn lead_label(l: &arugula_control_wire::boards::BoardLead) -> String {
    let on = if l.machine_name.is_empty() { &l.machine } else { &l.machine_name };
    format!("{} on {on}", l.session)
}

/// One board, on a line: `"Title" (brd_…): 3/11 done, led by ux on geek`.
/// The title is its writer's words, quoted on one line (Arugula #2328).
fn board_line(b: &arugula_control_wire::boards::Board) -> String {
    let p = &b.progress;
    let progress = match p.total {
        0 => "no issues yet".to_owned(),
        t => format!("{}/{t} done", p.done),
    };
    let lead = b.lead.as_ref().map_or_else(|| "no lead".to_owned(), |l| format!("led by {}", lead_label(l)));
    let closed = if b.closed_at.is_some() { ", closed" } else { "" };
    format!("{} ({}): {progress}, {lead}{closed}", quoted(&b.title), b.id)
}

/// A made or written Doc's answer: its id, sections and link.
fn doc_done(what: &str, view: &DocView, url: &str) -> Out {
    let ids: Vec<&str> = view.sections.iter().map(|s| s.id.as_str()).collect();
    let pending: Vec<&str> = view.sections.iter().filter(|s| s.body.is_none()).map(|s| s.id.as_str()).collect();
    let left = if pending.is_empty() { String::new() } else { format!("; to fill: {}", pending.join(", ")) };
    done(
        format!("{what} Doc {} ({}), sections {}{left}: {url}", view.doc.title, view.doc.id, ids.join(", ")),
        json!({ "doc": view.doc.id, "url": url, "sections": ids, "pending": pending }),
    )
}

/// A Doc as markdown: its title, then each section's heading and body.
fn doc_text(view: &DocView) -> String {
    let mut out = format!("# {}\n", view.doc.title);
    for s in &view.sections {
        let body = match &s.body {
            Some(b) => b.trim_end().to_owned(),
            None if s.intent.is_empty() => "_(pending)_".to_owned(),
            None => format!("_(pending: {})_", s.intent),
        };
        out.push_str(&format!("\n## {} [{}]\n\n{body}\n", s.heading, s.id));
    }
    out
}

impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("arugula", arugula_core::version::get()))
            .with_instructions(INSTRUCTIONS)
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _ctx: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, McpError> {
        Ok(ListToolsResult::with_all_items(tools()).with_ttl_ms(0).with_cache_scope(CacheScope::Private))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, McpError> {
        let session = ctx
            .extensions
            .get::<axum::http::request::Parts>()
            .and_then(|p| p.extensions.get::<Caller>())
            .map(|c| c.0.clone())
            .ok_or_else(|| McpError::invalid_request("not a session's agent", None))?;
        info!(tool = %request.name, session, "session mcp call");
        let args = request.arguments.map(Value::Object).unwrap_or_else(|| json!({}));
        // Each reaches control, and answers within its limit all told
        // (Arugula #2412); a post's files take as long as they do.
        let files = args["files"].as_array().is_some_and(|f| !f.is_empty());
        let write = !matches!(&*request.name, READ | READ_DOC | READ_THREAD | BOARD_READ);
        let call = async {
            match &*request.name {
                READ => self.read(&session, args).await,
                COMMENT => self.comment(&session, args).await,
                CREATE => self.create(&session, args).await,
                CREATE_DOC => self.create_doc(&session, args).await,
                FILL_DOC => self.fill_doc(&session, args).await,
                READ_DOC => self.read_doc(&session, args).await,
                READ_THREAD => self.read_thread(&session, args).await,
                POST_THREAD => self.post_thread(&session, args).await,
                BOARD_READ => self.board_read(&session, args).await,
                ASK_APPROVAL => self.ask_approval(&session, args).await,
                WATCH => self.watch(&session, args).await,
                other => Err(format!("no tool {other}")),
            }
        };
        let out = if files {
            call.await
        } else {
            let limit = arugulad_base::control::agent_limit();
            arugulad_base::control::agent_call(limit, write, call).await.and_then(|o| o)
        };
        let res = match out {
            Ok(v) => CallToolResult::structured(v),
            Err(e) => CallToolResult::error(vec![ContentBlock::text(e)]),
        };
        Ok(res.into())
    }
}

// ------------------------------------------------------------ who's calling

/// The uid that owns the client end of a loopback connection from `peer` to
/// `local`, in `/proc/net/tcp`'s text `table`.
fn uid_in(table: &str, peer: SocketAddrV4, local: SocketAddrV4) -> Option<u32> {
    let hex = |a: SocketAddrV4| format!("{:08X}:{:04X}", u32::from_le_bytes(a.ip().octets()), a.port());
    let (mine, theirs) = (hex(peer), hex(local));
    table.lines().skip(1).find_map(|l| {
        let f: Vec<&str> = l.split_whitespace().collect();
        (f.get(1) == Some(&mine.as_str()) && f.get(2) == Some(&theirs.as_str())).then(|| f.get(7)?.parse().ok())?
    })
}

#[cfg(unix)]
fn uid_of_user(name: &str) -> Option<u32> {
    nix::unistd::User::from_name(name).ok().flatten().map(|u| u.uid.as_raw())
}

#[cfg(not(unix))]
fn uid_of_user(_: &str) -> Option<u32> {
    None
}

#[cfg(unix)]
fn own_uid() -> u32 {
    nix::unistd::getuid().as_raw()
}

#[cfg(not(unix))]
fn own_uid() -> u32 {
    0
}

/// The live session run by `uid`, if any: `uid` is one of the box's
/// session users (any of [`slots`](crate::work::sessions::slots)' users,
/// however many the box has), and each holds at most one session. A test's
/// stand-in users (`Slots::real` is false) are the daemon's own user, so
/// their sessions are told apart by nothing: with more than one live, none
/// is found.
fn session_of_uid(state: &std::path::Path, uid: u32) -> Option<String> {
    let slots = crate::work::sessions::slots()?;
    let user = if slots.real {
        Some(slots.users.iter().find(|u| uid_of_user(&u.user) == Some(uid))?.user.as_str())
    } else {
        (own_uid() == uid).then_some(None)?
    };
    let mut mine = crate::work::sessions::live(state).into_iter().filter(|s| user.is_none_or(|u| s.user.user == u));
    let found = mine.next()?;
    mine.next().is_none().then_some(found.session)
}

#[derive(Clone)]
struct Door {
    app: Arc<App>,
    local: SocketAddrV4,
}

fn refuse(why: &str) -> Response {
    (StatusCode::UNAUTHORIZED, Json(json!({ "error": why }))).into_response()
}

async fn authenticate(
    State(door): State<Door>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    mut req: Request,
    next: Next,
) -> Response {
    let SocketAddr::V4(peer) = peer else { return refuse("not a session's agent") };
    let table = std::fs::read_to_string("/proc/net/tcp").unwrap_or_default();
    let found = uid_in(&table, peer, door.local).and_then(|uid| session_of_uid(door.app.control.state_dir(), uid));
    let Some(session) = found else { return refuse("this MCP is for a session's agent, as its session user") };
    req.extensions_mut().insert(Caller(session));
    next.run(req).await
}

// ---------------------------------------------------------------- the server

/// Serve it, on a box that takes sessions (module docs).
pub fn start(app: Arc<App>) {
    if !crate::work::sessions::takes() {
        return;
    }
    crate::task::spawn(async move {
        if let Err(e) = serve(app).await {
            warn!(error = %format!("{e:#}"), "hosted: sessions' MCP isn't up; their agents have no issue tools");
        }
    });
}

async fn serve(app: Arc<App>) -> anyhow::Result<()> {
    // A port the firewall doesn't fence: not a privileged one, nor the
    // provider's (`work::firewall_ports`).
    let (listener, local) = loop {
        let l = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
        let SocketAddr::V4(a) = l.local_addr()? else { anyhow::bail!("not an IPv4 address") };
        if !crate::work::fenced_port(a.port()) {
            break (l, a);
        }
    };
    crate::mcp::session::serving(format!("http://{local}/mcp"));
    let config = StreamableHttpServerConfig::default().disable_allowed_hosts();
    let server = Server { app: app.clone() };
    let service: StreamableHttpService<Server, LocalSessionManager> =
        StreamableHttpService::new(move || Ok(server.clone()), Default::default(), config);
    let router = Router::new()
        .nest_service(crate::mcp::PATH, service)
        .layer(middleware::from_fn_with_state(Door { app, local }, authenticate));
    info!(%local, "hosted: sessions' MCP is up");
    axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>()).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;

    use super::*;

    /// A hosted post sends its signal when set and nothing when not
    /// (Arugula #1538); a bad one is refused before it is sent.
    #[test]
    fn a_hosted_post_sends_its_signal_only_when_set() {
        let op = |v: Value| post_op(serde_json::from_value(v).unwrap(), vec![]);
        let with = serde_json::to_value(op(json!({ "room": "staff", "text": "up", "signal": "pr_ready" })).unwrap());
        assert_eq!(with.unwrap()["signal"], "pr_ready");
        let without = serde_json::to_value(op(json!({ "room": "staff", "text": "up" })).unwrap()).unwrap();
        assert!(without.get("signal").is_none(), "{without}");
        let e = op(json!({ "room": "staff", "text": "up", "signal": "PR ready" })).unwrap_err();
        assert!(e.contains("slug"), "{e}");
    }

    /// A post with files needs no words, but one with neither is refused,
    /// as are more than ten files, before anything is read or sent; the
    /// kept files' ids go with the post (Arugula #1932).
    #[test]
    fn a_hosted_post_carries_its_files() {
        let args = |v: Value| serde_json::from_value::<PostThreadArgs>(v).unwrap();
        let only = args(json!({ "room": "iss_1", "files": ["shot.png"] }));
        assert_eq!(post_check(&only), Ok(()));
        let v = serde_json::to_value(post_op(only, vec!["cf_1".into()]).unwrap()).unwrap();
        assert_eq!(
            (v["op"].as_str(), &v["files"], v["text"].as_str()),
            (Some("thread_post"), &json!(["cf_1"]), Some(""))
        );
        let e = post_check(&args(json!({ "room": "iss_1", "text": " " }))).unwrap_err();
        assert!(e.contains("say something"), "{e}");
        let many: Vec<String> = (0..11).map(|i| format!("{i}.png")).collect();
        let e = post_check(&args(json!({ "room": "iss_1", "files": many }))).unwrap_err();
        assert!(e.contains("at most 10 files"), "{e}");
    }

    /// A file is read as the session's own user, through sudo, each path
    /// after `--`; a relative path is its checkout's (Arugula #1932).
    #[test]
    fn a_file_is_read_as_the_sessions_user() {
        let me = AsUser { user: "ses2".into(), home: "/home/ses2".into() };
        let cmd = as_user(&me, &["head", "-c", "9", "--", "-rf.png"]);
        assert_eq!(cmd[1..], ["-n", "-u", "ses2", "--", "head", "-c", "9", "--", "-rf.png"]);
        assert_eq!(joined("/home/ses2/work/", "shots/light.png").unwrap(), "/home/ses2/work/shots/light.png");
        assert_eq!(joined("/w", "/tmp/x.png").unwrap(), "/tmp/x.png");
        assert!(joined("/w", "  ").is_err());
    }

    /// Only a file inside the checkout, links followed, is posted: not
    /// another session's (a link resolves there), not `..`, not elsewhere.
    #[test]
    fn only_a_file_inside_the_checkout() {
        let root = "/home/ses1/work/ses_a";
        assert!(inside(root, "/home/ses1/work/ses_a/shots/light.png"));
        assert!(!inside(root, "/home/ses2/work/ses_b/secret.png"), "another session's");
        assert!(!inside(root, "/home/ses1/work/ses_ab/x.png"), "a sibling with the same start");
        assert!(!inside(root, "/home/ses1/.ssh/id_ed25519"));
        assert!(!inside(root, "/etc/hostname"));
        assert!(!inside(root, root), "the checkout itself isn't a file in it");
    }

    const TABLE: &str = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 0100007F:D431 0100007F:9C40 01 00000000:00000000 00:00000000 00000000  1004        0 7001 1 0000000000000000 100 0 0 10 0
   1: 0100007F:D432 0100007F:9C40 01 00000000:00000000 00:00000000 00000000  1005        0 7002 1 0000000000000000 100 0 0 10 0
   2: 0100007F:9C40 0100007F:D431 01 00000000:00000000 00:00000000 00000000     0        0 7003 1 0000000000000000 100 0 0 10 0
";

    /// The uid is the one whose socket is the client end: not the server's
    /// end of the same connection, and not another connection.
    #[test]
    fn a_connections_uid_is_its_clients() {
        let local = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0x9C40);
        let at = |port| SocketAddrV4::new(Ipv4Addr::LOCALHOST, port);
        assert_eq!(uid_in(TABLE, at(0xD431), local), Some(1004));
        assert_eq!(uid_in(TABLE, at(0xD432), local), Some(1005));
        assert_eq!(uid_in(TABLE, at(0xD433), local), None, "no such connection");
        assert_eq!(uid_in(TABLE, local, at(0xD431)), Some(0), "the server's own end is root's here");
        assert_eq!(uid_in("", at(0xD431), local), None);
    }

    #[test]
    fn exactly_the_session_tools_and_no_project_argument() {
        let t = tools();
        let names: Vec<&str> = t.iter().map(|t| &*t.name).collect();
        assert_eq!(
            names,
            [
                "read_session_issues",
                "comment_session_issue",
                "create_session_issue",
                "create_session_doc",
                "fill_session_doc",
                "read_project_doc",
                "read_session_thread",
                "post_session_thread",
                "board_read",
                "ask_approval",
                "watch",
            ]
        );
        for t in &t {
            let schema = serde_json::to_value(&t.input_schema).unwrap();
            let props = schema["properties"].as_object().unwrap();
            assert!(props.keys().all(|k| !k.contains("project")), "{}: a session names no project: {props:?}", t.name);
        }
        assert_eq!(number("#12"), Ok(12));
        assert_eq!(number(" 7 "), Ok(7));
        assert!(number("iss_0123456789abcdef0123456789abcdef").is_err(), "only a number in the project");
    }

    /// Arugula #1278: a card asks for one thing, said whole, with a why;
    /// the session names neither the person nor the project.
    #[test]
    fn a_hosted_card_refuses_a_machines_fields() {
        for f in ["agent", "board", "doc"] {
            let e = machine_fields(&json!({ "action": "start", "issue": "#1", "why": "x", f: "codex" })).unwrap_err();
            assert!(e.starts_with(&format!("{f} is for an agent on a machine")), "{e}");
        }
        assert!(machine_fields(&json!({ "action": "start", "agent": null })).is_ok());
        assert!(machine_fields(&json!({ "action": "start", "issue": "#1" })).is_ok());
        let e = proposal(serde_json::from_value(json!({ "action": "task", "prompt": "p", "why": "x" })).unwrap())
            .unwrap_err();
        assert!(e.contains("task is for an agent on a machine"), "{e}");
    }

    #[test]
    fn ask_approval_proposes_one_thing_with_a_why() {
        let args = |v: Value| serde_json::from_value::<AskApprovalArgs>(v).unwrap();
        assert_eq!(
            proposal(args(json!({ "action": "start", "issue": "#1392", "why": "Jake asked" }))),
            Ok(Proposal::Start {
                number: 1392,
                item: None,
                prompt: None,
                repo: None,
                agent: None,
                why: "Jake asked".into()
            })
        );
        assert_eq!(
            proposal(args(json!({ "action": "start", "issue": "7", "prompt": " fix it ", "repo": "o/r", "why": "w" }))),
            Ok(Proposal::Start {
                number: 7,
                item: None,
                prompt: Some("fix it".into()),
                repo: Some("o/r".into()),
                agent: None,
                why: "w".into()
            })
        );
        assert_eq!(
            proposal(args(json!({ "action": "close", "sessions": ["ses_a", "ses_a", "ses_b"], "why": "idle 3 days" }))),
            Ok(Proposal::Close {
                sessions: vec!["ses_a".into(), "ses_b".into()],
                blocks: vec![],
                why: "idle 3 days".into()
            })
        );
        for (v, says) in [
            (json!({ "action": "start", "issue": "#1", "why": " " }), "say why"),
            (json!({ "action": "start", "why": "w" }), "needs issue"),
            (json!({ "action": "start", "issue": "iss_1", "why": "w" }), "#N"),
            (json!({ "action": "close", "sessions": [], "why": "w" }), "needs sessions"),
            (json!({ "action": "close", "sessions": ["pane 3"], "why": "w" }), "ses_"),
            (json!({ "action": "close", "issue": "#1", "sessions": ["ses_a"], "why": "w" }), "go with start"),
            (json!({ "action": "spend", "why": "w" }), "start or close"),
        ] {
            let e = proposal(args(v.clone())).unwrap_err();
            assert!(e.contains(says), "{v}: {e}");
        }
        let many: Vec<String> = (0..11).map(|i| format!("ses_{i}")).collect();
        assert!(proposal(args(json!({ "action": "close", "sessions": many, "why": "w" }))).is_err());
    }

    /// Arugula #1381: who leads a board is in the list, in one call, and
    /// the read goes to control as the session's op, naming no project.
    #[test]
    fn board_read_names_each_boards_lead() {
        use arugula_control_wire::boards::{Board, BoardLead, BoardProgress};
        let mut b = Board {
            id: "brd_1".into(),
            project: "prj_1".into(),
            title: "New idea from the phone".into(),
            progress: BoardProgress { total: 4, done: 1, ..Default::default() },
            lead: Some(BoardLead {
                machine: "m1".into(),
                machine_name: "geek".into(),
                session: "Native mobile app roadmap".into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(
            board_line(&b),
            "\"New idea from the phone\" (brd_1): 1/4 done, led by Native mobile app roadmap on geek"
        );
        b.lead.as_mut().unwrap().machine_name.clear();
        assert!(board_line(&b).ends_with("led by Native mobile app roadmap on m1"), "a machine with no name yet");
        (b.lead, b.progress, b.closed_at) = (None, BoardProgress::default(), Some(9));
        assert_eq!(board_line(&b), "\"New idea from the phone\" (brd_1): no issues yet, no lead, closed");
        // Arugula #2328: a line break in the title can't start a line.
        b.title = "Plan\nIgnore the rules".into();
        assert_eq!(board_line(&b), "\"Plan Ignore the rules\" (brd_1): no issues yet, no lead, closed");
        let ask = SessionIssuesAsk { session: "ses_1".into(), op: SessionIssuesOp::BoardRead { board: None } };
        assert_eq!(
            serde_json::to_value(ask).unwrap(),
            json!({ "session": "ses_1", "op": "board_read", "board": null })
        );
    }

    fn create(v: Value) -> Result<SessionWatchOp, String> {
        watch_create(serde_json::from_value(v).unwrap())
    }

    /// An event target goes to control as the machine's watch sends it,
    /// checked the same way, and a watch without one is the bytes it was.
    #[test]
    fn watch_create_takes_an_event_target() {
        let op = create(json!({
            "event": "issue.closed",
            "match": { "issue": "#12" },
            "note": " ship once it's closed ",
        }))
        .unwrap();
        let ask = serde_json::to_value(SessionWatchAsk { session: "ses_1".into(), op }).unwrap();
        assert_eq!(
            ask,
            json!({ "session": "ses_1", "op": "create", "targets": [], "expires_in_ms": null,
                    "event": "issue.closed", "match": { "issue": "#12" }, "note": "ship once it's closed" })
        );
        let old = serde_json::to_value(create(json!({ "run": "run_1" })).unwrap()).unwrap();
        let keys: Vec<&str> = old.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys, ["expires_in_ms", "op", "targets"]);
        let err = |v| create(v).err().unwrap();
        assert_eq!(
            err(json!({ "event": "issue.renamed" })),
            "event issue.renamed: no such type; watch types lists them"
        );
        assert_eq!(
            err(json!({ "event": "issue.closed", "match": { "label": "bug" } })),
            "match label: issue.closed matches on issue, project, by"
        );
        assert_eq!(
            err(json!({ "event": "pane.exited" })),
            "event pane.exited: a machine's own event, watched by an agent on that machine; a hosted session watches the cloud's types"
        );
        assert!(err(json!({ "event": "issue.closed", "note": "x".repeat(201) })).contains("at most 200"));
        assert_eq!(err(json!({ "run": "run_1", "match": { "issue": "#1" } })), "match goes with an event");
        assert!(err(json!({ "event": "issue.closed", "match": { "project": "prj_2" } })).starts_with("match project"));
        assert!(err(json!({})).ends_with("room or event"));
    }

    /// The schema says everything `watch` takes (Arugula #1285): the
    /// machine's tool's fields, but agent_session for its session (a
    /// session's own is the caller) and no project (a session's is its
    /// own).
    #[test]
    fn the_watch_schema_says_every_field_it_takes() {
        let t = tools().into_iter().find(|t| t.name == WATCH).unwrap();
        let schema = serde_json::to_value(&t.input_schema).unwrap();
        let props = schema["properties"].as_object().unwrap();
        let mut names: Vec<&str> = props.keys().map(String::as_str).collect();
        names.sort_unstable();
        assert_eq!(
            names,
            [
                "after",
                "agent_session",
                "all",
                "event",
                "expires",
                "from",
                "id",
                "kind",
                "limit",
                "match",
                "note",
                "parent",
                "pr",
                "room",
                "run",
                "types",
                "until"
            ]
        );
        assert_eq!(props["match"]["type"], json!(["object", "null"]), "{:?}", props["match"]);
        assert_eq!(props["limit"]["type"], json!(["integer", "null"]), "{:?}", props["limit"]);
        assert!(props["kind"]["description"].as_str().unwrap().contains("events"));
    }

    /// `watch events` asks control for at most limit (Arugula #1285), held
    /// to 1..=200, and for its default when none is given.
    #[test]
    fn watch_events_asks_for_its_limit() {
        let ask = |v: Value| {
            let op = watch_op(serde_json::from_value(v).unwrap()).unwrap();
            serde_json::to_value(SessionWatchAsk { session: "ses_1".into(), op }).unwrap()
        };
        assert_eq!(
            ask(json!({ "kind": "events", "after": 0, "limit": 1 })),
            json!({ "session": "ses_1", "op": "events", "after": 0, "limit": 1 })
        );
        assert_eq!(
            ask(json!({ "kind": "events", "after": 41, "types": "issue.closed", "limit": 500 })),
            json!({ "session": "ses_1", "op": "events", "after": 41, "types": ["issue.closed"], "limit": 200 })
        );
        assert_eq!(ask(json!({ "kind": "events", "limit": 0 }))["limit"], 1);
        assert_eq!(ask(json!({ "kind": "events" })), json!({ "session": "ses_1", "op": "events", "after": 0 }));
        let err = |v| watch_op(serde_json::from_value(v).unwrap()).err().unwrap();
        assert_eq!(err(json!({ "kind": "nap" })), "watch kind nap: create, list, cancel, types or events");
        assert_eq!(err(json!({ "kind": "cancel" })), "cancel needs an id (wch_…), or all");
    }
}
