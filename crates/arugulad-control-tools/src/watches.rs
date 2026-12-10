//! `watch` (Arugula #631): wake this session when something happens, after
//! its turn has ended. An agent makes a watch, ends its turn, and is woken by
//! a follow-up when it fires. Control evaluates it (`/api/daemon/watches`),
//! and the message comes back as an `agents.mention` for this Claude Code
//! session alone (`agent_mentions::watched`).
//!
//! - **Its session.** A watch is keyed to the calling pane's Claude Code
//!   session: a terminal's from its hooks, or an agent block's. A pane that
//!   can't take follow-ups (no hooks heard, or no agent) is refused, since
//!   nothing could ever wake it. A Cloud workspace's box is one more
//!   machine (Arugula #1448): an agent block there, a chief of staff say,
//!   is woken as on any other. A hosted session's agent never reaches this
//!   tool (`arugulad_mcp::session` has its own `watch`, as its asker).
//! - **Its targets.** A pull request on github.com in a repo linked through
//!   Arugula's GitHub App, until it merges or closes. Control refuses a repo
//!   without the App, and a PR the owner can't see answers as one that
//!   doesn't exist.
//! - **Events.** A type in the event bus's catalog (`events::CATALOG`),
//!   matched on its fields, with the agent's note handed back when it
//!   fires. `types` lists the catalog. A type that matches on project,
//!   given none, gets the current project (`Call::current_project`, as
//!   `issue_write`'s) when it names an issue by `#N` or no subject at all; a
//!   subject named by its id is left anywhere.
//! - **Local watches.** The daemon's own types (a pane's, an agent's:
//!   `agent.idle`, `pane.exited`, `pane.output.matched`) are held by this daemon
//!   (`arugulad_base::local_watches`), with no account, under the same
//!   rules. `list` shows them with the cloud's, and `cancel` takes either.
//! - **Once.** It fires once, or expires (24 hours unless told, at most 7
//!   days) with one last message saying it ended without firing.
//! - **Standing** (Arugula #1280): an event watch with `standing` stays live
//!   after it fires, until it expires or is cancelled, and fires at most
//!   once per `every` (5m unless told), with every event that matched since
//!   its last fire. `exclude_self` skips what this session caused itself:
//!   its own block (this pane) asking or going idle. The cloud keeps both;
//!   the daemon's own types fire once.
//! - **Schedules** (Arugula #1768): `schedule` wakes this session on a
//!   clock with a prompt it stores, a cron in a time zone or one time, held
//!   by the daemon (`arugulad_base::schedules`) and kept to the session's
//!   name, so a new conversation of that name gets them. `list` shows them
//!   with their next fire; `cancel` takes one by id (`sch_…`), never with
//!   `all`. One made with `board` is that board's: the board's next lead
//!   takes it over, and a session's others stay its own (Arugula #2073).
//! - **A zone** (Arugula #1912, aru-145): `scope` `zone` on `create`,
//!   `events` and `digest` reads or watches every project of the zone the
//!   project is in (its team's, or its owner's own) that the calling
//!   session's character is a member of: a chief of staff's 6 standing
//!   watches cover them all, not 6 per project. Control finds the
//!   character by the session's name and refuses a session that isn't one
//!   in that zone, so a call covers its own zone only. Lines say their
//!   project when there's more than one; with one, they read as a
//!   project's do.
//! - **Claims** (Arugula #1914, aru-145): `claim` lets a character that
//!   runs as several sessions in one zone, sharing its notes, take a
//!   piece of work before acting on it (`CHARACTER_CLAIMS`), so two of
//!   them never act on the same thing. Control knows whose claim it is
//!   by the session's character credential, so only a character's session
//!   claims. A claim lapses (an hour unless told, at most a day) or is let
//!   go.
//! - **Waits.** `wait` with an event is a short-lived watch, made and
//!   checked as `create`'s ([`wait_event`],
//!   https://app.arugula.io/issues/iss_1545620a176cab44b21084c27493241e):
//!   the call blocks until it fires, and its message is the answer.

use arugula_control_wire::events::{
    self, AGENT_DIGEST, AGENT_EVENTS, DIGEST_LIMIT_MAX, Digest, DigestCursor, DigestEvent, DigestTold, EventsPage,
    ZoneProject, scope_parse,
};
use arugula_control_wire::sessions::{CHARACTER_CLAIMS, CharacterClaim, CharacterClaimAsk, claim_for_word, claim_key};
use arugula_control_wire::watch::{
    AGENT_WATCHES, AGENT_WATCHES_CANCEL, EVERY_DEFAULT_MS, EventTarget, HEAD_MIN, TARGET_TYPES, TARGETS_MAX,
    WatchCancel, WatchCancelled, WatchCreate, WatchList, WatchMade, WatchPeak, WatchState, WatchTarget, Watcher,
    event_target, event_types as types, every_ms, every_word, expires_ms as expires, until_word_parse as until,
};
use std::time::Duration;

use arugula_proto::PaneId;
use arugulad_base::forge_wait::PrRef;
use arugulad_base::local_watches::{self, On};
use arugulad_base::schedules;
use reqwest::Method;
use rmcp::handler::server::common::schema_for_type;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::control::CloudRefused;
use crate::mcp::tools::{Call, Kind, Out, done, parse};

pub(crate) const TOOL: &str = "watch";

pub(crate) const DESCRIPTION: &str = "Wake this session when something happens: create a watch, then end your turn (wait blocks instead). It fires once, as a follow-up, unless standing: an event watch that stays live, firing at most every 5m (every) with what matched since; exclude_self skips your own block's. It expires after 24h (expires, at most 7d). Targets (any fires it): pr (OWNER/REPO#N or its link, or several) until merged, closed, checks_done, checks_failed, dequeued or ready (green, mergeable), in a repo with Arugula's GitHub App, else wait with pr; session (ses_) until it settles; run (run_ or dep_) until it ends; room (a room's, board's or issue's id; parent: one thread; from: one person) until a reply you didn't write; event (a type from kind types) with match (its match fields, like {\"issue\": \"#12\"}). note (why) comes back with it. This machine's own (agent.idle, pane.exited, pane.output.matched; match {\"pane\": \"4\"}) need no account. It's this Claude Code session's, not its pane's: needs Arugula's hooks, or an agent block.";

/// `watch`'s kinds.
pub(crate) const KINDS: &[Kind] = &[
    Kind {
        name: "create",
        description: "Make a watch on the targets above.",
        schema: schema_for_type::<CreateArgs>,
        flag: None,
    },
    Kind {
        name: "schedule",
        description: "Wake this session on a clock with a stored prompt: cron (\"47 8 * * *\") or at (\"in 1h\") in tz, kept by name over restarts; check: a model-free command; wakes on a change.",
        schema: schema_for_type::<ScheduleArgs>,
        flag: None,
    },
    Kind {
        name: "list",
        description: "Live watches and schedules: this session's, or (all) this machine's.",
        schema: schema_for_type::<ListArgs>,
        flag: None,
    },
    Kind {
        name: "cancel",
        description: "Cancel a watch of this session's by id, or all.",
        schema: schema_for_type::<CancelArgs>,
        flag: None,
    },
    Kind {
        name: "types",
        description: "The event types create takes: meaning, match fields, and whether this machine can watch each.",
        schema: schema_for_type::<TypesArgs>,
        flag: None,
    },
    Kind {
        name: "events",
        description: "A project's event log after a number, cut at 24 KB.",
        schema: schema_for_type::<EventsArgs>,
        flag: None,
    },
    Kind {
        name: "digest",
        description: "What's new for you since after (a digest's next), in a few KB: what's told you, merges, deploys, issues, what's live.",
        schema: schema_for_type::<DigestArgs>,
        flag: None,
    },
    Kind {
        name: "claim",
        description: "Claim work before acting, so your character's other sessions don't.",
        schema: schema_for_type::<ClaimArgs>,
        flag: None,
    },
];

#[derive(Default, Deserialize, JsonSchema)]
pub struct CreateArgs {
    /// A pull request: OWNER/REPO#N, or its link on github.com, or several.
    #[serde(default)]
    pub pr: Option<PrList>,
    /// A hosted agent session (ses_…), or several: until it settles (done,
    /// waiting for input, failed or stopped).
    #[serde(default)]
    pub session: Option<PrList>,
    /// A run (run_…) or a deploy (dep_…), or several: until it ends.
    #[serde(default)]
    pub run: Option<PrList>,
    /// A chat room, as post_thread names it (its id, a board's or an
    /// issue's id, or staff): until a reply in it that this session didn't
    /// write.
    #[serde(default)]
    pub room: Option<String>,
    /// With room: only a reply under this thread (its root message's
    /// number).
    #[serde(default)]
    pub parent: Option<i64>,
    /// With room: only a reply by this person (login or name).
    #[serde(default)]
    pub from: Option<String>,
    /// With pr: only this commit's checks count (a sha, or its first 7 or
    /// more hex digits). Without it, a PR whose head just moved waits for
    /// the new head.
    #[serde(default)]
    pub head: Option<String>,
    /// merged (the default), closed (merged or not), checks_done (none
    /// queued or running), checks_failed (a merge-group run's failure counts
    /// for a queued PR), dequeued (left the merge queue without merging), or
    /// ready (checks green and it can merge cleanly).
    #[serde(default)]
    pub until: Option<String>,
    /// An event type (types lists them): fires when an event of it happens
    /// that has every match field given.
    #[serde(default)]
    pub event: Option<String>,
    /// With event: field and value pairs the event must have, from the
    /// type's match fields ({"issue": "#12"}). Without project, a type that
    /// matches on it gets the current project's, so #N is its issue.
    #[serde(default, rename = "match")]
    pub matches: Option<serde_json::Map<String, Value>>,
    /// Why you watch, at most 200 characters: it comes back when the watch
    /// fires or expires.
    #[serde(default)]
    pub note: Option<String>,
    /// How long to wait before it ends without firing: 30m, 6h, 3d. Default
    /// 24h, at most 7d.
    #[serde(default)]
    pub expires: Option<String>,
    /// With event alone: stay live after it fires, until it expires or is
    /// cancelled, firing at most once per every with every event that
    /// matched since. Don't make it again after it fires.
    #[serde(default)]
    pub standing: bool,
    /// With standing: the least time between two fires: 1m to 24h, like
    /// 5m or 1h. Default 5m.
    #[serde(default)]
    pub every: Option<String>,
    /// Skip events this session caused itself: its own block asking for
    /// input or going idle.
    #[serde(default)]
    pub exclude_self: bool,
    /// With event: scope zone fires on it in each project of a character's
    /// zone (the projects your team, or you alone, own) that you're a member
    /// of, as a chief of staff is: one watch for them all. Default: project,
    /// this project's (or match's) alone.
    #[serde(default)]
    pub scope: Option<String>,
}

#[derive(Default, Deserialize, JsonSchema)]
pub struct ScheduleArgs {
    /// When it fires, five fields as cron reads them: minute hour
    /// day-of-month month day-of-week, in tz. "47 8 * * *" daily at 8:47,
    /// "23 7 * * mon" Mondays at 7:23, "0 10-22/3 * * *" every 3 hours from
    /// 10 AM to 10 PM. Or at.
    #[serde(default)]
    pub cron: Option<String>,
    /// Once instead: "in 45m", "in 2h", "in 1d", or a time in tz like
    /// "2026-12-03 14:00".
    #[serde(default)]
    pub at: Option<String>,
    /// The time zone, an IANA name like America/New_York (its daylight
    /// saving time too). Default: this machine's.
    #[serde(default)]
    pub tz: Option<String>,
    /// What this session is told each time it fires: its instructions, up
    /// to 8000 characters.
    #[serde(default)]
    pub prompt: String,
    /// With cron: a shell command this machine runs at each slot instead,
    /// with no model (your login shell, in your home, 60s at most), waking
    /// you only when its exit code or output differs from the last run.
    /// Put the threshold in it: df -g / | awk 'NR==2{print ($4<20)?"low":"ok"}'.
    #[serde(default)]
    pub check: Option<String>,
    /// The board it's for, when you make it as that board's lead (its brd_
    /// id or title): the board's next lead takes it over. Without it, it
    /// stays this session's when the board gets a new lead.
    #[serde(default)]
    pub board: Option<String>,
}

/// One id, or several. Whichever target happens first fires the watch.
#[derive(Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum PrList {
    One(String),
    Many(Vec<String>),
}

#[derive(Deserialize, JsonSchema)]
pub struct ListArgs {
    /// Every session's watches on this machine, not only this session's.
    #[serde(default)]
    pub all: bool,
}

#[derive(Deserialize, JsonSchema)]
pub struct TypesArgs {}

#[derive(Deserialize, JsonSchema)]
pub struct EventsArgs {
    /// The project (prj_… or its name). Default: the current project.
    #[serde(default)]
    pub project: Option<String>,
    /// Events numbered after this: 0 for the oldest kept, or the last
    /// read's next_after.
    #[serde(default, deserialize_with = "number_or_text")]
    pub after: u64,
    /// Only these types (types lists them), or one.
    #[serde(default)]
    pub types: Option<PrList>,
    /// At most this many (default 50, at most 200).
    #[serde(default)]
    pub limit: Option<u32>,
    /// scope zone: each project of a character's zone (the projects your
    /// team, or you alone, own) that you're a member of, as a chief of staff
    /// is, each line saying its project. Default: project alone.
    #[serde(default)]
    pub scope: Option<String>,
}

/// `after` for events: a number, or a number written as text, since the
/// watch tool's one schema says either (it's digest's cursor too, #1985).
fn number_or_text<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
    match Value::deserialize(d)? {
        Value::Null => Ok(0),
        Value::Number(n) => {
            n.as_u64().ok_or_else(|| serde::de::Error::custom(format!("after {n}: a whole number, 0 or more")))
        }
        Value::String(s) if s.trim().is_empty() => Ok(0),
        Value::String(s) => s.trim().parse().map_err(|_| {
            serde::de::Error::custom(format!(
                "after {s}: a number, the last read's next_after (a digest's next is for kind digest)"
            ))
        }),
        v => Err(serde::de::Error::custom(format!("after {v}: a number, the last read's next_after"))),
    }
}

/// `after` for digest: its cursor, taking a number too so the answer says
/// what a cursor looks like rather than that it's the wrong type.
fn text_or_number<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    match Value::deserialize(d)? {
        Value::Null => Ok(None),
        Value::String(s) => Ok(Some(s)),
        Value::Number(n) => Ok(Some(n.to_string())),
        v => Err(serde::de::Error::custom(format!("after {v}: a digest's next, like d1.1200.1796178186767"))),
    }
}

#[derive(Deserialize, JsonSchema)]
pub struct DigestArgs {
    /// The project (prj_… or its name). Default: the current project.
    #[serde(default)]
    pub project: Option<String>,
    /// The last digest's next. Without it: the last hour.
    #[serde(default, deserialize_with = "text_or_number")]
    pub after: Option<String>,
    /// The most the answer's lines may be, in bytes (default 6000, at most
    /// 24000): cut short, its next reads on from the cut.
    #[serde(default)]
    pub max_bytes: Option<usize>,
    /// scope zone: across each project of a character's zone (the projects
    /// your team, or you alone, own) that you're a member of, as a chief of
    /// staff is, each line saying its project. Default: project alone.
    #[serde(default)]
    pub scope: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct ClaimArgs {
    /// What you claim, the thing itself: #12, owner/repo#34, brd_…, or a
    /// post's room and seq.
    pub key: String,
    /// How long it holds: a number and m or h (default 1h, at most 24h).
    /// Claim again to renew it.
    #[serde(default, rename = "for")]
    pub for_: Option<String>,
    /// Let go of your claim instead, once the work is done.
    #[serde(default)]
    pub release: bool,
}

#[derive(Deserialize, JsonSchema)]
pub struct CancelArgs {
    /// The watch's id (wch_…), or a schedule's (sch_…).
    #[serde(default)]
    pub id: Option<String>,
    /// All of this session's watches; not its schedules, which go by id.
    #[serde(default)]
    pub all: bool,
}

/// Whether the caller's watch is the daemon's to hold: an event of its
/// own types.
fn local(a: &CreateArgs) -> Option<On> {
    a.event.as_deref().map(str::trim).and_then(On::of)
}

/// What a local watch asks for, checked here, before the session is known:
/// its type, a pane, and maybe an exit code or a pattern, alone.
fn local_ask(a: CreateArgs, on: On) -> Result<local_watches::Ask, String> {
    let name = on.name();
    if a.pr.is_some() || a.session.is_some() || a.run.is_some() || a.room.is_some() || a.until.is_some() {
        return Err(format!(
            "event {name} is watched by this machine, on its own: make another watch for pr, session, run or room"
        ));
    }
    if a.standing || a.every.is_some() || a.exclude_self {
        return Err(format!("event {name} is this machine's own, and fires once: standing is for the cloud's events"));
    }
    if scope_parse(a.scope.as_deref())?.is_some() {
        return Err(format!(
            "event {name} is this machine's own, about one pane: scope zone is for the cloud's events"
        ));
    }
    let EventTarget { matches, note, .. } = event_target(Watcher::Machine, Some(name.into()), a.matches, a.note)?;
    let mut matches = matches.unwrap_or_default();
    let pane = match matches.remove("pane") {
        Some(v) => pane_of(&v).ok_or_else(|| format!("match pane: a pane's or block's id, like 4 or %4, not {v}"))?,
        None => {
            return Err(format!("event {name} needs match pane: the pane's or block's id, like {{\"pane\": \"4\"}}"));
        }
    };
    let exit = match matches.remove("exit") {
        Some(v) => Some(code_of(&v).ok_or_else(|| format!("match exit: an exit code, like 0, not {v}"))?),
        None => None,
    };
    let pattern = match matches.remove("pattern") {
        Some(Value::String(p)) if !p.is_empty() => Some(p),
        Some(v) => return Err(format!("match pattern: a regex, like \"ERROR|panic\", not {v}")),
        None => None,
    };
    if on == On::Output && pattern.is_none() {
        return Err(format!(
            "event {name} needs match pattern: a regex, like {{\"pane\": \"4\", \"pattern\": \"ERROR\"}}"
        ));
    }
    Ok(local_watches::Ask {
        session: String::new(),
        session_name: None,
        on,
        pane,
        exit,
        pattern,
        note,
        expires_in_ms: a.expires.as_deref().map(expires).transpose()?,
        wait: false,
    })
}

/// A pane's id as a match gives it: 4, "4" or "%4".
fn pane_of(v: &Value) -> Option<PaneId> {
    match v {
        Value::Number(n) => n.as_u64().and_then(|n| PaneId::try_from(n).ok()),
        Value::String(s) => s.trim().trim_start_matches('%').parse().ok(),
        _ => None,
    }
}

/// An exit code as a match gives it: 1 or "1".
fn code_of(v: &Value) -> Option<i32> {
    match v {
        Value::Number(n) => n.as_i64().and_then(|n| i32::try_from(n).ok()),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

const NO_WATCHES: &str = "Arugula cloud doesn't keep watches yet: use wait with pr to block until it happens";

/// What control's answer says when it fails.
fn said(e: CloudRefused) -> String {
    match e {
        CloudRefused::NotJoined => "this machine hasn't joined Arugula cloud, where watches are kept: ask your person to join it (Getting started on the web page, or `arugulad join`)".into(),
        // A route control doesn't have answers with no reason of its own: a
        // 404 that says why (no such board) is a refusal, said as it is.
        CloudRefused::OldControl => NO_WATCHES.into(),
        CloudRefused::Said { status: status @ (404 | 405), said, .. } if said == format!("control answered {status}") => {
            NO_WATCHES.into()
        }
        e => e.to_string(),
    }
}

/// [`said`], but a control from before standing watches (Arugula #1280),
/// which refuses a field it doesn't know, says so plainly.
fn new_fields(e: CloudRefused) -> String {
    match e {
        CloudRefused::Said { status: 400 | 422, said, .. } if said.contains("unknown field `scope`") => {
            "Arugula cloud doesn't watch a zone yet: make the watch without scope, for one project".into()
        }
        CloudRefused::Said { status: 400 | 422, said, .. }
            if ["standing", "every_ms", "exclude_self", "pane"]
                .iter()
                .any(|f| said.contains(&format!("unknown field `{f}`"))) =>
        {
            "Arugula cloud doesn't keep standing watches or exclude_self yet: make a watch without them".into()
        }
        e => said(e),
    }
}

/// `watch`.
/// `types`' answer: the bus events, then the targets that aren't events.
fn types_text(joined: bool) -> String {
    format!("{}\n{TARGET_TYPES}", types(Watcher::Machine, joined))
}

pub(crate) async fn watch(c: &Call<'_>, kind: &str, args: Value) -> Out {
    c.owners_own(TOOL).await?;
    match kind {
        "create" => create(c, parse(args)?).await,
        "schedule" => schedule(c, parse(args)?).await,
        "list" => list(c, parse(args)?).await,
        "cancel" => cancel(c, parse(args)?).await,
        "types" => {
            let _: TypesArgs = parse(args)?;
            let text = types_text(c.app().control.enrolled().is_some());
            done(text.clone(), serde_json::json!({ "types": text }))
        }
        "events" => read_events(c, parse(args)?).await,
        "digest" => digest(c, parse(args)?).await,
        "claim" => claim(c, parse(args)?).await,
        k => Err(format!("{TOOL} kind {k} isn't wired up")),
    }
}

/// The caller's Claude Code session and its name, or why it has none a
/// watch could wake.
async fn session(c: &Call<'_>) -> Result<(String, Option<String>), String> {
    let pane = c.own_pane().ok_or("watch wakes the session it's called from: call it from a pane in Arugula")?;
    let Some(id) = arugulad_base::agent_mentions::conversation(c.app(), pane).await else {
        return Err(format!(
            "%{pane} can't be woken: a watch wakes a Claude Code session through Arugula's hooks (`arugula hooks install`), or an agent block, and this pane has neither a hooked Claude Code session nor a block's"
        ));
    };
    let name = arugulad_base::agent_mentions::session_name(c.app(), pane).await;
    Ok((id, name))
}

/// When, as people read it: UTC to the minute, `2026-11-14T10:42Z`.
fn when(ms: i64) -> String {
    let t = arugula_e2e::deploy::chant::timestamp(u64::try_from(ms).unwrap_or(0));
    format!("{}Z", t.get(..16).unwrap_or(&t))
}

/// What `create` asks for: its targets, event and expiry, checked here,
/// before the session is known.
/// `head`'s words: a commit's sha or a prefix of it, lowercase, for one PR.
fn head_word(head: Option<&str>, prs: usize) -> Result<Option<String>, String> {
    let Some(h) = head.map(str::trim) else { return Ok(None) };
    if prs != 1 {
        return Err("head goes with one pr: a commit belongs to one PR".into());
    }
    if h.len() < HEAD_MIN || h.len() > 40 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("head {h}: a commit's sha, or its first {HEAD_MIN} or more hex digits"));
    }
    Ok(Some(h.to_ascii_lowercase()))
}

fn create_body(a: CreateArgs) -> Result<WatchCreate, String> {
    let until = until(a.until.as_deref())?;
    let list = |l: Option<PrList>| match l {
        None => vec![],
        Some(PrList::One(p)) => vec![p],
        Some(PrList::Many(ps)) => ps,
    };
    let prs = list(a.pr);
    let mut targets = vec![];
    for id in list(a.session) {
        let id = id.trim().to_owned();
        if !id.starts_with("ses_") {
            return Err(format!("session {id}: a hosted agent session's id, ses_…"));
        }
        targets.push(WatchTarget::Session { id });
    }
    for id in list(a.run) {
        let id = id.trim().to_owned();
        if !id.starts_with("run_") && !id.starts_with("dep_") {
            return Err(format!("run {id}: a run's id (run_…) or a deploy's (dep_…)"));
        }
        targets.push(WatchTarget::Run { id });
    }
    match a.room.map(|r| r.trim().to_owned()).filter(|r| !r.is_empty()) {
        Some(room) => targets.push(WatchTarget::Thread { room, parent: a.parent, from: a.from }),
        None if a.parent.is_some() || a.from.is_some() => return Err("parent and from go with a room".into()),
        None => {}
    }
    let EventTarget { event, matches, note } = event_target(Watcher::Machine, a.event, a.matches, a.note)?;
    if prs.is_empty() && targets.is_empty() && event.is_none() {
        return Err("create needs something to watch: pr, session, run, room, or event".into());
    }
    let head = head_word(a.head.as_deref(), prs.len())?;
    for p in &prs {
        let r = PrRef::parse(p).ok_or_else(|| format!("pr {p}: OWNER/REPO#N, or its link on github.com"))?;
        if r.host != "github.com" {
            return Err(format!("pr {p}: a watch is on github.com only; use wait with pr"));
        }
        targets.push(WatchTarget::Pr { repo: r.repo, number: r.number, until, head: head.clone() });
    }
    let scope = zone_watch(scope_parse(a.scope.as_deref())?, event.as_deref(), matches.as_ref())?;
    let expires_in_ms = a.expires.as_deref().map(expires).transpose()?;
    let every_ms = match (a.standing, a.every.as_deref()) {
        (false, Some(_)) => return Err("every goes with standing".into()),
        (true, _) if event.is_none() || !targets.is_empty() => {
            return Err("standing is for an event watch alone: a pr, session, run or room fires once".into());
        }
        (_, every) => every.map(every_ms).transpose()?,
    };
    Ok(WatchCreate {
        session: String::new(),
        session_name: None,
        targets,
        expires_in_ms,
        event,
        matches,
        note,
        standing: a.standing,
        every_ms,
        exclude_self: a.exclude_self,
        pane: None,
        scope,
    })
}

/// A watch's `scope` (Arugula #1912): a zone's is an event watch on a type
/// that matches on project, about no one subject. An issue, run, deploy or
/// session named by itself is one thing in one project, wherever it is.
fn zone_watch(
    scope: Option<&'static str>,
    event: Option<&str>,
    matches: Option<&serde_json::Map<String, Value>>,
) -> Result<Option<String>, String> {
    let Some(scope) = scope else { return Ok(None) };
    let Some(name) = event else { return Err("scope zone goes with an event".into()) };
    let on_project = events::lookup(name).is_some_and(|t| t.matches.iter().any(|f| f.name == "project"));
    if !on_project {
        return Err(format!("scope zone: {name} isn't matched by project, so a watch on it is no project's already"));
    }
    if let Some(k) = ["issue", "run", "deploy", "session"].iter().find(|k| matches.is_some_and(|m| m.contains_key(**k)))
    {
        return Err(format!("scope zone: match {k} names one thing in one project; leave scope out"));
    }
    Ok(Some(scope.to_owned()))
}

/// Whether `body`'s event target wants the current project in its match:
/// its type matches on project, and the match names none. That's how `#N`
/// in it means the current project's.
fn wants_project(body: &WatchCreate) -> bool {
    let Some(t) = body.event.as_deref().and_then(events::lookup) else { return false };
    if !t.matches.iter().any(|f| f.name == "project")
        || body.matches.as_ref().is_some_and(|m| m.contains_key("project"))
    {
        return false;
    }
    // A GitHub event is its repo's project's (Arugula #1957): a watch on
    // one follows every repo its owner can read, as it did before, unless
    // it asks for a zone's, the zone of this project.
    if t.name.starts_with("github.") {
        return body.scope.is_some();
    }
    // A subject named by its id (`iss_…`, `run_…`) is anywhere the owner can
    // read: limiting it to this project would keep it from ever firing. An
    // issue's `#N` means this project's, and no subject at all means the
    // project's own.
    let named = |k: &str| body.matches.as_ref().and_then(|m| m.get(k)).and_then(Value::as_str);
    match named("issue") {
        Some(i) => i.starts_with('#'),
        None => ["run", "deploy", "session"].iter().all(|k| named(k).is_none()),
    }
}

async fn create(c: &Call<'_>, a: CreateArgs) -> Out {
    if let Some(on) = local(&a) {
        let mut ask = local_ask(a, on)?;
        (ask.session, ask.session_name) = session(c).await?;
        let made = local_watches::make(c.app(), ask).await?;
        return made_said(made, "This machine made no watch, and said nothing of why");
    }
    let (made, every) = make_cloud(c, a).await?;
    match every {
        Some(ms) => standing_said(made, ms),
        None => made_said(made, "Arugula cloud made no watch, and said nothing of why"),
    }
}

/// `schedule` (Arugula #1768): the daemon keeps it, to this session's name.
async fn schedule(c: &Call<'_>, a: ScheduleArgs) -> Out {
    let (tz, tz_name) = schedules::zone(a.tz.as_deref())?;
    let now = schedules::now();
    let (cron, at_ms) = match (a.cron.as_deref().map(str::trim).filter(|s| !s.is_empty()), a.at.as_deref()) {
        (Some(_), Some(_)) => return Err("schedule takes cron or at, not both".into()),
        (None, None) => return Err("schedule needs cron (like \"47 8 * * *\") or at (like \"in 1h\")".into()),
        (Some(c), None) => {
            schedules::Cron::parse(c)?;
            (Some(c.to_owned()), None)
        }
        (None, Some(w)) => (None, Some(schedules::at(w, &tz, now)?)),
    };
    let check = a.check.map(|c| c.trim().to_owned()).filter(|c| !c.is_empty());
    if let Some(c) = &check {
        if at_ms.is_some() {
            return Err("check goes with cron: it runs at each slot, and wakes you when its result changes".into());
        }
        if c.chars().count() > schedules::CHECK_MAX {
            return Err(format!("check: {} characters, at most {}", c.chars().count(), schedules::CHECK_MAX));
        }
    }
    let prompt = a.prompt.trim().to_owned();
    if prompt.is_empty() {
        return Err("schedule needs prompt: what this session is told when it fires".into());
    }
    if prompt.chars().count() > schedules::PROMPT_MAX {
        return Err(format!("prompt: {} characters, at most {}", prompt.chars().count(), schedules::PROMPT_MAX));
    }
    // A pane of this machine's, its session's name from here: a check runs
    // only for a session this machine has, never one named from elsewhere.
    let (session, name) = session(c).await?;
    let Some(session_name) = name else {
        return Err("a schedule finds its session by name, and this one has none: name it (/rename in Claude Code, or an agent block's session) and schedule again".into());
    };
    // Arugula #2073: a lead handover moves only the board's own schedules.
    let board = match a.board.as_deref().map(str::trim).filter(|b| !b.is_empty()) {
        Some(b) => Some(crate::boards::board_named(c, b, None).await?),
        None => None,
    };
    let checks = check.is_some();
    let ask =
        schedules::Ask { session, session_name: session_name.clone(), cron, at_ms, tz: tz_name, prompt, check, board };
    let (id, next) = c.app().schedules.make(ask, now)?;
    if checks {
        let text = format!(
            "Schedule {id} is live: its check first runs {}, with no model, and that run is the baseline. After that it wakes the session named {session_name:?} on this machine, with your prompt, only when the check's exit code or output changes. End your turn; don't make it again. watch list shows it, watch cancel with its id ends it.",
            schedules::when(next, &tz)
        );
        return done(text, json!({ "id": id, "next_ms": next, "session_name": session_name }));
    }
    let text = format!(
        "Schedule {id} is live: its next fire is {}. Each fire comes to the session named {session_name:?} on this machine as a follow-up with your prompt, across restarts and new conversations of that name; one missed while it's away comes once when it's back. End your turn; don't make it again. watch list shows it, watch cancel with its id ends it.",
        schedules::when(next, &tz)
    );
    done(text, json!({ "id": id, "next_ms": next, "session_name": session_name }))
}

/// `create`'s cloud watch: what control made, and a standing one's gap.
async fn make_cloud(c: &Call<'_>, a: CreateArgs) -> Result<(WatchMade, Option<u64>), String> {
    let mut body = create_body(a)?;
    // A board's or an issue's id, `staff` or `agents` is its thread's room
    // to post_thread: control's watches take the room's own (Arugula #1491).
    for t in &mut body.targets {
        if let WatchTarget::Thread { room, .. } = t {
            *room = crate::threads::thread_room(c, room).await?;
        }
    }
    if body.event.as_deref().is_some_and(|e| e.starts_with("chat."))
        && let Some(Value::String(room)) = body.matches.as_mut().and_then(|m| m.get_mut("room"))
    {
        *room = crate::threads::thread_room(c, room).await?;
    }
    (body.session, body.session_name) = session(c).await?;
    // What `exclude_self` skips: this pane's block, as the machine reports
    // it. Sent only with it, so a control from before takes the rest.
    if body.exclude_self {
        body.pane = c.own_pane().map(|p| p.to_string());
    }
    // Without one, the watch goes as asked: the cloud says if it needs one.
    // A zone's is the zone of the project, so it needs one.
    if wants_project(&body) {
        match c.current_project(None).await {
            Ok(project) => {
                body.matches.get_or_insert_default().insert("project".into(), Value::String(project));
            }
            Err(e) if body.scope.is_some() => return Err(format!("scope zone is the zone of a project: {e}")),
            Err(_) => {}
        }
    }
    let every = body.standing.then(|| body.every_ms.unwrap_or(EVERY_DEFAULT_MS));
    let body = serde_json::to_value(&body).map_err(|e| e.to_string())?;
    let v = c.app().control.cloud(Method::POST, AGENT_WATCHES, Some(&body)).await.map_err(new_fields)?;
    let made: WatchMade =
        serde_json::from_value(v).map_err(|e| format!("Arugula cloud sent an answer I can't read: {e}"))?;
    Ok((made, every))
}

/// What a board's lead is woken by (Arugula #1530): work the board waits on,
/// held by another board, moved, or a row's last open blocker closed (#1775).
const LEAD_EVENT: &str = "board.wait.changed";

/// The standing watch a session gets on becoming a board's lead, or loses on
/// letting go: made as `watch create` makes one, as that session. One live
/// already (its words name the event and the board) isn't made again.
/// Returns a clause for the answer; never fails the call that led the board.
pub(crate) async fn lead_watch(c: &Call<'_>, board: &str, release: bool) -> String {
    let Ok((session, _)) = session(c).await else {
        return if release {
            String::new()
        } else {
            "No watch for work this board waits on: this session has no hooks (`arugula hooks install`) to wake it by."
                .into()
        };
    };
    let live = match live_lead_watches(c, &session, board).await {
        Ok(ids) => ids,
        Err(e) => return format!("Couldn't tell whether this session watches what this board waits on: {e}"),
    };
    if release {
        if live.is_empty() {
            return String::new();
        }
        for id in &live {
            let body = WatchCancel { session: session.clone(), id: Some(id.clone()), all: false };
            let sent = match serde_json::to_value(&body) {
                Ok(b) => c.app().control.cloud(Method::POST, AGENT_WATCHES_CANCEL, Some(&b)).await.map_err(said),
                Err(e) => Err(e.to_string()),
            };
            if let Err(e) = sent {
                return format!("Couldn't cancel this session's watch {id} on what this board waits on: {e}");
            }
        }
        return "Cancelled this session's watch on work this board waits on.".into();
    }
    if !live.is_empty() {
        return "You'll hear when work this board waits on moves (a watch is live already).".into();
    }
    let matches = serde_json::Map::from_iter([("board".to_owned(), Value::String(board.to_owned()))]);
    let a = CreateArgs {
        event: Some(LEAD_EVENT.into()),
        matches: Some(matches),
        note: Some("work this board waits on moved".into()),
        expires: Some("7d".into()),
        standing: true,
        ..Default::default()
    };
    match make_cloud(c, a).await {
        Ok((made, _)) if made.state == WatchState::Live => "You'll hear when work this board waits on moves.".into(),
        Ok(_) => "No watch for work this board waits on was made.".into(),
        Err(e) => format!("No watch for work this board waits on was made: {e}"),
    }
}

/// This session's live cloud watches that name [`LEAD_EVENT`] and `board`.
async fn live_lead_watches(c: &Call<'_>, session: &str, board: &str) -> Result<Vec<String>, String> {
    let path = format!("{AGENT_WATCHES}?session={session}");
    let v = c.app().control.cloud(Method::GET, &path, None).await.map_err(said)?;
    let l: WatchList =
        serde_json::from_value(v).map_err(|e| format!("Arugula cloud sent an answer I can't read: {e}"))?;
    Ok(l.watches
        .into_iter()
        .filter(|w| w.state == WatchState::Live)
        .filter(|w| w.targets.iter().any(|t| t.contains(LEAD_EVENT) && t.contains(board)))
        .map(|w| w.id)
        .collect())
}

/// How much longer than its call a wait's watch lives: it's cancelled when
/// the call ends, so this only bounds one whose cancel was lost.
const WAIT_SLACK_MS: u64 = 5 * 60_000;

/// `wait` with `event`: a short-lived watch on it, checked as `create`
/// checks one, whose message is the call's answer instead of a follow-up.
/// What has already happened answers at once. It's cancelled when the call
/// ends without it: at `limit` ("still running"), or when its client goes
/// away.
///
/// The watch has a session of its own (`wait_…`), never a conversation's:
/// no follow-up queue takes its message, and the call listens for it before
/// the cloud makes it, so one that fires at once isn't missed.
pub(crate) async fn wait_event(
    c: &Call<'_>,
    event: &str,
    matches: Option<serde_json::Map<String, Value>>,
    limit: Duration,
) -> Out {
    c.owners_own("wait with event").await?;
    let a = CreateArgs { event: Some(event.trim().to_owned()), matches, ..CreateArgs::default() };
    let what = format!("waiting for {}", event.trim());
    if let Some(on) = local(&a) {
        let (session, session_name, expires_in_ms) = wait_session(c, limit).await;
        let ask = local_watches::Ask { session, session_name, expires_in_ms, wait: true, ..local_ask(a, on)? };
        let made = local_watches::make(c.app(), ask).await?;
        let Some(id) = made.id.clone().filter(|_| made.state == WatchState::Live) else {
            return already(made, "This machine made no watch, and said nothing of why");
        };
        let watching = local_watches::Waiting::new(&c.app().local_watches, id);
        return match c.waiting(&what, limit, c.app().local_watches.fired(&watching.id)).await {
            Some(Some(text)) => fired(&watching.id, text),
            Some(None) => Err(format!("its watch {} was cancelled before it fired", watching.id)),
            None => not_yet(on.name(), &watching.id, limit),
        };
    }
    let mut body = create_body(a)?;
    if wants_project(&body)
        && let Ok(project) = c.current_project(None).await
    {
        body.matches.get_or_insert_default().insert("project".into(), Value::String(project));
    }
    let event = body.event.clone().unwrap_or_default();
    match cloud_wait(c, body, &what, limit).await? {
        CloudWaited::Fired(id, text) => fired(&id, text),
        CloudWaited::Already(made) => already(made, "Arugula cloud made no watch, and said nothing of why"),
        CloudWaited::NotYet(id) => not_yet(&event, &id, limit),
        CloudWaited::Lost(id) => Err(format!("its watch {id} stopped being listened for before it fired")),
    }
}

/// A wait's watch's session (`wait_…`, the call's own), its name as
/// people read it (the calling pane's session's), and how long it lives.
async fn wait_session(c: &Call<'_>, limit: Duration) -> (String, Option<String>, Option<u64>) {
    let session =
        format!("wait_{}", arugulad_base::push::random::<8>().iter().map(|b| format!("{b:02x}")).collect::<String>());
    let name = match c.own_pane() {
        Some(p) => arugulad_base::agent_mentions::session_name(c.app(), p).await,
        None => None,
    };
    let expires = u64::try_from(limit.as_millis()).unwrap_or(u64::MAX).saturating_add(WAIT_SLACK_MS);
    (session, name, Some(expires))
}

/// What a wait's cloud watch came to.
enum CloudWaited {
    /// It fired: its id and message.
    Fired(String, String),
    /// No watch was made: what had already happened, or nothing said.
    Already(WatchMade),
    /// The call ended first (its time, or its client went away): the
    /// watch is cancelled.
    NotYet(String),
    /// Its message can't reach the call any more.
    Lost(String),
}

/// A short-lived cloud watch for `body`'s targets, on a session of the
/// call's own (`wait_…`), which the call listens on before the cloud makes
/// it, so one that fires at once isn't missed; cancelled unless it fired.
/// Err when the cloud made none: why.
async fn cloud_wait(c: &Call<'_>, mut body: WatchCreate, what: &str, limit: Duration) -> Result<CloudWaited, String> {
    (body.session, body.session_name, body.expires_in_ms) = wait_session(c, limit).await;
    let listening = Listening::new(c.app(), body.session.clone());
    let got = c.app().agent_mentions.wait_for(&listening.session);
    let body = serde_json::to_value(&body).map_err(|e| e.to_string())?;
    let v = c.app().control.cloud(Method::POST, AGENT_WATCHES, Some(&body)).await.map_err(said)?;
    let made: WatchMade =
        serde_json::from_value(v).map_err(|e| format!("Arugula cloud sent an answer I can't read: {e}"))?;
    let Some(id) = made.id.clone().filter(|_| made.state == WatchState::Live) else {
        return Ok(CloudWaited::Already(made));
    };
    *listening.watch.lock().unwrap() = Some(id.clone());
    Ok(match c.waiting(what, limit, got).await {
        Some(Ok(text)) => {
            listening.watch.lock().unwrap().take();
            CloudWaited::Fired(id, text)
        }
        Some(Err(_)) => CloudWaited::Lost(id),
        None => CloudWaited::NotYet(id),
    })
}

/// How long `wait` reads, at least, once its watch fired with its time
/// nearly up: what fired it is read from control at once.
pub(crate) const READ_AFTER: Duration = Duration::from_secs(10);

/// What `wait`'s run or session targets got from their watch.
pub(crate) enum Watched {
    /// It happened (fired, or already had): read it as the long-poll would.
    Happened,
    /// The call ended first: its watch is cancelled.
    NotYet,
    /// No watch to wait on (not joined, an agent a guest
    /// stands behind, or the cloud refused it): long-poll as before.
    Unwatched,
}

/// `wait` with `run` or `agent_session`, served underneath as `event` is:
/// a short-lived cloud watch on `targets` (any of them fires it), which the
/// cloud fires from its event log, so the call asks control nothing until
/// then (https://app.arugula.io/issues/iss_1545620a176cab44b21084c27493241e).
/// The caller reads what happened after, as it did, for the same answer.
pub(crate) async fn watched(c: &Call<'_>, targets: Vec<WatchTarget>, what: &str, limit: Duration) -> Watched {
    let joined = c.app().control.enrolled().is_some();
    // More than a watch takes are long-polled.
    if !joined || targets.len() > TARGETS_MAX || c.owners_own("wait").await.is_err() {
        return Watched::Unwatched;
    }
    let body = WatchCreate { targets, ..WatchCreate::default() };
    match cloud_wait(c, body, what, limit).await {
        Ok(CloudWaited::Fired(..)) => Watched::Happened,
        Ok(CloudWaited::Already(made)) if made.state == WatchState::AlreadyMet => Watched::Happened,
        Ok(CloudWaited::NotYet(_)) => Watched::NotYet,
        // Refused, made none, or its message can't reach the call.
        Ok(CloudWaited::Already(_) | CloudWaited::Lost(_)) | Err(_) => Watched::Unwatched,
    }
}

/// A wait's cloud watch while its call listens: dropped, the call stops
/// listening, and a watch that didn't fire is cancelled.
struct Listening {
    app: std::sync::Arc<arugulad_base::server::App>,
    session: String,
    /// The watch, once made, until it fired.
    watch: std::sync::Mutex<Option<String>>,
}

impl Listening {
    fn new(app: &std::sync::Arc<arugulad_base::server::App>, session: String) -> Self {
        Listening { app: app.clone(), session, watch: Default::default() }
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        self.app.agent_mentions.unwait(&self.session);
        let Some(id) = self.watch.lock().unwrap().take() else { return };
        let (app, session) = (self.app.clone(), self.session.clone());
        arugulad_base::task::spawn(async move {
            let body = WatchCancel { session, id: Some(id), all: false };
            let body = serde_json::to_value(body).unwrap_or_default();
            // One that can't be cancelled expires soon ([`WAIT_SLACK_MS`]),
            // and its message reaches no one.
            let _ = app.control.cloud(Method::POST, AGENT_WATCHES_CANCEL, Some(&body)).await;
        });
    }
}

/// A wait's answer when what it waits for had already happened.
fn already(made: WatchMade, nothing: &str) -> Out {
    match made.state {
        WatchState::AlreadyMet => {
            let text = format!("It has already happened: {}.", made.met.as_deref().unwrap_or("met"));
            done(text, serde_json::json!({ "state": "already_met", "met": made.met }))
        }
        _ => Err(nothing.into()),
    }
}

/// A wait's answer when its watch fired: the watch's own message.
fn fired(id: &str, text: String) -> Out {
    done(text.clone(), serde_json::json!({ "state": "fired", "watch": id, "text": text }))
}

/// A wait's answer at its time: still running.
fn not_yet(event: &str, id: &str, waited: Duration) -> Out {
    let secs = waited.as_secs();
    done(
        format!("No {event} yet after {secs}s: still running. Its watch {id} is cancelled; call wait again."),
        serde_json::json!({ "state": "still running", "event": event }),
    )
}

/// What a create's answer says.
fn made_said(made: WatchMade, nothing: &str) -> Out {
    let text = match (made.state, &made.id) {
        (WatchState::AlreadyMet, _) => {
            format!("It has already happened: {}. No watch was made.", made.met.as_deref().unwrap_or("met"))
        }
        (_, Some(id)) => format!(
            "Watch {id} is live until {}. End your turn now: you'll get a follow-up when it fires, or when it ends without firing.",
            made.expires_ms.map(when).unwrap_or_else(|| "it expires".into())
        ),
        (_, None) => nothing.into(),
    };
    done(text, made)
}

/// What `create` says of a standing watch (Arugula #1280). One that isn't
/// live (it happened already) is said as any watch's.
fn standing_said(made: WatchMade, every: u64) -> Out {
    let Some(id) = made.id.clone().filter(|_| made.state == WatchState::Live) else {
        return made_said(made, "Arugula cloud made no watch, and said nothing of why");
    };
    let text = format!(
        "Standing watch {id} is live until {}, firing at most every {} with what matched since. End your turn now; don't make it again after it fires.",
        made.expires_ms.map(when).unwrap_or_else(|| "it expires".into()),
        every_word(every)
    );
    done(text, made)
}

async fn list(c: &Call<'_>, a: ListArgs) -> Out {
    let me = match a.all {
        true => None,
        false => Some(session(c).await?),
    };
    let session = me.as_ref().map(|(s, _)| s.clone());
    let local = c.app().local_watches.list(session.as_deref());
    let local_peaks = c.app().local_watches.peaks(session.as_deref(), now_ms());
    let mut got = WatchList { watches: local, peaks: vec![] };
    got.watches.extend(c.app().schedules.list(me.as_ref().map(|(s, n)| (s.as_str(), n.as_deref()))));
    // The cloud's, when this machine has joined it.
    let mut unread = None;
    if c.app().control.enrolled().is_some() {
        let path = match &session {
            None => AGENT_WATCHES.to_owned(),
            Some(s) => format!("{AGENT_WATCHES}?session={s}"),
        };
        let cloud = match c.app().control.cloud(Method::GET, &path, None).await {
            Ok(v) => serde_json::from_value::<WatchList>(v)
                .map_err(|e| format!("Arugula cloud sent an answer I can't read: {e}")),
            Err(e) => Err(said(e)),
        };
        match cloud {
            Ok(l) => {
                got.watches.extend(l.watches);
                got.peaks = l.peaks;
            }
            Err(e) if got.watches.is_empty() && local_peaks.is_empty() => return Err(e),
            Err(e) => unread = Some(e),
        }
    }
    got.watches.sort_by_key(|w| std::cmp::Reverse(w.created_ms));
    let lines: Vec<String> = got
        .watches
        .iter()
        .map(|w| {
            let whose =
                if a.all { format!(" ({})", w.session_name.as_deref().unwrap_or(&w.session)) } else { "".into() };
            let every = w
                .every_ms
                .and_then(|ms| u64::try_from(ms).ok())
                .map_or(String::new(), |ms| format!(", standing: at most every {}", every_word(ms)));
            // A schedule's target says its next fire; it has no end.
            if w.id.starts_with("sch_") {
                return format!("{}{whose}: {}", w.id, w.targets.join(" or "));
            }
            format!("{}{whose}: {}{every}, until {}", w.id, w.targets.join(" or "), when(w.expires_ms))
        })
        .collect();
    let mut text = match lines.len() {
        0 => "No live watches".to_owned(),
        n => format!("{n} live watch{}:\n{}", if n == 1 { "" } else { "es" }, lines.join("\n")),
    };
    let peaks = peak_lines(&got.peaks, &local_peaks, a.all);
    if !peaks.is_empty() {
        text.push('\n');
        text.push_str(&peaks);
    }
    if let Some(e) = unread {
        text.push_str(&format!("\n(Arugula cloud's watches couldn't be read: {e})"));
    }
    let mut answer = serde_json::to_value(&got).map_err(|e| e.to_string())?;
    if !local_peaks.is_empty() {
        answer["local_peaks"] = serde_json::to_value(&local_peaks).map_err(|e| e.to_string())?;
    }
    done(text, answer)
}

/// How near each session came to its cap today (Arugula #1833), a line
/// each: Arugula cloud's watches and this machine's pane watches have a cap
/// each; schedules have none.
fn peak_lines(cloud: &[WatchPeak], local: &[WatchPeak], all: bool) -> String {
    let line = |p: &WatchPeak, what: &str| {
        let whose = if all { format!(", {}", p.session_name.as_deref().unwrap_or(&p.session)) } else { "".into() };
        format!("{what}{whose}: {} live · peak today {} of {}", p.live, p.peak, p.cap)
    };
    let lines: Vec<String> =
        cloud.iter().map(|p| line(p, "Cloud watches")).chain(local.iter().map(|p| line(p, "Pane watches"))).collect();
    match lines.is_empty() {
        true => String::new(),
        false => format!("{}\n(Today is since 00:00Z. Schedules don't count toward a cap.)", lines.join("\n")),
    }
}

fn now_ms() -> i64 {
    i64::try_from(arugula_e2e::now_ms()).unwrap_or(i64::MAX)
}

/// `events`: the project's log after `after`, as the cloud lets this
/// machine's agents watch it (Arugula #1273).
async fn read_events(c: &Call<'_>, a: EventsArgs) -> Out {
    let types = match &a.types {
        None => vec![],
        Some(PrList::One(t)) => events::read_types([t.as_str()])?,
        Some(PrList::Many(ts)) => events::read_types(ts.iter().map(String::as_str))?,
    };
    let scope = scope_parse(a.scope.as_deref())?;
    if c.app().control.enrolled().is_none() {
        return Err(said(CloudRefused::NotJoined));
    }
    let project = c.current_project(a.project.as_deref()).await?;
    let session = match (scope, c.own_pane()) {
        (Some(_), Some(pane)) => arugulad_base::agent_mentions::session_name(c.app(), pane).await,
        _ => None,
    };
    let path = events_path(project, a.after, &types, a.limit, scope, session.as_deref());
    let v = c.app().control.cloud(Method::GET, &path, None).await;
    let v = v.map_err(|e| match e {
        CloudRefused::OldControl | CloudRefused::Said { status: 404 | 405, .. } => {
            "Arugula cloud doesn't serve the event log to agents yet".into()
        }
        e => said(e),
    })?;
    let page: EventsPage =
        serde_json::from_value(v).map_err(|e| format!("Arugula cloud sent an answer I can't read: {e}"))?;
    if scope.is_some() && page.zone.is_none() {
        return Err(NO_ZONE.into());
    }
    events_answer(page, !types.is_empty())
}

/// What a control from before zones (Arugula #1912) gets said for it: it
/// reads `scope` as nothing, and answers one project's.
const NO_ZONE: &str = "Arugula cloud doesn't read a zone yet: leave scope out, and read each project by itself";

/// The name each project's lines are tagged with, when a zone's read
/// covered more than one: with one, its lines read as that project's alone
/// do (Arugula #1912).
fn tags(projects: &[ZoneProject]) -> std::collections::HashMap<&str, &str> {
    match projects.len() {
        0 | 1 => Default::default(),
        _ => {
            projects.iter().map(|p| (p.id.as_str(), if p.name.is_empty() { p.id.as_str() } else { &p.name })).collect()
        }
    }
}

/// A line's tag for `project` in [`tags`]: `[name] `, or nothing.
fn tag(tags: &std::collections::HashMap<&str, &str>, project: Option<&str>) -> String {
    project.and_then(|p| tags.get(p)).map(|n| format!("[{n}] ")).unwrap_or_default()
}

/// The line a zone's read starts with: which zone, and its projects.
fn zone_line(zone: &str, projects: &[ZoneProject]) -> String {
    let names: Vec<&str> = projects.iter().map(|p| if p.name.is_empty() { p.id.as_str() } else { &p.name }).collect();
    match names.len() {
        1 => format!("Zone {zone}: 1 project you're a member of, {}.", names[0]),
        n => format!("Zone {zone}: {n} projects you're a member of: {}.", names.join(", ")),
    }
}

/// The most JSON an events answer carries for its events: Claude Code
/// saves a tool's output over about 25 KB to a file, and an agent that has
/// to parse a file with jq has lost the read (Arugula #1509).
const EVENTS_BYTES_MAX: usize = 24 * 1024;

/// What `events` answers: each event as a line with its ids and states, or
/// with its whole payload when `full` (the read named types), in order
/// until the next would pass [`EVENTS_BYTES_MAX`]. The first always goes
/// in. Cut short, `next_after` is the last one in, not the cloud's, which
/// is past events left out here.
fn events_answer(page: EventsPage, full: bool) -> Out {
    let EventsPage { events, next_after, head, gone_before, zone, projects } = page;
    let tags = tags(&projects);
    let total = events.len();
    let (mut out, mut bytes) = (vec![], 0);
    for e in &events {
        let v = if full { serde_json::to_value(e) } else { Ok(compact_event(e, &tags)) }.map_err(|e| e.to_string())?;
        let size = v.to_string().len() + 1;
        if !out.is_empty() && bytes + size > EVENTS_BYTES_MAX {
            break;
        }
        bytes += size;
        out.push(v);
    }
    let cut = out.len() < total;
    let next_after = if cut { events[out.len() - 1].seq } else { next_after };
    let mut lines = vec![];
    if let Some(z) = &zone {
        lines.push(zone_line(z, &projects));
    }
    if let Some(n) = gone_before {
        lines.push(format!(
            "The log no longer keeps events before #{n}: those after your after were older than it keeps, and are gone."
        ));
    }
    match out.len() {
        0 => lines.push("No events.".into()),
        n => lines.push(format!("{n} event{}, oldest first.", if n == 1 { "" } else { "s" })),
    }
    if cut {
        lines.push(format!("The page was cut at the size limit: pass next_after {next_after} to read on."));
    }
    let more = next_after < head;
    let more_text = if more { "; there's more" } else { "" };
    lines.push(format!("Read on with after {next_after} (the log's head is #{head}{more_text})."));
    let mut answer = json!({ "events": out, "next_after": next_after, "head": head, "more": more });
    if let Some(n) = gone_before {
        answer["gone_before"] = n.into();
    }
    if let Some(z) = zone {
        answer["zone"] = z.into();
        answer["projects"] = projects.iter().map(|p| json!({ "id": p.id, "name": p.name })).collect();
    }
    done(lines.join("\n"), answer)
}

/// One event as a line: its number, type, time, a summary (tagged with
/// its project's name in a zone's read of several, [`tags`]), and from its
/// data the ids and states the type can be watched by.
fn compact_event(e: &events::Event, tags: &std::collections::HashMap<&str, &str>) -> Value {
    let by = e.actor.as_ref().map(|a| format!(" by {}", a.login.as_deref().unwrap_or(&a.id))).unwrap_or_default();
    let tag = tag(tags, e.scope.project.as_deref());
    let mut v = json!({
        "seq": e.seq, "type": e.kind, "at_ms": e.at_ms,
        "summary": format!("{tag}#{} {} {}{by}", e.seq, e.kind, e.subject),
    });
    if !tag.is_empty() {
        v["project"] = e.scope.project.clone().into();
    }
    let fields = events::lookup(&e.kind).map_or(&[][..], |t| t.matches).iter().map(|m| m.name);
    let kept: serde_json::Map<String, Value> = fields
        .chain(["state"])
        .filter_map(|k| e.data.get(k).filter(|d| !d.is_object() && !d.is_array()).map(|d| (k.to_owned(), d.clone())))
        .collect();
    if !kept.is_empty() {
        v["data"] = Value::Object(kept);
    }
    v
}

/// A digest's size when it isn't told, and the most it may be: a chief of
/// staff reads one on every wake (#1767).
const DIGEST_BYTES_DEFAULT: usize = 6000;
const DIGEST_BYTES_MAX: usize = 24 * 1024;

/// `digest`: what's new for the calling session since `after`, across its
/// project (#1767). The cloud picks what's told to the session and the
/// events; this cuts it to size and says it a line each.
async fn digest(c: &Call<'_>, a: DigestArgs) -> Out {
    let scope = scope_parse(a.scope.as_deref())?;
    let after = match a.after.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        None => None,
        Some(s) => Some(
            DigestCursor::parse(s).ok_or_else(|| format!("after {s}: a digest's next, like d1.1200.1796178186767"))?,
        ),
    };
    if c.app().control.enrolled().is_none() {
        return Err(said(CloudRefused::NotJoined));
    }
    let project = c.current_project(a.project.as_deref()).await?;
    let (session, conversation) = match c.own_pane() {
        Some(pane) => (
            arugulad_base::agent_mentions::session_name(c.app(), pane).await,
            arugulad_base::agent_mentions::conversation(c.app(), pane).await,
        ),
        None => (None, None),
    };
    let path = digest_path(&project, after, session.as_deref(), conversation.as_deref(), scope);
    let v = c.app().control.cloud(Method::GET, &path, None).await;
    let v = v.map_err(|e| match e {
        CloudRefused::OldControl | CloudRefused::Said { status: 404 | 405, .. } => {
            "Arugula cloud doesn't serve digests yet: read watch kind events and read_thread replies".into()
        }
        e => said(e),
    })?;
    let d: Digest = serde_json::from_value(v).map_err(|e| format!("Arugula cloud sent an answer I can't read: {e}"))?;
    if scope.is_some() && d.zone.is_none() {
        return Err(NO_ZONE.into());
    }
    let max = a.max_bytes.unwrap_or(DIGEST_BYTES_DEFAULT).clamp(500, DIGEST_BYTES_MAX);
    let (text, next, more) = digest_text(&d, max);
    done(text, json!({ "next": next, "more": more }))
}

/// What a claim's refusal says when control keeps no claims yet.
const NO_CLAIMS: &str =
    "Arugula cloud doesn't keep claims yet: no other session of yours can claim it either, so go ahead";

/// `claim` (Arugula #1914, aru-145): a character's session claims a piece
/// of work before it acts on it, so the character's other sessions in its
/// zone don't act on it too. Only a character's session claims: its call
/// carries its credential, which is how control knows whose claim it is.
async fn claim(c: &Call<'_>, a: ClaimArgs) -> Out {
    let key = claim_key(&a.key)?.to_owned();
    let for_ms = a.for_.as_deref().map(claim_for_word).transpose()?;
    if a.release && for_ms.is_some() {
        return Err("give for or release, not both".into());
    }
    if c.app().control.enrolled().is_none() {
        return Err(said(CloudRefused::NotJoined));
    }
    if arugulad_base::acting::current().is_none() {
        return Err("claim is for a character's session, a chief of staff's say: claims keep its sessions in a zone from acting on the same thing. This session isn't one".into());
    }
    let ask = CharacterClaimAsk { key, for_ms, release: a.release };
    let body = serde_json::to_value(&ask).unwrap_or_default();
    let v = c.app().control.cloud(Method::POST, CHARACTER_CLAIMS, Some(&body)).await.map_err(|e| match e {
        CloudRefused::OldControl => NO_CLAIMS.into(),
        CloudRefused::Said { status: status @ (404 | 405), said, .. }
            if said == format!("control answered {status}") =>
        {
            NO_CLAIMS.into()
        }
        e => said(e),
    })?;
    let got: CharacterClaim =
        serde_json::from_value(v).map_err(|e| format!("Arugula cloud sent an answer I can't read: {e}"))?;
    let text = claim_text(&got, a.release, arugula_e2e::now_ms());
    done(text, json!({ "claimed": got.claimed, "by": got.by, "until": got.until }))
}

/// A claim's answer as an agent reads it, at `now`.
fn claim_text(got: &CharacterClaim, release: bool, now: u64) -> String {
    let left = |until: u64| {
        let m = until.saturating_sub(now).div_ceil(60_000);
        if m >= 120 { format!("{}h", m.div_ceil(60)) } else { format!("{m}m") }
    };
    let who = |b: &arugula_control_wire::chat::ChatRoomLead| {
        let on = if b.machine_name.is_empty() { b.machine.as_str() } else { b.machine_name.as_str() };
        format!("{} on {on}", b.session)
    };
    match (&got.by, got.claimed) {
        (_, true) => format!(
            "claimed {}: yours for {}. Claim again to renew it; release it once it's done",
            got.key,
            left(got.until)
        ),
        (Some(b), false) => format!(
            "{} is claimed by {}, for {} more: leave it to that session, and note who has it",
            got.key,
            who(b),
            left(got.until)
        ),
        (None, false) if release => format!("let go of {}", got.key),
        (None, false) => format!("{} is no one's: claim it again", got.key),
    }
}

/// [`AGENT_DIGEST`] with its query, [`events::DigestQuery`].
fn digest_path(
    project: &str,
    after: Option<DigestCursor>,
    session: Option<&str>,
    conversation: Option<&str>,
    scope: Option<&str>,
) -> String {
    let mut q = url::form_urlencoded::Serializer::new(String::new());
    q.append_pair("project", project).append_pair("limit", &DIGEST_LIMIT_MAX.to_string());
    if let Some(s) = scope {
        q.append_pair("scope", s);
    }
    if let Some(after) = after {
        q.append_pair("after", &after.to_string());
    }
    if let Some(s) = session {
        q.append_pair("session", s);
    }
    if let Some(c) = conversation {
        q.append_pair("conversation", c);
    }
    format!("{AGENT_DIGEST}?{}", q.finish())
}

/// The start of someone's words, on one line: at most `n` characters.
fn excerpt(s: &str, n: usize) -> String {
    let one: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    match one.char_indices().nth(n) {
        Some((i, _)) => format!("{}…", &one[..i]),
        None => one,
    }
}

fn told_line(t: &DigestTold, tags: &std::collections::HashMap<&str, &str>) -> String {
    let room = if t.room_name.is_empty() { t.room.clone() } else { format!("{} {}", t.room_name, t.room) };
    let from = if t.from.is_empty() { String::new() } else { format!(" {}:", t.from) };
    let thread = match (t.parent, &t.parent_text) {
        (Some(p), Some(pt)) if p != t.seq => format!(" (in thread {p}: {})", excerpt(pt, 80)),
        (Some(p), None) if p != t.seq => format!(" (in thread {p})"),
        _ => String::new(),
    };
    let state = if t.state.is_empty() { String::new() } else { format!(" [{}]", t.state) };
    let tag = tag(tags, t.project.as_deref());
    format!("- {tag}[{room} {}]{from} {}{thread}{state}", t.seq, excerpt(&t.text, 240))
}

fn event_line(e: &DigestEvent, tags: &std::collections::HashMap<&str, &str>) -> String {
    let title = e.title.as_deref().map(|t| format!(": {}", excerpt(t, 80))).unwrap_or_default();
    let state = e.state.as_deref().map(|s| format!(" {s}")).unwrap_or_default();
    let by = e.by.as_deref().map(|b| format!(" by {b}")).unwrap_or_default();
    let tag = tag(tags, e.project.as_deref());
    format!("- {tag}{} {}{state}{title}{by}", e.kind, e.about)
}

/// A digest as an agent reads it, its lines at most `max` bytes, and where
/// to read on: what was told and the events go in by time, until the next
/// would pass `max` (the first always goes in). Cut short, each kind's
/// cursor stops before the first left out of it, so nothing is lost (one
/// told in the same millisecond as the cut may come again).
fn digest_text(d: &Digest, max: usize) -> (String, String, bool) {
    let tags = tags(&d.projects);
    let mut cursor = DigestCursor::parse(&d.next).unwrap_or_default();
    let (mut ti, mut ei, mut bytes) = (0, 0, 0);
    let (mut told, mut evs) = (vec![], vec![]);
    let mut cut = false;
    while ti < d.told.len() || ei < d.events.len() {
        let take_told = match (d.told.get(ti), d.events.get(ei)) {
            (Some(t), Some(e)) => t.at_ms <= e.at_ms,
            (t, _) => t.is_some(),
        };
        let line = if take_told { told_line(&d.told[ti], &tags) } else { event_line(&d.events[ei], &tags) };
        if bytes > 0 && bytes + line.len() + 1 > max {
            cut = true;
            break;
        }
        bytes += line.len() + 1;
        if take_told {
            told.push(line);
            ti += 1;
        } else {
            evs.push(line);
            ei += 1;
        }
    }
    if cut {
        if let Some(t) = d.told.get(ti) {
            cursor.told_ms = t.at_ms.saturating_sub(1);
        }
        if let Some(e) = d.events.get(ei) {
            cursor.event = e.seq.saturating_sub(1);
        }
    }
    let more = cut || d.more;
    let left = (d.told.len() - ti) + (d.events.len() - ei);
    let mut lines = vec![];
    if let Some(z) = &d.zone {
        lines.push(zone_line(z, &d.projects));
    }
    if let Some(n) = d.gone_before {
        lines.push(format!("The log no longer keeps events before #{n}: some since your cursor are gone."));
    }
    match told.len() {
        0 => lines.push("Told you: nothing new.".into()),
        n => {
            lines.push(format!("Told you ({n}, others' words):"));
            lines.extend(told);
        }
    }
    match evs.len() {
        0 => lines.push("Events: none.".into()),
        n => {
            lines.push(format!("Events ({n}):"));
            lines.extend(evs);
        }
    }
    for l in &d.live {
        lines.push(format!("Live: {}", l.what()));
    }
    for p in &d.projects {
        let tag = tag(&tags, Some(&p.id));
        for l in &p.live {
            lines.push(format!("Live: {tag}{}", l.what()));
        }
    }
    let next = cursor.to_string();
    let read_on = match (left, d.more) {
        (0, false) => String::new(),
        (0, true) => "; there's more: read again with it".into(),
        (n, false) => format!("; +{n} more item{} left out: read again with it", if n == 1 { "" } else { "s" }),
        (n, true) => format!("; +{n} more items left out, and more after them: read again with it"),
    };
    lines.push(format!("next: {next}{read_on}"));
    (lines.join("\n"), next, more)
}

/// [`AGENT_EVENTS`] with its query, [`events::EventsQuery`].
fn events_path(
    project: String,
    after: u64,
    types: &[String],
    limit: Option<u32>,
    scope: Option<&str>,
    session: Option<&str>,
) -> String {
    let mut q = url::form_urlencoded::Serializer::new(String::new());
    q.append_pair("project", &project).append_pair("after", &after.to_string());
    if let Some(s) = scope {
        q.append_pair("scope", s);
        if let Some(name) = session {
            q.append_pair("session", name);
        }
    }
    if !types.is_empty() {
        q.append_pair("types", &types.join(","));
    }
    if let Some(l) = limit {
        q.append_pair("limit", &l.clamp(1, events::READ_LIMIT_MAX).to_string());
    }
    format!("{AGENT_EVENTS}?{}", q.finish())
}

async fn cancel(c: &Call<'_>, a: CancelArgs) -> Out {
    let id = a.id.map(|i| i.trim().to_owned()).filter(|i| !i.is_empty());
    if id.is_none() && !a.all {
        return Err("cancel needs an id (wch_…), or all".into());
    }
    let (session, name) = session(c).await?;
    // A schedule, this machine's too (Arugula #1768).
    if let Some(i) = id.as_deref().filter(|i| c.app().schedules.has(i)) {
        return cancelled(WatchCancelled { cancelled: c.app().schedules.cancel(&session, name.as_deref(), i) });
    }
    let watches = &c.app().local_watches;
    // One of this machine's own: the cloud doesn't know it.
    if let Some(i) = id.as_deref().filter(|i| watches.has(i)) {
        return cancelled(WatchCancelled { cancelled: watches.cancel(&session, Some(i)) });
    }
    let mut got = WatchCancelled { cancelled: if a.all { watches.cancel(&session, None) } else { vec![] } };
    // The cloud's, when this machine has joined it.
    let mut unreached = None;
    if c.app().control.enrolled().is_some() {
        let body = serde_json::to_value(WatchCancel { session, id, all: a.all }).map_err(|e| e.to_string())?;
        let cloud = match c.app().control.cloud(Method::POST, AGENT_WATCHES_CANCEL, Some(&body)).await {
            Ok(v) => serde_json::from_value::<WatchCancelled>(v)
                .map_err(|e| format!("Arugula cloud sent an answer I can't read: {e}")),
            Err(e) => Err(said(e)),
        };
        match cloud {
            Ok(c) => got.cancelled.extend(c.cancelled),
            Err(e) if got.cancelled.is_empty() => return Err(e),
            Err(e) => unreached = Some(e),
        }
    }
    let mut out = cancelled(got)?;
    if let Some(e) = unreached
        && let Some(Value::String(t)) = out.get_mut("summary")
    {
        t.push_str(&format!("\n(Arugula cloud's watches couldn't be cancelled: {e})"));
    }
    Ok(out)
}

/// What a cancel's answer says.
fn cancelled(got: WatchCancelled) -> Out {
    let text = match got.cancelled.as_slice() {
        [] => "No live watch of this session's was cancelled".to_owned(),
        ids => format!(
            "Cancelled {}. No message follows for {}.",
            ids.join(", "),
            if ids.len() == 1 { "it" } else { "them" }
        ),
    };
    done(text, got)
}

#[cfg(test)]
mod tests {
    use super::*;
    use arugula_control_wire::watch::{EXPIRES_MAX_MS, NOTE_MAX, PrUntil};
    use serde_json::json;

    use super::said as said_of;

    /// Arugula #1914: a claim's answer says whose it is and for how long.
    #[test]
    fn a_claim_says_whose_it_is_and_for_how_long() {
        let by = arugula_control_wire::chat::ChatRoomLead {
            machine: "m1".into(),
            machine_name: "dust".into(),
            session: "Chief of staff · prj_b".into(),
        };
        let got = |claimed, by: Option<_>, until| CharacterClaim { key: "#12".into(), claimed, by, until };
        assert_eq!(
            claim_text(&got(true, Some(by.clone()), 3_600_000), false, 0),
            "claimed #12: yours for 60m. Claim again to renew it; release it once it's done"
        );
        assert_eq!(
            claim_text(&got(false, Some(by.clone()), 3 * 3_600_000), false, 0),
            "#12 is claimed by Chief of staff · prj_b on dust, for 3h more: leave it to that session, and note who has it"
        );
        assert_eq!(claim_text(&got(false, None, 0), true, 0), "let go of #12");
        assert_eq!(claim_text(&got(false, None, 0), false, 0), "#12 is no one's: claim it again");
    }

    /// Arugula #1833: each session's live count and today's peak against
    /// its cap, cloud's then this machine's, named with all.
    #[test]
    fn list_says_each_sessions_peak_today_and_its_cap() {
        let peak = |session: &str, live, peak| WatchPeak {
            session: format!("c-{session}"),
            session_name: Some(session.into()),
            live,
            peak,
            cap: 20,
        };
        assert_eq!(peak_lines(&[], &[], false), "");
        assert_eq!(
            peak_lines(&[peak("cos", 9, 16)], &[], false),
            "Cloud watches: 9 live · peak today 16 of 20\n(Today is since 00:00Z. Schedules don't count toward a cap.)"
        );
        assert_eq!(
            peak_lines(&[peak("cos", 9, 16)], &[peak("lead", 0, 2)], true),
            "Cloud watches, cos: 9 live · peak today 16 of 20\nPane watches, lead: 0 live · peak today 2 of 20\n\
             (Today is since 00:00Z. Schedules don't count toward a cap.)"
        );
    }

    fn told(seq: i64, at_ms: u64) -> DigestTold {
        DigestTold {
            room: "brd_b3817c2f8fdb91ee2120bc3bf354d2db".into(),
            room_name: "Chief of staff".into(),
            seq,
            parent: Some(seq - 1),
            parent_text: Some("Which of the boards should go first this week? ".repeat(6)),
            from: "alecraso's agent on dust".into(),
            text: "@cos the release is out and the board's phase 2 rows are in review; ".repeat(8),
            state: "read".into(),
            at_ms,
            project: None,
        }
    }

    fn merged(seq: u64, at_ms: u64) -> DigestEvent {
        DigestEvent {
            seq,
            kind: "github.pr.merged".into(),
            about: format!("arugula-salad/arugula#{seq}"),
            title: Some("Block kinds: close the three holes found declaring who may call each method".into()),
            state: None,
            by: Some("alecraso".into()),
            at_ms,
            project: None,
        }
    }

    fn busy(told_n: usize, events_n: usize) -> Digest {
        Digest {
            told: (0..told_n).map(|i| told(10 + 2 * i as i64, 1_000 + 10 * i as u64)).collect(),
            events: (0..events_n).map(|i| merged(500 + i as u64, 1_005 + 7 * i as u64)).collect(),
            live: vec![],
            next: DigestCursor { event: 900, told_ms: 5_000 }.to_string(),
            more: false,
            gone_before: None,
            zone: None,
            projects: vec![],
        }
    }

    #[test]
    fn a_busy_hour_is_a_few_kb_in_one_read() {
        // A busy hour for a chief of staff: eight posts told to it, a
        // reply each, and fifteen merges, deploys and issues.
        let (text, next, more) = digest_text(&busy(8, 15), DIGEST_BYTES_DEFAULT);
        assert!(text.len() <= DIGEST_BYTES_DEFAULT + 200, "{} bytes", text.len());
        assert!(!more, "{text}");
        assert_eq!(next, "d1.900.5000", "all of it read: the cloud's cursor");
        assert_eq!(text.matches("- [Chief of staff brd_").count(), 8);
        assert_eq!(text.matches("- github.pr.merged").count(), 15);
        assert!(text.contains("(in thread 9: Which of the boards"), "{text}");
        assert!(!text.contains("Pinned"), "no pins");
    }

    #[test]
    fn a_cut_digest_reads_on_with_nothing_lost() {
        let d = busy(40, 40);
        let (text, next, more) = digest_text(&d, DIGEST_BYTES_DEFAULT);
        assert!(more);
        assert!(text.len() <= DIGEST_BYTES_DEFAULT + 200, "{} bytes", text.len());
        let left = 80 - text.lines().filter(|l| l.starts_with("- ")).count();
        assert!(text.ends_with(&format!("; +{left} more items left out: read again with it")), "{text}");
        let cur = DigestCursor::parse(&next).unwrap();
        let shown_told = text.matches("- [Chief of staff").count();
        let shown_events = text.matches("- github.pr.merged").count();
        assert!(shown_told > 0 && shown_events > 0, "{text}");
        // The next read starts at the first left out of each.
        assert!(d.told[shown_told].at_ms > cur.told_ms && d.told[shown_told - 1].at_ms <= cur.told_ms);
        assert_eq!(cur.event, d.events[shown_events].seq - 1);
        // One line that's too big still goes in alone.
        let (text, _, more) = digest_text(&d, 10);
        assert!(more);
        assert_eq!(text.lines().filter(|l| l.starts_with("- ")).count(), 1);
    }

    #[test]
    fn a_refusal_that_says_why_is_not_a_missing_route() {
        let said = |status, said: &str| said_of(CloudRefused::Said { status, said: said.into(), reason: None });
        assert_eq!(said(404, "control answered 404"), NO_WATCHES);
        assert_eq!(said(405, "control answered 405"), NO_WATCHES);
        assert_eq!(said_of(CloudRefused::OldControl), NO_WATCHES);
        let why = said(404, "no such room");
        assert!(why.contains("no such room") && !why.contains("doesn't keep watches"), "{why}");
    }

    #[test]
    fn expires_reads_minutes_hours_and_days_up_to_a_week() {
        assert_eq!(expires("30m"), Ok(30 * 60_000));
        assert_eq!(expires("6h"), Ok(6 * 3_600_000));
        assert_eq!(expires(" 7d "), Ok(EXPIRES_MAX_MS));
        assert!(expires("8d").is_err());
        assert!(expires("0h").is_err());
        assert!(expires("soon").is_err());
        assert!(expires("6").is_err());
    }

    /// A lead sleeps until a worker posts its signal (Arugula #1538): the
    /// watch takes `signal` as a match on both chat events, and keeps it.
    #[test]
    fn a_chat_watch_matches_on_a_signal() {
        for event in ["chat.reply", "chat.posted"] {
            let b = create_body(args(json!({ "event": event, "match": { "room": "ob_1", "signal": "pr_ready" } })))
                .unwrap();
            assert_eq!(b.event.as_deref(), Some(event));
            assert_eq!(b.matches.unwrap()["signal"], "pr_ready", "{event}");
        }
        let e = create_body(args(json!({ "event": "chat.reply", "match": { "text": "ready" } }))).err().unwrap();
        assert!(e.contains("signal"), "{e}");
    }

    #[test]
    fn a_pr_watch_takes_a_head_for_one_pr() {
        let body = |v| create_body(args(v));
        let pr = |b: WatchCreate| match &b.targets[0] {
            WatchTarget::Pr { head, .. } => head.clone(),
            t => panic!("{t:?}"),
        };
        assert_eq!(pr(body(json!({ "pr": "o/r#1" })).unwrap()), None);
        assert_eq!(pr(body(json!({ "pr": "o/r#1", "head": " ABCDEF1234 " })).unwrap()), Some("abcdef1234".into()));
        // A watch without one reads as before: the field isn't sent.
        let plain = serde_json::to_value(body(json!({ "pr": "o/r#1" })).unwrap()).unwrap();
        assert!(plain["targets"][0].get("head").is_none(), "{plain}");
        for bad in ["abc123", "abcdefg", &"a".repeat(41)] {
            let e = body(json!({ "pr": "o/r#1", "head": bad })).err().unwrap();
            assert!(e.contains("hex digits"), "{bad}: {e}");
        }
        let e = body(json!({ "pr": ["o/r#1", "o/r#2"], "head": "abcdef1" })).err().unwrap();
        assert!(e.contains("one pr"), "{e}");
        let e = body(json!({ "session": "ses_1", "head": "abcdef1" })).err().unwrap();
        assert!(e.contains("one pr"), "{e}");
        // Several PRs, one watch: each its own target.
        let many = body(json!({ "pr": ["o/r#1", "o/r#2"] })).unwrap();
        assert_eq!(many.targets.len(), 2);
    }

    #[test]
    fn until_is_merged_unless_said() {
        assert_eq!(until(None), Ok(PrUntil::Merged));
        assert_eq!(until(Some("closed")), Ok(PrUntil::Closed));
        assert_eq!(until(Some("ready")), Ok(PrUntil::Ready));
        assert_eq!(until(Some("checks_failed")), Ok(PrUntil::ChecksFailed));
        assert_eq!(until(Some("dequeued")), Ok(PrUntil::Dequeued));
        assert!(until(Some("green")).is_err());
    }

    fn args(v: Value) -> CreateArgs {
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn an_event_target_goes_in_the_watch() {
        let body = create_body(args(json!({
            "event": "issue.closed",
            "match": { "issue": "#12", "by": "ada" },
            "note": " ship the fix once it's closed ",
            "run": "run_1",
        })))
        .unwrap();
        assert_eq!(body.event.as_deref(), Some("issue.closed"));
        assert_eq!(body.note.as_deref(), Some("ship the fix once it's closed"));
        assert_eq!(body.targets, vec![WatchTarget::Run { id: "run_1".into() }]);
        let wire = serde_json::to_value(&body).unwrap();
        assert_eq!(wire["event"], json!("issue.closed"));
        assert_eq!(wire["match"], json!({ "issue": "#12", "by": "ada" }));
        assert_eq!(wire["note"], json!("ship the fix once it's closed"));
        // Alone, it's enough to watch.
        let alone = create_body(args(json!({ "event": "run.ended" }))).unwrap();
        assert!(alone.targets.is_empty() && alone.matches.is_none() && alone.note.is_none());
        // Without one, the body is what it was.
        let old = serde_json::to_value(create_body(args(json!({ "session": "ses_1" }))).unwrap()).unwrap();
        let keys: Vec<&str> = old.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys, ["expires_in_ms", "session", "session_name", "targets"]);
    }

    /// A standing watch (Arugula #1280) is an event watch alone; every goes
    /// with it, and the daemon's own types fire once.
    #[test]
    fn standing_is_an_event_watch_alone() {
        let body = create_body(args(json!({
            "event": "session.needs_input", "match": { "by": "me" }, "standing": true, "every": "10m", "exclude_self": true,
        })))
        .unwrap();
        assert!(body.standing && body.exclude_self);
        assert_eq!(body.every_ms, Some(10 * 60_000));
        let plain = create_body(args(json!({ "event": "board.closed", "standing": true }))).unwrap();
        assert_eq!((plain.standing, plain.every_ms), (true, None), "the cloud's default gap");
        let err = |v| create_body(args(v)).err().unwrap();
        assert_eq!(err(json!({ "event": "board.closed", "every": "5m" })), "every goes with standing");
        assert!(err(json!({ "run": "run_1", "standing": true })).contains("event watch alone"));
        assert!(err(json!({ "event": "run.ended", "run": "run_1", "standing": true })).contains("event watch alone"));
        assert!(err(json!({ "event": "board.closed", "standing": true, "every": "10s" })).contains("like 5m"));
        let local = args(json!({ "event": "agent.idle", "match": { "pane": "4" }, "standing": true }));
        let on = local_ask_on(&local);
        assert!(local_ask(local, on).unwrap_err().contains("standing is for the cloud's events"));
    }

    fn local_ask_on(a: &CreateArgs) -> On {
        local(a).expect("a daemon's own type")
    }

    #[test]
    fn an_old_control_refusing_standing_says_so() {
        let refused = |said: &str| new_fields(CloudRefused::Said { status: 422, said: said.into(), reason: None });
        let e = refused(
            "Failed to deserialize the JSON body into the target type: unknown field `standing`, expected one of …",
        );
        assert!(e.contains("doesn't keep standing watches"), "{e}");
        assert!(refused("targets: 1 to 10").contains("targets: 1 to 10"));
    }

    #[test]
    fn an_event_target_is_checked_against_the_catalog() {
        let err = |v| create_body(args(v)).err().unwrap();
        assert_eq!(
            err(json!({ "event": "issue.renamed" })),
            "event issue.renamed: no such type; watch types lists them"
        );
        assert_eq!(
            err(json!({ "event": "issue.closed", "match": { "label": "bug" } })),
            "match label: issue.closed matches on issue, project, by"
        );
        assert_eq!(
            err(json!({ "event": "github.push", "match": { "pr": "1" } })),
            "match pr: github.push matches on repo, project, branch, by"
        );
        let release = json!({ "event": "github.release.published", "match": { "repo": "o/r", "tag": "v1.2.0" } });
        assert_eq!(create_body(args(release)).unwrap().event.as_deref(), Some("github.release.published"));
        let merged = json!({ "event": "github.pr.merged", "match": { "repo": "o/r", "outside": true } });
        assert_eq!(create_body(args(merged)).unwrap().event.as_deref(), Some("github.pr.merged"));
        // The chief of staff's "main went red" (#1291): main's own head, not a PR's base.
        let red = json!({ "event": "github.check.failed", "match": { "heads": "main" } });
        assert_eq!(create_body(args(red)).unwrap().event.as_deref(), Some("github.check.failed"));
        // A chief of staff's "my person's sessions" (#1489): `me` is the cloud's to resolve.
        let mine = json!({ "event": "session.needs_input", "match": { "by": "me" } });
        assert_eq!(create_body(args(mine)).unwrap().event.as_deref(), Some("session.needs_input"));
        assert!(
            create_body(args(json!({ "event": "issue.labeled", "match": { "issue": "#3", "label": "bug" } }))).is_ok()
        );
        assert!(err(json!({ "event": "issue.closed", "note": "x".repeat(NOTE_MAX + 1) })).contains("at most 200"));
        assert!(create_body(args(json!({ "event": "issue.closed", "note": "é".repeat(NOTE_MAX) }))).is_ok());
        assert_eq!(create_body(args(json!({ "run": "run_1", "note": "why" }))).unwrap().note.as_deref(), Some("why"));
        let pr = json!({ "pr": "o/r#1", "until": "checks_failed", "note": "squash-merge" });
        assert_eq!(create_body(args(pr)).unwrap().note.as_deref(), Some("squash-merge"));
        assert!(err(json!({ "run": "run_1", "note": "x".repeat(NOTE_MAX + 1) })).contains("at most 200"));
        assert_eq!(err(json!({ "run": "run_1", "match": { "issue": "#1" } })), "match goes with an event");
        assert!(err(json!({})).contains("or event"));
    }

    #[test]
    fn a_type_that_matches_on_project_wants_the_current_one() {
        let wants = |v| wants_project(&create_body(args(v)).unwrap());
        assert!(wants(json!({ "event": "issue.closed", "match": { "issue": "#12" } })));
        assert!(wants(json!({ "event": "run.ended" })));
        assert!(!wants(json!({ "event": "issue.closed", "match": { "issue": "#12", "project": "prj_2" } })));
        assert!(!wants(json!({ "event": "issue.closed", "match": { "issue": "iss_9" } })), "an id is anywhere");
        assert!(!wants(json!({ "event": "run.ended", "match": { "run": "run_1" } })), "an id is anywhere");
        assert!(!wants(json!({ "event": "chat.reply", "match": { "room": "r1" } })), "chat.reply has no project");
        assert!(wants(json!({ "event": "board.lead.lost" })), "every board in the project");
        assert!(wants(json!({ "event": "board.lead.lost", "match": { "board": "brd_1" } })));
        assert!(!wants(json!({ "event": "board.lead.lost", "match": { "project": "prj_2" } })));
        assert!(wants(json!({ "event": "board.wait.changed" })), "every board in the project");
        assert!(wants(json!({ "event": "board.wait.changed", "match": { "board": "brd_1" } })));
        assert!(!wants(json!({ "event": "board.wait.changed", "match": { "project": "prj_2" } })));
        assert!(!wants(json!({ "run": "run_1" })));
        // GitHub's follow every repo its owner reads, unless a zone's (Arugula #1957).
        assert!(!wants(json!({ "event": "github.pr.ready" })), "every linked repo, as before");
        assert!(!wants(json!({ "event": "github.check.failed", "match": { "heads": "main" } })));
        assert!(wants(json!({ "event": "github.pr.ready", "scope": "zone" })), "the zone is this project's");
        assert!(!wants(json!({ "event": "github.pr.ready", "scope": "zone", "match": { "project": "prj_2" } })));
    }

    /// after is a number for events and a cursor for digest, and the watch
    /// tool's one schema says either (#1985): events takes a number written
    /// as text, and digest a number, to say what its cursor looks like.
    #[test]
    fn after_is_read_as_a_number_or_text() {
        let events = |v: Value| serde_json::from_value::<EventsArgs>(v).map(|a| a.after).map_err(|e| e.to_string());
        for (v, after) in [
            (json!({}), 0),
            (json!({ "after": null }), 0),
            (json!({ "after": "" }), 0),
            (json!({ "after": 41 }), 41),
            (json!({ "after": "41" }), 41),
            (json!({ "after": " 7 " }), 7),
        ] {
            assert_eq!(events(v.clone()), Ok(after), "{v}");
        }
        let e = events(json!({ "after": "d1.1200.1796178186767" })).unwrap_err();
        assert!(e.contains("the last read's next_after"), "{e}");
        assert!(events(json!({ "after": -1 })).unwrap_err().contains("a whole number"));
        let digest = |v: Value| serde_json::from_value::<DigestArgs>(v).map(|a| a.after).unwrap();
        assert_eq!(digest(json!({})), None);
        assert_eq!(digest(json!({ "after": "d1.1200.1796178186767" })).as_deref(), Some("d1.1200.1796178186767"));
        assert_eq!(digest(json!({ "after": 41 })).as_deref(), Some("41"));
    }

    #[test]
    fn events_asks_for_a_projects_log_after_a_number() {
        assert_eq!(events_path("prj_1".into(), 0, &[], None, None, None), "/api/daemon/events?project=prj_1&after=0");
        let types = ["issue.closed".to_owned(), "run.ended".to_owned()];
        assert_eq!(
            events_path("prj_1".into(), 41, &types, Some(1000), None, Some("Chief of staff · prj_1")),
            "/api/daemon/events?project=prj_1&after=41&types=issue.closed%2Crun.ended&limit=200"
        );
        // A zone's names its session, which control finds its character by
        // (Arugula #1912).
        assert_eq!(
            events_path("prj_1".into(), 0, &[], None, Some("zone"), Some("Chief of staff · chr_1")),
            "/api/daemon/events?project=prj_1&after=0&scope=zone&session=Chief+of+staff+%C2%B7+chr_1"
        );
        assert_eq!(
            digest_path("prj_1", None, Some("cos"), None, Some("zone")),
            "/api/daemon/digest?project=prj_1&limit=200&scope=zone&session=cos"
        );
        assert_eq!(digest_path("prj_1", None, None, None, None), "/api/daemon/digest?project=prj_1&limit=200");
    }

    fn zone(ids: &[(&str, &str)]) -> Vec<ZoneProject> {
        ids.iter().map(|(id, name)| ZoneProject { id: (*id).into(), name: (*name).into(), live: vec![] }).collect()
    }

    #[test]
    fn a_zones_digest_tags_each_line_with_its_project() {
        let mut d = busy(1, 2);
        d.zone = Some("team:t1".into());
        d.projects = zone(&[("prj_a", "Arugula"), ("prj_b", "Site")]);
        d.told[0].project = Some("prj_b".into());
        d.events[0].project = Some("prj_a".into());
        d.events[1].project = Some("prj_b".into());
        let (text, ..) = digest_text(&d, DIGEST_BYTES_MAX);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "Zone team:t1: 2 projects you're a member of: Arugula, Site.");
        assert!(lines.iter().any(|l| l.starts_with("- [Site] [Chief of staff brd_")), "{text}");
        assert!(
            lines.iter().any(|l| l.starts_with("- [Arugula] github.pr.merged arugula-salad/arugula#500")),
            "{text}"
        );
        assert!(lines.iter().any(|l| l.starts_with("- [Site] github.pr.merged arugula-salad/arugula#501")), "{text}");
    }

    #[test]
    fn a_zone_of_one_project_reads_as_that_projects_digest() {
        // A single-project chief of staff (Arugula #1912): its lines are
        // today's, with only the zone said first.
        let plain = digest_text(&busy(2, 3), DIGEST_BYTES_MAX).0;
        let mut d = busy(2, 3);
        d.zone = Some("team:t1".into());
        d.projects = zone(&[("prj_a", "Arugula")]);
        d.events.iter_mut().for_each(|e| e.project = Some("prj_a".into()));
        d.told.iter_mut().for_each(|t| t.project = Some("prj_a".into()));
        let (text, ..) = digest_text(&d, DIGEST_BYTES_MAX);
        assert_eq!(text, format!("Zone team:t1: 1 project you're a member of, Arugula.\n{plain}"));
    }

    #[test]
    fn a_zones_events_say_their_project_when_there_are_several() {
        let page = |projects| EventsPage {
            events: cloud_page(2, 10, 0, 2).events,
            next_after: 2,
            head: 2,
            zone: Some("account:a1".into()),
            projects,
            ..Default::default()
        };
        let mut two = page(zone(&[("prj_1", "Garden"), ("prj_2", "Shed")]));
        two.events[1].scope.project = Some("prj_2".into());
        let v = events_answer(two, false).unwrap();
        let text = v["summary"].as_str().unwrap();
        assert!(text.starts_with("Zone account:a1: 2 projects you're a member of: Garden, Shed.\n"), "{text}");
        assert_eq!(v["zone"], "account:a1");
        assert_eq!(v["events"][1]["project"], "prj_2");
        assert!(v["events"][1]["summary"].as_str().unwrap().starts_with("[Shed] #2 "), "{v}");
        let v = events_answer(page(zone(&[("prj_1", "Garden")])), false).unwrap();
        assert!(v["events"][0]["summary"].as_str().unwrap().starts_with("#1 "), "one project: no tag, {v}");
        assert!(v["events"][0].get("project").is_none());
    }

    #[test]
    fn a_zones_watch_is_on_a_type_across_projects() {
        let body = |v: Value| create_body(serde_json::from_value(v).unwrap());
        let made = body(json!({ "event": "issue.closed", "standing": true, "scope": "zone" })).unwrap();
        assert_eq!(made.scope.as_deref(), Some("zone"));
        assert!(wants_project(&made), "the zone is the current project's");
        assert_eq!(body(json!({ "event": "issue.closed", "scope": "project" })).unwrap().scope, None);
        assert_eq!(body(json!({ "event": "issue.closed" })).unwrap().scope, None);
        let refused = |v: Value| body(v).err().unwrap();
        assert_eq!(refused(json!({ "pr": "o/r#1", "scope": "zone" })), "scope zone goes with an event");
        assert!(refused(json!({ "event": "issue.closed", "scope": "team" })).starts_with("scope team: "));
        assert!(
            refused(json!({ "event": "issue.closed", "match": { "issue": "#4" }, "scope": "zone" }))
                .starts_with("scope zone: match issue names one thing")
        );
        assert!(refused(json!({ "event": "machine.updated", "scope": "zone" })).contains("isn't matched by project"));
        // A chief of staff's doorbells on GitHub take a zone: its projects' repos (Arugula #1957).
        for (event, m) in [
            ("github.pr.ready", json!({})),
            ("github.check.failed", json!({ "heads": "main" })),
            ("github.branch.green", json!({ "branch": "main" })),
        ] {
            let made = body(json!({ "event": event, "match": m, "standing": true, "scope": "zone" })).unwrap();
            assert_eq!(made.scope.as_deref(), Some("zone"), "{event}");
        }
        // Sent only with a zone, so a control from before takes the rest.
        let plain = serde_json::to_value(body(json!({ "event": "issue.closed" })).unwrap()).unwrap();
        assert!(plain.get("scope").is_none(), "{plain}");
    }

    #[test]
    fn a_control_from_before_zones_says_so_plainly() {
        let old =
            CloudRefused::Said { status: 400, said: "unknown field `scope`, expected one of …".into(), reason: None };
        assert_eq!(
            new_fields(old),
            "Arugula cloud doesn't watch a zone yet: make the watch without scope, for one project"
        );
    }

    #[test]
    fn types_lists_the_catalog_and_what_this_machine_can_watch() {
        let joined = types(Watcher::Machine, true);
        assert_eq!(joined.lines().count(), 2 * events::CATALOG.len(), "{joined}");
        assert!(joined.contains("issue.closed: A native issue was closed. [watchable now]\n  match: issue (the issue, iss_… or its #N in the project); project (the project, prj_…); by (the login of who closed it)"), "{joined}");
        assert!(joined.contains("pane.exited: A pane's process exited. [watchable now, by this machine]"), "{joined}");
        for name in [
            "issue.labeled",
            "draft.answered",
            "machine.updated",
            "github.pr.checks_done",
            "github.push",
            "github.release.published",
        ] {
            assert!(joined.contains(&format!("\n{name}: ")), "{name}: {joined}");
        }
        assert!(joined.contains("outside (true for a fork's PR or a non-member's"), "{joined}");
        let alone = types(Watcher::Machine, false);
        assert!(
            alone.contains(
                "issue.closed: A native issue was closed. [not now: this machine hasn't joined Arugula cloud]"
            ),
            "{alone}"
        );
        // With no account, this machine's own types are still watchable.
        assert!(alone.contains("agent.idle: An agent on this machine finished its turn and waits for a prompt. [watchable now, by this machine]"), "{alone}");
        assert_eq!(alone.matches("watchable now").count(), 5, "{alone}");
    }

    #[test]
    fn target_types_name_each_non_event_target_with_an_example() {
        let text = types_text(true);
        for want in ["\npr: ", "\nsession: ", "\nrun: ", "{room: \"…\", parent: 3, from: \"aaron\"}"] {
            assert!(text.contains(want), "{want}: {text}");
        }
    }

    #[test]
    fn a_local_event_is_this_machines_to_watch_on_a_pane() {
        let a =
            args(json!({ "event": " agent.idle ", "match": { "pane": "%4" }, "note": " ship it ", "expires": "6h" }));
        let on = local(&a).unwrap();
        let ask = local_ask(a, on).unwrap();
        assert_eq!((ask.on, ask.pane, ask.exit), (On::Idle, 4, None));
        assert_eq!(ask.note.as_deref(), Some("ship it"));
        assert_eq!(ask.expires_in_ms, Some(6 * 3_600_000));
        let exited = |m: Value| {
            let a = args(json!({ "event": "pane.exited", "match": m }));
            let on = local(&a).unwrap();
            local_ask(a, on)
        };
        let ask = exited(json!({ "pane": 7, "exit": "3" })).unwrap();
        assert_eq!((ask.on, ask.pane, ask.exit), (On::Exited, 7, Some(3)));
        assert!(exited(json!({ "exit": 0 })).unwrap_err().contains("needs match pane"));
        let output = |m: Value| {
            let a = args(json!({ "event": "pane.output.matched", "match": m }));
            let on = local(&a).unwrap();
            local_ask(a, on)
        };
        let ask = output(json!({ "pane": "%4", "pattern": "ERROR|panic" })).unwrap();
        assert_eq!((ask.on, ask.pattern.as_deref()), (On::Output, Some("ERROR|panic")));
        assert!(output(json!({ "pane": 4 })).unwrap_err().contains("needs match pattern"));
        assert!(
            output(json!({ "pane": 4, "pattern": "x", "exit": 1 })).unwrap_err().contains("matches on pane, pattern")
        );

        assert!(exited(json!({ "pane": "build" })).unwrap_err().starts_with("match pane: a pane's"));
        assert_eq!(
            exited(json!({ "pane": 7, "state": "x" })).unwrap_err(),
            "match state: pane.exited matches on pane, exit"
        );
        // On its own: a cloud target is another watch.
        let both = args(json!({ "event": "agent.idle", "match": { "pane": 4 }, "pr": "a/b#1" }));
        assert!(local_ask(both, On::Idle).unwrap_err().contains("make another watch"));
        // The cloud's types aren't the daemon's.
        assert!(local(&args(json!({ "event": "issue.closed" }))).is_none());
    }

    #[test]
    fn when_is_utc_to_the_minute() {
        assert_eq!(when(0), "1970-01-01T00:00Z");
        assert_eq!(when(1_794_652_920_000), "2026-11-14T10:42Z");
    }

    fn event(seq: u64, blob: usize) -> Value {
        json!({
            "id": format!("evt_{seq}"), "seq": seq, "type": "issue.closed", "v": 1, "source": "arugula",
            "scope": { "team": "team_1", "project": "prj_1" },
            "subject": "iss_90dd", "actor": { "kind": "account", "id": "acc_1", "login": "jdoe" },
            "at_ms": 1_763_500_000_000_i64 + seq as i64, "recorded_ms": 1_763_500_000_015_i64,
            "data": { "issue": "iss_90dd", "state": "closed", "by": "jdoe", "extra": "x".repeat(blob) },
            "key": format!("issue.closed:iss_90dd:{seq}"),
        })
    }

    /// What the cloud serves for `after`: up to `limit` of a log of `n`
    /// events, its `next_after` past the last it looked at.
    fn cloud_page(n: u64, blob: usize, after: u64, limit: u64) -> EventsPage {
        let last = (after + limit).min(n);
        let events = (after + 1..=last).map(|s| serde_json::from_value(event(s, blob)).unwrap()).collect();
        EventsPage { events, next_after: last, head: n, ..Default::default() }
    }

    fn event_bytes(a: &Value) -> usize {
        a["events"].as_array().unwrap().iter().map(|e| e.to_string().len() + 1).sum()
    }

    fn seqs(a: &Value) -> Vec<u64> {
        a["events"].as_array().unwrap().iter().map(|e| e["seq"].as_u64().unwrap()).collect()
    }

    #[test]
    fn events_come_as_lines_under_the_cap_and_page_on_without_a_gap() {
        let mut seen = vec![];
        let (mut after, mut reads) = (0, 0);
        loop {
            let a = events_answer(cloud_page(200, 2000, after, 200), false).unwrap();
            assert!(event_bytes(&a) <= EVENTS_BYTES_MAX, "{}", event_bytes(&a));
            let first = &a["events"][0];
            assert_eq!(first["summary"], format!("#{} issue.closed iss_90dd by jdoe", first["seq"]));
            assert_eq!(first["data"], json!({ "issue": "iss_90dd", "by": "jdoe", "state": "closed" }));
            seen.extend(seqs(&a));
            reads += 1;
            if !a["more"].as_bool().unwrap() {
                break;
            }
            let next = a["next_after"].as_u64().unwrap();
            assert_eq!(next, *seqs(&a).last().unwrap(), "cut: next_after is the last event in");
            assert!(a["summary"].as_str().unwrap().contains(&format!("cut at the size limit: pass next_after {next}")));
            after = next;
        }
        assert!(reads > 1, "200 events with 2 KB payloads don't fit one page");
        assert_eq!(seen, (1..=200).collect::<Vec<u64>>());
    }

    #[test]
    fn a_page_that_fits_keeps_the_clouds_next_after() {
        let mut page = cloud_page(3, 10, 0, 50);
        page.next_after = 9;
        page.head = 9;
        let a = events_answer(page, false).unwrap();
        assert_eq!((a["next_after"].as_u64(), a["more"].as_bool()), (Some(9), Some(false)));
        assert!(!a["summary"].as_str().unwrap().contains("cut"));
    }

    #[test]
    fn named_types_keep_their_whole_payload_under_the_cap() {
        let a = events_answer(cloud_page(200, 2000, 0, 200), true).unwrap();
        assert!(event_bytes(&a) <= EVENTS_BYTES_MAX);
        assert_eq!(a["events"][0]["data"]["extra"].as_str().unwrap().len(), 2000);
        assert!(a["more"].as_bool().unwrap());
        assert_eq!(a["next_after"].as_u64(), seqs(&a).last().copied());
    }

    #[test]
    fn one_event_past_the_cap_still_comes_back_alone() {
        let a = events_answer(cloud_page(5, EVENTS_BYTES_MAX * 2, 0, 50), true).unwrap();
        assert_eq!(seqs(&a), [1]);
        assert_eq!((a["next_after"].as_u64(), a["more"].as_bool()), (Some(1), Some(true)));
    }
}
