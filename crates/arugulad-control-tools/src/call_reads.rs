//! A call's talker's reads on demand (Arugula #2005, #2001's ticket 4):
//! what it may look up when a question on the call isn't answered by its
//! pack ([`crate::call_pack`]), with one tool call before it speaks.
//!
//! The worker (#1922) holds no control credential, so it asks the daemon
//! up its pipe ([`ReadAsk`], `talker.read`), and the daemon reads as the
//! talker, with its call's read-only credential (#2003, [`PackAsk::acting`])
//! and answers down it ([`ReadDone`], `talker.read.done`). The worker is
//! told what it may ask for with its pack ([`tools`]).
//!
//! The rules, on top of what control's credential allows:
//!
//! - **Reads only**, from [`TOOLS`]: the zone's digest since the talker
//!   joined, its notes, a board, an issue or PR (with its checks), a thread
//!   and a Doc. Nothing here writes.
//! - **A Doc by its id or title** (#2147): the call's board's Docs, as
//!   its pack names them, are read in the board's project. A staff room
//!   has no board (#2237): its Docs are the zone's projects', its own
//!   project's first. A title is matched whatever its case, spacing or
//!   punctuation, or by a paraphrase that shares most of its words
//!   ([`titled`], #2484). An id that's only `pdc_` is refused before
//!   anything is read.
//! - **A short Doc whole, never a whole large one** (#2154): one that fits
//!   [`DOC_WHOLE_MAX_TOKENS`] comes whole; a bigger one is answered with its
//!   outline (its sections' ids and headings) and the passages that best
//!   match the `question`, and the talker can read one `section` next
//!   ([`doc_text`]). The answer says which it was ([`Shape`]).
//! - **In its zone:** a project, room or Doc outside the character's zone
//!   is refused here before it's read, as the pack does.
//! - **Short:** one read at a time per call, each answered within
//!   [`READ_TIMEOUT`] and cut to [`READ_MAX_TOKENS`], so the talker speaks
//!   soon. A question that needs more goes to the character's session.
//! - **Never a session's own state:** a Doc's `Place` sections are left
//!   out, as they are from the pack.
//! - **Never a private room** (#2063): a DM, a staff room or an
//!   invite-only channel isn't read, unless it's the call's own room, since
//!   whatever the talker reads it may say aloud to everyone on the call.
//!   The refusal says which kind ([`Private`]), so the talker says so.

use std::{
    fmt::Write as _,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use arugula_control_wire::{
    boards::{BoardList, BoardView, agent_board, agent_project_boards},
    chat::{AgentMessages, AgentRoom, ChatKind, ChatMessage, agent_messages, talker_via},
    events::{AGENT_DIGEST, Digest, SCOPE_ZONE},
    issues::{Issue, agent_issue, agent_project_issue},
    project_docs::{DocList, DocView, Section, agent_project_doc, agent_project_docs},
    projects::{ForgeChecks, ForgeItem, ForgeItems},
};
use arugulad_base::acting::as_character;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    call_pack::{
        Control, Keep, LINE_MAX, PERSONAL_HOME, PackAsk, Reads, Target, ago, board_docs, clip, digest, fit, get, notes,
        one_line, posts, read_notes, room_fit, room_in_zone, shown, target, thread, tokens, who,
    },
    server::App,
};

/// The most one read's answer may be, in [`tokens`]: about a minute of
/// speech's worth of facts, which keeps the talker's next turn quick.
pub const READ_MAX_TOKENS: u32 = 800;

/// The most a Doc read whole may be, in [`tokens`] (#2237): a stand-up of
/// about 5 KB, so a short Doc is never cut to its outline, which the talker
/// can't follow with another read on the same turn.
pub const DOC_WHOLE_MAX_TOKENS: u32 = 1600;

/// How long a read may take before it's given up and the talker leaves the
/// question to the thread.
pub const READ_TIMEOUT: Duration = Duration::from_secs(3);

/// How many of a thread's posts a read gives.
const THREAD_POSTS: usize = 20;

/// The most of one post a thread's read keeps, in characters: more than
/// the pack's [`LINE_MAX`], so the talker can quote a long post, such as a
/// list of decisions (#2124). The newest are kept first.
const READ_LINE_MAX: usize = 1500;

/// How many threads under a room's posts a read opens, the newest
/// (#2235): their newest [`REPLIES_SHOWN`] replies go under the post, so a
/// question asked in a thread before the call is seen.
const THREADS_OPENED: usize = 3;
const REPLIES_SHOWN: usize = 2;
/// How long the threads' one round of reads may take, inside
/// [`READ_TIMEOUT`]: past it they're left shut and the room is read
/// without them, so a slow control slows no answer for long (#2112).
const THREADS_WAIT: Duration = Duration::from_millis(1200);

/// The most of an opened thread's first post and of each reply a read
/// keeps, in characters: a post and its replies are kept or left out
/// together, so they share about one [`READ_MAX_TOKENS`].
const OPENED_POST_MAX: usize = 500;
const REPLY_MAX: usize = 1000;

/// The notes' sections' budgets in a read: smaller than the pack's, so all
/// three fit in [`READ_MAX_TOKENS`].
const NOTES_BUDGETS: [u32; 3] = [350, 200, 230];

/// One read the talker may ask for.
pub struct Tool {
    pub name: &'static str,
    pub description: &'static str,
    /// Its arguments' JSON schema's `properties`, and which are required.
    pub properties: fn() -> Value,
    pub required: &'static [&'static str],
}

/// What the talker may read on demand, in the order it's offered.
pub static TOOLS: &[Tool] = &[
    Tool {
        name: "digest_since_join",
        description: "What happened in your zone since you joined the call: issues, PRs, boards and posts.",
        properties: || json!({}),
        required: &[],
    },
    Tool {
        name: "notes",
        description: "Your notes as they are now: Open items, Hazards and Decisions.",
        properties: || json!({}),
        required: &[],
    },
    Tool {
        name: "board_read",
        description: "A board's rows: what's under way, in review, next and done, with each row's note.",
        properties: || json!({ "board": { "type": "string", "description": "Its id (brd_...) or its title." } }),
        required: &["board"],
    },
    Tool {
        name: "forge_read",
        description: "An issue or PR: its state, and a PR's checks.",
        properties: || json!({ "item": { "type": "string", "description": "#N (an issue of this project), owner/repo#N, or its id (iss_... or fi_...)." } }),
        required: &["item"],
    },
    Tool {
        name: "read_thread",
        description: "A room's last posts and their threads' newest replies: this call's room, before the call too, by default.",
        properties: || {
            json!({
                "room": { "type": "string", "description": "The room's id, or an issue's or board's (iss_..., brd_...). Default: this call's." },
                "thread": { "type": "integer", "description": "The replies to this post (its seq) instead." },
            })
        },
        required: &[],
    },
    Tool {
        name: "doc_read",
        description: "A Doc: a big one's outline and the parts that answer question; read again with section for one.",
        properties: || {
            json!({
                "doc": { "type": "string", "description": "Its id (pdc_ and 32 hex digits) or its title, as above." },
                "question": { "type": "string", "description": "What was asked, in its own words: the Doc's parts that answer it are read." },
                "section": { "type": "string", "description": "One section: its id (s4) or heading, from the outline." },
                "project": { "type": "string", "description": "Its project (prj_...), for a Doc that isn't this call's." },
            })
        },
        required: &["doc"],
    },
];

/// [`TOOLS`] as Anthropic tool definitions, for the worker: sent down the
/// pipe with the pack, so it never names a read this daemon doesn't make.
/// A board's lead (`lead`, Arugula #2141) keeps no notes, and its
/// `board_read` needs no board: its own is read.
pub fn tools(lead: bool) -> Value {
    let all: Vec<Value> = TOOLS
        .iter()
        .filter(|t| !(lead && t.name == "notes"))
        .map(|t| {
            let mut props = (t.properties)();
            let mut required = t.required;
            if lead && t.name == "board_read" {
                props["board"]["description"] = json!("Its id (brd_...) or its title. Default: the board you lead.");
                required = &[];
            }
            json!({
                "name": t.name,
                "description": t.description,
                "input_schema": { "type": "object", "properties": props, "required": required },
            })
        })
        .collect();
    Value::Array(all)
}

/// `{"type": "talker.read", "id", "tool", "args"}`: the worker asks for
/// one read.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct ReadAsk {
    /// The worker's, sent back on the answer.
    pub id: String,
    /// One of [`TOOLS`].
    pub tool: String,
    #[serde(default)]
    pub args: Value,
}

/// `{"type": "talker.read.done", "id", "ok", ...}`: what was read, as text
/// for the talker's prompt, or why not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadDone {
    /// Always `talker.read.done`.
    #[serde(rename = "type")]
    pub kind: String,
    pub id: String,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// [`tokens`] in `text`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// A read refused as private (#2063): the room's kind, never the room.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub private: Option<Private>,
    /// A Doc's read (#2237): whole, or only part of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<Shape>,
}

/// What a Doc's read gave (#2237), for the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    /// The Doc, whole.
    Whole,
    /// Its outline, with the passages that match, if any.
    Outline,
    /// One section, whole or the part that matches.
    Section,
}

/// A room a call's read never reads, unless it's the call's own (#2063).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Private {
    /// A DM, of two people or more.
    Dm,
    /// A person's staff room with their agents.
    Staff,
    /// An invite-only channel.
    Private,
}

impl Private {
    /// What makes `room` private, if anything does.
    pub fn of(room: &AgentRoom) -> Option<Self> {
        if room.kind == ChatKind::Dm || room.with.is_some() || !room.others.is_empty() {
            Some(Self::Dm)
        } else if room.staff {
            Some(Self::Staff)
        } else if room.private {
            Some(Self::Private)
        } else {
            None
        }
    }
}

/// Why a read wasn't made.
enum Refused {
    Failed(String),
    Private(Private),
}

impl From<String> for Refused {
    fn from(why: String) -> Self {
        Self::Failed(why)
    }
}

/// [`ReadDone`]'s `type`.
pub const READ_DONE: &str = "talker.read.done";

impl ReadDone {
    fn ok(id: &str, text: String, shape: Option<Shape>) -> Self {
        Self {
            kind: READ_DONE.into(),
            id: id.to_owned(),
            ok: true,
            tokens: Some(tokens(&text)),
            text: Some(text),
            error: None,
            private: None,
            shape,
        }
    }

    /// A read that wasn't made, and why.
    pub fn failed(id: &str, why: String) -> Self {
        Self {
            kind: READ_DONE.into(),
            id: id.to_owned(),
            ok: false,
            text: None,
            tokens: None,
            error: Some(why),
            private: None,
            shape: None,
        }
    }

    fn private(id: &str, kind: Private) -> Self {
        Self { private: Some(kind), ..Self::failed(id, "a private room isn't read on a call".into()) }
    }
}

/// One call's talker's reads: whom they're made as, since when, and the
/// one in flight.
pub struct Talker {
    pub ask: PackAsk,
    /// When it joined (ms): `digest_since_join` reads from here.
    pub joined: u64,
    /// The zone's projects, once a read has learned them.
    zone: Mutex<Option<Vec<String>>>,
    busy: AtomicBool,
    /// [`READ_TIMEOUT`], but in tests.
    timeout: Duration,
}

/// Clears [`Talker::busy`] however the read ends, a timeout too.
struct Busy<'a>(&'a AtomicBool);

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl Talker {
    pub fn new(ask: PackAsk, joined: u64) -> Self {
        Self { ask, joined, zone: Mutex::new(None), busy: AtomicBool::new(false), timeout: READ_TIMEOUT }
    }

    /// Answer `ask` as the talker, with its call's read-only credential.
    pub async fn answer(&self, app: &App, ask: ReadAsk) -> ReadDone {
        let acting = Some(self.ask.acting());
        Box::pin(as_character(acting, self.answer_with(&Control(app), ask, arugula_e2e::now_ms()))).await
    }

    /// Answer `ask` through `r`, at `now`: one at a time, within
    /// [`READ_TIMEOUT`].
    pub async fn answer_with(&self, r: &dyn Reads, ask: ReadAsk, now: u64) -> ReadDone {
        if self.busy.swap(true, Ordering::AcqRel) {
            return ReadDone::failed(&ask.id, "another read is under way: one at a time".into());
        }
        let _busy = Busy(&self.busy);
        match tokio::time::timeout(self.timeout, self.read(r, &ask, now)).await {
            Ok(Ok((text, shape))) => {
                let max = if shape == Some(Shape::Whole) { DOC_WHOLE_MAX_TOKENS } else { READ_MAX_TOKENS };
                ReadDone::ok(&ask.id, cut(text, max), shape)
            }
            Ok(Err(Refused::Failed(why))) => ReadDone::failed(&ask.id, why),
            Ok(Err(Refused::Private(kind))) => ReadDone::private(&ask.id, kind),
            Err(_) => ReadDone::failed(&ask.id, format!("it took more than {} ms", self.timeout.as_millis())),
        }
    }

    /// The read `ask` names, as text, and a Doc's [`Shape`].
    async fn read(&self, r: &dyn Reads, ask: &ReadAsk, now: u64) -> Result<(String, Option<Shape>), Refused> {
        let arg = |k: &str| ask.args.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
        let need = |k: &str| arg(k).ok_or_else(|| format!("{} needs {k}", ask.tool));
        Ok((
            match ask.tool.as_str() {
                "digest_since_join" => self.digest(r, now).await?,
                "notes" => {
                    let zone = self.zone(r).await?;
                    notes(&read_notes(r, &self.ask, &zone).await, NOTES_BUDGETS).0
                }
                "board_read" => {
                    let board = arg("board").or(self.ask.board.as_deref());
                    self.board(r, board.ok_or_else(|| format!("{} needs board", ask.tool))?).await?
                }
                "forge_read" => self.item(r, need("item")?).await?,
                "read_thread" => {
                    // A room that isn't an id is this call's (#2319: the LLM
                    // sent "this call's", and control refused the path).
                    let room = arg("room").filter(|r| is_id(r)).unwrap_or(&self.ask.room);
                    let thread = ask.args.get("thread");
                    let seq = thread.and_then(Value::as_i64).or_else(|| thread?.as_str()?.trim().parse().ok());
                    self.thread(r, room, seq, now).await?
                }
                "doc_read" => {
                    let d = self.doc(r, need("doc")?, arg("project")).await?;
                    let (text, shape) = doc_text(&d, arg("question"), arg("section"))?;
                    return Ok((text, Some(shape)));
                }
                other => return Err(format!("no read {other}: the talker reads only {}", names()).into()),
            },
            None,
        ))
    }

    /// The zone's projects: from the digest, read once.
    async fn zone(&self, r: &dyn Reads) -> Result<Vec<String>, String> {
        if let Some(z) = self.zone.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone() {
            return Ok(z);
        }
        let d = self.read_digest(r, None, 1).await?;
        Ok(self.learn(&d))
    }

    /// Keep the zone `d` names, once it's this character's.
    fn learn(&self, d: &Digest) -> Vec<String> {
        let z: Vec<String> = d.projects.iter().map(|p| p.id.clone()).collect();
        *self.zone.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(z.clone());
        z
    }

    async fn in_zone(&self, r: &dyn Reads, project: &str, what: &str) -> Result<(), String> {
        if self.zone(r).await?.iter().any(|p| p == project) {
            Ok(())
        } else {
            Err(format!("{what} isn't in this character's zone"))
        }
    }

    /// The zone's digest, from `since` (ms) or its last hour.
    async fn read_digest(&self, r: &dyn Reads, since: Option<u64>, limit: u32) -> Result<Digest, String> {
        // Finished before the read: the serializer isn't `Send`.
        let query = {
            let mut q = url::form_urlencoded::Serializer::new(String::new());
            q.append_pair("project", &self.ask.project).append_pair("scope", SCOPE_ZONE);
            q.append_pair("limit", &limit.to_string());
            if let Some(s) = since {
                q.append_pair("since", &s.to_string());
            }
            q.finish()
        };
        let d: Digest = get(r, &format!("{AGENT_DIGEST}?{query}")).await?;
        match d.zone.as_deref() {
            Some(z) if z == self.ask.zone => Ok(d),
            Some(z) => Err(format!("the digest read zone {z}, not this character's ({})", self.ask.zone)),
            None => Err("Arugula cloud gave no zone for this character".into()),
        }
    }

    async fn digest(&self, r: &dyn Reads, now: u64) -> Result<String, String> {
        let d = self.read_digest(r, Some(self.joined), 200).await?;
        let zone = self.learn(&d);
        let zone: Vec<&str> = zone.iter().map(String::as_str).collect();
        Ok(digest(Some(&d), &zone, now, "since you joined", READ_MAX_TOKENS).0)
    }

    /// A board by id, or by title among the character's project's.
    async fn board(&self, r: &dyn Reads, board: &str) -> Result<String, String> {
        let id = if board.starts_with("brd_") {
            board.to_owned()
        } else {
            let list: BoardList = get(r, &agent_project_boards(&self.ask.project)).await?;
            let want = board.to_lowercase();
            let found = list.boards.iter().find(|b| b.title.to_lowercase() == want);
            let found = found.or_else(|| list.boards.iter().find(|b| b.title.to_lowercase().contains(&want)));
            found.map(|b| b.id.clone()).ok_or_else(|| format!("no board called {board} in this project"))?
        };
        let b: BoardView = get(r, &agent_board(&id)).await?;
        self.in_zone(r, &b.board.project, &format!("board {id}")).await?;
        Ok(target(&Target::Board(Box::new(b)), READ_MAX_TOKENS).0)
    }

    /// An issue (`#N`, `iss_…`) or a forge item (`fi_…`, `owner/repo#N`).
    async fn item(&self, r: &dyn Reads, item: &str) -> Result<String, String> {
        let number = |s: &str| s.trim_start_matches('#').parse::<u64>().ok();
        if item.starts_with("iss_") || (!item.contains('/') && number(item).is_some()) {
            let path = match number(item) {
                Some(n) if !item.starts_with("iss_") => agent_project_issue(&self.ask.project, n),
                _ => agent_issue(item),
            };
            let i: Issue = get(r, &path).await?;
            self.in_zone(r, &i.project, &format!("issue #{}", i.number)).await?;
            return Ok(target(&Target::Issue(Box::new(i)), READ_MAX_TOKENS).0);
        }
        let id = if item.starts_with("fi_") {
            item.to_owned()
        } else {
            let (repo, n) =
                item.rsplit_once('#').ok_or_else(|| format!("{item}: give #N, owner/repo#N, iss_… or fi_…"))?;
            let n = number(n).ok_or_else(|| format!("{item}: give #N, owner/repo#N, iss_… or fi_…"))?;
            self.in_zone(r, &self.ask.project, "this project").await?;
            let query = url::form_urlencoded::Serializer::new(String::new())
                .append_pair("repo", repo)
                .append_pair("limit", "200")
                .finish();
            let path = format!("/api/projects/{}/items?{query}", self.ask.project);
            let items: ForgeItems = get(r, &path).await?;
            let found = items.items.iter().find(|i| i.number == n && i.repo.as_deref() == Some(repo));
            found.map(|i| i.id.clone()).ok_or_else(|| format!("{item} isn't among {repo}'s latest in this project"))?
        };
        let i: ForgeItem = get(r, &format!("/api/forge/items/{id}")).await?;
        let checks = if i.kind == "pr" {
            get::<ForgeChecks>(r, &format!("/api/forge/items/{id}/checks")).await.ok()
        } else {
            None
        };
        Ok(forge_item(&i, checks.as_ref()))
    }

    async fn thread(&self, r: &dyn Reads, room: &str, seq: Option<i64>, now: u64) -> Result<String, Refused> {
        let m = posts(r, room, seq, THREAD_POSTS).await?;
        // The zone's projects are read only for a room in a project.
        let projects = match &m.room.project {
            Some(p) if p != PERSONAL_HOME => self.zone(r).await?,
            _ => vec![],
        };
        if !room_in_zone(&m.room, &self.ask.zone, &projects, &self.ask.owner) {
            return Err(format!("room {room} isn't in this character's zone").into());
        }
        // Checked on the room control answered for, never on the id asked;
        // the call's own is named by its id or its object's.
        let own = m.room.id == self.ask.room || m.room.target.as_deref() == Some(&self.ask.room);
        if !own && let Some(kind) = Private::of(&m.room) {
            return Err(Refused::Private(kind));
        }
        let what = if room == self.ask.room { "This call's thread" } else { "Thread" };
        if seq.is_some() {
            return Ok(thread(Some(&m), now, what, READ_MAX_TOKENS, READ_LINE_MAX).0);
        }
        Ok(self.room(r, room, m, now, what).await)
    }

    /// A room's read (#2235): each post with its seq and how many replies
    /// it has, and under the newest [`THREADS_OPENED`] threads their newest
    /// replies. Those are read at once, within [`THREADS_WAIT`], and one
    /// that fails is left shut; how many and how long go in the daemon's log.
    /// This call's own hand-offs are left out: their answers are said on
    /// the call, which the talker has.
    async fn room(&self, r: &dyn Reads, room: &str, m: AgentMessages, now: u64, what: &str) -> String {
        let mine = talker_via(&self.ask.character);
        let list: Vec<&ChatMessage> = m
            .messages
            .iter()
            .filter(|p| shown(p) && !(p.via.as_deref() == Some(mine.as_str()) && p.at >= self.joined))
            .collect();
        let open: Vec<i64> = list
            .iter()
            .rev()
            .filter(|p| p.thread.as_ref().is_some_and(|t| t.replies > 0))
            .take(THREADS_OPENED)
            .map(|p| p.seq)
            .collect();
        let t0 = std::time::Instant::now();
        let round = futures_util::future::join_all(open.iter().map(|&s| posts(r, room, Some(s), REPLIES_SHOWN)));
        let read = tokio::time::timeout(THREADS_WAIT, round).await.unwrap_or_default();
        let replies: Vec<(i64, Vec<ChatMessage>)> =
            open.iter().copied().zip(read).filter_map(|(s, m)| Some((s, m.ok()?.messages))).collect();
        if !open.is_empty() {
            tracing::info!(
                "call talker read_thread: {} of {} thread(s) opened in {} ms",
                replies.len(),
                open.len(),
                t0.elapsed().as_millis()
            );
        }
        let lines = list
            .iter()
            .map(|p| {
                let opened = replies.iter().find(|(s, _)| *s == p.seq).map(|(_, r)| r);
                let max = if opened.is_some() { OPENED_POST_MAX } else { READ_LINE_MAX };
                let mut l =
                    clip(&format!("- {} · {} (seq {}): {}", ago(now, p.at), who(p), p.seq, one_line(&p.text)), max);
                if let Some(t) = p.thread.as_ref().filter(|t| t.replies > 0) {
                    let _ = write!(l, " [{} in its thread]", t.replies);
                }
                for reply in opened.into_iter().flatten().filter(|p| shown(p)) {
                    let said = format!("  - reply {} · {}: {}", ago(now, reply.at), who(reply), one_line(&reply.text));
                    let _ = write!(l, "\n{}", clip(&said, REPLY_MAX));
                }
                l
            })
            .collect();
        room_fit(&m, what, lines, READ_MAX_TOKENS).0
    }

    /// A Doc by its id, or by its title among the call's Docs: its board's,
    /// or a staff room's zone's (#2237). Its project is the one given, else
    /// the one it was found in, else the call's (its board's, or its
    /// room's), else the character's.
    async fn doc(&self, r: &dyn Reads, doc: &str, project: Option<&str>) -> Result<DocView, String> {
        let id = match doc.strip_prefix("pdc_") {
            // #2147: `pdc_` alone, the schema's prefix with no id after it.
            Some(hex) if hex.is_empty() || !hex.chars().all(|c| c.is_ascii_alphanumeric()) => {
                return Err(format!("{doc} is no Doc's id: give its id (pdc_ and 32 hex digits) or its title"));
            }
            Some(_) => Some(doc),
            None => None,
        };
        let (id, project) = match (id, project) {
            (Some(id), Some(p)) => (id.to_owned(), p.to_owned()),
            (Some(id), None) => {
                let call = self.call_docs(r).await?;
                match call.docs.iter().find(|d| d.id == id) {
                    Some(d) => (d.id.clone(), d.project.clone()),
                    None => (id.to_owned(), call.project.unwrap_or_else(|| self.ask.project.clone())),
                }
            }
            (None, _) => {
                let call = self.call_docs(r).await?;
                let d = titled(&call.docs, doc).ok_or_else(|| format!("no Doc called {doc} {}", call.place))?;
                (d.id.clone(), d.project.clone())
            }
        };
        self.in_zone(r, &project, &format!("project {project}")).await?;
        get(r, &agent_project_doc(&project, &id)).await
    }

    /// The call's project and its Docs, read at each Doc read, so one
    /// linked or written during the call is found: its board's (#2147), or
    /// in a staff room, which has no board, the zone's projects' (#2237).
    async fn call_docs(&self, r: &dyn Reads) -> Result<CallDocs, String> {
        const BOARD: &str = "on this call's board";
        let room = &self.ask.room;
        let (board, project) = if room.starts_with("brd_") {
            (Some(room.clone()), None)
        } else {
            let m: AgentMessages = get(r, &format!("{}?limit=1", agent_messages(room))).await?;
            if m.room.staff && m.room.target.is_none() {
                return self.zone_docs(r, &m.room).await;
            }
            let board = m.room.target.filter(|t| t.starts_with("brd_"));
            (board, m.room.project.filter(|p| p != PERSONAL_HOME))
        };
        let Some(board) = board else { return Ok(CallDocs { project, docs: vec![], place: BOARD }) };
        let b: BoardView = get(r, &agent_board(&board)).await?;
        // Only a board of the room's own project (#2063): its Docs are its
        // project's, and a title is never looked for anywhere else.
        if project.as_ref().is_some_and(|p| *p != b.board.project) {
            return Ok(CallDocs { project, docs: vec![], place: BOARD });
        }
        let docs = board_docs(&b)
            .into_iter()
            .map(|(t, id)| CallDoc { title: t.to_owned(), id: id.to_owned(), project: b.board.project.clone() })
            .collect();
        Ok(CallDocs { project: Some(b.board.project), docs, place: BOARD })
    }

    /// A staff room's Docs (#2237): those of the zone's projects, as its
    /// pack reads them, the room's own project's first. The room is in the
    /// zone as [`room_in_zone`] says (a personal home, its owner's alone),
    /// or none is read.
    async fn zone_docs(&self, r: &dyn Reads, room: &AgentRoom) -> Result<CallDocs, String> {
        let zone = self.zone(r).await?;
        if !room_in_zone(room, &self.ask.zone, &zone, &self.ask.owner) {
            return Err(format!("room {} isn't in this character's zone", room.id));
        }
        let own = room.project.clone().filter(|p| zone.contains(p)).unwrap_or_else(|| self.ask.project.clone());
        let mut order: Vec<&String> = zone.iter().filter(|p| **p == own).collect();
        order.extend(zone.iter().filter(|p| **p != own));
        let lists = futures_util::future::join_all(order.iter().map(|p| async move {
            let path = agent_project_docs(p);
            get::<DocList>(r, &path).await
        }))
        .await;
        // A project whose Docs can't be read is left out; the rest are kept.
        // None read is said, never taken for no Doc of that title (#2484:
        // control had no such list, and every title was "no Doc called").
        if let Some(Err(why)) = lists.first().filter(|_| lists.iter().all(Result::is_err)) {
            return Err(format!("this character's zone's Docs couldn't be listed: {why}"));
        }
        let docs = order
            .iter()
            .zip(lists)
            .filter_map(|(p, l)| l.ok().map(|l| (p, l)))
            .flat_map(|(p, l)| {
                l.docs.into_iter().map(move |d| CallDoc { title: d.title, id: d.id, project: (*p).clone() })
            })
            .collect();
        Ok(CallDocs { project: Some(own), docs, place: "in this character's zone" })
    }
}

/// The call's project, its Docs, and where they were looked for.
struct CallDocs {
    project: Option<String>,
    docs: Vec<CallDoc>,
    place: &'static str,
}

/// One of the call's Docs: its title, id and project.
struct CallDoc {
    title: String,
    id: String,
    project: String,
}

/// The Doc of `docs` that `want` names (#2484): its title, whatever its
/// case, spacing or punctuation; else a title holding it; else a paraphrase,
/// the title sharing the most of its words, at least half of them. A tie
/// goes to the first, as `docs` are ordered.
fn titled<'a>(docs: &'a [CallDoc], want: &str) -> Option<&'a CallDoc> {
    // Its words, lower case, joined by one space: "Stand-up · Sat" is "stand up sat".
    let key = |s: &str| {
        let s = s.to_lowercase();
        s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
    };
    let want_key = key(want);
    if want_key.is_empty() {
        return None;
    }
    let keys: Vec<String> = docs.iter().map(|d| key(&d.title)).collect();
    let at = keys.iter().position(|k| *k == want_key);
    let at = at.or_else(|| keys.iter().position(|k| k.contains(&want_key)));
    if let Some(at) = at {
        return docs.get(at);
    }
    let want = terms(Some(&want_key));
    let mut best: Option<(usize, &CallDoc)> = None;
    for (d, k) in docs.iter().zip(&keys) {
        let title = terms(Some(k));
        let hits = want.iter().filter(|w| title.contains(w)).count();
        if hits > 0 && hits * 2 >= want.len() && best.is_none_or(|(b, _)| hits > b) {
            best = Some((hits, d));
        }
    }
    best.map(|(_, d)| d)
}

/// The read names, for a refusal.
fn names() -> String {
    TOOLS.iter().map(|t| t.name).collect::<Vec<_>>().join(", ")
}

/// Whether `s` looks like a room's id (`dm_…`, `iss_…`, `brd_…`): a
/// prefix, `_`, then letters and digits; never words.
fn is_id(s: &str) -> bool {
    s.split_once('_').is_some_and(|(kind, rest)| {
        !kind.is_empty()
            && kind.bytes().all(|b| b.is_ascii_lowercase())
            && !rest.is_empty()
            && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    })
}

/// A forge item, and a PR's checks, as the talker reads them.
fn forge_item(i: &ForgeItem, checks: Option<&ForgeChecks>) -> String {
    let what = if i.kind == "pr" { "PR" } else { "Issue" };
    let at = match (&i.repo, &i.identifier) {
        (_, Some(ident)) => ident.clone(),
        (Some(repo), None) => format!("{repo}#{}", i.number),
        (None, None) => format!("#{}", i.number),
    };
    let state = i.state_name.clone().unwrap_or_else(|| {
        let mut s = i.state.clone();
        if i.draft {
            s += ", draft";
        }
        if i.queued {
            s += ", in the merge queue";
        }
        s
    });
    let mut head = format!("## {what} {at}: {} ({state})", one_line(&i.title));
    if let Some(a) = &i.author {
        head += &format!("\nBy {a}");
    }
    if !i.labels.is_empty() {
        head += &format!("\nLabels: {}", i.labels.join(", "));
    }
    if let Some(q) = &i.left_queue {
        head += &format!("\nLeft the merge queue: {}", q.words());
    }
    let Some(c) = checks else { return format!("{head}\n") };
    let failed: Vec<&str> = c
        .checks
        .iter()
        .filter(|k| matches!(k.conclusion.as_deref(), Some("failure" | "timed_out" | "cancelled")))
        .map(|k| k.name.as_str())
        .collect();
    let running = c.checks.iter().filter(|k| k.status != "completed").count();
    let passed =
        c.checks.iter().filter(|k| matches!(k.conclusion.as_deref(), Some("success" | "neutral" | "skipped"))).count();
    let mut line = format!("Checks: {passed} passed, {} failed, {running} running", failed.len());
    if !failed.is_empty() {
        line += &format!(" (failed: {})", failed.join(", "));
    }
    fit(&head, vec![clip(&line, LINE_MAX)], READ_MAX_TOKENS, Keep::First).0
}

/// The most of a passage of a Doc, in [`tokens`]: a few paragraphs, so a
/// read of a big Doc can give several that match (#2154).
const PASSAGE_MAX_TOKENS: u32 = 160;

/// The most a big Doc's outline takes of a read, in [`tokens`].
const OUTLINE_MAX_TOKENS: u32 = 220;

/// A Doc as markdown, without a session's `Place` sections (#2154): whole
/// when it fits [`DOC_WHOLE_MAX_TOKENS`] (#2237); else, in
/// [`READ_MAX_TOKENS`], its outline and the passages that best match
/// `question`, in the Doc's order; when nothing matches, its outline and its
/// opening, never the outline alone: the talker makes one read a turn, so
/// it can't read a section next (#2237), and what's asked of a stand-up is
/// mostly near its top. `section` (an id or a heading) reads that section
/// alone, the same way, from its start when nothing matches.
fn doc_text(d: &DocView, question: Option<&str>, section: Option<&str>) -> Result<(String, Shape), String> {
    let title = one_line(&d.doc.title);
    let sections: Vec<&Section> = d.sections.iter().filter(|s| !is_place(&s.heading)).collect();
    let Some(want) = section else {
        let whole = whole(&title, &sections);
        if tokens(&whole) <= DOC_WHOLE_MAX_TOKENS {
            return Ok((whole, Shape::Whole));
        }
        let head = format!("## Doc: {title}\n{}", outline(&sections, OUTLINE_MAX_TOKENS));
        let more = "Only part of it: read a section by its id for the rest.";
        let text = passages(&head, &sections, question, more, false).unwrap_or_else(|| {
            let more =
                "Nothing in it matched the question: this is its opening. Read a section by its id for the rest.";
            passages(&head, &sections, None, more, true).unwrap_or(head)
        });
        return Ok((text, Shape::Outline));
    };
    let want = want.to_lowercase();
    let found = sections.iter().find(|s| s.id.to_lowercase() == want || one_line(&s.heading).to_lowercase() == want);
    let found = found.or_else(|| sections.iter().find(|s| s.heading.to_lowercase().contains(&want)));
    let Some(s) = found else {
        let ids: Vec<String> = sections.iter().map(|s| format!("{} {}", s.id, one_line(&s.heading))).collect();
        return Err(clip(&format!("no section {want} in {title}: its sections are {}", ids.join(", ")), LINE_MAX));
    };
    let head = format!("## Doc: {title}");
    let whole = whole_section(&head, s);
    if tokens(&whole) <= READ_MAX_TOKENS {
        return Ok((whole, Shape::Section));
    }
    let more = "Only part of this section: ask with a question for another part.";
    Ok((passages(&head, &[s], question, more, true).unwrap_or_default(), Shape::Section))
}

/// `sections` whole, as the talker reads a small Doc.
fn whole(title: &str, sections: &[&Section]) -> String {
    let mut out = format!("## Doc: {title}\n");
    for s in sections {
        let _ = writeln!(out, "### {}", one_line(&s.heading));
        for l in body_lines(s) {
            out.push_str(&l);
            out.push('\n');
        }
    }
    out
}

fn whole_section(head: &str, s: &Section) -> String {
    let mut out = format!("{head}\n### {} ({})\n", one_line(&s.heading), s.id);
    for l in body_lines(s) {
        out.push_str(&l);
        out.push('\n');
    }
    out
}

/// A section's body's lines, each clipped, without blank ones.
fn body_lines(s: &Section) -> Vec<String> {
    match s.body.as_deref() {
        Some(b) => b.lines().map(str::trim_end).filter(|l| !l.trim().is_empty()).map(|l| clip(l, LINE_MAX)).collect(),
        None => vec!["(not written yet)".into()],
    }
}

/// The sections' ids and headings on one line, cut to `budget` [`tokens`].
fn outline(sections: &[&Section], budget: u32) -> String {
    let all: Vec<String> = sections.iter().map(|s| format!("{} {}", s.id, one_line(&s.heading))).collect();
    let mut line = String::from("Sections:");
    for (i, s) in all.iter().enumerate() {
        let more = format!(" … {} more", all.len() - i);
        if tokens(&line) + tokens(s) + tokens(&more) + 1 > budget {
            line += &more;
            break;
        }
        line += if i == 0 { " " } else { "; " };
        line += s;
    }
    line
}

/// One passage of a Doc: a few paragraphs of one section, under one of its
/// own headings at most.
struct Passage<'a> {
    /// Its section's place in the read.
    section: usize,
    /// The section's own heading (`#` …) it's under, if any.
    sub: Option<&'a str>,
    lines: Vec<String>,
}

/// A section's body as [`Passage`]s of at most [`PASSAGE_MAX_TOKENS`]: a new
/// one at each heading, and at a paragraph once it's full.
fn split<'a>(n: usize, s: &'a Section) -> Vec<Passage<'a>> {
    let Some(body) = s.body.as_deref() else {
        return vec![Passage { section: n, sub: None, lines: vec!["(not written yet)".into()] }];
    };
    let mut out: Vec<Passage<'a>> = vec![];
    let mut cur = Passage { section: n, sub: None, lines: vec![] };
    let mut size = 0;
    let mut gap = false;
    for l in body.lines().map(str::trim_end) {
        if l.trim().is_empty() {
            gap = true;
            continue;
        }
        let line = clip(l, LINE_MAX);
        let t = tokens(&line) + 1;
        let heading = l.trim_start().starts_with('#');
        if !cur.lines.is_empty() && (heading || size + t > PASSAGE_MAX_TOKENS || (gap && size * 2 > PASSAGE_MAX_TOKENS))
        {
            let sub = cur.sub;
            out.push(std::mem::replace(&mut cur, Passage { section: n, sub, lines: vec![] }));
            size = 0;
        }
        gap = false;
        if heading {
            cur.sub = Some(l.trim());
        }
        size += t;
        cur.lines.push(line);
    }
    if !cur.lines.is_empty() {
        out.push(cur);
    }
    out
}

/// Words too common to tell one passage from another.
const STOP: &[&str] = &[
    "the", "and", "for", "are", "but", "not", "you", "your", "all", "any", "can", "had", "her", "was", "one", "our",
    "out", "has", "him", "his", "how", "its", "may", "new", "now", "who", "did", "get", "let", "say", "she", "too",
    "use", "what", "when", "where", "which", "why", "with", "this", "that", "they", "them", "then", "there", "these",
    "those", "from", "have", "does", "doc", "into", "about", "would", "could", "should", "will", "just", "tell",
    "it's", "what's", "we're", "i'm", "there's", "read", "said", "know",
];

/// `s`'s words, lower case, without an `s` plural's.
fn words(s: &str) -> Vec<String> {
    s.split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '_' || c == '-'))
        .map(|w| w.trim_matches(|c: char| c == '\'' || c == '-').to_lowercase())
        .filter(|w| w.chars().count() >= 3 || (!w.is_empty() && w.chars().all(|c| c.is_ascii_digit())))
        .map(|w| if w.len() > 3 && w.ends_with('s') && !w.ends_with("ss") { w[..w.len() - 1].to_owned() } else { w })
        .collect()
}

/// `question`'s words that tell passages apart: without [`STOP`]'s, which
/// are looked for as [`words`] makes them (`what's` is `what'`).
fn terms(question: Option<&str>) -> Vec<String> {
    let stop: Vec<String> = STOP.iter().flat_map(|w| words(w)).collect();
    let mut t: Vec<String> = words(question.unwrap_or("")).into_iter().filter(|w| !stop.contains(w)).collect();
    t.sort();
    t.dedup();
    t
}

/// `head`, then the passages of `sections` that best match `question`, in
/// [`READ_MAX_TOKENS`], in the Doc's order; and `more` when any is left out.
/// When none matches: the opening ones if `opening`, else None. Scored
/// here by the words they share, never by a model: a read must be quick.
fn passages(head: &str, sections: &[&Section], question: Option<&str>, more: &str, opening: bool) -> Option<String> {
    let all: Vec<Passage> = sections.iter().enumerate().flat_map(|(n, s)| split(n, s)).collect();
    let terms = terms(question);
    // Each term counts for how rare it is in the Doc, twice in a heading.
    let texts: Vec<(Vec<String>, Vec<String>)> = all
        .iter()
        .map(|p| {
            let heading = format!("{} {}", sections[p.section].heading, p.sub.unwrap_or(""));
            (words(&p.lines.join(" ")), words(&heading))
        })
        .collect();
    let weight = |t: &str| {
        let n = texts.iter().filter(|(b, h)| b.iter().chain(h).any(|w| w == t)).count();
        ((all.len() as f64 + 1.0) / (n as f64 + 1.0)).ln()
    };
    let weights: Vec<f64> = terms.iter().map(|t| weight(t)).collect();
    let score = |i: usize| -> f64 {
        let (body, heading) = &texts[i];
        terms
            .iter()
            .zip(&weights)
            .map(|(t, w)| {
                let mut s = 0.0;
                if body.iter().any(|b| b == t) {
                    s += w;
                }
                if heading.iter().any(|h| h == t) {
                    s += 2.0 * w;
                }
                s
            })
            .sum()
    };
    let mut order: Vec<(usize, f64)> = (0..all.len()).map(|i| (i, score(i))).filter(|(_, s)| *s > 0.0).collect();
    order.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let matched = !order.is_empty();
    if !matched {
        // Nothing matches, or nothing was asked: its opening, if wanted.
        if !opening {
            return None;
        }
        order = (0..all.len()).map(|i| (i, 0.0)).collect();
    }
    // Room for the head, the line saying there's more, and a heading per
    // passage.
    let mut used = tokens(head) + tokens(more) + 2;
    let mut kept: Vec<usize> = vec![];
    let mut keep = |i: usize, kept: &mut Vec<usize>| {
        let p = &all[i];
        let s = sections[p.section];
        let t: u32 = p.lines.iter().map(|l| tokens(l) + 1).sum::<u32>()
            + tokens(&format!("### {} ({}) …", one_line(&s.heading), s.id))
            + p.sub.map_or(0, |h| tokens(h) + 1)
            + 2;
        if !kept.contains(&i) && used + t <= READ_MAX_TOKENS {
            used += t;
            kept.push(i);
        }
    };
    for &(i, _) in &order {
        keep(i, &mut kept);
        // An opening runs on from the start, with no gap.
        if !matched && !kept.contains(&i) {
            break;
        }
    }
    // Then what follows each, best first, as an answer may run on.
    for (i, _) in order {
        if kept.contains(&i) && all.get(i + 1).is_some_and(|n| n.section == all[i].section) {
            keep(i + 1, &mut kept);
        }
    }
    kept.sort_unstable();
    let mut out = format!("{head}\n");
    let mut last: Option<usize> = None;
    for &i in &kept {
        let p = &all[i];
        let s = sections[p.section];
        let same = last.is_some_and(|l| all[l].section == p.section);
        if !same {
            let _ = writeln!(out, "### {} ({})", one_line(&s.heading), s.id);
        } else if last != Some(i - 1) {
            out.push_str("…\n");
        }
        // A passage that doesn't start at its own heading says which it's under.
        if let Some(sub) = p.sub
            && p.lines.first().map(String::as_str) != Some(sub)
            && !(same && last == Some(i - 1))
        {
            out.push_str(&clip(sub, LINE_MAX));
            out.push('\n');
        }
        for l in &p.lines {
            out.push_str(l);
            out.push('\n');
        }
        last = Some(i);
    }
    if kept.len() < all.len() {
        out.push_str(more);
        out.push('\n');
    }
    Some(out)
}

/// A session's own section of a notes Doc: `Place`, or `Place · <session>`.
fn is_place(heading: &str) -> bool {
    let h = heading.trim();
    h.eq_ignore_ascii_case("place") || h.to_lowercase().starts_with("place ·")
}

/// `text`, at most `max` [`tokens`] ([`READ_MAX_TOKENS`], or a whole Doc's
/// [`DOC_WHOLE_MAX_TOKENS`]): each part keeps to it, and this keeps the
/// promise if one doesn't.
fn cut(text: String, max: u32) -> String {
    if tokens(&text) <= max {
        return text;
    }
    let keep = usize::try_from(max * 7 / 2).unwrap_or(usize::MAX);
    let mut t: String = text.chars().take(keep.saturating_sub(1)).collect();
    t.push('…');
    t
}

#[cfg(test)]
#[path = "call_reads_tests.rs"]
mod tests;
