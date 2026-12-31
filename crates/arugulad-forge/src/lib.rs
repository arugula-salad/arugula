//! M36: a pull request on a git forge as a block (S23, finished for
//! Forgejo; M38 adds GitHub, through `gh`'s login: see [`github`]).
//!
//! **Config** `{provider, api?, login?, repo, kind: pr, number, host?,
//! dir?}`: the forge, the person's `tea` login it's read and written with
//! (picked by [`login::resolve`] from `host`, the remote's or the link's,
//! and kept), the PR, and the person's clone (`dir`) for `diff` and
//! `checkout`. Besides those, what it has seen (`seen_ms`, `done_ack`,
//! `log_mark`) and the drafts still waiting. Never a token.
//!
//! **Reads** go through a provider [`Adapter`] ([`forgejo`]) onto the
//! normalized [`model`]. Forgejo sends no ETags, so a poll is the item and
//! its head's combined status (2 requests); reviews and the timeline are
//! read again only when the item's fingerprint moves. It polls every
//! [`intervals`]`.0` while a client draws it or it wants you, else every
//! `.1` (`ARUGULA_FORGE_POLL_MS=fast,slow` in tests).
//!
//! **Attention** (S23's rules, against `GET /user`): a review requested
//! from you is M34's `gate` reason with a `forge` source, so the rail, the
//! phone's sheet and push approve it (`allow` → `review {event:
//! approve}`); your PR's checks red is `failed` (Forgejo has no rerun API:
//! the state links the run instead of offering *Rerun*); changes requested
//! on your PR, or a mention newer than when you last looked, is `input`;
//! your PR merged, or green and not held, is `done`, once per change. All
//! bundle by repository. One reason at a time, most pressing first.
//!
//! **Writes** (`comment`, `review`, `merge`): a person's (the web, the
//! CLI) go straight out with the owner's login, naming who sent them in the
//! block's log. An agent's (MCP's `mcp:<client>`, or the CLI under Claude
//! Code: `agent: true`) become drafts: queued in the block, shown one at a
//! time as a form ask with the text to edit. The owner or an editor sends
//! (the answer, with the edited text), or drops it (decline); viewers can't
//! answer. It posts with the owner's login, and the draft and the log say
//! who sent it. "Agents draft, people send" holds on Arugula's own
//! surfaces; an agent on the person's account can still run `tea` itself.
//! On a GitHub repo linked to a project in control (M170, [`platform`]),
//! drafts are the platform's rows: the block's go up once, an agent's new
//! ones go there, and the block shows the platform's. Dropping one there
//! discards it; sending one from the card (M168) goes out with the owner's
//! login, as the block's own do, and the platform hears it. Control may
//! also ask this machine to send one of its owner's drafts ([`send_op`]).
//!
//! **Pins** (M172, [`pin`]): a GitHub block on a repo linked for its owner
//! reads the platform's mirror, not GitHub, and keeps `pin: {kind,
//! global_id}` in its config. Unlinked repos, Forgejo, GitLab and a machine
//! outside control read as above.
//!
//! **Native issues** (M203, [`native`]): a project's own issue on the
//! platform (`iss_…`) is a block of its own kind, pinned to it.
//!
//! **The log** (`blocks/%N/`): the timeline's events as JSON lines, and
//! every write as a command with who did it, so `history` and `search`
//! find a PR's comments beside the work.
//!
//! Methods: `refresh`, `login {name}`, `comment {body}`, `review {event:
//! approve|request_changes|comment, body?, comments?}`, `merge {style?}`,
//! `rerun_checks` (GitLab), `diff {dir?}`, `checkout {dir?}`, `drafts`,
//! `state`; and (#1800) `line_comment {path, line, side?, body}`, which
//! holds a comment on a line of the diff (kept in config) until a person's
//! next `review` sends it, `pending`, `unpend {id}`, and `files`, the PR's
//! changed files as the diff block's hunks (`files {since}`: from that
//! commit to the head, Arugula #1789); and (Arugula #1789) `threads`,
//! its review comments, `reply {to, body}`, a person's reply in one, and
//! `viewed {path, sha, on?}`, a file marked viewed at its blob. An agent's line comments go in
//! its review draft (`comments`), never the held ones. There's no `approve`: on a block holding an ask that name
//! answers the card.
//!
//! **GitLab** (M39, [`gitlab`]): `provider: gitlab`, a merge request by its
//! `iid` in a project path (`group/sub/proj`), read with the token of the
//! person's `glab` for the host, or anonymously (public projects) when glab
//! has none: then the state's `read_only` says so and writes are refused.
//! Its failed pipeline offers *Rerun* (`rerun_checks`).

pub mod github;
pub mod issue;
pub mod live;
pub mod login;
pub mod native;
pub mod others;
pub mod pin;
pub mod platform;
pub mod send_op;
pub mod wait_pr;
// The normalized model (M160: the GitHub crate's, which Forgejo and GitLab
// map onto too).
pub use arugula_forge_github::model;
pub mod util;

// What the code here names as `crate::…`: the mux's modules and the daemon's,
// as it named them when it was the daemon's.
use arugula_mux::{block, mux, perm, store};
use arugulad_base::forges::Forges;
use arugulad_base::{api, control, forges, gate, git_remote, lab_flags, review, roots, server, task, worktree};

use std::{
    collections::HashSet,
    path::Path,
    sync::{Arc, Mutex, Weak},
    time::Duration,
};

use arugula_proto::{
    Action, Attention, BlockType, Gate, GateSource, Project, Reason, ReasonKind, WorkKind,
    api::HistoryKind,
    api::{OpenRequest, RunRequest},
    ask::{Ask, AskKind},
    forge::{
        AgentLink, AgentStarted, ChangesAsked, CheckedOut, Diffed, Draft, DraftStatus, Drafted, Drafts, ForgeLive,
        ForgePin, ForgeState, ForgeWant, ForgeWantKind, Hold, LineComment, MergeGate, NewIssue, Pending, PendingList,
        PrFiles, RateLimit, Refreshed, Rerun, ReviewEvent, ReviewThreads, Side, Viewed, Write, Written,
    },
};
use futures_util::future::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tracing::{info, warn};

use self::model::{Event, EventLine, Item, ItemKind, ItemState, ItemText, Me, Pr, Provider, Review, Reviewer, Want};
use crate::{
    block::{Block, BlockCtx, Summary, no_method},
    mux::AskReply,
    review::{Live, Runner},
    store::now_ms,
};

/// Puts the forge in this daemon: the binary calls it before `main` when
/// its `forge` feature is on. The daemon (`arugulad-base`) never names this
/// crate; it reaches it through its `forges.rs`, the [`Forges`] trait.
pub fn register() {
    forges::install(Box::new(Forge));
}

/// The forge, as `forges.rs` calls it.
struct Forge;

impl Forges for Forge {
    fn kinds(&self, kinds: &mut crate::block::BlockKinds) {
        kinds.add(BlockType::Forge, crate::block::Make(ForgeBlock::create));
    }

    fn start(&self, state_dir: std::path::PathBuf, control: Option<&Arc<crate::control::Control>>, urls: Vec<String>) {
        live::init(state_dir, control, urls);
    }

    fn open_config<'a>(&'a self, c: &'a Value, state_dir: &'a Path) -> BoxFuture<'a, Result<Value, String>> {
        Box::pin(open_config(c, state_dir))
    }

    fn gh_signed_in<'a>(&'a self, runner: &'a Runner, host: &'a str) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move { github::GhToken::new(runner.clone(), host).get(true).await.map(|_| ()) })
    }

    fn heard(&self, text: &str) {
        live::from_control(text);
    }

    fn watch_messages(&self) -> Option<tokio::sync::watch::Receiver<Option<String>>> {
        live::watch_messages()
    }

    fn linked<'a>(&'a self, st: &'a ForgeState) -> BoxFuture<'a, bool> {
        Box::pin(async move {
            st.provider == Provider::Github
                && st.number != 0
                && st.host.as_deref().is_none_or(github::is_github_host)
                && matches!(platform::link(&st.repo).await, Ok(Some(_)))
        })
    }

    fn send<'a>(
        &'a self,
        app: &'a Arc<crate::server::App>,
        s: arugula_control_wire::forge::ForgeSend,
    ) -> BoxFuture<'a, arugula_control_wire::forge::OpAnswer> {
        Box::pin(send_op::forge_send(app, s))
    }

    fn pr_verdicts<'a>(
        &'a self,
        app: &'a Arc<crate::server::App>,
        prs: &'a [arugulad_base::forge_wait::PrRef],
    ) -> BoxFuture<'a, Vec<forges::PrRead>> {
        Box::pin(wait_pr::read(app, prs))
    }

    fn rerun_failed<'a>(
        &'a self,
        app: &'a Arc<crate::server::App>,
        pr: &'a arugulad_base::forge_wait::PrRef,
    ) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(wait_pr::rerun_failed(app, pr))
    }
}

/// How often it polls: while drawn or wanting you, and otherwise.
pub fn intervals() -> (Duration, Duration) {
    static AT: std::sync::OnceLock<(Duration, Duration)> = std::sync::OnceLock::new();
    *AT.get_or_init(|| {
        let given = std::env::var("ARUGULA_FORGE_POLL_MS").ok().and_then(|v| {
            let (a, b) = v.split_once(',')?;
            Some((Duration::from_millis(a.trim().parse().ok()?), Duration::from_millis(b.trim().parse().ok()?)))
        });
        given.unwrap_or((FAST, SLOW))
    })
}

/// A few seconds, as M11's drawn views.
const FAST: Duration = Duration::from_secs(5);
/// A few minutes.
const SLOW: Duration = Duration::from_secs(180);
/// Settled drafts kept in the state.
const SETTLED: usize = 20;
/// How often an issue an agent works on looks for its PR (M37).
const LINKED: Duration = Duration::from_secs(30);
/// M170: how many uploads a block on a linked repo notes in its config.
const UPLOADED: usize = 50;

/// M170: how often a block on a linked repo reads the platform's drafts
/// again, at most (a minute): a third of the slow poll, so tests scale it.
/// Its own upload, a person's send or drop, and its first read list them at
/// once.
fn reread() -> Duration {
    intervals().1 / 3
}

/// M172: how long a pinned block waits between reads (#2130). Control
/// pushes nothing to a pin (M174 retired the poke relay), so it polls, but
/// at no more than the platform's own pace: drawn, every six fast polls
/// (30 s), never more often than slow; settled (merged or closed) or not
/// drawn, slow. Each read the platform failed in a row doubles it, up to
/// slow.
fn pinned_wait(fast: Duration, slow: Duration, drawn: bool, settled: bool, misses: u32) -> Duration {
    let base = if drawn && !settled { (fast * 6).min(slow) } else { slow };
    if misses == 0 {
        return base;
    }
    let backoff = fast.saturating_mul(1 << misses.min(16)).min(slow);
    base.max(backoff)
}

// ---------------------------------------------------------------- adapters

// What went wrong, a poll's cheap part and a write's answer are the GitHub
// crate's, and every forge's adapter uses them.
pub use arugula_forge_github::{Error, Polled, QUEUED, Sent};
// Forgejo's adapter (Labs) logs URLs with it.
pub use arugula_forge_github::redact;

/// What the daemon does with a [`Write`] (the type is proto's).
trait WriteExt: Sized {
    /// The write a method call asks for.
    fn from_call(method: &str, args: &Value) -> Result<Self, String>;
    /// "a comment", "an approval", for cards and logs.
    fn what(&self) -> &'static str;
    fn body(&self) -> Option<&str>;
}

impl WriteExt for Write {
    fn from_call(method: &str, args: &Value) -> Result<Self, String> {
        let body = args["body"].as_str().map(str::to_owned);
        match method {
            "comment" => {
                let body = body.filter(|b| !b.trim().is_empty()).ok_or("comment needs {\"body\": TEXT}")?;
                Ok(Write::Comment { body })
            }
            "review" => {
                let event = serde_json::from_value(args["event"].clone()).map_err(
                    |_| "review needs {\"event\": \"approve\" | \"request_changes\" | \"comment\", \"body\"?}",
                )?;
                // An agent's draft names its line comments (#1800); a
                // person's review takes the block's pending ones.
                let comments: Vec<LineComment> = match &args["comments"] {
                    Value::Null => Vec::new(),
                    c => serde_json::from_value(c.clone())
                        .map_err(|e| format!("review's comments: [{{path, line, side?, body}}]: {e}"))?,
                };
                for c in &comments {
                    line_ok(c)?;
                }
                if event != ReviewEvent::Approve
                    && comments.is_empty()
                    && body.as_deref().is_none_or(|b| b.trim().is_empty())
                {
                    return Err("that review needs a body".into());
                }
                let commit = args["commit"].as_str().filter(|c| !c.is_empty()).map(str::to_owned);
                Ok(Write::Review { event, body: body.filter(|b| !b.trim().is_empty()), comments, commit })
            }
            "merge" => {
                let style = args["style"].as_str().map(str::to_owned);
                if let Some(s) = &style
                    && !["merge", "rebase", "rebase-merge", "squash", "fast-forward-only"].contains(&s.as_str())
                {
                    return Err(format!("merge style {s}? merge, rebase, rebase-merge, squash or fast-forward-only"));
                }
                Ok(Write::Merge { style })
            }
            "rerun_checks" => Ok(Write::Rerun),
            "live" => Ok(Write::Live { on: args["on"].as_bool().ok_or("live needs {\"on\": true | false}")? }),
            m => Err(format!("{m} isn't a write")),
        }
    }

    fn what(&self) -> &'static str {
        match self {
            Write::Comment { .. } => "a comment",
            Write::Review { event: ReviewEvent::Approve, .. } => "an approval",
            Write::Review { event: ReviewEvent::RequestChanges, .. } => "a review asking for changes",
            Write::Review { event: ReviewEvent::Comment, .. } => "a review",
            Write::Merge { .. } => "a merge",
            Write::Rerun => "a rerun of the checks",
            Write::Live { on: true } => "a webhook for live updates",
            Write::Live { on: false } => "removing the live updates webhook",
        }
    }

    fn body(&self) -> Option<&str> {
        match self {
            Write::Comment { body } => Some(body),
            Write::Review { body, .. } => body.as_deref(),
            Write::Merge { .. } | Write::Rerun | Write::Live { .. } => None,
        }
    }
}

/// An agent's call: MCP's `mcp:<client>`, or the CLI under one
/// (`agent: true`).
fn is_agent(args: &Value, by: Option<&str>) -> bool {
    args["agent"] == true || by.is_some_and(|b| b.starts_with("mcp:"))
}

/// Whether a line comment's line is in a PR's diff: a removed or unchanged
/// line on the left, an added or unchanged one on the right.
fn in_diff(files: &PrFiles, c: &LineComment) -> bool {
    files.files.iter().filter(|f| f.path == c.path).flat_map(|f| &f.hunks).flat_map(|h| &h.lines).any(|l| {
        match c.side {
            Side::Left => matches!(l.0, ' ' | '-') && l.1 == c.line,
            Side::Right => matches!(l.0, ' ' | '+') && l.2 == c.line,
        }
    })
}

/// "1 line comment", "3 line comments".
fn line_comments(n: usize) -> String {
    if n == 1 { "1 line comment".into() } else { format!("{n} line comments") }
}

/// A line comment worth holding: a file, a line, some text (#1800).
fn line_ok(c: &LineComment) -> Result<(), String> {
    if c.path.trim().is_empty() || c.line == 0 {
        return Err("a line comment needs a file (path) and a line (from 1)".into());
    }
    if c.body.trim().is_empty() {
        return Err("a line comment needs a body".into());
    }
    Ok(())
}

/// A forge, through one login (M38 and M39 add GitHub's and GitLab's).
pub trait Adapter: Send + Sync {
    /// Who the login is ("you").
    fn me(&self) -> BoxFuture<'_, Result<Me, Error>>;
    /// The item and its checks: what every poll reads.
    fn poll<'a>(&'a self, repo: &'a str, number: u64) -> BoxFuture<'a, Result<Polled, Error>>;
    /// Reviews, the requests still pending, and the newest events: read
    /// when a poll says something moved.
    #[allow(clippy::type_complexity)]
    fn rest<'a>(
        &'a self,
        repo: &'a str,
        number: u64,
    ) -> BoxFuture<'a, Result<(Vec<Review>, Vec<Reviewer>, Vec<Event>), Error>>;
    fn write<'a>(&'a self, repo: &'a str, number: u64, w: &'a Write) -> BoxFuture<'a, Result<Sent, Error>>;
    /// The repository's clone URLs, for matching a remote to a login (only
    /// Forgejo's `tea` logins are matched that way, so only Labs asks).
    fn repo_urls<'a>(&'a self, repo: &'a str) -> BoxFuture<'a, Result<Vec<String>, Error>>;

    // M37: issues. Defaults say the forge can't yet, so an adapter that
    // doesn't read issues needs nothing more.

    /// An issue (not a PR), and what changes when its timeline might have.
    fn issue<'a>(&'a self, repo: &'a str, number: u64) -> BoxFuture<'a, Result<(Item, String), Error>> {
        let _ = (repo, number);
        Box::pin(async { Err(Error::Http("issues aren't read from this forge yet".into())) })
    }
    /// An issue's newest events, and the pull requests that refer to it.
    #[allow(clippy::type_complexity)]
    fn issue_events<'a>(
        &'a self,
        repo: &'a str,
        number: u64,
    ) -> BoxFuture<'a, Result<(Vec<Event>, Vec<model::Linked>), Error>> {
        let _ = (repo, number);
        Box::pin(async { Err(Error::Http("issues aren't read from this forge yet".into())) })
    }
    /// The newest pull request from `branch` in the repository itself.
    fn pr_by_head<'a>(&'a self, repo: &'a str, branch: &'a str) -> BoxFuture<'a, Result<Option<model::Linked>, Error>> {
        let _ = (repo, branch);
        Box::pin(async { Err(Error::Http("this forge can't look a pull request up by branch yet".into())) })
    }
    /// Open an issue: its number, and where it is.
    fn new_issue<'a>(
        &'a self,
        repo: &'a str,
        title: &'a str,
        body: &'a str,
    ) -> BoxFuture<'a, Result<(u64, Sent), Error>> {
        let _ = (repo, title, body);
        Box::pin(async { Err(Error::Http("issues can't be opened on this forge yet".into())) })
    }
    /// The branch work starts from.
    fn default_branch<'a>(&'a self, repo: &'a str) -> BoxFuture<'a, Result<String, Error>> {
        let _ = repo;
        Box::pin(async { Err(Error::Http("this forge doesn't say its default branch yet".into())) })
    }
    /// The ways the repository lets a pull request be merged, in the
    /// `merge` method's words, when the forge says (UI audit #196).
    fn merge_styles<'a>(&'a self, repo: &'a str) -> BoxFuture<'a, Result<Option<Vec<String>>, Error>> {
        let _ = repo;
        Box::pin(async { Ok(None) })
    }
    /// Whether an open PR is in its branch's merge queue: `None` when the
    /// branch has no queue or the forge doesn't say (Arugula #878: GitHub).
    fn merge_queued<'a>(&'a self, repo: &'a str, number: u64) -> BoxFuture<'a, Result<Option<bool>, Error>> {
        let _ = (repo, number);
        Box::pin(async { Ok(None) })
    }
    /// What changed from one commit to another, file by file (Arugula
    /// #1789: the changes since a review).
    fn compare<'a>(&'a self, repo: &'a str, from: &'a str, to: &'a str) -> BoxFuture<'a, Result<PrFiles, Error>> {
        let _ = (repo, from, to);
        Box::pin(async { Err(Error::Http("this forge's changes between commits aren't read here yet".into())) })
    }
    /// A pull request's review threads (Arugula #1789).
    fn review_comments<'a>(&'a self, repo: &'a str, number: u64) -> BoxFuture<'a, Result<ReviewThreads, Error>> {
        let _ = (repo, number);
        Box::pin(async { Err(Error::Http("this forge's review threads aren't read here yet".into())) })
    }
    /// Reply in a review comment's thread (Arugula #1789).
    fn reply<'a>(&'a self, repo: &'a str, number: u64, to: u64, body: &'a str) -> BoxFuture<'a, Result<Sent, Error>> {
        let _ = (repo, number, to, body);
        Box::pin(async { Err(Error::Http("this forge's review threads can't be replied to here yet".into())) })
    }
    /// What stands between an open PR and its merge, and whether `me`'s
    /// approval counts (Arugula #1789: GitHub). `None` where the forge
    /// doesn't say.
    fn merge_gate<'a>(
        &'a self,
        repo: &'a str,
        number: u64,
        me: Option<&'a Me>,
    ) -> BoxFuture<'a, Result<Option<MergeGate>, Error>> {
        let _ = (repo, number, me);
        Box::pin(async { Ok(None) })
    }
    /// What a pull request changes, file by file (#1800: the Files tab).
    fn files<'a>(&'a self, repo: &'a str, number: u64) -> BoxFuture<'a, Result<PrFiles, Error>> {
        let _ = (repo, number);
        Box::pin(async { Err(Error::Http("this forge's changed files aren't read here yet".into())) })
    }
    /// Why it can only read (GitLab with no glab login), if it can't write.
    fn read_only(&self) -> Option<String> {
        None
    }
    /// Whether failed checks can be run again through the API.
    fn rerun_api(&self) -> bool {
        false
    }
    /// The rate limit as last heard, and any backing off (M38: GitHub).
    fn rate(&self) -> Option<RateLimit> {
        None
    }
    /// M40: make (`on`) or remove a repository webhook to this daemon:
    /// the forge's id for a new one.
    fn hook<'a>(
        &'a self,
        repo: &'a str,
        on: bool,
        rec: &'a live::HookRec,
    ) -> BoxFuture<'a, Result<Option<u64>, Error>> {
        let _ = (repo, on, rec);
        Box::pin(async { Err(Error::Http("this forge's webhooks don't come to the daemon".into())) })
    }
}

/// The HTTP client forge blocks (and M43's Managoat client) use: a
/// timeout, and Arugula's own User-Agent.
pub fn http() -> reqwest::Client {
    static C: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    C.get_or_init(|| {
        crate::roots::http()
            .timeout(Duration::from_secs(20))
            .user_agent(format!("arugula/{}", arugula_core::version::get()))
            .build()
            .expect("an HTTP client")
    })
    .clone()
}

// ---------------------------------------------------------------- the block

fn pr_kind() -> ItemKind {
    ItemKind::Pr
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Config {
    #[serde(default)]
    provider: Provider,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    api: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    login: Option<String>,
    repo: String,
    #[serde(default = "pr_kind")]
    kind: ItemKind,
    number: u64,
    /// The host to pick a login by (the remote's, or the link's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    host: Option<String>,
    /// The person's clone, for `diff` and `checkout`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dir: Option<String>,
    /// When the person last looked (mentions before it are seen).
    #[serde(default)]
    seen_ms: i64,
    /// The `done` they've seen (`merged`, `green:<sha>`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    done_ack: Option<String>,
    /// Events up to here are in the log.
    #[serde(default)]
    log_mark: i64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    drafts: Vec<Draft>,
    /// #1800: line comments held for the next review.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pending: Vec<Pending>,
    /// Arugula #1789: files marked viewed, each at its blob.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    viewed: Vec<Viewed>,
    /// M170: drafts that went up to the platform (a linked repo's), and
    /// the platform's id for each: the newest [`UPLOADED`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    uploaded: Vec<Uploaded>,
    /// M37: the agent working on this issue, its branch, and its PR.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    link: Option<AgentLink>,
    /// M37: a new issue (`number` 0 until it's on the forge).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    new: Option<NewIssue>,
    /// M172: the platform's item it's pinned to, on a linked repo: read
    /// from there after a restart, not from GitHub.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pin: Option<ForgePin>,
    /// Arugula #1789: opened to review it, so its Files lead.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    review: bool,
}

/// A draft the platform took (M170): the block's id for it, and the
/// platform's.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Uploaded {
    id: String,
    draft: String,
}

/// M172: how a pin stands with the platform.
#[derive(Default)]
struct Pinned {
    /// Since when the platform couldn't be reached, while it can't.
    down_since: Option<std::time::Instant>,
    /// When to look again for an item the mirror didn't have.
    look_again: Option<std::time::Instant>,
    /// What the last `/content` read left (see [`pin::read`]).
    content: Option<pin::Kept>,
    /// The platform's reads that failed in a row (#2130): the poll backs
    /// off by them.
    misses: u32,
}

/// M170: what the block knows of the platform's drafts, on a linked repo.
#[derive(Default)]
struct OnPlatform {
    /// Its link, while the repo's drafts are the platform's.
    link: Option<platform::Link>,
    /// The platform's waiting drafts on this item, as last read.
    drafts: Vec<arugula_control_wire::projects::ForgeDraft>,
    read: Option<std::time::Instant>,
    /// Why sending or dropping one here failed, by its id.
    errors: std::collections::HashMap<String, String>,
    /// The block's own drafts the platform refused: they stay here.
    refused: HashSet<String>,
    /// What was last logged, so a failure is said once.
    said: Option<String>,
}

pub struct ForgeBlock {
    ctx: BlockCtx,
    me: Weak<ForgeBlock>,
    /// Taken after `state` when both are held, never before: the mux's
    /// [`Block::summary`] holds `state` and takes `config`, and the other
    /// way round deadlocks it, and the whole daemon with it (#2035).
    config: Mutex<Config>,
    state: Mutex<ForgeState>,
    runner: tokio::sync::OnceCell<Result<Runner, String>>,
    adapter: Mutex<Option<Arc<dyn Adapter>>>,
    you: Mutex<Option<Me>>,
    fingerprint: Mutex<Option<String>>,
    /// The forge said the PR's branch has no merge queue: not asked again
    /// (Arugula #878).
    no_queue: std::sync::atomic::AtomicBool,
    /// The reason raised now: its kind and headline.
    raised: Mutex<Option<(ReasonKind, String)>>,
    /// The draft on the card now, and its ask's token.
    asking: Mutex<Option<(String, u64)>>,
    asking_lock: tokio::sync::Mutex<()>,
    logged: Mutex<HashSet<String>>,
    live: Live,
    wake: tokio::sync::Notify,
    /// M40: the webhook path's standing changed.
    relook: tokio::sync::Notify,
    reading: tokio::sync::Mutex<()>,
    next_draft: std::sync::atomic::AtomicU64,
    /// M170: the platform's drafts, and one sync with it at a time.
    platform: Mutex<OnPlatform>,
    syncing: tokio::sync::Mutex<()>,
    /// M172: the pin's standing.
    pinned: Mutex<Pinned>,
    restored_mark: i64,
    /// The review gate raised now, for the card that approves it.
    gate: Mutex<Option<Gate>>,
}

impl ForgeBlock {
    pub fn create(ctx: BlockCtx, config: Value) -> Result<Arc<dyn Block>, String> {
        // M203: a project's own issue is a pin onto the platform's.
        if native::pinned(&config).is_some() {
            return native::NativeIssue::create(ctx, config);
        }
        let mut config: Config = serde_json::from_value(config).map_err(|e| format!("forge config: {e}"))?;
        // Forgejo's and GitLab's are Labs'. One saved while Labs was on is
        // still brought back, as unavailable, and reads again when it is.
        let allowed = crate::lab_flags::forge_allowed(config.provider, &ctx.state_dir);
        if !ctx.restoring {
            allowed.clone()?;
        }
        config.repo = config.repo.trim_matches('/').to_owned();
        // GitLab's projects can sit in subgroups (group/sub/proj).
        let parts = config.repo.split('/').count();
        let fits = if config.provider == Provider::Gitlab { parts >= 2 } else { parts == 2 };
        if !fits || config.repo.split('/').any(str::is_empty) {
            return Err(format!("not a repository: {:?} (owner/name)", config.repo));
        }
        if config.number == 0 && !(config.kind == ItemKind::Issue && config.new.is_some()) {
            return Err("a forge block needs the PR's (or issue's) number".into());
        }
        if config.kind == ItemKind::Issue
            && let Some(n) = &config.new
            && config.number == 0
            && n.title.trim().is_empty()
        {
            return Err("a new issue needs a title".into());
        }
        let state = ForgeState {
            provider: config.provider,
            kind: config.kind,
            link: config.link.clone(),
            new: config.new.clone(),
            repo: config.repo.clone(),
            number: config.number,
            api: config.api.clone(),
            login: config.login.clone(),
            host: config.host.clone(),
            dir: config.dir.clone(),
            // A new issue an agent drafted has nothing to read until it's
            // sent; a person's is read once it's opened.
            loading: allowed.is_ok()
                && (config.number != 0
                    || config.new.as_ref().is_some_and(|n| !n.agent && n.status == DraftStatus::Waiting)),
            error: allowed.err(),
            pending: config.pending.clone(),
            viewed: config.viewed.clone(),
            review: config.review && config.kind == ItemKind::Pr,
            ..ForgeState::default()
        };
        crate::review::log(
            &ctx,
            &json!({ "e": "view", "repo": config.repo, "number": config.number, "api": config.api }),
        );
        let restored_mark = config.log_mark;
        let b = Arc::new_cyclic(|me| Self {
            gate: Mutex::new(None),
            restored_mark,
            ctx,
            me: me.clone(),
            config: Mutex::new(config),
            state: Mutex::new(state),
            runner: tokio::sync::OnceCell::new(),
            adapter: Mutex::new(None),
            you: Mutex::new(None),
            fingerprint: Mutex::new(None),
            no_queue: Default::default(),
            // As a workspace's: the first raise clears what a restart left.
            raised: Mutex::new(Some((ReasonKind::Input, String::new()))),
            asking: Mutex::new(None),
            asking_lock: tokio::sync::Mutex::new(()),
            logged: Mutex::new(HashSet::new()),
            live: Live::default(),
            wake: tokio::sync::Notify::new(),
            relook: tokio::sync::Notify::new(),
            reading: tokio::sync::Mutex::new(()),
            next_draft: std::sync::atomic::AtomicU64::new(now_ms()),
            platform: Mutex::default(),
            syncing: tokio::sync::Mutex::new(()),
            pinned: Mutex::default(),
        });
        b.sync_drafts();
        live::register(Arc::downgrade(&b));
        let me = b.clone();
        crate::task::spawn_on(&b.ctx.rt, async move { me.run().await });
        Ok(b)
    }

    fn repo(&self) -> (String, u64) {
        let c = self.config.lock().unwrap();
        (c.repo.clone(), c.number)
    }

    /// M40: what pokes are matched on: (provider, host, repo, number).
    pub fn live_key(&self) -> (Provider, String, String, u64) {
        let c = self.config.lock().unwrap();
        let api_host = || {
            c.api.as_deref().map(|a| {
                if c.provider == Provider::Github {
                    github::host_of_api(a)
                } else {
                    login::url_host(a).unwrap_or_default()
                }
            })
        };
        let host = c.host.clone().or_else(api_host).unwrap_or_default().to_ascii_lowercase();
        let host =
            if c.provider == Provider::Github && github::is_github_host(&host) { "github.com".into() } else { host };
        (c.provider, host, c.repo.clone(), c.number)
    }

    pub fn is_closed(&self) -> bool {
        self.live.closed()
    }

    /// Something changed on the forge: poll now.
    pub fn poked(&self) {
        self.state.lock().unwrap().pokes += 1;
        self.wake.notify_one();
    }

    /// The webhook path's standing changed: clients redraw, and the poll
    /// loop looks at its interval again.
    pub fn live_changed(&self) {
        self.relook.notify_one();
        self.ctx.changed();
    }

    fn standing(&self) -> live::Standing {
        let (p, host, repo, _) = self.live_key();
        live::standing(p, &host, &repo)
    }

    /// `live {on}` sent: make or remove the webhook with the owner's login.
    async fn set_hook(&self, a: &Arc<dyn Adapter>, on: bool) -> Result<Sent, Error> {
        let (p, host, repo, _) = self.live_key();
        if p == Provider::Github {
            return Err(Error::Http(
                "GitHub's live updates come through Arugula cloud's GitHub App: join control (`arugulad join`), sign in there with GitHub and install the App; there's no webhook to make here".into(),
            ));
        }
        let had = live::hook_of(p, &host, &repo);
        if on {
            if had.as_ref().is_some_and(|r| r.id.is_some()) {
                return Ok(Sent { url: None, said: "live updates were already on".into() });
            }
            let mut rec = live::new_hook(p, &host, &repo).map_err(Error::Http)?;
            rec.id = a.hook(&repo, true, &rec).await?;
            live::keep_hook(p, &host, &repo, Some(rec)).map_err(Error::Http)?;
            self.relook.notify_one();
            Ok(Sent { url: None, said: "turned on live updates (a webhook to this daemon)".into() })
        } else {
            let Some(rec) = had else { return Ok(Sent { url: None, said: "live updates were off".into() }) };
            if rec.id.is_some() {
                a.hook(&repo, false, &rec).await?;
            }
            live::keep_hook(p, &host, &repo, None).map_err(Error::Http)?;
            self.relook.notify_one();
            Ok(Sent { url: None, said: "turned off live updates (the webhook is gone)".into() })
        }
    }

    async fn runner(&self) -> Result<Runner, String> {
        self.runner.get_or_init(|| async { Runner::user(&self.ctx).await }).await.clone()
    }

    /// The adapter, once a login is known: from config, or resolved.
    async fn connect(&self) -> Result<Arc<dyn Adapter>, String> {
        // Forgejo's and GitLab's are Labs': a block of theirs reads nothing
        // (and writes nothing) where Labs is off, and does again when it is
        // on.
        let provider = self.config.lock().unwrap().provider;
        crate::lab_flags::forge_allowed(provider, &self.ctx.state_dir)?;
        if let Some(a) = self.adapter.lock().unwrap().clone() {
            return Ok(a);
        }
        if provider == Provider::Gitlab {
            return self.connect_gitlab().await;
        }
        let runner = self.runner().await?;
        if let Some(a) = self.connect_github(&runner).await? {
            return Ok(a);
        }
        self.connect_tea(runner).await
    }

    fn attach(&self, name: String, api: String, a: Arc<dyn Adapter>) -> Arc<dyn Adapter> {
        {
            let mut c = self.config.lock().unwrap();
            c.login = Some(name.clone());
            c.api = Some(api.clone());
        }
        {
            let mut st = self.state.lock().unwrap();
            st.provider = self.config.lock().unwrap().provider;
            st.login = Some(name.clone());
            st.api = Some(api);
            st.logins.clear();
        }
        info!(pane = self.ctx.id, login = name, "forge block connected");
        *self.adapter.lock().unwrap() = Some(a.clone());
        a
    }

    /// M38: a GitHub block reads with `gh`'s login for its host. A host
    /// that isn't github.com's is GitHub Enterprise when `gh` is logged in
    /// there (asked once, when the block has no login yet).
    async fn connect_github(&self, runner: &Runner) -> Result<Option<Arc<dyn Adapter>>, String> {
        let (provider, host, api, login) = {
            let c = self.config.lock().unwrap();
            (c.provider, c.host.clone(), c.api.clone(), c.login.clone())
        };
        let host = match provider {
            Provider::Github => login
                .clone()
                .or(host)
                .or_else(|| api.as_deref().map(github::host_of_api))
                .unwrap_or("github.com".into()),
            Provider::Gitlab => return Ok(None),
            Provider::Forgejo => {
                let Some(h) = host.filter(|_| login.is_none()) else { return Ok(None) };
                if github::is_github_host(&h) || !github::knows(runner, &h).await {
                    return Ok(None);
                }
                let mut c = self.config.lock().unwrap();
                c.provider = Provider::Github;
                c.api = Some(github::api_for(&h));
                h
            }
        };
        let api = match (provider, api) {
            (Provider::Github, Some(a)) => a,
            _ => github::api_for(&host),
        };
        let repo = self.config.lock().unwrap().repo.clone();
        let token = github::GhToken::new(runner.clone(), &host).for_repo(&repo);
        let a: Arc<dyn Adapter> = Arc::new(github::client(&api, token));
        Ok(Some(self.attach(host, api, a)))
    }

    async fn run(self: Arc<Self>) {
        self.start_new().await;
        self.read(true).await;
        self.sync_platform(true).await;
        self.raise_draft().await;
        loop {
            let (fast, slow) = intervals();
            let wants = self.raised.lock().unwrap().as_ref().is_some_and(|(_, h)| !h.is_empty());
            let (p, host, repo, _) = self.live_key();
            let healthy = live::fresh(&live::key(p, &host, &repo));
            let (pinned, settled) = {
                let st = self.state.lock().unwrap();
                let state = st.pr.as_ref().map(|p| p.item.state).or(st.issue.as_ref().map(|i| i.item.state));
                (st.pin.is_some(), state.is_some_and(|s| s != ItemState::Open))
            };
            // Only a block with a pin backs off: an unpinned one reads GitHub.
            let misses = if self.config.lock().unwrap().pin.is_some() { self.pinned.lock().unwrap().misses } else { 0 };
            let wait = if pinned || misses > 0 {
                // M172: a pin (or one whose platform is failing) reads the
                // platform, at its pace (#2130).
                pinned_wait(fast, slow, self.live.drawn() || wants, settled, misses)
            } else if let Some(left) = healthy {
                // M40: pokes say when to read; poll slowly meanwhile, and
                // look again when the webhook path would go quiet.
                slow.min(left + Duration::from_millis(20))
            } else if self.live.drawn() || wants {
                fast
            } else if self.waits_for_pr() {
                // M37: an agent works on it; its PR shows within a minute.
                slow.min(LINKED)
            } else {
                slow
            };
            tokio::select! {
                _ = tokio::time::sleep(wait) => {}
                _ = self.wake.notified() => {}
                // The webhook path's standing changed: work the wait out again.
                _ = self.relook.notified() => {
                    self.ctx.changed();
                    continue;
                }
            }
            if self.live.closed() {
                break;
            }
            self.read(false).await;
            self.sync_platform(false).await;
        }
    }

    fn fail(&self, e: String) {
        {
            let mut st = self.state.lock().unwrap();
            st.loading = false;
            st.error = Some(e);
            st.updated_ms = now_ms();
        }
        self.ctx.changed();
    }

    /// A read that failed: the error names the forge, host and item it
    /// tried (https://app.arugula.io/issues/iss_96d13b3ceb03e938a263a8750fabc090), so a GitHub
    /// block that can't be read never reads as a missing `tea`.
    fn read_failed(&self, e: impl std::fmt::Display) {
        self.fail(format!("{}: {e}", self.tried()))
    }

    /// `GitHub: o/r#7`, `GitHub (ghe.example): o/r#7`, `Forgejo (git.example): o/r#7`.
    fn tried(&self) -> String {
        let (p, host, repo, n) = self.live_key();
        let forge = match p {
            Provider::Github => "GitHub",
            Provider::Forgejo => "Forgejo",
            Provider::Gitlab => "GitLab",
        };
        let on = match (p, host.as_str()) {
            (_, "") | (Provider::Github, "github.com") | (Provider::Gitlab, "gitlab.com") => String::new(),
            (_, h) => format!(" ({h})"),
        };
        format!("{forge}{on}: {repo}#{n}")
    }

    /// A poll, and a whole read when something moved (or `force`).
    async fn read(&self, force: bool) {
        let _one = self.reading.lock().await;
        if self.live.closed() {
            return;
        }
        let (repo, number) = self.repo();
        // M37: a new issue isn't on the forge yet: nothing to read.
        if number == 0 {
            return;
        }
        // M172: a linked repo's item is the platform's.
        if self.read_pinned().await {
            return;
        }
        // Labs' refusal says why on its own; anything else names the forge.
        let provider = self.config.lock().unwrap().provider;
        if let Err(e) = crate::lab_flags::forge_allowed(provider, &self.ctx.state_dir) {
            return self.fail(e);
        }
        let a = match self.connect().await {
            Ok(a) => a,
            Err(e) => return self.read_failed(e),
        };
        if self.you.lock().unwrap().is_none() {
            match a.me().await {
                Ok(m) => {
                    self.state.lock().unwrap().me = Some(m.login.clone()).filter(|l| !l.is_empty());
                    *self.you.lock().unwrap() = Some(m);
                }
                Err(e) => warn!(pane = self.ctx.id, error = %e, "who am I on the forge"),
            }
        }
        if self.config.lock().unwrap().kind == ItemKind::Issue {
            return self.read_issue(a, force).await;
        }
        let polled = match a.poll(&repo, number).await {
            Ok(p) => p,
            Err(Error::Denied(e)) => {
                *self.adapter.lock().unwrap() = None;
                return self.read_failed(format!("the forge refused the login: {e}"));
            }
            Err(e) => return self.read_failed(e),
        };
        let had = self.state.lock().unwrap().pr.clone();
        let moved = force || had.is_none() || self.fingerprint.lock().unwrap().as_deref() != Some(&polled.fingerprint);
        let (reviews, requested, events) = if moved {
            match a.rest(&repo, number).await {
                Ok(r) => r,
                Err(e) => return self.read_failed(e),
            }
        } else {
            let h = had.clone().unwrap_or_default();
            (h.reviews, h.item.requested, h.events)
        };
        // UI audit #196, #427: how the repository lets it be merged, so
        // Merge offers only those. Read again with the rest (a cached
        // answer costs nothing), and on every poll until the block has an
        // answer: a read that isn't "moved" (a block back after a restart,
        // an unchanged PR, an ask that failed) must not leave Merge guessing.
        let styles = if polled.item.state == ItemState::Open && (moved || !self.has_merge_styles()) {
            Some(self.read_merge_styles(&*a, &repo).await)
        } else {
            None
        };
        // Arugula #878: whether it's in the merge queue, which REST doesn't
        // say and which needn't move the fingerprint: asked on each poll of
        // an open PR that isn't a draft, until the forge says its branch has
        // no queue. A failed ask keeps what the block last had.
        use std::sync::atomic::Ordering::Relaxed;
        // Arugula #1789: and whether the branch has one at all, for the
        // Merge sheet to say what Merge will do.
        let mut has_queue = self.no_queue.load(Relaxed).then_some(false);
        let queued = if polled.item.state == ItemState::Open && !polled.item.draft && !self.no_queue.load(Relaxed) {
            match a.merge_queued(&repo, number).await {
                Ok(Some(q)) => {
                    has_queue = Some(true);
                    q
                }
                Ok(None) => {
                    self.no_queue.store(true, Relaxed);
                    has_queue = Some(false);
                    false
                }
                Err(e) => {
                    warn!(pane = self.ctx.id, error = %e, "is it in the merge queue");
                    had.as_ref().is_some_and(|h| h.item.queued)
                }
            }
        } else {
            false
        };
        // Arugula #1789: why it won't merge yet, and whether your approval
        // counts: one GraphQL read, only while it's drawn, when it moved or
        // hasn't been read. A failed read keeps what the block had.
        let open = polled.item.state == ItemState::Open && !polled.item.draft;
        let had_gate = self.state.lock().unwrap().gate.clone();
        let gate = if !open {
            None
        } else if self.live.drawn() && (moved || had_gate.is_none()) {
            let me = self.you.lock().unwrap().clone();
            match a.merge_gate(&repo, number, me.as_ref()).await {
                Ok(g) => g,
                Err(e) => {
                    warn!(pane = self.ctx.id, error = %e, "what stands before its merge");
                    had_gate
                }
            }
        } else {
            had_gate
        };
        *self.fingerprint.lock().unwrap() = Some(polled.fingerprint);
        let mut item = polled.item;
        item.requested = requested;
        item.queued = queued;
        let rollup = model::rollup(&polled.checks);
        let pr = Pr { item, reviews, checks: polled.checks, rollup, events };
        self.log_events(&pr.events);
        {
            let mut st = self.state.lock().unwrap();
            st.loading = false;
            st.error = None;
            st.polls += 1;
            if moved {
                st.reads += 1;
            }
            st.updated_ms = now_ms();
            st.read_only = a.read_only();
            st.rerun = rerun(&pr, a.rerun_api() && st.read_only.is_none());
            st.rate = a.rate();
            if let Some(s) = styles {
                st.merge_styles = Some(s);
            }
            st.gate = gate;
            if has_queue.is_some() {
                st.merge_queue = has_queue;
            }
            st.pr = Some(pr);
        }
        self.after_read(had.is_none());
    }

    /// Whether the block knows how the repository lets a PR be merged.
    /// Empty is asked and unanswered (the forge doesn't say, the login can
    /// only read, or the ask failed), so it is asked again.
    fn has_merge_styles(&self) -> bool {
        self.state.lock().unwrap().merge_styles.as_ref().is_some_and(|s| !s.is_empty())
    }

    /// The repository's merge methods for the block's state (#427): the
    /// forge's, or what the block already had when it can't ask now, or
    /// empty, which Merge reads as "any the forge enforces".
    async fn read_merge_styles(&self, a: &dyn Adapter, repo: &str) -> Vec<String> {
        let had = self.state.lock().unwrap().merge_styles.clone().unwrap_or_default();
        if a.read_only().is_some() {
            return had;
        }
        match a.merge_styles(repo).await {
            Ok(s) => s.unwrap_or(had),
            Err(e) => {
                warn!(pane = self.ctx.id, error = %e, "the repository's merge methods");
                had
            }
        }
    }

    /// What every read ends with: what's seen, and what's raised.
    fn after_read(&self, first: bool) {
        if self.live.drawn() {
            self.look();
        } else if first && !self.ctx.restoring {
            // `done` is for a change: a PR opened already merged (or
            // green) is seen as it is. After a restart, what changed while
            // the daemon was down still is one.
            let done = self.wants().into_iter().find_map(|w| match w {
                Want::Done { key, .. } => Some(key),
                _ => None,
            });
            let mut c = self.config.lock().unwrap();
            if c.done_ack.is_none() {
                c.done_ack = done;
            }
        }
        self.raise();
        self.ctx.changed();
    }

    /// Events not yet in the log go there (those up to the mark it had when
    /// made were logged before a restart).
    fn log_events(&self, events: &[Event]) {
        let mut logged = self.logged.lock().unwrap();
        let mut top = self.config.lock().unwrap().log_mark;
        for e in events {
            if !logged.insert(e.id.clone()) || (self.restored_mark > 0 && e.at <= self.restored_mark) {
                continue;
            }
            crate::review::log(&self.ctx, &json!({ "e": "event", "event": e, "line": e.line() }));
            top = top.max(e.at);
        }
        self.config.lock().unwrap().log_mark = top;
    }

    /// The person looks at it now: mentions so far are seen, and so is
    /// what's done.
    fn look(&self) {
        let done = self.wants().into_iter().find_map(|w| match w {
            Want::Done { key, .. } => Some(key),
            _ => None,
        });
        let mut c = self.config.lock().unwrap();
        c.seen_ms = now_ms() as i64;
        if done.is_some() {
            c.done_ack = done;
        }
    }

    fn wants(&self) -> Vec<Want> {
        let st = self.state.lock().unwrap();
        let Some(me) = self.you.lock().unwrap().clone() else { return vec![] };
        let seen = self.config.lock().unwrap().seen_ms;
        if let Some(issue) = st.issue.as_ref() {
            return model::issue_attention(issue, &me, seen);
        }
        let Some(pr) = st.pr.as_ref() else { return vec![] };
        model::attention(pr, &me, seen)
    }

    /// The item's link and title (a PR's or an issue's).
    fn headline(&self) -> (String, String) {
        let st = self.state.lock().unwrap();
        match (st.pr.as_ref(), st.issue.as_ref()) {
            (Some(p), _) => (p.item.url.clone(), p.item.title.clone()),
            (None, Some(i)) => (i.item.url.clone(), i.item.title.clone()),
            (None, None) => (String::new(), String::new()),
        }
    }

    /// The reason for the most pressing want, as `(state, reason)`.
    fn top(&self, wants: &[Want]) -> Option<(Attention, Reason)> {
        let (repo, number, api, ack) = {
            let c = self.config.lock().unwrap();
            (c.repo.clone(), c.number, c.api.clone().unwrap_or_default(), c.done_ack.clone())
        };
        let (url, title) = self.headline();
        let bundle = format!("forge:{}/{repo}", arugula_proto::host_of(&api));
        let plain = |kind: ReasonKind, why: &str| Reason {
            kind,
            since_ms: now_ms(),
            headline: format!("{repo}#{number} {why}: {title}"),
            command: None,
            exit: None,
            duration_ms: None,
            bundle: Some(bundle.clone()),
            ask: None,
            gate: None,
            diff: None,
            actions: vec![Action::Dismiss],
        };
        let w = wants.iter().find(|w| !matches!(w, Want::Done { key, .. } if Some(key) == ack.as_ref()))?;
        Some(match w {
            Want::Review { why } => {
                let gate = Gate {
                    member: repo.clone(),
                    op: format!("#{number}"),
                    gate: "review".into(),
                    env: None,
                    since: None,
                    expires: None,
                    approvals: 0,
                    needed: 1,
                    command: Some(format!("arugula call %{} review '{{\"event\":\"approve\"}}'", self.ctx.id)),
                    source: GateSource::Forge { api, url, number },
                    why: None,
                };
                *self.gate.lock().unwrap() = Some(gate.clone());
                let mut r = crate::gate::reason(&[gate])?;
                r.headline = format!("{repo}#{number} {why}: {title}");
                (Attention::NeedsInput, r)
            }
            Want::Failed { why, .. } => {
                // Like a failed command, it's `done` with a `failed` reason;
                // Forgejo can't rerun, so there's no `rerun` action. GitLab
                // retries the pipeline (`rerun_checks`).
                let mut r = plain(ReasonKind::Failed, why);
                r.bundle = Some(format!("failed:{bundle}"));
                if self.state.lock().unwrap().rerun.as_ref().is_some_and(|v| v.api) {
                    r.actions.insert(0, Action::Rerun);
                }
                (Attention::Done, r)
            }
            Want::Changes { why } | Want::Mention { why, .. } | Want::Assigned { why } => {
                (Attention::NeedsInput, plain(ReasonKind::Input, why))
            }
            Want::Done { why, .. } => (Attention::Done, plain(ReasonKind::Done, why)),
        })
    }

    /// Ask for attention for what it wants now, once per change.
    fn raise(&self) {
        let wants = self.wants();
        {
            let mut st = self.state.lock().unwrap();
            st.wants = wants
                .iter()
                .map(|w| ForgeWant {
                    kind: match w {
                        Want::Review { .. } => ForgeWantKind::Review,
                        Want::Failed { .. } => ForgeWantKind::Failed,
                        Want::Changes { .. } => ForgeWantKind::Changes,
                        Want::Mention { .. } => ForgeWantKind::Mention,
                        Want::Done { .. } => ForgeWantKind::Done,
                        Want::Assigned { .. } => ForgeWantKind::Assigned,
                    },
                    why: w.why().to_owned(),
                })
                .collect();
        }
        let top = self.top(&wants);
        // A draft on the card holds the block's attention; a `done` or
        // `failed` (which aren't needs-input) waits for it to settle.
        if self.asking.lock().unwrap().is_some() && top.as_ref().is_some_and(|(a, _)| *a == Attention::Done) {
            return;
        }
        let now = top.as_ref().map(|(_, r)| (r.kind, r.headline.clone()));
        let mut raised = self.raised.lock().unwrap();
        if *raised == now {
            return;
        }
        // A different kind replaces the reason: let go of the old one first
        // (the multiplexer keeps a needs-input reason over a newer input).
        if let Some((old, _)) = raised.as_ref()
            && now.as_ref().is_none_or(|(k, _)| k != old)
        {
            self.ctx.clear(*old);
            if *old == ReasonKind::Input {
                // ...and what a restart may have left of the others.
                for k in [ReasonKind::Gate, ReasonKind::Failed, ReasonKind::Done] {
                    if now.as_ref().is_none_or(|(n, _)| *n != k) {
                        self.ctx.clear(k);
                    }
                }
            }
        }
        if let Some((state, r)) = top {
            info!(pane = self.ctx.id, kind = ?r.kind, "forge attention");
            self.ctx.reason(state, r);
        }
        *raised = now;
    }

    /// Raise it again from scratch (after a draft's card closed, which
    /// leaves the block idle).
    fn reassert(&self) {
        let old = self.raised.lock().unwrap().take();
        if let Some((k, _)) = old {
            *self.raised.lock().unwrap() = Some((k, String::new()));
        }
        self.raise();
    }

    // ------------------------------------------------------------ writes

    /// A write: an agent's becomes a draft; a person's goes out now.
    async fn write(&self, method: &str, mut args: Value, by: Option<String>) -> Result<Value, String> {
        let agent = is_agent(&args, by.as_deref());
        // #1800: a person's review sends the line comments held for it, and
        // they're let go once it's out.
        let held: Vec<Pending> = if method == "review" && !agent && args["comments"].is_null() {
            self.config.lock().unwrap().pending.clone()
        } else {
            Vec::new()
        };
        if !held.is_empty() {
            if !args.is_object() {
                args = json!({});
            }
            args["comments"] = json!(held.iter().map(|p| &p.comment).collect::<Vec<_>>());
            // Against the head they were written on; written on several
            // heads, the one now (a gone line is said below).
            let first = held[0].head.clone();
            let head = if held.iter().all(|p| p.head == first) { first } else { self.head() };
            if let Some(h) = head {
                args["commit"] = json!(h);
            }
        }
        let mut w = Write::from_call(method, &args)?;
        // An agent's line comments are on the head it read.
        if let Write::Review { comments, commit: commit @ None, .. } = &mut w
            && !comments.is_empty()
        {
            *commit = self.head();
        }
        if let Some(why) = self.adapter.lock().unwrap().as_ref().and_then(|a| a.read_only()) {
            return Err(why);
        }
        if agent {
            let id = format!("d{}", self.next_draft.fetch_add(1, std::sync::atomic::Ordering::SeqCst));
            // MCP names its client; the CLI under an agent runs as the
            // owner, so "an agent" is all that's known.
            let by = by.filter(|b| b.starts_with("mcp:")).unwrap_or_else(|| "an agent".into());
            info!(pane = self.ctx.id, id, by, what = w.what(), "forge draft");
            // The agent saying "now" ends its hold (#495).
            if matches!(w, Write::Merge { .. }) {
                self.drop_hold();
            }
            crate::review::log(&self.ctx, &json!({ "e": "drafted", "id": id, "by": by, "write": w }));
            let d = Draft {
                id: id.clone(),
                write: w,
                by,
                at_ms: now_ms(),
                status: DraftStatus::Waiting,
                settled_by: None,
                settled_ms: None,
                url: None,
                error: None,
            };
            // M170: on a linked repo the platform keeps it; when it can't
            // be reached, the block does, and it goes up later.
            let id = match self.draft_on_platform(&d).await {
                Some(on) => on,
                None => {
                    self.config.lock().unwrap().drafts.push(d);
                    id
                }
            };
            self.sync_drafts();
            self.ctx.changed();
            if let Some(me) = self.me.upgrade() {
                crate::task::spawn_on(&self.ctx.rt, async move { me.raise_draft().await });
            }
            let waiting = self.state.lock().unwrap().drafts.iter().filter(|d| d.status == DraftStatus::Waiting).count();
            return to_value(Drafted {
                draft: id,
                status: DraftStatus::Waiting,
                queued: waiting as u64,
                note: "a person sends, edits or drops it; read_forge (or describe) shows what became of it".into(),
            });
        }
        // Approving the review asked of you (the rail's `allow`): its card
        // closes saying who.
        let gate = args["key"].as_str().and_then(|k| self.gate.lock().unwrap().clone().filter(|g| g.key() == k));
        let sent = match self.send(&w, by.as_deref(), None).await {
            Ok(sent) => sent,
            // Refused: the held comments stay, each saying why.
            Err(e) if !held.is_empty() => return Err(self.not_sent(&held, e).await),
            Err(e) => return Err(e),
        };
        if !held.is_empty() {
            for p in &held {
                self.log_line_comment(p);
            }
            self.set_pending(|p| p.retain(|c| !held.iter().any(|h| h.id == c.id)));
        }
        to_value(Written { sent: w.what().into(), url: sent.url, said: sent.said, by, gate })
    }

    // ------------------------------------------------------------ line comments

    /// `line_comment {path, line, side?, body}`: held on the block until the
    /// next review sends it (#1800). An agent's go in its review's draft.
    fn line_comment(&self, args: Value, by: Option<String>) -> Result<Value, String> {
        if is_agent(&args, by.as_deref()) {
            return Err(
                "an agent's line comments go in its review: draft kind review with line_comments, which a person sends"
                    .into(),
            );
        }
        let c: LineComment = serde_json::from_value(args).map_err(|e| {
            format!("line_comment needs {{\"path\", \"line\", \"side\"?: \"left\" | \"right\", \"body\"}}: {e}")
        })?;
        line_ok(&c)?;
        let id = format!("c{}", self.next_draft.fetch_add(1, std::sync::atomic::Ordering::SeqCst));
        crate::review::log(&self.ctx, &json!({ "e": "line_comment", "id": id, "by": by, "comment": c }));
        let p = Pending { id, comment: c, by, at_ms: now_ms(), head: self.head(), error: None };
        Ok(self.set_pending(|all| all.push(p)))
    }

    /// The PR's head commit, as last read.
    fn head(&self) -> Option<String> {
        let st = self.state.lock().unwrap();
        st.pr.as_ref().map(|p| p.item.head.sha.clone()).filter(|s| !s.is_empty())
    }

    /// A review with held comments was refused (#1800): the comments whose
    /// line isn't in the diff now say so, or, when none is gone, each says
    /// what the forge said. All stay held. The answer names the gone ones.
    async fn not_sent(&self, held: &[Pending], e: String) -> String {
        let (repo, number) = self.repo();
        let files = match self.connect().await {
            Ok(a) => a.files(&repo, number).await.ok(),
            Err(_) => None,
        };
        let gone: Vec<&Pending> =
            files.as_ref().map(|f| held.iter().filter(|p| !in_diff(f, &p.comment)).collect()).unwrap_or_default();
        let why = |p: &Pending| -> String {
            if gone.iter().any(|g| g.id == p.id) {
                "its line isn't in the diff any more".into()
            } else if gone.is_empty() {
                e.clone()
            } else {
                String::new()
            }
        };
        self.set_pending(|all| {
            for p in all.iter_mut().filter(|p| held.iter().any(|h| h.id == p.id)) {
                p.error = Some(why(p)).filter(|w| !w.is_empty());
            }
        });
        if gone.is_empty() {
            return format!("{e} (the line comments are still held)");
        }
        let named: Vec<String> =
            gone.iter().map(|p| format!("{} ({}:{})", p.id, p.comment.path, p.comment.line)).collect();
        format!(
            "not sent: {} {} in the diff any more; remove {} (unpend) or review without {}. The forge said: {e}",
            named.join(", "),
            if gone.len() == 1 { "isn't" } else { "aren't" },
            if gone.len() == 1 { "it" } else { "them" },
            if gone.len() == 1 { "it" } else { "them" },
        )
    }

    /// A sent line comment in the block's log, with who wrote it: the
    /// review went out as the owner's login.
    fn log_line_comment(&self, p: &Pending) {
        let c = &p.comment;
        let side = if c.side == Side::Left { " (old)" } else { "" };
        let text = format!("a line comment on {}:{}{side}: {}", c.path, c.line, c.body.lines().next().unwrap_or(""));
        if let Ok(mut l) = self.ctx.log() {
            let at = l.end();
            let _ = l.record(
                at,
                crate::store::Event::Command {
                    at_ms: now_ms(),
                    text: Some(text),
                    cwd: None,
                    by: p.by.clone(),
                    kind: HistoryKind::Action,
                },
            );
            let _ = l.record(at, crate::store::Event::End { at_ms: now_ms(), exit: Some(0) });
        }
    }

    /// `unpend {id}`: drop a held line comment.
    fn unpend(&self, args: Value) -> Result<Value, String> {
        let id = args["id"].as_str().ok_or("unpend needs {\"id\": ID} (pending lists them)")?.to_owned();
        if !self.config.lock().unwrap().pending.iter().any(|p| p.id == id) {
            return Err(format!("no line comment {id} is waiting"));
        }
        Ok(self.set_pending(|all| all.retain(|p| p.id != id)))
    }

    /// `viewed {path, sha, on?}`: mark a file viewed at its blob, or not
    /// (`on: false`) (Arugula #1789). Kept on the block, so every client
    /// sees it; a push that changes the file changes its blob, so the
    /// mark no longer matches.
    fn viewed(&self, args: Value) -> Result<Value, String> {
        let path =
            args["path"].as_str().filter(|p| !p.is_empty()).ok_or("viewed needs {\"path\", \"sha\", \"on\"?}")?;
        let on = args["on"] != false;
        let sha = args["sha"].as_str().filter(|s| !s.is_empty());
        if on && sha.is_none() {
            return Err("viewed needs the file's sha (files lists it)".into());
        }
        let now = {
            let mut c = self.config.lock().unwrap();
            c.viewed.retain(|v| v.path != path);
            if let Some(sha) = sha.filter(|_| on) {
                c.viewed.push(Viewed { path: path.to_owned(), sha: sha.to_owned() });
            }
            c.viewed.clone()
        };
        self.state.lock().unwrap().viewed = now.clone();
        self.ctx.changed();
        Ok(json!({ "viewed": now }))
    }

    /// Change the held line comments, keep them, and say what's held.
    fn set_pending(&self, f: impl FnOnce(&mut Vec<Pending>)) -> Value {
        let now = {
            let mut c = self.config.lock().unwrap();
            f(&mut c.pending);
            c.pending.clone()
        };
        self.state.lock().unwrap().pending = now.clone();
        self.ctx.changed();
        json!(PendingList { pending: now })
    }

    /// `files`: what the PR changes, read from the forge.
    /// With `since` (a commit, Arugula #1789), what changed from it to the
    /// head: the changes since the person's last review.
    async fn files(&self, args: Value) -> Result<Value, String> {
        let a = self.connect().await?;
        let (repo, number) = self.repo();
        let since = args["since"].as_str().filter(|s| !s.is_empty());
        let Some(since) = since else {
            return to_value(a.files(&repo, number).await.map_err(|e| e.to_string())?);
        };
        if !(7..=64).contains(&since.len()) || !since.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!("since is a commit's sha, not {since:?}"));
        }
        let head = self.head().ok_or("its head isn't read yet: refresh, then ask again")?;
        to_value(a.compare(&repo, since, &head).await.map_err(|e| e.to_string())?)
    }

    /// `threads`: the PR's review comments, for its Files (Arugula #1789).
    async fn threads(&self) -> Result<Value, String> {
        let a = self.connect().await?;
        let (repo, number) = self.repo();
        to_value(a.review_comments(&repo, number).await.map_err(|e| e.to_string())?)
    }

    /// `reply {to, body}`: reply in a review thread (Arugula #1789), sent
    /// at once with the owner's login, so only a person may: an agent's
    /// word goes in a comment or review draft, which a person sends.
    async fn reply(&self, args: Value, by: Option<String>) -> Result<Value, String> {
        if is_agent(&args, by.as_deref()) {
            return Err("a reply goes out as the person: an agent drafts a comment or review instead".into());
        }
        let to = args["to"].as_u64().ok_or("reply needs {\"to\": the comment's id, \"body\"}")?;
        let body = args["body"].as_str().map(str::trim).filter(|b| !b.is_empty()).ok_or("reply needs a body")?;
        let a = self.connect().await?;
        if let Some(why) = a.read_only() {
            return Err(why);
        }
        let (repo, number) = self.repo();
        let r = a.reply(&repo, number, to, body).await.map_err(|e| e.to_string());
        crate::review::log(&self.ctx, &json!({ "e": "reply", "to": to, "by": by, "ok": r.is_ok() }));
        let sent = r?;
        self.state.lock().unwrap().said = Some(format!("{} by {}", sent.said, by.as_deref().unwrap_or("the owner")));
        Ok(json!({ "url": sent.url, "said": sent.said }))
    }

    /// Send a write as the owner's login, saying who sent it (and who
    /// drafted it).
    async fn send(&self, w: &Write, by: Option<&str>, drafted: Option<&str>) -> Result<Sent, String> {
        let a = self.connect().await?;
        let (repo, number) = self.repo();
        let r = match w {
            Write::Live { on } => self.set_hook(&a, *on).await,
            _ => a.write(&repo, number, w).await,
        }
        .map_err(|e| e.to_string());
        self.log_write(w, by, drafted, &r);
        let sent = r?;
        self.state.lock().unwrap().said = Some(format!("{} by {}", sent.said, by.unwrap_or("the owner")));
        // What it changed, read now.
        if let Some(me) = self.me.upgrade() {
            crate::task::spawn_on(&self.ctx.rt, async move { me.read(true).await });
        }
        Ok(sent)
    }

    /// A write in the block's log, as a command with who did it (and who
    /// drafted it): one this block sent, or (M168) one control asked this
    /// machine to send on its item.
    pub(crate) fn log_write(&self, w: &Write, by: Option<&str>, drafted: Option<&str>, r: &Result<Sent, String>) {
        let (repo, number) = self.repo();
        let ok = r.is_ok();
        let url = r.as_ref().ok().and_then(|s| s.url.clone());
        let err = r.as_ref().err().cloned();
        crate::review::log(
            &self.ctx,
            &json!({ "e": "sent", "write": w, "by": by, "drafted_by": drafted, "ok": ok, "url": url, "error": err }),
        );
        if let Ok(mut l) = self.ctx.log() {
            let at = l.end();
            // "A merge on …" that exited 0 reads as merged; a queued one hasn't.
            let what = r.as_ref().ok().map(|s| s.said.as_str()).filter(|s| s.contains(QUEUED)).unwrap_or(w.what());
            let mut text = format!("{what} on {repo}#{number}");
            if let Some(d) = drafted {
                text.push_str(&format!(" (drafted by {d})"));
            }
            if let Some(b) = w.body() {
                text.push_str(&format!(": {}", b.lines().next().unwrap_or("")));
            }
            let _ = l.record(
                at,
                crate::store::Event::Command {
                    at_ms: now_ms(),
                    text: Some(text),
                    cwd: None,
                    by: by.map(str::to_owned),
                    kind: HistoryKind::Action,
                },
            );
            let _ = l.record(at, crate::store::Event::End { at_ms: now_ms(), exit: Some(if ok { 0 } else { 1 }) });
        }
    }

    /// A draft of this item's was sent on GitHub somewhere else (M168: as
    /// control asked this machine): its log says so, and it reads again.
    pub(crate) fn sent_elsewhere(&self, w: &Write, by: &str, drafted: Option<&str>, r: &Result<Sent, String>) {
        self.log_write(w, Some(by), drafted, r);
        if let Ok(sent) = r {
            self.state.lock().unwrap().said = Some(format!("{} by {by}", sent.said));
        }
        if let Some(me) = self.me.upgrade() {
            crate::task::spawn_on(&self.ctx.rt, async move { me.read(true).await });
        }
    }

    /// The state's drafts: the waiting ones (from config, then the
    /// platform's on a linked repo), then the newest settled ones.
    fn sync_drafts(&self) {
        let mut waiting = self.config.lock().unwrap().drafts.clone();
        waiting.extend(self.platform_drafts());
        let mut st = self.state.lock().unwrap();
        let settled: Vec<Draft> = st.drafts.iter().filter(|d| d.status != DraftStatus::Waiting).cloned().collect();
        st.drafts = waiting;
        let keep = settled.len().saturating_sub(SETTLED);
        st.drafts.extend(settled.into_iter().skip(keep));
    }

    /// The oldest waiting draft on the card, if none is.
    fn raise_draft(&self) -> BoxFuture<'_, ()> {
        Box::pin(self.raise_draft_now())
    }

    async fn raise_draft_now(&self) {
        let _one = self.asking_lock.lock().await;
        if self.asking.lock().unwrap().is_some() || self.live.closed() {
            return;
        }
        let first = {
            let st = self.state.lock().unwrap();
            st.drafts.iter().find(|d| d.status == DraftStatus::Waiting && self.may_settle(d)).cloned()
        };
        let Some(d) = first else { return };
        let (repo, number) = self.repo();
        let ask = draft_ask(&d, &repo, number);
        match self.ctx.ask(ask).await {
            Ok((token, rx)) => {
                *self.asking.lock().unwrap() = Some((d.id.clone(), token));
                let Some(me) = self.me.upgrade() else { return };
                let settle: BoxFuture<'static, ()> = Box::pin(async move {
                    let (reply, by) = rx.await.unwrap_or((AskReply::Withdrawn, None));
                    me.settle(&d.id, token, reply, by).await;
                });
                crate::task::spawn_on(&self.ctx.rt, settle);
            }
            Err(e) => warn!(pane = self.ctx.id, error = e, "can't show the draft"),
        }
    }

    /// A person answered a draft's card.
    async fn settle(&self, id: &str, token: u64, reply: AskReply, by: Option<arugula_proto::Driver>) {
        {
            let mut asking = self.asking.lock().unwrap();
            if asking.as_ref() != Some(&(id.to_owned(), token)) {
                return;
            }
            *asking = None;
        }
        let name = by.as_ref().map(|b| b.name.clone());
        let Some(d) = self.config.lock().unwrap().drafts.iter().find(|d| d.id == id).cloned() else {
            // The platform's (M170).
            if platform::is_platform_id(id) {
                self.settle_on_platform(id, reply, name).await;
            }
            return;
        };
        match reply {
            AskReply::Answer(content) => {
                let w = edited(&d.write, &content);
                match self.send(&w, name.as_deref(), Some(&d.by)).await {
                    Ok(sent) => {
                        info!(pane = self.ctx.id, id, by = name, "draft sent");
                        self.settled(Draft {
                            write: w,
                            status: DraftStatus::Sent,
                            settled_by: name,
                            settled_ms: Some(now_ms()),
                            url: sent.url,
                            error: None,
                            ..d
                        });
                    }
                    Err(e) => {
                        // It waits again, with its text, saying why.
                        warn!(pane = self.ctx.id, id, error = e, "draft not sent");
                        let mut c = self.config.lock().unwrap();
                        if let Some(x) = c.drafts.iter_mut().find(|x| x.id == id) {
                            x.write = w;
                            x.error = Some(e);
                        }
                    }
                }
            }
            AskReply::Decline => {
                crate::review::log(&self.ctx, &json!({ "e": "dropped", "id": id, "by": name }));
                self.settled(Draft { status: DraftStatus::Dropped, settled_by: name, settled_ms: Some(now_ms()), ..d });
            }
            // Gone from the card some other way (the block closing): it
            // waits, and comes back.
            _ => {}
        }
        self.sync_drafts();
        self.ctx.changed();
        self.reassert();
        if !self.live.closed() {
            self.raise_draft().await;
        }
    }

    fn settled(&self, d: Draft) {
        self.config.lock().unwrap().drafts.retain(|x| x.id != d.id);
        self.state.lock().unwrap().drafts.push(d);
    }

    // ------------------------------------------------------------ the platform's drafts (M170)

    /// Whether its drafts may be the platform's: a PR or issue on
    /// github.com, on the forge already ([`platform`]'s docs).
    fn on_github(&self) -> bool {
        let (p, host, _, number) = self.live_key();
        p == Provider::Github && host == "github.com" && number != 0
    }

    /// The platform's waiting drafts on this item, as the block shows them.
    fn platform_drafts(&self) -> Vec<Draft> {
        let control = live::control();
        let p = self.platform.lock().unwrap();
        if p.link.is_none() {
            return vec![];
        }
        p.drafts
            .iter()
            .filter(|d| d.state == "waiting")
            .filter_map(|d| {
                let author = control.as_ref().and_then(|c| c.name_of_account(&d.author));
                platform::shown(d, author.as_deref().unwrap_or("a person"), p.errors.get(&d.id).cloned())
            })
            .collect()
    }

    /// Whether this machine's owner may settle a draft from its card. On a
    /// project the owner only views, a platform draft is theirs to settle
    /// only if they wrote it: they can neither send nor drop another's. The
    /// block still lists those; the card never asks about them.
    fn may_settle(&self, d: &Draft) -> bool {
        if !platform::is_platform_id(&d.id) {
            return true;
        }
        let p = self.platform.lock().unwrap();
        if p.link.as_ref().and_then(|l| l.role.as_deref()) != Some("viewer") {
            return true;
        }
        let owner = live::control().and_then(|c| c.account());
        p.drafts.iter().any(|f| f.id == d.id && owner.as_deref() == Some(f.author.as_str()))
    }

    /// Log a failure to sync once, not every poll.
    fn say_once(&self, why: String) {
        let mut p = self.platform.lock().unwrap();
        if p.said.as_deref() != Some(why.as_str()) {
            warn!(pane = self.ctx.id, why, "drafts stay on the block for now");
            p.said = Some(why);
        }
    }

    /// Bring the block's waiting drafts up to the platform, once, when the
    /// repo is linked, and read the platform's (again every little while,
    /// or now when `force`).
    async fn sync_platform(&self, force: bool) {
        if !self.on_github() || self.live.closed() {
            return;
        }
        let _one = self.syncing.lock().await;
        let (repo, number) = self.repo();
        let link = match platform::link(&repo).await {
            Ok(l) => l,
            Err(why) => return self.say_once(why),
        };
        let Some(link) = link else {
            // Not linked (any more): the block's drafts are all there are.
            let had = {
                let mut p = self.platform.lock().unwrap();
                let had = p.link.is_some();
                p.link = None;
                p.drafts.clear();
                had
            };
            if had {
                self.off_card_if_gone();
                self.sync_drafts();
                self.ctx.changed();
                self.raise_draft().await;
            }
            return;
        };
        // A new link's project is where the block's asks go (#2171).
        let mut changed = {
            let mut p = self.platform.lock().unwrap();
            let moved = p.link.as_ref().map(|l| &l.project) != Some(&link.project);
            p.link = Some(link.clone());
            moved
        };
        let mut quiet = true;
        let waiting: Vec<Draft> = {
            let refused = self.platform.lock().unwrap().refused.clone();
            self.config.lock().unwrap().drafts.iter().filter(|d| !refused.contains(&d.id)).cloned().collect()
        };
        for d in waiting {
            let Some(new) = platform::new_draft(&repo, number, &d) else { continue };
            match platform::create(&new).await {
                Ok(got) => {
                    self.uploaded(&d.id, got);
                    changed = true;
                }
                Err(platform::Failed::Refused(why)) => {
                    warn!(pane = self.ctx.id, id = d.id, why, "the platform won't take a draft: it stays on the block");
                    self.platform.lock().unwrap().refused.insert(d.id.clone());
                }
                Err(platform::Failed::NotLinked) => {
                    platform::forget(&repo);
                    break;
                }
                Err(platform::Failed::Later(why)) => {
                    self.say_once(why);
                    quiet = false;
                    break;
                }
            }
        }
        let stale = self.platform.lock().unwrap().read.is_none_or(|t| t.elapsed() >= reread());
        if force || changed || stale {
            match platform::list(&link, &repo, number).await {
                Ok(list) => {
                    let mut p = self.platform.lock().unwrap();
                    p.read = Some(std::time::Instant::now());
                    p.errors.retain(|id, _| list.iter().any(|d| d.id == *id));
                    changed |= p.drafts != list;
                    p.drafts = list;
                    // What the upload just said stays said: a list that
                    // works doesn't make the next poll say it again.
                    if quiet {
                        p.said = None;
                    }
                }
                Err(platform::Failed::NotLinked) => platform::forget(&repo),
                Err(platform::Failed::Later(why) | platform::Failed::Refused(why)) => self.say_once(why),
            }
        }
        if changed {
            self.off_card_if_gone();
            self.sync_drafts();
            self.ctx.changed();
            self.raise_draft().await;
        }
    }

    /// A platform draft on the card that isn't waiting there any more
    /// (sent or discarded elsewhere, or the repo unlinked) leaves the card.
    fn off_card_if_gone(&self) {
        let gone = {
            let p = self.platform.lock().unwrap();
            let mut asking = self.asking.lock().unwrap();
            let gone = asking.as_ref().is_some_and(|(id, _)| {
                platform::is_platform_id(id)
                    && (p.link.is_none() || !p.drafts.iter().any(|d| d.id == *id && d.state == "waiting"))
            });
            if gone { asking.take() } else { None }
        };
        if let Some((id, token)) = gone {
            self.ctx.withdraw(&id, token);
        }
    }

    /// The platform has a draft the block kept: the block's copy goes (off
    /// the card, if it's there), noted in its config.
    fn uploaded(&self, id: &str, got: arugula_control_wire::projects::ForgeDraft) {
        let on_card = {
            let mut asking = self.asking.lock().unwrap();
            if asking.as_ref().is_some_and(|(a, _)| a == id) { asking.take() } else { None }
        };
        if let Some((a, token)) = on_card {
            self.ctx.withdraw(&a, token);
        }
        info!(pane = self.ctx.id, id, draft = got.id, "a draft went up to the platform");
        crate::review::log(&self.ctx, &json!({ "e": "uploaded", "id": id, "draft": got.id }));
        {
            let mut c = self.config.lock().unwrap();
            c.drafts.retain(|d| d.id != id);
            c.uploaded.push(Uploaded { id: id.to_owned(), draft: got.id.clone() });
            let over = c.uploaded.len().saturating_sub(UPLOADED);
            c.uploaded.drain(..over);
        }
        let mut p = self.platform.lock().unwrap();
        if !p.drafts.iter().any(|d| d.id == got.id) {
            p.drafts.push(got);
        }
    }

    /// An agent's new draft, on the platform when the repo is linked: its
    /// id there. `None` keeps it on the block (to go up later, if the
    /// platform couldn't be reached).
    async fn draft_on_platform(&self, d: &Draft) -> Option<String> {
        if !self.on_github() {
            return None;
        }
        let (repo, number) = self.repo();
        let link = platform::link(&repo).await.ok().flatten()?;
        let new = platform::new_draft(&repo, number, d)?;
        match platform::create(&new).await {
            Ok(got) => {
                let id = got.id.clone();
                let mut p = self.platform.lock().unwrap();
                p.link = Some(link);
                p.drafts.push(got);
                Some(id)
            }
            Err(platform::Failed::NotLinked) => {
                platform::forget(&repo);
                None
            }
            Err(platform::Failed::Later(why) | platform::Failed::Refused(why)) => {
                self.say_once(why);
                None
            }
        }
    }

    /// A person answered a platform draft's card. Dropping it discards it
    /// there. Sending it (M168) goes out from here with the owner's login,
    /// as the block's own drafts do, and the platform hears it: it holds the
    /// draft first, so a send from the phone at once can't post it twice.
    async fn settle_on_platform(&self, id: &str, reply: AskReply, by: Option<String>) {
        match reply {
            AskReply::Answer(content) => self.send_on_platform(id, &content, by).await,
            AskReply::Decline => match platform::discard(id).await {
                Ok(()) => {
                    crate::review::log(&self.ctx, &json!({ "e": "dropped", "id": id, "by": by }));
                    let d = {
                        let mut p = self.platform.lock().unwrap();
                        let i = p.drafts.iter().position(|d| d.id == id);
                        i.map(|i| p.drafts.remove(i))
                    };
                    if let Some(d) = d.as_ref().and_then(|d| platform::shown(d, "a person", None)) {
                        self.settled(Draft {
                            status: DraftStatus::Dropped,
                            settled_by: by,
                            settled_ms: Some(now_ms()),
                            ..d
                        });
                    }
                }
                Err(e) => {
                    warn!(pane = self.ctx.id, id, error = e, "can't drop the draft on the platform");
                    self.platform.lock().unwrap().errors.insert(id.to_owned(), format!("dropping it failed: {e}"));
                }
            },
            _ => {}
        }
        self.sync_drafts();
        self.ctx.changed();
        self.reassert();
        if !self.live.closed() {
            self.raise_draft().await;
        }
    }

    // ------------------------------------------------------------ pins (M172)

    /// Read a block on a linked repo from the platform ([`pin`]'s docs):
    /// `false` when GitHub's reader reads it instead.
    async fn read_pinned(&self) -> bool {
        if !self.on_github() {
            return false;
        }
        let (repo, number) = self.repo();
        let (kind, pinned) = {
            let c = self.config.lock().unwrap();
            (c.kind, c.pin.clone())
        };
        let link = match platform::link(&repo).await {
            Ok(Some(l)) => l,
            Ok(None) => {
                self.unpin("its repo isn't linked for you in Arugula cloud");
                return false;
            }
            Err(why) => return self.platform_down(why),
        };
        let id = match pinned {
            Some(p) => p.global_id,
            None => {
                if self.pinned.lock().unwrap().look_again.is_some_and(|t| t > std::time::Instant::now()) {
                    return false;
                }
                let found = pin::resolve(&repo, number, kind).await;
                let id = found.as_ref().ok().cloned().flatten();
                if id.is_none() {
                    // Not in the mirror (yet), or no answer: GitHub's for now.
                    let again = if found.is_ok() { pin::LOOK_AGAIN } else { Duration::from_secs(60) };
                    self.pinned.lock().unwrap().look_again = Some(std::time::Instant::now() + again);
                }
                match id {
                    Some(id) => id,
                    None => return false,
                }
            }
        };
        let kept = self.pinned.lock().unwrap().content.clone();
        match pin::read(&id, kind, kept.as_ref()).await {
            Ok((r, kept)) => {
                self.pinned.lock().unwrap().content = Some(kept);
                self.show_pinned(&link, id, &r).await;
                true
            }
            Err(platform::Failed::NotLinked) => {
                platform::forget(&repo);
                self.unpin("Arugula cloud doesn't have it for you any more");
                false
            }
            Err(platform::Failed::Later(why)) => self.platform_down(why),
            Err(platform::Failed::Refused(why)) => {
                // Not away, but refusing (a 400 or 409): nothing of what it
                // said last is worth waiting on. GitHub's reader reads now,
                // and the config keeps the pin for when it answers again.
                {
                    let mut p = self.pinned.lock().unwrap();
                    p.down_since = None;
                    p.misses = p.misses.saturating_add(1);
                }
                self.github_instead(&why);
                false
            }
        }
    }

    /// What the platform has, as the block's state.
    async fn show_pinned(&self, link: &platform::Link, id: String, r: &pin::Read) {
        let kind = self.config.lock().unwrap().kind;
        let pin = ForgePin { kind, global_id: id, stale: None };
        if self.config.lock().unwrap().pin.as_ref() != Some(&pin) {
            info!(pane = self.ctx.id, item = pin.global_id, "forge block pinned to the platform's item");
            crate::review::log(&self.ctx, &json!({ "e": "pinned", "item": pin.global_id }));
            self.config.lock().unwrap().pin = Some(pin.clone());
        }
        {
            let mut p = self.pinned.lock().unwrap();
            p.down_since = None;
            p.misses = 0;
        }
        // "You", as the platform knows the owner on GitHub (without teams).
        if self.you.lock().unwrap().is_none()
            && let Some(login) = link.login.clone()
        {
            self.state.lock().unwrap().me = Some(login.clone());
            *self.you.lock().unwrap() = Some(Me { login, teams: vec![] });
        }
        // GitHub's reader reads whole when it's back.
        *self.fingerprint.lock().unwrap() = None;
        let (pr, issue) = match kind {
            ItemKind::Pr => (Some(pin::pr(r)), None),
            ItemKind::Issue => (None, Some(pin::issue(r))),
        };
        let mark = self.config.lock().unwrap().log_mark;
        let events = pr.as_ref().map(|p| &p.events).or(issue.as_ref().map(|i| &i.events));
        let new: Vec<Event> = events.into_iter().flatten().filter(|e| e.at > mark).cloned().collect();
        self.log_events(&new);
        let first = {
            let mut st = self.state.lock().unwrap();
            let first = st.pr.is_none() && st.issue.is_none();
            st.loading = false;
            st.error = None;
            st.polls += 1;
            st.reads += 1;
            st.updated_ms = now_ms();
            st.read_only = None;
            st.rate = None;
            st.rerun = pr.as_ref().and_then(pin::rerun);
            // A pin makes no call to GitHub: the repository's merge methods
            // are the platform's word (#427). Without one, unknown, and
            // Merge offers what the forge enforces.
            if pr.is_some() {
                st.merge_styles = link.merge_styles.clone().or(st.merge_styles.take()).or(Some(vec![]));
            }
            st.pr = pr;
            st.issue = issue;
            st.pin = Some(pin);
            first
        };
        if kind == ItemKind::Issue {
            let (repo, _) = self.repo();
            self.find_pinned_pr(link, &repo).await;
        }
        self.after_read(first);
    }

    /// The platform couldn't be reached: a pin shows what it said last,
    /// marked stale, for [`pin::STALE`]. With nothing of it shown (or after
    /// that), `false`: GitHub's reader reads it until the platform answers.
    fn platform_down(&self, why: String) -> bool {
        let since = {
            let mut p = self.pinned.lock().unwrap();
            p.misses = p.misses.saturating_add(1);
            *p.down_since.get_or_insert_with(std::time::Instant::now)
        };
        {
            let mut st = self.state.lock().unwrap();
            if let Some(p) = st.pin.as_mut()
                && since.elapsed() < pin::STALE
            {
                if p.stale.as_deref() != Some(why.as_str()) {
                    warn!(pane = self.ctx.id, why, "can't read the platform: the block shows what it said last");
                    p.stale = Some(why);
                    drop(st);
                    self.ctx.changed();
                }
                return true;
            }
        }
        self.github_instead(&why);
        false
    }

    /// GitHub's reader reads the block until the platform answers again:
    /// the state's pin goes (the config keeps it, so the platform is asked
    /// first on every read), and who you are, with your teams, is GitHub's
    /// word again.
    fn github_instead(&self, why: &str) {
        if self.state.lock().unwrap().pin.take().is_some() {
            warn!(pane = self.ctx.id, why, "can't read the platform: reading GitHub until it answers");
            *self.you.lock().unwrap() = None;
        }
    }

    /// The platform says it isn't linked (for the owner) now: the block
    /// reads GitHub again.
    fn unpin(&self, why: &str) {
        self.pinned.lock().unwrap().misses = 0;
        let had = self.config.lock().unwrap().pin.take();
        if self.state.lock().unwrap().pin.take().is_some() {
            *self.you.lock().unwrap() = None;
        }
        if let Some(p) = had {
            info!(pane = self.ctx.id, item = p.global_id, why, "forge block unpinned: reading GitHub");
            crate::review::log(&self.ctx, &json!({ "e": "unpinned", "item": p.global_id, "why": why }));
        }
    }

    /// Send a platform draft from its card (M168): the platform holds it,
    /// it goes out with the owner's login, and the platform hears how it
    /// went. Where it can't, the card says why and the draft waits.
    async fn send_on_platform(&self, id: &str, content: &Value, by: Option<String>) {
        let found = {
            let p = self.platform.lock().unwrap();
            p.drafts.iter().find(|d| d.id == id).and_then(|d| platform::shown(d, "a person", None))
        };
        let Some(d) = found else { return };
        let w = edited(&d.write, content);
        if let Err(e) = platform::sending(id, "start", None, None).await {
            warn!(pane = self.ctx.id, id, error = e, "the platform won't let this machine send the draft");
            self.platform.lock().unwrap().errors.insert(id.to_owned(), e);
            return;
        }
        match self.send(&w, by.as_deref(), Some(&d.by)).await {
            Ok(sent) => {
                info!(pane = self.ctx.id, id, by, "a platform draft sent");
                if let Err(e) = platform::sending(id, "sent", sent.url.as_deref(), None).await {
                    warn!(pane = self.ctx.id, id, error = e, "the platform didn't hear the draft was sent");
                }
                self.platform.lock().unwrap().drafts.retain(|x| x.id != id);
                self.settled(Draft {
                    write: w,
                    status: DraftStatus::Sent,
                    settled_by: by,
                    settled_ms: Some(now_ms()),
                    url: sent.url,
                    error: None,
                    ..d
                });
            }
            Err(e) => {
                warn!(pane = self.ctx.id, id, error = e, "a platform draft not sent");
                let _ = platform::sending(id, "failed", None, Some(&e)).await;
                self.platform.lock().unwrap().errors.insert(id.to_owned(), e);
            }
        }
    }

    // ------------------------------------------------------------ the code

    /// Fetch the PR's head into the person's clone and make (or update) a
    /// worktree of it. `(worktree, merge base)`.
    async fn worktree(&self, args: &Value) -> Result<(String, String), String> {
        let dir = args["dir"]
            .as_str()
            .map(str::to_owned)
            .or_else(|| self.config.lock().unwrap().dir.clone())
            .ok_or_else(|| {
                let (repo, n) = self.repo();
                format!(
                    "no clone of {repo} known here: give {{\"dir\": …}}, or open it from one (`arugula pr {n}` there)"
                )
            })?;
        let pr = self.state.lock().unwrap().pr.clone().ok_or("not read yet: try again in a moment")?;
        let (repo, number) = self.repo();
        let runner = Runner::user(&self.ctx).await?;
        let args = [
            dir.clone(),
            number.to_string(),
            pr.item.head_ref.clone(),
            pr.item.base.branch.clone(),
            repo.clone(),
            pr.item.merge_base.clone().unwrap_or_default(),
        ];
        let (out, _) = runner.sh(WORKTREE, &args).await?;
        let out = String::from_utf8_lossy(&out);
        let last = out.lines().last().unwrap_or_default();
        if let Some(rest) = last.strip_prefix("ok ") {
            let (wt, mb) = rest.rsplit_once(' ').ok_or("the worktree script said something else")?;
            self.config.lock().unwrap().dir.get_or_insert(dir);
            crate::review::log(&self.ctx, &json!({ "e": "worktree", "path": wt, "merge_base": mb }));
            return Ok((wt.to_owned(), mb.to_owned()));
        }
        Err(last.strip_prefix("err ").unwrap_or(last).to_owned())
    }

    async fn diff(&self, args: Value) -> Result<Value, String> {
        let (wt, mb) = self.worktree(&args).await?;
        let (_, number) = self.repo();
        let req = OpenRequest {
            kind: BlockType::Diff,
            config: json!({ "repo": wt, "rev_a": mb, "rev_b": format!("refs/arugula/pr/{number}") }),
            session: None,
            split: Some(self.ctx.id),
            from_pane: Some(self.ctx.id),
            vm: false,
            image: None,
            host: None,
            local: self.ctx.sprite.is_none(),
            project: None,
            issue: None,
        };
        let block = self.ctx.open(req).await?;
        to_value(Diffed { block, worktree: wt, rev_a: mb, rev_b: format!("refs/arugula/pr/{number}") })
    }

    async fn checkout(&self, args: Value) -> Result<Value, String> {
        let (wt, _) = self.worktree(&args).await?;
        let req = RunRequest {
            cwd: Some(wt.clone()),
            split: Some(self.ctx.id),
            from_pane: Some(self.ctx.id),
            join: self.ctx.sprite.is_some(),
            ..RunRequest::default()
        };
        let pane = self.ctx.run(req).await?;
        to_value(CheckedOut { pane, worktree: wt })
    }
}

/// `$1` the clone, `$2` the number, `$3` the head ref, `$4` the base
/// branch, `$5` owner/name, `$6` the forge's merge base. Fetches the head
/// to `refs/arugula/pr/N` (no branch is touched), the base to
/// `refs/arugula/pr/N-base`, and makes a detached worktree in
/// `.arugula/worktrees/pr-N` (or `.claude/worktrees/pr-N` where the repo
/// keeps its worktrees there), left alone if it has changes of its own.
/// One an illogical daemon made in `.illogical/worktrees` is used where it
/// is.
/// Says `ok WORKTREE MERGE_BASE` or `err WHY` last.
const WORKTREE: &str = r#"dir=$1; n=$2; head=$3; base=$4; repo=$5; mb=$6
# Why git failed: its fatal:/error: lines, else its last (Apple git 2.50
# spreads a lock error over several lines, ending in advice).
why() { printf '%s\n' "$1" | awk '/^(fatal|error): / { k = k (k == "" ? "" : " ") $0; next } NF { l = $0 } END { print (k != "" ? k : l) }'; }
case $dir in "~") dir=$HOME ;; "~/"*) dir=$HOME/${dir#"~/"} ;; esac
cd -- "$dir" 2>/dev/null || { printf 'err no such directory: %s\n' "$dir"; exit 0; }
top=$(git rev-parse --show-toplevel 2>/dev/null) || { printf 'err not a git repository: %s\n' "$dir"; exit 0; }
cd -- "$top" || exit 0
remote=
for r in $(git remote); do
  case $(git remote get-url "$r" 2>/dev/null) in *"/$repo"|*"/$repo.git"|*":$repo"|*":$repo.git"|*"/$repo/") remote=$r; break ;; esac
done
[ -n "$remote" ] || remote=origin
out=$(git fetch -q --no-tags "$remote" "+$head:refs/arugula/pr/$n" "+refs/heads/$base:refs/arugula/pr/$n-base" 2>&1) ||
  { printf 'err git fetch %s failed: %s\n' "$remote" "$(why "$out")"; exit 0; }
if [ -d .claude/worktrees ]; then w=.claude/worktrees/pr-$n
elif [ -e ".illogical/worktrees/pr-$n/.git" ]; then w=.illogical/worktrees/pr-$n; else
  w=.arugula/worktrees/pr-$n; mkdir -p .arugula/worktrees
  ex=$(git rev-parse --git-common-dir)/info/exclude; mkdir -p "$(dirname "$ex")"
  grep -qx '.arugula/' "$ex" 2>/dev/null || echo '.arugula/' >> "$ex"
fi
if [ -e "$w/.git" ]; then
  if [ -z "$(git -C "$w" status --porcelain 2>/dev/null)" ] && ! git -C "$w" symbolic-ref -q HEAD >/dev/null; then
    git -C "$w" checkout -q --detach "refs/arugula/pr/$n" 2>/dev/null
  fi
else
  out=$(git worktree add -q --detach "$w" "refs/arugula/pr/$n" 2>&1) || { printf 'err git worktree add failed: %s\n' "$(why "$out")"; exit 0; }
fi
if [ -z "$mb" ] || ! git cat-file -e "$mb^{commit}" 2>/dev/null; then
  mb=$(git merge-base "refs/arugula/pr/$n-base" "refs/arugula/pr/$n" 2>/dev/null) || { echo 'err no merge base between the PR and its base'; exit 0; }
fi
printf 'ok %s/%s %s\n' "$top" "$w" "$mb"
"#;

/// What the failed checks' rerun is: through the API (`api`: GitLab, as
/// `rerun_checks`), or on a forge with none (or no login), the run's page.
fn rerun(pr: &Pr, api: bool) -> Option<Rerun> {
    if pr.rollup != Some(model::CheckState::Failure) {
        return None;
    }
    let red = pr.checks.iter().find(|c| c.state.red() && !c.allow_failure);
    let url = red.and_then(|c| c.url.clone());
    if api && red.is_some_and(|c| c.source == model::CheckSource::CheckRun) {
        // M38: GitHub reruns each red workflow run's failed jobs.
        let runs = pr.checks.iter().filter(|c| c.state.red() && c.run.is_some()).count();
        return Some(Rerun {
            api: true,
            url,
            note: "Rerun reruns the failed jobs of each red workflow run".into(),
            runs: Some(runs as u64),
            pipeline: None,
        });
    }
    if api {
        let pipeline = red.and_then(|c| c.run.as_ref()).map(|r| r.id.clone());
        return Some(Rerun {
            api: true,
            url,
            note: "Rerun retries the pipeline's failed jobs".into(),
            runs: None,
            pipeline: Some(pipeline),
        });
    }
    let note = match pr.checks.first().map(|c| c.source) {
        Some(model::CheckSource::PipelineJob) => "Rerun needs a glab login: rerun them on the pipeline's page",
        _ => "Forgejo has no API to rerun checks: rerun them on the run's page",
    };
    Some(Rerun { api: false, url, note: note.into(), runs: None, pipeline: None })
}

/// A draft as a form card: the text to edit (and a review's event).
fn draft_ask(d: &Draft, repo: &str, number: u64) -> Ask {
    let who = d.by.strip_prefix("mcp:").unwrap_or(&d.by).to_owned();
    let mut props = serde_json::Map::new();
    if let Write::Review { event, .. } = &d.write {
        props.insert(
            "event".into(),
            json!({ "type": "string", "title": "Review", "default": event,
                "oneOf": [{ "const": "approve", "title": "Approve" }, { "const": "request_changes", "title": "Request changes" }, { "const": "comment", "title": "Comment" }] }),
        );
    }
    let mut required = vec![];
    if let Some(body) =
        d.write.body().map(str::to_owned).or_else(|| matches!(d.write, Write::Review { .. }).then(String::new))
    {
        props.insert(
            "body".into(),
            json!({ "type": "string", "title": "Text", "default": body, "format": "markdown",
                "description": "Edit it before sending; it goes out with your forge login" }),
        );
        if matches!(d.write, Write::Comment { .. }) {
            required.push("body");
        }
    }
    let mut message = format!("{who} drafted {} on {repo}#{number}", d.write.what());
    if let Write::Merge { style } = &d.write {
        message.push_str(&format!(" ({})", style.as_deref().unwrap_or("merge")));
    }
    if let Write::Review { comments, .. } = &d.write
        && !comments.is_empty()
    {
        message.push_str(&format!(", with {}", line_comments(comments.len())));
    }
    if let Some(e) = &d.error {
        message.push_str(&format!(". Sending it failed: {e}"));
    }
    Ask {
        id: d.id.clone(),
        kind: AskKind::Form,
        message,
        questions: None,
        schema: Some(json!({ "type": "object", "properties": props, "required": required })),
        url: None,
        accepted: false,
        tool_call_id: None,
        source: "forge".into(),
        agent: Some(who),
        at_ms: d.at_ms,
        tool: None,
        input: None,
        suggestions: None,
        session: None,
    }
}

/// A draft with the card's edits.
fn edited(w: &Write, content: &Value) -> Write {
    let body = content["body"].as_str().map(str::to_owned);
    match w {
        Write::Comment { body: b } => {
            Write::Comment { body: body.filter(|x| !x.trim().is_empty()).unwrap_or_else(|| b.clone()) }
        }
        Write::Review { event, body: b, comments, commit } => Write::Review {
            event: serde_json::from_value(content["event"].clone()).unwrap_or(*event),
            body: match body {
                Some(x) if x.trim().is_empty() => None,
                Some(x) => Some(x),
                None => b.clone(),
            },
            comments: comments.clone(),
            commit: commit.clone(),
        },
        Write::Merge { style } => Write::Merge { style: style.clone() },
        Write::Rerun => Write::Rerun,
        Write::Live { on } => Write::Live { on: *on },
    }
}

/// How long a hold lasts if its holder doesn't end it (#495): a dead agent
/// never strands a PR.
const HOLD_MS: u64 = 24 * 60 * 60 * 1000;

/// [`HOLD_MS`], or `ARUGULA_FORGE_HOLD_MS` (the tests' clock).
fn hold_ms() -> u64 {
    std::env::var("ARUGULA_FORGE_HOLD_MS").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(HOLD_MS)
}

/// How often a held block looks for its holder having gone.
const HOLD_LOOK: Duration = Duration::from_secs(2);

/// A typed answer, as the block's methods give them.
fn to_value<T: Serialize>(v: T) -> Result<Value, String> {
    serde_json::to_value(v).map_err(|e| e.to_string())
}

/// An agent holds the PR's merge until it says it's ready (#495). The hold
/// is this block's state: nothing goes to the forge, and a person can still
/// merge.
impl ForgeBlock {
    /// `hold {pane, reason, by?}`: `pane` is the holding agent block, `by`
    /// its title for "Held by …".
    fn hold(self: &Arc<Self>, args: Value) -> Result<Value, String> {
        if self.config.lock().unwrap().kind != ItemKind::Pr {
            return Err("only a pull request can be held".into());
        }
        let pane = args["pane"]
            .as_u64()
            .and_then(|p| u32::try_from(p).ok())
            .ok_or("hold needs {\"pane\": the holding block, \"reason\": …}")?;
        let reason = args["reason"].as_str().map(str::trim).filter(|r| !r.is_empty());
        let reason = reason.ok_or("say why it's held: {\"reason\": …}")?.to_owned();
        let by = args["by"].as_str().map(str::trim).filter(|b| !b.is_empty()).map_or(format!("%{pane}"), str::to_owned);
        let until_ms = now_ms() + hold_ms();
        {
            let mut st = self.state.lock().unwrap();
            if st.pr.as_ref().is_some_and(|p| p.item.state != ItemState::Open) {
                return Err("that pull request is already merged or closed".into());
            }
            st.hold = Some(Hold { by, pane, reason, until_ms });
        }
        info!(pane = self.ctx.id, holder = pane, "forge hold");
        self.ctx.changed();
        let me = self.me.clone();
        crate::task::spawn_on(&self.ctx.rt, async move {
            loop {
                tokio::time::sleep(HOLD_LOOK).await;
                let Some(me) = me.upgrade() else { return };
                if me.state.lock().unwrap().hold.is_none() {
                    return;
                }
                if me.prune_hold(now_ms()) {
                    me.ctx.changed();
                    return;
                }
            }
        });
        to_value(json!({ "held": true, "until_ms": until_ms }))
    }

    /// `release`: let the merge go.
    fn release(&self) -> Result<Value, String> {
        let held = self.drop_hold();
        if held {
            self.ctx.changed();
        }
        to_value(json!({ "released": held }))
    }

    /// Clear the hold; whether there was one.
    fn drop_hold(&self) -> bool {
        self.state.lock().unwrap().hold.take().is_some()
    }

    /// Clear the hold if it has run out, its holder's pane has closed or the
    /// PR has ended; whether it did.
    fn prune_hold(&self, now: u64) -> bool {
        let mut st = self.state.lock().unwrap();
        let Some(h) = &st.hold else { return false };
        let ended = st.pr.as_ref().is_some_and(|p| p.item.state != ItemState::Open);
        if h.until_ms <= now || ended || !self.ctx.ours(h.pane) {
            st.hold = None;
            return true;
        }
        false
    }
}

impl ForgeBlock {
    /// The block's state as clients read it: what it keeps, and how it's
    /// kept current now.
    fn view(&self) -> ForgeState {
        self.prune_hold(now_ms());
        let mut v = self.state.lock().unwrap().clone();
        v.watching = self.live.drawn();
        // M40: webhook or polling, and why.
        let s = self.standing();
        v.live = if s.live == "webhook" { ForgeLive::Webhook } else { ForgeLive::Polling };
        v.live_via = s.via.map(str::to_owned);
        v.live_why = s.why;
        v.live_heard_ms = s.heard_ms;
        v.hook = s.hook;
        v
    }
}

impl Block for ForgeBlock {
    fn kind(&self) -> BlockType {
        BlockType::Forge
    }

    fn config(&self) -> Value {
        serde_json::to_value(&*self.config.lock().unwrap()).unwrap_or_default()
    }

    fn state(&self) -> Value {
        serde_json::to_value(self.view()).unwrap_or_default()
    }

    fn text(&self) -> String {
        let st = self.state.lock().unwrap();
        let mut out = match (&st.pr, &st.issue, &st.error) {
            (Some(pr), _, _) => pr.text(&st.repo),
            (None, Some(i), _) => i.text(&st.repo),
            (None, None, Some(e)) => format!("{}#{}\n{e}\n", st.repo, st.number),
            (None, None, None) if st.number == 0 => String::new(),
            (None, None, None) => format!("{}#{}\nreading…\n", st.repo, st.number),
        };
        out.push_str(&issue::text(&st));
        if let Some(p) = &st.pin {
            out.push_str(&format!("read through Arugula cloud ({}), not from GitHub\n", p.global_id));
            if let Some(why) = &p.stale {
                out.push_str(&format!("as it said last: {why}\n"));
            }
        }
        let live = self.standing();
        out.push_str(&match &live.why {
            Some(w) => format!("live: {} ({w})\n", live.live),
            None => format!("live: {}\n", live.live),
        });
        if let Some(r) = &st.read_only {
            out.push_str(&format!("{r}\n"));
        }
        if !st.wants.is_empty() {
            out.push_str("waiting on you:\n");
            for w in &st.wants {
                out.push_str(&format!("  {}: {}\n", w.kind.as_str(), w.why));
            }
        }
        if let Some(s) = st.said.as_deref().filter(|s| s.contains(QUEUED)) {
            out.push_str(&format!("{s} (not merged until GitHub's queue merges it)\n"));
        }
        let waiting: Vec<&Draft> = st.drafts.iter().filter(|d| d.status == DraftStatus::Waiting).collect();
        if !waiting.is_empty() {
            out.push_str("drafts waiting for a person:\n");
            for d in waiting {
                let b = d.write.body().map(|b| format!(": {}", b.lines().next().unwrap_or(""))).unwrap_or_default();
                out.push_str(&format!("  {} {} by {}{b}\n", d.id, d.write.what(), d.by));
            }
        }
        if !st.pending.is_empty() {
            out.push_str(&format!("{} for the next review:\n", line_comments(st.pending.len())));
            for p in &st.pending {
                let c = &p.comment;
                let side = if c.side == Side::Left { " (old)" } else { "" };
                let not = p.error.as_deref().map(|e| format!(" (not sent: {e})")).unwrap_or_default();
                let first = c.body.lines().next().unwrap_or("");
                out.push_str(&format!("  {} {}:{}{side}: {first}{not}\n", p.id, c.path, c.line));
            }
        }
        out
    }

    fn call(&self, method: &str, args: Value) -> BoxFuture<'static, Result<Value, String>> {
        self.call_by(method, args, None)
    }

    fn call_by(&self, method: &str, args: Value, by: Option<&str>) -> BoxFuture<'static, Result<Value, String>> {
        let me = self.me.upgrade();
        let by = by.map(str::to_owned);
        match method {
            "refresh" => Box::pin(async move {
                let me = me.ok_or("closed")?;
                *me.adapter.lock().unwrap() = None;
                me.read(true).await;
                let st = me.state.lock().unwrap();
                match &st.error {
                    Some(e) => Err(e.clone()),
                    None => to_value(Refreshed { reads: st.reads, polls: st.polls }),
                }
            }),
            "login" => Box::pin(async move {
                let me = me.ok_or("closed")?;
                let name = args["name"].as_str().filter(|n| !n.is_empty()).ok_or("login needs {\"name\": LOGIN}")?;
                if me.config.lock().unwrap().provider == Provider::Github {
                    return Err("a GitHub block reads with gh's login for its host: `gh auth login` or `gh auth switch` there, then refresh".into());
                }
                if me.config.lock().unwrap().provider == Provider::Gitlab {
                    return Err("a GitLab block uses glab's login for its host: `glab auth login`, then refresh".into());
                }
                crate::lab_flags::forge_allowed(Provider::Forgejo, &me.ctx.state_dir)?;
                me.login_tea(name).await
            }),
            "review" | "merge" | "rerun_checks" if self.config.lock().unwrap().kind == ItemKind::Issue => {
                let e = format!("an issue has no {method}: comment on it, or open its pull request");
                Box::pin(async move { Err(e) })
            }
            "line_comment" | "files" | "threads" | "reply" | "viewed"
                if self.config.lock().unwrap().kind == ItemKind::Issue =>
            {
                let e = format!("an issue has no {method}: open its pull request");
                Box::pin(async move { Err(e) })
            }
            "comment" | "review" | "merge" | "rerun_checks" if self.config.lock().unwrap().number == 0 => {
                Box::pin(async move { Err("this issue isn't on the forge yet".into()) })
            }
            "comment" | "review" | "merge" | "rerun_checks" | "live" => {
                let method = method.to_owned();
                Box::pin(async move { me.ok_or("closed")?.write(&method, args, by).await })
            }
            "hold" => Box::pin(async move { me.ok_or("closed")?.hold(args) }),
            "release" => Box::pin(async move { me.ok_or("closed")?.release() }),
            // M37: an agent on this issue, in a worktree and a tab.
            "agent" => Box::pin(async move { me.ok_or("closed")?.agent_on(args).await }),
            // An agent's new issue: a person asks it for changes, and it
            // drafts again.
            "revise" => Box::pin(async move { me.ok_or("closed")?.revise(args, by).await }),
            "redraft" => Box::pin(async move { me.ok_or("closed")?.redraft(args).await }),
            "drop" => Box::pin(async move { me.ok_or("closed")?.drop_new(by).await }),
            "line_comment" => Box::pin(async move { me.ok_or("closed")?.line_comment(args, by) }),
            "unpend" => Box::pin(async move { me.ok_or("closed")?.unpend(args) }),
            "pending" => {
                let pending = self.config.lock().unwrap().pending.clone();
                Box::pin(async move { to_value(PendingList { pending }) })
            }
            "files" => Box::pin(async move { me.ok_or("closed")?.files(args).await }),
            "threads" => Box::pin(async move { me.ok_or("closed")?.threads().await }),
            "viewed" => Box::pin(async move { me.ok_or("closed")?.viewed(args) }),
            "reply" => Box::pin(async move { me.ok_or("closed")?.reply(args, by).await }),
            "diff" => Box::pin(async move { me.ok_or("closed")?.diff(args).await }),
            "checkout" => Box::pin(async move { me.ok_or("closed")?.checkout(args).await }),
            "drafts" => {
                let d = self.state.lock().unwrap().drafts.clone();
                Box::pin(async move { to_value(Drafts { drafts: d }) })
            }
            "state" => {
                let s = self.view();
                Box::pin(async move { to_value(s) })
            }
            m => {
                let e = no_method(BlockType::Forge, m);
                Box::pin(async move { Err(e) })
            }
        }
    }

    fn drawn(&self, on: bool) {
        self.live.set(on);
        if on {
            self.look();
            self.raise();
            self.wake.notify_one();
        }
        self.ctx.changed();
    }

    fn close(&self) {
        self.live.close();
        self.wake.notify_one();
        live::resubscribe();
        if let Some((id, token)) = self.asking.lock().unwrap().take() {
            self.ctx.withdraw(&id, token);
        }
    }

    fn summary(&self) -> Summary {
        let st = self.state.lock().unwrap();
        let c = self.config.lock().unwrap();
        let name = c.repo.rsplit('/').next().unwrap_or(&c.repo).to_owned();
        let root = c.dir.clone().unwrap_or_else(|| st.pr.as_ref().map(|p| p.item.url.clone()).unwrap_or_default());
        let title = match (&st.pr, &st.issue, &st.new) {
            (Some(p), _, _) => format!("{}#{} {}", c.repo, c.number, p.item.title),
            (None, Some(i), _) => format!("{}#{} {}", c.repo, c.number, i.item.title),
            (None, None, Some(n)) if c.number == 0 => format!("{} new issue: {}", c.repo, n.title),
            _ => format!("{}#{}", c.repo, c.number),
        };
        let root = match &st.issue {
            Some(i) if c.dir.is_none() => i.item.url.clone(),
            _ => root,
        };
        // On a linked repo, its project is the block's, whichever session
        // drafted on it (#2171): its card and Needs you row show there.
        let on_issue = self.platform.lock().unwrap().link.as_ref().map(|l| arugula_proto::OnIssue {
            issue: format!("{}#{}", c.repo, c.number),
            project: Some(l.project.clone()),
            boards: vec![],
        });
        Summary {
            work: Some(if c.kind == ItemKind::Issue { WorkKind::Issue } else { WorkKind::Pr }),
            on_issue,
            project: Some(
                c.dir
                    .as_deref()
                    .and_then(|d| crate::review::project(d, self.ctx.sprite.is_none()))
                    .unwrap_or(Project { root, name }),
            ),
            title: Some(title),
            ..Summary::default()
        }
    }
}

/// What a Forgejo block asks Labs for ([`others`]): the `tea` login it
/// reads with, from its config, resolved for its host, or picked.
pub struct TeaAsk {
    /// The login the config names.
    pub want: Option<String>,
    pub host: Option<String>,
    pub provider: Provider,
    pub repo: String,
}

/// The login a Forgejo block reads with, and its adapter.
pub struct TeaFound {
    pub name: String,
    pub api: String,
    pub adapter: Arc<dyn Adapter>,
}

/// Why no login was found, and the logins to pick from (`None`: leave
/// what the block shows).
pub struct TeaMissed {
    pub candidates: Option<Vec<arugula_proto::forge::ForgeLogin>>,
    pub error: String,
}

/// Forgejo and GitLab, which are Labs (#457): what Labs connects is kept
/// here. A build without Labs says it lacks them (a block of theirs is
/// refused first, by `connect`, so these are asked only if that changes).
impl ForgeBlock {
    /// A Forgejo block (or a host `gh` doesn't know): the `tea` login for
    /// its host, from the config, resolved, or picked.
    async fn connect_tea(&self, runner: Runner) -> Result<Arc<dyn Adapter>, String> {
        let ask = {
            let c = self.config.lock().unwrap();
            TeaAsk {
                want: c.login.clone(),
                host: c.host.clone().or_else(|| c.api.as_deref().and_then(login::url_host)),
                provider: c.provider,
                repo: c.repo.clone(),
            }
        };
        match others::others().tea_connect(runner, ask).await {
            Ok(f) => Ok(self.attach(f.name, f.api, f.adapter)),
            Err(m) => {
                if let Some(c) = m.candidates {
                    self.state.lock().unwrap().logins = c;
                }
                Err(m.error)
            }
        }
    }

    /// GitLab (M39): glab's token for the host, or anonymous and read-only.
    async fn connect_gitlab(&self) -> Result<Arc<dyn Adapter>, String> {
        let runner = Runner::user(&self.ctx).await?;
        let (host, api) = {
            let c = self.config.lock().unwrap();
            let host = c.host.clone().or_else(|| c.api.as_deref().and_then(login::url_host));
            let host = host.ok_or("which GitLab? open it from a link or a clone")?;
            let api = c.api.clone().unwrap_or_else(|| format!("https://{host}/api/v4"));
            (host, api)
        };
        let (a, login) = others::others().gitlab_connect(runner, &host, &api).await?;
        {
            let mut c = self.config.lock().unwrap();
            c.login = login.clone();
            c.api = Some(api.clone());
        }
        {
            let mut st = self.state.lock().unwrap();
            st.login = login.clone();
            st.api = Some(api);
            st.read_only = a.read_only();
            st.logins.clear();
        }
        info!(pane = self.ctx.id, host, login, "gitlab block connected");
        *self.adapter.lock().unwrap() = Some(a.clone());
        Ok(a)
    }

    /// `login {name}` on a Forgejo block: use that `tea` login from now on.
    async fn login_tea(self: &Arc<Self>, name: &str) -> Result<Value, String> {
        let runner = self.runner().await?;
        let provider = self.config.lock().unwrap().provider;
        let f = others::others().tea_login(runner, provider, name).await?;
        *self.you.lock().unwrap() = None;
        self.attach(f.name, f.api, f.adapter);
        self.read(true).await;
        self.ctx.changed();
        to_value(arugula_proto::forge::LoggedIn { login: name.to_owned() })
    }
}

// ---------------------------------------------------------------- opening

/// A forge block's config from what a person or agent gave: `{pr: URL |
/// OWNER/REPO#N | N, dir?}` (N: the PR in `dir`'s repository), `{issue:
/// URL | OWNER/REPO#N | N, dir?}` (M37; a link to either opens what it
/// links to), `{issue: "new", title, body?, repo? | dir?, by?, agent?}`
/// (M37: a new issue, an agent's a draft), or a config already whole
/// (`{repo, number}`).
///
/// Forgejo's and GitLab's are Labs': a link that comes out as one of theirs
/// is refused where Labs is off (see [`crate::lab_flags::forge_allowed`]), asked
/// of the result so no default or fallback of [`resolve_config`] gets round it.
pub async fn open_config(c: &Value, state_dir: &Path) -> Result<Value, String> {
    // M203: a project's own issue (`iss_…`, or `#N` in a project).
    if let Some(out) = native::open_config(c).await? {
        return Ok(out);
    }
    let mut out = resolve_config(c).await?;
    let provider = serde_json::from_value::<Provider>(out["provider"].clone()).unwrap_or_default();
    crate::lab_flags::forge_allowed(provider, state_dir)?;
    // Arugula #1789: a pull request opened to review it.
    if c["review"] == true && out["kind"] == "pr" {
        out["review"] = json!(true);
    }
    Ok(out)
}

/// What [`open_config`] makes of it, before asking whether this machine may
/// open that forge's blocks. A link is told by its look: GitHub's, GitLab's,
/// and otherwise Forgejo's. A reference that says nothing of its forge (no
/// host, no clone, no `provider`) is GitHub's (github.com), Labs or not (#1009).
async fn resolve_config(c: &Value) -> Result<Value, String> {
    let dir = c["dir"].as_str().filter(|d| !d.is_empty()).map(str::to_owned);
    let issue = c["issue"].is_string();
    let mut out = json!({ "provider": "forgejo", "kind": if issue { "issue" } else { "pr" } });
    for k in ["provider", "api", "login", "host"] {
        if let Some(v) = c[k].as_str() {
            out[k] = json!(v);
        }
    }
    if let Some(k) = c["kind"].as_str().filter(|k| ["pr", "issue"].contains(k)) {
        out["kind"] = json!(k);
    }
    if let (Some(repo), Some(n)) = (c["repo"].as_str(), c["number"].as_u64()) {
        out["repo"] = json!(repo);
        out["number"] = json!(n);
        match &dir {
            Some(d) => out["dir"] = json!(d),
            None => github_by_default(&mut out, c),
        }
        return Ok(out);
    }
    let what = c[if issue { "issue" } else { "pr" }]
        .as_str()
        .or(c["ref"].as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or("say which pull request or issue: {\"pr\" | \"issue\": URL | OWNER/REPO#N | N}")?;
    if issue && what == "new" {
        let mut out = issue::new_config(c, out, dir).await?;
        github_by_default(&mut out, c);
        return Ok(out);
    }
    // M38: a GitHub link (`…/pull/N`), on github.com or an Enterprise host.
    if let Some((host, repo, n)) = github::pr_url(what) {
        out["provider"] = json!("github");
        if c["api"].as_str().is_none() {
            out["api"] = json!(github::api_for(&host));
        }
        out["host"] = json!(host);
        out["repo"] = json!(repo);
        out["number"] = json!(n);
        if let Some(d) = &dir
            && let Some((top, _)) = clone_of(d, Some(&repo)).await
        {
            out["dir"] = json!(top);
        }
        return Ok(out);
    }
    // M37: a GitHub issue's link.
    if let Some((host, repo, n)) = github::issue_url(what) {
        out["provider"] = json!("github");
        out["kind"] = json!("issue");
        if c["api"].as_str().is_none() {
            out["api"] = json!(github::api_for(&host));
        }
        out["host"] = json!(host);
        out["repo"] = json!(repo);
        out["number"] = json!(n);
        if let Some(d) = &dir
            && let Some((top, _)) = clone_of(d, Some(&repo)).await
        {
            out["dir"] = json!(top);
        }
        return Ok(out);
    }
    if let Some((host, repo, n, api)) = util::parse_mr_url(what) {
        // M39: a GitLab merge request's link.
        out["provider"] = json!("gitlab");
        out["host"] = json!(host);
        out["repo"] = json!(repo);
        out["number"] = json!(n);
        if c["api"].as_str().is_none() {
            out["api"] = json!(api);
        }
        if let Some(d) = &dir
            && let Some((top, _)) = clone_of(d, Some(&repo)).await
        {
            out["dir"] = json!(top);
        }
        return Ok(out);
    }
    if what.starts_with("http://") || what.starts_with("https://") {
        let (host, repo, n, api, kind) = parse_item_url(what)?;
        out["kind"] = json!(kind);
        out["host"] = json!(host);
        out["repo"] = json!(repo);
        out["number"] = json!(n);
        if out.get("api").is_none() {
            out["api"] = json!(api);
        }
        if let Some(d) = &dir
            && let Some((top, _)) = clone_of(d, Some(&repo)).await
        {
            out["dir"] = json!(top);
        }
        return Ok(out);
    }
    // `GROUP/PROJECT!N` is GitLab's way of naming a merge request.
    let bang = what.contains('!');
    if bang {
        out["provider"] = json!("gitlab");
    }
    let (repo, n) = match what.split_once('#').or_else(|| what.split_once('!')) {
        Some((r, n)) if !r.is_empty() => (Some(r.trim_matches('/').to_owned()), n),
        Some((_, n)) => (None, n),
        None => (None, what),
    };
    let thing = if issue { "an issue" } else { "a PR" };
    let n: u64 = n.parse().map_err(|_| format!("{what}: not {thing} (URL, OWNER/REPO#N or N)"))?;
    out["number"] = json!(n);
    match (repo, dir) {
        (Some(repo), dir) => {
            if let Some(d) = dir {
                if let Some((top, host)) = clone_of(&d, Some(&repo)).await {
                    out["dir"] = json!(top);
                    out["host"] = json!(host);
                } else if let Ok((_, host, _)) = remote_of(&d).await
                    && github::is_github_host(&host)
                {
                    // M38: OWNER/REPO#N from a GitHub clone is on GitHub.
                    out["host"] = json!("github.com");
                }
            }
            out["repo"] = json!(repo);
        }
        (None, Some(d)) => {
            let (top, host, repo) = remote_of(&d).await?;
            out["dir"] = json!(top);
            out["host"] = json!(host);
            out["repo"] = json!(repo);
        }
        (None, None) => return Err(format!("#{n} in which repository? Run it in a clone, or say OWNER/REPO#{n}")),
    }
    // M38: a clone on github.com is a GitHub PR (its remote's SSH host may
    // be `ssh.github.com`).
    if c["provider"].as_str().is_none()
        && let Some(h) = out["host"].as_str().filter(|h| github::is_github_host(h))
    {
        let api = c["api"].as_str().map_or_else(|| github::api_for(h), str::to_owned);
        out["provider"] = json!("github");
        out["host"] = json!("github.com");
        out["api"] = json!(api);
    }
    // A clone on a GitLab host is GitLab's (others are told by a link, `!N`
    // or `provider`).
    if let Some(h) = out["host"].as_str()
        && util::known_host(h)
        && c["provider"].as_str().is_none()
    {
        out["provider"] = json!("gitlab");
    }
    github_by_default(&mut out, c);
    if out["provider"] == "gitlab" && out["api"].is_null() {
        let host = out["host"].as_str().unwrap_or("gitlab.com").to_owned();
        out["host"] = json!(host);
        out["api"] = json!(format!("https://{host}/api/v4"));
    }
    Ok(out)
}

/// A config that says nothing of its forge (no `provider`, no host, no clone's
/// remote) is GitHub's, on github.com, whether Labs is on or not (#1009). This
/// is the one place that choice is made.
fn github_by_default(out: &mut Value, c: &Value) {
    if out["provider"] == "forgejo" && c["provider"].is_null() && out["host"].is_null() {
        out["provider"] = json!("github");
        out["host"] = json!("github.com");
        out["api"] = json!(github::api_for("github.com"));
    }
}

/// `https://host/owner/name/pulls/N` → (host, owner/name, N, API base).
#[allow(dead_code)] // M37's callers take issues too: `parse_item_url`.
pub fn parse_pr_url(u: &str) -> Result<(String, String, u64, String), String> {
    match parse_item_url(u)? {
        (host, repo, n, api, ItemKind::Pr) => Ok((host, repo, n, api)),
        _ => Err(format!("{u}: not a pull request's address (…/OWNER/REPO/pulls/N)")),
    }
}

/// A PR's or (M37) an issue's address (`…/OWNER/REPO/pulls/N`,
/// `…/issues/N`) → (host, owner/name, N, API base, which).
pub fn parse_item_url(u: &str) -> Result<(String, String, u64, String, ItemKind), String> {
    let url = url::Url::parse(u).map_err(|e| format!("{u}: {e}"))?;
    let host = login::url_host(u).ok_or_else(|| format!("{u}: no host"))?;
    let segs: Vec<&str> = url.path_segments().map(|s| s.filter(|x| !x.is_empty()).collect()).unwrap_or_default();
    let at = segs.iter().position(|s| matches!(*s, "pulls" | "pull" | "issues")).filter(|i| *i >= 2);
    let (Some(i), Some(n)) = (at, at.and_then(|i| segs.get(i + 1)).and_then(|n| n.parse::<u64>().ok())) else {
        return Err(format!("{u}: not a pull request's or issue's address (…/OWNER/REPO/pulls/N, …/issues/N)"));
    };
    let kind = if segs[i] == "issues" { ItemKind::Issue } else { ItemKind::Pr };
    let base = segs[..i - 2].join("/");
    let repo = format!("{}/{}", segs[i - 2], segs[i - 1]);
    let prefix = if base.is_empty() { String::new() } else { format!("/{base}") };
    let api = format!("{}://{host}{prefix}/api/v1", url.scheme());
    Ok((host, repo, n, api, kind))
}

/// `git remote -v` in a local directory: (its top, url) per remote.
async fn remotes(dir: &str) -> Option<(String, Vec<(String, String)>)> {
    let git = |args: &[&str]| {
        tokio::process::Command::new("git").arg("-C").arg(dir).args(args).env("GIT_OPTIONAL_LOCKS", "0").output()
    };
    let top = git(&["rev-parse", "--show-toplevel"]).await.ok().filter(|o| o.status.success())?;
    let top = String::from_utf8_lossy(&top.stdout).trim().to_owned();
    let out = git(&["remote", "-v"]).await.ok()?;
    let mut rs: Vec<(String, String)> = Vec::new();
    for l in String::from_utf8_lossy(&out.stdout).lines() {
        let mut p = l.split_whitespace();
        if let (Some(name), Some(url)) = (p.next(), p.next())
            && !rs.iter().any(|(n, _)| n == name)
        {
            rs.push((name.to_owned(), url.to_owned()));
        }
    }
    Some((top, rs))
}

/// The clone in `dir` of `repo` (any, if `None`): its top and the remote's
/// host.
async fn clone_of(dir: &str, repo: Option<&str>) -> Option<(String, String)> {
    let (top, rs) = remotes(dir).await?;
    rs.iter()
        .filter_map(|(_, u)| login::parse_remote(u))
        .find(|(_, p)| repo.is_none_or(|r| r.eq_ignore_ascii_case(p)))
        .map(|(h, _)| (top.clone(), h))
}

/// The repository `dir` is a clone of: `upstream` is where PRs go, else
/// `origin`, else the first remote.
async fn remote_of(dir: &str) -> Result<(String, String, String), String> {
    let (top, rs) = remotes(dir).await.ok_or_else(|| format!("{dir} isn't in a git repository"))?;
    let pick = ["upstream", "origin"].iter().find_map(|n| rs.iter().find(|(r, _)| r == n)).or(rs.first());
    let (_, url) = pick.ok_or_else(|| format!("{top} has no remote"))?;
    let (host, repo) = login::parse_remote(url).ok_or_else(|| format!("can't tell the forge from the remote {url}"))?;
    Ok((top, host, repo))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #2130: a pin polls at the platform's pace. Drawn and open, every 30 s
    /// (it was 10 s); settled or not drawn, every 3 minutes; failures back
    /// off from there to 3 minutes, and a success starts over.
    #[test]
    fn a_pin_polls_at_the_platforms_pace() {
        let s = Duration::from_secs;
        let wait = |drawn, settled, misses| pinned_wait(FAST, SLOW, drawn, settled, misses);
        assert_eq!(wait(true, false, 0), s(30));
        assert_eq!(wait(false, false, 0), s(180));
        assert_eq!(wait(true, true, 0), s(180), "a merged or closed PR changes rarely");
        assert_eq!(wait(true, false, 1), s(30));
        assert_eq!(wait(true, false, 3), s(40));
        assert_eq!(wait(true, false, 4), s(80));
        assert_eq!(wait(true, false, 6), s(180));
        assert_eq!(wait(true, false, 40), s(180), "never past slow");
        // Tests' intervals: never more often than slow.
        let ms = Duration::from_millis;
        assert_eq!(pinned_wait(ms(200), ms(200), true, false, 0), ms(200));
    }

    /// A config an older daemon saved (before `seen_ms`, `log_mark`, the
    /// settled fields on drafts, M37's link and new issue) still reads: the
    /// block's state is kept in it, and it's now made of proto's types.
    #[test]
    fn a_config_an_older_daemon_saved_still_reads() {
        let old = json!({
            "provider": "forgejo", "repo": "o/r", "number": 7,
            "api": null, "login": "t", "host": null, "dir": null,
            "drafts": [
                { "id": "d1", "method": "comment", "body": "text", "by": "mcp:x", "at_ms": 5 },
                { "id": "d2", "method": "review", "event": "request_changes", "body": "no", "by": "an agent",
                  "at_ms": 6, "status": "sent", "settled_by": "jake", "settled_ms": null, "url": null, "error": null },
            ],
        });
        let c: Config = serde_json::from_value(old).unwrap();
        assert_eq!(c.kind, ItemKind::Pr);
        assert_eq!((c.seen_ms, c.log_mark), (0, 0));
        assert_eq!(c.drafts[0].status, DraftStatus::Waiting);
        assert_eq!(
            c.drafts[1].write,
            Write::Review {
                event: ReviewEvent::RequestChanges,
                body: Some("no".into()),
                comments: vec![],
                commit: None
            }
        );
        assert!(c.link.is_none() && c.new.is_none());
        // M37's: a new issue and a link with nothing but what they began with.
        let c: Config = serde_json::from_value(json!({
            "repo": "o/r", "number": 0, "kind": "issue", "new": { "title": "T" },
            "link": { "branch": "b", "worktree": "/w", "base": "main", "block": 3, "agent": "claude", "at_ms": 1 },
        }))
        .unwrap();
        assert_eq!(c.new.unwrap().status, DraftStatus::Waiting);
        assert_eq!(c.link.unwrap().pr, None);
    }

    /// A git repository with a commit on `main`, its own `origin`,
    /// and a worktree an illogical daemon made in `.illogical/worktrees/NAME`.
    #[cfg(unix)]
    fn repo_with_old_worktree(tag: &str, name: &str, detached: bool) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("arugula-wt-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        let wt = format!(".illogical/worktrees/{name}");
        let add = if detached {
            format!("git worktree add -q --detach {wt}")
        } else {
            format!("git worktree add -q -b {name} {wt}")
        };
        let script = format!(
            "git init -q -b main && git -c user.name=a -c user.email=a@b commit -q --allow-empty -m one \
             && git remote add origin \"$PWD\" && {add}"
        );
        let st = std::process::Command::new("sh").arg("-c").arg(script).current_dir(&dir).status().unwrap();
        assert!(st.success());
        dir
    }

    #[cfg(unix)]
    #[test]
    fn an_older_daemons_pr_worktree_is_used_where_it_is() {
        let dir = repo_with_old_worktree("pr", "pr-5", true);
        let d = dir.display().to_string();
        let out = std::process::Command::new("sh")
            .args(["-c", WORKTREE, "sh", &d, "5", "refs/heads/main", "main", "o/r", ""])
            .output()
            .unwrap();
        let out = String::from_utf8_lossy(&out.stdout);
        let want = format!("ok {d}/.illogical/worktrees/pr-5 ");
        assert!(out.lines().last().is_some_and(|l| l.starts_with(&want)), "{out}");
        assert!(!dir.join(".arugula").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Arugula #2438: a PR's worktree that git can't add says git's
    /// `fatal:` line, not the advice Apple git 2.50 ends its lock error with.
    #[cfg(unix)]
    #[test]
    fn a_failed_pr_worktree_says_gits_fatal_line() {
        let dir = repo_with_old_worktree("why", "other", true);
        let d = dir.display().to_string();
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        let git =
            String::from_utf8(std::process::Command::new("sh").args(["-c", "command -v git"]).output().unwrap().stdout)
                .unwrap();
        std::fs::write(
            dir.join("said"),
            "fatal: cannot lock ref 'HEAD': Unable to create '/r/.git/HEAD.lock': File exists.\n\n\
             Another git process seems to be running in this repository, e.g.\n\
             an editor opened by 'git commit'. Please make sure all processes\n\
             are terminated then try again. If it still fails, a git process\n\
             may have crashed in this repository earlier:\n\
             remove the file manually to continue.\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("bin/git"),
            format!("#!/bin/sh\n[ \"$1\" = worktree ] && [ \"$2\" = add ] && {{ cat '{d}/said' >&2; exit 128; }}\nexec '{}' \"$@\"\n", git.trim()),
        )
        .unwrap();
        let st = std::process::Command::new("chmod").arg("+x").arg(dir.join("bin/git")).status().unwrap();
        assert!(st.success());
        let out = std::process::Command::new("sh")
            .args(["-c", WORKTREE, "sh", &d, "5", "refs/heads/main", "main", "o/r", ""])
            .env("PATH", format!("{d}/bin:{}", std::env::var("PATH").unwrap()))
            .output()
            .unwrap();
        let out = String::from_utf8_lossy(&out.stdout);
        assert_eq!(
            out.lines().last(),
            Some(
                "err git worktree add failed: fatal: cannot lock ref 'HEAD': Unable to create '/r/.git/HEAD.lock': File exists."
            ),
            "{out}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn pr_links() {
        let p = parse_pr_url("https://git.inevitable.fyi/jhgaylor/illogical/pulls/84").unwrap();
        assert_eq!(
            p,
            ("git.inevitable.fyi".into(), "jhgaylor/illogical".into(), 84, "https://git.inevitable.fyi/api/v1".into())
        );
        let p = parse_pr_url("http://127.0.0.1:3000/o/r/pulls/7/files").unwrap();
        assert_eq!(p.3, "http://127.0.0.1:3000/api/v1");
        let p = parse_pr_url("https://h.example/forge/o/r/pulls/2").unwrap();
        assert_eq!((p.1.as_str(), p.3.as_str()), ("o/r", "https://h.example/forge/api/v1"));
        assert!(parse_pr_url("https://h.example/o/r/issues/2").is_err());
    }

    #[tokio::test]
    async fn configs_from_what_was_given() {
        let c =
            resolve_config(&json!({ "pr": "https://git.inevitable.fyi/jhgaylor/illogical/pulls/84" })).await.unwrap();
        assert_eq!(c["repo"], "jhgaylor/illogical");
        assert_eq!(c["number"], 84);
        assert_eq!(c["host"], "git.inevitable.fyi");
        let c = resolve_config(&json!({ "pr": "o/r#12" })).await.unwrap();
        assert_eq!((c["repo"].as_str(), c["number"].as_u64()), (Some("o/r"), Some(12)));
        assert!(resolve_config(&json!({ "pr": "12" })).await.unwrap_err().contains("which repository"));
        assert!(resolve_config(&json!({ "pr": "o/r#x" })).await.is_err());
        assert!(resolve_config(&json!({})).await.is_err());
    }

    #[tokio::test]
    async fn github_configs() {
        let c = resolve_config(&json!({ "pr": "https://github.com/cli/cli/pull/14519" })).await.unwrap();
        assert_eq!((c["provider"].as_str(), c["api"].as_str()), (Some("github"), Some("https://api.github.com")));
        assert_eq!(
            (c["repo"].as_str(), c["number"].as_u64(), c["host"].as_str()),
            (Some("cli/cli"), Some(14519), Some("github.com"))
        );
        let c = resolve_config(&json!({ "pr": "https://ghe.example.com/o/r/pull/3/files" })).await.unwrap();
        assert_eq!(
            (c["provider"].as_str(), c["api"].as_str()),
            (Some("github"), Some("https://ghe.example.com/api/v3"))
        );
        // Forgejo's links stay Forgejo's.
        let c =
            resolve_config(&json!({ "pr": "https://git.inevitable.fyi/jhgaylor/illogical/pulls/84" })).await.unwrap();
        assert_eq!(c["provider"], "forgejo");
        // A whole config keeps its provider.
        let c =
            resolve_config(&json!({ "provider": "github", "api": "http://127.0.0.1:1", "repo": "o/r", "number": 2 }))
                .await
                .unwrap();
        assert_eq!((c["provider"].as_str(), c["api"].as_str()), (Some("github"), Some("http://127.0.0.1:1")));
        assert_eq!(Write::from_call("rerun_checks", &json!({})).unwrap(), Write::Rerun);
        assert_eq!(serde_json::to_value(Write::Rerun).unwrap(), json!({ "method": "rerun_checks" }));
    }

    /// Arugula #1789: a pull request opened to review it keeps saying so,
    /// and its block leads with Files; an issue never does.
    #[tokio::test]
    async fn opened_to_review() {
        let dir = std::env::temp_dir();
        let c = open_config(&json!({ "pr": "o/r#12", "review": true }), &dir).await.unwrap();
        assert_eq!(c["review"], true);
        let config: Config = serde_json::from_value(c).unwrap();
        assert!(config.review);
        assert!(open_config(&json!({ "pr": "o/r#12" }), &dir).await.unwrap().get("review").is_none());
        assert!(open_config(&json!({ "issue": "o/r#3", "review": true }), &dir).await.unwrap().get("review").is_none());
        let old: Config = serde_json::from_value(json!({ "repo": "o/r", "number": 1 })).unwrap();
        assert!(!old.review && serde_json::to_value(&old).unwrap().get("review").is_none());
    }

    #[tokio::test]
    async fn a_bare_reference_is_githubs() {
        let r = |v: Value| async move { resolve_config(&v).await.unwrap() };
        let c = r(json!({ "pr": "o/r#12" })).await;
        assert_eq!((c["provider"].as_str(), c["host"].as_str()), (Some("github"), Some("github.com")));
        assert_eq!(c["api"], "https://api.github.com");
        // The repository and number given apart say no more of the forge.
        let c = r(json!({ "repo": "o/r", "number": 12 })).await;
        assert_eq!((c["provider"].as_str(), c["host"].as_str()), (Some("github"), Some("github.com")));
        assert_eq!((c["repo"].as_str(), c["number"].as_u64()), (Some("o/r"), Some(12)));
        // Not guessed for what says otherwise.
        assert_eq!(r(json!({ "pr": "o/r#3", "host": "git.inevitable.fyi" })).await["provider"], "forgejo");
        assert_eq!(r(json!({ "pr": "o/r#3", "provider": "forgejo" })).await["provider"], "forgejo");
        assert_eq!(r(json!({ "pr": "g/p!3" })).await["provider"], "gitlab");
        assert_eq!(r(json!({ "pr": "https://git.example/o/r/pulls/3" })).await["provider"], "forgejo");
    }

    #[tokio::test]
    async fn gitlab_configs() {
        let c =
            resolve_config(&json!({ "pr": "https://gitlab.com/gitlab-org/cli/-/merge_requests/3941" })).await.unwrap();
        assert_eq!(
            (c["provider"].as_str(), c["repo"].as_str(), c["number"].as_u64()),
            (Some("gitlab"), Some("gitlab-org/cli"), Some(3941))
        );
        assert_eq!((c["host"].as_str(), c["api"].as_str()), (Some("gitlab.com"), Some("https://gitlab.com/api/v4")));
        let c = resolve_config(&json!({ "pr": "http://127.0.0.1:9/g/sub/p/-/merge_requests/2" })).await.unwrap();
        assert_eq!((c["repo"].as_str(), c["api"].as_str()), (Some("g/sub/p"), Some("http://127.0.0.1:9/api/v4")));
        // GitLab's own notation; a host it's known by.
        let c = resolve_config(&json!({ "pr": "gitlab-org/cli!12" })).await.unwrap();
        assert_eq!((c["provider"].as_str(), c["number"].as_u64()), (Some("gitlab"), Some(12)));
        assert_eq!(c["api"], "https://gitlab.com/api/v4");
        let c = resolve_config(&json!({ "pr": "o/r#3", "host": "gitlab.example.org" })).await.unwrap();
        assert_eq!(
            (c["provider"].as_str(), c["api"].as_str()),
            (Some("gitlab"), Some("https://gitlab.example.org/api/v4"))
        );
        // Forgejo stays Forgejo.
        let c = resolve_config(&json!({ "pr": "o/r#3", "host": "git.inevitable.fyi" })).await.unwrap();
        assert_eq!(c["provider"], "forgejo");
        assert_eq!(Write::from_call("rerun_checks", &json!({})).unwrap(), Write::Rerun);
        assert_eq!(serde_json::to_value(Write::Rerun).unwrap(), json!({ "method": "rerun_checks" }));
    }

    #[test]
    fn drafts_as_cards() {
        let d = Draft {
            id: "d1".into(),
            write: Write::Comment { body: "LGTM".into() },
            by: "mcp:claude-code".into(),
            at_ms: 5,
            status: DraftStatus::Waiting,
            settled_by: None,
            settled_ms: None,
            url: None,
            error: None,
        };
        let a = draft_ask(&d, "o/r", 84);
        assert_eq!((a.kind, a.source.as_str(), a.agent.as_deref()), (AskKind::Form, "forge", Some("claude-code")));
        assert_eq!(a.message, "claude-code drafted a comment on o/r#84");
        let s = a.schema.unwrap();
        assert_eq!(s["properties"]["body"]["default"], "LGTM");
        assert_eq!(s["properties"]["body"]["format"], "markdown");
        assert_eq!(s["required"], json!(["body"]));
        // The card's edits are what's sent.
        assert_eq!(
            edited(&d.write, &json!({ "body": "LGTM, thanks" })),
            Write::Comment { body: "LGTM, thanks".into() }
        );
        let r = Write::Review { event: ReviewEvent::Comment, body: Some("hm".into()), comments: vec![], commit: None };
        assert_eq!(
            edited(&r, &json!({ "event": "request_changes" })),
            Write::Review {
                event: ReviewEvent::RequestChanges,
                body: Some("hm".into()),
                comments: vec![],
                commit: None
            }
        );
        let v = serde_json::to_value(&d).unwrap();
        assert_eq!((v["method"].as_str(), v["body"].as_str()), (Some("comment"), Some("LGTM")));
    }

    #[test]
    fn writes_from_calls() {
        assert!(Write::from_call("comment", &json!({})).is_err());
        assert_eq!(
            Write::from_call("review", &json!({ "event": "approve" })).unwrap(),
            Write::Review { event: ReviewEvent::Approve, body: None, comments: vec![], commit: None }
        );
        assert!(Write::from_call("review", &json!({ "event": "request_changes" })).is_err());
        assert!(Write::from_call("review", &json!({ "event": "yes" })).is_err());
        assert!(Write::from_call("merge", &json!({ "style": "octopus" })).is_err());
        assert_eq!(
            Write::from_call("merge", &json!({ "style": "squash" })).unwrap(),
            Write::Merge { style: Some("squash".into()) }
        );
    }
}
