//! Agent sessions on a hosted machine (M255, thread = session, Arugula
//! #129): the box's half of `arugula_control_wire::work`'s sessions, as S42
//! (`spikes/s42-thread-sessions`) found they must run.
//!
//! - **Pulled with runs.** A box whose template has session users says it
//!   takes sessions ([`takes`]); each pull's [`AgentSessionWork`]s are kept as
//!   the latest word on each ([`pulled`]). One this box runs that's no
//!   longer listed has ended (a person stopped it): its agent is stopped.
//! - **A user each, at most six; three running** ([`Slots`]). A session
//!   runs as one of the box's session users (`ses1` to `ses6`, the
//!   template's: [`MAX_HELD_SESSIONS_PER_BOX`]), which it keeps for life:
//!   its checkout and its agent's own state (`~/.claude`, the ACP session
//!   a restart loads) live in that user's home. At most
//!   [`MAX_SESSIONS_PER_BOX`] have their agent block open at once. With
//!   every user taken, or three running, a queued session waits, listed,
//!   until one ends or parks. Each pull says how many users it has
//!   (`session_users:N`), and control holds no more there. Runs keep their
//!   one at a time beside them.
//! - **Parked** ([`park`], Arugula #215). A done session control lists as
//!   `park` (idle 30 minutes, `SESSION_PARK_MS`) has its transcript
//!   archived (`hosted.archive`'s path, [`crate::hosted::archive::flush`]),
//!   then its agent block closed and what its user left killed: that frees
//!   the memory, and a running slot. Its build dirs go too (Arugula #1879:
//!   the box's disk is its sessions'). Its user, checkout and `~/.claude`
//!   stay. When control lists prompts for it again (only while it has a
//!   running slot for it), the box opens a block on the same user and
//!   checkout with the agent's session id ([`unpark`]), which loads the
//!   conversation as a restart does, and its next turn names the new
//!   block.
//! - **Its checkout is a clone, not a worktree** ([`checkout`]): the
//!   daemon's user clones the workspace's clone of the session's repo,
//!   moves it to the repo's default branch as GitHub has it now (Arugula
//!   #263: the clone is as old as the box's setup), hands it to the session
//!   user, and everything the daemon does in it
//!   after that (switching to the session's branch, the turn's work) runs
//!   as the session user, never as `user` (who can't get in) or root
//!   (whose git would run the agent's planted repo config). A repo linked
//!   to the project that the box's setup didn't clone is cloned from
//!   GitHub instead, shallow, with a token control mints for that clone
//!   ([`push::clone_linked`], Fleet 6).
//! - **Its agent is an ACP agent block** of kind `claude` (so M185's turn
//!   gate and placeholder key hold), whose agent runs as the session user
//!   (`agent::Config::run_as`): `sudo -n -u sesN -- env -i …`, with nothing
//!   secret on its command line, and not `/mcp`: the daemon's port is
//!   closed to it. Its one MCP server is `mcp::session`'s, two tools for
//!   its project's native issues, on a listener of its own.
//! - **One prompt per turn, with its author** ([`hand`]). The box hands
//!   the block a queued prompt only when no turn is under way, oldest first,
//!   as its author's (the block's transcript says whose). The first also
//!   carries the repo's `CLAUDE.md` and `AGENTS.md` as text: Claude Code's
//!   `settingSources: ["project"]` would load the repo's hooks too.
//! - **Its block is followed, not only what it hands in** ([`step`]). A
//!   turn started in the block itself (someone typed there from the card's
//!   Open, or the agent woke itself) is reported as a turn's start
//!   (`in_block`, with who typed it when the block says, and the start of
//!   what they typed, for the thread's line), and goes to the
//!   same end as the box's own: the finish step, the push, the turn's
//!   report. A question it asks goes out as `needs_input`; one answered in
//!   the block moves it back with no action named. The thread's prompts
//!   wait for it.
//! - **Nothing asks permission** ([`agent_config`]): Claude Code runs in
//!   `bypassPermissions` and Codex in `full-access`, and the block allows
//!   what still asks. Questions (AskUserQuestion, Codex's elicitations)
//!   aren't permissions, and still go to the card.
//! - **At most once.** Before a prompt goes to the block, the ledger
//!   (`<state>/work/sessions/ID.json`, fsynced) says it's handed; after a
//!   restart between the two, the block's own log (its queue and turns)
//!   says whether it got there. A prompt is never handed twice, and one in
//!   the ledger is never handed again, whatever control lists.
//! - **Reported, signed** ([`AgentSessionLedger::push`]): the moves it makes
//!   (`queued`/`done` to `working` with the turn's prompts, to
//!   `needs_input` with what it asks, back, to `done`), a heartbeat every
//!   [`HEARTBEAT`] while a turn is under way with the tool running now, the
//!   agent's errors, and each turn's result (`turnwork`'s: branch, commits,
//!   diffstat, and `pushed`, with the agent's last message as its `reply`,
//!   which control posts in the session's thread). Each is kept in the
//!   ledger before it's sent, and sent in order until control takes it. A
//!   detail stays within what control takes ([`SESSION_DETAIL_MAX`]): the
//!   reply is cut further when the rest needs the room.
//! - **The finish step** ([`finish_turn`], M261): when the workspace's spec
//!   has one (`just check`), it runs after each turn, before the push, as
//!   the session's user in its checkout, with that user's environment
//!   only, for at most its timeout. Its result goes on the turn's report.
//!   When it fails, the agent gets one more turn, within the same
//!   `working`, with its output as a prompt from the finish step; the
//!   push waits for that turn's end, when it runs again. Failing twice, the
//!   session is done, unpushed, and its card says why.
//! - **Pushed** ([`push::push_turn`], M259): a turn that left commits of
//!   its own pushes the session's branch, and only it, from a bundle its
//!   user writes, through a repo of the daemon's own, with a token control
//!   mints for that one push. A push that fails is the session's error,
//!   and the turn says it didn't push; the box tries again on its own
//!   ([`retry`], Arugula #859).
//! - **Its harness** (M264): Claude Code, or Codex when control asks for
//!   it and the box has it ([`has_harness`]); else Claude Code, and the
//!   first report says which ran (`harness`). A Try 3's three sessions are
//!   three sessions here, each in its slot.
//! - **A review** (M264, `@codex review`) is read-only: no finish step and
//!   no push. Its turn's reply is the review, which control posts in its
//!   thread.
//! - **A slot is left clean** ([`clean_slot`]): when a session ends (or
//!   fails), what its pushes left and everything in its user's home go
//!   (its checkout, its agent's config and conversations, dotfiles), and
//!   its user's files in the temporary directories, so the next session in
//!   that slot starts with nothing of it. Its build dirs (cargo's target)
//!   go with it; sccache and the registry stay for the slot's next session
//!   only when that's the same asker's; another asker's session finds an
//!   empty home ([`fresh_home`]).
//! - **People's answers** ([`SessionAction`]: a question's answer, a
//!   permission's approval or denial, cancelling the turn) are done once
//!   each, as the person who asked, and named in the next report.
//! - **Restarts.** The agent doesn't outlive the daemon (a hosted box keeps
//!   no FD store, so its pipes go), and what it left running as its user is
//!   killed ([`resume`]). Its block comes back, starts it again as the same
//!   user, and loads its session: a turn the restart cut off ends there,
//!   and what was queued behind it goes next.

use std::{
    collections::{BTreeMap, BTreeSet},
    io::Write as _,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use arugula_control_wire::work::{
    AgentSessionWork, DEFAULT_MODEL, FINISH_TIMEOUT_S, FinishResult, FinishStep, MAX_SESSIONS_PER_BOX, MODEL_MAX,
    MODELS, REPLY_MAX, Reported, SESSION_DETAIL_MAX, SessionAction, SessionDetail, SessionPrompt, SessionReport,
    TYPED_MAX, WORK_SESSION_REPORT,
};
use arugula_e2e::{
    now_ms,
    project_grant::{INSTRUCT, ProjectGrant, Running},
    session::{Event, Kind, State},
};
use arugula_proto::{BlockType, api::OpenRequest};
use serde_json::{Value, json};
use tracing::{info, warn};

use crate::work::sessions::{
    AgentSessionLedger, DIR, Kept, Parked, Turn, all, block_gone, block_is, good_id, live, path, read,
};
pub(crate) use crate::work::sessions::{slots, takes};
use crate::{
    agent::hosted::AsUser,
    control::REFRESH_WAIT,
    hosted::runs::{self, NO_GRANT, PIN_CAN_CHANGE},
    mux::Api,
    server::App,
};

/// The mux session sessions' blocks open in.
pub const BLOCKS: &str = "sessions";
/// How often a session's block is looked at.
const FOLLOW: Duration = Duration::from_millis(250);
/// How often a turn under way says it's alive, with nothing else to say
/// (the platform marks it unresponsive after `session::QUIET_MS`).
pub const HEARTBEAT: Duration = Duration::from_secs(15);
/// How long a session's block may be missing (a restart restores it)
/// before the session fails.
const BLOCK_GRACE: Duration = Duration::from_secs(30);
/// The most of one of the repo's notes (`CLAUDE.md`) the first prompt
/// carries.
const NOTES_MAX: usize = 32 * 1024;
/// The most a session's checkout waits for its repo's head from GitHub
/// ([`fresh_base`]) before it starts from the box's clone.
const FRESH_MAX: Duration = Duration::from_secs(60);
/// Free space under which a prompt says the disk is low ([`disk_note`]).
const DISK_LOW: u64 = 10 << 30;
/// The most of any one text a report's detail carries: the whole detail is
/// at most 16 KiB.
const TEXT_MAX: usize = 4 * 1024;
/// The most of a tool's title a heartbeat sends, in bytes: control keeps
/// 200 characters (an older control refused a longer one, 0.63.3).
const TOOL_MAX: usize = 196;
/// The most a session's clone of a linked repo no box has may take
/// ([`push::clone_linked`]).
const CLONE_MAX: Duration = Duration::from_secs(300);
/// The most a session's checkout waits for its submodules ([`submodules`]),
/// cloud's `open/` among them, before it goes on without them.
const SUBMODULES_MAX: Duration = Duration::from_secs(300);
/// What a session whose block went away fails with.
pub const BLOCK_GONE: &str = "its agent block is gone";
/// The most of a finish step's output a turn's report carries, and its fix
/// prompt: the last of it.
const FINISH_OUTPUT_MAX: usize = 4 * 1024;
/// Who a finish step's fix prompt is from, in the block's transcript.
pub const FINISH_STEP: &str = "the finish step";

/// How long stopping an agent waits for it to cancel its turn before its
/// block closes anyway.
const CANCEL_MAX: Duration = Duration::from_secs(5);

/// How long a slot's sweep of the shared temporary directories may take
/// ([`fresh_home`]): the slot waits for it, so one that hangs (a user
/// lookup that doesn't answer) is given up on, not waited for forever.
const SWEEP_MAX: Duration = Duration::from_secs(30);

/// The daemon, for what asks with no handle on it
/// ([`turn_allowed`]). Set when the work starts.
pub static APP: std::sync::OnceLock<Arc<App>> = std::sync::OnceLock::new();
/// How far each session's block's turns have been looked at for ones its agent
/// began by itself ([`watch_wakes`]): the block, and that many of its turns.
static WAKES_SEEN: Mutex<BTreeMap<String, (u32, u64)>> = Mutex::new(BTreeMap::new());
/// The latest pull's sessions, by id: `None` before the first.
static LATEST: Mutex<Option<BTreeMap<String, AgentSessionWork>>> = Mutex::new(None);
/// Sessions followed now.
static FOLLOWING: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
/// Sessions with a turn under way: the box is busy.
static BUSY: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
/// One writer at a time for the ledgers.
static LEDGER: Mutex<()> = Mutex::new(());

fn heartbeat_every() -> Duration {
    std::env::var("ARUGULA_SESSION_HEARTBEAT_MS")
        .ok()
        .and_then(|v| v.parse().ok())
        .map_or(HEARTBEAT, Duration::from_millis)
}

/// Whether a session has a turn under way on this box.
pub fn busy() -> bool {
    !BUSY.lock().unwrap_or_else(|e| e.into_inner()).is_empty()
}

/// The session users kept off loopback ([`super::firewall`]): real ones
/// only.
pub fn fenced() -> Vec<String> {
    slots().filter(|s| s.real).map(|s| s.users.into_iter().map(|u| u.user).collect()).unwrap_or_default()
}

/// A session's next report, signed and kept.
pub trait Push {
    /// Sign its next report and keep it, to be sent: a move to `to` (for
    /// [`Kind::State`]; the others stay where it is), naming the actions
    /// done since the last.
    fn push(&mut self, keys: &arugula_e2e::DeviceKeys, me: &str, kind: Kind, to: State, d: SessionDetail);
}

impl Push for AgentSessionLedger {
    fn push(&mut self, keys: &arugula_e2e::DeviceKeys, me: &str, kind: Kind, to: State, mut d: SessionDetail) {
        let from = self.now();
        let to = if kind == Kind::State { to } else { from };
        if kind == Kind::State && !from.daemon_may(to) {
            warn!(session = self.session, %from, %to, "hosted: a session move this box may not make; not reported");
            return;
        }
        d.actions.append(&mut self.unnamed);
        // The model it's on (Arugula #215): when it changed, and on each
        // turn's report.
        if d.model.is_none() && (self.model_now != self.model_said || kind == Kind::Turn) {
            d.model = self.model_now.clone();
        }
        if let Some(m) = &mut d.model {
            cut(m, MODEL_MAX);
            self.model_said = self.model_now.clone();
        }
        for t in [&mut d.question, &mut d.error, &mut d.reason, &mut d.diffstat].into_iter().flatten() {
            cut(t, TEXT_MAX);
        }
        if let Some(t) = &mut d.tool {
            cut(t, TOOL_MAX);
        }
        let detail = fit(&mut d);
        self.n += 1;
        let at = now_ms();
        let ev = Event { session: &self.session, n: self.n, kind, from, to, at, detail: &detail, daemon: me };
        let sig = ev.sign(keys);
        let report = SessionReport {
            session: self.session.clone(),
            n: self.n,
            kind: kind.as_str().into(),
            from: from.as_str().into(),
            to: to.as_str().into(),
            at,
            detail,
            sig,
        };
        self.events.push(Kept { report, answered: false, refused: None });
        self.state = to.as_str().into();
        self.last_at = at;
    }
}

/// `s` cut to `max` bytes, on a character's edge, and marked.
/// `d` as the report's detail, within [`SESSION_DETAIL_MAX`]: a turn's
/// reply (whose quotes and newlines grow in JSON) is cut until it fits,
/// from its start, and left out when even none of it would.
fn fit(d: &mut SessionDetail) -> String {
    loop {
        let detail = serde_json::to_string(&*d).unwrap_or_else(|_| "{}".into());
        let over = detail.len().saturating_sub(SESSION_DETAIL_MAX);
        let Some(r) = d.reply.as_mut().filter(|_| over > 0) else { return detail };
        let keep = r.len().saturating_sub(over + "…".len());
        if keep == 0 {
            d.reply = None;
        } else {
            cut_start(r, keep);
        }
    }
}

/// The agent's last message of a turn, as its report's reply: trimmed,
/// at most [`REPLY_MAX`] bytes, and none when it said nothing. A long one
/// keeps its end, where a summary's caveats are (Arugula #215).
fn reply_of(r: Option<&arugula_proto::api::TurnResult>) -> Option<String> {
    let mut m = r?.message.trim().to_owned();
    if m.is_empty() {
        return None;
    }
    cut_start(&mut m, REPLY_MAX);
    Some(m)
}

/// `s` cut to its last `max` bytes, on a character's edge, and marked at
/// its start.
fn cut_start(s: &mut String, max: usize) {
    if s.len() > max {
        let mut at = s.len() - max;
        while !s.is_char_boundary(at) {
            at += 1;
        }
        *s = format!("…{}", &s[at..]);
    }
}

fn cut(s: &mut String, max: usize) {
    if s.len() > max {
        let mut at = max;
        while !s.is_char_boundary(at) {
            at -= 1;
        }
        s.truncate(at);
        s.push('…');
    }
}

/// Whether `branch` is session `id`'s own (`arugula/<the first 8 hex of
/// its id>-<slug>`, as the platform names it), and a ref git takes as it is.
pub fn good_branch(id: &str, branch: &str) -> bool {
    let Some(short) = id.strip_prefix("ses_").and_then(|h| h.get(..8)) else { return false };
    let Some(rest) = branch.strip_prefix("arugula/").and_then(|r| r.strip_prefix(short)) else { return false };
    let slug = rest.strip_prefix('-').unwrap_or(rest);
    (rest.is_empty() || (rest.starts_with('-') && !slug.is_empty()))
        && slug.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
        && !slug.ends_with('-')
        && branch.len() <= 200
}

/// Make session `l.session`'s ledger, once: `true` only for the call that
/// made it (fsynced).
pub fn claim(dir: &Path, l: &AgentSessionLedger) -> bool {
    match made(dir, l) {
        Ok(made) => made,
        Err(e) => {
            warn!(session = l.session, error = %e, "hosted: can't make a session's ledger; it isn't taken");
            false
        }
    }
}

/// [`claim`], saying why it couldn't write one: `Ok(false)` when it's
/// there already. A ledger it began and couldn't finish (a full disk)
/// goes, so it doesn't stay behind unreadable, the session neither taken
/// nor ever taken again (Arugula #1886).
fn made(dir: &Path, l: &AgentSessionLedger) -> std::io::Result<bool> {
    let Some(p) = path(dir, &l.session) else { return Ok(false) };
    let _held = LEDGER.lock().unwrap_or_else(|e| e.into_inner());
    crate::store::private_dir(&dir.join(super::DIR))?;
    crate::store::private_dir(&dir.join(super::DIR).join(DIR))?;
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let mut f = match o.open(&p) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Ok(false),
        Err(e) => return Err(e),
    };
    let written = (|| -> std::io::Result<()> {
        f.write_all(&serde_json::to_vec_pretty(l).map_err(std::io::Error::other)?)?;
        f.sync_all()?;
        #[cfg(unix)]
        std::fs::File::open(dir.join(super::DIR).join(DIR))?.sync_all()?;
        Ok(())
    })();
    if let Err(e) = written {
        drop(f);
        let _ = std::fs::remove_file(&p);
        return Err(e);
    }
    Ok(true)
}

/// Change session `id`'s ledger with `f`, written and fsynced, if it's
/// there: one writer at a time.
pub fn update<T>(
    dir: &Path,
    id: &str,
    f: impl FnOnce(&mut AgentSessionLedger) -> T,
) -> Option<(AgentSessionLedger, T)> {
    let p = path(dir, id)?;
    let _held = LEDGER.lock().unwrap_or_else(|e| e.into_inner());
    let mut l = match read(dir, id) {
        Ok(Some(l)) => l,
        Ok(None) => return None,
        Err(e) => {
            warn!(session = id, error = %e, "hosted: a session's ledger doesn't read");
            return None;
        }
    };
    let t = f(&mut l);
    // Heartbeats control has taken are of no more use.
    l.events.retain(|k| !(k.answered && k.report.kind == Kind::Heartbeat.as_str()));
    match serde_json::to_vec_pretty(&l)
        .map_err(anyhow::Error::from)
        .and_then(|b| crate::store::write_atomic(&p, &b).map_err(anyhow::Error::from))
    {
        Ok(()) => Some((l, t)),
        Err(e) => {
            warn!(session = id, error = %format!("{e:#}"), "hosted: can't write a session's ledger");
            None
        }
    }
}

/// How many of them run now: not parked, their agent block open or about
/// to be.
fn running(dir: &Path) -> usize {
    let latest = LATEST.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default();
    live(dir).iter().filter(|l| runs_now(l, latest.get(&l.session))).count()
}

/// Whether session `l` takes a running slot, as control counts them: not
/// parked, and not listed to park (`listed`, its latest word). One control
/// parked while this box was paused is still open here until its step
/// parks it, after a take on the same pull would have counted it (Arugula
/// #1886).
fn runs_now(l: &AgentSessionLedger, listed: Option<&AgentSessionWork>) -> bool {
    l.parked.is_none() && !listed.is_some_and(|w| w.park)
}

/// The project's standing grant lets the platform have session `w` start a
/// turn here now: `runs.instruct`, checked against what this box pinned, with
/// every revoke it kept. The grant, when it does.
fn checked(app: &App, w: &AgentSessionWork) -> Result<ProjectGrant, runs::Refused> {
    let grant = w.grant.clone().ok_or(NO_GRANT)?;
    let start = arugula_control_wire::runs::RunStart {
        project: w.project.clone(),
        workspace: w.workspace.clone(),
        run: None,
        cap: INSTRUCT.into(),
        grant: grant.clone(),
        revokes: vec![],
        passkey_log: w.passkey_log.clone(),
    };
    runs::allows(app, &start)?;
    Ok(grant)
}

/// Why a session's next turn doesn't start now ([`allowed`]).
enum NotNow {
    /// The grant doesn't let it, and that's settled: what its report says.
    Refused(String),
    /// This box can't say until a refresh gets through: it waits, and is
    /// asked again.
    Wait,
}

/// [`checked`], before something that starts a turn. What this box pinned of
/// who may sign can be a refresh old (a passkey just added, to sign the grant
/// that's asked about), so one refused for that is asked again after a
/// refresh. Only a refresh that got through settles it: with control out of
/// reach, the session waits rather than failing for good.
async fn allowed(app: &App, w: &AgentSessionWork) -> Result<ProjectGrant, NotNow> {
    let refused = |r: runs::Refused| NotNow::Refused(format!("{}: {}", r.code, r.says));
    match checked(app, w) {
        Err(r) if PIN_CAN_CHANGE.contains(&r.code) => {
            if !app.control.refresh_now(REFRESH_WAIT).await {
                info!(session = w.session, code = r.code, "hosted: a session waits for a refresh to check its grant");
                return Err(NotNow::Wait);
            }
            checked(app, w).map_err(refused)
        }
        r => r.map_err(refused),
    }
}

/// Whether session `id`'s agent may start a turn now
/// (`work::Work::session_turn`), its block asks, just before the prompt goes:
/// `Err` says why not. With no pull answered since this daemon started, or a
/// refresh it can't get, it waits.
pub async fn turn_allowed(id: String) -> Result<(), String> {
    loop {
        if let Some(app) = APP.get() {
            let dir = app.control.state_dir();
            let Ok(Some(l)) = read(dir, &id) else { return Err("this box has no such session".into()) };
            if l.ended.is_some() {
                return Err("the session ended".into());
            }
            if runs::revoke_over(app, l.grant.as_ref(), l.taken_at).is_some() {
                return Err(super::REVOKED.to_owned());
            }
            let pulled = LATEST.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|m| m.get(&id).cloned());
            match pulled {
                Some(Some(w)) => match allowed(app, &w).await {
                    Ok(_) => return Ok(()),
                    Err(NotNow::Refused(why)) => return Err(why),
                    Err(NotNow::Wait) => {}
                },
                Some(None) => return Err("control doesn't list the session".into()),
                None => {}
            }
        }
        tokio::time::sleep(FOLLOW).await;
    }
}

/// A pull's sessions: kept as the latest word on each; the ones this box
/// runs that aren't listed any more are stopped; each keeps the project's
/// grant that checks out, for the revokes that end it; queued ones are taken
/// while there's a slot; and each one it runs is followed.
pub async fn pulled(app: &Arc<App>, sessions: Vec<AgentSessionWork>) {
    let dir = app.control.state_dir().to_owned();
    let listed: BTreeMap<String, AgentSessionWork> = sessions.into_iter().map(|s| (s.session.clone(), s)).collect();
    // The project's grant as listed, first: one that replaced another counts
    // from now, whatever it gives.
    if let Some((w, g)) = listed.values().find_map(|w| w.grant.as_ref().map(|g| (w, g))) {
        runs::notice(app, &w.project, &w.workspace, g, w.passkey_log.as_ref());
    }
    *LATEST.lock().unwrap_or_else(|e| e.into_inner()) = Some(listed.clone());
    for l in live(&dir) {
        let Some(w) = listed.get(&l.session) else {
            end(app, &l.session, "control says it ended").await;
            continue;
        };
        // A revoke over what it holds ends it ([`stop_revoked`]), whatever
        // newer grant is listed by now.
        if w.grant.is_some()
            && w.grant != l.grant
            && runs::revoke_over(app, l.grant.as_ref(), l.taken_at).is_none()
            && let Ok(g) = checked(app, w)
        {
            update(&dir, &l.session, |now| now.grant = Some(g));
        }
    }
    owed_cleanups(app);
    for (id, w) in &listed {
        if w.state == State::Queued.as_str() && matches!(read(&dir, id), Ok(None)) {
            take(app, w).await;
        }
    }
    for l in live(&dir) {
        follow(app, &l.session);
    }
    send_all(app).await;
}

/// Whether a revoke kept here ends session `l` now: at once if it says
/// `running stop`, or there's no turn under way; else when that turn ends,
/// with what it did reported first ([`step`] gives it no fix, and no other
/// turn starts).
fn revoked_now(app: &App, l: &AgentSessionLedger) -> bool {
    let Some(how) = runs::revoke_over(app, l.grant.as_ref(), l.taken_at) else { return false };
    how == Running::Stop || !(l.now() == State::Working && l.turn.as_ref().is_some_and(|t| t.sent))
}

/// End the sessions a revoke kept here takes back, now: each is marked here
/// and its agent stopped in a task of its own, so nothing about control's
/// answers holds it up. As a revoke is kept (relayed, or with a pull); and
/// [`watch`] looks, for the turn that ends later.
pub fn stop_revoked(app: &Arc<App>) {
    for l in live(app.control.state_dir()) {
        if !revoked_now(app, &l) {
            continue;
        }
        info!(session = l.session, "hosted: ending a session: its standing grant was revoked");
        if let Some(l) = mark_failed(app, &l.session, super::REVOKED) {
            let app = app.clone();
            crate::task::spawn(async move { wind_down(&app, &l, false).await });
        }
    }
}

/// While the box runs: every [`FOLLOW`], the sessions a revoke ends and the
/// turns agents began by themselves. It's its own loop, not a session's
/// [`step`], which waits on finish steps, pushes and reports: nothing here
/// waits on control, and what it stops, it stops in a task of its own.
pub fn watch(app: Arc<App>) {
    crate::task::spawn(async move {
        loop {
            stop_revoked(&app);
            watch_wakes(&app).await;
            tokio::time::sleep(FOLLOW).await;
        }
    });
}

/// Whether any of `from..to`, a block's turns, was one its agent began by
/// itself: a turn with no prompt.
fn woke_between(s: &Seen, from: u64, to: u64) -> bool {
    (from..to).any(|n| s.typed_at(n).is_none())
}

/// A turn an agent began by itself (a background task's end woke it) came
/// through no prompt to check, so it's checked here, whatever else the session
/// is doing. What can't be checked as of now counts as refused: no pull since
/// this daemon started, or a grant this box can't check until a refresh. Its
/// agent goes ([`stop_woken`]), and a reply opens it again once a check answers.
async fn watch_wakes(app: &Arc<App>) {
    for l in live(app.control.state_dir()) {
        let Some(block) = l.block else { continue };
        let Some(b) = app.mux.api(|r| Api::Block(block, r)).await.flatten() else { continue };
        let s = seen(&b.state());
        let start = l.turns_seen.unwrap_or(s.turns);
        let from = {
            let seen = WAKES_SEEN.lock().unwrap_or_else(|e| e.into_inner());
            seen.get(&l.session).filter(|(b, _)| *b == block).map_or(start, |(_, n)| *n)
        };
        if woke_between(&s, from, s.turns) {
            let why = match latest(&l.session) {
                None => Err("no_pull: this box hasn't heard from control since it started".to_owned()),
                Some(w) => checked(app, &w).map_err(|r| format!("{}: {}", r.code, r.says)),
            };
            if let Err(why) = why {
                stop_woken(app, &l, block, &b, s.turns, why);
                continue;
            }
        }
        WAKES_SEEN.lock().unwrap_or_else(|e| e.into_inner()).insert(l.session.clone(), (block, s.turns));
    }
}

/// Stop the agent of session `l`, which began a turn by itself that isn't
/// allowed: the ledger says so here, parked with its conversation kept, and
/// the rest goes in a task of its own: its block closed and what its user runs
/// killed first, then its transcript (closing a block sends it) and the report.
fn stop_woken(
    app: &Arc<App>,
    l: &AgentSessionLedger,
    block: u32,
    b: &Arc<dyn crate::block::Block>,
    turns: u64,
    why: String,
) {
    let Some((keys, me, ..)) = me(app) else { return };
    let agent_session = b.state()["session_id"].as_str().map(str::to_owned);
    warn!(session = l.session, why, "hosted: stopping a turn its agent began by itself");
    let done = update(app.control.state_dir(), &l.session, |now| {
        if now.now() == State::NeedsInput {
            now.push(&keys, &me, Kind::State, State::Working, SessionDetail::default());
        }
        if now.now() == State::Working {
            now.push(&keys, &me, Kind::State, State::Done, SessionDetail::default());
        }
        now.turn = None;
        now.turns_seen = Some(turns);
        now.parked = Some(Parked { at: now_ms(), block: Some(block), agent_session });
        now.block = None;
        let to = now.now();
        now.push(&keys, &me, Kind::Error, to, SessionDetail { error: Some(why.clone()), ..Default::default() });
        now.error = Some(why);
    });
    if done.is_none() {
        return;
    }
    BUSY.lock().unwrap_or_else(|e| e.into_inner()).remove(&l.session);
    let (app, l) = (app.clone(), l.clone());
    crate::task::spawn(async move {
        kill_agent(&app, &l, Some(block)).await;
        block_gone(block);
        send(&app, &l.session).await;
    });
}

/// Close `block` and kill what `l`'s user runs, at once: neither waits for the
/// other, or for the agent.
async fn kill_agent(app: &App, l: &AgentSessionLedger, block: Option<u32>) {
    let close = async {
        if let Some(block) = block {
            app.mux.api(|r| Api::Close(block, r)).await;
        }
    };
    let kill = async {
        if slots().is_some_and(|s| s.real) {
            super::kill_user(&l.user.user).await;
        }
    };
    tokio::join!(close, kill);
    // A block's agent that went down first may have started again.
    if slots().is_some_and(|s| s.real) {
        super::kill_user(&l.user.user).await;
    }
}

/// After a restart: follow every session this box runs, and send what's
/// unsent.
pub async fn resume(app: &Arc<App>) {
    let dir = app.control.state_dir().to_owned();
    // Its blocks' turns are their sessions' from the start, before a
    // restored block sends what it had queued. One that ended is asked too,
    // and refused.
    for l in all(&dir).into_iter().filter(|l| l.ended.is_none() || l.cleanup_owed) {
        if let Some(b) = l.block {
            block_is(b, &l.session);
        }
    }
    // What a session that ended left, when the daemon stopped before it had
    // all gone: its agent, a block the restart brought back, what its user
    // runs, its slot's files.
    for l in all(&dir).into_iter().filter(|l| l.ended.is_some() && l.cleanup_owed) {
        info!(session = l.session, "hosted: finishing what an ended session left");
        if let Some(b) = l.parked.as_ref().and_then(|p| p.block) {
            app.mux.api(|r| Api::Close(b, r)).await;
        }
        clean_up(app, &l, false).await;
    }
    let real = slots().is_some_and(|s| s.real);
    for l in live(&dir) {
        // Parked as the daemon stopped: the block it was closing, should
        // the restart have brought it back, goes.
        if let Some(b) = l.parked.as_ref().and_then(|p| p.block)
            && app.mux.api(|r| Api::Block(b, r)).await.flatten().is_some()
        {
            app.mux.api(|r| Api::Close(b, r)).await;
        }
        info!(session = l.session, "hosted: following a session from before the restart");
        // A restart stops only the daemon (M258's `KillMode=process`): what
        // the agent started (a build, a server) would run on as its user,
        // unwatched. Killed: the block starts its agent again, and a turn
        // the restart cut off ends there.
        if real {
            super::kill_user(&l.user.user).await;
        }
        follow(app, &l.session);
    }
    send_all(app).await;
}

/// Who this machine is: its keys and device id.
fn me(app: &App) -> Option<(Arc<arugula_e2e::DeviceKeys>, String, String, String)> {
    super::me(app)
}

/// Whether this box runs agent `h` for sessions (M264): Claude Code
/// always; another when `ARUGULA_HOSTED_SESSION_HARNESSES` (a comma list)
/// names it, or, without that, Codex when its adapter and `codex` are
/// installed for the daemon's user.
pub fn has_harness(h: &str) -> bool {
    if h == "claude" {
        return true;
    }
    if let Ok(list) = std::env::var("ARUGULA_HOSTED_SESSION_HARNESSES") {
        return list.split(',').any(|x| x.trim() == h);
    }
    if h != "codex" {
        return false;
    }
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else { return false };
    let Some(a) = crate::agent::adapters::of(crate::agent::defs::Kind::Codex) else { return false };
    let path = std::env::var_os("PATH").unwrap_or_default();
    crate::agent::adapters::status(a, &home, &[]).ok()
        && (home.join(".local/bin/codex").is_file()
            || std::env::split_paths(&path).filter(|d| !d.as_os_str().is_empty()).any(|d| d.join("codex").is_file()))
}

/// The agent session `w` runs on here: the one asked for when the box
/// has it, else Claude Code (`None`).
fn harness_for(w: &AgentSessionWork) -> Option<String> {
    w.harness.clone().filter(|h| h != "claude" && has_harness(h))
}

/// The model session `w`'s block opens with, on `harness` (`None`: Claude
/// Code), Arugula #215: the one control asked for, else the strongest,
/// said outright ([`DEFAULT_MODEL`]), since the adapter's own `default`
/// depends on the account. Codex picks its own: Claude's words aren't its
/// models.
fn model_for(w: &AgentSessionWork, harness: Option<&str>) -> Option<String> {
    if harness.is_some_and(|h| h != "claude") {
        return None;
    }
    let asked = w.model.as_deref().map(str::trim).filter(|m| MODELS.contains(m));
    Some(asked.unwrap_or(DEFAULT_MODEL).to_owned())
}

/// A free slot: a session user no session this box runs holds.
fn free_slot(dir: &Path) -> Option<(AsUser, bool)> {
    let slots = slots()?;
    Some((free_user(&slots.users, &all(dir))?.clone(), slots.real))
}

/// The first of `users` no session in `sessions` holds: none that hasn't
/// ended, nor one whose cleanup is still owed (what it left goes first).
/// One whose cleanup is owed is passed over for the next, not waited on:
/// as the first free user, it held up every take on the box (Arugula
/// #1886).
fn free_user<'a>(users: &'a [AsUser], sessions: &[AgentSessionLedger]) -> Option<&'a AsUser> {
    users.iter().find(|u| !sessions.iter().any(|l| l.user.user == u.user && (l.ended.is_none() || l.cleanup_owed)))
}

/// Queued sessions this box was listed and is leaving for now, said once
/// each in its log: control saw room for them, so why they wait is said
/// here (Arugula #1886).
static WAITS: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

fn waits(session: &str, why: &str) {
    if WAITS.lock().unwrap_or_else(|e| e.into_inner()).insert(session.to_owned()) {
        info!(session, why, "hosted: a queued session waits here");
    }
}

/// Take queued session `w` if there's a slot: its ledger, its checkout,
/// its block, then its first turn. One that can't be set up fails, saying
/// why.
async fn take(app: &Arc<App>, w: &AgentSessionWork) {
    let dir = app.control.state_dir().to_owned();
    let Some((keys, me, project, workspace)) = me(app) else { return };
    if !good_id(&w.session) {
        warn!(session = w.session, "hosted: control sent a session that isn't a session's id");
        return;
    }
    if w.project != project || w.workspace != workspace {
        warn!(session = w.session, "hosted: control sent another workspace's session");
        return;
    }
    if w.prompts.is_empty() {
        return;
    }
    let Some((user, real)) = free_slot(&dir) else {
        // Every slot is taken: it waits, listed, until one ends.
        return waits(&w.session, "every session user is held, or its last session's cleanup is owed");
    };
    if running(&dir) >= MAX_SESSIONS_PER_BOX {
        // Three run: it waits, listed, until one ends or parks.
        return waits(&w.session, "three sessions run here");
    }
    let dest = Path::new(&user.home).join("work").join(&w.session).display().to_string();
    let mut l = AgentSessionLedger {
        session: w.session.clone(),
        project: w.project.clone(),
        workspace: w.workspace.clone(),
        asker: w.asker.clone(),
        repo: w.repo.clone(),
        branch: w.branch.clone(),
        user,
        checkout: dest,
        block: None,
        taken_at: now_ms(),
        grant: None,
        cleanup_owed: false,
        n: w.n,
        state: State::Queued.as_str().into(),
        ended: None,
        handed: vec![],
        turn: None,
        notes: None,
        acted: vec![],
        unnamed: vec![],
        error: None,
        last_at: 0,
        events: vec![],
        pushed_head: None,
        turns_seen: Some(0),
        harness: harness_for(w),
        review: w.review,
        model: None,
        model_now: None,
        model_said: None,
        parked: None,
        reopened: false,
    };
    l.model = model_for(w, l.harness.as_deref());
    if let Some(h) = w.harness.as_deref().filter(|h| *h != "claude" && l.harness.is_none()) {
        info!(session = l.session, harness = h, "hosted: this box hasn't that agent; the session runs on Claude Code");
    }
    let fail = |mut l: AgentSessionLedger, why: String| {
        info!(session = l.session, why, "hosted: a session can't start here");
        l.push(
            &keys,
            &me,
            Kind::State,
            State::Failed,
            SessionDetail { reason: Some(why.clone()), ..Default::default() },
        );
        l.ended = Some(why);
        let kept = match made(&dir, &l) {
            Ok(true) => true,
            Ok(false) => update(&dir, &l.session, |now| *now = l.clone()).is_some(),
            Err(_) => false,
        };
        if !kept {
            tell_unkept(app, &l);
        }
    };
    match allowed(app, w).await {
        Ok(g) => l.grant = Some(g),
        Err(NotNow::Refused(why)) => return fail(l, why),
        // Still queued: it's asked again on the next pull.
        Err(NotNow::Wait) => return,
    }
    if !good_branch(&w.session, &w.branch) {
        return fail(l, format!("its branch isn't the session's own: {}", super::printable(&w.branch)));
    }
    if real
        && let Err(super::Refused(_, why)) =
            super::firewall(&dir, &super::fenced(super::run_as().ok().flatten().as_ref()))
    {
        return fail(l, why);
    }
    match made(&dir, &l) {
        Ok(true) => {}
        Ok(false) => return,
        // Said, not left queued for control to give up on (Arugula #1886).
        Err(e) => return fail(l, ledger_why(&e)),
    }
    info!(session = l.session, user = l.user.user, "hosted: took a session");
    // A repo the box's setup didn't clone is one linked to the project:
    // cloned for the session (Fleet 6).
    let src = match l.repo.as_deref() {
        Some(repo) => clone_of(&dir, repo).map_or(Source::Linked, Source::Box),
        None => Source::Empty,
    };
    if real {
        super::kill_user(&l.user.user).await;
    }
    // The slot's home as its last session left it, but nothing of another
    // asker's: their build caches go too.
    let keep = same_asker(&dir, &l.user.user, &l.session, &l.asker);
    if let Err(why) = fresh_home(&l.user, keep).await {
        return fail(l, format!("its slot: {why}"));
    }
    match checkout(app, &dir, &l, src, real).await {
        Ok(notes) => l.notes = notes,
        Err(why) => return fail(l, format!("its checkout: {why}")),
    }
    let block = match open_block(app, &l, None).await {
        Ok(b) => b,
        Err(why) => return fail(l, format!("its agent block: {why}")),
    };
    l.block = Some(block);
    block_is(block, &l.session);
    let notes = l.notes.clone();
    if update(&dir, &l.session, |now| {
        now.block = Some(block);
        now.notes = notes;
    })
    .is_none()
    {
        return;
    }
    follow(app, &l.session);
}

/// Why a session's ledger couldn't be made, for its failure.
fn ledger_why(e: &std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::StorageFull {
        format!("this box's disk is full: {e}")
    } else {
        format!("its ledger: {e}")
    }
}

/// Send `l`'s last report (its failure) to control as it is, when no
/// ledger could keep it to send (a full disk). Tried once; a pull that
/// lists the session again tries again.
fn tell_unkept(app: &Arc<App>, l: &AgentSessionLedger) {
    let Some(r) = l.events.last().map(|k| k.report.clone()) else { return };
    let app = app.clone();
    let id = l.session.clone();
    crate::task::spawn(async move {
        let got: anyhow::Result<Reported> = app.control.post_signed(WORK_SESSION_REPORT, &r).await;
        match got {
            Ok(Reported::Taken | Reported::Already) => {
                info!(session = id, "hosted: said why a session can't start here")
            }
            Ok(Reported::Refused { why, .. }) => {
                warn!(session = id, %why, "hosted: control refused why a session can't start here")
            }
            Err(e) => {
                info!(session = id, error = %format!("{e:#}"), "hosted: why a session can't start here didn't get through")
            }
        }
    });
}

/// The workspace's clone of `repo` (`owner/name`), as its setup made it.
fn clone_of(dir: &Path, repo: &str) -> Option<PathBuf> {
    let want = repo.trim().trim_end_matches(".git").to_ascii_lowercase();
    crate::hosted::clones(dir)
        .into_iter()
        .find(|(url, _)| {
            let url = url.trim_end_matches('/').trim_end_matches(".git").to_ascii_lowercase();
            url.ends_with(&format!("/{want}")) || url.ends_with(&format!(":{want}"))
        })
        .map(|(_, dir)| dir)
        .filter(|d| d.join(".git").exists())
}

/// Where a session's checkout comes from ([`checkout`]).
enum Source {
    /// The workspace's clone of its repo, as its setup made it.
    Box(PathBuf),
    /// Its repo on GitHub, shallow: linked to the project, and no box's
    /// setup cloned it.
    Linked,
    /// Nothing: the session works in no repo.
    Empty,
}

/// Run `argv` as `u` ([`AsUser::wrap`]): its output, or what it said.
async fn as_user(u: &AsUser, argv: &[&str]) -> Result<String, String> {
    let argv: Vec<String> = argv.iter().map(|s| (*s).to_owned()).collect();
    let out = u
        .command(&[], &argv)
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|e| format!("can't run {} as {}: {e}", argv[0], u.user))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().chars().take(400).collect())
    }
}

/// Run `argv` as this daemon's user, as root through sudo when `root`.
async fn here(argv: &[&str], root: bool) -> Result<String, String> {
    let mut c = if root {
        let mut c = tokio::process::Command::new("sudo");
        c.arg("-n").args(argv);
        c
    } else {
        let mut c = tokio::process::Command::new(argv[0]);
        c.args(&argv[1..]);
        c
    };
    crate::agent::hosted::unprotect_oom(&mut c);
    let out = c
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|e| format!("can't run {}: {e}", argv[0]))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(format!(
            "{}: {}",
            argv.join(" "),
            String::from_utf8_lossy(&out.stderr).trim().chars().take(400).collect::<String>()
        ))
    }
}

/// The session's checkout, `~sesN/work/ID`: a clone of `src` (the
/// workspace's clone; its repo on GitHub, shallow, for a linked repo the
/// box has none of; an empty repo with none) made by this daemon's user
/// in a staging directory, its origin the workspace clone's, handed to the
/// session user (`chown`, then moved into its home), and switched to the
/// session's branch as the session user. Never a `git worktree`: its
/// metadata would stay in the workspace's clone, which the session user
/// can't write. The repo's `CLAUDE.md` and `AGENTS.md`, read before it's
/// handed over, are the first prompt's notes.
///
/// Its branch starts from the repo's default branch as GitHub has it now
/// ([`fresh_base`], Arugula #263), not as the workspace's clone had it at
/// setup, which is a box's age behind: sessions cut from it built on code
/// from before the last waves merged. When that fetch fails, it starts
/// from the clone, and the first prompt says so ([`stale_note`]).
async fn checkout(
    app: &App,
    dir: &Path,
    l: &AgentSessionLedger,
    src: Source,
    real: bool,
) -> Result<Option<String>, String> {
    let stage = dir.join(super::DIR).join(DIR).join(format!("{}.stage", l.session));
    let dest = PathBuf::from(&l.checkout);
    let s = stage.display().to_string();
    let _ = std::fs::remove_dir_all(&stage);
    let mut stale = None;
    match src {
        Source::Box(src) => {
            let from = src.display().to_string();
            here(&["git", "clone", "-q", "--no-hardlinks", "--", &from, &s], false).await?;
            // Its origin is the workspace clone's (no credentials in it).
            if let Ok(url) = here(&["git", "-C", &from, "remote", "get-url", "origin"], false).await {
                here(&["git", "-C", &s, "remote", "set-url", "origin", url.trim()], false).await?;
            }
            if let Some(repo) = l.repo.as_deref() {
                let fresh = tokio::time::timeout(FRESH_MAX, fresh_base(&s, repo))
                    .await
                    .unwrap_or_else(|_| Err(format!("it took over {} s", FRESH_MAX.as_secs())));
                match fresh {
                    Ok(branch) => {
                        info!(session = l.session, repo, branch, "hosted: a session starts from its repo's head")
                    }
                    Err(why) => {
                        warn!(session = l.session, repo, error = why, "hosted: a session starts from the box's clone");
                        stale = Some(stale_note(repo, &why));
                    }
                }
            }
        }
        // GitHub's head now: no fresh base to fetch.
        Source::Linked => tokio::time::timeout(CLONE_MAX, push::clone_linked(app, l, &stage))
            .await
            .unwrap_or_else(|_| Err(format!("it took over {} s", CLONE_MAX.as_secs())))
            .map_err(|why| {
                let repo = l.repo.as_deref().unwrap_or_default();
                format!("no box's setup cloned {repo}, and cloning it failed: {why}")
            })?,
        Source::Empty => here(&["git", "init", "-q", &s], false).await.map(|_| ())?,
    }
    // Arugula #1879: a repo whose build needs its submodules (cloud's
    // `open/`) can't build without them.
    if stage.join(".gitmodules").is_file() {
        let got = tokio::time::timeout(SUBMODULES_MAX, submodules(&s))
            .await
            .unwrap_or_else(|_| Err(format!("it took over {} s", SUBMODULES_MAX.as_secs())));
        if let Err(why) = got {
            warn!(session = l.session, error = why, "hosted: a session's checkout has no submodules");
            stale = Some(stale.unwrap_or_default() + &submodules_note(&why));
        }
    }
    let notes = match (notes(&stage), stale) {
        (Some(n), Some(s)) => Some(format!("{s}{n}")),
        (n, s) => n.or(s),
    };
    let work = Path::new(&l.user.home).join("work");
    let w = work.display().to_string();
    let d = dest.display().to_string();
    let owner = format!("{u}:{u}", u = l.user.user);
    if real {
        here(&["mkdir", "-p", "--", &w], true).await?;
        here(&["chown", &owner, "--", &w], true).await?;
        here(&["chmod", "0700", "--", &w], true).await?;
        here(&["chown", "-R", &owner, "--", &s], true).await?;
        here(&["rm", "-rf", "--", &d], true).await?;
        here(&["mv", "--", &s, &d], true).await?;
    } else {
        std::fs::create_dir_all(&work).map_err(|e| format!("{w}: {e}"))?;
        let _ = std::fs::remove_dir_all(&dest);
        std::fs::rename(&stage, &dest).map_err(|e| format!("{d}: {e}"))?;
    }
    // From here on, its own user's.
    as_user(&l.user, &["git", "-C", &d, "config", "user.name", "Arugula session"]).await?;
    let email = format!("{}@sessions.arugula.invalid", l.session);
    as_user(&l.user, &["git", "-C", &d, "config", "user.email", &email]).await?;
    as_user(&l.user, &["git", "-C", &d, "switch", "-q", "-c", &l.branch]).await?;
    Ok(notes)
}

/// Fetch the staging clone `stage`'s submodules at the commits it pins,
/// one commit deep, by this daemon's user before the clone is handed over,
/// with no credentials (and git's own rule that a submodule never comes
/// over `file` or `ext`): a public one (cloud's `open/`) comes, a private
/// one fails, and the checkout goes on without them ([`submodules_note`]).
async fn submodules(stage: &str) -> Result<(), String> {
    here(&["git", "-C", stage, "submodule", "update", "-q", "--init", "--recursive", "--depth", "1"], false)
        .await
        .map(|_| ())
}

/// What the first prompt says when the checkout's submodules didn't come.
fn submodules_note(why: &str) -> String {
    format!(
        "\n\n---\nThis checkout's submodules couldn't be fetched ({why}), so what builds from them won't. Say so \
         in your answer if the work needs them."
    )
}

/// Move the staging clone `stage` to `repo`'s default branch as it is on
/// GitHub now ([`push::remote_for`]: where its pushes go): fetched there
/// by this daemon's user, before the clone is handed over (nothing in it
/// is the agent's yet), into `origin/<default>`, which `origin/HEAD`
/// names (a push counts the session's commits from it), and checked out
/// as the local default branch the session's branch is cut from. With no
/// credentials: a private repo's fetch fails, and the clone stays as the
/// box's setup made it. The default branch's name.
async fn fresh_base(stage: &str, repo: &str) -> Result<String, String> {
    let remote =
        push::remote_for(repo).ok_or_else(|| format!("{} isn't a GitHub repo's name", super::printable(repo)))?;
    let heads = here(&["git", "ls-remote", "--symref", &remote, "HEAD"], false).await?;
    let branch = default_branch_of(&heads).ok_or("GitHub named no default branch")?;
    let tracking = format!("refs/remotes/origin/{branch}");
    let spec = format!("+refs/heads/{branch}:{tracking}");
    here(&["git", "-C", stage, "fetch", "-q", "--no-tags", &remote, &spec], false).await?;
    here(&["git", "-C", stage, "symbolic-ref", "refs/remotes/origin/HEAD", &tracking], false).await?;
    here(&["git", "-C", stage, "checkout", "-q", "-B", &branch, &tracking], false).await?;
    Ok(branch)
}

/// The default branch `git ls-remote --symref URL HEAD` names (`ref:
/// refs/heads/main\tHEAD`), if it's a plain branch name.
pub fn default_branch_of(listing: &str) -> Option<String> {
    let line = listing.lines().find_map(|l| l.strip_prefix("ref: "))?;
    let (target, name) = line.split_once('\t')?;
    let branch = target.strip_prefix("refs/heads/")?;
    let plain = !branch.is_empty()
        && !branch.starts_with(['-', '.', '/'])
        && !branch.contains("..")
        && branch.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_./".contains(&b));
    (name.trim() == "HEAD" && plain).then(|| branch.to_owned())
}

/// What the first prompt says when its checkout couldn't start from the
/// repo's head ([`fresh_base`]).
pub fn stale_note(repo: &str, why: &str) -> String {
    let mut why = why.to_owned();
    cut(&mut why, 300);
    format!(
        "\n\n---\nThis checkout is the box's clone of {repo} as its setup made it: fetching the default branch's \
         head from GitHub failed ({why}), so your branch may start behind it. Say so in your answer if the base \
         matters to the work."
    )
}

/// What a prompt says when the disk the session's checkout is on is low:
/// `free` and `total` bytes. A Rust target is 8 to 40 GB, and the box's
/// sessions share its disk (Arugula #263).
pub fn disk_note(free: u64, total: u64) -> Option<String> {
    const GIB: u64 = 1 << 30;
    (free < DISK_LOW).then(|| {
        format!(
            "\n\n---\nThe box's disk is low: {:.1} GiB free of {:.0} GiB, shared with its other sessions. Remove what \
             you don't need of your own (a Rust target's `incremental` directories first) before a big build, and \
             say in your answer if a build ran out of space.",
            free as f64 / GIB as f64,
            total as f64 / GIB as f64
        )
    })
}

/// [`disk_note`] for the disk `path` is on, on a box with the template's
/// session users (a test's host disk is nobody's business).
#[cfg(unix)]
fn disk_now(path: &str) -> Option<String> {
    if !slots().is_some_and(|s| s.real) {
        return None;
    }
    let s = nix::sys::statvfs::statvfs(path).ok()?;
    let frag = s.fragment_size() as u64;
    disk_note(s.blocks_available() as u64 * frag, s.blocks() as u64 * frag)
}

#[cfg(not(unix))]
fn disk_now(_: &str) -> Option<String> {
    None
}

/// The repo's `CLAUDE.md` and `AGENTS.md` (at its top), as the first
/// prompt's text.
fn notes(repo: &Path) -> Option<String> {
    let mut out = String::new();
    for name in ["CLAUDE.md", "AGENTS.md"] {
        let Ok(mut text) = std::fs::read_to_string(repo.join(name)) else { continue };
        if text.trim().is_empty() {
            continue;
        }
        cut(&mut text, NOTES_MAX);
        out.push_str(&format!("\n\nThe repository's {name}, as text:\n\n{}", text.trim_end()));
    }
    (!out.is_empty()).then(|| {
        format!(
            "\n\n---\nWhat the repository says about working in it (only as text: its settings and hooks aren't \
             loaded).{out}"
        )
    })
}

/// The agent a session's block runs: Claude Code in `bypassPermissions` on
/// its model, or Codex, when it runs on it (M264), in `full-access`, unless a test
/// names a command (`ARUGULA_HOSTED_SESSION_AGENT`), which still runs as
/// that kind, under M185's gate.
fn agent_config(l: &AgentSessionLedger) -> Value {
    let agent = l.harness.as_deref().unwrap_or("claude");
    let mut c = json!({
        "agent": agent,
        "cwd": l.checkout,
        "title": format!("session {}", l.session),
        "run_as": l.user,
        // Nothing asks before it runs (aru-115: the box, as its own user
        // behind the firewall, is the blast radius); a question still
        // does (an elicitation), and goes to the card. What still asks in
        // this mode the block allows itself (`agent`'s permissions). Each
        // agent has its own word for the mode: codex-acp's is
        // `full-access`, which a review runs in too, since what keeps a
        // review read-only is that its box pushes nothing for it.
        "permission_mode": mode_of(agent),
    });
    // Its model (Arugula #215), which the block switches to as the session
    // opens, before the mode.
    if let Some(m) = &l.model {
        c["model"] = json!(m);
    }
    if let Some(cmd) = std::env::var("ARUGULA_HOSTED_SESSION_AGENT").ok().filter(|c| !c.trim().is_empty()) {
        c["command"] = json!(crate::agent::defs::split_command(&cmd));
    }
    c
}

/// The permission mode in which agent `agent` asks nothing (aru-115).
fn mode_of(agent: &str) -> &'static str {
    match agent {
        "codex" => "full-access",
        _ => "bypassPermissions",
    }
}

/// Open session `l`'s agent block: a new conversation, or with
/// `agent_session`, the one it had (a parked session's), loaded.
async fn open_block(app: &App, l: &AgentSessionLedger, agent_session: Option<&str>) -> Result<u32, String> {
    let mut config = agent_config(l);
    if let Some(sid) = agent_session {
        config["session_id"] = json!(sid);
    }
    let req =
        OpenRequest { kind: BlockType::Agent, config, session: Some(BLOCKS.into()), local: true, ..Default::default() };
    match app.mux.api(|r| Api::Open(req, None, r)).await {
        Some(Ok(b)) => Ok(b),
        Some(Err(e)) => Err(e),
        None => Err("the daemon is stopping".into()),
    }
}

/// Follow session `id` (once: a second call while it's followed does
/// nothing) until it ends.
fn follow(app: &Arc<App>, id: &str) {
    if !FOLLOWING.lock().unwrap_or_else(|e| e.into_inner()).insert(id.to_owned()) {
        return;
    }
    let app = app.clone();
    let id = id.to_owned();
    crate::task::spawn(async move {
        let mut missing: Option<std::time::Instant> = None;
        while step(&app, &id, &mut missing).await {
            tokio::time::sleep(FOLLOW).await;
        }
        BUSY.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
        FOLLOWING.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
        send(&app, &id).await;
    });
}

/// The latest pull's word on session `id`: `None` when it wasn't listed,
/// or before the first pull.
fn latest(id: &str) -> Option<AgentSessionWork> {
    LATEST.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(id).cloned())
}

/// What the block's state says of its turn.
struct Seen {
    status: String,
    turns: u64,
    queued: usize,
    /// An open permission request or question: kind, id, what it asks,
    /// and a permission's options.
    open: Option<(&'static str, String, String, Vec<String>)>,
    tool: Option<String>,
    error: Option<String>,
    /// The model its agent is on, in words (Arugula #215).
    model: Option<String>,
    /// Whose each turn's prompt was, oldest first, of the last few
    /// (`None`: the block's owner's, or the agent's own).
    by: Vec<Option<String>>,
    /// Each of those turns' prompt, as far as the block keeps it (`None`:
    /// the agent woke itself).
    prompt: Vec<Option<String>>,
    /// The first prompt waiting in the block's queue.
    next: Option<String>,
}

impl Seen {
    /// Whose the block's turn number `n` (from 0) was, if it says.
    fn by_at(&self, n: u64) -> Option<String> {
        let from = self.turns.saturating_sub(self.by.len() as u64);
        n.checked_sub(from).and_then(|i| self.by.get(i as usize).cloned().flatten())
    }

    /// What was typed for the block's turn number `n` (from 0), or for the
    /// next when it hasn't started (its prompt is still queued): at most
    /// [`TYPED_MAX`] characters, and none for a turn the agent woke for.
    fn typed_at(&self, n: u64) -> Option<String> {
        let from = self.turns.saturating_sub(self.prompt.len() as u64);
        let p = match n.checked_sub(from) {
            Some(i) if n < self.turns => self.prompt.get(i as usize).cloned().flatten(),
            _ if n == self.turns => self.next.clone(),
            _ => None,
        }?;
        let p = p.trim();
        (!p.is_empty()).then(|| p.chars().take(TYPED_MAX).collect())
    }
}

fn seen(s: &Value) -> Seen {
    let perm = s["pending"].as_array().and_then(|p| p.first()).map(|p| {
        let options = p["options"].as_array().into_iter().flatten().filter_map(|o| o["id"].as_str()).map(str::to_owned);
        (
            "permission",
            p["id"].as_str().unwrap_or_default().to_owned(),
            p["title"].as_str().unwrap_or("a permission").to_owned(),
            options.collect(),
        )
    });
    let ask = || {
        s["asks"].as_array().into_iter().flatten().find(|a| a["accepted"] != true).map(|a| {
            let q = a["questions"][0]["question"].as_str().or(a["message"].as_str()).unwrap_or("a question");
            ("question", a["id"].as_str().unwrap_or_default().to_owned(), q.to_owned(), choices(a))
        })
    };
    Seen {
        status: s["status"].as_str().unwrap_or_default().to_owned(),
        turns: s["turns"].as_u64().unwrap_or(0),
        queued: s["queued"].as_array().map_or(0, Vec::len),
        open: perm.or_else(ask),
        tool: s["current_tool"]["title"].as_str().map(str::to_owned),
        error: s["error"].as_str().map(str::to_owned),
        model: s["model_name"].as_str().map(str::to_owned),
        // `recent_turns` is newest first.
        by: s["recent_turns"]
            .as_array()
            .map(|t| t.iter().rev().map(|t| t["by"].as_str().map(str::to_owned)).collect())
            .unwrap_or_default(),
        prompt: s["recent_turns"]
            .as_array()
            .map(|t| {
                let typed = |t: &Value| t["prompt"].as_str().filter(|p| *p != crate::agent::WOKEN).map(str::to_owned);
                t.iter().rev().map(typed).collect()
            })
            .unwrap_or_default(),
        next: s["queued"][0].as_str().map(str::to_owned),
    }
}

/// A question's choices, by their labels, for the card's buttons (Arugula
/// #214): only for one question that takes one answer, which a label
/// answers whole (`question_0`). Anything else is answered in words.
fn choices(ask: &Value) -> Vec<String> {
    let qs = ask["questions"].as_array().map_or(&[][..], Vec::as_slice);
    let [q] = qs else { return vec![] };
    if q["multiSelect"] == true {
        return vec![];
    }
    let labels = q["options"].as_array().into_iter().flatten().filter_map(|o| o["label"].as_str());
    labels.filter(|l| !l.trim().is_empty()).take(12).map(|l| l.chars().take(200).collect()).collect()
}

/// One look at session `id`'s block, and what it calls for. `false` once
/// it ended.
async fn step(app: &Arc<App>, id: &str, missing: &mut Option<std::time::Instant>) -> bool {
    let dir = app.control.state_dir().to_owned();
    let Ok(Some(l)) = read(&dir, id) else { return false };
    if l.ended.is_some() {
        return false;
    }
    let Some((keys, me, ..)) = me(app) else { return true };
    if l.parked.is_some() {
        unpark(app, &l, &keys, &me).await;
        send(app, id).await;
        return true;
    }
    let Some(block) = l.block else { return true };
    let Some(b) = app.mux.api(|r| Api::Block(block, r)).await.flatten() else {
        // A restart restores it: give it a while.
        let since = *missing.get_or_insert_with(std::time::Instant::now);
        if since.elapsed() > BLOCK_GRACE {
            fail(app, id, BLOCK_GONE).await;
            return false;
        }
        return true;
    };
    *missing = None;
    let work = latest(id);
    // People's answers, each once, as whoever asked.
    if let Some(w) = &work {
        for a in w.actions.iter().filter(|a| !l.acted.contains(&a.id)) {
            act(&b, a).await;
            let _ = update(&dir, id, |now| {
                now.acted.push(a.id.clone());
                now.unnamed.push(a.id.clone());
                if a.kind == "cancel"
                    && let Some(t) = now.turn.as_mut()
                {
                    t.cancelled = true;
                }
            });
        }
    }
    let s = seen(&b.state());
    if s.model.is_some() && s.model != l.model_now {
        let m = s.model.clone();
        update(&dir, id, |now| now.model_now = m);
    }
    let Ok(Some(l)) = read(&dir, id) else { return false };
    let say = |f: Box<dyn FnOnce(&mut AgentSessionLedger) + Send>| {
        update(&dir, id, f);
    };
    match l.turn.clone() {
        // A restart came between the ledger and the block: the block's own
        // log says whether it got the prompt.
        Some(t) if !t.sent => {
            if s.turns > t.base || s.queued > 0 {
                let (k, m) = (keys.clone(), me.clone());
                say(Box::new(move |now| started(now, &k, &m)));
            } else if work.is_none() {
                // No pull has answered since this daemon started: what's
                // saved waits for one.
                return true;
            } else if let Some(not) = match &work {
                Some(w) => allowed(app, w).await.err(),
                None => None,
            } {
                match not {
                    NotNow::Refused(why) => {
                        fail(app, id, &why).await;
                        return false;
                    }
                    NotNow::Wait => return true,
                }
            } else if let Some(text) = t.fix.clone() {
                give_fix(app, &b, id, text, &keys, &me).await;
            } else if let Some(p) = work.as_ref().and_then(|w| w.prompts.iter().find(|p| t.prompts.contains(&p.id))) {
                give(app, &b, id, p.clone(), &keys, &me).await;
            } else {
                // Control no longer lists it: it went with a turn before.
                say(Box::new(|now| now.turn = None));
            }
        }
        Some(t) => {
            BUSY.lock().unwrap_or_else(|e| e.into_inner()).insert(id.to_owned());
            let idle = s.status != "working" && s.status != "starting" && s.queued == 0 && s.open.is_none();
            if let Some(e) = s.error.clone().filter(|e| l.error.as_ref() != Some(e)) {
                let (k, m) = (keys.clone(), me.clone());
                say(Box::new(move |now| {
                    now.push(
                        &k,
                        &m,
                        Kind::Error,
                        State::Working,
                        SessionDetail { error: Some(e.clone()), ..Default::default() },
                    );
                    now.error = Some(e);
                }));
            }
            if idle && (s.turns > t.base || s.error.is_some() || s.status == "exited" || s.status == "stopped") {
                // The turn ended (or never began: the gate said no, or the
                // agent went away).
                if l.now() == State::NeedsInput {
                    let (k, m) = (keys.clone(), me.clone());
                    say(Box::new(move |now| now.push(&k, &m, Kind::State, State::Working, SessionDetail::default())));
                }
                // The finish step, before the push: a stop meanwhile ends
                // it here. A review runs none (M264), and nor does a turn
                // that never began: no agent ran for it to check.
                let step = work.as_ref().and_then(|w| w.finish.as_ref()).filter(|_| !l.review && s.turns > t.base);
                let finished = finish_turn(app, &l, step, &keys, &me).await;
                let Ok(Some(l)) = read(&dir, id) else { return false };
                if l.ended.is_some() {
                    return false;
                }
                let result = b.call("turn_result", json!({})).await.ok().filter(|v| !v.is_null());
                let r: Option<arugula_proto::api::TurnResult> = result.and_then(|v| serde_json::from_value(v).ok());
                // A turn whose reply is an API error didn't run (Arugula
                // #975): it failed, and its reason is that reply.
                let api_error = r.as_ref().and_then(|r| api_error_of(&r.message));
                // One fix, after a turn that ran and wasn't cancelled.
                let went = turn_went(&s, t.base, api_error.as_deref());
                // A fix is another turn: not once the grant's gone.
                let may_fix = work.as_ref().is_some_and(|w| checked(app, w).is_ok());
                let fix = match &finished {
                    Finished::Failed(r) if t.fix.is_none() && !t.cancelled && went && may_fix => Some(fix_prompt(r)),
                    _ => None,
                };
                // The push, only when the finish step passed (or there's
                // none) and no fix is owed: the commit now on GitHub, nothing
                // to push, or why it didn't.
                // A review pushes nothing (M264): its reply is what it made.
                // Every turn's reply goes in its report, for its thread.
                let may_push = turn_may_push(fix.is_some(), &finished, l.review, api_error.as_deref());
                info!(session = id, may_push, fix = fix.is_some(), "hosted: a session's turn ended");
                let pushed = if may_push { push::push_turn(app, &l).await } else { Ok(push::Pushed::Nothing) };
                // Stopped while it pushed: what the push left goes too.
                if may_push && push::clean_if_ended(&dir, &l).await {
                    return false;
                }
                // This turn's end decides the push: a retry still waiting on
                // an older failure is done, and a failure of its own starts
                // the next.
                retry::cancel(id);
                let failed = pushed.is_err();
                let reply = reply_of(r.as_ref());
                let branch = l.branch.clone();
                let (k, m, base, again) = (keys.clone(), me.clone(), s.turns, fix.clone());
                say(Box::new(move |now| {
                    now.turns_seen = Some(base);
                    if let Some(e) = api_error {
                        api_failed(now, &k, &m, e);
                    }
                    let pushed = pushed_now(now, &k, &m, pushed);
                    let w = r.and_then(|r| r.work);
                    let d = SessionDetail {
                        branch: Some(w.as_ref().map_or(branch, |w| w.branch.clone())),
                        head: w.as_ref().map(|w| w.head.clone()).filter(|h| !h.is_empty()),
                        pushed: Some(pushed),
                        commits: w.as_ref().and_then(|w| w.commits.clone()).unwrap_or_default(),
                        diffstat: w.as_ref().and_then(|w| w.diffstat.clone()),
                        uncommitted: w.as_ref().map(|w| w.uncommitted_total),
                        finish: finished.result(),
                        reply,
                        ..Default::default()
                    };
                    now.push(&k, &m, Kind::Turn, State::Working, d);
                    match again {
                        // The fix is the next turn, in the same `working`.
                        Some(text) => {
                            now.turn = Some(Turn {
                                prompts: vec![],
                                base,
                                sent: false,
                                at: now_ms(),
                                fix: Some(text),
                                cancelled: false,
                            })
                        }
                        None => {
                            now.push(&k, &m, Kind::State, State::Done, SessionDetail::default());
                            now.turn = None;
                        }
                    }
                }));
                if failed {
                    retry::start(app, id, keys.clone(), me.clone());
                }
                match fix {
                    Some(text) => give_fix(app, &b, id, text, &keys, &me).await,
                    None => {
                        BUSY.lock().unwrap_or_else(|e| e.into_inner()).remove(id);
                    }
                }
            } else if let Some((ask, request, question, options)) = s.open.clone().filter(|_| l.now() == State::Working)
            {
                let (k, m) = (keys.clone(), me.clone());
                say(Box::new(move |now| {
                    let d = SessionDetail {
                        question: Some(question),
                        request: Some(request),
                        ask: Some(ask.into()),
                        options,
                        ..Default::default()
                    };
                    now.push(&k, &m, Kind::State, State::NeedsInput, d);
                }));
            } else if s.open.is_none() && l.now() == State::NeedsInput {
                let (k, m) = (keys.clone(), me.clone());
                say(Box::new(move |now| now.push(&k, &m, Kind::State, State::Working, SessionDetail::default())));
            } else if now_ms().saturating_sub(l.last_at) >= heartbeat_every().as_millis() as u64
                || !l.unnamed.is_empty()
                || l.model_now != l.model_said
            {
                let (k, m, tool) = (keys.clone(), me.clone(), s.tool.clone());
                say(Box::new(move |now| {
                    let to = now.now();
                    now.push(&k, &m, Kind::Heartbeat, to, SessionDetail { tool, ..Default::default() })
                }));
            }
        }
        None => {
            BUSY.lock().unwrap_or_else(|e| e.into_inner()).remove(id);
            // What the block said with no turn under way: a prompt it refused
            // to start (a mention with no grant, say). The card says why.
            if let Some(e) = s.error.clone().filter(|e| l.error.as_ref() != Some(e)) {
                let (k, m) = (keys.clone(), me.clone());
                say(Box::new(move |now| {
                    let to = now.now();
                    now.push(&k, &m, Kind::Error, to, SessionDetail { error: Some(e.clone()), ..Default::default() });
                    now.error = Some(e);
                }));
            }
            let next = work.as_ref().and_then(|w| w.prompts.iter().find(|p| !l.handed.contains(&p.id)).cloned());
            let Some(seen_turns) = l.turns_seen else {
                // A ledger from before it was kept: from now on.
                let turns = s.turns;
                say(Box::new(move |now| now.turns_seen = Some(turns)));
                return true;
            };
            // A turn the agent began by itself becomes the session's only once
            // [`watch_wakes`] has checked it.
            let looked = {
                let seen = WAKES_SEEN.lock().unwrap_or_else(|e| e.into_inner());
                seen.get(id).filter(|(b, _)| *b == block).is_some_and(|(_, n)| *n >= s.turns)
            };
            if !looked && woke_between(&s, seen_turns, s.turns) {
                return true;
            }
            if l.now() == State::Done && (s.turns > seen_turns || s.queued > 0) {
                // A turn started in the block itself (someone typed there,
                // or the agent woke itself): followed like the box's own,
                // to the same end (finish step, push, turn report). The
                // thread's prompts wait for it.
                let (by, typed) = (s.by_at(seen_turns), s.typed_at(seen_turns));
                let (k, m) = (keys.clone(), me.clone());
                info!(session = id, "hosted: a turn started in the session's block");
                say(Box::new(move |now| {
                    now.turn = Some(Turn {
                        prompts: vec![],
                        base: seen_turns,
                        sent: true,
                        at: now_ms(),
                        fix: None,
                        cancelled: false,
                    });
                    let d = SessionDetail { in_block: true, by, typed, ..Default::default() };
                    now.push(&k, &m, Kind::State, State::Working, d);
                }));
            } else if let Some(p) = next {
                // A follow-up is listed only with a grant to run it under:
                // refused here, the platform's word and this box's differ,
                // and the card says why.
                match work.as_ref().map(|w| allowed(app, w)) {
                    Some(check) => match check.await {
                        Ok(_) => hand(app, &b, id, p, &keys, &me, s.turns).await,
                        Err(NotNow::Refused(why)) => {
                            fail(app, id, &why).await;
                            return false;
                        }
                        Err(NotNow::Wait) => return true,
                    },
                    None => return true,
                }
            } else if l.now() == State::Done
                && work.as_ref().is_some_and(|w| w.park)
                && l.unnamed.is_empty()
                && s.queued == 0
                && s.open.is_none()
                && !matches!(s.status.as_str(), "working" | "starting")
            {
                park(app, &l, block, &b).await;
                return true;
            } else if !l.unnamed.is_empty() {
                // An action with no turn to do it to (a cancel too late):
                // named, so it leaves control's list.
                let (k, m) = (keys.clone(), me.clone());
                say(Box::new(move |now| {
                    let to = now.now();
                    now.push(&k, &m, Kind::Heartbeat, to, SessionDetail::default())
                }));
            }
        }
    }
    send(app, id).await;
    true
}

/// The error a turn's reply is, when Claude Code printed an API error as
/// its reply (`API Error: Unable to connect to API: …`): the reply's start.
fn api_error_of(reply: &str) -> Option<String> {
    let reply = reply.trim();
    reply.starts_with("API Error:").then(|| {
        let mut e = reply.to_owned();
        e.truncate(e.floor_char_boundary(512));
        e
    })
}

/// Whether the turn that just ended ran and wasn't cut short: the only kind
/// a fix round follows. One that ended in an error, an API error reply
/// included, didn't.
fn turn_went(s: &Seen, base: u64, api_error: Option<&str>) -> bool {
    s.turns > base && s.error.is_none() && api_error.is_none() && s.status != "exited" && s.status != "stopped"
}

/// Whether the turn that just ended is pushed: no fix owed, the finish step
/// passed (or there's none), not a review, and not an API error.
fn turn_may_push(fix_owed: bool, finished: &Finished, review: bool, api_error: Option<&str>) -> bool {
    !fix_owed && finished.may_push() && !review && api_error.is_none()
}

/// A turn that ended in an API error failed: its reply is the session's
/// error (Arugula #975).
fn api_failed(now: &mut AgentSessionLedger, keys: &arugula_e2e::DeviceKeys, me: &str, error: String) {
    let d = SessionDetail { error: Some(error.clone()), ..Default::default() };
    now.push(keys, me, Kind::Error, State::Working, d);
    now.error = Some(error);
}

/// What a turn's push came to, for its report: whether this turn moved the
/// branch on GitHub. A branch already there (Arugula #975), or nothing to
/// push, is `false`. A push that failed is the session's error, reported
/// with its reason ([`retry`] tries again).
fn pushed_now(
    now: &mut AgentSessionLedger,
    keys: &arugula_e2e::DeviceKeys,
    me: &str,
    pushed: Result<push::Pushed, String>,
) -> bool {
    match pushed {
        Ok(push::Pushed::Now(head)) => {
            now.pushed_head = Some(head);
            true
        }
        Ok(push::Pushed::Already(_) | push::Pushed::Nothing) => false,
        Err(why) => {
            let error = Some(format!("couldn't push {}: {why}", now.branch));
            now.push(keys, me, Kind::Error, State::Working, SessionDetail { error, ..Default::default() });
            false
        }
    }
}

/// Park done session `l` (Arugula #215): its transcript archived first,
/// as `hosted.archive` sends it, then its block closed and what its user
/// left killed, which frees the memory and a running slot. Its user,
/// checkout and `~/.claude` stay, and the ledger keeps its agent's
/// session id for [`unpark`].
pub async fn park(app: &Arc<App>, l: &AgentSessionLedger, block: u32, b: &Arc<dyn crate::block::Block>) {
    let dir = app.control.state_dir().to_owned();
    let agent_session = b.state()["session_id"].as_str().map(str::to_owned);
    let archived = crate::hosted::archive::flush(Some(&[u64::from(block)])).await;
    info!(session = l.session, block, ?archived, "hosted: parking an idle session: its transcript archived");
    let parked = Parked { at: now_ms(), block: Some(block), agent_session };
    if update(&dir, &l.session, |now| {
        now.parked = Some(parked);
        now.block = None;
    })
    .is_none()
    {
        return;
    }
    block_gone(block);
    app.mux.api(|r| Api::Close(block, r)).await;
    if slots().is_some_and(|s| s.real) {
        super::kill_user(&l.user.user).await;
        // Its build dirs go (Arugula #1879): gigabytes each, on a disk the
        // box's sessions share, and a parked session may not build again.
        // sccache and the registry stay, so its next build is quick.
        #[cfg(unix)]
        match tokio::time::timeout(SWEEP_MAX, crate::build_dirs::drop_user(&l.user, false)).await {
            Ok(Ok(gone)) => {
                info!(session = l.session, dirs = gone.len(), "hosted: dropped a parked session's build dirs")
            }
            Ok(Err(e)) => warn!(session = l.session, error = e, "hosted: can't drop a parked session's build dirs"),
            Err(_) => warn!(session = l.session, "hosted: dropping a parked session's build dirs ran out of time"),
        }
    }
    info!(session = l.session, user = l.user.user, "hosted: parked a session: its checkout and conversation kept");
}

/// A parked session's look: once control lists a prompt it hasn't handed
/// (it does only while there's a running slot), and the box has one, open
/// its block again on the same user and checkout, loading its agent's
/// conversation; the next look hands the prompt. Actions with no agent to
/// do them to (a late cancel) are named, so they leave control's list.
async fn unpark(app: &Arc<App>, l: &AgentSessionLedger, keys: &Arc<arugula_e2e::DeviceKeys>, me: &str) {
    let dir = app.control.state_dir().to_owned();
    let Some(w) = latest(&l.session) else { return };
    let late: Vec<String> = w.actions.iter().filter(|a| !l.acted.contains(&a.id)).map(|a| a.id.clone()).collect();
    if !late.is_empty() {
        update(&dir, &l.session, |now| {
            now.acted.extend(late.iter().cloned());
            now.unnamed.extend(late);
            let to = now.now();
            now.push(keys, me, Kind::Heartbeat, to, SessionDetail::default());
        });
        return;
    }
    if !w.prompts.iter().any(|p| !l.handed.contains(&p.id)) || running(&dir) >= MAX_SESSIONS_PER_BOX {
        return;
    }
    match allowed(app, &w).await {
        Ok(_) => {}
        Err(NotNow::Refused(why)) => return fail(app, &l.session, &why).await,
        Err(NotNow::Wait) => return,
    }
    let sid = l.parked.as_ref().and_then(|p| p.agent_session.clone());
    let block = match open_block(app, l, sid.as_deref()).await {
        Ok(b) => b,
        Err(why) => return fail(app, &l.session, &format!("its agent block, opened again: {why}")).await,
    };
    block_is(block, &l.session);
    let opened = update(&dir, &l.session, |now| {
        now.block = Some(block);
        now.parked = None;
        now.reopened = true;
        // A new block: its turns count from none.
        now.turns_seen = Some(0);
    });
    if opened.is_none() {
        app.mux.api(|r| Api::Close(block, r)).await;
        return;
    }
    info!(session = l.session, block, resumed = sid.is_some(), "hosted: opened a parked session's block again");
    follow(app, &l.session);
}

/// Start a turn with prompt `p`: the ledger says it's handed (fsynced)
/// before the block gets it, so a restart can't hand it twice.
async fn hand(
    app: &App,
    b: &Arc<dyn crate::block::Block>,
    id: &str,
    p: SessionPrompt,
    keys: &Arc<arugula_e2e::DeviceKeys>,
    me: &str,
    base: u64,
) {
    let dir = app.control.state_dir();
    let pid = p.id.clone();
    let Some(_) = update(dir, id, |now| {
        now.handed.push(pid.clone());
        now.turn = Some(Turn { prompts: vec![pid], base, sent: false, at: now_ms(), fix: None, cancelled: false });
    }) else {
        return;
    };
    give(app, b, id, p, keys, me).await;
}

/// Give the block prompt `p` (the turn's, handed), as its author's, and say
/// the turn started. The first prompt carries the repo's notes; any says
/// when the disk is low ([`disk_note`]).
async fn give(
    app: &App,
    b: &Arc<dyn crate::block::Block>,
    id: &str,
    p: SessionPrompt,
    keys: &Arc<arugula_e2e::DeviceKeys>,
    me: &str,
) {
    let dir = app.control.state_dir();
    let Ok(Some(l)) = read(dir, id) else { return };
    let mut text = p.for_agent();
    if let Some(n) = &l.notes {
        text.push_str(n);
    }
    // Arugula #263: what the turn builds with. A resume since the last turn
    // took resolv.conf's newline again; the disk is shared with the box's
    // other sessions.
    crate::hosted::fix_resolv().await;
    if let Some(n) = disk_now(&l.user.home) {
        text.push_str(&n);
    }
    match b.call_by("send", json!({ "text": text }), Some(p.who())).await {
        Ok(_) => {
            update(dir, id, |now| started(now, keys, me));
        }
        Err(e) => {
            warn!(session = id, error = e, "hosted: a session's agent didn't take its prompt");
            let why = format!("couldn't give the agent its prompt: {e}");
            update(dir, id, |now| {
                // Not handed after all: it goes again at the next look.
                now.handed.retain(|h| *h != p.id);
                now.turn = None;
                if now.error.as_deref() != Some(why.as_str()) {
                    now.push(
                        keys,
                        me,
                        Kind::Error,
                        State::Working,
                        SessionDetail { error: Some(why.clone()), ..Default::default() },
                    );
                    now.error = Some(why);
                }
            });
        }
    }
}

/// The block has the turn's prompt: say the turn started (with the agent's
/// block, on the first), once.
fn started(now: &mut AgentSessionLedger, keys: &arugula_e2e::DeviceKeys, me: &str) {
    let Some(t) = now.turn.as_mut() else { return };
    t.sent = true;
    let prompts = t.prompts.clone();
    now.notes = None;
    now.error = None;
    if matches!(now.now(), State::Queued | State::Done) {
        let first = now.now() == State::Queued;
        // A parked one's block, opened again, is named too.
        let named = first || std::mem::take(&mut now.reopened);
        let d = SessionDetail {
            prompts,
            block: named.then(|| now.block.map(|b| b.to_string())).flatten(),
            // The agent it runs on (M264), said once.
            harness: first.then(|| now.harness.clone().unwrap_or_else(|| "claude".into())),
            ..Default::default()
        };
        now.push(keys, me, Kind::State, State::Working, d);
    }
}

/// What a turn's finish step did (M261).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Finished {
    /// The workspace has no finish step.
    None,
    Passed(FinishResult),
    Failed(FinishResult),
}

impl Finished {
    /// Whether the turn may be pushed: no finish step, or it passed.
    pub fn may_push(&self) -> bool {
        !matches!(self, Finished::Failed(_))
    }

    /// What the turn's report says of it.
    pub fn result(&self) -> Option<FinishResult> {
        match self {
            Finished::None => None,
            Finished::Passed(r) | Finished::Failed(r) => Some(r.clone()),
        }
    }
}

/// Run the workspace's finish step (`step`, from the latest pull) for
/// session `l`'s turn that just ended, before the push: as the session's
/// user, in its checkout, with that user's environment only and nothing
/// secret on its command line, for at most its timeout (15 minutes unless
/// the spec says), the last 4 KiB of its output kept. While it runs the
/// session says it's alive, with the finish step as its tool.
pub async fn finish_turn(
    app: &Arc<App>,
    l: &AgentSessionLedger,
    step: Option<&FinishStep>,
    keys: &Arc<arugula_e2e::DeviceKeys>,
    me: &str,
) -> Finished {
    let Some(step) = step.filter(|s| !s.command.trim().is_empty()) else { return Finished::None };
    let dir = app.control.state_dir().to_owned();
    info!(session = l.session, "hosted: running the finish step");
    let run = run_finish(&l.user, &l.checkout, step);
    tokio::pin!(run);
    let mut beat = tokio::time::interval(heartbeat_every());
    beat.tick().await;
    let (ok, output_tail) = loop {
        tokio::select! {
            r = &mut run => break r,
            _ = beat.tick() => {
                let tool = Some(format!("finish: {}", step.command));
                update(&dir, &l.session, |now| {
                    if now.ended.is_none() {
                        let to = now.now();
                        now.push(keys, me, Kind::Heartbeat, to, SessionDetail { tool, ..Default::default() });
                    }
                });
                send(app, &l.session).await;
            }
        }
    };
    info!(session = l.session, ok, "hosted: the finish step ended");
    let r =
        FinishResult { ok, command: step.command.clone(), output_tail: if ok { String::new() } else { output_tail } };
    if ok { Finished::Passed(r) } else { Finished::Failed(r) }
}

/// `step` as user `u` in `checkout`: whether it exited 0 in time, and the
/// last of what it printed. `timeout` (coreutils, on every hosted box)
/// kills it and what it started when its time is up; where there's none
/// (macOS), the daemon's own limit a little after is the only one.
async fn run_finish(u: &AsUser, checkout: &str, step: &FinishStep) -> (bool, String) {
    use tokio::io::AsyncReadExt as _;
    let secs = if step.timeout_s == 0 { FINISH_TIMEOUT_S } else { step.timeout_s };
    // The checkout and the command are arguments, never in the script.
    let script = "cd -- \"$1\" || exit 125\nexec 2>&1\nexec sh -c \"$2\"";
    let mut argv: Vec<String> = match ["/usr/bin/timeout", "/bin/timeout"].into_iter().find(|t| Path::new(t).exists()) {
        Some(t) => vec![t.to_owned(), "-k".into(), "10".into(), secs.to_string()],
        None => vec![],
    };
    argv.extend(["sh", "-c", script, "sh", checkout, &step.command].into_iter().map(str::to_owned));
    let run = async {
        let mut child = u
            .command(&[], &argv)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("can't run the finish step as {}: {e}", u.user))?;
        let (mut out, mut err) = (child.stdout.take(), child.stderr.take());
        let mut tail = Vec::new();
        let mut buf = vec![0u8; 16 * 1024];
        while let Some(o) = out.as_mut() {
            match o.read(&mut buf).await {
                Ok(0) | Err(_) => out = None,
                Ok(n) => {
                    tail.extend_from_slice(&buf[..n]);
                    if tail.len() > 2 * FINISH_OUTPUT_MAX {
                        tail.drain(..tail.len() - FINISH_OUTPUT_MAX);
                    }
                }
            }
        }
        // What sudo or `timeout` said, if anything: after the command's.
        let mut said = Vec::new();
        if let Some(e) = err.as_mut() {
            let _ = e.take(FINISH_OUTPUT_MAX as u64).read_to_end(&mut said).await;
        }
        tail.extend_from_slice(&said);
        let status = child.wait().await.map_err(|e| format!("the finish step: {e}"))?;
        Ok::<_, String>((status.code(), tail))
    };
    let (code, tail) = match tokio::time::timeout(Duration::from_secs(secs + 30), run).await {
        Ok(Ok(r)) => r,
        Ok(Err(e)) => return (false, e),
        Err(_) => (Some(124), vec![]),
    };
    let mut text = last(&String::from_utf8_lossy(&tail), FINISH_OUTPUT_MAX).trim_end().to_owned();
    match code {
        Some(0) => {}
        Some(124) | Some(137) => text.push_str(&format!("\n(the finish step ran out of time after {secs} s)")),
        Some(125) => text.push_str("\n(the session's checkout isn't there)"),
        Some(c) => text.push_str(&format!("\n(exit {c})")),
        None => text.push_str("\n(killed)"),
    }
    (code == Some(0), last(text.trim_start(), FINISH_OUTPUT_MAX))
}

/// The last `max` bytes of `s`, on a character's edge.
fn last(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_owned();
    }
    let mut at = s.len() - max;
    while !s.is_char_boundary(at) {
        at += 1;
    }
    s[at..].to_owned()
}

/// The prompt that gives the agent its one try at a failed finish step:
/// what it ran and the last of its output, fenced so the output can't
/// close it.
pub fn fix_prompt(r: &FinishResult) -> String {
    let mut longest = 0;
    let mut run = 0;
    for c in r.output_tail.chars() {
        run = if c == '`' { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    let fence = "`".repeat((longest + 1).max(3));
    format!(
        "The finish step failed after your turn. It ran `{}` in your checkout, and the last of its output \
         was:\n{fence}text\n{}\n{fence}\nFix what it reports, and commit. When this turn ends the finish step \
         runs once more; the branch is pushed only if it passes.",
        r.command,
        r.output_tail.trim_end()
    )
}

/// Give the block the finish step's fix prompt, as from the finish step:
/// the fix turn under way. One the agent doesn't take ends the turn,
/// unpushed.
async fn give_fix(
    app: &App,
    b: &Arc<dyn crate::block::Block>,
    id: &str,
    text: String,
    keys: &Arc<arugula_e2e::DeviceKeys>,
    me: &str,
) {
    let dir = app.control.state_dir();
    match b.call_by("send", json!({ "text": text }), Some(FINISH_STEP)).await {
        Ok(_) => {
            update(dir, id, |now| started(now, keys, me));
        }
        Err(e) => {
            warn!(session = id, error = e, "hosted: a session's agent didn't take the finish step's fix");
            let why = format!("couldn't give the agent the finish step's fix: {e}");
            update(dir, id, |now| {
                now.push(
                    keys,
                    me,
                    Kind::Error,
                    State::Working,
                    SessionDetail { error: Some(why), ..Default::default() },
                );
                now.push(keys, me, Kind::State, State::Done, SessionDetail::default());
                now.turn = None;
            });
            BUSY.lock().unwrap_or_else(|e| e.into_inner()).remove(id);
        }
    }
}

/// Do action `a` to the block, as the person who asked (by login, for the
/// transcript's note, else by account id).
async fn act(b: &Arc<dyn crate::block::Block>, a: &SessionAction) {
    let id = a.request.clone().map_or(Value::Null, Value::String);
    let (method, args) = match a.kind.as_str() {
        "answer" => ("answer", json!({ "id": id, "content": a.answer.clone().unwrap_or_else(|| json!({})) })),
        "approve" => ("approve", json!({ "id": id, "option": a.option.as_deref().unwrap_or("allow-once") })),
        "deny" => ("deny", json!({ "id": id, "reason": a.reason.as_deref().unwrap_or("") })),
        "cancel" => ("cancel", json!({})),
        other => {
            warn!(action = a.id, kind = other, "hosted: a session action this box doesn't know; skipped");
            return;
        }
    };
    if let Err(e) = b.call_by(method, args, Some(a.who())).await {
        // Answered meanwhile, or nothing to cancel: it's done all the same.
        info!(action = a.id, method, error = e, "hosted: a session action didn't apply");
    }
}

/// Session `id` ended without this box (control stopped it): stop its
/// agent, close its block, kill what its user left, and free its slot.
async fn end(app: &Arc<App>, id: &str, why: &str) {
    let dir = app.control.state_dir().to_owned();
    let Some((l, _)) = update(&dir, id, |now| {
        now.ended = Some(why.to_owned());
        now.cleanup_owed = true;
    }) else {
        return;
    };
    info!(session = id, why, "hosted: a session ended; stopping its agent");
    clean_up(app, &l, true).await;
}

/// Session `id` fails here, saying `why`, and its agent is stopped.
async fn fail(app: &Arc<App>, id: &str, why: &str) {
    if let Some(l) = mark_failed(app, id, why) {
        wind_down(app, &l, true).await;
    }
}

/// Session `id` has failed, saying `why`, as its ledger says from here on: a
/// push under way stops, nothing follows it, and the report is kept to send.
fn mark_failed(app: &App, id: &str, why: &str) -> Option<AgentSessionLedger> {
    let dir = app.control.state_dir();
    let (keys, me, ..) = me(app)?;
    let (l, _) = update(dir, id, |now| {
        now.push(
            &keys,
            &me,
            Kind::State,
            State::Failed,
            SessionDetail { reason: Some(why.to_owned()), ..Default::default() },
        );
        now.ended = Some(why.to_owned());
        now.cleanup_owed = true;
    })?;
    warn!(session = id, why, "hosted: a session failed");
    Some(l)
}

/// What a session that failed leaves: its agent stopped first, then its slot
/// cleaned, then the report sent, so a control that doesn't answer holds up
/// nothing that matters. `polite`: as [`stop_agent`].
async fn wind_down(app: &Arc<App>, l: &AgentSessionLedger, polite: bool) {
    clean_up(app, l, polite).await;
    send(app, &l.session).await;
}

/// What an ended session leaves goes: its agent, then its slot's files. Only
/// then does its ledger stop saying that's owed.
/// One cleanup of a session at a time: a pull's ([`owed_cleanups`]) doesn't
/// start beside `end`'s.
async fn clean_up(app: &App, l: &AgentSessionLedger, polite: bool) {
    if !CLEANING.lock().unwrap_or_else(|e| e.into_inner()).insert(l.session.clone()) {
        return;
    }
    stop_agent(app, l, polite).await;
    let dir = app.control.state_dir();
    clean_slot(dir, l).await;
    update(dir, &l.session, |now| now.cleanup_owed = false);
    CLEANING.lock().unwrap_or_else(|e| e.into_inner()).remove(&l.session);
}

/// Sessions whose cleanup ([`clean_up`]) is under way.
static CLEANING: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// Ended sessions whose cleanup is owed and isn't under way (one cut off
/// part way) are cleaned again, so their users free without a restart
/// (Arugula #1886).
fn owed_cleanups(app: &Arc<App>) {
    let dir = app.control.state_dir();
    let cleaning = CLEANING.lock().unwrap_or_else(|e| e.into_inner()).clone();
    for l in all(dir).into_iter().filter(|l| l.ended.is_some() && l.cleanup_owed && !cleaning.contains(&l.session)) {
        info!(session = l.session, "hosted: cleaning again what an ended session left");
        let app = app.clone();
        crate::task::spawn(async move { clean_up(&app, &l, false).await });
    }
}

/// Stop session `l`'s agent and what its user runs. `polite`: its agent is
/// asked to cancel its turn first, for a few seconds at most. A stop isn't.
async fn stop_agent(app: &App, l: &AgentSessionLedger, polite: bool) {
    BUSY.lock().unwrap_or_else(|e| e.into_inner()).remove(&l.session);
    if polite
        && let Some(block) = l.block
        && let Some(b) = app.mux.api(|r| Api::Block(block, r)).await.flatten()
    {
        let _ = tokio::time::timeout(CANCEL_MAX, b.call("cancel", json!({}))).await;
    }
    kill_agent(app, l, l.block).await;
}

/// Empty session user `u`'s home for the next session in its slot, as `u`
/// (who owns it: never as root, through paths the agent could have made
/// links of): everything in it goes, its agent's config and conversations,
/// dotfiles, shell startup files, `~/.local`, the checkout, and then the
/// system's skeleton files come back ([`Slots::skel`]). With `keep_caches`, its build
/// caches stay (`~/.cache`, where a setup puts sccache's and cargo's
/// target, and `~/.cargo`'s registry and git, its downloaded crates), so a
/// slot's next session of the same asker doesn't build its dependencies
/// again; nothing that's configuration (`~/.cargo`'s config and bin go).
/// Then `u`'s own files in the shared temporary directories go.
async fn fresh_home(u: &AsUser, keep_caches: bool) -> Result<(), String> {
    // Each of the home's entries but those kept, made writable first (an
    // agent may have taken its own write bit away), then removed; `rm -rf`
    // and `chmod -R` follow no links.
    const SCRIPT: &str = r#"set -u
home=$1; keep=$2; skel=$3; shift 3
[ -d "$home" ] || exit 0
cd -- "$home" || exit 1
gone() { chmod -R u+rwX -- "$1" 2>/dev/null; rm -rf -- "$1"; }
for e in .[!.]* ..?* *; do
  [ -e "$e" ] || [ -L "$e" ] || continue
  if [ "$keep" = 1 ] && [ "$e" = .cache ] && [ -d .cache ] && [ ! -L .cache ]; then continue; fi
  if [ "$keep" = 1 ] && [ "$e" = .cargo ] && [ -d .cargo ] && [ ! -L .cargo ]; then
    for c in .cargo/.[!.]* .cargo/..?* .cargo/*; do
      [ -e "$c" ] || [ -L "$c" ] || continue
      case $c in .cargo/registry | .cargo/git) [ -L "$c" ] && gone "$c" ;; *) gone "$c" ;; esac
    done
    continue
  fi
  gone "$e"
done
if [ -d "$skel" ]; then cp -R -- "$skel"/. "$home"/ 2>/dev/null || true; fi
"#;
    let keep = if keep_caches { "1" } else { "0" };
    let skel = slots().map_or_else(|| crate::work::sessions::SKEL.to_owned(), |s| s.skel);
    as_user(u, &["sh", "-c", SCRIPT, "sh", &u.home, keep, &skel]).await.map(|_| ())?;
    // Its files in the shared temporary directories, by its own name: none
    // where there's no such user, or where the slots are a test's stand-ins
    // (they run as the test's user, whose files those aren't; and the
    // sweep, which the slot waits for, held a test's next session up).
    if AsUser::plain(&u.user) && slots().is_some_and(|s| s.real) {
        let argv = ["find", "/tmp", "/var/tmp", "/dev/shm", "-xdev", "-mindepth", "1", "-user", &u.user, "-delete"];
        if tokio::time::timeout(SWEEP_MAX, as_user(u, &argv)).await.is_err() {
            warn!(user = u.user, "hosted: a slot's sweep of the temporary directories ran out of time");
        }
    }
    Ok(())
}

/// Leave an ended session's slot clean for the next session in it: what
/// its pushes left ([`push::clean`]: the daemon's repo and bundle under
/// `dir`), then everything in its user's home but its build caches
/// ([`fresh_home`]), its checkout and its agent's conversations included.
/// `end` and `fail` call it, once each session. The caches go too when the
/// slot's next session is another asker's ([`take`]).
pub async fn clean_slot(dir: &Path, l: &AgentSessionLedger) {
    push::clean(dir, l).await;
    // Its build dirs go whoever's next (#1410): they're gigabytes, and
    // `fresh_home` keeps `~/.cache`. sccache and the registry stay. Beside
    // `fresh_home`, so the slot is freed no later than it was, and bounded:
    // a drop that hangs is given up on, and the sweep takes what's left.
    let drop_builds = async {
        #[cfg(unix)]
        match tokio::time::timeout(SWEEP_MAX, crate::build_dirs::drop_user(&l.user, false)).await {
            Ok(Ok(gone)) => {
                info!(session = l.session, dirs = gone.len(), "hosted: dropped an ended session's build dirs")
            }
            Ok(Err(e)) => warn!(session = l.session, error = e, "hosted: can't drop an ended session's build dirs"),
            Err(_) => warn!(session = l.session, "hosted: dropping an ended session's build dirs ran out of time"),
        }
    };
    let (fresh, ()) = tokio::join!(fresh_home(&l.user, true), drop_builds);
    match fresh {
        Ok(_) => info!(session = l.session, user = l.user.user, "hosted: cleaned an ended session's slot"),
        Err(e) => {
            warn!(session = l.session, user = l.user.user, error = e, "hosted: can't clean an ended session's slot")
        }
    }
}

/// Whether slot user `user`'s last session before `session` was asked by
/// `asker`: only then does `session` keep the slot's build caches.
fn same_asker(dir: &Path, user: &str, session: &str, asker: &str) -> bool {
    all(dir)
        .into_iter()
        .filter(|l| l.user.user == user && l.session != session)
        .max_by_key(|l| l.taken_at)
        .is_some_and(|l| !asker.is_empty() && l.asker == asker)
}

/// Send session `id`'s reports control hasn't answered, in order, until
/// one doesn't get through.
async fn send(app: &Arc<App>, id: &str) {
    static SENDING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = SENDING.lock().await;
    let dir = app.control.state_dir().to_owned();
    loop {
        let Ok(Some(l)) = read(&dir, id) else { return };
        let Some(i) = l.events.iter().position(|k| !k.answered) else { return };
        let r = l.events[i].report.clone();
        let got: anyhow::Result<Reported> = app.control.post_signed(WORK_SESSION_REPORT, &r).await;
        let (refused, ended) = match got {
            Ok(Reported::Taken | Reported::Already) => (None, None),
            Ok(Reported::Refused { why, now, next }) => {
                warn!(session = id, n = r.n, kind = r.kind, %why, ?next, "hosted: control refused a session's report");
                // It moved on without this box (a person stopped it).
                let ended = now.as_deref().and_then(State::parse).filter(|s| s.terminal());
                (Some(why), ended)
            }
            Err(e) => {
                info!(session = id, error = %format!("{e:#}"), "hosted: a session's report didn't get through; trying again");
                return;
            }
        };
        update(&dir, id, |now| {
            if let Some(k) = now.events.iter_mut().find(|k| k.report.n == r.n) {
                k.answered = true;
                k.refused = refused.clone();
            }
        });
        if let Some(s) = ended
            && l.ended.is_none()
        {
            let app = app.clone();
            let id = id.to_owned();
            // Not under the sender's lock: stopping sends nothing.
            crate::task::spawn(async move { end(&app, &id, &format!("control says it's {s}")).await });
            return;
        }
    }
}

/// Send every session's unsent reports.
async fn send_all(app: &Arc<App>) {
    let dir = app.control.state_dir().to_owned();
    for l in all(&dir).into_iter().filter(|l| l.events.iter().any(|k| !k.answered)) {
        send(app, &l.session).await;
    }
}

#[path = "sessions_push.rs"]
pub mod push;

#[path = "sessions_retry.rs"]
pub mod retry;

#[cfg(test)]
#[path = "sessions_tests.rs"]
mod tests;
